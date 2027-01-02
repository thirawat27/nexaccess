# nexaccess-windows

The Windows (UI Automation) adapter for [AccessKit](https://accesskit.dev/) programs, with fixes that
`accesskit_windows` 0.35.3 doesn't have, such as for a program that ends on Windows 10 when a text field
goes away while NVDA runs. The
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

## Looking at it

- Narrator: Ctrl-Windows-Enter, then Caps Lock and the arrows.
- [Accessibility Insights](https://accessibilityinsights.io/) and Inspect, which comes with the Windows
  SDK, show the properties and patterns of an element.

## Known issues

- The fix for Windows 10 is tested with what UI Automation asks there, not on Windows 10 itself.
- What Narrator and NVDA say has not been listened to yet.

Not affiliated with or endorsed by the AccessKit project.
