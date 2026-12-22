//! A screen reader can ask an application something as soon as it hears of it. Needs at-spi2-core
//! and a session bus of its own, which takes the place of the accessibility bus here:
//!
//! ```sh
//! dbus-run-session -- cargo test -p nexaccess-unix --test early_calls -- --ignored
//! ```

#![cfg(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd"
))]

use accesskit::{
    ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId, Role, TreeId,
    TreeInfo, TreeUpdate,
};
use atspi::proxy::bus::StatusProxy;
use nexaccess_unix::Adapter;
use std::{
    env,
    future::Future,
    sync::mpsc::{Sender, channel},
    thread,
    time::Duration,
};
use zbus::{Connection, OwnedObjectPath, Proxy, connection::Builder, fdo::DBusProxy, interface};

const ROOT: &str = "/org/a11y/atspi/accessible/root";

struct Handler;

impl ActivationHandler for Handler {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        Some(TreeUpdate {
            nodes: vec![(NodeId(0), Node::new(Role::Window))],
            tree: Some(TreeInfo::new(NodeId(0))),
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        })
    }
}

impl ActionHandler for Handler {
    fn do_action(&mut self, _: ActionRequest) {}
}

impl DeactivationHandler for Handler {
    fn deactivate_accessibility(&mut self) {}
}

/// Asks the application for what a screen reader wants to know before it answers that it is
/// embedded.
struct Registry {
    reader: Connection,
    answers: Sender<(&'static str, zbus::Result<()>)>,
}

#[interface(name = "org.a11y.atspi.Socket")]
impl Registry {
    async fn embed(
        &self,
        plug: (String, OwnedObjectPath),
        #[zbus(connection)] registry: &Connection,
    ) -> (String, OwnedObjectPath) {
        let desktop = (registry.unique_name().unwrap().to_string(), ROOT.try_into().unwrap());
        for (interface, method) in [
            ("org.a11y.atspi.Accessible", "GetRole"),
            ("org.a11y.atspi.Accessible", "GetChildren"),
            ("org.a11y.atspi.Cache", "GetItems"),
        ] {
            let path = if method == "GetItems" { "/org/a11y/atspi/cache" } else { ROOT };
            let answer = self
                .reader
                .call_method(Some(plug.0.as_str()), path, Some(interface), method, &())
                .await;
            self.answers.send((method, answer.map(drop))).unwrap();
        }
        let accessible = Proxy::new(&self.reader, plug.0, ROOT, "org.a11y.atspi.Accessible")
            .await
            .unwrap();
        let parent = accessible.get_property::<(String, OwnedObjectPath)>("Parent").await;
        assert_eq!(parent.as_ref(), Ok(&desktop));
        self.answers.send(("Parent", parent.map(drop))).unwrap();
        desktop
    }
}

#[cfg(not(feature = "tokio"))]
fn block_on<F: Future>(future: F) -> F::Output {
    zbus::block_on(future)
}

#[cfg(feature = "tokio")]
fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn an_application_answers_as_soon_as_it_is_known() {
    // SAFETY: this is the only test here, and nothing else runs yet.
    unsafe {
        env::set_var("AT_SPI_BUS_ADDRESS", env::var("DBUS_SESSION_BUS_ADDRESS").unwrap());
    }
    let (answers, received) = channel();
    let (stop, stopped) = channel::<()>();
    let (ready, is_ready) = channel();
    let registry = thread::spawn(move || {
        block_on(async {
            let reader = Builder::session().build().await.unwrap();
            let _registry = Builder::session()
                .serve_at(ROOT, Registry { reader, answers })
                .name("org.a11y.atspi.Registry")
                .build()
                .await
                .unwrap();
            let session = Builder::session().build().await.unwrap();
            let status = StatusProxy::new(&session).await.unwrap();
            status.set_is_enabled(true).await.unwrap();
            ready.send(()).unwrap();
            // Each call lets the other connections go on.
            let bus = DBusProxy::new(&session).await.unwrap();
            while stopped.try_recv().is_err() {
                bus.get_id().await.unwrap();
                thread::sleep(Duration::from_millis(1));
            }
        })
    });
    is_ready.recv().unwrap();

    let _adapter = Adapter::new(Handler, Handler, Handler);
    for _ in 0..4 {
        let (method, answer) = received.recv_timeout(Duration::from_secs(10)).expect("an answer");
        assert!(answer.is_ok(), "{method}: {answer:?}");
    }
    stop.send(()).unwrap();
    registry.join().unwrap();
}
