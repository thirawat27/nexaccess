// Copyright 2027 The nexaccess contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! What accesskit_windows 0.35.3 doesn't have.

use accesskit::{Action, ActionData, Invalid, Node, NodeId, Point, Rect, Role, ScrollUnit};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::SAFEARRAY, Ole::*, Variant::*},
        UI::Accessibility::*,
    },
    core::*,
};

use super::headless::*;

/// The nodes in an array of providers.
fn in_array(array: *const SAFEARRAY) -> Vec<u64> {
    if array.is_null() {
        return Vec::new();
    }
    let last = unsafe { SafeArrayGetUBound(array, 1) }.unwrap();
    (0..=last)
        .map(|index| {
            let mut element: Option<IUnknown> = None;
            unsafe { SafeArrayGetElement(array, &index, (&raw mut element).cast()) }.unwrap();
            id_of(&element.unwrap())
        })
        .collect()
}

fn in_value(value: &VARIANT) -> Vec<u64> {
    if value.is_empty() {
        return Vec::new();
    }
    if value.vt() == VT_UNKNOWN {
        return vec![id_of(&IUnknown::try_from(value).unwrap())];
    }
    assert_eq!(value.vt(), VT_ARRAY | VT_UNKNOWN);
    in_array(unsafe { value.Anonymous.Anonymous.Anonymous.parray })
}

fn text(value: &str) -> Node {
    let mut node = Node::new(Role::Label);
    node.set_value(value);
    node
}

#[test]
fn headings_have_levels() {
    let heading = |role: Role, level: Option<usize>| {
        let mut node = labelled(role, "h");
        if let Some(level) = level {
            node.set_level(level);
        }
        node
    };
    let adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 2, 3, 4, 5])),
            (1, heading(Role::Heading, Some(0))),
            (2, heading(Role::Heading, Some(8))),
            (3, heading(Role::Heading, Some(9))),
            (4, heading(Role::Heading, None)),
            (5, heading(Role::TreeItem, Some(1))),
        ],
        0,
    ));
    let level = |id| adapter.number(id, UIA_HeadingLevelPropertyId);
    assert_eq!(level(1), Some(HeadingLevel1.0));
    assert_eq!(level(2), Some(HeadingLevel9.0));
    assert_eq!([level(3), level(4), level(5)], [None; 3]);
}

#[test]
fn keys_are_told() {
    let keys = |role: Role, access: &str, shortcut: &str| {
        let mut node = labelled(role, "k");
        node.set_access_key(access);
        node.set_keyboard_shortcut(shortcut);
        node
    };
    let mut item = keys(Role::MenuItem, "F", "F10");
    item.set_children(ids(&[5]));
    let adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 2, 3])),
            (1, keys(Role::Button, "S", "Ctrl+S")),
            (2, keys(Role::Tab, "Alt, H", "")),
            (3, node(Role::MenuBar, &[4])),
            (4, item),
            (5, node(Role::Menu, &[6])),
            (6, keys(Role::MenuItem, "O", "Ctrl+O")),
        ],
        0,
    ));
    let keys = |id| {
        (
            adapter.text(id, UIA_AccessKeyPropertyId),
            adapter.text(id, UIA_AcceleratorKeyPropertyId),
        )
    };
    let wanted = |access: &str, shortcut: &str| (access.to_string(), shortcut.to_string());
    assert_eq!(keys(0), wanted("", ""));
    assert_eq!(keys(1), wanted("Alt+S", "Ctrl+S"));
    assert_eq!(keys(2), wanted("Alt, H", ""));
    assert_eq!(keys(4), wanted("Alt+F", "F10"));
    // Only while the menu is open, and then without Alt.
    assert_eq!(keys(6), wanted("O", "Ctrl+O"));
}

#[test]
fn landmarks_are_told() {
    let mut named = labelled(Role::Region, "r");
    named.set_role_description("sidebar");
    let adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 2, 3, 4, 5, 6, 7, 8])),
            (1, Node::new(Role::Main)),
            (2, Node::new(Role::Navigation)),
            (3, Node::new(Role::Search)),
            (4, labelled(Role::Form, "f")),
            (5, Node::new(Role::Banner)),
            (6, named),
            (7, Node::new(Role::Region)),
            (8, Node::new(Role::Form)),
        ],
        0,
    ));
    let landmark = |id| {
        (
            adapter.number(id, UIA_LandmarkTypePropertyId),
            adapter.text(id, UIA_LocalizedLandmarkTypePropertyId),
        )
    };
    let wanted = |kind: UIA_LANDMARKTYPE_ID, text: &str| (Some(kind.0), text.to_string());
    assert_eq!(landmark(1), wanted(UIA_MainLandmarkTypeId, ""));
    assert_eq!(landmark(2), wanted(UIA_NavigationLandmarkTypeId, ""));
    assert_eq!(landmark(3), wanted(UIA_SearchLandmarkTypeId, ""));
    assert_eq!(landmark(4), wanted(UIA_FormLandmarkTypeId, ""));
    assert_eq!(landmark(5), wanted(UIA_CustomLandmarkTypeId, "banner"));
    assert_eq!(landmark(6), wanted(UIA_CustomLandmarkTypeId, "sidebar"));
    // Without a name these are none.
    for id in [0, 7, 8] {
        assert_eq!(landmark(id), (None, String::new()));
    }
}

#[test]
fn labels_and_descriptions_are_related() {
    let mut input = Node::new(Role::TextInput);
    input.set_labelled_by(ids(&[9, 2]));
    input.set_described_by(ids(&[3, 9, 4]));
    input.set_error_message(NodeId(5));
    let mut invalid = input.clone();
    invalid.set_invalid(Invalid::True);
    let mut described = input.clone();
    described.set_description("own");
    let mut adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 2, 3, 4, 5])),
            (1, input),
            (2, text("Name")),
            (3, text("As in the passport.")),
            (4, labelled(Role::Group, "Required.")),
            (5, text("Too long.")),
        ],
        0,
    ));
    let related = |adapter: &Headless, property| in_value(&adapter.property(1, property));
    assert_eq!(related(&adapter, UIA_LabeledByPropertyId), [2]);
    assert_eq!(related(&adapter, UIA_DescribedByPropertyId), [3, 4]);
    let description = |adapter: &Headless| adapter.text(1, UIA_FullDescriptionPropertyId);
    assert_eq!(description(&adapter), "As in the passport. Required.");
    assert!(adapter.property(2, UIA_DescribedByPropertyId).is_empty());
    assert!(adapter.property(2, UIA_LabeledByPropertyId).is_empty());

    // The error is there only while there is one.
    let events = adapter.update(part(vec![(1, invalid)], 0));
    assert_eq!(related(&adapter, UIA_DescribedByPropertyId), [3, 4, 5]);
    let all = "As in the passport. Required. Too long.";
    assert_eq!(description(&adapter), all);
    assert_eq!(nodes_with_new(&events, UIA_FullDescriptionPropertyId), [1]);

    adapter.update(part(vec![(1, described)], 0));
    assert_eq!(description(&adapter), "own");
}

#[test]
fn invalid_data_is_told() {
    let input = |invalid: Option<Invalid>| {
        let mut input = Node::new(Role::TextInput);
        if let Some(invalid) = invalid {
            input.set_invalid(invalid);
        }
        input
    };
    let mut adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 2, 3])),
            (1, input(None)),
            (2, input(Some(Invalid::Spelling))),
            (3, labelled(Role::Group, "g")),
        ],
        0,
    ));
    let valid = |adapter: &Headless, id| adapter.flag(id, UIA_IsDataValidForFormPropertyId);
    assert_eq!(valid(&adapter, 1), Some(true));
    assert_eq!(valid(&adapter, 2), Some(false));
    assert_eq!(valid(&adapter, 3), None);
    let aria = UIA_AriaPropertiesPropertyId;
    assert_eq!(adapter.text(2, aria), "invalid=spelling");
    let events = adapter.update(part(vec![(1, input(Some(Invalid::True)))], 0));
    assert_eq!(
        nodes_with_new(&events, UIA_IsDataValidForFormPropertyId),
        [1]
    );
    assert_eq!(adapter.text(1, aria), "invalid=true");
}

/// ```text
///  0     10  11 11    11 spans two columns
///  |     21  22 23    21 is a row header; in a row group
///  |     31  32 23    23 spans two rows, so 33 is not there
/// ```
fn table(role: Role) -> Vec<(u64, Node)> {
    let spanning = |role: Role, columns: usize, rows: usize| {
        let mut cell = Node::new(role);
        cell.set_column_span(columns);
        cell.set_row_span(rows);
        cell
    };
    vec![
        (0, node(Role::Window, &[1])),
        (1, node(role, &[2, 3])),
        (2, node(Role::Row, &[10, 11])),
        (3, node(Role::RowGroup, &[4, 5])),
        (4, node(Role::Row, &[21, 22, 23])),
        (5, node(Role::Row, &[31, 32])),
        (10, Node::new(Role::ColumnHeader)),
        (11, spanning(Role::ColumnHeader, 2, 1)),
        (21, Node::new(Role::RowHeader)),
        (22, Node::new(Role::Cell)),
        (23, spanning(Role::Cell, 1, 2)),
        (31, Node::new(Role::RowHeader)),
        (32, Node::new(Role::Cell)),
    ]
}

#[test]
fn a_table_has_rows_and_columns() {
    let mut adapter = Headless::new(whole(table(Role::Table), 0));
    let grid: IGridProvider = adapter.pattern(1, UIA_GridPatternId).unwrap();
    assert_eq!(
        unsafe { (grid.RowCount(), grid.ColumnCount()) },
        (Ok(3), Ok(3))
    );
    let found: Vec<Vec<u64>> = (0..3)
        .map(|row| {
            let cells = (0..3).map(|column| unsafe { grid.GetItem(row, column) });
            cells.map(|cell| id_of(&cell.unwrap())).collect()
        })
        .collect();
    assert_eq!(found, [[10, 11, 11], [21, 22, 23], [31, 32, 23]]);
    for (row, column) in [(-1, 0), (0, -1), (3, 0), (0, 3), (i32::MAX, i32::MAX)] {
        let error = unsafe { grid.GetItem(row, column) }.unwrap_err();
        assert_eq!(error.code(), E_INVALIDARG, "{row} {column}");
    }

    let place = |adapter: &Headless, id| {
        let item: IGridItemProvider = adapter.pattern(id, UIA_GridItemPatternId).unwrap();
        unsafe {
            assert_eq!(id_of(&item.ContainingGrid().unwrap()), 1);
            [item.Row(), item.Column(), item.RowSpan(), item.ColumnSpan()].map(Result::unwrap)
        }
    };
    assert_eq!(place(&adapter, 10), [0, 0, 1, 1]);
    assert_eq!(place(&adapter, 11), [0, 1, 1, 2]);
    assert_eq!(place(&adapter, 23), [1, 2, 2, 1]);
    assert_eq!(place(&adapter, 32), [2, 1, 1, 1]);

    let all: ITableProvider = adapter.pattern(1, UIA_TablePatternId).unwrap();
    unsafe {
        assert_eq!(in_array(all.GetColumnHeaders().unwrap()), [10, 11]);
        assert_eq!(in_array(all.GetRowHeaders().unwrap()), [21, 31]);
        assert_eq!(all.RowOrColumnMajor(), Ok(RowOrColumnMajor_RowMajor));
    }
    let headers = |adapter: &Headless, id| {
        let item: ITableItemProvider = adapter.pattern(id, UIA_TableItemPatternId).unwrap();
        unsafe {
            (
                in_array(item.GetColumnHeaderItems().unwrap()),
                in_array(item.GetRowHeaderItems().unwrap()),
            )
        }
    };
    assert_eq!(headers(&adapter, 22), (vec![11], vec![21]));
    assert_eq!(headers(&adapter, 23), (vec![11], vec![21, 31]));
    // Not itself.
    assert_eq!(headers(&adapter, 11), (vec![], vec![]));
    assert_eq!(headers(&adapter, 31), (vec![10], vec![]));

    // What was worked out before doesn't stay after an update.
    adapter.update(part(
        vec![
            (3, node(Role::RowGroup, &[5])),
            (2, node(Role::Row, &[11, 10])),
        ],
        0,
    ));
    assert_eq!(place(&adapter, 10), [0, 2, 1, 1]);
    assert_eq!(place(&adapter, 32), [1, 1, 1, 1]);
    assert_eq!(unsafe { grid.RowCount() }, Ok(2));
    assert_eq!(headers(&adapter, 32), (vec![11], vec![31]));

    for (id, pattern) in [
        (0, UIA_GridPatternId),
        (2, UIA_GridItemPatternId),
        (1, UIA_TableItemPatternId),
    ] {
        assert!(adapter.pattern::<IUnknown>(id, pattern).is_none());
    }
}

/// A program with many rows has only some of them in the tree.
#[test]
fn a_table_can_say_what_it_leaves_out() {
    let row = |index: usize, cells: &[u64]| {
        let mut row = node(Role::Row, cells);
        row.set_row_index(index);
        row
    };
    let cell = |column: usize| {
        let mut cell = Node::new(Role::GridCell);
        cell.set_column_index(column);
        cell
    };
    let grid = |rows: usize| {
        let mut grid = node(Role::Grid, &[2, 3]);
        grid.set_row_count(rows);
        grid.set_column_count(20);
        grid
    };
    let mut adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 6])),
            (1, grid(1000)),
            (2, row(500, &[4])),
            (3, row(501, &[5])),
            (4, cell(7)),
            (5, cell(7)),
            // A cell without a table.
            (6, Node::new(Role::Cell)),
        ],
        0,
    ));
    let provider: IGridProvider = adapter.pattern(1, UIA_GridPatternId).unwrap();
    unsafe {
        assert_eq!(provider.RowCount(), Ok(1000));
        assert_eq!(provider.ColumnCount(), Ok(20));
        assert_eq!(id_of(&provider.GetItem(501, 7).unwrap()), 5);
        // There, but not in the tree: nothing, and no error.
        assert_eq!(provider.GetItem(0, 0).unwrap_err().code(), S_OK);
    }
    let item: IGridItemProvider = adapter.pattern(5, UIA_GridItemPatternId).unwrap();
    assert_eq!(unsafe { (item.Row(), item.Column()) }, (Ok(501), Ok(7)));
    assert!(
        adapter
            .pattern::<IUnknown>(6, UIA_GridItemPatternId)
            .is_none()
    );
    let events = adapter.update(part(vec![(1, grid(1001))], 0));
    assert_eq!(nodes_with_new(&events, UIA_GridRowCountPropertyId), [1]);
}

#[test]
fn rows_and_cells_can_be_selected() {
    let selectable = |role: Role, children: &[u64], is_selected: bool| {
        let mut node = node(role, children);
        node.set_selected(is_selected);
        node
    };
    let tree = |role: Role| {
        whole(
            vec![
                (0, node(Role::Window, &[1])),
                (1, node(role, &[2, 3])),
                (2, selectable(Role::Row, &[5], true)),
                (3, node(Role::RowGroup, &[4])),
                (4, selectable(Role::Row, &[6], false)),
                (5, selectable(Role::GridCell, &[], false)),
                (6, selectable(Role::GridCell, &[], false)),
            ],
            0,
        )
    };
    let mut adapter = Headless::new(tree(Role::Grid));
    let selected = |adapter: &Headless| {
        let selection: ISelectionProvider = adapter.pattern(1, UIA_SelectionPatternId).unwrap();
        in_array(unsafe { selection.GetSelection() }.unwrap())
    };
    assert_eq!(selected(&adapter), [2]);
    let item: ISelectionItemProvider = adapter.pattern(4, UIA_SelectionItemPatternId).unwrap();
    unsafe {
        assert!(!item.IsSelected().unwrap().as_bool());
        assert_eq!(id_of(&item.SelectionContainer().unwrap()), 1);
        item.Select().unwrap();
    }
    assert_eq!(adapter.actions.take()[0].action, Action::Click);

    let events = adapter.update(part(
        vec![
            (2, selectable(Role::Row, &[5], false)),
            (4, selectable(Role::Row, &[6], true)),
        ],
        0,
    ));
    assert_eq!(selected(&adapter), [4]);
    let id = UIA_SelectionItem_ElementSelectedEventId;
    assert_eq!(nodes_with(&events, id), [4]);
    let mut changed = nodes_with_new(&events, UIA_SelectionItemIsSelectedPropertyId);
    changed.sort();
    assert_eq!(changed, [2, 4]);

    adapter.update(part(vec![(6, selectable(Role::GridCell, &[], true))], 0));
    assert_eq!(selected(&adapter), [4, 6]);

    // The rows of a plain table can't be.
    let adapter = Headless::new(tree(Role::Table));
    assert!(
        adapter
            .pattern::<IUnknown>(2, UIA_SelectionItemPatternId)
            .is_none()
    );
}

fn scroll_view(y: f64, actions: &[Action]) -> Node {
    let mut view = Node::new(Role::ScrollView);
    view.set_bounds(Rect::new(0., 0., 100., 200.));
    view.set_scroll_y(y);
    view.set_scroll_y_max(600.);
    view.set_scroll_x(0.);
    view.set_scroll_x_max(0.);
    for action in actions {
        view.add_action(*action);
    }
    view
}

#[test]
fn a_view_can_be_scrolled() {
    let offset = &[Action::SetScrollOffset];
    let units = &[Action::ScrollDown, Action::ScrollUp];
    let mut adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 2, 3, 4])),
            (1, scroll_view(150., offset)),
            (2, scroll_view(600., units)),
            (3, scroll_view(0., &[])),
            (4, Node::new(Role::ScrollView)),
        ],
        0,
    ));
    let view = |id| -> IScrollProvider { adapter.pattern(id, UIA_ScrollPatternId).unwrap() };
    let none = UIA_ScrollPatternNoScroll;
    let scroll = view(1);
    unsafe {
        assert_eq!(scroll.VerticalScrollPercent(), Ok(25.));
        assert_eq!(scroll.VerticalViewSize(), Ok(25.));
        assert!(scroll.VerticallyScrollable().unwrap().as_bool());
        assert_eq!(scroll.HorizontalScrollPercent(), Ok(none));
        assert_eq!(scroll.HorizontalViewSize(), Ok(100.));
        assert!(!scroll.HorizontallyScrollable().unwrap().as_bool());

        scroll.SetScrollPercent(none, 50.).unwrap();
        let (nothing, page, item) = (
            ScrollAmount_NoAmount,
            ScrollAmount_LargeIncrement,
            ScrollAmount_SmallDecrement,
        );
        scroll.Scroll(nothing, page).unwrap();
        scroll.Scroll(nothing, item).unwrap();
        scroll.Scroll(nothing, nothing).unwrap();
        let code = |result: Result<()>| result.unwrap_err().code();
        let refused = HRESULT(UIA_E_INVALIDOPERATION as i32);
        assert_eq!(code(scroll.SetScrollPercent(50., none)), refused);
        assert_eq!(code(scroll.Scroll(page, nothing)), refused);
        assert_eq!(code(scroll.SetScrollPercent(none, 101.)), E_INVALIDARG);
        assert_eq!(code(scroll.SetScrollPercent(none, f64::NAN)), E_INVALIDARG);
        assert_eq!(code(scroll.Scroll(nothing, ScrollAmount(9))), E_INVALIDARG);
        assert_eq!(code(view(3).Scroll(nothing, page)), refused);
        assert_eq!(code(view(3).SetScrollPercent(none, 1.)), refused);
        assert_eq!(code(view(2).SetScrollPercent(none, 1.)), refused);
        view(2).Scroll(nothing, page).unwrap();
        view(2).Scroll(nothing, item).unwrap();
    }
    let requests: Vec<_> = adapter
        .actions
        .take()
        .into_iter()
        .map(|request| (request.target_node.0, request.action, request.data.unwrap()))
        .collect();
    let to = |y: f64| ActionData::SetScrollOffset(Point::new(0., y));
    assert_eq!(
        requests,
        [
            (1, Action::SetScrollOffset, to(300.)),
            (1, Action::SetScrollOffset, to(350.)),
            (1, Action::SetScrollOffset, to(130.)),
            (
                2,
                Action::ScrollDown,
                ActionData::ScrollUnit(ScrollUnit::Page)
            ),
            (
                2,
                Action::ScrollUp,
                ActionData::ScrollUnit(ScrollUnit::Item)
            ),
        ]
    );
    assert!(
        adapter
            .pattern::<IUnknown>(4, UIA_ScrollPatternId)
            .is_none()
    );
    let events = adapter.update(part(vec![(1, scroll_view(300., offset))], 0));
    let id = UIA_ScrollVerticalScrollPercentPropertyId;
    assert_eq!(nodes_with_new(&events, id), [1]);
}

/// The same through UI Automation, as a screen reader gets it.
#[test]
fn a_client_gets_all_of_it() -> Result<()> {
    let mut tree = table(Role::Table);
    tree[0].1 = node(Role::Window, &[1, 50, 51, 52]);
    tree.push((50, scroll_view(150., &[Action::SetScrollOffset])));
    let mut heading = labelled(Role::Heading, "Inbox");
    heading.set_level(1);
    heading.set_access_key("I");
    tree.push((51, heading));
    let mut input = Node::new(Role::TextInput);
    input.set_labelled_by(ids(&[51]));
    input.set_described_by(ids(&[51]));
    input.set_invalid(Invalid::True);
    tree.push((52, input));
    let actions = Actions::default();
    let asked = actions.clone();
    super::scope(
        "Features",
        Tree(Some(whole(tree, 0))),
        actions,
        |s| unsafe {
            // Otherwise a client moves the focus to what it does something with.
            s.uia.cast::<IUIAutomation2>()?.SetAutoSetFocus(false)?;
            let root = s.uia.ElementFromHandle(s.window.0)?;
            let find = |kind: UIA_CONTROLTYPE_ID| {
                let wanted = s
                    .uia
                    .CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kind.0))?;
                root.FindFirst(TreeScope_Descendants, &wanted)
            };
            let table = find(UIA_TableControlTypeId)?;
            let grid: IUIAutomationGridPattern = table.GetCurrentPatternAs(UIA_GridPatternId)?;
            assert_eq!(
                (grid.CurrentRowCount()?, grid.CurrentColumnCount()?),
                (3, 3)
            );
            let cell = grid.GetItem(2, 2)?;
            let item: IUIAutomationGridItemPattern =
                cell.GetCurrentPatternAs(UIA_GridItemPatternId)?;
            assert_eq!((item.CurrentRow()?, item.CurrentRowSpan()?), (1, 2));
            let item: IUIAutomationTableItemPattern =
                cell.GetCurrentPatternAs(UIA_TableItemPatternId)?;
            assert_eq!(item.GetCurrentRowHeaderItems()?.Length()?, 2);
            let headers: IUIAutomationTablePattern =
                table.GetCurrentPatternAs(UIA_TablePatternId)?;
            assert_eq!(headers.GetCurrentColumnHeaders()?.Length()?, 2);

            let heading = find(UIA_TextControlTypeId)?;
            let level = heading.GetCurrentPropertyValue(UIA_HeadingLevelPropertyId)?;
            assert_eq!(i32::try_from(&level)?, HeadingLevel2.0);
            assert_eq!(heading.CurrentAccessKey()?.to_string(), "Alt+I");

            let input = find(UIA_EditControlTypeId)?;
            assert!(!input.CurrentIsDataValidForForm()?.as_bool());
            let label = input.CurrentLabeledBy()?;
            assert!(s.uia.CompareElements(&label, &heading)?.as_bool());
            assert_eq!(input.CurrentDescribedBy()?.Length()?, 1);

            let views = s.uia.CreatePropertyCondition(
                UIA_IsScrollPatternAvailablePropertyId,
                &VARIANT::from(true),
            )?;
            let view = root.FindFirst(TreeScope_Descendants, &views)?;
            let scroll: IUIAutomationScrollPattern =
                view.GetCurrentPatternAs(UIA_ScrollPatternId)?;
            assert_eq!(scroll.CurrentVerticalScrollPercent()?, 25.);
            scroll.SetScrollPercent(UIA_ScrollPatternNoScroll, 100.)?;
            let to = ActionData::SetScrollOffset(Point::new(0., 600.));
            assert_eq!(asked.take()[0].data, Some(to));
            Ok(())
        },
    )
}

#[test]
fn a_cell_goes_where_there_is_room() {
    let cell = |rows: usize, columns: usize| {
        let mut cell = Node::new(Role::Cell);
        cell.set_row_span(rows);
        cell.set_column_span(columns);
        cell
    };
    // ```text
    // 10 11 11 12
    // 10 20 21 12
    // 30
    // ```
    let adapter = Headless::new(whole(
        vec![
            (0, node(Role::Table, &[1, 2, 3, 4])),
            (1, node(Role::Row, &[10, 11, 12])),
            (2, node(Role::Row, &[20, 21])),
            (3, node(Role::Row, &[30])),
            (4, node(Role::Row, &[])),
            (10, cell(2, 1)),
            (11, cell(1, 2)),
            (12, cell(2, 1)),
            (20, cell(1, 1)),
            (21, cell(1, 1)),
            // No span at all is the same as one.
            (30, cell(0, 0)),
        ],
        0,
    ));
    let grid: IGridProvider = adapter.pattern(0, UIA_GridPatternId).unwrap();
    let found = |row| {
        let cells = (0..4).map(|column| unsafe { grid.GetItem(row, column) });
        cells
            .map(|cell| cell.map_or(0, |cell| id_of(&cell)))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        unsafe { (grid.RowCount(), grid.ColumnCount()) },
        (Ok(4), Ok(4))
    );
    assert_eq!(found(0), [10, 11, 11, 12]);
    assert_eq!(found(1), [10, 20, 21, 12]);
    assert_eq!(found(2), [30, 0, 0, 0]);
    assert_eq!(found(3), [0; 4]);
}

#[test]
fn numbers_that_are_too_large_are_no_panic() {
    let mut row = node(Role::Row, &[2, 3]);
    row.set_row_index(usize::MAX);
    let mut wide = Node::new(Role::Cell);
    wide.set_column_index(usize::MAX - 1);
    wide.set_column_span(usize::MAX);
    wide.set_row_span(usize::MAX);
    let mut heading = Node::new(Role::Heading);
    heading.set_level(usize::MAX);
    let adapter = Headless::new(whole(
        vec![
            (0, node(Role::Table, &[1, 4, 5])),
            (1, row),
            (2, wide),
            (3, Node::new(Role::Cell)),
            (4, node(Role::Row, &[])),
            (5, heading),
        ],
        0,
    ));
    let grid: IGridProvider = adapter.pattern(0, UIA_GridPatternId).unwrap();
    assert_eq!(unsafe { grid.RowCount() }, Ok(i32::MAX));
    assert!(unsafe { grid.GetItem(5, 5) }.is_err());
    let item: IGridItemProvider = adapter.pattern(2, UIA_GridItemPatternId).unwrap();
    unsafe {
        assert_eq!(item.RowSpan(), Ok(i32::MAX));
        assert_eq!(item.Column(), Ok(i32::MAX));
    }
    assert_eq!(adapter.number(5, UIA_HeadingLevelPropertyId), None);
}

#[test]
fn what_is_selected_is_found_in_other_items_but_not_in_other_containers() {
    let selected = |role: Role, children: &[u64]| {
        let mut node = node(role, children);
        node.set_selected(true);
        node
    };
    let adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 10, 20])),
            (1, node(Role::Tree, &[2])),
            (2, node(Role::TreeItem, &[3])),
            (3, node(Role::Group, &[4, 5])),
            (4, selected(Role::TreeItem, &[])),
            (5, node(Role::ListBox, &[6])),
            (6, selected(Role::ListBoxOption, &[])),
            (10, node(Role::ComboBox, &[11])),
            (11, node(Role::ListBox, &[12, 13])),
            (12, selected(Role::ListBoxOption, &[])),
            (13, node(Role::ListBoxOption, &[])),
            (20, node(Role::ListBox, &[])),
        ],
        0,
    ));
    let found = |id| {
        let selection: ISelectionProvider = adapter.pattern(id, UIA_SelectionPatternId).unwrap();
        in_array(unsafe { selection.GetSelection() }.unwrap())
    };
    assert_eq!(found(1), [4]);
    assert_eq!(found(5), [6]);
    assert_eq!(found(10), [12]);
    assert_eq!(found(11), [12]);
    assert_eq!(found(20), [0; 0]);
}

#[test]
fn a_disabled_view_is_not_scrolled() {
    let mut view = scroll_view(0., &[Action::SetScrollOffset]);
    view.set_disabled();
    let mut broken = scroll_view(f64::NAN, &[Action::SetScrollOffset]);
    broken.clear_scroll_x();
    // It can be over the edge for a while.
    let mut bouncing = scroll_view(-30., &[Action::SetScrollOffset]);
    bouncing.clear_bounds();
    let adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 2, 3])),
            (1, view),
            (2, broken),
            (3, bouncing),
        ],
        0,
    ));
    let view = |id| adapter.pattern::<IScrollProvider>(id, UIA_ScrollPatternId);
    let none = UIA_ScrollPatternNoScroll;
    unsafe {
        let error = view(1).unwrap().SetScrollPercent(none, 50.).unwrap_err();
        assert_eq!(error.code(), HRESULT(UIA_E_ELEMENTNOTENABLED as i32));
        let bouncing = view(3).unwrap();
        assert_eq!(bouncing.VerticalScrollPercent(), Ok(0.));
        assert_eq!(bouncing.VerticalViewSize(), Ok(100.));
        let (nothing, back) = (ScrollAmount_NoAmount, ScrollAmount_LargeDecrement);
        bouncing.Scroll(nothing, back).unwrap();
    }
    assert!(view(2).is_none());
    let to = ActionData::SetScrollOffset(Point::new(0., 0.));
    let requests = adapter.actions.take();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].data, Some(to));
}

/// UI Automation asks on threads of its own while the program goes on.
#[test]
fn questions_during_updates_are_no_panic() {
    struct Shared(Vec<IRawElementProviderSimple>);
    // SAFETY: The providers are free-threaded, as `platform_node_impl_send_sync` checks.
    unsafe impl Sync for Shared {}

    let mut adapter = Headless::new(whole(table(Role::Grid), 0));
    let shared = &Shared([1, 2, 10, 22, 23].map(|id| adapter.element(id)).to_vec());
    let is_done = &std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(move || {
                let shared = shared;
                let mut asked = 0;
                while asked < 50 || !is_done.load(std::sync::atomic::Ordering::Relaxed) {
                    asked += 1;
                    for element in &shared.0 {
                        ask_all(element);
                    }
                }
            });
        }
        for round in 0..300 {
            let mut nodes = table(Role::Grid);
            if round % 2 == 0 {
                // Without the row that 21, 22 and 23 are in.
                nodes.retain(|(id, _)| !matches!(id, 4 | 21 | 22 | 23));
                nodes[3].1 = node(Role::RowGroup, &[5]);
            }
            adapter.raise(part(nodes, 0));
        }
        is_done.store(true, std::sync::atomic::Ordering::Relaxed);
    });
}

fn ask_all(element: &IRawElementProviderSimple) {
    unsafe {
        for property in [
            UIA_NamePropertyId,
            UIA_LabeledByPropertyId,
            UIA_DescribedByPropertyId,
            UIA_AriaPropertiesPropertyId,
            UIA_ProviderDescriptionPropertyId,
        ] {
            let _ = element.GetPropertyValue(property);
        }
        if let Ok(grid) = element.cast::<IGridProvider>() {
            let _ = grid.GetItem(2, 2);
            let _ = grid.RowCount();
        }
        if let Ok(item) = element.cast::<IGridItemProvider>() {
            let _ = (item.Row(), item.Column(), item.ContainingGrid());
        }
        if let Ok(selection) = element.cast::<ISelectionProvider>() {
            let _ = in_array(selection.GetSelection().unwrap_or(std::ptr::null_mut()));
        }
        if let Ok(item) = element.cast::<ITableItemProvider>() {
            let _ = in_array(item.GetColumnHeaderItems().unwrap_or(std::ptr::null_mut()));
        }
    }
}
