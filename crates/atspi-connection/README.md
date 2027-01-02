# nexaccess-atspi-connection

> **Independent fork.** `nexaccess-atspi-connection` is `atspi-connection 0.14.0` ported to zbus 6, maintained in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

Connects to the accessibility bus, for screen readers and other assistive technologies: receive
events, send them, and, with the `p2p` feature, talk to applications directly instead of over the
bus. It is the `connection` module of
[`nexaccess-atspi`](https://crates.io/crates/nexaccess-atspi), whose
[README](https://github.com/thirawat27/nexaccess/blob/main/crates/atspi/README.md) is the guide to
all of it. Use that package unless you want only this part.

## What is in it

| To do this                                        | Use                                                            |
|---------------------------------------------------|----------------------------------------------------------------|
| Turn accessibility on for the session, or look    | `set_session_accessibility`, `read_session_accessibility`      |
| Connect                                           | `AccessibilityConnection::new`, or `from_address` for a bus whose address you have |
| Say which events you want                         | `register_event::<T>()`, `deregister_event::<T>()`             |
| Read them                                         | `event_stream`                                                 |
| Send one                                          | `send_event`                                                   |
| Start from the top of the tree                    | `root_accessible_on_registry`                                  |
| Find applications by name                         | `find_by_name`, `find_by_name_with`                            |
| Ask an application directly                       | the trait `P2P`                                                |
| Use the zbus connection                           | `connection`                                                   |

```rust,no_run
use futures_lite::{pin, StreamExt};
use nexaccess_atspi_connection::{
    common::events::object::TextCaretMovedEvent, set_session_accessibility,
    AccessibilityConnection,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    zbus::block_on(async {
        set_session_accessibility(true).await?;
        let a11y = AccessibilityConnection::new().await?;
        a11y.register_event::<TextCaretMovedEvent>().await?;
        let events = a11y.event_stream();
        pin!(events);
        while let Some(event) = events.next().await {
            match event {
                Ok(event) => println!("{event:?}"),
                Err(error) => eprintln!("{error}"),
            }
        }
        Ok(())
    })
}
```

## Good to know

- `register_event` does two things: it asks the registry to tell applications that the event is
  wanted (`add_registry_event`), and the bus to send it here (`add_match_rule`). Both are needed.
- A clone of the connection is the same connection. What one has registered, the other hears.
- If the registry ends and starts again, it is told again what you have registered for. That needs
  `p2p` or `wrappers`. If the bus ends, make a new connection.
- Unread events wait, up to 64 MiB of them. Then the oldest are dropped, and the stream goes on.
- An event that cannot be read is an `Err` in the stream, and the stream goes on after it. Signals
  that are not events are left out, such as `Ready`, which applications with at-spi2-atk send when
  they start.

## Feature flags

- `p2p` (default): direct connections to the applications that offer one.
- `wrappers` (default): receive events as one `Event` enum, through `event_stream`.
- `tokio`: run on Tokio where the connection is made inside a Tokio runtime.
- `tracing`: spans and messages for the `tracing` crate.
