// Copyright 2027 The nexaccess contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! What accesskit_windows 0.35.3 gets wrong.

use accesskit::{Action, ActionData, Node, NodeId, Point, Rect, Role, TextPosition, TextSelection};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::SAFEARRAY, Variant::VARIANT},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::*,
};

use super::headless::*;
use crate::{QueuedEvents, SubclassingAdapter, window_handle::WindowHandle};

fn text_run(text: &str) -> Node {
    let mut run = Node::new(Role::TextRun);
    run.set_value(text);
    run.set_character_lengths(vec![1; text.len()]);
    run
}

fn selection(run: u64, from: usize, to: usize) -> TextSelection {
    let at = |character_index| TextPosition {
        node: NodeId(run),
        character_index,
    };
    TextSelection {
        anchor: at(from),
        focus: at(to),
    }
}

// Windows 10 doesn't handle the error that this was, and the process ends (AccessKit #931).
#[test]
fn a_removed_node_still_says_what_provides_it() {
    let mut adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1])),
            (1, labelled(Role::Button, "b")),
        ],
        0,
    ));
    let element = adapter.element(1);
    let before = adapter.text(1, UIA_ProviderDescriptionPropertyId);
    adapter.update(part(vec![(0, node(Role::Window, &[]))], 0));
    for property in [UIA_ProviderDescriptionPropertyId, UIA_FrameworkIdPropertyId] {
        assert!(unsafe { element.GetPropertyValue(property) }.is_ok());
    }
    let after = unsafe { element.GetPropertyValue(UIA_ProviderDescriptionPropertyId) }.unwrap();
    assert_eq!(as_text(&after), before);
    // Anything else is an error, as UI Automation wants it.
    let name = unsafe { element.GetPropertyValue(UIA_NamePropertyId) };
    assert_eq!(
        name.err().map(|error| error.code()),
        Some(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
    );
}

#[test]
fn a_removed_text_field_has_no_change_of_text() {
    let tree = || {
        whole(
            vec![
                (0, node(Role::Window, &[1, 3])),
                (1, node(Role::TextInput, &[2])),
                (2, text_run("one")),
                (3, node(Role::TextInput, &[4])),
                (4, text_run("two")),
            ],
            0,
        )
    };
    let mut adapter = Headless::new(tree());
    let events = adapter.update(part(vec![(0, node(Role::Window, &[3]))], 0));
    assert!(nodes_with(&events, UIA_Text_TextChangedEventId).is_empty());
    // One that stays has it, and before all other events.
    let mut input = node(Role::TextInput, &[4]);
    input.set_label("name");
    let events = adapter.update(part(vec![(3, input), (4, text_run("three"))], 0));
    assert_eq!(nodes_with(&events, UIA_Text_TextChangedEventId), [3]);
    assert!(!nodes_with(&events[..1], UIA_Text_TextChangedEventId).is_empty());
}

// NVDA said "unselected" and the old text (AccessKit #920).
#[test]
fn a_text_field_that_loses_the_focus_has_no_change_of_selection() {
    let input = |selected: Option<(u64, usize, usize)>, run: u64| {
        let mut input = node(Role::TextInput, &[run]);
        if let Some((run, from, to)) = selected {
            input.set_text_selection(selection(run, from, to));
        }
        input
    };
    let mut adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 3])),
            (1, input(Some((2, 0, 3)), 2)),
            (2, text_run("one")),
            (3, input(None, 4)),
            (4, text_run("two")),
        ],
        1,
    ));
    let events = adapter.update(part(
        vec![(1, input(None, 2)), (3, input(Some((4, 0, 3)), 4))],
        3,
    ));
    let id = UIA_Text_TextSelectionChangedEventId;
    assert_eq!(nodes_with(&events, id), [3]);
    let events = adapter.update(part(vec![(3, input(Some((4, 1, 1)), 4))], 3));
    assert_eq!(nodes_with(&events, id), [3]);
}

// Narrator called it a region (AccessKit #938).
#[test]
fn a_window_is_not_a_region() {
    let adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1])),
            (1, labelled(Role::Region, "r")),
        ],
        0,
    ));
    assert_eq!(adapter.text(0, UIA_AriaRolePropertyId), "");
    assert_eq!(adapter.text(1, UIA_AriaRolePropertyId), "region");
}

// Narrator said "minimum 0 and maximum 0" (AccessKit #939).
#[test]
fn a_number_without_limits_has_none() {
    let number = |min: Option<f64>, max: Option<f64>| {
        let mut node = Node::new(Role::SpinButton);
        node.set_numeric_value(5.);
        if let Some(min) = min {
            node.set_min_numeric_value(min);
        }
        if let Some(max) = max {
            node.set_max_numeric_value(max);
        }
        node
    };
    let mut adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 2])),
            (1, number(Some(0.), None)),
            (2, number(Some(-1.), Some(9.))),
        ],
        0,
    ));
    let limits = |adapter: &Headless, id| {
        let range: IRangeValueProvider = adapter.pattern(id, UIA_RangeValuePatternId).unwrap();
        unsafe { (range.Minimum().ok(), range.Maximum().ok(), range.Value()) }
    };
    assert_eq!(limits(&adapter, 1), (Some(0.), None, Ok(5.)));
    assert_eq!(limits(&adapter, 2), (Some(-1.), Some(9.), Ok(5.)));

    // Narrator then reads the number only if there is a text of it.
    let text = adapter.pattern::<IValueProvider>(1, UIA_ValuePatternId);
    let text = text.expect("a text of the number");
    assert_eq!(unsafe { text.Value() }, Ok("5".into()));
    assert!(
        adapter
            .pattern::<IValueProvider>(2, UIA_ValuePatternId)
            .is_none()
    );
    unsafe { text.SetValue(w!(" 7.5 ")) }.unwrap();
    assert_eq!(
        adapter.actions.take()[0].data,
        Some(ActionData::NumericValue(7.5))
    );
    for wrong in [w!("seven"), w!("NaN"), w!(""), PCWSTR::null()] {
        assert!(unsafe { text.SetValue(wrong) }.is_err());
    }
    assert!(adapter.actions.take().is_empty());
    let mut changed = number(Some(0.), None);
    changed.set_numeric_value(6.);
    let events = adapter.update(part(vec![(1, changed)], 0));
    assert_eq!(nodes_with_new(&events, UIA_ValueValuePropertyId), [1]);

    let events = adapter.update(part(vec![(1, number(Some(0.), Some(7.)))], 0));
    assert_eq!(
        nodes_with_new(&events, UIA_RangeValueMaximumPropertyId),
        [1]
    );
    assert_eq!(limits(&adapter, 1), (Some(0.), Some(7.), Ok(5.)));
}

// AccessKit #866
#[test]
fn a_splitter_can_be_moved() {
    let splitter = || {
        let mut node = Node::new(Role::Splitter);
        node.set_numeric_value(0.5);
        node.add_action(Action::SetValue);
        node
    };
    let mut fixed = splitter();
    fixed.set_read_only();
    let adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 2])),
            (1, splitter()),
            (2, fixed),
        ],
        0,
    ));
    let range =
        |id| -> IRangeValueProvider { adapter.pattern(id, UIA_RangeValuePatternId).unwrap() };
    assert!(!unsafe { range(1).IsReadOnly() }.unwrap().as_bool());
    assert!(unsafe { range(2).IsReadOnly() }.unwrap().as_bool());
    unsafe { range(1).SetValue(0.7) }.unwrap();
    let requests = adapter.actions.take();
    assert_eq!(requests[0].data, Some(ActionData::NumericValue(0.7)));
}

/// A text range that is not ours.
#[implement(ITextRangeProvider)]
struct Foreign;

#[allow(non_snake_case)]
impl ITextRangeProvider_Impl for Foreign_Impl {
    fn Clone(&self) -> Result<ITextRangeProvider> {
        Err(E_NOTIMPL.into())
    }
    fn Compare(&self, _: Ref<ITextRangeProvider>) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn CompareEndpoints(
        &self,
        _: TextPatternRangeEndpoint,
        _: Ref<ITextRangeProvider>,
        _: TextPatternRangeEndpoint,
    ) -> Result<i32> {
        Err(E_NOTIMPL.into())
    }
    fn ExpandToEnclosingUnit(&self, _: TextUnit) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn FindAttribute(
        &self,
        _: UIA_TEXTATTRIBUTE_ID,
        _: &VARIANT,
        _: BOOL,
    ) -> Result<ITextRangeProvider> {
        Err(E_NOTIMPL.into())
    }
    fn FindText(&self, _: &BSTR, _: BOOL, _: BOOL) -> Result<ITextRangeProvider> {
        Err(E_NOTIMPL.into())
    }
    fn GetAttributeValue(&self, _: UIA_TEXTATTRIBUTE_ID) -> Result<VARIANT> {
        Err(E_NOTIMPL.into())
    }
    fn GetBoundingRectangles(&self) -> Result<*mut SAFEARRAY> {
        Err(E_NOTIMPL.into())
    }
    fn GetEnclosingElement(&self) -> Result<IRawElementProviderSimple> {
        Err(E_NOTIMPL.into())
    }
    fn GetText(&self, _: i32) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn Move(&self, _: TextUnit, _: i32) -> Result<i32> {
        Err(E_NOTIMPL.into())
    }
    fn MoveEndpointByUnit(&self, _: TextPatternRangeEndpoint, _: TextUnit, _: i32) -> Result<i32> {
        Err(E_NOTIMPL.into())
    }
    fn MoveEndpointByRange(
        &self,
        _: TextPatternRangeEndpoint,
        _: Ref<ITextRangeProvider>,
        _: TextPatternRangeEndpoint,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Select(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn AddToSelection(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn ScrollIntoView(&self, _: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetChildren(&self) -> Result<*mut SAFEARRAY> {
        Err(E_NOTIMPL.into())
    }
}

// AccessKit #926
#[test]
fn a_text_range_of_another_provider_is_refused() {
    let adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1])),
            (1, node(Role::TextInput, &[2])),
            (2, text_run("one")),
        ],
        0,
    ));
    let text: ITextProvider = adapter.pattern(1, UIA_TextPatternId).unwrap();
    let range = unsafe { text.DocumentRange() }.unwrap();
    let foreign: ITextRangeProvider = Foreign.into();
    let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
    unsafe {
        let refused = Some(E_INVALIDARG);
        let code = |error: Error| error.code();
        assert_eq!(range.Compare(&foreign).err().map(code), refused);
        let compared = range.CompareEndpoints(start, &foreign, end);
        assert_eq!(compared.err().map(code), refused);
        let moved = range.MoveEndpointByRange(start, &foreign, end);
        assert_eq!(moved.err().map(code), refused);
        // Ours are not.
        let other = range.Clone().unwrap();
        assert!(range.Compare(&other).unwrap().as_bool());
        assert_eq!(range.CompareEndpoints(start, &other, end), Ok(-1));
        range.MoveEndpointByRange(start, &other, end).unwrap();
        assert_eq!(range.CompareEndpoints(start, &other, end), Ok(0));
    }
}

// AccessKit #587
#[test]
fn a_focus_that_is_not_there_is_no_panic() {
    let tree = |focus| {
        whole(
            vec![
                (0, node(Role::Window, &[1])),
                (1, labelled(Role::Button, "b")),
            ],
            focus,
        )
    };
    Headless::new(tree(9));
    let mut adapter = Headless::new(tree(1));
    let events = adapter.update(part(vec![(0, node(Role::Window, &[]))], 1));
    assert_eq!(nodes_with(&events, UIA_AutomationFocusChangedEventId), [0]);
}

// AccessKit #937
#[test]
fn a_relation_to_what_is_not_there_is_no_panic() {
    let button = |label: &str| {
        let mut button = Node::new(Role::Button);
        button.set_labelled_by(ids(&[9, 2]));
        button.set_controls(ids(&[9, 2]));
        button.set_class_name(label);
        button
    };
    let mut text = Node::new(Role::Label);
    text.set_value("text");
    let mut adapter = Headless::new(whole(
        vec![
            (0, node(Role::Window, &[1, 2])),
            (1, button("a")),
            (2, text),
        ],
        0,
    ));
    assert_eq!(adapter.text(1, UIA_NamePropertyId), "text");
    assert!(!adapter.property(1, UIA_ControllerForPropertyId).is_empty());
    adapter.update(part(vec![(1, button("b"))], 0));
}

#[test]
fn a_value_that_is_not_unicode_is_no_panic() {
    let mut input = Node::new(Role::TextInput);
    input.set_value("old");
    input.add_action(Action::SetValue);
    let adapter = Headless::new(whole(vec![(0, node(Role::Window, &[1])), (1, input)], 0));
    let value: IValueProvider = adapter.pattern(1, UIA_ValuePatternId).unwrap();
    let broken = [0x41, 0xd800, 0x42, 0];
    unsafe {
        value.SetValue(PCWSTR(broken.as_ptr())).unwrap();
        // This is what an empty BSTR is.
        value.SetValue(PCWSTR::null()).unwrap();
    }
    let values: Vec<_> = adapter.actions.take().into_iter().map(|r| r.data).collect();
    let text = |text: &str| Some(ActionData::Value(text.into()));
    assert_eq!(values, [text("A\u{fffd}B"), text("")]);
}

// AccessKit #848
#[test]
fn what_is_clipped_is_not_at_a_point() {
    let at = |mut node: Node, y0: f64, y1: f64| {
        node.set_bounds(Rect::new(0., y0, 200., y1));
        node
    };
    let mut view = at(node(Role::ScrollView, &[3, 4]), 50., 300.);
    view.set_clips_children();
    let window = super::create_hidden_window();
    let adapter = Headless::with_window(
        window.0,
        whole(
            vec![
                (0, at(node(Role::Window, &[1, 2]), 0., 300.)),
                (1, at(Node::new(Role::Button), 0., 50.)),
                (2, view),
                (3, at(Node::new(Role::Button), 10., 40.)),
                (4, at(Node::new(Role::Button), 90., 120.)),
            ],
            0,
        ),
    );
    let origin = crate::util::client_top_left(window).unwrap();
    let hit = |y: f64| {
        let root: IRawElementProviderFragmentRoot = adapter.element(0).cast().unwrap();
        let point = Point::new(origin.x + 100., origin.y + y);
        let found = unsafe { root.ElementProviderFromPoint(point.x, point.y) };
        found.ok().map(|found| id_of(&found))
    };
    assert_eq!(hit(25.), Some(1));
    assert_eq!(hit(100.), Some(4));
    assert_eq!(hit(290.), Some(2));
    assert_eq!(hit(400.), None);
    unsafe { DestroyWindow(window.0) }.unwrap();
}

// UI Automation asks on its own threads, also while the window goes away.
#[test]
fn a_window_that_is_gone_is_no_panic() {
    let window = super::create_hidden_window();
    let mut button = labelled(Role::Button, "b");
    button.set_bounds(Rect::new(0., 0., 9., 9.));
    let mut input = node(Role::TextInput, &[3]);
    input.set_bounds(Rect::new(0., 0., 9., 9.));
    let adapter = Headless::with_window(
        window.0,
        whole(
            vec![
                (0, node(Role::Window, &[1, 2])),
                (1, button),
                (2, input),
                (3, text_run("one")),
            ],
            0,
        ),
    );
    let button: IRawElementProviderFragment = adapter.element(1).cast().unwrap();
    assert!(unsafe { button.BoundingRectangle() }.is_ok());
    unsafe { DestroyWindow(window.0) }.unwrap();
    let gone = HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32);
    let error = unsafe { button.BoundingRectangle() }.unwrap_err();
    assert_eq!(error.code(), gone);
    let root: IRawElementProviderFragmentRoot = adapter.element(0).cast().unwrap();
    let error = unsafe { root.ElementProviderFromPoint(0., 0.) }.unwrap_err();
    assert_eq!(error.code(), gone);
    let text: ITextProvider = adapter.pattern(2, UIA_TextPatternId).unwrap();
    let error = unsafe { text.RangeFromPoint(UiaPoint::default()) }.unwrap_err();
    assert_eq!(error.code(), gone);
}

// The window of winit is destroyed later than it is dropped, and a program can have an update for it.
#[test]
fn events_for_a_window_that_is_gone_are_no_panic() {
    let _lock_guard = super::MUTEX.lock();
    super::with_client(|uia| {
        let (handler, _received) = super::FocusEventHandler::new();
        unsafe { uia.AddFocusChangedEventHandler(None, &handler) }?;
        let window = super::create_hidden_window();
        let tree = vec![
            (0, node(Role::Window, &[1, 2])),
            (1, labelled(Role::Button, "b")),
            (2, labelled(Role::Button, "c")),
        ];
        let mut adapter = Headless::with_window(window.0, whole(tree, 0));
        unsafe { DestroyWindow(window.0) }?;
        adapter.raise(part(vec![(1, labelled(Role::Button, "d"))], 1));
        adapter.raise(part(vec![(0, node(Role::Window, &[1]))], 0));
        Ok(())
    })
    .unwrap();
}

// What the program holds on to can be raised late.
#[test]
fn events_of_an_adapter_that_is_gone_are_no_panic() {
    let _lock_guard = super::MUTEX.lock();
    super::with_client(|uia| {
        let (handler, _received) = super::FocusEventHandler::new();
        unsafe { uia.AddFocusChangedEventHandler(None, &handler) }?;
        let window = super::create_hidden_window();
        let tree = vec![
            (0, node(Role::Window, &[1])),
            (1, labelled(Role::Button, "b")),
        ];
        let mut adapter = Headless::with_window(window.0, whole(tree, 0));
        let events = adapter.update(part(vec![(1, labelled(Role::Button, "d"))], 1));
        assert!(events.len() >= 2);
        drop(adapter);
        QueuedEvents(events).raise();
        unsafe { DestroyWindow(window.0) }
    })
    .unwrap();
}

const PROPERTY: PCWSTR = w!("AccessKitAdapter");

fn subclassed(window: WindowHandle) -> SubclassingAdapter {
    let tree = whole(vec![(0, node(Role::Window, &[]))], 0);
    SubclassingAdapter::new(window.0, Tree(Some(tree)), Actions::default())
}

// AccessKit #925
#[test]
fn nothing_is_left_on_a_window() {
    thread_local! {
        static LEFT: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    }
    /// Looks at the window when the adapter is done with the last message.
    extern "system" fn last(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if message == WM_NCDESTROY {
            LEFT.set(!unsafe { GetPropW(window, PROPERTY) }.is_invalid());
        }
        unsafe { DefWindowProcW(window, message, w, l) }
    }
    let window = super::create_hidden_window();
    unsafe { SetWindowLongPtrW(window.0, GWLP_WNDPROC, last as *const () as _) };
    let adapter = subclassed(window);
    assert!(!unsafe { GetPropW(window.0, PROPERTY) }.is_invalid());
    drop(adapter);
    assert!(unsafe { GetPropW(window.0, PROPERTY) }.is_invalid());
    let adapter = subclassed(window);
    unsafe { DestroyWindow(window.0) }.unwrap();
    assert!(!LEFT.get());
    drop(adapter);
}

#[test]
fn a_subclass_on_top_of_ours_stays() {
    thread_local! {
        static BELOW: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
        static SEEN: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    extern "system" fn top(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        SEEN.set(SEEN.get() + 1);
        unsafe {
            let below = std::mem::transmute::<isize, WNDPROC>(BELOW.get());
            CallWindowProcW(below, window, message, w, l)
        }
    }
    let window = super::create_hidden_window();
    let adapter = subclassed(window);
    let below = unsafe { SetWindowLongPtrW(window.0, GWLP_WNDPROC, top as *const () as _) };
    #[allow(clippy::unnecessary_cast)]
    BELOW.set(below as isize);
    drop(adapter);
    let title = [0u16; 8];
    unsafe {
        SendMessageW(
            window.0,
            WM_GETTEXT,
            Some(WPARAM(title.len())),
            Some(LPARAM(title.as_ptr() as isize)),
        );
        // The adapter is not there to answer.
        assert!(!UiaHasServerSideProvider(window.0).as_bool());
    }
    assert!(SEEN.get() >= 1);
    unsafe { DestroyWindow(window.0) }.unwrap();
}
