# nexaccess-atspi

> **Independent fork.** `nexaccess-atspi` is `atspi 0.29.0` ported to zbus 6, maintained in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

Higher level, asynchronous, pure Rust [AT-SPI2](https://www.freedesktop.org/wiki/Accessibility/AT-SPI2/) protocol implementation using
[zbus](https://crates.io/crates/zbus) 6.

The upstream `atspi` crate is part of the [Odilia screen reader project](https://odilia.app).

## Design

* Fully safe, with `#[deny(unsafe_code)]`
* Linted with `#[deny(clippy:all, clippy::pedantic, clippy::cargo)]`

This crate makes use of the [zbus crate](https://crates.io/crates/zbus) for
[dbus communication](https://www.freedesktop.org/wiki/Software/dbus/).
It uses the asynchronous zbus API.

## Feature Flags

- `default`: `connection`, `p2p`, `proxies`, `wrappers`.
- `connection`: `AccessibilityConnection`, to receive and send events (re-exports `nexaccess-atspi-connection`).
- `p2p`: talk to applications directly where they offer it, instead of over the bus.
- `proxies`: enable re-export of the `nexaccess-atspi-proxies` crate (as `proxy`); this allows you to directly communicate with DBus.
- `wrappers`: the event wrapper enums of `nexaccess-atspi-common`.
- `tokio`: run zbus connections on the `tokio` runtime.
- `tracing`: spans and messages of the connection for the `tracing` crate.

## D-Bus type validation

Sender and recipient need to agree on the shape of the data type for fruitful communication.
[zbus-lockstep](https://github.com/luukvanderduim/zbus-lockstep/) is used to match types against those defined in the AT-SPI2 protocol descriptions.

## License

Licensed as [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0.html) or [MIT](https://mit-license.org/), like upstream `atspi`.
