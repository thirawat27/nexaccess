# nexaccess-atspi

> **Independent fork.** `nexaccess-atspi` is `atspi 0.29.0` ported to zbus 6, maintained in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

For screen readers, test tools and other programs that read applications on Linux and the BSDs: a
higher level, asynchronous, pure Rust [AT-SPI2](https://www.freedesktop.org/wiki/Accessibility/AT-SPI2/) protocol implementation using
[zbus](https://crates.io/crates/zbus) 6.

The upstream `atspi` crate is part of the [Odilia screen reader project](https://odilia.app).

## Contents

- [Getting started](#getting-started)
- [Events](#events)
- [Reading an object](#reading-an-object)
- [Searching](#searching)
- [Direct connections](#direct-connections)
- [Async runtimes](#async-runtimes)
- [Coming from `atspi`](#coming-from-atspi)
- [What it adds to `atspi`](#what-it-adds-to-atspi)
- [Feature flags](#feature-flags)
- [If something goes wrong](#if-something-goes-wrong)

## Getting started

```toml
[dependencies]
nexaccess-atspi = "0.5"
futures-lite = "2"
zbus = "6"
```

Every application has a tree of accessible objects on the accessibility bus. An object is known by
an `ObjectRef`, which is the name of the application on the bus and a path in it. A *proxy* asks it
questions, one type of proxy for each interface an object can have: `AccessibleProxy` for what all
have, `TextProxy` for texts, `TableProxy` for tables and so on.

This prints the applications that are there, and their windows:

```rust,no_run
use nexaccess_atspi::{
    proxy::{accessible::AccessibleProxy, uncached},
    AccessibilityConnection,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    zbus::block_on(async {
        let a11y = AccessibilityConnection::new().await?;
        let desktop = a11y.root_accessible_on_registry().await?;
        for application in desktop.get_children().await? {
            let application: AccessibleProxy =
                uncached::object(a11y.connection(), &application).await?;
            // An application can go away at any time.
            let Ok(name) = application.name().await else { continue };
            println!("{name}");
            for window in application.get_children().await.unwrap_or_default() {
                // Some applications have empty places in the list.
                if window.is_null() {
                    continue;
                }
                let window: AccessibleProxy = uncached::object(a11y.connection(), &window).await?;
                println!("  {}", window.name().await.unwrap_or_default());
            }
        }
        Ok(())
    })
}
```

Three programs to try are in
[`examples`](https://github.com/thirawat27/nexaccess/tree/main/crates/atspi/examples), and run from a
checkout of the repository:

```sh
cargo run -p nexaccess-atspi --example focus                 # what gets the focus
cargo run -p nexaccess-atspi --example tree -- Firefox       # all objects of an application
cargo run -p nexaccess-atspi --example headings -- Firefox   # its headings
```

## Events

Applications tell what changes, if somebody has asked for it. So there are three steps: turn
accessibility on, register for the events you want, and read them.

```rust,no_run
use futures_lite::{pin, StreamExt};
use nexaccess_atspi::{
    connection::set_session_accessibility,
    events::{object::StateChangedEvent, Event},
    AccessibilityConnection, ObjectEvents, State,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    zbus::block_on(async {
        // Many applications have no objects until this is on. It is for the whole session.
        set_session_accessibility(true).await?;
        let a11y = AccessibilityConnection::new().await?;
        a11y.register_event::<StateChangedEvent>().await?;

        let events = a11y.event_stream();
        pin!(events);
        while let Some(event) = events.next().await {
            match event {
                Ok(Event::Object(ObjectEvents::StateChanged(change)))
                    if change.state == State::Focused && change.enabled =>
                {
                    println!("{:?}", change.item);
                }
                Ok(_) => {}
                // One event that cannot be read is no reason to stop.
                Err(error) => eprintln!("{error}"),
            }
        }
        Ok(())
    })
}
```

- Register for one event, such as `StateChangedEvent`, or for all of an interface, such as
  `ObjectEvents`. Ask for what you need only: every event costs the application and you time. The
  [README of `nexaccess-atspi-common`](https://github.com/thirawat27/nexaccess/blob/main/crates/atspi-common/README.md#events)
  lists them.
- `deregister_event` ends it.
- `while let Some(Ok(event)) = ...` ends at the first event that cannot be read. Match on the
  `Result` as above to go on.
- You may ask an object something between two events. The events that come meanwhile wait, up to
  64 MiB of them; after that the oldest are dropped.
- If the registry of the accessibility bus ends and another one is started, your events are
  registered with it again. If the bus itself ends, the connection is gone: make a new one.

## Reading an object

`uncached::object` makes a proxy of any type from an `ObjectRef`. Prefer it to the `new` and
`builder` of the proxies: those cache properties, which many applications do not support, so that an
answer can fail or be an old one.

To find out which interfaces an object has, ask for its `proxies`:

```rust,no_run
use nexaccess_atspi::{
    proxy::{accessible::AccessibleProxy, proxy_ext::ProxyExt, uncached},
    AccessibilityConnection, Interface, ObjectRefOwned, State,
};

async fn describe(
    a11y: &AccessibilityConnection,
    object: &ObjectRefOwned,
) -> Result<(), Box<dyn std::error::Error>> {
    let object: AccessibleProxy = uncached::object(a11y.connection(), object).await?;
    println!("{} {:?}", object.get_role().await?, object.name().await?);
    if object.get_state().await?.contains(State::Focused) {
        println!("has the focus");
    }

    let proxies = object.proxies().await?;
    if proxies.interfaces().contains(Interface::Text) {
        let text = proxies.text().await?;
        let length = text.character_count().await?;
        println!("says {:?}", text.get_text(0, length).await?);
    }
    Ok(())
}
```

`proxies.text()` and the others give `AtspiError::InterfaceNotAvailable` if the object does not have
the interface.

## Searching

`Search` finds objects by role, state, attributes and interfaces, with one call where the application
can search itself, and by going through its objects where it cannot:

```rust,no_run
use nexaccess_atspi::{
    proxy::{accessible::AccessibleProxy, search::Search},
    MatchType, ObjectMatchRule, ObjectRefOwned, Role,
};

async fn next_heading(
    document: &AccessibleProxy<'_>,
    current: &ObjectRefOwned,
) -> Result<Option<ObjectRefOwned>, Box<dyn std::error::Error>> {
    let headings = ObjectMatchRule::builder().roles(&[Role::Heading], MatchType::Any).build();
    let found = Search::new(headings).limit(1).after(document, current).await?;
    Ok(found.into_iter().next())
}
```

`all` finds everything below an object, `after` what comes after another one in reading order, and
`before` what comes before it, nearest first. Give a `limit` where one result will do.

`find_by_name` on the connection finds applications by their name.

## Direct connections

Some applications can be asked without the bus in between, which is faster.
With the feature `p2p`, which is on by default, `AccessibilityConnection` connects to those that offer
it. The methods of the trait `P2P` use that connection where there is one, and the bus otherwise:

```rust,no_run
use nexaccess_atspi::{connection::P2P, AccessibilityConnection, ObjectRefOwned};

async fn name(
    a11y: &AccessibilityConnection,
    object: &ObjectRefOwned,
) -> Result<String, Box<dyn std::error::Error>> {
    Ok(a11y.object_as_accessible(object).await?.name().await?)
}
```

## Async runtimes

Without the feature `tokio`, the connection runs on a runtime of zbus, whatever your program uses. With it, a
connection that is made inside a Tokio runtime runs on that one, and ends with it.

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
- A program goes on hearing events when the registry of the accessibility bus is started again.

## Feature flags

- `default`: `connection`, `p2p`, `proxies`, `wrappers`.
- `connection`: `AccessibilityConnection`, to receive and send events (re-exports `nexaccess-atspi-connection`).
- `p2p`: talk to applications directly where they offer it, instead of over the bus.
- `proxies`: the `nexaccess-atspi-proxies` crate (as `proxy`), to ask objects.
- `wrappers`: the event wrapper enums of `nexaccess-atspi-common`, and `event_stream`.
- `tokio`: run zbus connections on the `tokio` runtime.
- `tracing`: spans and messages of the connection for the `tracing` crate.

## If something goes wrong

- **`AccessibilityConnection::new` fails**: there is no session bus, or `at-spi2-core` is not
  installed. In a console or a container, run the program under `dbus-run-session`.
- **No applications, or applications without objects**: accessibility is off. Call
  `set_session_accessibility(true)`, and start the applications again that only look at it when they
  start.
- **No events**: `add_match_rule` alone is not enough, as applications send only what is registered.
  `register_event` does both.
- **A property never changes**: the proxy caches it. Make it with `uncached::object`.
- **Errors for objects that were there a moment ago**: that is normal. Objects go away while you
  read them; leave those out and go on.

## Design

* Fully safe, with `#[deny(unsafe_code)]`
* Linted with `#[deny(clippy:all, clippy::pedantic, clippy::cargo)]`

This crate makes use of the asynchronous API of the [zbus crate](https://crates.io/crates/zbus) for
[dbus communication](https://www.freedesktop.org/wiki/Software/dbus/). Sender and recipient need to
agree on the shape of the data, so [zbus-lockstep](https://github.com/luukvanderduim/zbus-lockstep/)
matches the types against those in the descriptions of the AT-SPI2 protocol.

## License

Licensed as [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0.html) or [MIT](https://mit-license.org/), like upstream `atspi`.
