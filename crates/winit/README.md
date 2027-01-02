# nexaccess-winit

> **Independent fork.** `nexaccess-winit` started as `accesskit_winit` 0.34.3 and is maintained on its own in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

The [winit](https://crates.io/crates/winit) 0.30 adapter for [AccessKit](https://accesskit.dev/)
programs, with nexaccess where nexaccess has an adapter:

| System             | Adapter                                                                 |
|--------------------|-------------------------------------------------------------------------|
| Linux and the BSDs | [`nexaccess-unix`](https://crates.io/crates/nexaccess-unix), on zbus 6  |
| macOS              | [`nexaccess-macos`](https://crates.io/crates/nexaccess-macos)           |
| Windows            | [`nexaccess-windows`](https://crates.io/crates/nexaccess-windows)       |
| iOS                | `accesskit_ios`                                                         |
| Android            | `accesskit_android`, with the feature `accesskit_android`               |
| Others             | none: it does nothing, but compiles                                     |

A program needs no `[patch.crates-io]` for this, and no `unsafe` code of its own: the call with the
pointer to the `NSView` of the window is in here.

## Using it

It has the Rust API and the features of `accesskit_winit` 0.34.3. Change the dependency,

```toml
[dependencies]
nexaccess-winit = "0.1"
```

and the name in the code:

```rust,ignore
use nexaccess_winit::{Adapter, Event, WindowEvent};
```

Two rules: create the adapter while the window is still invisible, and give it every event of the
window before you handle it. A whole program, with a button that counts:

```rust,no_run
use accesskit::{Action, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use nexaccess_winit::{Adapter, Event as AccessEvent, WindowEvent as AccessWindowEvent};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    window::{Window, WindowId},
};

const WINDOW: NodeId = NodeId(0);
const BUTTON: NodeId = NodeId(1);

struct App {
    proxy: EventLoopProxy<AccessEvent>,
    window: Option<(Window, Adapter)>,
    count: u32,
}

impl App {
    fn tree(count: u32) -> TreeUpdate {
        let mut window = Node::new(Role::Window);
        window.set_label("Example");
        window.set_children(vec![BUTTON]);
        let mut button = Node::new(Role::Button);
        button.set_label(format!("Clicked {count} times"));
        // In pixels of the window, where it is drawn.
        button.set_bounds(Rect::new(20.0, 20.0, 220.0, 60.0));
        button.add_action(Action::Click);
        button.add_action(Action::Focus);
        TreeUpdate {
            nodes: vec![(WINDOW, window), (BUTTON, button)],
            tree: Some(TreeInfo::new(WINDOW)),
            tree_id: TreeId::ROOT,
            focus: BUTTON,
        }
    }

    fn update(&mut self) {
        let count = self.count;
        if let Some((_, adapter)) = &mut self.window {
            // The closure only runs if somebody needs the tree.
            adapter.update_if_active(|| Self::tree(count));
        }
    }
}

impl ApplicationHandler<AccessEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes().with_title("Example").with_visible(false);
        let window = event_loop.create_window(attributes).unwrap();
        let adapter = Adapter::with_event_loop_proxy(event_loop, &window, self.proxy.clone());
        window.set_visible(true);
        self.window = Some((window, adapter));
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some((window, adapter)) = &mut self.window {
            adapter.process_event(window, &event);
        }
        if event == WindowEvent::CloseRequested {
            event_loop.exit();
        }
        // Draw the window and handle the mouse and the keyboard here, as always.
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: AccessEvent) {
        match event.window_event {
            AccessWindowEvent::InitialTreeRequested => self.update(),
            AccessWindowEvent::ActionRequested(request) => {
                if request.action == Action::Click && request.target_node == BUTTON {
                    self.count += 1;
                    self.update();
                }
            }
            AccessWindowEvent::AccessibilityDeactivated => {}
        }
    }
}

fn main() -> Result<(), winit::error::EventLoopError> {
    let event_loop = EventLoop::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    event_loop.run_app(&mut App { proxy, window: None, count: 0 })
}
```

### Which constructor

| Constructor             | The first tree                                   | Requests come                          |
|-------------------------|--------------------------------------------------|----------------------------------------|
| `with_event_loop_proxy` | sent later, for `InitialTreeRequested`           | to the event loop                      |
| `with_mixed_handlers`   | given at once by your `ActivationHandler`        | to the event loop                      |
| `with_direct_handlers`  | given at once by your `ActivationHandler`        | to your handlers, on any thread        |

The first is the easiest. The others spare some systems an empty tree at the beginning.

## Features

| Feature              | Default | What for                                                              |
|----------------------|---------|-----------------------------------------------------------------------|
| `accesskit_unix`     | yes     | Linux and the BSDs. It has the name that it has in `accesskit_winit`  |
| `async-io`           | yes     | `nexaccess-unix` without Tokio                                        |
| `tokio`              | no      | `nexaccess-unix` with Tokio, instead of `async-io`                    |
| `rwh_06`, `rwh_05`   | `rwh_06`| the version of `raw-window-handle`; one of them                       |
| `accesskit_android`  | no      | Android                                                               |

`winit/x11` and `winit/wayland` are on by default too. If you turn off the default features, name the
ones you need: `rwh_06`, and for Linux `accesskit_unix` with either `async-io` or `tokio`. With Tokio,
for example:

```toml
nexaccess-winit = { version = "0.1", default-features = false, features = ["accesskit_unix", "tokio", "rwh_06"] }
```

Libraries that depend on `accesskit_winit` by name, such as egui, don't see this package. For those,
use the patches in the [README of the repository](https://github.com/thirawat27/nexaccess#readme).

## Compatibility with async runtimes

This matters on Linux and the BSDs only. The API is blocking, but there are asynchronous tasks
behind it. If your program uses Tokio, use the feature `tokio` instead of `async-io`. Otherwise the
default is right.

## iOS

A program that is built with the SDK of iOS 27 or later only starts if its `Info.plist` says that it
uses scenes, and winit 0.30 puts its window into none, so the screen stays black
([winit #4224](https://github.com/rust-windowing/winit/issues/4224)). The adapter puts the window into
the scene of the program and gives it the size of that. The program only needs this in its
`Info.plist`, with the name of a configuration, and no delegate:

```xml
<key>UIApplicationSceneManifest</key>
<dict>
    <key>UIApplicationSupportsMultipleScenes</key>
    <false/>
    <key>UISceneConfigurations</key>
    <dict>
        <key>UIWindowSceneSessionRoleApplication</key>
        <array>
            <dict>
                <key>UISceneConfigurationName</key>
                <string>Default</string>
            </dict>
        </array>
    </dict>
</dict>
```

Without it nothing changes. Keep the adapter as long as the window: it also waits for a scene that
connects later. Tried in the simulators of iPhone and iPad, not on a device.

What the user pastes with Cmd+V on a keyboard with keys comes as if it was typed, in
`WindowEvent::KeyboardInput`, while the window allows input methods. Its lines are joined by spaces,
because a line break would be the Return key. Not tried yet.

## Android

As with `accesskit_winit`, only
[GameActivity](https://developer.android.com/games/agdk/game-activity) works.

## Licence

Apache-2.0, as `accesskit_winit`.
