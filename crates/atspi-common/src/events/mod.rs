// Modified for nexaccess in 2026 (bodies that are one structure; forked from atspi-common 0.13.0). See NOTICE.md.

pub mod cache;
pub mod document;
pub mod event_body;
#[cfg(feature = "wrappers")]
pub mod event_wrappers;
pub mod focus;
pub mod keyboard;
pub mod mouse;
pub mod object;
pub mod registry;
pub mod terminal;
pub mod traits;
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
		CacheEvents, Event, EventBodyOwned, ObjectEvents,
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
}
