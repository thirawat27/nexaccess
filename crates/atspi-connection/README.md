# nexaccess-atspi-connection

> **Independent fork.** `nexaccess-atspi-connection` is `atspi-connection 0.14.0` ported to zbus 6, maintained in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

Connects to the accessibility bus, for screen readers and other assistive technologies: receive
events, send them, and, with the `p2p` feature, talk to applications directly instead of over the
bus. It is the `connection` module of
[`nexaccess-atspi`](https://crates.io/crates/nexaccess-atspi).

## Feature flags

- `p2p` (default): direct connections to the applications that offer one.
- `wrappers` (default): receive events as one `Event` enum, through `event_stream`.
- `tokio`: run on Tokio where the connection is made inside a Tokio runtime.
- `tracing`: spans and messages for the `tracing` crate.
