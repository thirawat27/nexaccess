# nexaccess-macos

The macOS (NSAccessibility) adapter for [AccessKit](https://accesskit.dev/) programs, with more of
NSAccessibility than `accesskit_macos`, for VoiceOver, Voice Control, Zoom and the other assistive
technologies of macOS:

- tables with rows, columns, cells at a column and row, spans and headers, and column objects;
- trees as outlines, with every visible row, disclosure and levels;
- expand and collapse, and notifications when they change;
- custom actions in the VoiceOver actions menu;
- custom rotors for headings, links, landmarks and form controls;
- headings with their level, landmarks that say what they are;
- searches for headings, links, tables and the like in web content;
- the language of every element, for the voice of VoiceOver;
- native views next to the AccessKit elements;
- `accessibilityTitleUIElement` from `labelled_by`, and `AXInvalid`.

It is a fork of `accesskit_macos` 0.27.3 with the same Rust API: use `nexaccess_macos::Adapter`
or `nexaccess_macos::SubclassingAdapter` where you would use the `accesskit_macos` ones. To use it
under `accesskit_winit`, egui or anything else that depends on `accesskit_macos`, see the
[README of the repository](https://github.com/thirawat27/nexaccess#getting-started). With winit and no
other library in between, [`nexaccess-winit`](https://crates.io/crates/nexaccess-winit) needs no patch.

## Using it

```toml
[target.'cfg(target_os = "macos")'.dependencies]
nexaccess-macos = "0.5"
```

Which adapter to take depends on the `NSView`:

- **The view belongs to a windowing library**: `SubclassingAdapter`. It answers for the view by
  itself. Create it before the window is shown or has the focus, and before anything observes the
  view.
- **The class of the view is your own**: `Adapter`. Implement `accessibilityChildren`,
  `accessibilityFocusedUIElement` and `accessibilityHitTest:` of the view with its methods
  `view_children`, `focus` and `hit_test`.

```rust,ignore
use accesskit::{ActionHandler, ActionRequest, ActivationHandler, TreeUpdate};
use nexaccess_macos::SubclassingAdapter;

struct Handler;

impl ActivationHandler for Handler {
    // `None` is fine too; then give the whole tree to the next `update_if_active`.
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        Some(whole_tree())
    }
}

impl ActionHandler for Handler {
    fn do_action(&mut self, request: ActionRequest) {
        // Pass it on to your event loop.
    }
}

// SAFETY: `view` points to the `NSView` of a window that exists. On the main thread.
let mut adapter = unsafe { SubclassingAdapter::new(view, Handler, Handler) };

// When something has changed:
if let Some(events) = adapter.update_if_active(|| changed_nodes()) {
    events.raise();
}
// When the view gets or loses the focus:
if let Some(events) = adapter.update_view_focus_state(true) {
    events.raise();
}
```

What `update_if_active` and the others give back must be raised, or VoiceOver hears nothing of the
change. Let go of locks and borrows first: AppKit may ask the view something meanwhile.

Everything happens on the main thread, and the action handler is called there too.

Call `scroll_settled_event` at the end of a scroll gesture, so that VoiceOver moves its cursor to
where the element is then.

## Looking at it

- VoiceOver: Command-F5, then Control-Option and the arrows.
- Accessibility Inspector, which comes with Xcode, shows the attributes of an element.
- [`examples/ax-dump`](https://github.com/thirawat27/nexaccess/tree/main/examples/ax-dump) prints the
  tree of a program, and [`examples/ax-check`](https://github.com/thirawat27/nexaccess/tree/main/examples/ax-check)
  checks what Voice Control, Zoom and Hover Text need.
- [`examples/voiceover-demo`](https://github.com/thirawat27/nexaccess/tree/main/examples/voiceover-demo)
  is a winit program with one of everything.

Not affiliated with or endorsed by the AccessKit project.

## Known issues

- VoiceOver doesn't say "invalid data" for an invalid text field outside web content.
- Pressing an expandable button doesn't announce the new state at once.
- VoiceOver doesn't say the number of rows and columns of a table.
- A polite announcement of a live region is dropped if VoiceOver is speaking; `Live::Assertive`
  interrupts instead (from upstream,
  [AccessKit#852](https://github.com/AccessKit/accesskit/issues/852)).
- The selected state of ListBox items is not reported (from upstream,
  [AccessKit#520](https://github.com/AccessKit/accesskit/issues/520)).
