// Copyright 2026 The nexaccess-macos contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! What nexaccess-macos adds to accesskit_macos, read back through the NSAccessibility methods
//! VoiceOver calls.

use std::{cell::RefCell, ffi::c_void, rc::Rc};

use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, CustomAction, Invalid,
    Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate,
};
use nexaccess_macos::Adapter;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{AnyThread, class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibilityCustomAction, NSAccessibilityCustomRotor, NSAccessibilityCustomRotorItemResult,
    NSAccessibilityCustomRotorSearchDirection, NSAccessibilityCustomRotorSearchParameters,
    NSAccessibilityCustomRotorType, NSAccessibilityLinkTextAttribute,
    NSAccessibilityMarkedMisspelledTextAttribute,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSDictionary, NSInteger, NSNumber, NSObject, NSPoint, NSRange,
    NSRect, NSString, ns_string,
};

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
    a_heading_has_the_role_voiceover_knows,
    a_landmark_says_what_kind_it_is,
    an_invalid_field_lists_and_answers_ax_invalid,
    an_outline_lists_every_visible_row,
    outline_rows_know_what_they_disclose,
    the_root_offers_rotors_for_what_the_window_has,
    a_rotor_moves_to_the_next_and_previous_item,
    a_rotor_search_starts_where_the_cursor_is,
    rotors_find_links_landmarks_and_form_controls,
    a_table_offers_one_column_per_column,
    a_column_lists_its_cells_and_its_header,
    columns_are_the_same_objects_each_time,
    only_tables_answer_for_columns,
    a_mixed_checkbox_is_not_a_checked_one,
    a_slider_has_a_number_and_a_text,
    text_is_inserted_at_the_selection,
    lines_are_counted_past_runs_without_text,
    a_view_without_a_window_has_no_place_on_the_screen,
    outline_rows_know_their_level,
    an_element_knows_its_language,
    links_and_groups_have_a_description,
    a_control_has_its_keyboard_shortcut,
    only_text_answers_for_text_and_only_settable_values_can_be_set,
    all_of_the_text_is_visible,
    a_disabled_control_lists_a_press_it_refuses,
    a_splitter_that_can_be_moved_has_a_number_and_a_text,
    misspelled_text_is_marked,
    web_content_is_searched_by_predicate,
    a_checked_menu_item_has_a_mark,
    a_link_in_a_text_is_an_attribute_of_it,
    the_window_is_not_what_the_view_is_in,
    an_inactive_window_has_a_focus_too,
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
const NAV: NodeId = NodeId(60);
const LINK: NodeId = NodeId(61);
const NAME_INPUT: NodeId = NodeId(62);
const NOTES: NodeId = NodeId(63);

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
    more.set_keyboard_shortcut("Meta+Alt+M");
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
    heading.set_level(1);

    // Files
    //   src (expanded)
    //     main.rs
    //   docs (collapsed)
    let mut src = node(Role::TreeItem, "src", Some("src"), &[MAIN_RS]);
    src.set_level(0);
    src.set_expanded(true);
    let mut main_rs = node(Role::TreeItem, "main.rs", Some("main.rs"), &[]);
    main_rs.set_level(1);
    let mut docs = node(Role::TreeItem, "docs", Some("docs"), &[]);
    docs.set_level(0);
    docs.set_expanded(false);

    let mut notes = node(Role::Heading, "notes", Some("Notes"), &[]);
    notes.set_level(2);

    TreeUpdate {
        nodes: vec![
            (
                ROOT,
                node(
                    Role::Window,
                    "root",
                    None,
                    &[TABLE, MORE, HEADING, FILES, NAV, NAME_INPUT, NOTES],
                ),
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
            (NAV, node(Role::Navigation, "nav", Some("Site"), &[LINK])),
            (LINK, node(Role::Link, "link", Some("Docs"), &[])),
            (NAME_INPUT, {
                let mut input = node(Role::TextInput, "name-input", Some("Name"), &[]);
                input.set_invalid(Invalid::True);
                input
            }),
            (NOTES, notes),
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
    _view: Retained<objc2_app_kit::NSView>,
    _adapter: Adapter,
    actions: Recorder,
    top: Vec<Retained<NSObject>>,
}

impl Fixture {
    fn new() -> Self {
        Self::with(FullTree)
    }

    fn with(mut tree: impl ActivationHandler) -> Self {
        let view = new_view();
        let actions = Recorder::default();
        let mut adapter = unsafe {
            Adapter::new(
                &*view as *const objc2_app_kit::NSView as *mut c_void,
                true,
                actions.clone(),
            )
        };
        let children = adapter.view_children(&mut tree);
        let top = unsafe { &*children }.to_vec();
        Self {
            _view: view,
            _adapter: adapter,
            actions,
            top,
        }
    }

    /// The platform node whose `accessibilityIdentifier` is `id`.
    fn find(&self, id: &str) -> Retained<NSObject> {
        fn search(elements: &[Retained<NSObject>], id: &str) -> Option<Retained<NSObject>> {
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
    let id: Option<Retained<NSString>> = unsafe { msg_send![element, accessibilityIdentifier] };
    id.map(|id| id.to_string())
}

fn children(element: &NSObject) -> Vec<Retained<NSObject>> {
    let children: Option<Retained<NSArray<NSObject>>> =
        unsafe { msg_send![element, accessibilityChildren] };
    children.map(|c| c.to_vec()).unwrap_or_default()
}

fn identifiers(array: Option<Retained<NSArray<NSObject>>>) -> Vec<String> {
    array
        .map(|a| a.to_vec())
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
    let row_ids = identifiers(unsafe { msg_send![&*table, accessibilityRows] });
    assert_eq!(row_ids, ["header-row", "row-ann", "row-merged"]);
}

fn a_table_finds_the_cell_at_a_column_and_row() {
    let fixture = Fixture::new();
    let table = fixture.find("table");
    let cell_at = |column: NSInteger, row: NSInteger| {
        let cell: Option<Retained<NSObject>> =
            unsafe { msg_send![&*table, accessibilityCellForColumn: column, row: row] };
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
    let columns = identifiers(unsafe { msg_send![&*table, accessibilityColumnHeaderUIElements] });
    let rows = identifiers(unsafe { msg_send![&*table, accessibilityRowHeaderUIElements] });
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
    let actions: Option<Retained<NSArray<NSAccessibilityCustomAction>>> =
        unsafe { msg_send![&*more, accessibilityCustomActions] };
    let actions = actions.expect("custom actions").to_vec();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].name().to_string(), "Delete");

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
    let value: Option<Retained<AnyObject>> = unsafe { msg_send![&*heading, accessibilityValue] };
    let value = value.expect("a value");
    let number: &NSNumber = unsafe { &*(Retained::as_ptr(&value) as *const NSNumber) };
    // AccessKit counts levels from 0, VoiceOver from 1.
    assert_eq!(number.doubleValue(), 2.0);
}

fn an_outline_lists_every_visible_row() {
    let fixture = Fixture::new();
    let files = fixture.find("files");
    // NSOutlineView gives every visible row, at every level, in the order they are shown.
    let rows = identifiers(unsafe { msg_send![&*files, accessibilityRows] });
    assert_eq!(rows, ["src", "main.rs", "docs"]);
}

fn outline_rows_know_what_they_disclose() {
    let fixture = Fixture::new();
    let disclosed = |id: &str| {
        let row = fixture.find(id);
        identifiers(unsafe { msg_send![&*row, accessibilityDisclosedRows] })
    };
    let disclosed_by = |id: &str| {
        let row = fixture.find(id);
        let parent: Option<Retained<NSObject>> =
            unsafe { msg_send![&*row, accessibilityDisclosedByRow] };
        parent.and_then(|parent| identifier(&parent))
    };
    assert_eq!(disclosed("src"), ["main.rs"]);
    assert!(disclosed("docs").is_empty());
    assert_eq!(disclosed_by("main.rs").as_deref(), Some("src"));
    assert_eq!(disclosed_by("src"), None);
}

fn rotors(element: &NSObject) -> Vec<Retained<NSAccessibilityCustomRotor>> {
    let rotors: Option<Retained<NSArray<NSAccessibilityCustomRotor>>> =
        unsafe { msg_send![element, accessibilityCustomRotors] };
    rotors.map(|r| r.to_vec()).unwrap_or_default()
}

fn rotor_of_type(
    fixture: &Fixture,
    wanted: NSAccessibilityCustomRotorType,
) -> Retained<NSAccessibilityCustomRotor> {
    rotors(&fixture.find("root"))
        .into_iter()
        .find(|rotor| rotor.r#type() == wanted)
        .expect("a rotor of that type")
}

/// Asks the rotor's own delegate, as VoiceOver does, for the item after (or before) `current`.
fn search(
    fixture: &Fixture,
    rotor: &NSAccessibilityCustomRotor,
    current: Option<&str>,
    forward: bool,
    filter: &str,
) -> Option<String> {
    let parameters = NSAccessibilityCustomRotorSearchParameters::new();
    parameters.setSearchDirection(if forward {
        NSAccessibilityCustomRotorSearchDirection::Next
    } else {
        NSAccessibilityCustomRotorSearchDirection::Previous
    });
    parameters.setFilterString(&NSString::from_str(filter));
    if let Some(current) = current {
        let element = fixture.find(current);
        let item: Retained<NSAccessibilityCustomRotorItemResult> = unsafe {
            msg_send![
                NSAccessibilityCustomRotorItemResult::alloc(),
                initWithTargetElement: &*element
            ]
        };
        parameters.setCurrentItem(Some(&item));
    }
    let delegate = rotor.itemSearchDelegate().expect("a search delegate");
    let result: Option<Retained<NSAccessibilityCustomRotorItemResult>> =
        unsafe { msg_send![&*delegate, rotor: rotor, resultForSearchParameters: &*parameters] };
    let target = result.and_then(|result| result.targetElement())?;
    identifier(unsafe { &*(Retained::as_ptr(&target) as *const NSObject) })
}

fn the_root_offers_rotors_for_what_the_window_has() {
    let fixture = Fixture::new();
    let root_rotors = rotors(&fixture.find("root"));
    let types: Vec<NSInteger> = root_rotors.iter().map(|r| r.r#type().0).collect();
    assert_eq!(
        types,
        [
            NSAccessibilityCustomRotorType::Heading.0,
            NSAccessibilityCustomRotorType::Link.0,
            NSAccessibilityCustomRotorType::Landmark.0,
            NSAccessibilityCustomRotorType::Custom.0,
        ]
    );
    assert_eq!(root_rotors[3].label().to_string(), "Form Controls");
    // Only the root has them, so that VoiceOver finds them once, from anywhere in the window,
    // even where a part of the window (here a landmark with a link) has items of its own.
    assert!(rotors(&fixture.find("nav")).is_empty());
}

fn a_rotor_moves_to_the_next_and_previous_item() {
    let fixture = Fixture::new();
    let headings = rotor_of_type(&fixture, NSAccessibilityCustomRotorType::Heading);
    let next = |current| search(&fixture, &headings, current, true, "");
    let previous = |current| search(&fixture, &headings, current, false, "");
    assert_eq!(next(None).as_deref(), Some("heading"));
    assert_eq!(next(Some("heading")).as_deref(), Some("notes"));
    assert_eq!(next(Some("notes")), None);
    assert_eq!(previous(None).as_deref(), Some("notes"));
    assert_eq!(previous(Some("heading")), None);
}

fn a_rotor_search_starts_where_the_cursor_is() {
    let fixture = Fixture::new();
    let headings = rotor_of_type(&fixture, NSAccessibilityCustomRotorType::Heading);
    // From a button before the first heading, and from the tree between the two headings.
    assert_eq!(
        search(&fixture, &headings, Some("more"), true, "").as_deref(),
        Some("heading")
    );
    assert_eq!(
        search(&fixture, &headings, Some("files"), false, "").as_deref(),
        Some("heading")
    );
    assert_eq!(
        search(&fixture, &headings, Some("files"), true, "").as_deref(),
        Some("notes")
    );
    // Typing in the rotor narrows it to the items whose label contains the text.
    assert_eq!(
        search(&fixture, &headings, None, true, "NOT").as_deref(),
        Some("notes")
    );
}

fn rotors_find_links_landmarks_and_form_controls() {
    let fixture = Fixture::new();
    let first = |wanted| search(&fixture, &rotor_of_type(&fixture, wanted), None, true, "");
    assert_eq!(
        first(NSAccessibilityCustomRotorType::Link).as_deref(),
        Some("link")
    );
    assert_eq!(
        first(NSAccessibilityCustomRotorType::Landmark).as_deref(),
        Some("nav")
    );
    let controls = rotor_of_type(&fixture, NSAccessibilityCustomRotorType::Custom);
    assert_eq!(
        search(&fixture, &controls, None, true, "").as_deref(),
        Some("more")
    );
    assert_eq!(
        search(&fixture, &controls, Some("more"), true, "").as_deref(),
        Some("name-input")
    );
}

fn columns(table: &NSObject) -> Vec<Retained<NSObject>> {
    let columns: Option<Retained<NSArray<NSObject>>> =
        unsafe { msg_send![table, accessibilityColumns] };
    columns.map(|c| c.to_vec()).unwrap_or_default()
}

fn a_table_offers_one_column_per_column() {
    let fixture = Fixture::new();
    let table = fixture.find("table");
    let columns = columns(&table);
    assert_eq!(columns.len(), 2);
    for (expected, column) in columns.iter().enumerate() {
        let role: Option<Retained<NSString>> = unsafe { msg_send![&**column, accessibilityRole] };
        assert_eq!(role.map(|r| r.to_string()).as_deref(), Some("AXColumn"));
        let index: NSInteger = unsafe { msg_send![&**column, accessibilityIndex] };
        assert_eq!(index, expected as NSInteger);
        let parent: Option<Retained<NSObject>> =
            unsafe { msg_send![&**column, accessibilityParent] };
        assert_eq!(
            parent.and_then(|p| identifier(&p)).as_deref(),
            Some("table")
        );
    }
    let visible: Option<Retained<NSArray<NSObject>>> =
        unsafe { msg_send![&*table, accessibilityVisibleColumns] };
    assert_eq!(visible.map(|v| v.count()), Some(2));
}

fn a_column_lists_its_cells_and_its_header() {
    let fixture = Fixture::new();
    let columns = columns(&fixture.find("table"));
    let cells =
        |column: &NSObject| identifiers(unsafe { msg_send![column, accessibilityChildren] });
    // The merged cell covers both columns, so it is in both.
    assert_eq!(cells(&columns[0]), ["name-header", "ann", "merged"]);
    assert_eq!(cells(&columns[1]), ["age-header", "ann-age", "merged"]);
    let header: Option<Retained<NSObject>> =
        unsafe { msg_send![&*columns[1], accessibilityHeader] };
    assert_eq!(
        header.and_then(|h| identifier(&h)).as_deref(),
        Some("age-header")
    );
}

fn columns_are_the_same_objects_each_time() {
    let fixture = Fixture::new();
    let table = fixture.find("table");
    let first: Vec<_> = columns(&table).iter().map(Retained::as_ptr).collect();
    let second: Vec<_> = columns(&table).iter().map(Retained::as_ptr).collect();
    assert_eq!(first.len(), 2);
    assert_eq!(first, second);
}

fn only_tables_answer_for_columns() {
    let fixture = Fixture::new();
    let allowed = |id: &str| -> bool {
        let element = fixture.find(id);
        unsafe {
            msg_send![&*element, isAccessibilitySelectorAllowed: objc2::sel!(accessibilityColumns)]
        }
    };
    assert!(allowed("table"));
    assert!(!allowed("more"));
    assert!(columns(&fixture.find("more")).is_empty());
}

fn string(element: &NSObject, read: impl Fn(&NSObject) -> Option<Retained<NSString>>) -> String {
    read(element).map(|s| s.to_string()).unwrap_or_default()
}

fn a_heading_has_the_role_voiceover_knows() {
    // VoiceOver says "heading level N" only for AXHeading.
    let fixture = Fixture::new();
    let role = string(&fixture.find("heading"), |e| unsafe {
        msg_send![e, accessibilityRole]
    });
    assert_eq!(role, "AXHeading");
}

fn a_landmark_says_what_kind_it_is() {
    // AppKit has no description for the landmark subroles, so VoiceOver would say "group".
    let fixture = Fixture::new();
    let description = |id: &str| {
        string(&fixture.find(id), |e| unsafe {
            msg_send![e, accessibilityRoleDescription]
        })
    };
    assert_eq!(description("nav"), "navigation");
    assert_ne!(description("more"), "navigation");
}

fn attribute_names(element: &NSObject) -> Vec<String> {
    let names: Retained<NSArray<NSString>> =
        unsafe { msg_send![element, accessibilityAttributeNames] };
    names.to_vec().iter().map(|name| name.to_string()).collect()
}

fn an_invalid_field_lists_and_answers_ax_invalid() {
    // Assistive technologies read the attribute names first; one missing there is never read.
    let fixture = Fixture::new();
    let input = fixture.find("name-input");
    assert!(attribute_names(&input).contains(&"AXInvalid".to_string()));
    let value: Option<Retained<NSString>> =
        unsafe { msg_send![&*input, accessibilityAttributeValue: ns_string!("AXInvalid")] };
    assert_eq!(value.map(|v| v.to_string()).as_deref(), Some("true"));
    assert!(!attribute_names(&fixture.find("more")).contains(&"AXInvalid".to_string()));
}

/// A window with controls that have values, and a text with a run that has no text.
struct Controls;

impl ActivationHandler for Controls {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let toggled = |id, state| {
            let mut node = node(Role::CheckBox, id, None, &[]);
            node.set_toggled(state);
            node
        };
        let mut slider = node(Role::Slider, "slider", None, &[]);
        slider.set_numeric_value(0.8);
        slider.set_value("80 percent");
        let runs = [NodeId(11), NodeId(12), NodeId(13)];
        let mut text = node(Role::MultilineTextInput, "text", None, &runs);
        text.add_action(Action::ReplaceSelectedText);
        text.set_bounds(Rect::new(0.0, 0.0, 100.0, 60.0));
        let run = |text: &str| {
            let mut run = Node::new(Role::TextRun);
            run.set_value(text);
            run.set_character_lengths(vec![1; text.len()]);
            run
        };
        let top = [NodeId(1), NodeId(2), NodeId(3), NodeId(4), NodeId(5)];
        Some(TreeUpdate {
            nodes: vec![
                (ROOT, node(Role::Window, "root", None, &top)),
                (NodeId(1), toggled("off", Toggled::False)),
                (NodeId(2), toggled("on", Toggled::True)),
                (NodeId(3), toggled("mixed", Toggled::Mixed)),
                (NodeId(4), slider),
                (NodeId(5), text),
                (NodeId(11), run("a\n")),
                (NodeId(12), run("")),
                (NodeId(13), run("b")),
            ],
            tree: Some(TreeInfo::new(ROOT)),
            tree_id: TreeId::ROOT,
            focus: ROOT,
        })
    }
}

fn number(element: &NSObject) -> f64 {
    let value: Option<Retained<AnyObject>> = unsafe { msg_send![element, accessibilityValue] };
    let value = value.expect("a value");
    let number: &NSNumber = unsafe { &*(Retained::as_ptr(&value) as *const NSNumber) };
    number.doubleValue()
}

fn a_mixed_checkbox_is_not_a_checked_one() {
    let fixture = Fixture::with(Controls);
    let values = ["off", "on", "mixed"].map(|id| number(&fixture.find(id)));
    assert_eq!(values, [0.0, 1.0, 2.0]);
}

fn a_slider_has_a_number_and_a_text() {
    let fixture = Fixture::with(Controls);
    let slider = fixture.find("slider");
    assert_eq!(number(&slider), 0.8);
    let text = string(&slider, |e| unsafe {
        msg_send![e, accessibilityValueDescription]
    });
    assert_eq!(text, "80 percent");
}

fn text_is_inserted_at_the_selection() {
    let fixture = Fixture::with(Controls);
    let text = fixture.find("text");
    let _: () = unsafe { msg_send![&*text, setAccessibilitySelectedText: ns_string!("hello")] };
    let requests = fixture.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].action, Action::ReplaceSelectedText);
    assert_eq!(requests[0].data, Some(ActionData::Value("hello".into())));
    // The slider has no text to replace.
    let slider = fixture.find("slider");
    let _: () = unsafe { msg_send![&*slider, setAccessibilitySelectedText: ns_string!("no")] };
    assert_eq!(fixture.requests().len(), 1);
}

fn lines_are_counted_past_runs_without_text() {
    let fixture = Fixture::with(Controls);
    let text = fixture.find("text");
    let line = |index: NSInteger| -> NSInteger {
        unsafe { msg_send![&*text, accessibilityLineForIndex: index] }
    };
    assert_eq!([line(0), line(1), line(2)], [0, 0, 2]);
    let range: NSRange = unsafe { msg_send![&*text, accessibilityRangeForLine: 2 as NSInteger] };
    assert_eq!(range, NSRange::new(2, 1));
}

fn a_view_without_a_window_has_no_place_on_the_screen() {
    let fixture = Fixture::with(Controls);
    let text = fixture.find("text");
    let frame: NSRect = unsafe { msg_send![&*text, accessibilityFrame] };
    assert_eq!(frame, NSRect::ZERO);
    let point = NSPoint::new(1.0, 1.0);
    let range: NSRange = unsafe { msg_send![&*text, accessibilityRangeForPosition: point] };
    assert_eq!(range, NSRange::new(0, 0));
}

fn outline_rows_know_their_level() {
    let fixture = Fixture::new();
    let level = |id: &str| -> NSInteger {
        unsafe { msg_send![&*fixture.find(id), accessibilityDisclosureLevel] }
    };
    assert_eq!([level("src"), level("main.rs"), level("docs")], [0, 1, 0]);
}

/// Web content in Portuguese, with controls that can't be used and a misspelled word.
struct Page;

impl ActivationHandler for Page {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let ids = |ids: &[u64]| ids.iter().copied().map(NodeId).collect::<Vec<_>>();
        let mut page = node(
            Role::RootWebArea,
            "page",
            Some("Inbox"),
            &ids(&[1, 2, 5, 6, 7, 8, 9]),
        );
        page.set_language("pt-BR");
        let mut save = node(Role::Button, "save", Some("Salvar"), &[]);
        save.set_disabled();
        let mut send = node(Role::Button, "send", Some("Enviar"), &[]);
        send.add_action(Action::Click);
        send.set_disabled();
        let splitter = |id, action: Option<Action>| {
            let mut splitter = node(Role::Splitter, id, None, &[]);
            splitter.set_numeric_value(0.3);
            splitter.set_value("30 percent");
            if let Some(action) = action {
                splitter.add_action(action);
            }
            splitter
        };
        let run = |text: &str, misspelled: bool| {
            let mut run = Node::new(Role::TextRun);
            run.set_value(text);
            run.set_character_lengths(vec![1; text.len()]);
            if misspelled {
                run.set_is_spelling_error();
            }
            run
        };
        let mut heading = node(Role::Heading, "heading", Some("Mail"), &[]);
        heading.set_level(0);
        Some(TreeUpdate {
            nodes: vec![
                (ROOT, page),
                (NodeId(1), heading),
                (
                    NodeId(2),
                    node(Role::Group, "group", Some("Messages"), &ids(&[3, 4])),
                ),
                (NodeId(3), node(Role::Link, "first", Some("First"), &[])),
                (NodeId(4), node(Role::Link, "second", Some("Second"), &[])),
                (NodeId(5), save),
                (NodeId(6), send),
                (NodeId(7), splitter("movable", Some(Action::Focus))),
                (NodeId(8), splitter("fixed", None)),
                (
                    NodeId(9),
                    node(Role::TextInput, "text", Some("Subject"), &ids(&[11, 12])),
                ),
                (NodeId(11), run("good ", false)),
                (NodeId(12), run("baad", true)),
            ],
            tree: Some(TreeInfo::new(ROOT)),
            tree_id: TreeId::ROOT,
            focus: ROOT,
        })
    }
}

fn attribute(element: &NSObject, name: &NSString) -> Option<String> {
    let value: Option<Retained<NSString>> =
        unsafe { msg_send![element, accessibilityAttributeValue: name] };
    value.map(|value| value.to_string())
}

fn an_element_knows_its_language() {
    // VoiceOver chooses the voice by it. The button has it from the page.
    let fixture = Fixture::with(Page);
    let button = fixture.find("save");
    assert!(attribute_names(&button).contains(&"AXLanguage".to_string()));
    assert_eq!(
        attribute(&button, ns_string!("AXLanguage")).as_deref(),
        Some("pt-BR")
    );
    let fixture = Fixture::new();
    let button = fixture.find("more");
    assert!(!attribute_names(&button).contains(&"AXLanguage".to_string()));
    assert_eq!(attribute(&button, ns_string!("AXLanguage")), None);
}

fn a_control_has_its_keyboard_shortcut() {
    let fixture = Fixture::new();
    let shortcut = |id: &str| {
        let element = fixture.find(id);
        let value = attribute(&element, ns_string!("AXKeyShortcutsValue"));
        let is_listed = attribute_names(&element).contains(&"AXKeyShortcutsValue".to_string());
        assert_eq!(is_listed, value.is_some());
        value
    };
    assert_eq!(shortcut("more").as_deref(), Some("Command+Option+M"));
    assert_eq!(shortcut("name-input"), None);
}

fn links_and_groups_have_a_description() {
    let fixture = Fixture::with(Page);
    let description = |id: &str| {
        let element = fixture.find(id);
        let value = attribute(&element, ns_string!("AXDescription"));
        let is_listed = attribute_names(&element).contains(&"AXDescription".to_string());
        assert_eq!(is_listed, value.is_some());
        value
    };
    assert_eq!(description("first").as_deref(), Some("First"));
    assert_eq!(description("group").as_deref(), Some("Messages"));
    // VoiceOver would say the name of the field twice.
    assert_eq!(description("text"), None);
    assert_eq!(description("save"), None);
}

fn only_text_answers_for_text_and_only_settable_values_can_be_set() {
    let fixture = Fixture::with(Page);
    let responds = |id: &str, selector: Sel| -> bool {
        unsafe { msg_send![&*fixture.find(id), respondsToSelector: selector] }
    };
    for selector in [
        sel!(accessibilityStringForRange:),
        sel!(accessibilityRangeForLine:),
        sel!(accessibilityNumberOfCharacters),
        sel!(setAccessibilityValue:),
    ] {
        assert!(responds("text", selector), "{selector}");
        assert!(!responds("save", selector), "{selector}");
    }
    assert!(responds("save", sel!(accessibilityRole)));
    assert!(!responds("save", sel!(noSuchMethod)));
}

fn all_of_the_text_is_visible() {
    let fixture = Fixture::with(Page);
    let visible = |id: &str| -> NSRange {
        unsafe { msg_send![&*fixture.find(id), accessibilityVisibleCharacterRange] }
    };
    assert_eq!(visible("text"), NSRange::new(0, 9));
    assert_eq!(visible("save"), NSRange::new(0, 0));
}

fn a_disabled_control_lists_a_press_it_refuses() {
    // VoiceOver says "dimmed" for a disabled control only if it has a press.
    let fixture = Fixture::with(Page);
    let lists_press = |id: &str| -> bool {
        let press = sel!(accessibilityPerformPress);
        unsafe { msg_send![&*fixture.find(id), isAccessibilitySelectorAllowed: press] }
    };
    for id in ["save", "send"] {
        assert!(lists_press(id), "{id}");
        let pressed: bool = unsafe { msg_send![&*fixture.find(id), accessibilityPerformPress] };
        assert!(!pressed, "{id}");
    }
    assert!(!lists_press("fixed"));
    assert!(fixture.requests().is_empty());
}

fn a_splitter_that_can_be_moved_has_a_number_and_a_text() {
    let fixture = Fixture::with(Page);
    let splitter = fixture.find("movable");
    assert_eq!(number(&splitter), 0.3);
    let text = |element: &NSObject| {
        string(element, |e| unsafe {
            msg_send![e, accessibilityValueDescription]
        })
    };
    assert_eq!(text(&splitter), "30 percent");
    assert_eq!(text(&fixture.find("fixed")), "");
}

fn misspelled_text_is_marked() {
    let fixture = Fixture::with(Page);
    let text: Option<Retained<NSAttributedString>> = unsafe {
        msg_send![&*fixture.find("text"), accessibilityAttributedStringForRange: NSRange::new(0, 9)]
    };
    let text = text.expect("a text");
    let is_marked = |index: usize| {
        let name = unsafe { NSAccessibilityMarkedMisspelledTextAttribute };
        let no_range: *mut NSRange = std::ptr::null_mut();
        let value: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*text, attribute: name, atIndex: index, effectiveRange: no_range] };
        value.is_some()
    };
    assert!(!is_marked(0));
    assert!(is_marked(5));
}

fn web_content_is_searched_by_predicate() {
    let fixture = Fixture::with(Page);
    let page = fixture.find("page");
    let names = |element: &NSObject| -> Vec<String> {
        let names: Option<Retained<NSArray<NSString>>> =
            unsafe { msg_send![element, accessibilityParameterizedAttributeNames] };
        let names = names.map(|names| names.to_vec()).unwrap_or_default();
        names.iter().map(|name| name.to_string()).collect()
    };
    let attribute = ns_string!("AXUIElementsForSearchPredicate");
    assert!(names(&page).contains(&attribute.to_string()));
    assert!(!names(&fixture.find("save")).contains(&attribute.to_string()));

    let first = fixture.find("first");
    let limit = NSNumber::new_isize(1);
    let no_limit = NSNumber::new_isize(-1);
    let search = |parameters: &[(&NSString, &AnyObject)]| {
        let (keys, values): (Vec<&NSString>, Vec<&AnyObject>) = parameters.iter().copied().unzip();
        let parameters = NSDictionary::from_slices(&keys, &values);
        identifiers(unsafe {
            msg_send![&*page, accessibilityAttributeValue: attribute, forParameter: &*parameters]
        })
    };
    let key = ns_string!("AXSearchKey");
    let links = ns_string!("AXLinkSearchKey");
    assert_eq!(
        search(&[(key, links), (ns_string!("AXResultsLimit"), &no_limit)]),
        ["first", "second"]
    );
    assert_eq!(
        search(&[(key, links), (ns_string!("AXResultsLimit"), &limit)]),
        ["first"]
    );
    assert_eq!(
        search(&[(key, links), (ns_string!("AXStartElement"), &first)]),
        ["second"]
    );
    let either = NSArray::from_slice(&[ns_string!("AXHeadingLevel1SearchKey"), links]);
    assert_eq!(
        search(&[
            (key, &either),
            (ns_string!("AXDirection"), ns_string!("AXDirectionPrevious")),
        ]),
        ["second", "first", "heading"]
    );
    let parameters = NSDictionary::from_slices(&[key], &[links]);
    let count: Option<Retained<NSNumber>> = unsafe {
        msg_send![
            &*page,
            accessibilityAttributeValue: ns_string!("AXUIElementCountForSearchPredicate"),
            forParameter: &*parameters
        ]
    };
    assert_eq!(count.map(|count| count.as_isize()), Some(2));
}

/// A menu with a check mark, a text with a link in it, and a list whose selected item has the
/// focus.
struct Menu;

impl ActivationHandler for Menu {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let ids = |ids: &[u64]| ids.iter().copied().map(NodeId).collect::<Vec<_>>();
        let item = |id, role, toggled| {
            let mut item = node(role, id, Some(id), &[]);
            if let Some(toggled) = toggled {
                item.set_toggled(toggled);
            }
            item
        };
        let run = |text: &str| {
            let mut run = Node::new(Role::TextRun);
            run.set_value(text);
            run.set_character_lengths(vec![1; text.len()]);
            run
        };
        let mut list = node(Role::ListBox, "list", Some("Files"), &ids(&[9]));
        list.set_active_descendant(NodeId(9));
        list.add_action(Action::Focus);
        Some(TreeUpdate {
            nodes: vec![
                (
                    ROOT,
                    node(Role::Window, "window", Some("Window"), &ids(&[1, 5, 8])),
                ),
                (NodeId(1), node(Role::Menu, "menu", None, &ids(&[2, 3, 4]))),
                (
                    NodeId(2),
                    item("on", Role::MenuItemCheckBox, Some(Toggled::True)),
                ),
                (
                    NodeId(3),
                    item("off", Role::MenuItemCheckBox, Some(Toggled::False)),
                ),
                (NodeId(4), item("plain", Role::MenuItem, None)),
                (NodeId(5), node(Role::Label, "text", None, &ids(&[6, 7]))),
                (NodeId(6), run("see ")),
                (NodeId(7), node(Role::Link, "link", None, &ids(&[10]))),
                (NodeId(10), run("this")),
                (NodeId(8), list),
                (
                    NodeId(9),
                    node(Role::ListBoxOption, "option", Some("a.txt"), &[]),
                ),
            ],
            tree: Some(TreeInfo::new(ROOT)),
            tree_id: TreeId::ROOT,
            focus: NodeId(8),
        })
    }
}

fn a_checked_menu_item_has_a_mark() {
    // VoiceOver reads the mark, not the value, of a menu item.
    let fixture = Fixture::with(Menu);
    let mark = |id: &str| {
        let element = fixture.find(id);
        let value = attribute(&element, ns_string!("AXMenuItemMarkChar"));
        let is_listed = attribute_names(&element).contains(&"AXMenuItemMarkChar".to_string());
        assert_eq!(is_listed, value.is_some());
        value
    };
    assert_eq!(mark("on").as_deref(), Some("✓"));
    assert_eq!(mark("off"), None);
    assert_eq!(mark("plain"), None);
}

fn a_link_in_a_text_is_an_attribute_of_it() {
    let fixture = Fixture::with(Menu);
    let text: Option<Retained<NSAttributedString>> = unsafe {
        msg_send![&*fixture.find("text"), accessibilityAttributedStringForRange: NSRange::new(0, 8)]
    };
    let text = text.expect("a text");
    let link = |index: usize| -> Option<Retained<NSObject>> {
        let name = unsafe { NSAccessibilityLinkTextAttribute };
        let no_range: *mut NSRange = std::ptr::null_mut();
        unsafe { msg_send![&*text, attribute: name, atIndex: index, effectiveRange: no_range] }
    };
    assert!(link(0).is_none());
    assert_eq!(
        identifier(&link(4).expect("a link")).as_deref(),
        Some("link")
    );
}

fn the_window_is_not_what_the_view_is_in() {
    let fixture = Fixture::with(Menu);
    let element = fixture.find("menu");
    let window_of = || -> [Option<Retained<NSObject>>; 2] {
        unsafe {
            [
                msg_send![&*element, accessibilityWindow],
                msg_send![&*element, accessibilityTopLevelUIElement],
            ]
        }
    };
    assert_eq!(window_of(), [None, None]);

    // A scroll view is an accessibility element of its own, between the view and the window.
    let scroll_view: Retained<NSObject> = unsafe { msg_send![class!(NSScrollView), new] };
    let window: Retained<NSObject> = unsafe { msg_send![class!(NSWindow), new] };
    let _: () = unsafe { msg_send![&*window, setReleasedWhenClosed: false] };
    let _: () = unsafe { msg_send![&*scroll_view, setDocumentView: &*fixture._view] };
    let _: () = unsafe { msg_send![&*window, setContentView: &*scroll_view] };
    assert_eq!(window_of(), [Some(window.clone()), Some(window)]);
}

fn an_inactive_window_has_a_focus_too() {
    // AppKit answers for the first responder of every window. This one isn't the active one.
    let view = new_view();
    let mut adapter = unsafe {
        Adapter::new(
            &*view as *const objc2_app_kit::NSView as *mut c_void,
            false,
            Recorder::default(),
        )
    };
    let focus = unsafe { adapter.focus(&mut Menu).as_ref() }.expect("a focus");
    assert_eq!(identifier(focus).as_deref(), Some("option"));
    let is_focused: bool = unsafe { msg_send![focus, isAccessibilityFocused] };
    assert!(is_focused);
}
