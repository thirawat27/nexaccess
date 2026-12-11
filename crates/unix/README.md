# nexaccess-unix

> **Independent fork.** `nexaccess-unix` started as `accesskit_unix 0.24.2`. It runs on zbus 6, has more of AT-SPI
> (tables, searches, relations, actions), and is maintained on its own in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

This is a Unix adapter for [AccessKit](https://accesskit.dev/). It exposes an AccessKit accessibility tree through the AT-SPI protocol.
Its public API is the same as that of `accesskit_unix` 0.24.2.

## Using it

On its own, use `nexaccess_unix::Adapter` where you would use `accesskit_unix::Adapter`:

```toml
[target.'cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))'.dependencies]
nexaccess-unix = "0.2"
```

Under `accesskit_winit` or `egui`/`eframe`, which ask for `accesskit_unix` by name, you don't
change your code; add this to the `Cargo.toml` of your workspace root:

```toml
[patch.crates-io]
accesskit_unix = { git = "https://github.com/thirawat27/nexaccess", tag = "v0.2.0" }
```

See the [nexaccess README](https://github.com/thirawat27/nexaccess#readme) for offline builds
and how to check that zbus 5 is gone.

## Compatibility with async runtimes

While this crate's API is purely blocking, it internally runs asynchronous tasks on a thread of its own.

- If you use tokio, make sure to enable the `tokio` feature of this crate.
- If you use another async runtime or if you don't use one at all, the default feature will suit your needs.
