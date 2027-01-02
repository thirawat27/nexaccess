// Modified for nexaccess in 2026 (new modules; forked from atspi-proxies 0.13.0). See NOTICE.md.

//! All proxy structures for communicating using AT-SPI.
//! Each proxy uses a different interface for communication.

#![deny(clippy::all, clippy::pedantic, clippy::cargo, unsafe_code, rustdoc::all)]
#![allow(clippy::multiple_crate_versions)]

pub use atspi_common as common;

pub mod accessible;
pub mod action;
pub mod application;
pub mod bus;
pub mod cache;
pub mod collection;
pub mod component;
mod concurrent;
pub mod device_event_controller;
pub mod device_event_listener;
pub mod document;
pub mod editable_text;
/// The other interfaces of an object, from its [`AccessibleProxy`](accessible::AccessibleProxy).
pub mod proxy_ext;
pub use common::{events, AtspiError, CoordType, Interface, InterfaceSet};

pub mod hyperlink;
pub mod hypertext;
pub mod image;
pub mod registry;
pub mod search;
pub mod selection;
pub mod socket;
pub mod table;
pub mod table_cell;
pub mod text;
pub mod uncached;
pub mod value;
