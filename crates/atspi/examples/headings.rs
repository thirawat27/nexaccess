//! Lists the headings of an application, whether or not it can search for them itself.
//!
//! ```sh
//! cargo run -p nexaccess-atspi --example headings -- Firefox
//! ```

use nexaccess_atspi::{
	proxy::{accessible::AccessibleProxy, search::Search, uncached},
	AccessibilityConnection, MatchType, ObjectMatchRule, Role,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
	let name = std::env::args().nth(1).ok_or("say the name of an application")?;
	zbus::block_on(async {
		let a11y = AccessibilityConnection::new().await?;
		let conn = a11y.connection();
		let rule = ObjectMatchRule::builder().roles(&[Role::Heading], MatchType::Any).build();
		let headings = Search::new(rule);
		for application in a11y.find_by_name(&name).await? {
			let root: AccessibleProxy = uncached::object(conn, &application).await?;
			for heading in headings.all(&root).await? {
				let heading: AccessibleProxy = uncached::object(conn, &heading).await?;
				println!("{}", heading.name().await?);
			}
		}
		Ok(())
	})
}
