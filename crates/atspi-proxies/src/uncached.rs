// New in nexaccess (2026).

//! Proxies that do not cache properties.
//!
//! zbus caches the properties of a proxy unless it is told not to, with `GetAll` and the
//! `PropertiesChanged` signal. Many applications support neither for their accessible objects, so
//! a cached property can fail to load or stay at its old value. What is made here always asks.
//!
//! ```rust,no_run
//! use nexaccess_atspi_proxies::{common::ObjectRefOwned, text::TextProxy, uncached};
//!
//! # async fn example(conn: &zbus::Connection, object: &ObjectRefOwned) -> Result<(), Box<dyn std::error::Error>> {
//! let text: TextProxy = uncached::object(conn, object).await?;
//! println!("{} characters", text.character_count().await?);
//! # Ok(())
//! # }
//! ```

use atspi_common::{object_ref::ObjectRefOwned, AtspiError, Result};
use zbus::{
	proxy::{Builder, CacheProperties, Defaults},
	Connection, Proxy,
};

/// A builder for a proxy of type `P` that does not cache properties.
#[must_use]
pub fn builder<'a, P: Defaults>(conn: &Connection) -> Builder<'a, P> {
	Builder::new(conn).cache_properties(CacheProperties::No)
}

/// The proxy of type `P` of an object, which does not cache properties.
///
/// This does not ask whether the object has the interface; for that, see
/// [`ProxyExt`](crate::proxy_ext::ProxyExt).
///
/// # Errors
/// [`AtspiError::NullRef`] for the null object, and others if the proxy cannot be made.
pub async fn object<P>(conn: &Connection, object: &ObjectRefOwned) -> Result<P>
where
	P: Defaults + From<Proxy<'static>>,
{
	let Some(name) = object.name() else {
		return Err(AtspiError::NullRef("`uncached::object` called on null-reference ObjectRef"));
	};
	Ok(builder(conn)
		.destination(name.to_owned())
		.path(object.path().to_owned())
		.build()
		.await?)
}
