// Modified for nexaccess in 2026 (bodies that are one structure; forked from atspi-common 0.13.0). See NOTICE.md.

/// Objects that come and go in the cache of an application.
pub mod cache;
/// Documents that are loaded or change.
pub mod document;
/// The body most events have on the bus.
pub mod event_body;
/// Enums of the events of one interface each, and [`Event`] for all of them.
#[cfg(feature = "wrappers")]
pub mod event_wrappers;
/// The old event for the focus.
pub mod focus;
/// Modifier keys.
pub mod keyboard;
/// The mouse pointer and its buttons.
pub mod mouse;
pub mod object;
pub mod registry;
/// Terminals.
pub mod terminal;
/// What the events have in common: where they come from, and how they are registered and sent.
pub mod traits;
/// Windows and desktops.
pub mod window;
pub use event_body::{
	EventBody, EventBodyBorrowed, EventBodyOwned, EventBodyQtBorrowed, EventBodyQtOwned,
};
#[cfg(feature = "wrappers")]
pub use event_wrappers::{
	CacheEvents, DocumentEvents, Event, EventListenerEvents, FocusEvents, KeyboardEvents,
	MouseEvents, ObjectEvents, TerminalEvents, WindowEvents,
};
pub use traits::{
	DBusInterface, DBusMatchRule, DBusMember, DBusProperties, EventProperties, EventTypeProperties,
	RegistryEventString,
};
#[cfg(feature = "zbus")]
pub use traits::{MessageConversion, MessageConversionExt};

/// The signature of the fields of a message body.
///
/// Applications send the body of an event as a list of fields or as one structure that contains
/// them. The bytes are the same, but zbus 6 tells the two apart by their signature.
#[cfg(feature = "zbus")]
pub(crate) fn body_signature(signature: &zbus::Signature) -> &zbus::Signature {
	if let zbus::Signature::Structure(fields) = signature {
		let mut fields = fields.iter();
		if let (Some(only @ zbus::Signature::Structure(_)), None) = (fields.next(), fields.next()) {
			return only;
		}
	}
	signature
}

#[cfg(all(test, feature = "zbus", feature = "wrappers"))]
mod tests {
	use super::{
		cache::{AddAccessibleEvent, LegacyAddAccessibleEvent, RemoveAccessibleEvent},
		object::StateChangedEvent,
		registry::EventListenerRegisteredEvent,
		CacheEvents, Event, EventBodyOwned, EventListenerEvents, ObjectEvents,
	};
	use crate::{CacheItem, LegacyCacheItem, ObjectRef};
	use serde::Serialize;
	use zbus::{Message, Type};

	fn signal<B: Serialize + Type>(interface: &str, member: &str, body: &B) -> Message {
		Message::signal("/org/a11y/atspi/cache", interface, member)
			.sender(":1.5")
			.build(body)
			.unwrap()
	}

	/// The body as a list of fields, and as one structure that contains them.
	fn both<B: Serialize + Type>(interface: &str, member: &str, body: B) -> [Message; 2] {
		let fields = signal(interface, member, &body);
		let structure = signal(interface, member, &(body,));
		assert_ne!(fields.body().signature(), structure.body().signature());
		[fields, structure]
	}

	#[test]
	fn remove_accessible_in_both_forms() {
		let object = ObjectRef::from_static_str_unchecked(":1.9", "/x");
		for message in both("org.a11y.atspi.Cache", "RemoveAccessible", object.clone()) {
			let event = RemoveAccessibleEvent::try_from(&message).unwrap();
			assert_eq!(event.node_removed.path_as_str(), "/x");
			assert_eq!(
				Event::try_from(&message).unwrap(),
				Event::Cache(CacheEvents::Remove(event))
			);
		}
	}

	#[test]
	fn add_accessible_in_both_forms() {
		for message in both("org.a11y.atspi.Cache", "AddAccessible", CacheItem::default()) {
			let event = AddAccessibleEvent::try_from(&message).unwrap();
			assert_eq!(event.node_added, CacheItem::default());
			assert_eq!(Event::try_from(&message).unwrap(), Event::Cache(CacheEvents::Add(event)));
		}
	}

	#[test]
	fn legacy_add_accessible_in_both_forms() {
		for message in both("org.a11y.atspi.Cache", "AddAccessible", LegacyCacheItem::default()) {
			let event = LegacyAddAccessibleEvent::try_from(&message).unwrap();
			assert_eq!(event.node_added, LegacyCacheItem::default());
			assert_eq!(
				Event::try_from(&message).unwrap(),
				Event::Cache(CacheEvents::LegacyAdd(event))
			);
		}
	}

	#[test]
	fn object_event_in_both_forms() {
		let body = EventBodyOwned { kind: "focused".into(), detail1: 1, ..Default::default() };
		for message in both("org.a11y.atspi.Event.Object", "StateChanged", body) {
			let event = StateChangedEvent::try_from(&message).unwrap();
			assert!(event.enabled);
			assert_eq!(
				Event::try_from(&message).unwrap(),
				Event::Object(ObjectEvents::StateChanged(event))
			);
		}
	}

	#[test]
	fn another_body_is_still_refused() {
		for message in both("org.a11y.atspi.Cache", "RemoveAccessible", (1u32, 2u32)) {
			assert!(RemoveAccessibleEvent::try_from(&message).is_err());
		}
	}

	#[test]
	fn an_argument_too_many_is_refused() {
		let object = ObjectRef::from_static_str_unchecked(":1.9", "/x");
		for message in both("org.a11y.atspi.Cache", "RemoveAccessible", (object, 42u32)) {
			assert!(RemoveAccessibleEvent::try_from(&message).is_err());
			assert!(CacheEvents::try_from(&message).is_err());
			assert!(Event::try_from(&message).is_err());
		}
	}

	// The registry of at-spi2-core sends the properties of the registration too, since 2.55.
	#[test]
	fn listener_registered_with_and_without_properties() {
		let (interface, member) = ("org.a11y.atspi.Registry", "EventListenerRegistered");
		let (bus_name, event) = (":1.7", "Object:StateChanged:");
		for message in [
			signal(interface, member, &(bus_name, event)),
			signal(interface, member, &(bus_name, event, Vec::<&str>::new())),
			signal(interface, member, &(bus_name, event, vec!["name"])),
		] {
			let registered = EventListenerRegisteredEvent::try_from(&message).unwrap();
			assert_eq!(registered.registered_event.bus_name.as_str(), bus_name);
			assert_eq!(registered.registered_event.path, event);
			assert_eq!(
				Event::try_from(&message).unwrap(),
				Event::Listener(EventListenerEvents::Registered(registered))
			);
		}
	}

	#[test]
	fn listener_registered_with_another_body_is_refused() {
		let (interface, member) = ("org.a11y.atspi.Registry", "EventListenerRegistered");
		for message in [
			signal(interface, member, &(":1.7", 5u32)),
			signal(interface, member, &(":1.7", "Object:", 5u32)),
		] {
			assert!(EventListenerRegisteredEvent::try_from(&message).is_err());
			assert!(Event::try_from(&message).is_err());
		}
	}
}
