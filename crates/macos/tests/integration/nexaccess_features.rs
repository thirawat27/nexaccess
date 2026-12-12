// Copyright 2026 The nexaccess-macos contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! What nexaccess-macos adds to accesskit_macos, read back through the NSAccessibility methods
//! VoiceOver calls.

use std::{cell::RefCell, ffi::c_void, rc::Rc};

use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, CustomAction, Node,
    NodeId, Role, TreeId, TreeInfo, TreeUpdate,
};
use nexaccess_macos::Adapter;
use objc2::rc::Id;
use objc2::runtime::AnyObject;
use objc2::{msg_send, msg_send_id};
use objc2_app_kit::NSAccessibilityCustomAction;
use objc2_foundation::{NSArray, NSInteger, NSNumber, NSObject, NSRange, NSString};

use crate::harness::{Test, tests};
use crate::util::new_view;

pub const TESTS: &[Test] = tests![
    a_table_counts_its_rows_and_columns,
    a_table_finds_the_cell_at_a_column_and_row,
    cells_know_their_rows_and_columns,
    a_table_lists_its_headers,
    rows_know_their_index,
    setting_expanded_asks_the_program_to_expand,
    custom_actions_are_offered_and_performed,
    a_heading_exposes_its_level_as_its_value,
    an_outline_lists_every_visible_row,
    outline_rows_know_what_they_disclose,
];

const ROOT: NodeId = NodeId(0);
const TABLE: NodeId = NodeId(1);
const HEADER_GROUP: NodeId = NodeId(10);
const HEADER_ROW: NodeId = NodeId(2);
const ROW_ANN: NodeId = NodeId(3);
const ROW_MERGED: NodeId = NodeId(4);
const NAME_HEADER: NodeId = NodeId(20);
const AGE_HEADER: NodeId = NodeId(21);
const ANN: NodeId = NodeId(30);
const ANN_AGE: NodeId = NodeId(31);
const MERGED: NodeId = NodeId(40);
const MORE: NodeId = NodeId(5);
const HEADING: NodeId = NodeId(6);
const FILES: NodeId = NodeId(50);
const SRC: NodeId = NodeId(51);
const MAIN_RS: NodeId = NodeId(52);
const DOCS: NodeId = NodeId(53);

fn node(role: Role, author_id: &str, label: Option<&str>, children: &[NodeId]) -> Node {
    let mut node = Node::new(role);
    node.set_author_id(author_id);
    if let Some(label) = label {
        node.set_label(label);
    }
    node.set_children(children.to_vec());
    node
}

//  | Name     | Age |
//  | Ann      | 30  |
//  | merged (2 cols)|
fn tree() -> TreeUpdate {
    let mut more = node(Role::Button, "more", Some("More"), &[]);
    more.set_expanded(false);
    more.add_action(Action::Click);
    more.add_action(Action::Expand);
    more.add_action(Action::Collapse);
    more.add_action(Action::CustomAction);
    more.set_custom_actions(vec![CustomAction {
        id: 7,
        description: "Delete".into(),
    }]);

    let mut merged = node(Role::Cell, "merged", Some("merged"), &[]);
    merged.set_column_span(2);

    let mut heading = node(Role::Heading, "heading", Some("Section"), &[]);
    heading.set_level(2);

    // Files
    //   src (expanded)
    //     main.rs
    //   docs (collapsed)
    let mut src = node(Role::TreeItem, "src", Some("src"), &[MAIN_RS]);
    src.set_level(1);
    src.set_expanded(true);
    let mut main_rs = node(Role::TreeItem, "main.rs", Some("main.rs"), &[]);
    main_rs.set_level(2);
    let mut docs = node(Role::TreeItem, "docs", Some("docs"), &[]);
    docs.set_level(1);
    docs.set_expanded(false);

    TreeUpdate {
        nodes: vec![
            (
                ROOT,
                node(Role::Window, "root", None, &[TABLE, MORE, HEADING, FILES]),
            ),
            (
                TABLE,
                node(
                    Role::Table,
                    "table",
                    Some("People"),
                    &[HEADER_GROUP, ROW_ANN, ROW_MERGED],
                ),
            ),
            (
                HEADER_GROUP,
                node(Role::RowGroup, "header-group", None, &[HEADER_ROW]),
            ),
            (
                HEADER_ROW,
                node(Role::Row, "header-row", None, &[NAME_HEADER, AGE_HEADER]),
            ),
            (ROW_ANN, node(Role::Row, "row-ann", None, &[ANN, ANN_AGE])),
            (ROW_MERGED, node(Role::Row, "row-merged", None, &[MERGED])),
            (
                NAME_HEADER,
                node(Role::ColumnHeader, "name-header", Some("Name"), &[]),
            ),
            (
                AGE_HEADER,
                node(Role::ColumnHeader, "age-header", Some("Age"), &[]),
            ),
            (ANN, node(Role::RowHeader, "ann", Some("Ann"), &[])),
            (ANN_AGE, node(Role::Cell, "ann-age", Some("30"), &[])),
            (MERGED, merged),
            (MORE, more),
            (HEADING, heading),
            (
                FILES,
                node(Role::Tree, "files", Some("Files"), &[SRC, DOCS]),
            ),
            (SRC, src),
            (MAIN_RS, main_rs),
            (DOCS, docs),
        ],
        tree: Some(TreeInfo::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus: ROOT,
    }
}

struct FullTree;

impl ActivationHandler for FullTree {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        Some(tree())
    }
}

#[derive(Clone, Default)]
struct Recorder(Rc<RefCell<Vec<ActionRequest>>>);

impl ActionHandler for Recorder {
    fn do_action(&mut self, request: ActionRequest) {
        self.0.borrow_mut().push(request);
    }
}

struct Fixture {
    // Kept alive for as long as the platform nodes are used.
    _view: Id<objc2_app_kit::NSView>,
    _adapter: Adapter,
    actions: Recorder,
    top: Vec<Id<NSObject>>,
}

impl Fixture {
    fn new() -> Self {
        let view = new_view();
        let actions = Recorder::default();
        let mut adapter = unsafe {
            Adapter::new(
                &*view as *const objc2_app_kit::NSView as *mut c_void,
                true,
                actions.clone(),
            )
        };
        let children = adapter.view_children(&mut FullTree);
        let top = unsafe { &*children }.to_vec_retained();
        Self {
            _view: view,
            _adapter: adapter,
            actions,
            top,
        }
    }

    /// The platform node whose `accessibilityIdentifier` is `id`.
    fn find(&self, id: &str) -> Id<NSObject> {
        fn search(elements: &[Id<NSObject>], id: &str) -> Option<Id<NSObject>> {
            for element in elements {
                if identifier(element).as_deref() == Some(id) {
                    return Some(element.clone());
                }
                if let Some(found) = search(&children(element), id) {
                    return Some(found);
                }
            }
            None
        }
        search(&self.top, id).unwrap_or_else(|| panic!("no element with identifier {id}"))
    }

    fn requests(&self) -> Vec<ActionRequest> {
        self.actions.0.borrow().clone()
    }
}

fn identifier(element: &NSObject) -> Option<String> {
    let id: Option<Id<NSString>> = unsafe { msg_send_id![element, accessibilityIdentifier] };
    id.map(|id| id.to_string())
}

fn children(element: &NSObject) -> Vec<Id<NSObject>> {
    let children: Option<Id<NSArray<NSObject>>> =
        unsafe { msg_send_id![element, accessibilityChildren] };
    children.map(|c| c.to_vec_retained()).unwrap_or_default()
}

fn identifiers(array: Option<Id<NSArray<NSObject>>>) -> Vec<String> {
    array
        .map(|a| a.to_vec_retained())
        .unwrap_or_default()
        .iter()
        .filter_map(|element| identifier(element))
        .collect()
}

fn a_table_counts_its_rows_and_columns() {
    let fixture = Fixture::new();
    let table = fixture.find("table");
    let rows: NSInteger = unsafe { msg_send![&*table, accessibilityRowCount] };
    let columns: NSInteger = unsafe { msg_send![&*table, accessibilityColumnCount] };
    assert_eq!((rows, columns), (3, 2));
    let row_ids = identifiers(unsafe { msg_send_id![&*table, accessibilityRows] });
    assert_eq!(row_ids, ["header-row", "row-ann", "row-merged"]);
}

fn a_table_finds_the_cell_at_a_column_and_row() {
    let fixture = Fixture::new();
    let table = fixture.find("table");
    let cell_at = |column: NSInteger, row: NSInteger| {
        let cell: Option<Id<NSObject>> =
            unsafe { msg_send_id![&*table, accessibilityCellForColumn: column, row: row] };
        cell.and_then(|cell| identifier(&cell))
    };
    assert_eq!(cell_at(0, 0).as_deref(), Some("name-header"));
    assert_eq!(cell_at(1, 1).as_deref(), Some("ann-age"));
    // The merged cell covers both columns of the last row.
    assert_eq!(cell_at(0, 2).as_deref(), Some("merged"));
    assert_eq!(cell_at(1, 2).as_deref(), Some("merged"));
    assert_eq!(cell_at(2, 0), None);
    assert_eq!(cell_at(0, 3), None);
}

fn cells_know_their_rows_and_columns() {
    let fixture = Fixture::new();
    let ranges = |id: &str| {
        let cell = fixture.find(id);
        let rows: NSRange = unsafe { msg_send![&*cell, accessibilityRowIndexRange] };
        let columns: NSRange = unsafe { msg_send![&*cell, accessibilityColumnIndexRange] };
        (
            (rows.location, rows.length),
            (columns.location, columns.length),
        )
    };
    assert_eq!(ranges("ann-age"), ((1, 1), (1, 1)));
    assert_eq!(ranges("merged"), ((2, 1), (0, 2)));
}

fn a_table_lists_its_headers() {
    let fixture = Fixture::new();
    let table = fixture.find("table");
    let columns =
        identifiers(unsafe { msg_send_id![&*table, accessibilityColumnHeaderUIElements] });
    let rows = identifiers(unsafe { msg_send_id![&*table, accessibilityRowHeaderUIElements] });
    assert_eq!(columns, ["name-header", "age-header"]);
    assert_eq!(rows, ["ann"]);
}

fn rows_know_their_index() {
    let fixture = Fixture::new();
    let row = fixture.find("row-merged");
    let index: NSInteger = unsafe { msg_send![&*row, accessibilityIndex] };
    assert_eq!(index, 2);
}

fn setting_expanded_asks_the_program_to_expand() {
    let fixture = Fixture::new();
    let more = fixture.find("more");
    let expanded: bool = unsafe { msg_send![&*more, isAccessibilityExpanded] };
    assert!(!expanded);
    let _: () = unsafe { msg_send![&*more, setAccessibilityExpanded: true] };
    let requests = fixture.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].action, Action::Expand);
    assert_eq!(requests[0].target_node, MORE);
}

fn custom_actions_are_offered_and_performed() {
    let fixture = Fixture::new();
    let more = fixture.find("more");
    let actions: Option<Id<NSArray<NSAccessibilityCustomAction>>> =
        unsafe { msg_send_id![&*more, accessibilityCustomActions] };
    let actions = actions.expect("custom actions").to_vec_retained();
    assert_eq!(actions.len(), 1);
    assert_eq!(unsafe { actions[0].name() }.to_string(), "Delete");

    let performed: bool = unsafe { msg_send![&*more, nexaccessPerformCustomAction: &*actions[0]] };
    assert!(performed);
    let requests = fixture.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].action, Action::CustomAction);
    assert_eq!(requests[0].data, Some(ActionData::CustomAction(7)));
}

fn a_heading_exposes_its_level_as_its_value() {
    let fixture = Fixture::new();
    let heading = fixture.find("heading");
    let value: Option<Id<AnyObject>> = unsafe { msg_send_id![&*heading, accessibilityValue] };
    let value = value.expect("a value");
    let number: &NSNumber = unsafe { &*(Id::as_ptr(&value) as *const NSNumber) };
    assert_eq!(number.doubleValue(), 2.0);
}

fn an_outline_lists_every_visible_row() {
    let fixture = Fixture::new();
    let files = fixture.find("files");
    // NSOutlineView gives every visible row, at every level, in the order they are shown.
    let rows = identifiers(unsafe { msg_send_id![&*files, accessibilityRows] });
    assert_eq!(rows, ["src", "main.rs", "docs"]);
}

fn outline_rows_know_what_they_disclose() {
    let fixture = Fixture::new();
    let disclosed = |id: &str| {
        let row = fixture.find(id);
        identifiers(unsafe { msg_send_id![&*row, accessibilityDisclosedRows] })
    };
    let disclosed_by = |id: &str| {
        let row = fixture.find(id);
        let parent: Option<Id<NSObject>> =
            unsafe { msg_send_id![&*row, accessibilityDisclosedByRow] };
        parent.and_then(|parent| identifier(&parent))
    };
    assert_eq!(disclosed("src"), ["main.rs"]);
    assert!(disclosed("docs").is_empty());
    assert_eq!(disclosed_by("main.rs").as_deref(), Some("src"));
    assert_eq!(disclosed_by("src"), None);
}
