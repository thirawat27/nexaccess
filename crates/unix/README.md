# nexaccess-unix

> **Independent fork.** `nexaccess-unix` started as `accesskit_unix 0.24.2`. It runs on zbus 6, has more of AT-SPI
> (tables, searches, relations, links, actions, the clipboard), and is maintained on its own in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

This is a Unix adapter for [AccessKit](https://accesskit.dev/). It exposes an AccessKit accessibility tree through the AT-SPI protocol.
Its public API is that of `accesskit_unix` 0.24.2, plus `set_clipboard`.

## Using it

On its own, use `nexaccess_unix::Adapter` where you would use `accesskit_unix::Adapter`:

```toml
[target.'cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))'.dependencies]
nexaccess-unix = "0.3"
```

Under `accesskit_winit` or `egui`/`eframe`, which ask for `accesskit_unix` by name, you don't
change your code; add this to the `Cargo.toml` of your workspace root:

```toml
[patch.crates-io]
accesskit_unix = { git = "https://github.com/thirawat27/nexaccess", tag = "nexaccess-unix-v0.3.16" }
```

See the [nexaccess README](https://github.com/thirawat27/nexaccess#readme) for offline builds
and how to check that zbus 5 is gone. With winit and no other library in between,
[`nexaccess-winit`](https://crates.io/crates/nexaccess-winit) needs no patch.

## A program to start from

One `Adapter` for each window. It asks for the tree when an assistive technology is there, and not
before:

```rust,no_run
use accesskit::{
    Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId,
    Role, TreeId, TreeInfo, TreeUpdate,
};
use nexaccess_unix::Adapter;

const WINDOW: NodeId = NodeId(0);
const BUTTON: NodeId = NodeId(1);

fn tree(label: &str) -> TreeUpdate {
    let mut window = Node::new(Role::Window);
    window.set_label("Example");
    window.set_children(vec![BUTTON]);
    let mut button = Node::new(Role::Button);
    button.set_label(label);
    button.add_action(Action::Click);
    button.add_action(Action::Focus);
    TreeUpdate {
        nodes: vec![(WINDOW, window), (BUTTON, button)],
        tree: Some(TreeInfo::new(WINDOW)),
        tree_id: TreeId::ROOT,
        focus: BUTTON,
    }
}

struct Handler;

impl ActivationHandler for Handler {
    // The first tree. `None` is fine too; then give all of it to the next `update_if_active`.
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        Some(tree("Play"))
    }
}

impl ActionHandler for Handler {
    // What the user does through the assistive technology. Pass it on to your event loop.
    fn do_action(&mut self, request: ActionRequest) {
        println!("{request:?}");
    }
}

impl DeactivationHandler for Handler {
    fn deactivate_accessibility(&mut self) {}
}

fn main() {
    let mut adapter = Adapter::new(Handler, Handler, Handler);
    // When the window gets or loses the focus:
    adapter.update_window_focus_state(true);
    // When something has changed. An update needs only the nodes that did.
    adapter.update_if_active(|| tree("Pause"));
    // Your event loop goes here; dropping the adapter takes the window away.
}
```

| When                                | Call                                                                          |
|-------------------------------------|-------------------------------------------------------------------------------|
| the window gets or loses the focus  | `update_window_focus_state`. Screen readers follow the focus only in a window that has it |
| something in the window changes     | `update_if_active`. The closure only runs if somebody needs the tree          |
| the window is moved or resized      | `set_root_window_bounds`, under X11. Under Wayland a program can't know where it is |
| the window is closed                | drop the adapter                                                              |

The handlers are called on another thread, so send what they get to your event loop.

`cargo run -p nexaccess-unix --example demo`, from a checkout of the repository, shows a small document
with a table, and the [nexaccess README](https://github.com/thirawat27/nexaccess#does-it-work) how
to look at it.

## When the accessibility bus comes and goes

Nothing to do here. If the accessibility bus or its registry ends and starts again, the adapter puts
the windows on the new one. If the bus can't be reached, it tries again, after a second at first and
then up to every minute.

## Copy, cut and paste

Neither AccessKit nor nexaccess has access to a clipboard. Give it yours, once per program, and
assistive technologies can copy, cut and paste text. With the [`arboard`](https://crates.io/crates/arboard)
crate, for example:

```rust,ignore
struct SystemClipboard(arboard::Clipboard);

impl nexaccess_unix::Clipboard for SystemClipboard {
    fn read_text(&mut self) -> Option<String> {
        self.0.get_text().ok()
    }

    fn write_text(&mut self, text: &str) -> bool {
        self.0.set_text(text).is_ok()
    }
}

nexaccess_unix::set_clipboard(SystemClipboard(arboard::Clipboard::new()?));
```

This also works under `accesskit_winit`. There, add `accesskit_unix = "0.24.2"` to your Linux
dependencies, which the patch above turns into nexaccess, and call `accesskit_unix::set_clipboard`.
Don't depend on `nexaccess-unix` next to the patch: that would be a second copy of it, and setting
the clipboard of one does nothing for the other.

## Compatibility with async runtimes

While this crate's API is purely blocking, it internally runs asynchronous tasks on a thread of its own.

- If you use tokio, make sure to enable the `tokio` feature of this crate.
- If you use another async runtime or if you don't use one at all, the default feature will suit your needs.

Only one of them can be on, so turn off the default features for Tokio:

```toml
nexaccess-unix = { version = "0.3", default-features = false, features = ["tokio"] }
```

## If a screen reader says nothing

- Is accessibility on, and `at-spi2-core` installed? The
  [nexaccess README](https://github.com/thirawat27/nexaccess#does-it-work) says how to turn it on and
  how to print what a screen reader sees.
- Is the window listed, but empty? Then `request_initial_tree` gave `None`, and no
  `update_if_active` has come since.
- Is the focus not announced? Call `update_window_focus_state(true)`, and give `focus` in every
  `TreeUpdate`.
