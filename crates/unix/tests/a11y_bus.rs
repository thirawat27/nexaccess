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
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId,
    Rect, Role, TreeId, TreeInfo, TreeUpdate,
};
use atspi::{
    CoordType, Granularity, MatchType, ObjectMatchRule, Role as AtspiRole, SortOrder, TreeTraversalType,
    proxy::{
        accessible::AccessibleProxy,
        action::ActionProxy,
        bus::{BusProxy, StatusProxy},
        collection::CollectionProxy,
        component::ComponentProxy,
        editable_text::EditableTextProxy,
        hyperlink::HyperlinkProxy,
        hypertext::HypertextProxy,
        search::Search,
        table::TableProxy,
        table_cell::TableCellProxy,
        text::TextProxy,
        uncached,
    },
};
use nexaccess_unix::{Adapter, Clipboard, set_clipboard};
use std::{
    future::Future,
    sync::{Arc, Mutex},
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
        assert_eq!(actions.n_actions().await.unwrap(), 1);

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
        assert_eq!(table.n_rows().await.unwrap(), 2);
        assert_eq!(table.n_columns().await.unwrap(), 2);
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

        // Going through the objects one by one finds the same as the adapter does itself.
        let object = |path: &OwnedObjectPath| {
            let path = path.as_str().to_owned();
            atspi::ObjectRef::new_owned(
                zbus::names::BusName::try_from(bus_name.clone()).unwrap(),
                zbus::ObjectPath::try_from(path).unwrap(),
            )
        };
        let root: AccessibleProxy = uncached::object(&conn, &object(&window.1)).await.unwrap();
        let table = object(table_path);
        for rule in [headings(), ObjectMatchRule::default()] {
            for limit in [0, 1, 3] {
                let search = Search::new(rule.clone()).limit(limit);
                let by_hand = search.clone().without_collection();
                let found = search.all(&root).await.unwrap();
                assert!(!found.is_empty());
                assert_eq!(found, by_hand.all(&root).await.unwrap());
                for current in [&table, &object(&nodes[0].1), &object(&nodes[2].1)] {
                    let after = search.after(&root, current).await.unwrap();
                    assert_eq!(after, by_hand.after(&root, current).await.unwrap());
                    let before = search.before(&root, current).await.unwrap();
                    assert_eq!(before, by_hand.before(&root, current).await.unwrap());
                }
            }
        }
    });
}

struct Text;

impl ActivationHandler for Text {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let node = |role, children: &[u64]| {
            let mut node = Node::new(role);
            node.set_children(children.iter().copied().map(NodeId).collect::<Vec<_>>());
            node
        };
        let run = |text: &str| {
            let mut run = Node::new(Role::TextRun);
            run.set_value(text);
            run.set_character_lengths(vec![1; text.len()]);
            run
        };
        let mut window = node(Role::Window, &[1, 2]);
        window.set_label("Text window");
        let mut link = node(Role::Link, &[11]);
        link.set_url("https://example.org/");
        let mut input = node(Role::TextInput, &[20]);
        input.add_action(Action::SetValue);
        input.set_bounds(Rect::new(10.0, 20.0, 110.0, 50.0));
        let nodes = [
            (0, window),
            (1, node(Role::Label, &[10, 3])),
            (2, input),
            (3, link),
            (10, run("Read it. See ")),
            (11, run("this")),
            (20, run("cut me")),
        ];
        Some(TreeUpdate {
            nodes: nodes.map(|(id, node)| (NodeId(id), node)).into(),
            tree: Some(TreeInfo::new(WINDOW)),
            tree_id: TreeId::ROOT,
            focus: WINDOW,
        })
    }
}

#[derive(Clone, Default)]
struct Values(Arc<Mutex<Vec<String>>>);

impl ActionHandler for Values {
    fn do_action(&mut self, request: ActionRequest) {
        if let Some(ActionData::Value(value)) = request.data {
            self.0.lock().unwrap().push(value.into());
        }
    }
}

#[derive(Clone, Default)]
struct TestClipboard(Arc<Mutex<Option<String>>>);

impl Clipboard for TestClipboard {
    fn read_text(&mut self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }

    fn write_text(&mut self, text: &str) -> bool {
        *self.0.lock().unwrap() = Some(text.into());
        true
    }
}

#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn links_sentences_and_the_clipboard_work_over_the_bus() {
    let _guard = ONE_AT_A_TIME.lock();
    block_on(async {
        let conn = connect().await;
        let values = Values::default();
        let _adapter = Adapter::new(Text, values.clone(), Handler);
        let window = window(&conn, "Text window").await;
        let nodes = wait_for("the window's children", || async {
            children(&conn, &window).await.ok().filter(|c| c.len() == 2)
        })
        .await;
        let (bus_name, label) = &nodes[0];
        let input = &nodes[1].1;

        let text = TextProxy::builder(&conn)
            .destination(bus_name.as_str())
            .path(label.as_str())
            .build()
            .await
            .unwrap();
        assert_eq!(
            text.get_string_at_offset(2, Granularity::Sentence)
                .await
                .unwrap(),
            ("Read it. ".into(), 0, 9)
        );

        let hypertext = HypertextProxy::builder(&conn)
            .destination(bus_name.as_str())
            .path(label.as_str())
            .build()
            .await
            .unwrap();
        assert_eq!(hypertext.get_n_links().await.unwrap(), 1);
        assert_eq!(hypertext.get_link_index(13).await.unwrap(), 0);
        let link = hypertext.get_link(0).await.unwrap();
        let link = HyperlinkProxy::builder(&conn)
            .destination(bus_name.as_str())
            .path(link.path_as_str())
            .build()
            .await
            .unwrap();
        assert_eq!(link.n_anchors().await.unwrap(), 1);
        assert_eq!(link.start_index().await.unwrap(), 13);
        assert_eq!(link.end_index().await.unwrap(), 17);

        let editable = EditableTextProxy::builder(&conn)
            .destination(bus_name.as_str())
            .path(input.as_str())
            .build()
            .await
            .unwrap();
        assert!(editable.cut_text(0, 4).await.is_err(), "no clipboard yet");
        assert!(values.0.lock().unwrap().is_empty());
        let clipboard = TestClipboard::default();
        set_clipboard(clipboard.clone());
        assert!(!editable.paste_text(0).await.unwrap(), "nothing on it");
        editable.copy_text(4, 6).await.unwrap();
        assert_eq!(clipboard.0.lock().unwrap().as_deref(), Some("me"));
        assert!(editable.cut_text(0, 4).await.unwrap());
        assert_eq!(clipboard.0.lock().unwrap().as_deref(), Some("cut "));
        assert!(editable.paste_text(6).await.unwrap());
        assert_eq!(*values.0.lock().unwrap(), ["me", "cut mecut "]);
    });
}

/// What Odilia and Orca ask every object for. Odilia skips an object if one answer is an error.
#[test]
#[ignore = "needs at-spi2-core and its own session bus"]
fn every_object_answers_what_screen_readers_ask() {
    let _guard = ONE_AT_A_TIME.lock();
    block_on(async {
        let conn = connect().await;
        let _adapter = Adapter::new(Text, Values::default(), Handler);
        let window = window(&conn, "Text window").await;
        let nodes = wait_for("the window's children", || async {
            children(&conn, &window).await.ok().filter(|c| c.len() == 2)
        })
        .await;
        let application = (window.0.clone(), ROOT.try_into().unwrap());

        for (bus_name, path) in [&application, &window, &nodes[0], &nodes[1]] {
            let object = AccessibleProxy::builder(&conn)
                .destination(bus_name.as_str())
                .path(path.as_str())
                .build()
                .await
                .unwrap();
            assert_eq!(object.help_text().await.unwrap(), "", "{path}");
            assert_eq!(object.description().await.unwrap(), "", "{path}");
            assert!(object.get_attributes().await.is_ok(), "{path}");
            assert_eq!(object.get_localized_role_name().await.unwrap(), "");
        }

        let component = async |(bus_name, path): &ObjectRef| {
            ComponentProxy::builder(&conn)
                .destination(bus_name.clone())
                .path(path.clone())
                .build()
                .await
                .unwrap()
        };
        let input = component(&nodes[1]).await;
        let extents = input.get_extents(CoordType::Window).await.unwrap();
        assert_eq!(extents, (10, 20, 100, 30));
        let position = input.get_position(CoordType::Window).await.unwrap();
        assert_eq!(position, (10, 20));
        assert_eq!(input.get_size().await.unwrap(), (100, 30));
        // The window has no bounds, and all of them say so in the same way.
        let window = component(&window).await;
        let extents = window.get_extents(CoordType::Window).await.unwrap();
        let position = window.get_position(CoordType::Window).await.unwrap();
        let size = window.get_size().await.unwrap();
        assert_eq!(extents, (-1, -1, -1, -1));
        assert_eq!((position, size), ((-1, -1), (-1, -1)));

        let text = TextProxy::builder(&conn)
            .destination(nodes[1].0.as_str())
            .path(nodes[1].1.as_str())
            .build()
            .await
            .unwrap();
        for (offset, character) in "cut me".char_indices() {
            let found = text.get_character_at_offset(offset as i32).await.unwrap();
            assert_eq!(found, character as i32);
        }
        assert_eq!(text.get_character_at_offset(6).await.unwrap(), 0, "the end");
        assert!(text.get_character_at_offset(7).await.is_err());
        assert!(text.get_character_at_offset(-1).await.is_err());
        assert_eq!(
            text.get_default_attribute_set().await.unwrap(),
            text.get_default_attributes().await.unwrap()
        );
    });
}
