//! The accessibility bus, and what runs on it, can go away and come back while an application runs.
//! Needs at-spi2-core and a session bus of its own, whose accessibility bus it ends:
//!
//! ```sh
//! dbus-run-session -- cargo test -p nexaccess-unix --test recovery -- --ignored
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
use atspi::proxy::bus::{BusProxy, StatusProxy};
use nexaccess_unix::Adapter;
use std::{
    future::Future,
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};
use zbus::{Address, Connection, OwnedObjectPath, Proxy, connection::Builder, fdo::DBusProxy};

const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";

type ObjectRef = (String, OwnedObjectPath);

struct Handler;

impl ActivationHandler for Handler {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let mut window = Node::new(Role::Window);
        window.set_label("Recovery");
        window.set_children(vec![NodeId(1)]);
        let mut button = Node::new(Role::Button);
        button.set_label("OK");
        Some(TreeUpdate {
            nodes: vec![(NodeId(0), window), (NodeId(1), button)],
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

/// Turn accessibility on, as a screen reader does when it starts, and connect to its bus.
async fn connect() -> Connection {
    let session = Builder::session().build().await.unwrap();
    let status = StatusProxy::new(&session).await.unwrap();
    status.set_is_enabled(true).await.unwrap();
    let address = BusProxy::new(&session).await.unwrap().get_address().await.unwrap();
    let address: Address = address.as_str().try_into().unwrap();
    Builder::address(address).build().await.unwrap()
}

async fn ask<T: serde::de::DeserializeOwned + zbus::Type>(
    conn: &Connection,
    (name, path): &ObjectRef,
    method: &str,
) -> zbus::Result<T> {
    Proxy::new(conn, name.as_str(), path.as_str(), "org.a11y.atspi.Accessible")
        .await?
        .call(method, &())
        .await
}

/// The applications that have a window with a child, which are those that can be read.
async fn applications(conn: &Connection) -> zbus::Result<Vec<ObjectRef>> {
    let desktop = (REGISTRY.to_owned(), ROOT.try_into().unwrap());
    let mut found = Vec::new();
    for application in ask::<Vec<ObjectRef>>(conn, &desktop, "GetChildren").await? {
        for window in ask::<Vec<ObjectRef>>(conn, &application, "GetChildren").await? {
            if !ask::<Vec<ObjectRef>>(conn, &window, "GetChildren").await?.is_empty() {
                found.push(application.clone());
            }
        }
    }
    Ok(found)
}

async fn wait_for_the_application(conn: &Connection, when: &str) -> ObjectRef {
    let start = Instant::now();
    loop {
        let found = applications(conn).await;
        if let Ok([application]) = found.as_deref() {
            return application.clone();
        }
        assert!(start.elapsed() < Duration::from_secs(10), "{when}: {found:?}");
        sleep(Duration::from_millis(50));
    }
}

async fn end_process_of(conn: &Connection, name: &str) {
    let bus = DBusProxy::new(conn).await.unwrap();
    let pid = bus.get_connection_unix_process_id(name.try_into().unwrap()).await.unwrap();
    assert!(Command::new("kill").args(["-9", &pid.to_string()]).status().unwrap().success());
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn an_application_comes_back_with_the_registry_and_with_the_bus() {
    block_on(async {
        let conn = connect().await;
        let _adapter = Adapter::new(Handler, Handler, Handler);
        wait_for_the_application(&conn, "at the start").await;

        end_process_of(&conn, REGISTRY).await;
        let application = wait_for_the_application(&conn, "with another registry").await;
        // It is known once, and knows the new registry.
        let bus = DBusProxy::new(&conn).await.unwrap();
        let registry = bus.get_name_owner(REGISTRY.try_into().unwrap()).await.unwrap();
        let parent: ObjectRef =
            Proxy::new(&conn, application.0, ROOT, "org.a11y.atspi.Accessible")
                .await
                .unwrap()
                .get_property("Parent")
                .await
                .unwrap();
        assert_eq!(parent.0, registry.to_string());

        end_process_of(&conn, "org.freedesktop.DBus").await;
        conn.closed().await;
        // The launcher may need a moment to notice.
        sleep(Duration::from_secs(1));
        let conn = connect().await;
        wait_for_the_application(&conn, "with another bus").await;
    });
}
