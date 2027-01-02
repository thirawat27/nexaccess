//! The accessibility bus can be there later than it is said to be. Needs a session bus of its own,
//! on which the test takes the place of at-spi2-core:
//!
//! ```sh
//! dbus-run-session -- cargo test -p nexaccess-unix --test late_bus -- --ignored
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
use nexaccess_unix::Adapter;
use std::{
    env,
    future::Future,
    sync::mpsc::{Sender, channel},
    thread::sleep,
    time::{Duration, Instant},
};
use zbus::{Connection, OwnedObjectPath, connection::Builder, fdo, interface};

const ROOT: &str = "/org/a11y/atspi/accessible/root";
const BUS: &str = "/org/a11y/bus";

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

struct Registry(Sender<()>);

#[interface(name = "org.a11y.atspi.Socket")]
impl Registry {
    fn embed(
        &self,
        _plug: (String, OwnedObjectPath),
        #[zbus(connection)] registry: &Connection,
    ) -> (String, OwnedObjectPath) {
        self.0.send(()).unwrap();
        (registry.unique_name().unwrap().to_string(), ROOT.try_into().unwrap())
    }
}

/// Says where the bus is, and for the first calls where it is not.
struct Launcher {
    wrong_answers: usize,
}

#[interface(name = "org.a11y.Bus")]
impl Launcher {
    fn get_address(&mut self) -> String {
        if self.wrong_answers > 0 {
            self.wrong_answers -= 1;
            return "unix:path=/nonexistent/at-spi/bus".into();
        }
        env::var("DBUS_SESSION_BUS_ADDRESS").unwrap()
    }
}

/// `None` is a property that can't be read.
struct Status(Option<bool>);

#[interface(name = "org.a11y.Status")]
impl Status {
    #[zbus(property)]
    fn is_enabled(&self) -> fdo::Result<bool> {
        self.0.ok_or_else(|| fdo::Error::Failed("not now".into()))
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
#[ignore = "needs its own session bus"]
fn an_application_does_not_give_up_on_the_bus() {
    block_on(async {
        let (embeds, embedded) = channel();
        let desktop = Builder::session()
            .serve_at(ROOT, Registry(embeds))
            .serve_at(BUS, Launcher { wrong_answers: 2 })
            .serve_at(BUS, Status(Some(false)))
            .name("org.a11y.atspi.Registry")
            .name("org.a11y.Bus")
            .build()
            .await
            .unwrap();
        let bus = fdo::DBusProxy::new(&desktop).await.unwrap();
        // Each call lets the other connections go on.
        let wait = async |time: Duration| {
            let start = Instant::now();
            while start.elapsed() < time {
                if embedded.try_recv().is_ok() {
                    return true;
                }
                bus.get_id().await.unwrap();
                sleep(Duration::from_millis(5));
            }
            false
        };
        let status = desktop.object_server().interface::<_, Status>(BUS).await.unwrap();
        let _adapter = Adapter::new(Handler, Handler, Handler);
        assert!(!wait(Duration::from_secs(1)).await, "on the bus though nobody asked for it");

        // Something goes wrong once while the property is read.
        status.get_mut().await.0 = None;
        fdo::Properties::properties_changed(
            status.signal_emitter(),
            "org.a11y.Status".try_into().unwrap(),
            Default::default(),
            (&["IsEnabled"]).into(),
        )
        .await
        .unwrap();
        assert!(!wait(Duration::from_secs(1)).await, "on the bus though nobody asked for it");

        status.get_mut().await.0 = Some(true);
        status.get().await.is_enabled_changed(status.signal_emitter()).await.unwrap();
        // The first two addresses are wrong.
        assert!(wait(Duration::from_secs(10)).await, "never on the bus");

        // To hear again what is known already is no reason to leave the bus and come back.
        status.get().await.is_enabled_changed(status.signal_emitter()).await.unwrap();
        assert!(!wait(Duration::from_secs(2)).await, "on the bus twice");
    });
}
