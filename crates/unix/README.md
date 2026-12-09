# nexaccess-unix

> **Community-maintained fork.** `nexaccess-unix` is `accesskit_unix 0.24.2` ported to zbus 6, maintained in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

This is a Unix adapter for [AccessKit](https://accesskit.dev/). It exposes an AccessKit accessibility tree through the AT-SPI protocol.
Its public API is the same as that of `accesskit_unix` 0.24.2; to use it under `accesskit_winit`, see the
[forwarding shim](https://github.com/thirawat27/nexaccess#under-accesskit_winit-or-anything-else-that-depends-on-accesskit_unix).

## Compatibility with async runtimes

While this crate's API is purely blocking, it internally runs asynchronous tasks on a thread of its own.

- If you use tokio, make sure to enable the `tokio` feature of this crate.
- If you use another async runtime or if you don't use one at all, the default feature will suit your needs.
