// Modified for nexaccess in 2026 (port to zbus 6; forked from atspi 0.29.0). See NOTICE.md.

//! `atspi` root crate, which may bring in various subcrates:
//! * `atspi_common` (required)
//! * `atspi_connection` (with use of `connection` feature flag)
//! * `atspi_proxies` (with use of `proxies` feature flag)
//! * `zbus` re-export (with use of `zbus` feature flag)

#![deny(clippy::all, clippy::pedantic, clippy::cargo, unsafe_code, rustdoc::all)]
#![allow(clippy::multiple_crate_versions)]

pub use atspi_common::*;

#[cfg(feature = "connection")]
pub use atspi_connection as connection;
#[cfg(feature = "connection")]
pub use connection::AccessibilityConnection;

#[cfg(feature = "proxies")]
pub use atspi_proxies as proxy;

#[cfg(feature = "zbus")]
pub use zbus;
