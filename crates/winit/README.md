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
| Windows            | `accesskit_windows`                                                     |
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

If you turn off the default features, name the ones you need: `rwh_06`, and for Linux
`accesskit_unix` with either `async-io` or `tokio`.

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
