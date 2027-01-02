# nexaccess-atspi-proxies

> **Independent fork.** `nexaccess-atspi-proxies` is `atspi-proxies 0.13.0` ported to zbus 6, maintained in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

Asks the accessible objects of applications, one type of proxy for each interface of AT-SPI. It is the
`proxy` module of [`nexaccess-atspi`](https://crates.io/crates/nexaccess-atspi), whose
[README](https://github.com/thirawat27/nexaccess/blob/main/crates/atspi/README.md) is the guide to
all of it. Use that package unless you want only this part.

## The interfaces of an object

| Module          | For                                                                   |
|-----------------|-----------------------------------------------------------------------|
| `accessible`    | every object: name, role, states, parent, children, attributes        |
| `action`        | what can be done with it, such as a click                             |
| `application`   | the root of an application: its toolkit and version                   |
| `collection`    | searches the application does itself                                   |
| `component`     | its place on the screen, scrolling to it, taking the focus            |
| `document`      | the attributes, language and pages of a document                      |
| `editable_text` | changing a text                                                       |
| `hyperlink`, `hypertext` | links, and the links in a text                               |
| `image`         | the description, size and place of a picture                          |
| `selection`     | the selected children                                                 |
| `table`, `table_cell` | tables and their cells                                          |
| `text`          | characters, words, lines, caret, selections, attributes               |
| `value`         | a number, such as that of a slider                                    |

## The rest

| Module                    | For                                                                    |
|---------------------------|------------------------------------------------------------------------|
| `uncached`                | making proxies that do not cache properties; use this one              |
| `search`                  | finding objects in any application                                     |
| `proxy_ext`               | from an `AccessibleProxy` to the other interfaces of the object        |
| `cache`                   | all objects of an application in one call                              |
| `registry`                | applications by name, and who wants which events                       |
| `bus`                     | whether accessibility is on, and where its bus is                      |
| `device_event_controller`, `device_event_listener` | listening to keys, and pressing them          |
| `socket`                  | objects of one application inside those of another                     |

```rust,no_run
use nexaccess_atspi_proxies::{common::ObjectRefOwned, uncached, value::ValueProxy};

async fn turn_up(
    conn: &zbus::Connection,
    slider: &ObjectRefOwned,
) -> Result<(), Box<dyn std::error::Error>> {
    let value: ValueProxy = uncached::object(conn, slider).await?;
    let wanted = value.current_value().await? + value.minimum_increment().await?;
    value.set_current_value(wanted.min(value.maximum_value().await?)).await?;
    Ok(())
}
```

`TextProxy::new` and the like cache properties. Many applications do not support that, so a property
can fail to load or stay at its old value; proxies made with `uncached` always ask.

`examples/bench_search.rs` measures the searches.
