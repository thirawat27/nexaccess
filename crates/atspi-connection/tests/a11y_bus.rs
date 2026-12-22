//! Events and direct connections over a real accessibility bus.
//!
//! ```sh
//! dbus-run-session -- cargo test -p nexaccess-atspi-connection --test a11y_bus -- --ignored
//! ```

#![cfg(all(target_os = "linux", feature = "p2p", feature = "wrappers"))]

use atspi_proxies::{accessible::AccessibleProxy, search::Search, socket::SocketProxy, uncached};
use futures_lite::{future, StreamExt};
use nexaccess_atspi_connection::{
	common::{
		events::{
			object::{StateChangedEvent, TextChangedEvent},
			Event, ObjectEvents,
		},
		object_ref::ObjectRefOwned,
		InterfaceSet, MatchType, ObjectMatchRule, ObjectRef, Role, State, StateSet,
	},
	set_session_accessibility, AccessibilityConnection, P2P,
};
use std::{
	future::Future,
	os::unix::net::UnixListener,
	sync::{
		atomic::{AtomicBool, Ordering},
		Arc,
	},
	time::{Duration, Instant},
};
use zbus::{conn::Builder, interface, names::BusName, Connection, Guid, ObjectPath};

const ROOT: &str = "/org/a11y/atspi/accessible/root";

struct Application(String);

#[interface(name = "org.a11y.atspi.Application")]
impl Application {
	fn get_application_bus_address(&self) -> String {
		self.0.clone()
	}
}

/// An application that takes a moment to say where its socket is.
struct SlowApplication(String);

#[interface(name = "org.a11y.atspi.Application")]
impl SlowApplication {
	async fn get_application_bus_address(&self) -> String {
		let _: Option<()> = in_seconds(0.3).await;
		self.0.clone()
	}
}

struct Accessible(&'static str);

#[interface(name = "org.a11y.atspi.Accessible")]
impl Accessible {
	#[zbus(property)]
	fn name(&self) -> &str {
		self.0
	}
}

/// An application that says over which way it was asked for its name.
async fn application(bus: &str, directory: &std::path::Path, number: usize) -> Connection {
	let socket = directory.join(number.to_string());
	let listener = UnixListener::bind(&socket).unwrap();
	std::thread::spawn(move || {
		let mut connections = Vec::new();
		for stream in listener.incoming() {
			let connection = Builder::unix_stream(stream.unwrap())
				.server(Guid::generate())
				.p2p()
				.serve_at(ROOT, Accessible("directly"))
				.build();
			// Another test's connection may go away while it is reaching this application,
			// which must not keep the rest from reaching it.
			if let Ok(connection) = future::block_on(connection) {
				connections.push(connection);
			}
		}
	});
	Builder::address(bus)
		.serve_at(ROOT, Application(format!("unix:path={}", socket.display())))
		.serve_at(ROOT, Accessible("over the bus"))
		.build()
		.await
		.unwrap()
}

async fn wait_for(what: &str, condition: impl Fn() -> bool) {
	let start = Instant::now();
	while !condition() {
		assert!(start.elapsed() < Duration::from_secs(10), "waited too long for {what}");
		std::thread::sleep(Duration::from_millis(20));
	}
}

fn bus_name(connection: &Connection) -> BusName<'static> {
	connection.unique_name().unwrap().clone().into()
}

async fn peers_come_and_go() {
	set_session_accessibility(true).await.unwrap();
	let a11y = AccessibilityConnection::new().await.unwrap();
	let bus = {
		let session = Connection::session().await.unwrap();
		let proxy = atspi_bus(&session).await;
		proxy.call::<_, _, String>("GetAddress", &()).await.unwrap()
	};
	let directory = std::env::temp_dir().join(format!("nexaccess-{}", std::process::id()));
	std::fs::create_dir_all(&directory).unwrap();

	// Somebody who never answers must not keep the others from becoming peers.
	let _silent = Builder::address(bus.as_str()).build().await.unwrap();
	// Nor must somebody with a socket that nobody looks after.
	let stuck = directory.join("stuck");
	let _unattended = UnixListener::bind(&stuck).unwrap();
	let _stuck = Builder::address(bus.as_str())
		.serve_at(ROOT, Application(format!("unix:path={}", stuck.display())))
		.build()
		.await
		.unwrap();
	let first = application(&bus, &directory, 1).await;
	let second = application(&bus, &directory, 2).await;
	let (first_name, second_name) = (bus_name(&first), bus_name(&second));
	wait_for("both applications", || {
		a11y.get_peer(&first_name).is_some() && a11y.get_peer(&second_name).is_some()
	})
	.await;

	let root = a11y.bus_name_as_root_accessible(&first_name).await.unwrap();
	assert_eq!(root.name().await.unwrap(), "directly");
	let object: ObjectRefOwned = ObjectRef::new_owned(
		second.unique_name().unwrap().as_ref().to_owned(),
		ObjectPath::try_from(ROOT).unwrap(),
	);
	let object = a11y.object_as_accessible(&object).await.unwrap();
	assert_eq!(object.name().await.unwrap(), "directly");

	// A well-known name is one more way to the same peer, and moves between peers.
	let alias = BusName::try_from("org.example.Alias").unwrap();
	first.request_name("org.example.Alias").await.unwrap();
	wait_for("the name", || a11y.get_peer(&alias).is_some()).await;
	assert_eq!(a11y.get_peer(&alias).unwrap().unique_name().as_str(), first_name.as_str());
	first.release_name("org.example.Alias").await.unwrap();
	wait_for("the name to go", || a11y.get_peer(&alias).is_none()).await;
	assert!(a11y.get_peer(&first_name).is_some());
	assert!(a11y.get_peer(&second_name).is_some(), "releasing a name is no one else's business");

	// Someone new finds those who were there before, if they are in the registry; here nobody
	// registered, so this goes over the bus.
	let late = AccessibilityConnection::new().await.unwrap();
	assert!(late.get_peer(&first_name).is_none());
	let root = late.bus_name_as_root_accessible(&first_name).await.unwrap();
	assert_eq!(root.name().await.unwrap(), "over the bus");

	first.close().await.unwrap();
	wait_for("the application to leave", || a11y.get_peer(&first_name).is_none()).await;
	assert!(a11y.get_peer(&second_name).is_some());
	std::fs::remove_dir_all(directory).unwrap();
}

/// An application can take a name, and give one away, while it is still being reached.
async fn names_change_while_an_application_is_reached() {
	set_session_accessibility(true).await.unwrap();
	let a11y = AccessibilityConnection::new().await.unwrap();
	let bus = {
		let session = Connection::session().await.unwrap();
		let proxy = atspi_bus(&session).await;
		proxy.call::<_, _, String>("GetAddress", &()).await.unwrap()
	};
	let directory = std::env::temp_dir().join(format!("nexaccess-slow-{}", std::process::id()));
	std::fs::create_dir_all(&directory).unwrap();
	let quick = application(&bus, &directory, 1).await;
	let address = format!("unix:path={}", directory.join("1").display());
	let slow = Builder::address(bus.as_str())
		.serve_at(ROOT, SlowApplication(address))
		.build()
		.await
		.unwrap();
	let (kept, given_up) = ("org.example.Kept", "org.example.GivenUp");
	slow.request_name(given_up).await.unwrap();
	slow.release_name(given_up).await.unwrap();
	slow.request_name(kept).await.unwrap();

	let (slow_name, quick_name) = (bus_name(&slow), bus_name(&quick));
	wait_for("both applications", || {
		a11y.get_peer(&slow_name).is_some() && a11y.get_peer(&quick_name).is_some()
	})
	.await;
	let kept = BusName::try_from(kept).unwrap();
	wait_for("the name to be known", || a11y.get_peer(&kept).is_some()).await;
	let peer = a11y.get_peer(&kept).unwrap();
	assert_eq!(peer.unique_name().as_str(), slow_name.as_str());
	assert!(a11y.get_peer(&BusName::try_from(given_up).unwrap()).is_none());
	std::fs::remove_dir_all(directory).unwrap();
}

/// Names that come and go while a connection is being made must not keep it waiting.
async fn a_connection_is_made_on_a_busy_bus() {
	set_session_accessibility(true).await.unwrap();
	let bus = {
		let session = Connection::session().await.unwrap();
		let proxy = atspi_bus(&session).await;
		proxy.call::<_, _, String>("GetAddress", &()).await.unwrap()
	};
	let done = Arc::new(AtomicBool::new(false));
	let busy: Vec<_> = (0..4)
		.map(|number| {
			let (bus, done) = (bus.clone(), done.clone());
			std::thread::spawn(move || {
				future::block_on(async {
					let connection = Builder::address(bus.as_str()).build().await.unwrap();
					let name = format!("org.example.Busy{number}");
					while !done.load(Ordering::Relaxed) {
						connection.request_name(name.as_str()).await.unwrap();
						connection.release_name(name.as_str()).await.unwrap();
					}
				});
			})
		})
		.collect();
	let mut made = 0;
	for _ in 0..50 {
		let connection = async { Some(AccessibilityConnection::new().await.unwrap()) };
		if future::or(connection, in_seconds(5.0)).await.is_none() {
			break;
		}
		made += 1;
	}
	done.store(true, Ordering::Relaxed);
	for thread in busy {
		thread.join().unwrap();
	}
	assert_eq!(made, 50);
}

async fn atspi_bus(session: &Connection) -> zbus::Proxy<'_> {
	zbus::Proxy::new(session, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus")
		.await
		.unwrap()
}

/// Waits a moment for a state change from `sender`, and says which it was. Those of other tests come
/// in between.
async fn next_change(
	events: &mut (impl StreamExt<Item = Result<Event, nexaccess_atspi_connection::common::AtspiError>>
	          + Unpin),
	sender: &AccessibilityConnection,
) -> Option<State> {
	let sender = sender.connection().unique_name().unwrap().as_str();
	let next = async {
		loop {
			if let Some(Ok(Event::Object(ObjectEvents::StateChanged(event)))) = events.next().await {
				if event.item.name_as_str() == Some(sender) {
					return Some(event.state);
				}
			}
		}
	};
	let timeout = async {
		// No runtime in common, so no timer either.
		let (done, wait) = std::sync::mpsc::channel::<()>();
		let start = Instant::now();
		while start.elapsed() < Duration::from_millis(500) {
			let _ = wait.try_recv();
			future::yield_now().await;
		}
		drop(done);
		None
	};
	future::or(next, timeout).await
}

async fn events_start_and_stop() {
	set_session_accessibility(true).await.unwrap();
	let receiver = AccessibilityConnection::new().await.unwrap();
	let sender = AccessibilityConnection::new().await.unwrap();
	let event = |state| StateChangedEvent {
		item: ObjectRef::new_owned(
			sender.connection().unique_name().unwrap().as_ref().to_owned(),
			ObjectPath::try_from(ROOT).unwrap(),
		),
		state,
		enabled: true,
	};
	let mut events = Box::pin(receiver.event_stream());

	receiver.register_event::<StateChangedEvent>().await.unwrap();
	sender.send_event(event(State::Busy)).await.unwrap();
	assert_eq!(next_change(&mut events, &sender).await, Some(State::Busy));

	receiver.deregister_event::<StateChangedEvent>().await.unwrap();
	sender.send_event(event(State::Focused)).await.unwrap();
	assert_eq!(next_change(&mut events, &sender).await, None, "deregistered, so nothing should arrive");
}

struct Plug(std::sync::mpsc::Sender<String>);

#[interface(name = "org.a11y.atspi.Socket")]
impl Plug {
	fn embedded(&self, #[zbus(header)] header: zbus::message::Header<'_>, path: &str) {
		self.0.send(format!("{} {path}", header.signature())).unwrap();
	}
}

async fn a_socket_embeds_a_plug() {
	set_session_accessibility(true).await.unwrap();
	let socket = AccessibilityConnection::new().await.unwrap();
	let bus: String = {
		let session = Connection::session().await.unwrap();
		atspi_bus(&session).await.call("GetAddress", &()).await.unwrap()
	};
	let (sender, received) = std::sync::mpsc::channel();
	// Served from the start: zbus leaves a call unanswered that comes before it listens.
	let plug =
		Builder::address(bus.as_str()).serve_at(ROOT, Plug(sender)).build().await.unwrap();

	let proxy = SocketProxy::builder(socket.connection())
		.destination(bus_name(&plug))
		.build()
		.await
		.unwrap();
	proxy.embedded("/parent").await.unwrap();
	assert_eq!(received.try_recv().unwrap(), "s /parent");
}

/// An object in a tree that goes over two applications.
struct Part {
	name: &'static str,
	role: Role,
	parent: ObjectRefOwned,
	children: Vec<ObjectRefOwned>,
}

#[interface(name = "org.a11y.atspi.Accessible")]
impl Part {
	fn get_children(&self) -> Vec<ObjectRefOwned> {
		self.children.clone()
	}
	fn get_role(&self) -> Role {
		self.role
	}
	fn get_state(&self) -> StateSet {
		StateSet::empty()
	}
	fn get_interfaces(&self) -> InterfaceSet {
		InterfaceSet::empty()
	}
	#[zbus(property)]
	fn name(&self) -> &str {
		self.name
	}
	#[zbus(property)]
	fn parent(&self) -> ObjectRefOwned {
		self.parent.clone()
	}
}

/// As `WebKitGTK` in a Flatpak sandbox has it: the window names the web process by a well-known
/// name, and the web process knows itself by its unique name.
async fn a_page_of_another_process_is_found() {
	set_session_accessibility(true).await.unwrap();
	let a11y = AccessibilityConnection::new().await.unwrap();
	let bus = {
		let session = Connection::session().await.unwrap();
		let proxy = atspi_bus(&session).await;
		proxy.call::<_, _, String>("GetAddress", &()).await.unwrap()
	};
	let directory = std::env::temp_dir().join(format!("nexaccess-web-{}", std::process::id()));
	std::fs::create_dir_all(&directory).unwrap();
	let browser = application(&bus, &directory, 1).await;
	browser.object_server().remove::<Accessible, _>(ROOT).await.unwrap();
	let web = application(&bus, &directory, 2).await;
	web.object_server().remove::<Accessible, _>(ROOT).await.unwrap();
	let web_name = web.unique_name().unwrap().to_string();
	// Another one each time: the registry goes on listing a well-known name after its owner left.
	let well_known = format!("org.example.Sandboxed.WebProcess{}", web_name.replace([':', '.'], "-"));
	let well_known = well_known.as_str();
	web.request_name(well_known).await.unwrap();

	let object = |name: &str, path: &str| {
		ObjectRef::new_owned(
			BusName::try_from(name.to_owned()).unwrap(),
			ObjectPath::try_from(path.to_owned()).unwrap(),
		)
	};
	let browser_name = browser.unique_name().unwrap().to_string();
	let part = |name, role, parent, children| Part { name, role, parent, children };
	for (connection, path, part) in [
		(
			&browser,
			ROOT,
			part(
				"Browser",
				Role::Application,
				ObjectRefOwned::default(),
				vec![object(well_known, "/page"), object(&browser_name, "/status")],
			),
		),
		(
			&browser,
			"/status",
			part("Status", Role::Heading, object(&browser_name, ROOT), vec![]),
		),
		(
			&web,
			"/page",
			part(
				"Page",
				Role::DocumentWeb,
				object(&browser_name, ROOT),
				vec![object(&web_name, "/title")],
			),
		),
		(&web, "/title", part("Title", Role::Heading, object(&web_name, "/page"), vec![])),
	] {
		connection.object_server().at(path, part).await.unwrap();
	}

	let conn = a11y.connection();
	let root: AccessibleProxy = uncached::object(conn, &object(&browser_name, ROOT)).await.unwrap();
	let children = root.get_children().await.unwrap();
	assert_eq!(children[0].name_as_str(), Some(well_known));
	let page: AccessibleProxy = uncached::object(conn, &children[0]).await.unwrap();
	assert_eq!(page.name().await.unwrap(), "Page");
	// The well-known name leads to the direct connection as well.
	let by_name = BusName::try_from(well_known).unwrap();
	wait_for("the web process", || a11y.get_peer(&by_name).is_some()).await;
	let direct = a11y.object_as_accessible(&object(well_known, ROOT)).await.unwrap();
	assert_eq!(direct.name().await.unwrap(), "directly");

	let headings =
		Search::new(ObjectMatchRule::builder().roles(&[Role::Heading], MatchType::Any).build());
	let (title, status) = (object(&web_name, "/title"), object(&browser_name, "/status"));
	assert_eq!(headings.all(&root).await.unwrap(), [title.clone(), status.clone()]);
	// On the way up the page goes by its unique name, which the window does not know it by.
	assert_eq!(headings.after(&root, &title).await.unwrap(), std::slice::from_ref(&status));
	assert_eq!(headings.before(&root, &status).await.unwrap(), [title]);

	// The registry hands on the name an application gave it.
	for (connection, name) in [(&browser, browser_name.as_str()), (&web, well_known)] {
		let path = if name == well_known { "/page" } else { ROOT };
		connection
			.call_method(
				Some("org.a11y.atspi.Registry"),
				ROOT,
				Some("org.a11y.atspi.Socket"),
				"Embed",
				&((name, ObjectPath::try_from(path).unwrap()),),
			)
			.await
			.unwrap();
	}
	assert_eq!(a11y.find_by_name("Browser").await.unwrap(), [object(&browser_name, ROOT)]);
	assert_eq!(a11y.find_by_name("Page").await.unwrap(), [object(well_known, "/page")]);
	assert!(a11y.find_by_name("Nobody").await.unwrap().is_empty());
	let late = AccessibilityConnection::new().await.unwrap();
	assert!(late.get_peer(&bus_name(&browser)).is_some());
	assert!(late.get_peer(&bus_name(&web)).is_some(), "listed by its well-known name");

	browser.close().await.unwrap();
	web.close().await.unwrap();
	std::fs::remove_dir_all(directory).unwrap();
}

/// A client that asks an object something because of an event does not read events meanwhile.
async fn a_call_is_answered_while_many_events_wait() {
	const EVENTS: usize = 5000;
	set_session_accessibility(true).await.unwrap();
	let reader = AccessibilityConnection::new().await.unwrap();
	reader.register_event::<StateChangedEvent>().await.unwrap();
	let sender = AccessibilityConnection::new().await.unwrap();
	let mut events = std::pin::pin!(reader.event_stream());
	for _ in 0..EVENTS {
		sender.send_event(StateChangedEvent::default()).await.unwrap();
	}
	let root = reader.root_accessible_on_registry().await.unwrap();
	let answer = async { Some(root.get_children().await.is_ok()) };
	assert_eq!(future::or(answer, in_seconds(10.0)).await, Some(true));
	let mut read = 0;
	while read < EVENTS {
		let next = future::or(events.next(), in_seconds(10.0)).await;
		let Ok(Event::Object(ObjectEvents::StateChanged(event))) = next.expect("all events") else {
			continue;
		};
		// Those of other tests come in between.
		if Some(event.item.name_as_str().unwrap()) == sender.connection().unique_name().map(|n| n.as_str()) {
			read += 1;
		}
	}
}

/// Events that nobody reads take a limited amount of memory, and no call has to wait for them.
async fn unread_events_make_room() {
	const EVENTS: usize = 100;
	set_session_accessibility(true).await.unwrap();
	let reader = AccessibilityConnection::new().await.unwrap();
	reader.register_event::<TextChangedEvent>().await.unwrap();
	let sender = AccessibilityConnection::new().await.unwrap();
	let mut events = std::pin::pin!(reader.event_stream());
	let root = reader.root_accessible_on_registry().await.unwrap();
	for number in 0..EVENTS {
		let event = TextChangedEvent {
			start_pos: number.try_into().unwrap(),
			text: "x".repeat(1 << 20),
			..TextChangedEvent::default()
		};
		sender.send_event(event).await.unwrap();
		let answer = async { Some(root.get_children().await.is_ok()) };
		assert_eq!(future::or(answer, in_seconds(10.0)).await, Some(true));
	}

	// No error, which would end the loop of many clients: only the oldest are missing.
	let mut read = Vec::new();
	while read.last() != Some(&(EVENTS - 1)) {
		let next = future::or(events.next(), in_seconds(10.0)).await;
		let Some(Ok(Event::Object(ObjectEvents::TextChanged(event)))) = next else {
			panic!("after {read:?}");
		};
		read.push(usize::try_from(event.start_pos).unwrap());
	}
	assert!((60..=64).contains(&read.len()), "{read:?}");
	assert!(read.iter().copied().eq(read[0]..EVENTS), "{read:?}");
}

/// The connection does not wait for a stream that is gone, and a new one starts with new events.
async fn streams_come_and_go() {
	set_session_accessibility(true).await.unwrap();
	let reader = AccessibilityConnection::new().await.unwrap();
	reader.register_event::<StateChangedEvent>().await.unwrap();
	let sender = AccessibilityConnection::new().await.unwrap();
	let root = reader.root_accessible_on_registry().await.unwrap();
	for _ in 0..20 {
		let mut events = std::pin::pin!(reader.event_stream());
		let mut others = Box::pin(reader.event_stream());
		sender.send_event(StateChangedEvent::default()).await.unwrap();
		assert!(future::or(events.next(), in_seconds(10.0)).await.is_some());
		assert!(future::or(others.next(), in_seconds(10.0)).await.is_some());
		drop(others);
		for _ in 0..200 {
			sender.send_event(StateChangedEvent::default()).await.unwrap();
		}
		let answer = async { Some(root.get_children().await.is_ok()) };
		assert_eq!(future::or(answer, in_seconds(10.0)).await, Some(true));
	}
}

async fn in_seconds<T>(seconds: f64) -> Option<T> {
	let duration = Duration::from_secs_f64(seconds);
	let (sender, receiver) = std::sync::mpsc::channel::<std::task::Waker>();
	let start = Instant::now();
	std::thread::spawn(move || {
		std::thread::sleep(duration);
		receiver.try_iter().for_each(std::task::Waker::wake);
	});
	future::poll_fn(|cx| {
		if start.elapsed() >= duration {
			return std::task::Poll::Ready(None);
		}
		let _ = sender.send(cx.waker().clone());
		std::task::Poll::Pending
	})
	.await
}

fn on_every_runtime<F: Future<Output = ()>>(test: impl Fn() -> F) {
	future::block_on(test());
	#[cfg(feature = "tokio")]
	tokio::runtime::Runtime::new().unwrap().block_on(test());
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn applications_can_be_reached_directly() {
	on_every_runtime(peers_come_and_go);
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn a_name_taken_while_the_application_is_reached_is_known() {
	on_every_runtime(names_change_while_an_application_is_reached);
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn a_busy_bus_does_not_keep_a_connection_waiting() {
	on_every_runtime(a_connection_is_made_on_a_busy_bus);
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn events_can_be_registered_and_deregistered() {
	on_every_runtime(events_start_and_stop);
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn a_plug_learns_who_embeds_it() {
	on_every_runtime(a_socket_embeds_a_plug);
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn well_known_names_lead_to_the_page_of_another_process() {
	on_every_runtime(a_page_of_another_process_is_found);
}

#[test]
#[ignore = "needs a session bus with at-spi2-core"]
fn calls_are_answered_while_events_wait() {
	on_every_runtime(a_call_is_answered_while_many_events_wait);
}

#[test]
#[ignore = "needs a session bus with at-spi2-core"]
fn unread_events_take_limited_memory() {
	on_every_runtime(unread_events_make_room);
}

#[test]
#[ignore = "needs a session bus with at-spi2-core"]
fn a_stream_can_be_dropped_while_events_come() {
	on_every_runtime(streams_come_and_go);
}

/// The task that takes the events off the connection ends with the runtime it was started on.
#[cfg(feature = "tokio")]
#[test]
#[ignore = "needs a session bus with at-spi2-core"]
fn events_can_be_read_after_their_runtime_is_gone() {
	let (reader, sender) = future::block_on(async {
		set_session_accessibility(true).await.unwrap();
		let reader = AccessibilityConnection::new().await.unwrap();
		reader.register_event::<StateChangedEvent>().await.unwrap();
		(reader, AccessibilityConnection::new().await.unwrap())
	});
	let runtime = tokio::runtime::Runtime::new().unwrap();
	let mut events = Box::pin(runtime.block_on(async { reader.event_stream() }));
	drop(runtime);
	future::block_on(async {
		sender.send_event(StateChangedEvent::default()).await.unwrap();
		assert!(future::or(events.next(), in_seconds(10.0)).await.is_some());
	});
}
