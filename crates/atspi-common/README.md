# nexaccess-atspi-common

> **Community-maintained fork.** `nexaccess-atspi-common` is `atspi-common 0.13.0` ported to zbus 6, maintained in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

Common data structures for the `nexaccess-atspi` crate.
This crate is meant to only contain the absolute lowest common denominator for libraries to talk to each other about AT-SPI information;
therefore, it attempts to be able to compile on basically any architecture (including WASM).

Please use the internal documentation to learn how to use these data structures.

## Feature Flags

- `default`: `zbus`, `wrappers`
- `zbus`: include support for serializing/deserializing from `zbus::Message`s over DBus.
- `wrappers`: container enum types that group events by AT-SPI interface, as well as `Event` wrapper that contains any possible event.
