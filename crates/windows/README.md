# nexaccess-windows

The Windows (UI Automation) adapter for [AccessKit](https://accesskit.dev/) programs, with more of
UI Automation than `accesskit_windows`, for Narrator, NVDA, JAWS and the other assistive technologies
of Windows, and for test tools:

- tables with rows, columns, cells at a row and column, spans and headers;
- views that can be scrolled, with their position, by page and by percent;
- headings with their level, and landmarks that say what they are;
- access keys and keyboard shortcuts;
- what labels and describes a control, what is read after it, and whether its data is valid;
- rows that can be selected, and what is selected in tables and trees.

It also has fixes that `accesskit_windows` 0.35.3 doesn't have, such as for a program that ends on
Windows 10 when a text field goes away while NVDA runs. The
[changelog](https://github.com/thirawat27/nexaccess/blob/main/crates/windows/CHANGELOG.md) lists them.

It is a fork of `accesskit_windows` 0.35.3 with the same Rust API: use `nexaccess_windows::Adapter`
or `nexaccess_windows::SubclassingAdapter` where you would use the `accesskit_windows` ones. To use it
under `accesskit_winit`, egui or anything else that depends on `accesskit_windows`, see the
[README of the repository](https://github.com/thirawat27/nexaccess#getting-started). With winit and no
other library in between, [`nexaccess-winit`](https://crates.io/crates/nexaccess-winit) needs no patch.

## Using it

```toml
[target.'cfg(target_os = "windows")'.dependencies]
nexaccess-windows = "0.1"
```

Which adapter to take depends on the window procedure:

- **The window belongs to a windowing library**: `SubclassingAdapter`. It handles the messages it
  needs by itself. Create it before the window is shown or has the focus for the first time.
- **The window procedure is your own**: `Adapter`. Give it `WM_GETOBJECT` with `handle_wm_getobject`,
  and tell it with `update_window_focus_state` when the window gets or loses the focus.

```rust,ignore
use accesskit::{ActionHandler, ActionRequest, ActivationHandler, TreeUpdate};
use nexaccess_windows::{HWND, SubclassingAdapter};

struct Handler;

impl ActivationHandler for Handler {
    // `None` is fine too; then give the whole tree to the next `update_if_active`.
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        Some(whole_tree())
    }
}

impl ActionHandler for Handler {
    fn do_action(&mut self, request: ActionRequest) {
        // Pass it on to your event loop: this can be called on another thread.
    }
}

// On the thread of the window, which is not visible yet.
let mut adapter = SubclassingAdapter::new(HWND(window), Handler, Handler);

// When something has changed:
if let Some(events) = adapter.update_if_active(|| changed_nodes()) {
    events.raise();
}
```

What `update_if_active` and the others give back must be raised, or a screen reader hears nothing of
the change. Let go of locks and borrows first: the window can get `WM_GETOBJECT` meanwhile.

Drop the adapter before the window or after it, as you like.

### Tables

Give a `Table`, `Grid`, `TreeGrid` or `ListGrid` its `Row`s, in `RowGroup`s if you want, and those
their `Cell`s, `GridCell`s, `ColumnHeader`s and `RowHeader`s. Where you leave out `row_index` and
`column_index`, they are worked out as a browser does for HTML, also with cells that span several rows
or columns. If the tree has only the rows in sight, set `row_index`, `column_index`, and the
`row_count` and `column_count` of the table. All indices start at 0.

### Scrolling

Give a view `scroll_x` and `scroll_x_max`, or `scroll_y` and `scroll_y_max`, and its bounds. Then
support `ScrollUp`, `ScrollDown`, `ScrollLeft` and `ScrollRight`, which say whether to go by an item
or by a page, or `SetScrollOffset`, or all of them. With `SetScrollOffset` alone, a page is the size
of the view and an item a tenth of that.

## Looking at it

- Narrator: Ctrl-Windows-Enter, then Caps Lock and the arrows.
- [Accessibility Insights](https://accessibilityinsights.io/) and Inspect, which comes with the Windows
  SDK, show the properties and patterns of an element.

## Known issues

- The fix for Windows 10 is tested with what UI Automation asks there, not on Windows 10 itself.
- Listened to with Narrator and NVDA 2026.3 on Windows 11, not with JAWS.
- When a row without a label gets the focus, Narrator says only "row" or "selected", and NVDA "data
  item". Give the row a label, or the focus to its cells.
- NVDA reads the level of a heading only in documents, from the style of the text, which the adapter
  doesn't give.
- There is no event when the place of a cell or the size of a table changes, unless the program gives
  them (`row_index`, `row_count` and the like). Screen readers ask for them anew.

Not affiliated with or endorsed by the AccessKit project.
