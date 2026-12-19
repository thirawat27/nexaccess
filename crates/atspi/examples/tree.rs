//! Prints the accessible objects of every application, or of those with the given name.
//!
//! ```sh
//! cargo run -p nexaccess-atspi --example tree -- Firefox
//! ```

use nexaccess_atspi::{
	proxy::{accessible::AccessibleProxy, uncached},
	AccessibilityConnection,
};
use std::collections::HashSet;

fn main() -> Result<(), Box<dyn std::error::Error>> {
	let wanted = std::env::args().nth(1);
	zbus::block_on(async {
		let a11y = AccessibilityConnection::new().await?;
		let is_wanted = |name: &str| wanted.as_deref().is_none_or(|wanted| wanted == name);
		let mut ahead: Vec<_> =
			a11y.find_by_name_with(is_wanted).await?.into_iter().map(|root| (root, 0)).collect();
		let mut seen = HashSet::new();
		while let Some((object, depth)) = ahead.pop() {
			if object.is_null() || !seen.insert(object.clone()) {
				continue;
			}
			let proxy: AccessibleProxy = uncached::object(a11y.connection(), &object).await?;
			// It may be gone by now.
			let (Ok(role), Ok(name)) = (proxy.get_role().await, proxy.name().await) else {
				continue;
			};
			println!("{:indent$}{role} {name:?}", "", indent = depth * 2);
			let children = proxy.get_children().await.unwrap_or_default();
			ahead.extend(children.into_iter().rev().map(|child| (child, depth + 1)));
		}
		Ok(())
	})
}
