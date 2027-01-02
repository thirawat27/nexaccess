# nexaccess-atspi-adapter

> **Independent fork.** `nexaccess-atspi-adapter` started as `accesskit_atspi_common 0.21.2`. It runs on zbus 6, has more
> of AT-SPI (tables, searches, relations, actions), and is maintained on its own in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

This crate contains common logic for translating between AccessKit and AT-SPI. Programs don't need it:
they use [`nexaccess-unix`](https://crates.io/crates/nexaccess-unix), which builds on it and puts the
result on D-Bus. It is for bindings to other languages, and for tests that want to look at what a
screen reader will see without a bus.

## What is in it

| Type                            | What it does                                                                       |
|---------------------------------|------------------------------------------------------------------------------------|
| `Adapter`                       | holds the tree of a window, takes updates of it, and works out what changed        |
| `AdapterCallback`               | yours: is told which interfaces an object has now or no longer has, and the events to send |
| `AppContext`                    | what the windows of an application have in common: its name, toolkit and adapters  |
| `PlatformNode`, `PlatformRoot`  | answer the questions about an object and about the application                     |
| `Event`                         | what to tell assistive technologies                                                |
| `ActionHandlerNoMut`            | yours, or your `accesskit::ActionHandler` in an `ActionHandlerWrapper`: does what they ask for |

An answer is an `Error::Defunct` if the object is gone meanwhile.

## Feature flags

- `simplified-api`: the module `simplified`, which is closer to the API of libatspi.

## Measuring

The programs `bench_collection`, `bench_queries`, `bench_text` and `bench_updates` in `examples` measure
searches, questions, texts and updates of large trees:

```sh
cargo run --release -p nexaccess-atspi-adapter --example bench_updates
```

Parts of it are derived from Chromium's accessibility abstraction (see `LICENSE.chromium`).
