# nexaccess-macos

The macOS accessibility adapter for [AccessKit](https://accesskit.dev/) programs, with more of
NSAccessibility than the original, so that VoiceOver can do more with them.

nexaccess-macos is a fork of `accesskit_macos` 0.27.3 and the macOS sibling of
[nexaccess](https://github.com/thirawat27/nexaccess) (Linux). It is not affiliated with or endorsed
by the AccessKit project; bugs in nexaccess-macos belong in this repository, not upstream.

> **Status: 0.1.0, not released yet.** The code builds and passes clippy for
> `aarch64-apple-darwin`, but it was written on Windows: the integration tests and VoiceOver have
> not been run yet. See [CONTRIBUTING.md](CONTRIBUTING.md#first-session-on-a-mac).

## What it adds

Compared with `accesskit_macos` 0.27.3, with the same Rust API:

| For VoiceOver                         | `accesskit_macos` 0.27.3      | nexaccess-macos                                                     |
|---------------------------------------|-------------------------------|---------------------------------------------------------------------|
| Tables (`Table`, `Grid`, `TreeGrid`)  | rows of selectable lists only | rows, columns, row and column count, cell at a column and row, cell spans, row and column headers |
| Row position                          | no                            | `accessibilityIndex`                                                |
| Expand and collapse                   | no                            | `isAccessibilityExpanded`, setting it sends `Expand` / `Collapse`   |
| Tree items                            | first level only, no disclosure | every visible row, disclosed state and level, disclosed rows both ways |
| Custom actions                        | no                            | in the VoiceOver actions menu (VO-Command-Space), sent as `CustomAction` |
| Label relation                        | no                            | `accessibilityTitleUIElement` from `labelled_by`                    |
| Invalid input                         | no                            | `AXInvalid` (`true`, `grammar`, `spelling`)                         |
| Heading level                         | no                            | the level is the heading's value, as in Safari and Chrome           |
| Rotor (VO-U)                          | no                            | headings, links, landmarks and form controls of the window          |

Where a program leaves out `row_index`, `column_index`, spans or counts, they are worked out from
the tree (see [`table.rs`](crates/macos/src/table.rs)).

## Packages

| Package                    | Fork of                  |
|----------------------------|--------------------------|
| `nexaccess-macos`          | `accesskit_macos` 0.27.3 |
| `accesskit_macos` (shim)   | new, not published       |

## Using it

### Directly

```toml
[target.'cfg(target_os = "macos")'.dependencies]
nexaccess-macos = "0.1"
```

and use `nexaccess_macos::Adapter` (or `SubclassingAdapter`) where you would use
`accesskit_macos::Adapter`.

### Under `accesskit_winit`, `egui`/`eframe` (anything that depends on `accesskit_macos`)

You don't change your code. Add these lines to the `Cargo.toml` of your workspace root:

```toml
[patch.crates-io]
accesskit_macos = { git = "https://github.com/thirawat27/nexaccess-macos", tag = "v0.1.0" }
```

Cargo then builds a forwarding shim, [`shim/accesskit_macos`](shim/accesskit_macos), wherever
`accesskit_macos` 0.27 was asked for. The shim is called `accesskit_macos`, has version 0.27.3 and
re-exports `nexaccess-macos`. It is empty on every other system, so the same patch is safe in a
cross-platform program, and it can sit next to the `accesskit_unix` patch of nexaccess. It is not
published to crates.io, because the name belongs to AccessKit.

Check that the patch is used:

```sh
cargo tree -i nexaccess-macos --target aarch64-apple-darwin
```

## Platform support

macOS only, like upstream. The workspace builds on any host; on other systems it type-checks with
`--target aarch64-apple-darwin`. CI tests it on macOS.

## Licence

MIT OR Apache-2.0, as AccessKit, with parts derived from Chromium under a BSD-3-Clause licence.
Every file keeps its original copyright header. See [NOTICE.md](NOTICE.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).
