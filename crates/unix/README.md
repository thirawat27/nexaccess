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
accesskit_unix = { git = "https://github.com/thirawat27/nexaccess", tag = "nexaccess-unix-v0.3.15" }
```

See the [nexaccess README](https://github.com/thirawat27/nexaccess#readme) for offline builds
and how to check that zbus 5 is gone.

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
