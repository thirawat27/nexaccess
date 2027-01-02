//! What a client hears from a real registry, also when that ends and starts again. Needs
//! at-spi2-core and a session bus of its own, whose registry it ends:
//!
//! ```sh
//! dbus-run-session -- cargo test -p nexaccess-atspi-connection --test registry -- --ignored --test-threads=1
//! ```

#![cfg(all(target_os = "linux", feature = "wrappers"))]

use futures_lite::{future, Stream, StreamExt};
use nexaccess_atspi_connection::{
	common::{
		events::{
			cache::RemoveAccessibleEvent, object::StateChangedEvent,
			registry::EventListenerRegisteredEvent, CacheEvents, Event, EventListenerEvents,
		},
		AtspiError,
	},
	set_session_accessibility, AccessibilityConnection,
};
use std::{
	future::Future,
	pin::Pin,
	process::Command,
	time::{Duration, Instant},
};
use zbus::{fdo::DBusProxy, Message, MessageStream};

const REGISTRY: &str = "org.a11y.atspi.Registry";
const STATE_CHANGED: &str = "Object:StateChanged";

async fn connect() -> AccessibilityConnection {
	set_session_accessibility(true).await.unwrap();
	AccessibilityConnection::new().await.unwrap()
}

/// Gives the connection its turn, without a timer, which not every runtime has.
async fn until<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
	let start = Instant::now();
	loop {
		if let Some(value) = check() {
			return value;
		}
		assert!(start.elapsed() < Duration::from_secs(10), "waited too long for {what}");
		std::thread::sleep(Duration::from_millis(5));
		future::yield_now().await;
	}
}

async fn next(
	events: &mut Pin<Box<impl Stream<Item = Result<Event, AtspiError>>>>,
	what: &str,
) -> Result<Event, AtspiError> {
	until(what, || {
		let waker = std::task::Waker::noop();
		match events.poll_next(&mut std::task::Context::from_waker(waker)) {
			std::task::Poll::Ready(event) => Some(event.expect("the stream goes on")),
			std::task::Poll::Pending => None,
		}
	})
	.await
}

/// The registry says which events a client wants, with the properties it wants along with them.
async fn a_registration_is_heard() {
	let listener = connect().await;
	listener.add_match_rule::<EventListenerEvents>().await.unwrap();
	let mut messages = MessageStream::from(listener.connection());
	let mut events = Box::pin(listener.event_stream());
	let client = connect().await;
	let name = client.connection().unique_name().unwrap().clone();

	client.register_event::<StateChangedEvent>().await.unwrap();
	let event = next(&mut events, "the registration").await.unwrap();
	let Event::Listener(EventListenerEvents::Registered(event)) = event else {
		panic!("{event:?}");
	};
	assert_eq!(event.registered_event.bus_name, name);
	assert_eq!(event.registered_event.path, STATE_CHANGED);
	// The same from the message itself, which is checked more strictly.
	let message = loop {
		let message = messages.next().await.unwrap().unwrap();
		if message.header().member().is_some_and(|member| member == "EventListenerRegistered") {
			break message;
		}
	};
	assert_eq!(EventListenerRegisteredEvent::try_from(&message).unwrap(), event);
	drop(messages);

	client.deregister_event::<StateChangedEvent>().await.unwrap();
	let event = next(&mut events, "the deregistration").await.unwrap();
	let Event::Listener(EventListenerEvents::Deregistered(event)) = event else {
		panic!("{event:?}");
	};
	assert_eq!(event.deregistered_event.path, STATE_CHANGED);
}

/// Applications with at-spi2-atk, such as those of GTK 3, send `Ready` when they start. It has no
/// event here, and must not look like a broken one: many clients stop reading at an error.
async fn an_application_that_is_ready_is_no_error() {
	let listener = connect().await;
	listener.add_match_rule::<CacheEvents>().await.unwrap();
	let mut events = Box::pin(listener.event_stream());
	let application = connect().await;
	let ready = Message::signal("/org/a11y/atspi/cache", "org.a11y.atspi.Cache", "Ready")
		.sender(application.connection().unique_name().unwrap())
		.build(&())
		.unwrap();
	application.connection().send(&ready).await.unwrap();
	application.send_event(RemoveAccessibleEvent::default()).await.unwrap();

	let event = next(&mut events, "the event after it").await;
	assert!(matches!(event, Ok(Event::Cache(CacheEvents::Remove(_)))), "{event:?}");
}

/// What this connection wants to hear, as the registry knows it.
async fn registered(client: &AccessibilityConnection) -> Vec<String> {
	let name = client.connection().unique_name().unwrap().as_str().to_owned();
	let events = client.registered_events().await.unwrap();
	events.into_iter().filter(|(bus, _)| bus.as_str() == name).map(|(_, event)| event).collect()
}

async fn restart_registry(client: &AccessibilityConnection) {
	let bus = DBusProxy::new(client.connection()).await.unwrap();
	let owner = bus.get_name_owner(REGISTRY.try_into().unwrap()).await.unwrap();
	let pid = bus.get_connection_unix_process_id(owner.clone().into()).await.unwrap();
	assert!(Command::new("kill").args(["-9", &pid.to_string()]).status().unwrap().success());
	let start = Instant::now();
	while bus.get_name_owner(REGISTRY.try_into().unwrap()).await.is_ok_and(|now| now == owner) {
		assert!(start.elapsed() < Duration::from_secs(10), "the registry does not end");
	}
	// Somebody needs it, so the bus starts another.
	assert!(client.registered_events().await.is_ok());
}

/// A new registry knows nothing. libatspi tells it again what it wants to hear, and so must we:
/// applications send only what somebody has asked for.
async fn another_registry_learns_the_events() {
	let client = connect().await;
	let clone = client.clone();
	client.register_event::<StateChangedEvent>().await.unwrap();
	client.register_event::<CacheEvents>().await.unwrap();
	client.deregister_event::<CacheEvents>().await.unwrap();
	// The registry of at-spi2-core 2.60 never forgets what is deregistered, so only what the next
	// one is told shows whether the connection does.
	assert!(registered(&client).await.contains(&format!("{STATE_CHANGED}:")));

	for round in 0..3 {
		restart_registry(&client).await;
		let start = Instant::now();
		loop {
			let events = registered(&clone).await;
			if events == [format!("{STATE_CHANGED}:")] {
				break;
			}
			assert!(start.elapsed() < Duration::from_secs(5), "round {round}: {events:?}");
		}
	}

	// What is no longer wanted is not asked for again.
	clone.deregister_event::<StateChangedEvent>().await.unwrap();
	restart_registry(&client).await;
	std::thread::sleep(Duration::from_millis(300));
	assert!(registered(&client).await.is_empty());
}

fn on_every_runtime<F: Future<Output = ()>>(test: impl Fn() -> F) {
	future::block_on(test());
	#[cfg(feature = "tokio")]
	tokio::runtime::Runtime::new().unwrap().block_on(test());
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn registrations_are_heard() {
	on_every_runtime(a_registration_is_heard);
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn ready_is_no_error() {
	on_every_runtime(an_application_that_is_ready_is_no_error);
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn events_come_back_with_the_registry() {
	on_every_runtime(another_registry_learns_the_events);
}
