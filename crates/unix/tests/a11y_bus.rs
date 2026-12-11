//! Runs an adapter against a real accessibility bus and reads it back the way a screen
//! reader does. Needs at-spi2-core and a session bus of its own, because it turns
//! accessibility on:
//!
//! ```sh
//! dbus-run-session -- cargo test -p nexaccess-unix --test a11y_bus -- --ignored
//! ```

#![cfg(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd"
))]

use accesskit::{
    Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId,
    Role, TreeId, TreeInfo, TreeUpdate,
};
use atspi::{
    MatchType, ObjectMatchRule, Role as AtspiRole, SortOrder, TreeTraversalType,
    proxy::{
        accessible::AccessibleProxy,
        action::ActionProxy,
        bus::{BusProxy, StatusProxy},
        collection::CollectionProxy,
        table::TableProxy,
        table_cell::TableCellProxy,
    },
};
use nexaccess_unix::Adapter;
use std::{
    future::Future,
    sync::Mutex,
    thread::sleep,
    time::{Duration, Instant},
};
use zbus::{Address, Connection, OwnedObjectPath, Proxy, connection::Builder};

const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const WINDOW: NodeId = NodeId(0);
const SLIDER: NodeId = NodeId(1);
const BUTTON: NodeId = NodeId(2);

type ObjectRef = (String, OwnedObjectPath);

struct Handler;

impl ActivationHandler for Handler {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let mut window = Node::new(Role::Window);
        window.set_label("Test window");
        window.set_children(vec![SLIDER, BUTTON]);
        let mut button = Node::new(Role::Button);
        button.set_label("OK");
        button.add_action(Action::Click);
        Some(TreeUpdate {
            nodes: vec![
                (WINDOW, window),
                (SLIDER, slider(3.0, "Medium")),
                (BUTTON, button),
            ],
            tree: Some(TreeInfo::new(WINDOW)),
            tree_id: TreeId::ROOT,
            focus: WINDOW,
        })
    }
}

impl ActionHandler for Handler {
    fn do_action(&mut self, _: ActionRequest) {}
}

impl DeactivationHandler for Handler {
    fn deactivate_accessibility(&mut self) {}
}

fn slider(value: f64, text: &str) -> Node {
    let mut node = Node::new(Role::Slider);
    node.set_label("Volume");
    node.set_numeric_value(value);
    node.set_value(text);
    node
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

/// Retry until `check` returns something: the adapter works on a thread of its own.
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

async fn children(conn: &Connection, (name, path): &ObjectRef) -> zbus::Result<Vec<ObjectRef>> {
    Proxy::new(
        conn,
        name.as_str(),
        path.as_str(),
        "org.a11y.atspi.Accessible",
    )
    .await?
    .call("GetChildren", &())
    .await
}

/// How many nodes the program has on the bus, not counting its root object.
async fn published_nodes(conn: &Connection, name: &str) -> usize {
    // The answer describes everything below the path, with the interfaces of each object.
    let xml = Proxy::new(
        conn,
        name,
        "/org/a11y/atspi/accessible",
        "org.freedesktop.DBus.Introspectable",
    )
    .await
    .unwrap()
    .introspect()
    .await
    .unwrap();
    let objects = xml
        .matches("<interface name=\"org.a11y.atspi.Accessible\">")
        .count();
    objects.checked_sub(1).expect("the root object is gone")
}

async fn value<T: serde::de::DeserializeOwned + zbus::Type>(
    conn: &Connection,
    (name, path): &ObjectRef,
    property: &str,
) -> zbus::Result<T> {
    Proxy::new(conn, name.as_str(), path.as_str(), "org.a11y.atspi.Value")
        .await?
        .get_property(property)
        .await
}

/// Turn accessibility on and connect to its bus.
async fn connect() -> Connection {
    let session = Builder::session().build().await.unwrap();
    StatusProxy::new(&session)
        .await
        .unwrap()
        .set_is_enabled(true)
        .await
        .unwrap();
    let address = BusProxy::new(&session)
        .await
        .unwrap()
        .get_address()
        .await
        .unwrap();
    let address: Address = address.as_str().try_into().unwrap();
    Builder::address(address).build().await.unwrap()
}

/// The window with this name, once it is there.
async fn window(conn: &Connection, wanted: &str) -> ObjectRef {
    let desktop = (REGISTRY.to_owned(), ROOT.try_into().unwrap());
    wait_for("the window", || async {
        for app in children(conn, &desktop).await.ok()? {
            for window in children(conn, &app).await.ok()? {
                if name(conn, &window).await.ok()? == wanted {
                    return Some(window);
                }
            }
        }
        None
    })
    .await
}

async fn name(conn: &Connection, (bus_name, path): &ObjectRef) -> zbus::Result<String> {
    AccessibleProxy::builder(conn)
        .destination(bus_name.as_str())
        .path(path.as_str())
        .build()
        .await?
        .name()
        .await
}

/// The tests share one process, and with it the application's object on the bus.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn adapter_is_readable_and_leaves_nothing_behind() {
    let _guard = ONE_AT_A_TIME.lock();
    block_on(async {
        let conn = connect().await;

        let mut adapter = Adapter::new(Handler, Handler, Handler);

        let window = window(&conn, "Test window").await;
        let name = window.0.clone();
        let nodes = wait_for("the window's children", || async {
            children(&conn, &window).await.ok().filter(|c| c.len() == 2)
        })
        .await;
        let slider_ref = &nodes[0];

        let text: String = value(&conn, slider_ref, "Text").await.unwrap();
        assert_eq!(text, "Medium");
        let number: f64 = value(&conn, slider_ref, "CurrentValue").await.unwrap();
        assert_eq!(number, 3.0);

        let (button_name, button_path) = &nodes[1];
        let actions = ActionProxy::builder(&conn)
            .destination(button_name.as_str())
            .path(button_path.as_str())
            .build()
            .await
            .unwrap();
        assert_eq!(actions.nactions().await.unwrap(), 1);

        adapter.update_if_active(|| TreeUpdate {
            nodes: vec![(SLIDER, slider(3.0, "Loud"))],
            tree: None,
            tree_id: TreeId::ROOT,
            focus: WINDOW,
        });
        let text: String = value(&conn, slider_ref, "Text").await.unwrap();
        assert_eq!(text, "Loud");

        assert_eq!(published_nodes(&conn, &name).await, 3);
        drop(adapter);
        wait_for("the nodes to leave the bus", || async {
            (published_nodes(&conn, &name).await == 0).then_some(())
        })
        .await;

        // The program is still there, and a new window works.
        let _adapter = Adapter::new(Handler, Handler, Handler);
        wait_for("the second window", || async {
            (published_nodes(&conn, &name).await == 3).then_some(())
        })
        .await;
    });
}

struct Table;

impl ActivationHandler for Table {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let node = |role, label: &str, children: &[u64]| {
            let mut node = Node::new(role);
            node.set_label(label);
            node.set_children(children.iter().copied().map(NodeId).collect::<Vec<_>>());
            node
        };
        let nodes = [
            (0, node(Role::Window, "Table window", &[1, 2, 3])),
            (1, node(Role::Heading, "First", &[])),
            (2, node(Role::Table, "", &[10, 11])),
            (3, node(Role::Heading, "Second", &[])),
            (10, node(Role::Row, "", &[20, 21])),
            (11, node(Role::Row, "", &[22, 23])),
            (20, node(Role::ColumnHeader, "Item", &[])),
            (21, node(Role::ColumnHeader, "Price", &[])),
            (22, node(Role::RowHeader, "Tea", &[])),
            (23, node(Role::Cell, "30", &[])),
        ];
        Some(TreeUpdate {
            nodes: nodes.map(|(id, node)| (NodeId(id), node)).into(),
            tree: Some(TreeInfo::new(WINDOW)),
            tree_id: TreeId::ROOT,
            focus: WINDOW,
        })
    }
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn tables_and_searches_work_over_the_bus() {
    let _guard = ONE_AT_A_TIME.lock();
    block_on(async {
        let conn = connect().await;
        let _adapter = Adapter::new(Table, Handler, Handler);
        let window = window(&conn, "Table window").await;
        let nodes = wait_for("the window's children", || async {
            children(&conn, &window).await.ok().filter(|c| c.len() == 3)
        })
        .await;
        let (bus_name, table_path) = &nodes[1];
        let names = async |found: Vec<atspi::ObjectRefOwned>| {
            let mut names = Vec::new();
            for object in found {
                let path = object.path_as_str().try_into().unwrap();
                names.push(name(&conn, &(bus_name.clone(), path)).await.unwrap());
            }
            names
        };

        let table = TableProxy::builder(&conn)
            .destination(bus_name.as_str())
            .path(table_path.as_str())
            .build()
            .await
            .unwrap();
        assert_eq!(table.nrows().await.unwrap(), 2);
        assert_eq!(table.ncolumns().await.unwrap(), 2);
        assert_eq!(table.get_column_description(1).await.unwrap(), "Price");
        assert!(table.summary().await.unwrap().is_null());
        let cell = table.get_accessible_at(1, 1).await.unwrap();

        let cell = TableCellProxy::builder(&conn)
            .destination(bus_name.as_str())
            .path(cell.path_as_str())
            .build()
            .await
            .unwrap();
        assert_eq!(cell.position().await.unwrap(), (1, 1));
        assert_eq!(
            cell.table().await.unwrap().path_as_str(),
            table_path.as_str()
        );
        let headers = cell.get_column_header_cells().await.unwrap();
        assert_eq!(names(headers).await, ["Price"]);
        let headers = cell.get_row_header_cells().await.unwrap();
        assert_eq!(names(headers).await, ["Tea"]);

        let collection = CollectionProxy::builder(&conn)
            .destination(bus_name.as_str())
            .path(window.1.as_str())
            .build()
            .await
            .unwrap();
        let headings = || {
            ObjectMatchRule::builder()
                .roles(&[AtspiRole::Heading], MatchType::Any)
                .build()
        };
        let found = collection
            .get_matches(headings(), SortOrder::ReverseCanonical, 0, true)
            .await
            .unwrap();
        assert_eq!(names(found).await, ["Second", "First"]);
        let found = collection
            .get_matches_from(
                table_path,
                headings(),
                SortOrder::Canonical,
                TreeTraversalType::Inorder,
                1,
                true,
            )
            .await
            .unwrap();
        assert_eq!(names(found).await, ["Second"]);
    });
}
