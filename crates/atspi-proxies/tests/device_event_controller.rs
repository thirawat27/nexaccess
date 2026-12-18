//! The device event methods as the at-spi2-core registry (2.56) declares them.

use nexaccess_atspi_proxies::device_event_controller::{
	DeviceEvent, DeviceEventControllerProxy, EventListenerMode, EventType, KeystrokeListener,
	ReceivedDeviceEvent,
};
use std::net::{TcpListener, TcpStream};
use zbus::{Connection, Guid, ObjectPath, OwnedObjectPath, connection::Builder, interface};

/// `(souua(iisi)u(bbb))`, as the registry sends it.
type WireListener =
	(String, OwnedObjectPath, u32, u32, Vec<(i32, i32, String, i32)>, u32, (bool, bool, bool));

const PATH: &str = "/org/a11y/atspi/registry/deviceeventcontroller";

struct Registry;

#[interface(name = "org.a11y.atspi.DeviceEventController")]
impl Registry {
	fn register_keystroke_listener(
		&self,
		_listener: ObjectPath<'_>,
		_keys: Vec<(i32, i32, String, i32)>,
		_mask: u32,
		types: u32,
		_mode: (bool, bool, bool),
	) -> bool {
		types == 3
	}

	fn get_keystroke_listeners(&self) -> Vec<WireListener> {
		vec![(
			":1.7".into(),
			ObjectPath::try_from("/org/a11y/atspi/listeners/1").unwrap().into(),
			0,
			3,
			vec![(38, 97, "a".into(), 0)],
			4,
			(true, false, false),
		)]
	}

	/// The registry takes signed `hw_code` and `modifiers` here, whatever its introspection data says.
	fn notify_listeners_sync(&self, event: (u32, i32, i32, i32, i32, String, bool)) -> bool {
		event == (0, 97, 38, 4, 1000, "a".into(), true)
	}
}

/// What an assistive technology serves for the registry to call.
struct Listener;

#[interface(name = "org.a11y.atspi.DeviceEventListener")]
impl Listener {
	fn notify_event(&self, event: ReceivedDeviceEvent<'_>) -> bool {
		event.event_type == EventType::KeyPressed && event.hw_code == 38 && event.modifiers == 4
	}
}

async fn pair<T: zbus::object_server::Interface>(path: &str, iface: T) -> (Connection, Connection) {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let address = listener.local_addr().unwrap();
	let client = TcpStream::connect(address).unwrap();
	let (server, _) = listener.accept().unwrap();
	let server =
		Builder::tcp_stream(server).server(Guid::generate()).p2p().serve_at(path, iface).build();
	let client = Builder::tcp_stream(client).p2p().build();
	futures_lite::future::try_zip(server, client).await.unwrap()
}

fn key_a() -> DeviceEvent<'static> {
	DeviceEvent {
		event_type: EventType::KeyPressed,
		id: 97,
		hw_code: 38,
		modifiers: 4,
		timestamp: 1000,
		event_string: "a",
		is_text: true,
	}
}

#[tokio::test]
async fn the_registry_takes_device_events_as_uiiiisb() {
	let (_server, client) = pair(PATH, Registry).await;
	let proxy = DeviceEventControllerProxy::builder(&client)
		.destination("org.a11y.atspi.Registry")
		.build()
		.await
		.unwrap();
	assert!(proxy.notify_listeners_sync(&key_a()).await.unwrap());
}

#[tokio::test]
async fn a_listener_reads_the_device_events_the_registry_sends() {
	let path = "/org/a11y/atspi/listeners/1";
	let (_server, client) = pair(path, Listener).await;
	// Sent as the registry (at-spi2-core 2.56) sends it.
	let reply = client
		.call_method(
			None::<&str>,
			path,
			Some("org.a11y.atspi.DeviceEventListener"),
			"NotifyEvent",
			&((0u32, 97i32, 38u32, 4u32, 1000i32, "a", true),),
		)
		.await
		.unwrap();
	assert!(reply.body().deserialize::<bool>().unwrap());
}

#[tokio::test]
async fn the_types_are_a_set_of_bits() {
	{
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let address = listener.local_addr().unwrap();
		let client = TcpStream::connect(address).unwrap();
		let (server, _) = listener.accept().unwrap();
		let server = Builder::tcp_stream(server)
			.server(Guid::generate())
			.p2p()
			.serve_at(PATH, Registry)
			.build();
		let client = Builder::tcp_stream(client).p2p().build();
		let (_server, client) = futures_lite::future::try_zip(server, client).await.unwrap();

		let proxy = DeviceEventControllerProxy::builder(&client)
			.destination("org.a11y.atspi.Registry")
			.build()
			.await
			.unwrap();
		let listener = ObjectPath::try_from("/org/a11y/atspi/listeners/1").unwrap();
		let mode = EventListenerMode { synchronous: false, preemptive: false, global: false };
		let both = 1 << EventType::KeyPressed as u32 | 1 << EventType::KeyReleased as u32;
		assert!(
			proxy.register_keystroke_listener_types(&listener, &[], 0, both, &mode).await.unwrap()
		);
		#[allow(deprecated)]
		let old = proxy
			.register_keystroke_listener(
				&listener,
				&[],
				0,
				&[EventType::KeyPressed, EventType::KeyReleased],
				&mode,
			)
			.await;
		assert!(old.is_err(), "the registry does not take a list: {old:?}");
	}
}

#[tokio::test]
async fn the_keystroke_listeners_can_be_listed() {
	let (_server, client) = pair(PATH, Registry).await;
	let proxy = DeviceEventControllerProxy::builder(&client)
		.destination("org.a11y.atspi.Registry")
		.build()
		.await
		.unwrap();
	let listeners = proxy.get_keystroke_listeners().await.unwrap();
	assert_eq!(
		listeners,
		vec![KeystrokeListener {
			bus_name: ":1.7".into(),
			path: ObjectPath::try_from("/org/a11y/atspi/listeners/1").unwrap().into(),
			listener_type: 0,
			types: 3,
			keys: vec![(38, 97, "a".into(), 0)],
			mask: 4,
			mode: EventListenerMode { synchronous: true, preemptive: false, global: false },
		}]
	);
}
