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
