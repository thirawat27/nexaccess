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

## Coming from `atspi`

Change the package in `Cargo.toml`, and the code can go on saying `atspi`:

```toml
[dependencies]
atspi = { package = "nexaccess-atspi", version = "0.5" }
zbus = "6"
```

The same goes for the packages it is made of, if you name them in your code: `atspi-common`,
`atspi-connection` and `atspi-proxies` are `nexaccess-atspi-common` 0.4,
`nexaccess-atspi-connection` 0.4 and `nexaccess-atspi-proxies` 0.5.

CI builds the examples of `atspi` this way, without a change to them. Two things can need one:

- It is on zbus 6, where `zvariant` and `zbus_names` are part of `zbus`.
- The name of an `ObjectRef` can be a well-known one, so `name()` gives a `BusName`. Use
  `unique_name()` for the `UniqueName`.

The types are not those of `atspi`, so a library that takes an `atspi::ObjectRef` does not take one
from here.

## What it adds to `atspi`

- `proxy::search::Search` finds all headings, or the next or previous one, also in applications
  without the `Collection` interface.
- `proxy::uncached` makes proxies that do not cache properties. Many applications do not support
  the caching that zbus does by default.
- Objects that go by a well-known name, such as pages of WebKitGTK in Flatpak, can be read.
- `AtspiError` gives the error behind it as its `source`.

## Examples

In [`examples`](https://github.com/thirawat27/nexaccess/tree/main/crates/atspi/examples): `focus`
prints what gets the focus, `headings` lists the headings of an application, and `tree` prints its
objects.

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
