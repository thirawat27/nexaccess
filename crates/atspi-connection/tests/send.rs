//! Everything that waits for an answer can be given to `tokio::spawn`, which may go on with it on
//! another thread. That this compiles is the test.

#![cfg(all(feature = "p2p", feature = "wrappers"))]

use atspi_proxies::{accessible::AccessibleProxy, registry::RegistryProxy, search::Search, uncached};
use nexaccess_atspi_connection::{
	common::{events::object::StateChangedEvent, object_ref::ObjectRefOwned},
	read_session_accessibility, set_session_accessibility, AccessibilityConnection, Peer, P2P,
};
use zbus::{names::BusName, Address, Connection, ObjectPath};

fn can_be_sent<T: Send>(_: T) {}

#[allow(dead_code)]
fn connecting(address: Address) {
	can_be_sent(AccessibilityConnection::new());
	can_be_sent(AccessibilityConnection::from_address(address));
	can_be_sent(set_session_accessibility(true));
	can_be_sent(read_session_accessibility());
}

#[allow(dead_code)]
fn a_connection(
	a11y: &AccessibilityConnection,
	object: &ObjectRefOwned,
	name: &BusName<'_>,
	event: StateChangedEvent,
) {
	can_be_sent(a11y);
	can_be_sent(a11y.event_stream());
	can_be_sent(a11y.register_event::<StateChangedEvent>());
	can_be_sent(a11y.deregister_event::<StateChangedEvent>());
	can_be_sent(a11y.send_event(event));
	can_be_sent(a11y.root_accessible_on_registry());
	can_be_sent(a11y.object_as_accessible(object));
	can_be_sent(a11y.bus_name_as_root_accessible(name));
}

#[allow(dead_code)]
fn a_peer(peer: &Peer, conn: &Connection, name: BusName<'_>, path: &ObjectPath<'_>) {
	can_be_sent(Peer::try_from_bus_name(name, conn));
	can_be_sent(peer.proxies(path));
	can_be_sent(peer.as_root_accessible_proxy());
}

#[allow(dead_code)]
fn objects(
	conn: &Connection,
	registry: &RegistryProxy<'_>,
	search: &Search,
	object: &AccessibleProxy<'_>,
	reference: &ObjectRefOwned,
) {
	can_be_sent(uncached::object::<AccessibleProxy>(conn, reference));
	can_be_sent(registry.find_by_name("Files"));
	can_be_sent(search.all(object));
	can_be_sent(search.after(object, reference));
	can_be_sent(search.before(object, reference));
}
