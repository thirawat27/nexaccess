//! What nexaccess adds to upstream's adapter, seen through its public API.

use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, AriaCurrent, CustomAction, Invalid, Node, NodeId, Rect,
    Role,
    TextPosition, TextSelection, TreeId, TreeInfo, TreeUpdate,
};
use nexaccess_atspi_adapter::{
    Adapter, AdapterCallback, AppContext, CellExtents, CoordType, Event, FullNodeId, Granularity, Interface,
    InterfaceSet,
    MatchRule, MatchType, NodeIdOrRoot, ObjectEvent, PlatformNode, Property, RelationType, Role as AtspiRole,
    State, TreeTraversalType, WindowBounds,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

type Registered = HashMap<FullNodeId, InterfaceSet>;

#[derive(Clone, Debug, PartialEq)]
enum TextChange {
    Removed(usize, String),
    Inserted(usize, String),
}

/// Keeps what the object server and the application would see.
#[derive(Clone, Default)]
struct Log {
    registered: Arc<Mutex<Registered>>,
    children: Arc<Mutex<Vec<String>>>,
    /// The nodes that the events in `children` are about.
    parents: Arc<Mutex<Vec<u64>>>,
    parent_changes: Arc<Mutex<Vec<String>>>,
    name_changes: Arc<Mutex<Vec<(u64, String)>>>,
    announcements: Arc<Mutex<Vec<String>>>,
    attribute_changes: Arc<Mutex<Vec<u64>>>,
    value_changes: Arc<Mutex<Vec<u64>>>,
    text_changes: Arc<Mutex<Vec<TextChange>>>,
    selection_changes: Arc<Mutex<Vec<u64>>>,
    requests: Arc<Mutex<Vec<ActionRequest>>>,
}

impl AdapterCallback for Log {
    fn register_interfaces(&self, _: &Adapter, id: FullNodeId, interfaces: InterfaceSet) {
        let mut registered = self.registered.lock().unwrap();
        let entry = registered.entry(id).or_insert_with(InterfaceSet::empty);
        assert_eq!(
            *entry & interfaces,
            InterfaceSet::empty(),
            "registered twice"
        );
        *entry = *entry | interfaces;
    }

    fn unregister_interfaces(&self, _: &Adapter, id: FullNodeId, interfaces: InterfaceSet) {
        let mut registered = self.registered.lock().unwrap();
        let entry = registered.entry(id).or_insert_with(InterfaceSet::empty);
        assert_eq!(*entry & interfaces, interfaces, "was not registered");
        *entry = *entry ^ interfaces;
        if *entry == InterfaceSet::empty() {
            registered.remove(&id);
        }
    }

    fn emit_event(&self, _: &Adapter, event: Event) {
        if let Event::Object {
            target: NodeIdOrRoot::Node(target),
            event,
        } = event
        {
            if let ObjectEvent::TextAttributesChanged = event {
                self.attribute_changes.lock().unwrap().push(local(target));
            }
            if let ObjectEvent::SelectionChanged = event {
                self.selection_changes.lock().unwrap().push(local(target));
            }
            if let ObjectEvent::PropertyChanged(Property::Name(name)) = &event {
                let change = (local(target), name.clone());
                self.name_changes.lock().unwrap().push(change);
            }
            if let ObjectEvent::PropertyChanged(Property::Parent(NodeIdOrRoot::Node(parent))) = event {
                let change = format!("{} in {}", local(target), local(parent));
                self.parent_changes.lock().unwrap().push(change);
            }
            if let ObjectEvent::Announcement(text, _) = &event {
                self.announcements.lock().unwrap().push(text.clone());
            }
            if let ObjectEvent::PropertyChanged(Property::Value(_)) = event {
                self.value_changes.lock().unwrap().push(local(target));
            }
            match &event {
                ObjectEvent::TextRemoved { start_index, length, content } => {
                    assert_eq!(*length as usize, content.chars().count());
                    let change = TextChange::Removed(*start_index as usize, content.clone());
                    self.text_changes.lock().unwrap().push(change);
                }
                ObjectEvent::TextInserted { start_index, length, content } => {
                    assert_eq!(*length as usize, content.chars().count());
                    let change = TextChange::Inserted(*start_index as usize, content.clone());
                    self.text_changes.lock().unwrap().push(change);
                }
                _ => {}
            }
            let mut children = self.children.lock().unwrap();
            if let ObjectEvent::ChildAdded(..) | ObjectEvent::ChildRemoved(_) = event {
                self.parents.lock().unwrap().push(local(target));
            }
            match event {
                ObjectEvent::ChildAdded(index, id) => {
                    children.push(format!("+{index}:{}", local(id)))
                }
                ObjectEvent::ChildRemoved(id) => children.push(format!("-{}", local(id))),
                _ => {}
            }
        }
    }
}

impl ActionHandler for Log {
    fn do_action(&mut self, request: ActionRequest) {
        self.requests.lock().unwrap().push(request);
    }
}

impl Log {
    fn take_requests(&self) -> Vec<ActionRequest> {
        std::mem::take(&mut self.requests.lock().unwrap())
    }
}

fn local(id: FullNodeId) -> u64 {
    (u128::from(id) >> 64) as u64
}

fn locals(ids: Vec<FullNodeId>) -> Vec<u64> {
    ids.into_iter().map(local).collect()
}

fn update(nodes: Vec<(u64, Node)>, root: Option<u64>) -> TreeUpdate {
    TreeUpdate {
        nodes: nodes
            .into_iter()
            .map(|(id, node)| (NodeId(id), node))
            .collect(),
        tree: root.map(|id| TreeInfo::new(NodeId(id))),
        tree_id: TreeId::ROOT,
        focus: NodeId(0),
    }
}

/// Node 0 is the root.
fn adapter(nodes: Vec<(u64, Node)>) -> (Adapter, Log) {
    let log = Log::default();
    let adapter = Adapter::new(
        &AppContext::new(None),
        log.clone(),
        update(nodes, Some(0)),
        true,
        WindowBounds::default(),
        log.clone(),
    );
    (adapter, log)
}

fn node(role: Role, children: &[u64]) -> Node {
    let mut node = Node::new(role);
    node.set_children(children.iter().copied().map(NodeId).collect::<Vec<_>>());
    node
}

fn labelled(role: Role, label: &str) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    node
}

/// The node with a local id, found by walking down from the root.
fn find(adapter: &Adapter, id: u64) -> PlatformNode {
    fn search(node: PlatformNode, id: u64) -> Option<PlatformNode> {
        if local(node.id()) == id {
            return Some(node);
        }
        let children: Vec<FullNodeId> = node.map_children(|child| child).unwrap();
        children
            .into_iter()
            .find_map(|child| search(node.relative(child), id))
    }
    search(adapter.platform_node(adapter.root_id()), id).expect("node not found")
}

#[test]
fn child_events_tell_what_was_added_and_removed() {
    let children = |ids: &[u64]| (0, node(Role::Window, ids));
    let button = |id| (id, Node::new(Role::Button));
    let (mut adapter, log) = adapter(vec![children(&[1, 2, 3]), button(1), button(2), button(3)]);
    adapter.update(update(
        vec![children(&[4, 1, 3, 5]), button(4), button(5)],
        None,
    ));
    assert_eq!(*log.children.lock().unwrap(), ["+0:4", "+3:5", "-2"]);
}

#[test]
fn children_and_places_follow_the_tree() {
    let window = |ids: &[u64]| (0, node(Role::Window, ids));
    let button = |id| (id, Node::new(Role::Button));
    // 2 is a plain container, so its children are counted among those of the window.
    let (mut adapter, _log) = adapter(vec![
        window(&[1, 2, 5]),
        button(1),
        (2, node(Role::GenericContainer, &[3, 4])),
        button(3),
        button(4),
        button(5),
    ]);
    let state = |adapter: &Adapter| {
        let root = adapter.platform_node(adapter.root_id());
        let children: Vec<FullNodeId> = root.map_children(|child| child).unwrap();
        let count = root.child_count().unwrap();
        let at: Vec<u64> = (0..count as usize)
            .map(|index| local(root.child_at_index(index).unwrap().unwrap()))
            .collect();
        assert_eq!(locals(children.clone()), at);
        let places: Vec<i32> = children
            .iter()
            .map(|child| root.relative(*child).index_in_parent().unwrap())
            .collect();
        assert_eq!(places, (0..count).collect::<Vec<_>>());
        assert_eq!(root.child_at_index(count as usize).unwrap(), None);
        at
    };
    assert_eq!(state(&adapter), [1, 3, 4, 5]);
    // What was asked before an update must not be the answer after it.
    adapter.update(update(vec![window(&[6, 1, 2, 5]), button(6)], None));
    assert_eq!(state(&adapter), [6, 1, 3, 4, 5]);
    let mut hidden = Node::new(Role::Button);
    hidden.set_hidden();
    adapter.update(update(vec![(3, hidden)], None));
    assert_eq!(state(&adapter), [6, 1, 4, 5]);
    adapter.update(update(vec![window(&[5, 1])], None));
    assert_eq!(state(&adapter), [5, 1]);
}

#[test]
fn child_events_count_from_the_start_when_both_ends_stay() {
    let children = |ids: &[u64]| (0, node(Role::Window, ids));
    let button = |id| (id, Node::new(Role::Button));
    let (mut adapter, log) = adapter(
        [children(&[1, 2, 3, 4, 5])]
            .into_iter()
            .chain((1..=5).map(button))
            .collect(),
    );
    let mut changes = |ids: &[u64], new: &[u64]| {
        let mut nodes = vec![children(ids)];
        nodes.extend(new.iter().copied().map(button));
        adapter.update(update(nodes, None));
        std::mem::take(&mut *log.children.lock().unwrap())
    };
    assert_eq!(changes(&[1, 2, 6, 3, 4, 5], &[6]), ["+2:6"], "inserted in the middle");
    assert_eq!(changes(&[1, 2, 6, 4, 5], &[]), ["-3"], "removed from the middle");
    assert_eq!(changes(&[1, 2, 6, 4, 5, 7], &[7]), ["+5:7"], "appended");
    assert_eq!(changes(&[8, 1, 2, 6, 4, 5, 7], &[8]), ["+0:8"], "prepended");
    assert_eq!(changes(&[8, 1, 9, 6, 4, 5, 7], &[9]), ["+2:9", "-2"], "replaced");
    assert_eq!(changes(&[8, 1, 9, 4, 6, 5, 7], &[]), Vec::<String>::new(), "moved");
}

#[test]
fn relations_go_both_ways() {
    let mut input = Node::new(Role::TextInput);
    input.set_labelled_by(vec![NodeId(1)]);
    input.set_described_by(vec![NodeId(2)]);
    input.set_error_message(NodeId(3));
    let (mut adapter, _) = adapter(vec![
        (0, node(Role::Window, &[1, 2, 3, 4])),
        (1, labelled(Role::Label, "Name")),
        (2, labelled(Role::Label, "As in your passport")),
        (3, labelled(Role::Label, "Too short")),
        (4, input.clone()),
    ]);
    let relations = |adapter: &Adapter, id| find(adapter, id).relation_set(local).unwrap();

    // An error message without an error does not count.
    assert_eq!(
        relations(&adapter, 4),
        HashMap::from([
            (RelationType::LabelledBy, vec![1]),
            (RelationType::DescribedBy, vec![2]),
        ])
    );
    assert_eq!(
        relations(&adapter, 1),
        HashMap::from([(RelationType::LabelFor, vec![4])])
    );
    assert_eq!(relations(&adapter, 3), HashMap::new());

    // The answer follows the tree.
    input.set_invalid(Invalid::True);
    input.clear_labelled_by();
    adapter.update(update(vec![(4, input)], None));
    assert_eq!(relations(&adapter, 1), HashMap::new());
    assert_eq!(relations(&adapter, 4)[&RelationType::ErrorMessage], [3]);
    assert_eq!(
        relations(&adapter, 3),
        HashMap::from([(RelationType::ErrorFor, vec![4])])
    );
    assert!(find(&adapter, 4).state().contains(State::InvalidEntry));
}

/// The relations of the other nodes are kept between updates; these are the updates after
/// which they are not the same.
#[test]
fn relations_follow_focus_visibility_and_new_nodes() {
    let mut input = Node::new(Role::TextInput);
    input.set_labelled_by(vec![NodeId(1)]);
    input.set_hidden();
    let (mut adapter, _) = adapter(vec![
        (0, node(Role::Window, &[1, 2])),
        (1, labelled(Role::Label, "Name")),
        (2, input.clone()),
    ]);
    let label_for = |adapter: &Adapter| {
        find(adapter, 1)
            .relation_set(local)
            .unwrap()
            .remove(&RelationType::LabelFor)
            .unwrap_or_default()
    };
    let focus = |adapter: &mut Adapter, id| {
        adapter.update(TreeUpdate {
            nodes: vec![],
            tree: None,
            tree_id: TreeId::ROOT,
            focus: NodeId(id),
        })
    };
    // A hidden node is not on the bus, unless it has the focus.
    assert_eq!(label_for(&adapter), Vec::<u64>::new());
    focus(&mut adapter, 2);
    assert_eq!(label_for(&adapter), [2]);
    focus(&mut adapter, 0);
    assert_eq!(label_for(&adapter), Vec::<u64>::new());

    // An update that changes no relation keeps them.
    adapter.update(update(vec![(1, labelled(Role::Label, "Full name"))], None));
    assert_eq!(label_for(&adapter), Vec::<u64>::new());

    // Showing it.
    input.clear_hidden();
    adapter.update(update(vec![(2, input.clone())], None));
    assert_eq!(label_for(&adapter), [2]);

    // A new node that declares a relation.
    let mut other = Node::new(Role::CheckBox);
    other.set_labelled_by(vec![NodeId(1)]);
    adapter.update(update(
        vec![(0, node(Role::Window, &[1, 2, 3])), (3, other)],
        None,
    ));
    assert_eq!(label_for(&adapter), [2, 3]);

    // And a removed one.
    adapter.update(update(vec![(0, node(Role::Window, &[1, 3]))], None));
    assert_eq!(label_for(&adapter), [3]);
}

/// In a container that clips, a node that is out of sight is on the bus only beside one that
/// is in sight, so moving one node can take another off the bus.
#[test]
fn relations_follow_what_is_scrolled_out_of_sight() {
    let at = |mut node: Node, y: f64| {
        node.set_bounds(Rect::new(0., y, 100., y + 10.));
        node
    };
    let mut list = node(Role::List, &[1, 2, 3]);
    list.set_clips_children();
    list.set_bounds(Rect::new(0., 0., 100., 50.));
    let mut check_box = Node::new(Role::CheckBox);
    check_box.set_labelled_by(vec![NodeId(1)]);
    let (mut adapter, _) = adapter(vec![
        (0, node(Role::Window, &[4])),
        (4, list),
        (1, at(labelled(Role::Label, "Name"), 0.)),
        (2, at(Node::new(Role::Button), 20.)),
        (3, at(check_box, 200.)),
    ]);
    let label_for = |adapter: &Adapter| {
        find(adapter, 1)
            .relation_set(local)
            .unwrap()
            .remove(&RelationType::LabelFor)
            .unwrap_or_default()
    };
    assert_eq!(label_for(&adapter), [3]);
    adapter.update(update(vec![(2, at(Node::new(Role::Button), 100.))], None));
    assert_eq!(label_for(&adapter), Vec::<u64>::new());
}

#[test]
fn every_action_can_be_listed_and_done() {
    let mut item = Node::new(Role::TreeItem);
    item.add_action(Action::Expand);
    item.add_action(Action::Click);
    item.set_access_key("n");
    item.set_keyboard_shortcut("Ctrl+N");
    item.set_custom_actions(vec![CustomAction {
        id: 7,
        description: "Archive".into(),
    }]);
    let (adapter, log) = adapter(vec![(0, node(Role::Window, &[1])), (1, item)]);
    let item = find(&adapter, 1);

    let names: Vec<_> = (0..4).map(|i| item.action_name(i).unwrap()).collect();
    assert_eq!(names, ["click", "expand", "Archive", ""]);
    assert_eq!(item.n_actions().unwrap(), 3);
    assert_eq!(item.actions().unwrap().len(), 3);
    assert_eq!(item.action_key_binding(0).unwrap(), "n;;Ctrl+N");
    assert_eq!(item.action_key_binding(1).unwrap(), "");

    assert!(item.do_action(1).unwrap());
    assert!(item.do_action(2).unwrap());
    assert!(!item.do_action(3).unwrap());
    assert!(!item.do_action(-1).unwrap());
    let requests = log.take_requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].action, Action::Expand);
    assert_eq!(requests[1].action, Action::CustomAction);
    assert_eq!(requests[1].data, Some(ActionData::CustomAction(7)));
    assert_eq!(requests[1].target_node, NodeId(1));
}

#[test]
fn states_attributes_and_locale() {
    let mut heading = labelled(Role::Heading, "Title");
    heading.set_level(1);
    let mut item = Node::new(Role::TreeItem);
    item.set_expanded(false);
    let mut window = node(Role::Window, &[1, 2, 3]);
    window.set_language("pt-BR");
    let (mut adapter, _) = adapter(vec![
        (0, window),
        (1, heading),
        (2, item.clone()),
        (3, node(Role::Navigation, &[])),
    ]);
    assert_eq!(find(&adapter, 1).attributes().unwrap()["level"], "2");
    assert_eq!(find(&adapter, 1).locale().unwrap(), "pt_BR");
    assert_eq!(
        find(&adapter, 3).attributes().unwrap()["xml-roles"],
        "navigation"
    );

    let state = find(&adapter, 2).state();
    assert!(state.contains(State::Expandable | State::Collapsed));
    item.set_expanded(true);
    adapter.update(update(vec![(2, item)], None));
    let state = find(&adapter, 2).state();
    assert!(state.contains(State::Expandable | State::Expanded));
    assert!(!state.contains(State::Collapsed));
}

/// ```text
///             A    B (2 columns)
///   (head)    c    d    e
///   first     f (2 rows) g   h
///   second         i    j
/// ```
fn table() -> Vec<(u64, Node)> {
    let mut wide = labelled(Role::ColumnHeader, "B");
    wide.set_column_span(2);
    let mut tall = labelled(Role::Cell, "f");
    tall.set_row_span(2);
    let mut selected_row = node(Role::Row, &[30, 31, 32, 33]);
    selected_row.set_selected(true);
    let mut plain_row = node(Role::Row, &[40, 41, 42]);
    plain_row.set_selected(false);
    plain_row.add_action(Action::Click);
    vec![
        (0, node(Role::Window, &[1])),
        (1, node(Role::Table, &[2, 10, 11])),
        (2, labelled(Role::Caption, "Numbers")),
        (10, node(Role::Row, &[20, 21, 22])),
        // Rows can be inside groups, and groups inside containers that are not on the bus.
        (11, node(Role::GenericContainer, &[12])),
        (12, node(Role::RowGroup, &[13, 14])),
        (13, selected_row),
        (14, plain_row),
        (20, labelled(Role::Cell, "")),
        (21, labelled(Role::ColumnHeader, "A")),
        (22, wide),
        (30, labelled(Role::RowHeader, "first")),
        (31, tall),
        (32, labelled(Role::Cell, "g")),
        (33, labelled(Role::Cell, "h")),
        (40, labelled(Role::RowHeader, "second")),
        (41, labelled(Role::Cell, "i")),
        (42, node(Role::Cell, &[50])),
        // A table in a cell is a table of its own.
        (50, node(Role::Table, &[51])),
        (51, node(Role::Row, &[52])),
        (52, labelled(Role::Cell, "inner")),
    ]
}

#[test]
fn table_has_rows_columns_and_spans() {
    let (adapter, _) = adapter(table());
    let table = find(&adapter, 1);
    assert!(table.interfaces().unwrap().contains(Interface::Table));
    assert_eq!(table.table_row_count().unwrap(), 3);
    assert_eq!(table.table_column_count().unwrap(), 4);
    assert_eq!(table.table_caption().unwrap().map(local), Some(2));

    let cells: Vec<Vec<u64>> = (0..3)
        .map(|row| {
            (0..4)
                .map(|column| local(table.table_cell_at(row, column).unwrap().unwrap()))
                .collect()
        })
        .collect();
    assert_eq!(
        cells,
        [[20, 21, 22, 22], [30, 31, 32, 33], [40, 31, 41, 42]]
    );
    for (row, column) in [(-1, 0), (0, -1), (3, 0), (0, 4)] {
        assert_eq!(table.table_cell_at(row, column).unwrap(), None);
        assert_eq!(table.table_index_at(row, column).unwrap(), -1);
    }
    let index = table.table_index_at(2, 2).unwrap();
    let cell = table.table_extents_at_index(index).unwrap().unwrap();
    assert_eq!((cell.row, cell.column), (2, 2));

    assert_eq!(table.table_column_description(3).unwrap(), "B");
    assert_eq!(table.table_row_description(2).unwrap(), "second");
    assert_eq!(table.table_row_description(0).unwrap(), "");
}

#[test]
fn cells_know_their_place_and_headers() {
    let (adapter, _) = adapter(table());
    let tall = find(&adapter, 31);
    assert_eq!(
        tall.cell_extents().unwrap(),
        Some(CellExtents {
            row: 1,
            column: 1,
            row_span: 2,
            column_span: 1,
            is_selected: true,
        })
    );
    assert_eq!(tall.cell_table().unwrap().map(local), Some(1));
    assert_eq!(locals(tall.cell_column_headers().unwrap()), [21]);
    assert_eq!(locals(tall.cell_row_headers().unwrap()), [30, 40]);
    assert_eq!(
        locals(find(&adapter, 42).cell_column_headers().unwrap()),
        [22]
    );

    let inner = find(&adapter, 52);
    assert_eq!(inner.cell_table().unwrap().map(local), Some(50));
    assert_eq!(inner.cell_extents().unwrap().unwrap().row, 0);
}

#[test]
fn rows_can_be_selected() {
    let (adapter, log) = adapter(table());
    let table = find(&adapter, 1);
    assert_eq!(table.table_selected_rows().unwrap(), [1]);
    assert_eq!(table.table_selected_columns().unwrap(), [0; 0]);

    assert!(
        table.table_set_row_selected(1, true).unwrap(),
        "it already is"
    );
    assert!(!table.table_set_row_selected(0, true).unwrap());
    assert!(!table.table_set_row_selected(9, true).unwrap());
    assert!(log.take_requests().is_empty());
    assert!(table.table_set_row_selected(2, true).unwrap());
    let requests = log.take_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].target_node, NodeId(14));
    assert_eq!(requests[0].action, Action::Click);
}

#[test]
fn a_table_that_only_creates_visible_cells() {
    let cell = |column| {
        let mut cell = Node::new(Role::GridCell);
        cell.set_column_index(column);
        cell
    };
    let mut grid = node(Role::Grid, &[1, 2]);
    grid.set_row_count(1000);
    let mut row = node(Role::Row, &[12]);
    row.set_row_index(501);
    let (mut adapter, _) = adapter(vec![
        (0, grid),
        (1, node(Role::Row, &[10, 11])),
        (2, row),
        (10, cell(4)),
        (11, cell(6)),
        (12, cell(6)),
    ]);
    let grid = find(&adapter, 0);
    assert_eq!(grid.table_row_count().unwrap(), 2);
    assert_eq!(grid.table_column_count().unwrap(), 2);
    assert_eq!(grid.table_cell_at(1, 0).unwrap(), None);
    assert_eq!(grid.table_cell_at(1, 1).unwrap().map(local), Some(12));
    assert_eq!(grid.attributes().unwrap()["rowcount"], "1000");
    assert_eq!(find(&adapter, 2).attributes().unwrap()["rowindex"], "502");
    assert_eq!(find(&adapter, 12).attributes().unwrap()["colindex"], "7");

    // The model is worked out again after a change.
    let mut grid = node(Role::Grid, &[1]);
    grid.set_row_count(1000);
    adapter.update(update(vec![(0, grid)], None));
    assert_eq!(find(&adapter, 0).table_row_count().unwrap(), 1);
}

/// ```text
/// 0 window
///   1 heading
///   2 group
///     3 button
///     4 heading
///     5 button
///   6 heading
///     7 button
/// ```
fn document() -> Vec<(u64, Node)> {
    vec![
        (0, node(Role::Window, &[1, 2, 6])),
        (1, labelled(Role::Heading, "One")),
        (2, node(Role::Group, &[3, 4, 5])),
        (3, labelled(Role::Button, "a")),
        (4, labelled(Role::Heading, "Two")),
        (5, labelled(Role::Button, "b")),
        (6, node(Role::Heading, &[7])),
        (7, labelled(Role::Button, "c")),
    ]
}

fn roles(roles: &[AtspiRole]) -> MatchRule {
    MatchRule {
        roles: roles.iter().copied().map(Some).collect(),
        roles_match: MatchType::Any,
        ..MatchRule::default()
    }
}

#[test]
fn collection_finds_matches_in_order() {
    let (adapter, _) = adapter(document());
    let root = find(&adapter, 0);
    let headings = roles(&[AtspiRole::Heading]);
    let matches = |reverse, limit| locals(root.matches(&headings, reverse, limit).unwrap());
    assert_eq!(matches(false, 0), [1, 4, 6]);
    assert_eq!(matches(false, 2), [1, 4]);
    assert_eq!(matches(true, 0), [6, 4, 1]);
    assert_eq!(matches(true, 1), [6]);
    // Everything, without the root itself.
    let everything = root.matches(&MatchRule::default(), false, 0).unwrap();
    assert_eq!(locals(everything), [1, 2, 3, 4, 5, 6, 7]);
    let in_group = find(&adapter, 2).matches(&headings, false, 0).unwrap();
    assert_eq!(locals(in_group), [4]);
}

#[test]
fn collection_goes_on_from_a_node() {
    use TreeTraversalType::*;
    let (adapter, _) = adapter(document());
    let root = find(&adapter, 0);
    let number = |id| u128::from(find(&adapter, id).id());
    let rule = MatchRule::default();
    let from = |id, reverse, scope, limit| {
        let found = root.matches_from(number(id), &rule, reverse, scope, limit);
        locals(found.unwrap())
    };
    let to = |id, reverse, scope, limit_scope, limit| {
        let found = root.matches_to(number(id), &rule, reverse, scope, limit_scope, limit);
        locals(found.unwrap())
    };
    assert_eq!(from(4, false, Inorder, 0), [5, 6, 7]);
    assert_eq!(from(2, false, Inorder, 2), [3, 4]);
    assert_eq!(from(4, true, Inorder, 2), [7, 6]);
    assert_eq!(from(2, false, RestrictChildren, 0), [3, 4, 5]);
    assert_eq!(from(2, false, RestrictSibling, 0), [6, 7]);
    assert_eq!(from(0, false, Inorder, 0), [1, 2, 3, 4, 5, 6, 7]);

    assert_eq!(to(5, false, Inorder, false, 0), [1, 2, 3, 4]);
    assert_eq!(to(5, true, Inorder, false, 2), [4, 3]);
    assert_eq!(to(5, false, Inorder, true, 0), [3, 4]);
    assert_eq!(to(6, true, RestrictSibling, false, 0), [5, 4, 3, 2, 1]);
    assert_eq!(to(0, false, Inorder, false, 0), [0; 0]);

    // Outside the collection there is nothing to go on from.
    let group = find(&adapter, 2);
    let found = group.matches_from(number(7), &rule, false, Inorder, 0);
    assert_eq!(locals(found.unwrap()), [0; 0]);
}

#[test]
fn collection_rules_combine_criteria() {
    let mut nodes = document();
    nodes[4].1.set_level(2);
    nodes[3].1.add_action(Action::Click);
    let (adapter, _) = adapter(nodes);
    let root = find(&adapter, 0);
    let matches = |rule: MatchRule| locals(root.matches(&rule, false, 0).unwrap());

    let level = || vec![("level".to_string(), "3".to_string())];
    assert_eq!(
        matches(MatchRule {
            attributes: level(),
            attributes_match: MatchType::All,
            ..roles(&[AtspiRole::Heading])
        }),
        [4]
    );
    assert_eq!(
        matches(MatchRule {
            attributes: level(),
            attributes_match: MatchType::NA,
            ..roles(&[AtspiRole::Heading])
        }),
        [1, 6]
    );
    assert_eq!(
        matches(MatchRule {
            interfaces: vec![Some(Interface::Action)],
            interfaces_match: MatchType::All,
            ..MatchRule::default()
        }),
        [3]
    );
    assert_eq!(
        matches(MatchRule {
            states: vec![Some(State::Visible), None],
            states_match: MatchType::All,
            ..MatchRule::default()
        }),
        [0; 0],
        "no node has a state that does not exist"
    );
    assert_eq!(
        matches(MatchRule {
            invert: true,
            ..roles(&[AtspiRole::Heading, AtspiRole::Button])
        }),
        [2]
    );
}

#[test]
fn interfaces_on_the_bus_follow_the_tree() {
    let (mut adapter, log) = adapter(table());
    let check = |adapter: &Adapter| {
        let registered = log.registered.lock().unwrap().clone();
        for (id, interfaces) in &registered {
            let node = adapter.platform_node(*id);
            assert_eq!(
                node.interfaces().unwrap(),
                *interfaces,
                "node {}",
                local(*id)
            );
        }
        registered.len()
    };
    assert_eq!(check(&adapter), 20);
    let mut list = node(Role::List, &[]);
    list.add_action(Action::ShowContextMenu);
    adapter.update(update(vec![(1, list)], None));
    assert_eq!(check(&adapter), 2);
    adapter.update(update(table(), None));
    assert_eq!(check(&adapter), 20);
    drop(adapter);
    assert!(log.registered.lock().unwrap().is_empty());
}

fn text_input(text: &str, actions: &[Action]) -> Vec<(u64, Node)> {
    let mut run = Node::new(Role::TextRun);
    run.set_value(text);
    run.set_character_lengths(text.chars().map(|c| c.len_utf8() as u8).collect::<Vec<_>>());
    let mut input = node(Role::TextInput, &[2]);
    for action in actions {
        input.add_action(*action);
    }
    vec![(0, node(Role::Window, &[1])), (1, input), (2, run)]
}

#[test]
fn text_is_inserted_and_deleted_at_the_selection() {
    let (adapter, log) = adapter(text_input(
        "สวัสดี",
        &[
            Action::SetTextSelection,
            Action::ReplaceSelectedText,
            Action::SetValue,
        ],
    ));
    let input = find(&adapter, 1);
    assert!(input.delete_text(1, 3).unwrap());
    let requests = log.take_requests();
    assert_eq!(requests.len(), 2);
    let at = |character_index| TextPosition {
        node: NodeId(2),
        character_index,
    };
    assert_eq!(
        requests[0].data,
        Some(ActionData::SetTextSelection(TextSelection {
            anchor: at(1),
            focus: at(3),
        }))
    );
    assert_eq!(requests[1].action, Action::ReplaceSelectedText);
    assert_eq!(requests[1].data, Some(ActionData::Value("".into())));
    assert!(input.insert_text(99, "x").is_err());
}

#[test]
fn text_is_edited_by_value_if_there_is_no_other_way() {
    let (adapter, log) = adapter(text_input("สวัสดี", &[Action::SetValue]));
    let input = find(&adapter, 1);
    assert!(input.insert_text(0, "a").unwrap());
    assert!(input.delete_text(1, -1).unwrap());
    let values: Vec<_> = log.take_requests().into_iter().map(|r| r.data).collect();
    assert_eq!(
        values,
        [
            Some(ActionData::Value("aสวัสดี".into())),
            Some(ActionData::Value("ส".into())),
        ]
    );
}

#[test]
fn text_is_left_alone_if_it_cannot_be_edited() {
    let mut password = text_input("secret", &[Action::SetValue]);
    password[1].1.set_role(Role::PasswordInput);
    let mut read_only = text_input("text", &[Action::SetValue]);
    read_only[1].1.set_read_only();
    for nodes in [password, read_only, text_input("text", &[])] {
        let (adapter, log) = adapter(nodes);
        assert!(!find(&adapter, 1).insert_text(0, "x").unwrap());
        assert!(log.take_requests().is_empty());
    }
}

/// An application may answer a request by changing the tree at once, on the same thread.
#[test]
fn a_request_can_update_the_tree_at_once() {
    struct UpdateAtOnce {
        adapter: Arc<Mutex<Option<Adapter>>>,
        done: std::sync::mpsc::Sender<()>,
    }
    impl ActionHandler for UpdateAtOnce {
        fn do_action(&mut self, _: ActionRequest) {
            let mut adapter = self.adapter.lock().unwrap();
            let change = update(vec![(14, node(Role::Row, &[40, 41, 42]))], None);
            adapter.as_mut().unwrap().update(change);
            self.done.send(()).unwrap();
        }
    }

    type Request = fn(&Adapter) -> Box<dyn FnOnce() + Send>;
    let requests: [(Vec<(u64, Node)>, Request); 3] = [
        (table(), |adapter| {
            let row = find(adapter, 14);
            Box::new(move || assert!(row.do_action(0).unwrap()))
        }),
        (table(), |adapter| {
            let table = find(adapter, 1);
            Box::new(move || assert!(table.table_set_row_selected(2, true).unwrap()))
        }),
        (
            {
                let mut nodes = table();
                nodes.extend(text_input("text", &[Action::SetValue]).into_iter().map(
                    |(id, mut node)| {
                        node.set_children(match id {
                            1 => vec![NodeId(102)],
                            _ => vec![],
                        });
                        (id + 100, node)
                    },
                ));
                nodes.retain(|(id, _)| *id != 100);
                nodes[0].1 = node(Role::Window, &[1, 101]);
                nodes
            },
            |adapter| {
                let input = find(adapter, 101);
                Box::new(move || assert!(input.insert_text(0, "x").unwrap()))
            },
        ),
    ];
    for (nodes, request) in requests {
        let shared = Arc::new(Mutex::new(None));
        let (done, is_done) = std::sync::mpsc::channel();
        let adapter = Adapter::new(
            &AppContext::new(None),
            Log::default(),
            update(nodes, Some(0)),
            true,
            WindowBounds::default(),
            UpdateAtOnce {
                adapter: shared.clone(),
                done,
            },
        );
        let request = request(&adapter);
        *shared.lock().unwrap() = Some(adapter);
        std::thread::spawn(request);
        is_done
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the request and the update wait for each other");
    }
}

fn item(role: Role, selected: bool) -> Node {
    let mut item = Node::new(role);
    item.set_selected(selected);
    item.add_action(Action::Click);
    item
}

fn clicked(log: &Log) -> Vec<u64> {
    let requests = log.take_requests();
    assert!(requests.iter().all(|request| request.action == Action::Click));
    requests.iter().map(|request| request.target_node.0).collect()
}

/// 1 tree { 2 item, 3 item { 4 group { 5 item } }, 6 item, 7 item } with 2 selected, 6 disabled
/// and 7 not selectable at all.
fn tree(is_multiselectable: bool) -> Vec<(u64, Node)> {
    let mut tree = node(Role::Tree, &[2, 3, 6, 7]);
    if is_multiselectable {
        tree.set_multiselectable();
    }
    let mut parent = item(Role::TreeItem, false);
    parent.set_children(vec![NodeId(4)]);
    let mut disabled = item(Role::TreeItem, false);
    disabled.set_disabled();
    vec![
        (0, node(Role::Window, &[1])),
        (1, tree),
        (2, item(Role::TreeItem, true)),
        (3, parent),
        (4, node(Role::Group, &[5])),
        (5, item(Role::TreeItem, false)),
        (6, disabled),
        (7, Node::new(Role::TreeItem)),
    ]
}

#[test]
fn all_items_can_be_selected_and_deselected() {
    let (adapter, log) = adapter(tree(true));
    let tree = find(&adapter, 1);
    assert!(tree.select_all().unwrap());
    assert_eq!(clicked(&log), [3, 5]);
    assert!(tree.clear_selection().unwrap());
    assert_eq!(clicked(&log), [2]);
}

#[test]
fn selecting_all_is_all_or_nothing() {
    // Only one item can be selected at a time.
    let (adapter, log) = adapter(tree(false));
    assert!(!find(&adapter, 1).select_all().unwrap());
    assert!(clicked(&log).is_empty());
    assert!(find(&adapter, 1).clear_selection().unwrap());
    assert_eq!(clicked(&log), [2]);

    // One of them cannot be clicked.
    let mut nodes = tree(true);
    nodes[5].1.remove_action(Action::Click);
    let (adapter, log) = self::adapter(nodes);
    assert!(!find(&adapter, 1).select_all().unwrap());
    assert!(clicked(&log).is_empty());
}

/// 1 grid with 2 columns: headers 10 and 11, then the cells 20 (selected), 21 and 30, 31.
fn grid() -> Vec<(u64, Node)> {
    let mut grid = node(Role::Grid, &[2, 3, 4]);
    grid.set_multiselectable();
    let mut header = item(Role::ColumnHeader, false);
    header.set_label("sorts when clicked");
    vec![
        (0, node(Role::Window, &[1])),
        (1, grid),
        (2, node(Role::Row, &[10, 11])),
        (3, node(Role::Row, &[20, 21])),
        (4, node(Role::Row, &[30, 31])),
        (10, header.clone()),
        (11, header),
        (20, item(Role::GridCell, true)),
        (21, item(Role::GridCell, false)),
        (30, item(Role::GridCell, false)),
        (31, item(Role::GridCell, false)),
    ]
}

#[test]
fn columns_and_rows_of_cells_can_be_selected() {
    let (adapter, log) = adapter(grid());
    let grid = find(&adapter, 1);
    assert!(grid.table_set_column_selected(0, true).unwrap());
    assert_eq!(clicked(&log), [30]);
    assert!(grid.table_set_column_selected(0, false).unwrap());
    assert_eq!(clicked(&log), [20]);
    assert!(grid.table_set_column_selected(1, true).unwrap());
    assert_eq!(clicked(&log), [21, 31]);
    assert!(!grid.table_set_column_selected(2, true).unwrap());
    assert!(!grid.table_set_column_selected(-1, true).unwrap());
    // The rows have no selection of their own here, so it is that of their cells.
    assert!(grid.table_set_row_selected(1, true).unwrap());
    assert_eq!(clicked(&log), [21]);
    assert!(grid.select_all().unwrap());
    assert_eq!(clicked(&log), [21, 30, 31]);
}

fn run(text: &str) -> Node {
    let mut run = Node::new(Role::TextRun);
    run.set_value(text);
    run.set_character_lengths(text.chars().map(|c| c.len_utf8() as u8).collect::<Vec<_>>());
    run
}

#[test]
fn text_can_be_read_by_sentence() {
    let text = "Hi there. It costs 3.50 baht! จริงหรือ? ใช่\nNew";
    let (adapter, _) = adapter(text_input(text, &[]));
    let input = find(&adapter, 1);
    let sentence = |offset| input.string_at_offset(offset, Granularity::Sentence).unwrap();
    assert_eq!(sentence(0), ("Hi there. ".into(), 0, 10));
    assert_eq!(sentence(9), ("Hi there. ".into(), 0, 10));
    assert_eq!(sentence(10), ("It costs 3.50 baht! ".into(), 10, 30));
    assert_eq!(sentence(31), ("จริงหรือ? ".into(), 30, 40));
    assert_eq!(sentence(40), ("ใช่\n".into(), 40, 44));
    assert_eq!(sentence(44), ("New".into(), 44, 47));
    assert_eq!(sentence(47), ("New".into(), 44, 47), "the end of the text");
    assert!(input.string_at_offset(48, Granularity::Sentence).is_err());
}

#[test]
fn a_sentence_can_span_lines() {
    let (mut nodes, mut second) = (text_input("One sentence ", &[]), run("in two lines. End."));
    second.set_previous_on_line(NodeId(2));
    nodes[1].1.set_children(vec![NodeId(2), NodeId(3)]);
    nodes.push((3, second));
    let (adapter, _) = adapter(nodes);
    let (text, start, end) = find(&adapter, 1)
        .string_at_offset(20, Granularity::Sentence)
        .unwrap();
    assert_eq!((text.as_str(), start, end), ("One sentence in two lines. ", 0, 27));
}

#[test]
fn an_empty_text_has_an_empty_sentence() {
    let (adapter, _) = adapter(text_input("", &[]));
    let sentence = find(&adapter, 1).string_at_offset(0, Granularity::Sentence);
    assert_eq!(sentence.unwrap(), (String::new(), 0, 0));
}

#[test]
fn links_are_found_in_text() {
    let link = |children: &[u64]| {
        let mut link = node(Role::Link, children);
        link.set_url("https://example.org/");
        link
    };
    let (adapter, _) = adapter(vec![
        (0, node(Role::Window, &[1, 9])),
        (1, node(Role::Label, &[2, 3, 6, 7])),
        (2, run("ดู ")),
        // A link of two runs, for example because it is partly bold.
        (3, link(&[4, 5])),
        (4, run("หน้า")),
        (5, run("แรก")),
        (6, run(" or ")),
        (7, link(&[8])),
        (8, run("that")),
        (9, link(&[])),
    ]);
    let label = find(&adapter, 1);
    assert!(label.interfaces().unwrap().contains(Interface::Hypertext));
    assert_eq!(label.text(0, -1).unwrap(), "ดู หน้าแรก or that");
    assert_eq!(label.n_links().unwrap(), 2);
    assert_eq!(label.link(0).unwrap().map(local), Some(3));
    assert_eq!(label.link(1).unwrap().map(local), Some(7));
    assert_eq!(label.link(2).unwrap(), None);
    assert_eq!(label.link(-1).unwrap(), None);

    let range = |id| {
        let link = find(&adapter, id);
        (
            link.hyperlink_start_index().unwrap(),
            link.hyperlink_end_index().unwrap(),
        )
    };
    let (start, end) = range(3);
    assert_eq!(label.text(start, end).unwrap(), "หน้าแรก");
    let (start, end) = range(7);
    assert_eq!(label.text(start, end).unwrap(), "that");
    assert_eq!(range(9), (-1, -1), "not in a text");

    assert_eq!(label.link_index(0).unwrap(), -1);
    // AT-SPI asks for -1, not an error, where there is no link.
    assert_eq!(label.link_index(-1).unwrap(), -1);
    assert_eq!(label.link_index(range(3).0).unwrap(), 0);
    assert_eq!(label.link_index(range(3).1).unwrap(), -1);
    assert_eq!(label.link_index(range(7).1 - 1).unwrap(), 1);
}

#[test]
fn what_may_be_copied_and_cut() {
    let (adapter, _) = adapter(text_input("secret", &[Action::SetValue]));
    let input = find(&adapter, 1);
    assert_eq!(input.text_to_copy(0, 3).unwrap().as_deref(), Some("sec"));
    assert!(input.can_edit_text().unwrap());

    let mut password = text_input("secret", &[Action::SetValue]);
    password[1].1.set_role(Role::PasswordInput);
    let (adapter, _) = self::adapter(password);
    let input = find(&adapter, 1);
    assert_eq!(input.text_to_copy(0, 3).unwrap(), None);
    assert!(!input.can_edit_text().unwrap());
}

/// A text input with these runs, each on a line of its own.
fn lines(runs: &[&str]) -> Vec<(u64, Node)> {
    let ids: Vec<u64> = (2..).take(runs.len()).collect();
    let mut nodes = vec![
        (0, node(Role::Window, &[1])),
        (1, node(Role::MultilineTextInput, &ids)),
    ];
    nodes.extend(ids.into_iter().zip(runs.iter().map(|text| run(text))));
    nodes
}

/// Runs without text are what some editors have for a page break or a blank line.
#[test]
fn text_with_empty_runs_can_be_read() {
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        const RUNS: [&str; 4] = ["", "a", "b\n", "cd"];
        let mut layouts: Vec<Vec<&str>> = vec![vec![]];
        for _ in 0..4 {
            let longer: Vec<_> = layouts
                .iter()
                .flat_map(|layout| RUNS.map(|run| [layout.as_slice(), &[run]].concat()))
                .collect();
            layouts.extend(longer);
            layouts.dedup();
        }
        for layout in layouts.iter().filter(|layout| !layout.is_empty()) {
            let (adapter, _) = adapter(lines(layout));
            let input = find(&adapter, 1);
            let length = layout.concat().chars().count() as i32;
            for offset in 0..=length {
                for granularity in [
                    Granularity::Char,
                    Granularity::Word,
                    Granularity::Sentence,
                    Granularity::Line,
                    Granularity::Paragraph,
                ] {
                    let (text, start, end) = input.string_at_offset(offset, granularity).unwrap();
                    assert!(start <= offset && offset <= end, "{layout:?} {offset}");
                    assert_eq!(text.chars().count() as i32, end - start);
                }
                input.text_attribute_run(offset, true).unwrap();
            }
        }
        done.send(()).unwrap();
    });
    finished
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("reading some text takes forever");
}

#[test]
fn a_paragraph_goes_on_after_an_empty_run() {
    let (adapter, _) = adapter(lines(&["Before.\n", "", "After ", "it.\n", ""]));
    let input = find(&adapter, 1);
    let paragraph = |offset| input.string_at_offset(offset, Granularity::Paragraph).unwrap();
    assert_eq!(paragraph(3), ("Before.\n".into(), 0, 8));
    assert_eq!(paragraph(8), ("After it.\n".into(), 8, 18));
    assert_eq!(paragraph(15), ("After it.\n".into(), 8, 18));
    assert_eq!(paragraph(18), (String::new(), 18, 18));
}

#[test]
fn the_current_item_is_active() {
    let mut link = Node::new(Role::Link);
    let window = || (0, node(Role::Window, &[1]));
    let (mut adapter, _) = adapter(vec![window(), (1, link.clone())]);
    assert!(!find(&adapter, 1).state().contains(State::Active));
    link.set_aria_current(AriaCurrent::Page);
    adapter.update(update(vec![(1, link.clone())], None));
    assert!(find(&adapter, 1).state().contains(State::Active));
    link.set_aria_current(AriaCurrent::False);
    adapter.update(update(vec![(1, link)], None));
    assert!(!find(&adapter, 1).state().contains(State::Active));
}

/// In a tree without groups the sets of the levels differ in size, so each item has its own.
#[test]
fn an_items_own_set_size_counts() {
    let mut tree = node(Role::Tree, &[2, 3]);
    tree.set_size_of_set(2);
    let mut own = Node::new(Role::TreeItem);
    own.set_position_in_set(2);
    own.set_size_of_set(3);
    let mut huge = Node::new(Role::TreeItem);
    huge.set_position_in_set(usize::MAX);
    let (adapter, _) = adapter(vec![
        (0, node(Role::Window, &[1])),
        (1, tree),
        (2, own),
        (3, huge),
    ]);
    let attributes = find(&adapter, 2).attributes().unwrap();
    assert_eq!((attributes["posinset"].as_str(), attributes["setsize"].as_str()), ("3", "3"));
    let attributes = find(&adapter, 3).attributes().unwrap();
    assert_eq!(attributes["setsize"], "2");
    assert_eq!(attributes["posinset"], usize::MAX.to_string());
    assert!(!find(&adapter, 1).attributes().unwrap().contains_key("setsize"));
}

#[test]
fn a_change_of_text_attributes_is_told_once() {
    let italic = |text| {
        let mut run = run(text);
        run.set_italic();
        run
    };
    let input = |ids: &[u64]| (1, node(Role::MultilineTextInput, ids));
    let changes = |log: &Log| std::mem::take(&mut *log.attribute_changes.lock().unwrap());
    let (mut adapter, log) = adapter(vec![
        (0, node(Role::Window, &[1])),
        input(&[2]),
        (2, run("a word b")),
    ]);
    // Typing is not one.
    adapter.update(update(vec![(2, run("a word by"))], None));
    adapter.update(update(vec![input(&[2, 3]), (3, run("e"))], None));
    assert!(changes(&log).is_empty());
    // Making a word italic splits the run.
    let split = vec![input(&[2, 3, 4]), (2, run("a ")), (3, italic("word")), (4, run(" b"))];
    adapter.update(update(split, None));
    assert_eq!(changes(&log), [1]);
    adapter.update(update(vec![(3, run("word"))], None));
    assert_eq!(changes(&log), [1]);
    adapter.update(update(vec![(3, italic("word"))], None));
    assert_eq!(changes(&log), [1]);
    // Undoing it all joins them again.
    adapter.update(update(vec![input(&[2]), (2, run("a word b"))], None));
    assert_eq!(changes(&log), [1]);
    // A run in a container, replaced by another.
    let link = |id| (5, node(Role::GenericContainer, &[id]));
    adapter.update(update(vec![input(&[2, 5]), link(6), (6, run("c"))], None));
    assert!(changes(&log).is_empty());
    adapter.update(update(vec![link(7), (7, italic("c"))], None));
    assert_eq!(changes(&log), [1]);
    // The attributes of the text as a whole.
    let mut french = node(Role::MultilineTextInput, &[2, 5]);
    french.set_language("fr");
    adapter.update(update(vec![(1, french)], None));
    assert_eq!(changes(&log), [1]);
}

/// Orca takes the words of a heading from its text, not from its name (AccessKit #854).
#[test]
fn a_heading_with_text_runs_has_text() {
    let heading = |ids: &[u64]| (1, node(Role::Heading, ids));
    let (mut adapter, log) = adapter(vec![
        (0, node(Role::Window, &[1, 4])),
        heading(&[2]),
        (2, run("Getting started")),
        (4, labelled(Role::Heading, "No runs")),
    ]);
    let with_runs = find(&adapter, 1);
    assert!(with_runs.interfaces().unwrap().contains(Interface::Text));
    assert!(!with_runs.interfaces().unwrap().contains(Interface::EditableText));
    assert_eq!(with_runs.text(0, -1).unwrap(), "Getting started");
    let without = find(&adapter, 4);
    assert!(!without.interfaces().unwrap().contains(Interface::Text));
    assert!(without.text(0, -1).is_err());

    // The object server is told when the text goes and comes.
    let registered = |log: &Log| {
        let registered = log.registered.lock().unwrap();
        let (_, interfaces) = registered.iter().find(|(id, _)| local(**id) == 1).unwrap();
        interfaces.contains(Interface::Text)
    };
    assert!(registered(&log));
    adapter.update(update(vec![heading(&[])], None));
    assert!(!registered(&log));
    adapter.update(update(vec![heading(&[3]), (3, run("Again"))], None));
    assert!(registered(&log));
}

/// Orca asks a combo box for `valuetext` first (AccessKit #824).
#[test]
fn a_combo_box_tells_its_value() {
    let combo_box = |value: &str| {
        let mut combo_box = labelled(Role::ComboBox, "Fruit");
        combo_box.set_value(value);
        combo_box
    };
    let mut editable = node(Role::EditableComboBox, &[4]);
    editable.set_value("typed");
    let (mut adapter, log) = adapter(vec![
        (0, node(Role::Window, &[1, 2, 3])),
        (1, combo_box("Apple")),
        (2, labelled(Role::ComboBox, "Empty")),
        (3, editable),
        (4, run("typed")),
    ]);
    let value = |adapter: &Adapter, id| find(adapter, id).attributes().unwrap().remove("valuetext");
    assert_eq!(value(&adapter, 1).as_deref(), Some("Apple"));
    assert_eq!(value(&adapter, 2), None);
    assert_eq!(value(&adapter, 3), None, "it has text, which says it");

    adapter.update(update(vec![(1, combo_box("Pear"))], None));
    assert_eq!(value(&adapter, 1).as_deref(), Some("Pear"));
    assert_eq!(*log.value_changes.lock().unwrap(), [1]);
    adapter.update(update(vec![(1, combo_box("Pear"))], None));
    assert_eq!(*log.value_changes.lock().unwrap(), [1]);
}

/// From AccessKit af860fa. The marks can be all that tells two runs apart.
#[test]
fn spelling_and_grammar_errors_are_text_attributes() {
    let mut spelling = run("teh ");
    spelling.set_is_spelling_error();
    let mut grammar = run("cats sits");
    grammar.set_is_grammar_error();
    let input = |ids: &[u64]| (1, node(Role::MultilineTextInput, ids));
    let (mut adapter, log) = adapter(vec![
        (0, node(Role::Window, &[1])),
        input(&[2, 3, 4, 5, 6]),
        (2, run("I ")),
        (3, run("saw ")),
        (4, spelling),
        (5, grammar),
        (6, run(".")),
    ]);
    let at = |adapter: &Adapter, offset| {
        let (mut attributes, start, end) =
            find(adapter, 1).text_attribute_run(offset, true).unwrap();
        (attributes.remove("invalid"), start, end)
    };
    let mark = |mark: &str| Some(mark.to_string());
    assert_eq!(at(&adapter, 0), (None, 0, 6));
    assert_eq!(at(&adapter, 5), (None, 0, 6));
    assert_eq!(at(&adapter, 6), (mark("spelling"), 6, 10));
    assert_eq!(at(&adapter, 9), (mark("spelling"), 6, 10));
    assert_eq!(at(&adapter, 12), (mark("grammar"), 10, 19));
    assert_eq!(at(&adapter, 19), (None, 19, 20));
    assert_eq!(at(&adapter, 20), (None, 19, 20));

    adapter.update(update(vec![(4, run("the "))], None));
    assert_eq!(*log.attribute_changes.lock().unwrap(), [1]);
    assert_eq!(at(&adapter, 7), (None, 0, 10));
}

/// Do to `text` what the events say.
fn replay(text: &str, changes: &[TextChange]) -> String {
    let mut text: Vec<char> = text.chars().collect();
    for change in changes {
        match change {
            TextChange::Removed(start, content) => {
                let removed: String = text.drain(*start..*start + content.chars().count()).collect();
                assert_eq!(&removed, content);
            }
            TextChange::Inserted(start, content) => {
                text.splice(*start..*start, content.chars());
            }
        }
    }
    text.into_iter().collect()
}

#[test]
fn a_change_in_a_long_text_names_only_what_changed() {
    let (mut adapter, log) = adapter(lines(&["é one\n", "two\n", "three\n", "four"]));
    adapter.update(update(vec![(4, run("thrice\n"))], None));
    assert_eq!(
        *log.text_changes.lock().unwrap(),
        [
            TextChange::Removed(13, "e".into()),
            TextChange::Inserted(13, "ic".into()),
        ]
    );
}

/// Runs come, go and change, directly in the text or in a container in it.
#[test]
fn text_events_turn_the_old_text_into_the_new_one() {
    const WORDS: [&str; 6] = ["a\n", "a\n", "", "é", "ab", "สวัสดี\n"];
    let mut seed = 1_u32;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % below
    };
    for role in [Role::MultilineTextInput, Role::PasswordInput] {
        // The runs in the order they are in, by id. Those from `split` on are in the container 100.
        let mut runs: Vec<(u64, &str)> = vec![(2, "ab"), (3, "a\n")];
        let mut next_id = 4;
        let nodes = |runs: &[(u64, &str)], split: Option<usize>| {
            let ids: Vec<u64> = runs.iter().map(|(id, _)| *id).collect();
            let mut nodes: Vec<_> = runs.iter().map(|(id, text)| (*id, run(text))).collect();
            if let Some(split) = split {
                let mut children = ids[..split].to_vec();
                children.push(100);
                nodes.push((1, node(role, &children)));
                nodes.push((100, node(Role::GenericContainer, &ids[split..])));
            } else {
                nodes.push((1, node(role, &ids)));
            }
            nodes.push((0, node(Role::Window, &[1])));
            nodes
        };
        let (mut adapter, log) = adapter(nodes(&runs, None));
        let text = |adapter: &Adapter| find(adapter, 1).text(0, -1).unwrap();
        for _ in 0..2_000 {
            let old_text = text(&adapter);
            for _ in 0..=random(2) {
                let word = WORDS[random(WORDS.len())];
                let at = random(runs.len());
                match random(4) {
                    0 if runs.len() > 1 => {
                        runs.remove(at);
                    }
                    1 if runs.len() < 8 => {
                        runs.insert(at, (next_id, word));
                        next_id += 1 + u64::from(next_id == 99);
                    }
                    2 => {
                        let other = random(runs.len());
                        runs.swap(at, other);
                    }
                    _ => runs[at].1 = word,
                }
            }
            let split = (random(3) == 0).then(|| random(runs.len()));
            log.text_changes.lock().unwrap().clear();
            adapter.update(update(nodes(&runs, split), None));
            let changes = log.text_changes.lock().unwrap().clone();
            assert_eq!(replay(&old_text, &changes), text(&adapter), "{changes:?}");
        }
    }
}

#[test]
fn a_label_that_is_not_in_the_tree_is_left_out() {
    let labelled_by = |role, ids: &[u64]| {
        let mut node = Node::new(role);
        node.set_labelled_by(ids.iter().copied().map(NodeId).collect::<Vec<_>>());
        node
    };
    let mut first = Node::new(Role::Label);
    first.set_value("First");
    let (mut adapter, _) = adapter(vec![
        (0, node(Role::Window, &[1, 2, 3, 4, 5])),
        (1, first),
        (2, labelled(Role::Button, "name")),
        (3, labelled_by(Role::TextInput, &[1, 9, 2])),
        (4, labelled_by(Role::Button, &[9])),
        (5, labelled_by(Role::Document, &[9, 1])),
    ]);
    let name = |adapter: &Adapter, id| find(adapter, id).name().unwrap();
    assert_eq!(name(&adapter, 3), "First name");
    assert_eq!(name(&adapter, 4), "");
    assert_eq!(name(&adapter, 5), "First");
    let title = find(&adapter, 5).document_attribute_value("Title").unwrap();
    assert_eq!(title, "First");

    // The label goes, and what it labels is not sent again.
    adapter.update(update(vec![(0, node(Role::Window, &[2, 3]))], None));
    assert_eq!(name(&adapter, 3), "name");
    let mut input = labelled_by(Role::TextInput, &[1, 9, 2]);
    input.set_placeholder("changed");
    adapter.update(update(vec![(3, input)], None));
    assert_eq!(name(&adapter, 3), "name");
}

#[test]
fn what_is_clipped_is_not_at_a_point() {
    let at = |mut node: Node, y0: f64, y1: f64| {
        node.set_bounds(Rect::new(0., y0, 200., y1));
        node
    };
    let mut view = at(node(Role::ScrollView, &[3, 4]), 50., 300.);
    view.set_clips_children();
    let tree = |view: Node, y0, y1| {
        vec![
            (0, at(node(Role::Window, &[1, 2]), 0., 300.)),
            (1, at(Node::new(Role::Button), 0., 50.)),
            (2, view),
            (3, at(node(Role::Group, &[5]), y0, y1)),
            (4, at(Node::new(Role::Button), 90., 120.)),
            (5, at(Node::new(Role::Button), y0, y1 + 100.)),
        ]
    };
    let hit = |adapter: &Adapter, y| {
        find(adapter, 0)
            .accessible_at_point(100, y, CoordType::Window)
            .unwrap()
            .map(local)
    };
    // Scrolled out of sight, but kept on the bus because it is next to one in sight.
    let (adapter, _) = self::adapter(tree(view.clone(), 10., 40.));
    assert_eq!(hit(&adapter, 25), Some(1));
    assert_eq!(hit(&adapter, 100), Some(4));
    assert_eq!(hit(&adapter, 130), Some(5), "in sight, outside of its parent");
    assert_eq!(hit(&adapter, 290), Some(2));
    // Partly in sight.
    let (adapter, _) = self::adapter(tree(view.clone(), 30., 80.));
    assert_eq!(hit(&adapter, 40), Some(1));
    assert_eq!(hit(&adapter, 60), Some(5));
    // What sticks out of a node that doesn't clip can be hit.
    view.clear_clips_children();
    let (adapter, _) = self::adapter(tree(view, 30., 80.));
    assert_eq!(hit(&adapter, 40), Some(5));
}

/// 1 grid { 2 row group { 10 row, 11 row, 12 row } }, with 11 selected.
fn grid_of_rows(selected: u64) -> Vec<(u64, Node)> {
    let row = |id: u64| {
        let mut row = item(Role::Row, id == selected);
        row.set_children(vec![NodeId(id + 10)]);
        (id, row)
    };
    let mut nodes = vec![
        (0, node(Role::Window, &[1])),
        (1, node(Role::Grid, &[2])),
        (2, node(Role::RowGroup, &[10, 11, 12])),
    ];
    nodes.extend((10..13).map(row));
    nodes.extend((20..23).map(|id| (id, labelled(Role::GridCell, "cell"))));
    nodes
}

#[test]
fn a_grid_says_which_rows_are_selected() {
    let (mut adapter, log) = adapter(grid_of_rows(11));
    let grid = find(&adapter, 1);
    assert_eq!(grid.n_selected_children().unwrap(), 1);
    assert_eq!(grid.selected_child(0).unwrap().map(local), Some(11));
    assert_eq!(grid.selected_child(1).unwrap(), None);
    assert!(grid.deselect_selected_child(0).unwrap());
    assert_eq!(clicked(&log), [11]);

    log.selection_changes.lock().unwrap().clear();
    adapter.update(update(grid_of_rows(12), None));
    assert_eq!(*log.selection_changes.lock().unwrap(), [1]);
    assert_eq!(find(&adapter, 1).selected_child(0).unwrap().map(local), Some(12));

    // Without the row group, a row is a child of the grid itself.
    adapter.update(update(vec![(1, node(Role::Grid, &[10, 11, 12]))], None));
    let grid = find(&adapter, 1);
    assert!(!grid.is_child_selected(0).unwrap());
    assert!(grid.is_child_selected(2).unwrap());
}

/// The rows of a table are not items of what the table is in.
#[test]
fn rows_of_a_table_are_not_selected_in_what_is_around_it() {
    let nodes = |selected| {
        let mut nodes = grid_of_rows(selected);
        nodes[0].1.set_children(vec![NodeId(3)]);
        nodes[1].1.set_role(Role::Table);
        nodes.push((3, node(Role::Toolbar, &[1])));
        nodes
    };
    let (mut adapter, log) = adapter(nodes(11));
    log.selection_changes.lock().unwrap().clear();
    adapter.update(update(nodes(12), None));
    assert!(log.selection_changes.lock().unwrap().is_empty());
    assert_eq!(find(&adapter, 3).n_selected_children().unwrap(), 0);
}

#[test]
fn the_selection_that_has_the_focus_changes_first() {
    // Lists 1 to 8, each with the items 10 * list + 1 and 10 * list + 2.
    let lists = |selected: u64| {
        let mut nodes = vec![(0, node(Role::Window, &[1, 2, 3, 4, 5, 6, 7, 8]))];
        for list in 1..=8 {
            let items = [10 * list + 1, 10 * list + 2];
            nodes.push((list, node(Role::ListBox, &items)));
            nodes.extend(items.map(|id| (id, item(Role::ListBoxOption, id % 10 == selected))));
        }
        nodes
    };
    let (mut adapter, log) = adapter(lists(1));
    for (focus, selected) in [(5, 2), (52, 1), (3, 2), (81, 1)] {
        log.selection_changes.lock().unwrap().clear();
        adapter.update(TreeUpdate { focus: NodeId(focus), ..update(lists(selected), None) });
        let mut changes = log.selection_changes.lock().unwrap().clone();
        let list = if focus > 10 { focus / 10 } else { focus };
        assert_eq!(changes[0], list, "{changes:?}");
        changes.sort_unstable();
        assert_eq!(changes, [1, 2, 3, 4, 5, 6, 7, 8]);
    }
}

/// 0 window { 1 button, 2 plain container { 3 button, 4 button }, 5 button }
fn with_a_plain_container() -> Vec<(u64, Node)> {
    let button = |id| (id, Node::new(Role::Button));
    vec![
        (0, node(Role::Window, &[1, 2, 5])),
        button(1),
        (2, node(Role::GenericContainer, &[3, 4])),
        button(3),
        button(4),
        button(5),
    ]
}

#[test]
fn child_events_tell_what_is_hidden_and_shown() {
    let (mut adapter, log) = adapter(with_a_plain_container());
    let mut changes = |nodes| {
        adapter.update(update(nodes, None));
        for parent in std::mem::take(&mut *log.parents.lock().unwrap()) {
            assert_eq!(parent, 0);
        }
        std::mem::take(&mut *log.children.lock().unwrap())
    };
    let button = |id, hidden| {
        let mut node = Node::new(Role::Button);
        if hidden {
            node.set_hidden();
        }
        (id, node)
    };
    assert_eq!(changes(vec![button(3, true)]), ["-3"]);
    assert_eq!(changes(vec![button(3, false)]), ["+1:3"]);
    // Two at once are told once each, also if their parent changes with them.
    assert_eq!(changes(vec![button(3, true), button(4, true)]), ["-3", "-4"]);
    let window = (0, node(Role::Window, &[1, 2]));
    assert_eq!(
        changes(vec![window, button(3, false), button(4, false)]),
        ["+1:3", "+2:4", "-5"]
    );
}

#[test]
fn child_events_see_through_plain_containers() {
    let (mut adapter, log) = adapter(with_a_plain_container());
    let mut changes = |nodes| {
        adapter.update(update(nodes, None));
        let parents = std::mem::take(&mut *log.parents.lock().unwrap());
        let children = std::mem::take(&mut *log.children.lock().unwrap());
        parents.into_iter().zip(children).map(|(parent, child)| format!("{parent}{child}")).collect::<Vec<_>>()
    };
    let container = |role, children: &[u64]| (2, node(role, children));
    // A child of the container is one of the window.
    let added = vec![container(Role::GenericContainer, &[3, 4, 6]), (6, Node::new(Role::Button))];
    assert_eq!(changes(added), ["0+3:6"]);
    assert_eq!(changes(vec![container(Role::GenericContainer, &[3, 6])]), ["0-4"]);
    // Until the container is on the bus itself.
    assert_eq!(changes(vec![container(Role::Group, &[3, 6])]), ["0+1:2", "0-3", "0-6"]);
    assert_eq!(*log.parent_changes.lock().unwrap(), ["3 in 2", "6 in 2"]);
    log.parent_changes.lock().unwrap().clear();
    assert_eq!(changes(vec![container(Role::Group, &[6])]), ["2-3"]);
    assert_eq!(changes(vec![container(Role::GenericContainer, &[6])]), ["0+1:6", "0-2"]);
    assert_eq!(*log.parent_changes.lock().unwrap(), ["6 in 0"]);
}

/// Items in a list that clips them, moved by the transform of what they are in.
#[test]
fn what_is_scrolled_into_sight_is_on_the_bus() {
    let content = |y: f64| {
        let mut content = node(Role::GenericContainer, &(10..20).collect::<Vec<_>>());
        content.set_transform(accesskit::Affine::translate((0., -y)));
        (2, content)
    };
    let mut list = node(Role::List, &[2]);
    list.set_clips_children();
    list.set_bounds(Rect::new(0., 0., 100., 30.));
    let mut nodes = vec![(0, node(Role::Window, &[1])), (1, list), content(0.)];
    nodes.extend((10..20).map(|id| {
        let mut item = Node::new(Role::ListItem);
        let y = (id - 10) as f64 * 10.;
        item.set_bounds(Rect::new(0., y, 100., y + 10.));
        (id, item)
    }));
    let (mut adapter, log) = adapter(nodes);
    let check = |adapter: &Adapter, expected: std::ops::Range<u64>| {
        let children: Vec<u64> = find(adapter, 1).map_children(local).unwrap();
        assert_eq!(children, expected.collect::<Vec<u64>>());
        let mut registered: Vec<_> = log.registered.lock().unwrap().keys().copied().map(local).collect();
        registered.retain(|id| *id >= 10);
        registered.sort_unstable();
        assert_eq!(registered, children);
    };
    check(&adapter, 10..14);
    adapter.update(update(vec![content(50.)], None));
    check(&adapter, 14..19);
    assert_eq!(
        *log.children.lock().unwrap(),
        ["+0:14", "+1:15", "+2:16", "+3:17", "+4:18", "-10", "-11", "-12", "-13"]
    );
    adapter.update(update(vec![content(0.)], None));
    check(&adapter, 10..14);
}

/// Going back in a live log must not speak it again.
#[test]
fn what_is_scrolled_into_sight_is_not_announced() {
    let content = |y: f64| {
        let mut content = node(Role::GenericContainer, &[10, 11, 12, 13]);
        content.set_transform(accesskit::Affine::translate((0., -y)));
        (2, content)
    };
    let message = |id: u64, y: f64| {
        let mut message = labelled(Role::ListItem, &format!("Message {id}"));
        message.set_bounds(Rect::new(0., y, 100., y + 10.));
        (id, message)
    };
    let mut log_node = node(Role::Log, &[2]);
    log_node.set_live(accesskit::Live::Polite);
    log_node.set_clips_children();
    log_node.set_bounds(Rect::new(0., 0., 100., 10.));
    let mut nodes = vec![(0, node(Role::Window, &[1])), (1, log_node.clone()), content(0.)];
    nodes.extend((10..14).map(|id| message(id, (id - 10) as f64 * 100.)));
    let (mut adapter, log) = adapter(nodes);
    let mut announced = |nodes| {
        adapter.update(update(nodes, None));
        std::mem::take(&mut *log.announcements.lock().unwrap())
    };
    assert_eq!(announced(vec![content(200.)]), [""; 0], "all of it is scrolled");
    let both = vec![content(0.), message(10, 100.), message(12, 0.)];
    assert_eq!(announced(both), [""; 0], "items are moved");
    // New ones and those that were hidden are.
    let mut hidden = message(12, 0.);
    hidden.1.set_hidden();
    assert_eq!(announced(vec![hidden]), [""; 0]);
    assert_eq!(announced(vec![message(12, 0.)]), ["Message 12"]);
    let mut more = content(0.);
    more.1.push_child(NodeId(14));
    assert_eq!(announced(vec![more, message(14, 5.)]), ["Message 14"]);
}

/// 0 window { 1 list, 30 high, { 2 content { rows 10 to 19, each with a cell 10 higher } } }
#[test]
fn a_row_scrolled_out_of_sight_keeps_its_cell_with_the_focus() {
    let content = |y: f64| {
        let mut content = node(Role::GenericContainer, &(10..20).collect::<Vec<_>>());
        content.set_transform(accesskit::Affine::translate((0., -y)));
        (2, content)
    };
    let mut list = node(Role::ListBox, &[2]);
    list.set_clips_children();
    list.set_bounds(Rect::new(0., 0., 100., 30.));
    let mut nodes = vec![(0, node(Role::Window, &[1])), (1, list), content(0.)];
    for id in 10..20 {
        let mut row = item(Role::ListBoxOption, id == 10);
        let y = (id - 10) as f64 * 10.;
        row.set_bounds(Rect::new(0., y, 100., y + 10.));
        row.set_children(vec![NodeId(id + 10)]);
        nodes.extend([(id, row), (id + 10, Node::new(Role::Button))]);
    }
    let (mut adapter, log) = adapter(nodes);
    let mut scroll = |y, focus| {
        adapter.update(TreeUpdate { focus: NodeId(focus), ..update(vec![content(y)], None) });
        let registered = log.registered.lock().unwrap();
        let mut registered: Vec<_> = registered.keys().copied().map(local).filter(|id| *id >= 10).collect();
        registered.sort_unstable();
        registered
    };
    assert_eq!(scroll(0., 20), [10, 11, 12, 13, 20, 21, 22, 23]);
    assert_eq!(scroll(50., 20), [14, 15, 16, 17, 18, 20, 24, 25, 26, 27, 28]);
    assert_eq!(scroll(0., 20), [10, 11, 12, 13, 20, 21, 22, 23]);
    assert_eq!(scroll(50., 0), [14, 15, 16, 17, 18, 24, 25, 26, 27, 28]);
    // The selected row has gone out of sight and back, which is no other selection.
    assert!(log.selection_changes.lock().unwrap().is_empty());
}

/// Whatever changes, what is registered is what can be reached from the root and from the focus,
/// which is on the bus also in a hidden node, and the child events say how the children of a node
/// that stays have changed.
#[test]
fn random_changes_are_told_in_full() {
    struct Random(u64);
    impl Random {
        fn below(&mut self, end: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % end
        }
    }

    const NODES: u64 = 14;
    /// Every node in the tree, by id, after a few changes of `old`.
    fn change(random: &mut Random, old: &[Option<(u64, Node)>]) -> Vec<Option<(u64, Node)>> {
        let mut new = old.to_vec();
        for _ in 0..=random.below(3) {
            let id = random.below(NODES - 1) as usize + 1;
            if new[id].is_none() || random.below(3) == 0 {
                let parent = random.below(id as u64);
                let roles = [Role::GenericContainer, Role::Group, Role::List, Role::Button];
                let mut node = Node::new(roles[random.below(4) as usize]);
                if random.below(5) == 0 {
                    node.set_hidden();
                }
                if random.below(3) == 0 {
                    node.set_clips_children();
                }
                new[id] = Some((parent, node));
            }
            let (_, node) = new[id].as_mut().unwrap();
            match random.below(5) {
                0 => new[id] = None,
                1 => node.set_transform(accesskit::Affine::translate((0., random.below(60) as f64))),
                2 | 3 => {
                    let y = random.below(60) as f64;
                    node.set_bounds(Rect::new(0., y, 10., y + 5. + random.below(20) as f64));
                }
                _ if node.is_hidden() => node.clear_hidden(),
                _ => node.set_hidden(),
            }
        }
        // What is in a node that is gone goes with it.
        for id in 1..NODES as usize {
            if new[id].as_ref().is_some_and(|(parent, _)| new[*parent as usize].is_none()) {
                new[id] = None;
            }
        }
        for id in 0..NODES {
            let children: Vec<_> = (id + 1..NODES)
                .filter(|child| new[*child as usize].as_ref().is_some_and(|(parent, _)| *parent == id))
                .map(NodeId)
                .collect();
            if let Some((_, node)) = &mut new[id as usize] {
                node.set_children(children);
            }
        }
        new
    }

    fn on_bus(adapter: &Adapter, registered: &[FullNodeId], focus: u64) -> std::collections::BTreeMap<u64, Vec<u64>> {
        fn visit(node: &PlatformNode, found: &mut std::collections::BTreeMap<u64, Vec<u64>>) {
            let children: Vec<FullNodeId> = node.map_children(|child| child).unwrap();
            let mut ids: Vec<_> = children.iter().copied().map(local).collect();
            ids.sort_unstable();
            assert_eq!(found.insert(local(node.id()), ids), None);
            for child in children {
                visit(&node.relative(child), found);
            }
        }
        let mut found = Default::default();
        let root = adapter.root_id();
        visit(&adapter.platform_node(root), &mut found);
        if !found.contains_key(&focus) {
            let focus = *registered.iter().find(|id| local(**id) == focus).expect("the focus is not registered");
            visit(&adapter.platform_node(focus), &mut found);
        }
        found
    }

    for seed in 1..=300 {
        let mut random = Random(u64::wrapping_mul(seed, 0x9E37_79B9_7F4A_7C15));
        let mut nodes = vec![None; NODES as usize];
        nodes[0] = Some((0, Node::new(Role::Window)));
        let (mut adapter, log) = adapter(vec![(0, Node::new(Role::Window))]);
        let mut old = on_bus(&adapter, &[], 0);
        for step in 0..40 {
            let new_nodes = change(&mut random, &nodes);
            let changed = (0..NODES as usize)
                .filter(|id| {
                    let node = |nodes: &[Option<(u64, Node)>]| nodes[*id].as_ref().map(|(_, node)| node.clone());
                    node(&new_nodes).is_some() && node(&new_nodes) != node(&nodes)
                })
                .map(|id| (id as u64, new_nodes[id].as_ref().unwrap().1.clone()))
                .collect();
            nodes = new_nodes;
            let mut focus = random.below(NODES);
            if nodes[focus as usize].is_none() {
                focus = 0;
            }
            adapter.update(TreeUpdate { focus: NodeId(focus), ..update(changed, None) });

            let registered: Vec<_> = log.registered.lock().unwrap().keys().copied().collect();
            let new = on_bus(&adapter, &registered, focus);
            let mut registered = locals(registered);
            registered.sort_unstable();
            assert_eq!(registered, new.keys().copied().collect::<Vec<_>>(), "seed {seed}, step {step}");

            let parents = std::mem::take(&mut *log.parents.lock().unwrap());
            let events = std::mem::take(&mut *log.children.lock().unwrap());
            let mut told = old.clone();
            for (parent, event) in parents.iter().zip(&events) {
                let children = told.entry(*parent).or_default();
                if let Some(removed) = event.strip_prefix('-') {
                    let removed: u64 = removed.parse().unwrap();
                    let index = children.iter().position(|child| *child == removed);
                    children.remove(index.expect("removed a node that was not there"));
                } else {
                    children.push(event.split_once(':').unwrap().1.parse().unwrap());
                }
            }
            for (id, children) in &new {
                if old.contains_key(id) {
                    let mut told = told[id].clone();
                    told.sort_unstable();
                    assert_eq!(&told, children, "children of {id}, seed {seed}, step {step}");
                }
            }
            old = new;
        }
    }
}

/// Orca speaks the selection of every container that changes, and a container that has just come
/// has not changed.
#[test]
fn a_new_container_does_not_change_its_selection() {
    let tree = |selected: u64| {
        let mut nodes = vec![(1, node(Role::Tree, &[10, 11]))];
        nodes.extend([10, 11].map(|id| (id, item(Role::TreeItem, id == selected))));
        nodes
    };
    let tabs = |selected: u64, hidden| {
        let mut list = node(Role::TabList, &[20, 21]);
        if hidden {
            list.set_hidden();
        }
        let mut nodes = vec![(2, list)];
        nodes.extend([20, 21].map(|id| (id, item(Role::Tab, id == selected))));
        nodes
    };
    let window = |children: &[u64]| vec![(0, node(Role::Window, children))];
    let (mut adapter, log) = adapter([window(&[1]), tree(10)].concat());
    let mut changes = |nodes: Vec<Vec<(u64, Node)>>| {
        log.selection_changes.lock().unwrap().clear();
        adapter.update(update(nodes.concat(), None));
        log.selection_changes.lock().unwrap().clone()
    };
    assert_eq!(changes(vec![window(&[1, 2]), tree(11), tabs(20, false)]), [1]);
    assert_eq!(changes(vec![tabs(21, false)]), [2]);
    assert_eq!(changes(vec![tabs(21, true)]), [0; 0]);
    assert_eq!(changes(vec![tabs(21, false)]), [0; 0], "shown again");
    // A new item that is selected does change it.
    let more = vec![(2, node(Role::TabList, &[20, 21, 22])), (22, item(Role::Tab, true))];
    assert_eq!(changes(vec![more]), [2]);
}

#[test]
fn a_splitter_that_can_be_moved_is_a_split_pane() {
    let mut splitter = Node::new(Role::Splitter);
    let role = |splitter: &Node| {
        let (adapter, _) = adapter(vec![(0, node(Role::Window, &[1])), (1, splitter.clone())]);
        find(&adapter, 1).role().unwrap()
    };
    assert_eq!(role(&splitter), AtspiRole::Separator);
    splitter.set_numeric_value(200.);
    assert_eq!(role(&splitter), AtspiRole::Separator);
    splitter.add_action(Action::Focus);
    assert_eq!(role(&splitter), AtspiRole::SplitPane);
    splitter.clear_numeric_value();
    assert_eq!(role(&splitter), AtspiRole::Separator);
}

/// Orca speaks every change of the name of what has the focus.
#[test]
fn the_name_of_a_focused_item_changes_silently() {
    let nodes = |role, step: u32, live| {
        let mut item = labelled(role, &format!("Download, {step} %"));
        if live {
            item.set_live(accesskit::Live::Polite);
        }
        let other = labelled(role, &format!("Upload, {step} %"));
        vec![(0, node(Role::Window, &[1])), (1, node(Role::Group, &[2, 3])), (2, item), (3, other)]
    };
    for role in [Role::ListBoxOption, Role::TreeItem, Role::Row, Role::Cell, Role::GridCell, Role::Button] {
        let (mut adapter, log) = adapter(nodes(role, 0, false));
        let mut changes = |focus, step, live| {
            log.name_changes.lock().unwrap().clear();
            adapter.update(TreeUpdate { focus: NodeId(focus), ..update(nodes(role, step, live), None) });
            let changes = log.name_changes.lock().unwrap().iter().map(|(id, _)| *id).collect::<Vec<_>>();
            let mut changes = changes;
            changes.sort_unstable();
            changes
        };
        let silent = role != Role::Button;
        // The focus comes to it together with the name.
        assert_eq!(changes(2, 1, false), [2, 3], "{role:?}");
        assert_eq!(changes(2, 2, false), if silent { vec![3] } else { vec![2, 3] }, "{role:?}");
        // What is live is still announced.
        assert_eq!(changes(2, 3, true), if silent { vec![3] } else { vec![2, 3] }, "{role:?}");
        assert_eq!(changes(3, 4, false), [2, 3], "{role:?}");
        assert_eq!(*log.announcements.lock().unwrap(), ["Download, 3 %"]);
        // libatspi must not answer with the name it knows.
        assert_eq!(find(&adapter, 2).state().contains(State::Transient), silent, "{role:?}");
    }
}

/// Orca looks for the document of a browser window by this relation (AccessKit #778).
#[test]
fn a_window_embeds_the_documents_in_it() {
    let mut other = node(Role::RootWebArea, &[]);
    other.set_hidden();
    let nodes = |document| vec![
        (0, node(Role::Window, &[1, 2])),
        (1, node(Role::Group, &[3, 4])),
        (2, Node::new(Role::UrlInput)),
        (3, node(document, &[5])),
        (4, other.clone()),
        // A frame in the document.
        (5, node(Role::RootWebArea, &[])),
    ];
    let (mut adapter, _) = adapter(nodes(Role::RootWebArea));
    let related = |adapter: &Adapter, id, relation| {
        find(adapter, id).relation_set(local).unwrap().remove(&relation).unwrap_or_default()
    };
    assert_eq!(related(&adapter, 0, RelationType::Embeds), [3]);
    assert_eq!(related(&adapter, 3, RelationType::EmbeddedBy), [0]);
    assert_eq!(related(&adapter, 5, RelationType::EmbeddedBy), [0; 0]);
    // The document in the tab that is shown now.
    let mut hidden = node(Role::RootWebArea, &[5]);
    hidden.set_hidden();
    adapter.update(update(vec![(3, hidden), (4, node(Role::RootWebArea, &[]))], None));
    assert_eq!(related(&adapter, 0, RelationType::Embeds), [4]);
    // Only the role changes.
    adapter.update(update(vec![(4, node(Role::Group, &[]))], None));
    assert_eq!(related(&adapter, 0, RelationType::Embeds), [0; 0]);
}

/// The nodes that a screen reader finds by going down from the root.
fn reachable(adapter: &Adapter) -> Vec<u64> {
    fn collect(node: &PlatformNode, found: &mut Vec<u64>) {
        found.push(local(node.id()));
        let children: Vec<FullNodeId> = node.map_children(|child| child).unwrap();
        for child in children {
            collect(&node.relative(child), found);
        }
    }
    let mut found = Vec::new();
    collect(&adapter.platform_node(adapter.root_id()), &mut found);
    found.sort();
    found
}

fn registered(log: &Log) -> Vec<u64> {
    let mut found: Vec<_> = log.registered.lock().unwrap().keys().map(|id| local(*id)).collect();
    found.sort();
    found
}

/// A list that clips, with its rows in the container that is scrolled, and a button in each row.
#[test]
fn what_is_in_sight_is_what_is_on_the_bus() {
    let rows: Vec<u64> = (10..30).collect();
    let content = |y: f64| {
        let mut content = node(Role::GenericContainer, &rows);
        content.set_transform(accesskit::Affine::translate((0.0, -y)));
        content
    };
    let list = |height| {
        let mut view = node(Role::List, &[2]);
        view.set_clips_children();
        view.set_bounds(Rect::new(0.0, 0.0, 100.0, height));
        view
    };
    let mut nodes = vec![
        (0, node(Role::Window, &[1])),
        (1, list(45.0)),
        (2, content(0.0)),
    ];
    for (index, &id) in rows.iter().enumerate() {
        let bounds = Rect::new(0.0, index as f64 * 10.0, 100.0, index as f64 * 10.0 + 10.0);
        let mut row = node(Role::ListItem, &[id + 100]);
        row.set_bounds(bounds);
        let mut label = labelled(Role::Button, "Open");
        label.set_bounds(bounds);
        nodes.extend([(id, row), (id + 100, label)]);
    }
    let (mut adapter, log) = adapter(nodes);
    assert_eq!(registered(&log), reachable(&adapter));
    assert!(reachable(&adapter).contains(&113));
    assert!(!reachable(&adapter).contains(&125));

    for y in [30.0, 95.0, 0.0] {
        adapter.update(update(vec![(2, content(y))], None));
        assert_eq!(registered(&log), reachable(&adapter), "scrolled to {y}");
    }
    for height in [85.0, 15.0] {
        adapter.update(update(vec![(1, list(height))], None));
        assert_eq!(registered(&log), reachable(&adapter), "{height} high");
    }
    let mut open = list(15.0);
    open.clear_clips_children();
    adapter.update(update(vec![(1, open)], None));
    assert_eq!(registered(&log), reachable(&adapter));
    adapter.update(update(vec![(1, list(15.0))], None));
    assert_eq!(registered(&log), reachable(&adapter));
}

/// A plain container is on the bus itself while it has the focus, and what is beside it in a list
/// that clips is there if it is in sight.
#[test]
fn a_focused_container_that_moves_takes_its_neighbors_along() {
    let list = {
        let mut list = node(Role::List, &[10, 11]);
        list.set_clips_children();
        list.set_bounds(Rect::new(0.0, 0.0, 100.0, 50.0));
        list
    };
    let at = |role, y: f64| {
        let mut item = node(role, &[]);
        item.set_bounds(Rect::new(0.0, y, 100.0, y + 10.0));
        item
    };
    let (mut adapter, log) = adapter(vec![
        (0, node(Role::Window, &[1])),
        (1, list),
        (10, at(Role::ListItem, 100.0)),
        (11, at(Role::GenericContainer, 110.0)),
    ]);
    let focused = |nodes| TreeUpdate { focus: NodeId(11), ..update(nodes, None) };
    adapter.update(focused(vec![]));
    assert_eq!(registered(&log), [0, 1, 11]);
    for (y, expected) in [(20.0, vec![0, 1, 10, 11]), (110.0, vec![0, 1, 11])] {
        adapter.update(focused(vec![(11, at(Role::GenericContainer, y))]));
        assert_eq!(registered(&log), expected, "moved to {y}");
        assert_eq!(registered(&log), reachable(&adapter), "moved to {y}");
    }
}

fn focus_on(focus: u64, nodes: Vec<(u64, Node)>) -> TreeUpdate {
    TreeUpdate { focus: NodeId(focus), ..update(nodes, None) }
}

fn hidden(mut node: Node) -> Node {
    node.set_hidden();
    node
}

/// Events are sent for a node that has the focus, so a screen reader has to find it on the bus also
/// if what it is in is hidden when the application starts to be accessible.
#[test]
fn the_focus_is_on_the_bus_from_the_start_also_in_a_hidden_node() {
    let (log, app) = (Log::default(), AppContext::new(None));
    let nodes = vec![
        (0, node(Role::Window, &[1, 2])),
        (1, hidden(node(Role::Group, &[10]))),
        (10, node(Role::GenericContainer, &[11, 12])),
        (11, node(Role::Button, &[])),
        (12, node(Role::Button, &[])),
        (2, node(Role::Button, &[])),
    ];
    let first = TreeUpdate { focus: NodeId(11), ..update(nodes, Some(0)) };
    let mut adapter =
        Adapter::new(&app, log.clone(), first, true, WindowBounds::default(), log.clone());
    assert_eq!(registered(&log), [0, 2, 11]);
    let items: Vec<(u64, i32)> = adapter
        .platform_root()
        .map_descendant_cache_nodes(|item| (local(item.id), item.index_in_parent))
        .unwrap();
    assert_eq!(items, [(0, 0), (2, 0), (11, 0)]);
    let items: Vec<u64> =
        adapter.platform_root().map_descendants(|item, _, _| local(item.id())).unwrap();
    assert_eq!(items, [0, 2, 11]);

    adapter.update(focus_on(2, vec![]));
    assert_eq!(registered(&log), [0, 2]);
    adapter.update(focus_on(12, vec![]));
    assert_eq!(registered(&log), [0, 2, 12]);
    drop(adapter);
    assert_eq!(registered(&log), [0u64; 0]);
}

/// The window stays a child of the application.
#[test]
fn a_window_that_is_hidden_stays_on_the_bus() {
    let window = || node(Role::Window, &[1]);
    let (mut adapter, log) = adapter(vec![
        (0, window()),
        (1, node(Role::Group, &[2])),
        (2, node(Role::Button, &[])),
    ]);
    adapter.update(focus_on(2, vec![(0, hidden(window()))]));
    assert_eq!(registered(&log), [0, 2]);
    let is_button = |id: &&FullNodeId| local(**id) == 2;
    let button = *log.registered.lock().unwrap().keys().find(is_button).unwrap();
    let button = adapter.platform_node(button);
    assert_eq!(button.parent().unwrap(), NodeIdOrRoot::Node(adapter.root_id()));
    adapter.update(focus_on(0, vec![]));
    assert_eq!(registered(&log), [0]);
    adapter.update(focus_on(0, vec![(0, window())]));
    assert_eq!(registered(&log), [0, 1, 2]);
}

/// What has the focus stays when what it is in is hidden, but not what is in it.
#[test]
fn what_is_in_the_focus_is_hidden_with_what_that_is_in() {
    for around in [Role::Group, Role::GenericContainer, Role::Window] {
        let is_window = around == Role::Window;
        let outer = || node(around, if is_window { &[2] } else { &[2, 4] });
        let mut nodes = vec![(2, node(Role::List, &[3])), (3, node(Role::ListItem, &[]))];
        let id = if is_window {
            nodes.push((0, outer()));
            0
        } else {
            nodes.extend([
                (0, node(Role::Window, &[1])),
                (1, outer()),
                (4, node(Role::Button, &[])),
            ]);
            1
        };
        let (mut adapter, log) = adapter(nodes);
        adapter.update(focus_on(2, vec![]));
        let shown = registered(&log);
        adapter.update(focus_on(2, vec![(id, hidden(outer()))]));
        assert_eq!(registered(&log), [0, 2], "{around:?}");
        adapter.update(focus_on(2, vec![(id, outer())]));
        assert_eq!(registered(&log), shown, "{around:?}");
    }
}

/// A list out of sight is only on the bus while it has the focus. When a plain container in it gets
/// that, what is in the container stays.
#[test]
fn what_is_in_a_container_stays_when_that_gets_the_focus_of_the_list() {
    let at = |mut node: Node, y: f64| {
        node.set_bounds(Rect::new(0.0, y, 100.0, y + 10.0));
        node
    };
    let mut view = at(node(Role::ScrollView, &[2, 3, 4]), 0.0);
    view.set_clips_children();
    let (mut adapter, log) = adapter(vec![
        (0, node(Role::Window, &[1])),
        (1, view),
        (2, at(node(Role::Button, &[]), 0.0)),
        (3, at(node(Role::Button, &[]), 100.0)),
        (4, at(node(Role::List, &[5, 6]), 200.0)),
        (5, node(Role::GenericContainer, &[7])),
        (6, node(Role::ListItem, &[])),
        (7, node(Role::ListItem, &[])),
    ]);
    // Several times, because the changes of an update come in any order.
    for _ in 0..20 {
        adapter.update(focus_on(4, vec![]));
        assert_eq!(registered(&log), [0, 1, 2, 3, 4, 6, 7]);
        adapter.update(focus_on(5, vec![]));
        assert_eq!(registered(&log), [0, 1, 2, 3, 5, 7]);
    }
}

/// Trees with hidden, clipping and plain nodes, any of which can have the focus, go through random
/// updates. What is on the bus is then what a new adapter puts there.
#[test]
fn what_is_on_the_bus_does_not_depend_on_the_way_there() {
    let mut seed = 11u64;
    let mut random = |end: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % end
    };
    const ROLES: [Role; 5] =
        [Role::GenericContainer, Role::Group, Role::List, Role::ListItem, Role::TextRun];
    for case in 0..400 {
        let count = 5 + random(12);
        let mut nodes: Vec<Node> =
            (0..count).map(|_| node(ROLES[random(5) as usize], &[])).collect();
        nodes[0] = node(Role::Window, &[]);
        for id in 1..count {
            nodes[random(id) as usize].push_child(NodeId(id));
        }
        let all = |nodes: &[Node]| (0..).zip(nodes.iter().cloned()).collect::<Vec<_>>();
        let (mut adapter, log) = adapter(all(&nodes));
        for step in 0..12 {
            let mut changed = Vec::new();
            for _ in 0..random(4) {
                let id = random(count);
                let node = &mut nodes[id as usize];
                match random(5) {
                    0 if node.is_hidden() => node.clear_hidden(),
                    0 => node.set_hidden(),
                    1 if node.clips_children() => node.clear_clips_children(),
                    1 => node.set_clips_children(),
                    2 if id != 0 => node.set_role(ROLES[random(5) as usize]),
                    _ => {
                        let y = random(12) as f64 * 10.0;
                        let height = 10.0 + random(3) as f64 * 20.0;
                        node.set_bounds(Rect::new(0.0, y, 10.0, y + height));
                    }
                }
                changed.push(id);
            }
            changed.sort();
            changed.dedup();
            let changed = changed.into_iter().map(|id| (id, nodes[id as usize].clone())).collect();
            let focus = random(count);
            adapter.update(focus_on(focus, changed));

            let (new_log, app) = (Log::default(), AppContext::new(None));
            let first = TreeUpdate { focus: NodeId(focus), ..update(all(&nodes), Some(0)) };
            let new = Adapter::new(
                &app,
                new_log.clone(),
                first,
                true,
                WindowBounds::default(),
                new_log.clone(),
            );
            assert_eq!(registered(&log), registered(&new_log), "case {case}, step {step}");
            drop(new);
            assert_eq!(registered(&new_log), [0u64; 0], "case {case}, step {step}");
        }
    }
}
