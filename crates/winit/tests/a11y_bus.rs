//! Opens a winit window and reads it back from a real accessibility bus, the way a screen reader
//! does. Needs an X server, at-spi2-core and a session bus of its own, because it turns
//! accessibility on:
//!
//! ```sh
//! xvfb-run -a dbus-run-session -- cargo test -p nexaccess-winit --test a11y_bus -- --ignored
//! ```

#![cfg(all(
    feature = "accesskit_unix",
    any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    )
))]

use accesskit::{Action, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use atspi::{
    CoordType,
    proxy::{
        accessible::AccessibleProxy,
        action::ActionProxy,
        bus::{BusProxy, StatusProxy},
        component::ComponentProxy,
    },
};
use nexaccess_winit::{Adapter, Event, WindowEvent as AccessEvent};
use std::{
    future::Future,
    sync::mpsc::{Receiver, Sender, channel},
    thread::{sleep, spawn},
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    platform::x11::EventLoopBuilderExtX11,
    window::{Window, WindowId},
};
use zbus::{Address, Connection, OwnedObjectPath, Proxy, connection::Builder};

const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const TITLE: &str = "nexaccess-winit test";
const WINDOW: NodeId = NodeId(0);
const BUTTON: NodeId = NodeId(1);

type ObjectRef = (String, OwnedObjectPath);

enum Message {
    Access(Event),
    /// The program gives its button another name.
    Rename(&'static str),
    Resize(PhysicalSize<u32>),
    Quit,
}

impl From<Event> for Message {
    fn from(event: Event) -> Self {
        Self::Access(event)
    }
}

fn tree(button: &str) -> TreeUpdate {
    let mut window = Node::new(Role::Window);
    window.set_label(TITLE);
    window.set_children(vec![BUTTON]);
    let mut node = Node::new(Role::Button);
    node.set_label(button);
    node.set_bounds(Rect::new(10.0, 20.0, 110.0, 50.0));
    node.add_action(Action::Click);
    TreeUpdate {
        nodes: vec![(WINDOW, window), (BUTTON, node)],
        tree: Some(TreeInfo::new(WINDOW)),
        tree_id: TreeId::ROOT,
        focus: BUTTON,
    }
}

/// A program as in the documentation of [`Adapter::with_event_loop_proxy`].
struct Program {
    proxy: EventLoopProxy<Message>,
    window: Option<(Window, Adapter)>,
    label: &'static str,
    seen: Sender<AccessEvent>,
}

impl ApplicationHandler<Message> for Program {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attributes = Window::default_attributes()
            .with_title(TITLE)
            .with_visible(false);
        let window = event_loop.create_window(attributes).unwrap();
        let adapter = Adapter::with_event_loop_proxy(event_loop, &window, self.proxy.clone());
        window.set_visible(true);
        self.window = Some((window, adapter));
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some((window, adapter)) = &mut self.window {
            adapter.process_event(window, &event);
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, message: Message) {
        let Some((window, adapter)) = &mut self.window else {
            return;
        };
        match message {
            Message::Access(event) => {
                assert_eq!(event.window_id, window.id());
                if event.window_event == AccessEvent::InitialTreeRequested {
                    adapter.update_if_active(|| tree(self.label));
                }
                _ = self.seen.send(event.window_event);
            }
            Message::Rename(label) => {
                self.label = label;
                adapter.update_if_active(|| tree(label));
            }
            Message::Resize(size) => _ = window.request_inner_size(size),
            Message::Quit => {
                self.window = None;
                event_loop.exit();
            }
        }
    }
}

/// Retry until `check` returns something: the window and the adapter work on threads of their own.
async fn wait_for<T, F: Future<Output = Option<T>>>(what: &str, mut check: impl FnMut() -> F) -> T {
    let start = Instant::now();
    loop {
        if let Some(result) = check().await {
            return result;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out waiting for {what}"
        );
        sleep(Duration::from_millis(50));
    }
}

/// Turn accessibility on and connect to its bus.
async fn connect() -> Connection {
    let session = Builder::session().build().await.unwrap();
    let status = StatusProxy::new(&session).await.unwrap();
    status.set_is_enabled(true).await.unwrap();
    let bus = BusProxy::new(&session).await.unwrap();
    let address = bus.get_address().await.unwrap();
    let address: Address = address.as_str().try_into().unwrap();
    Builder::address(address).build().await.unwrap()
}

async fn children(conn: &Connection, (name, path): &ObjectRef) -> zbus::Result<Vec<ObjectRef>> {
    let interface = "org.a11y.atspi.Accessible";
    Proxy::new(conn, name.as_str(), path.as_str(), interface)
        .await?
        .call("GetChildren", &())
        .await
}

async fn accessible<'a>(
    conn: &Connection,
    (name, path): &'a ObjectRef,
) -> zbus::Result<AccessibleProxy<'a>> {
    AccessibleProxy::builder(conn)
        .destination(name.as_str())
        .path(path.as_str())
        // The name changes.
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
}

/// The first child of the desktop's programs that has this name, once it is there.
async fn window(conn: &Connection) -> ObjectRef {
    let desktop = (REGISTRY.to_owned(), ROOT.try_into().unwrap());
    wait_for("the window", || async {
        for app in children(conn, &desktop).await.ok()? {
            for window in children(conn, &app).await.ok()? {
                if accessible(conn, &window).await.ok()?.name().await.ok()? == TITLE {
                    return Some(window);
                }
            }
        }
        None
    })
    .await
}

async fn read_the_window(proxy: &EventLoopProxy<Message>, seen: Receiver<AccessEvent>) {
    let conn = connect().await;
    let window = window(&conn).await;
    let first = seen.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(first, AccessEvent::InitialTreeRequested);

    let button = wait_for("the button", || async {
        children(&conn, &window).await.ok()?.into_iter().next()
    })
    .await;
    let node = accessible(&conn, &button).await.unwrap();
    assert_eq!(node.name().await.unwrap(), "Play");

    // An update of the program arrives.
    _ = proxy.send_event(Message::Rename("Pause"));
    wait_for("the new name", || async {
        (node.name().await.ok()? == "Pause").then_some(())
    })
    .await;

    // What the screen reader asks for arrives in the event loop.
    let action = ActionProxy::builder(&conn)
        .destination(button.0.as_str())
        .path(button.1.as_str())
        .build()
        .await
        .unwrap();
    assert!(action.do_action(0).await.unwrap());
    match seen.recv_timeout(Duration::from_secs(10)).unwrap() {
        AccessEvent::ActionRequested(request) => {
            assert_eq!(request.action, Action::Click);
            assert_eq!(request.target_node, BUTTON);
        }
        other => panic!("{other:?} instead of the click"),
    }

    // `process_event` hands on the size of the window.
    let component = ComponentProxy::builder(&conn)
        .destination(window.0.as_str())
        .path(window.1.as_str())
        .build()
        .await
        .unwrap();
    _ = proxy.send_event(Message::Resize(PhysicalSize::new(432, 321)));
    wait_for("the new size", || async {
        let (_, _, width, height) = component.get_extents(CoordType::Window).await.ok()?;
        ((width, height) == (432, 321)).then_some(())
    })
    .await;
}

#[test]
#[ignore = "needs an X server, at-spi2-core and its own session bus"]
fn a_window_is_readable_and_hands_on_requests() {
    let mut builder = EventLoop::<Message>::with_user_event();
    // Tests don't run on the main thread.
    let event_loop = builder.with_x11().with_any_thread(true).build().unwrap();
    let proxy = event_loop.create_proxy();
    let (sender, seen) = channel();
    let mut program = Program {
        proxy: proxy.clone(),
        window: None,
        label: "Play",
        seen: sender,
    };
    let reader = spawn(move || {
        /// Ends the event loop also when the reader panics.
        struct Quit(EventLoopProxy<Message>);
        impl Drop for Quit {
            fn drop(&mut self) {
                _ = self.0.send_event(Message::Quit);
            }
        }
        let quit = Quit(proxy);
        zbus::block_on(read_the_window(&quit.0, seen));
    });
    event_loop.run_app(&mut program).unwrap();
    reader.join().unwrap();
}
