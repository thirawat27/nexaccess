# nexaccess-atspi-common

> **Independent fork.** `nexaccess-atspi-common` is `atspi-common 0.13.0` ported to zbus 6, maintained in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

Common data structures for the `nexaccess-atspi` crate.
This crate is meant to only contain the absolute lowest common denominator for libraries to talk to each other about AT-SPI information;
therefore, it attempts to be able to compile on basically any architecture (including WASM).

It is re-exported by [`nexaccess-atspi`](https://crates.io/crates/nexaccess-atspi), whose
[README](https://github.com/thirawat27/nexaccess/blob/main/crates/atspi/README.md) is the guide to
all of it. Use that package unless you want only the types.

## What is in it

| Type                                | What it is                                                                   |
|-------------------------------------|------------------------------------------------------------------------------|
| `ObjectRef`, `ObjectRefOwned`       | An object: the name of its application on the bus, and its path              |
| `Role`, `RoleSet`                   | What an object is, such as a button or a heading                             |
| `State`, `StateSet`                 | How it is, such as focused, checked or visible                               |
| `Interface`, `InterfaceSet`         | What it can be asked about, such as its text or its table                    |
| `RelationType`                      | How it belongs to another one, such as its label                             |
| `ObjectMatchRule`, `MatchType`      | What to search for                                                           |
| `CacheItem`                         | All of an object in one answer                                               |
| `events`                            | What applications tell                                                       |
| `AtspiError`                        | The error of all these packages; its `source` is the error behind it         |

## Events

Each event is a type. The events of one interface also have an enum, and `Event` is an enum of these
enums. Register for a type or for the enum of an interface:

| Enum                  | Module             | Events                                                                       |
|-----------------------|--------------------|------------------------------------------------------------------------------|
| `ObjectEvents`        | `events::object`   | states (also the focus), names and other properties, children, selections, texts, carets, tables, announcements |
| `WindowEvents`        | `events::window`   | windows that are created, closed, activated, moved or resized                |
| `DocumentEvents`      | `events::document` | documents that are loaded or changed, and their pages                        |
| `TerminalEvents`      | `events::terminal` | lines and sizes of terminals                                                 |
| `MouseEvents`         | `events::mouse`    | the pointer and its buttons                                                  |
| `KeyboardEvents`      | `events::keyboard` | modifier keys                                                                |
| `FocusEvents`         | `events::focus`    | deprecated: use `StateChangedEvent` with `State::Focused`                    |
| `CacheEvents`         | `events::cache`    | objects that come and go                                                     |
| `EventListenerEvents` | `events::registry` | assistive technologies that want an event or no longer do                    |

Every event says where it comes from, through the trait `EventProperties`, and turns into `Event` and
back:

```rust
use nexaccess_atspi_common::{
    events::{object::StateChangedEvent, Event},
    EventProperties, ObjectRef, State,
};

// From the bus, `item` is the object that has changed.
let item = ObjectRef::from_static_str_unchecked(":1.7", "/org/a11y/atspi/accessible/1").into();
let change = StateChangedEvent { item, state: State::Focused, enabled: true };
let event = Event::from(change.clone());
println!("{:?} at {}", event.sender(), event.path());
assert_eq!(StateChangedEvent::try_from(event).unwrap(), change);
```

## Roles, states and searches

```rust
use nexaccess_atspi_common::{MatchType, ObjectMatchRule, Role, State, StateSet};

let states = StateSet::new(State::Focusable | State::Visible);
assert!(states.contains(State::Visible));

// Links and buttons that can have the focus.
let rule = ObjectMatchRule::builder()
    .roles(&[Role::Link, Role::Button], MatchType::Any)
    .states(states, MatchType::All)
    .build();
assert_eq!(rule.roles.len(), 2);
```

A role, state or interface that this version does not know does not make the rest unreadable: an
unknown role is `Role::Invalid`, and unknown states and interfaces are left out. In an
`ObjectMatchRule` they are an error, because the search would find something else.

## Feature flags

- `default`: `zbus`, `wrappers`
- `zbus`: reading events from a `zbus::Message`, and writing them into one.
- `wrappers`: the enums of events.
