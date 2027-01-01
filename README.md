# nexaccess

Accessibility adapters for [AccessKit](https://accesskit.dev/) programs (egui, winit, Bevy and the
others), with more than the originals:

- **Linux**: `nexaccess-unix`, with more of AT-SPI than `accesskit_unix`, on
  [zbus](https://crates.io/crates/zbus) 6, for Orca.
- **macOS**: `nexaccess-macos`, with more of NSAccessibility than `accesskit_macos`, for VoiceOver,
  Voice Control, Zoom and the other assistive technologies of macOS. See [macOS](#macos).

Both have the Rust API of the AccessKit adapter they replace, so a program that uses
`accesskit_winit` or eframe gets them with a `[patch.crates-io]` and no change to its code. A program
that uses winit itself can take `nexaccess-winit` instead, which has both. See
[With winit](#with-winit).

nexaccess started as a fork of `accesskit_unix` and `atspi` and is now a project of its own, with
its own features and releases. It is here to stay, also when the upstream crates move to zbus 6.
It is not affiliated with or endorsed by the AccessKit project or the Odilia project (atspi); bugs
in nexaccess belong in this repository, not upstream.

## What it adds on Linux

Compared with `accesskit_unix` 0.24.2, with the same Rust API:

| For a screen reader            | `accesskit_unix` 0.24.2 | nexaccess                                                         |
|--------------------------------|-------------------------|-------------------------------------------------------------------|
| Tables (`Table`, `TableCell`)  | no                      | rows, columns, spans, headers, caption, row and column selection  |
| Searches (`Collection`)        | no                      | "next heading" and the like in one call                           |
| Relations                      | `ControllerFor`         | labels, descriptions, details, errors, flow, groups, both ways    |
| Actions                        | `click`                 | also expand, collapse, increment, scroll, menus, custom actions   |
| States                         | no expanded, invalid... | expanded, collapsed, invalid, has popup, visited, default...      |
| Attributes                     | position, placeholder...| also level, landmark type, table position, sort, live region...   |
| Language, access keys          | no                      | yes                                                               |
| Links in text (`Hypertext`)    | no                      | yes                                                               |
| Reading by sentence            | no                      | yes                                                               |
| Select all, clear selection    | no                      | yes, where the items can be clicked                               |
| Editing text                   | replace all             | also insert, delete, and copy, cut and paste with your clipboard  |
| Closed windows                 | stay on the bus         | are taken off it                                                  |
| Adding to a list of 20 000     | about 150 ms            | about 9 ms                                                        |

The times are from `cargo run --release -p nexaccess-atspi-adapter --example bench_updates` on one
machine, before and after the change; yours will differ.

For assistive technologies, the `nexaccess-atspi*` packages have everything `atspi` 0.30 has:
events, proxies and direct (peer-to-peer) connections, on zbus 6. They can also search
applications that cannot search themselves; see the
[README of `nexaccess-atspi`](crates/atspi/README.md), also for how to move from `atspi`.

## Why it started

zbus 6 merged `zvariant`, `zvariant_derive` and `zbus_names` into `zbus`, and the standalone
crates are no longer maintained (RUSTSEC-2026-0370, RUSTSEC-2026-0371, RUSTSEC-2026-0372).
`accesskit_unix` 0.24 and `atspi` 0.29 still depend on zbus 5 and those crates, so every program
that uses `accesskit_winit` on Linux pulls them in. nexaccess began as the same code on zbus 6.

## Packages

| Package                   | Fork of                         |
|---------------------------|---------------------------------|
| `nexaccess-unix`          | `accesskit_unix` 0.24.2         |
| `nexaccess-atspi-adapter` | `accesskit_atspi_common` 0.21.2 |
| `nexaccess-atspi`         | `atspi` 0.29.0                  |
| `nexaccess-atspi-common`  | `atspi-common` 0.13.0           |
| `nexaccess-atspi-connection` | `atspi-connection` 0.14.0    |
| `nexaccess-atspi-proxies` | `atspi-proxies` 0.13.0          |
| `nexaccess-macos`         | `accesskit_macos` 0.27.3        |
| `nexaccess-winit`         | `accesskit_winit` 0.34.3        |

`nexaccess-unix` has the public API and features of `accesskit_unix` 0.24.2, plus
[`set_clipboard`](crates/unix/README.md#copy-cut-and-paste): `async-io`
(default) for programs without an async runtime or with one other than Tokio, and `tokio`.
[NOTICE.md](NOTICE.md) lists every change from upstream.

## Using it

### Directly

```toml
[target.'cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))'.dependencies]
nexaccess-unix = "0.3"
```

and use `nexaccess_unix::Adapter` where you would use `accesskit_unix::Adapter`.

### With winit

`nexaccess-winit` has the API and features of `accesskit_winit` 0.34.3, and uses `nexaccess-unix` on
Linux and the BSDs and `nexaccess-macos` on macOS. It needs no patch:

```toml
[dependencies]
nexaccess-winit = "0.1"
```

and `use nexaccess_winit::Adapter` where you would use `accesskit_winit::Adapter`. On the other
systems it has the adapters of AccessKit. See its [README](crates/winit/README.md).

### Under `accesskit_winit`, `egui`/`eframe` (anything that depends on `accesskit_unix`)

You don't change your code. Add these lines to the `Cargo.toml` of your workspace root:

```toml
[patch.crates-io]
accesskit_unix = { git = "https://github.com/thirawat27/nexaccess", tag = "nexaccess-unix-v0.3.15" }
```

Cargo then builds a forwarding shim, [`shim/accesskit_unix`](shim/accesskit_unix), wherever
`accesskit_unix` 0.24 was asked for. The shim is called `accesskit_unix`, has version 0.24.2 and
the same features (`async-io`, `tokio`), and re-exports `nexaccess-unix`. It is empty on
Windows, macOS and Android, so the same patch is safe in a cross-platform program. It is not
published to crates.io, because the name belongs to AccessKit.

If you can't fetch from git when you build (vendored or offline builds), copy
`shim/accesskit_unix` into your repository, change its `nexaccess-unix` dependency from `path`
to `"0.3"`, and patch with `{ path = "third_party/accesskit_unix" }` instead.

Then check that the zbus 5 stack is gone:

```sh
cargo tree -i zvariant      # error: package ID specification `zvariant` did not match any packages
cargo tree -i zbus_names    # same
```

CI runs these steps on a fresh program that uses `accesskit_winit`, on every change.

### On Linux and macOS at once

Patch each from its own tag; each shim is empty on the other systems:

```toml
[patch.crates-io]
accesskit_unix = { git = "https://github.com/thirawat27/nexaccess", tag = "nexaccess-unix-v0.3.15" }
accesskit_macos = { git = "https://github.com/thirawat27/nexaccess", tag = "nexaccess-macos-v0.5.4" }
```

## macOS

`nexaccess-macos` is a fork of `accesskit_macos` 0.27.3 with the same Rust API. Use
`nexaccess_macos::Adapter` (or `SubclassingAdapter`) where you would use the `accesskit_macos`
ones, or patch it in under `accesskit_winit` and eframe:

```toml
[patch.crates-io]
accesskit_macos = { git = "https://github.com/thirawat27/nexaccess", tag = "nexaccess-macos-v0.5.4" }
```

Cargo then builds the forwarding shim [`shim/accesskit_macos`](shim/accesskit_macos) (version
0.27.3, re-exports `nexaccess-macos`) wherever `accesskit_macos` 0.27 was asked for. Check it with
`cargo tree -i nexaccess-macos --target aarch64-apple-darwin`. Directly:

```toml
[target.'cfg(target_os = "macos")'.dependencies]
nexaccess-macos = "0.5"
```

### What it adds on macOS

| For VoiceOver                         | `accesskit_macos` 0.27.3      | nexaccess-macos                                                     |
|---------------------------------------|-------------------------------|---------------------------------------------------------------------|
| Tables (`Table`, `Grid`, `TreeGrid`)  | rows of selectable lists only | rows, columns, row and column count, cell at a column and row, cell spans, row and column headers |
| Row position                          | no                            | `accessibilityIndex`                                                |
| Expand and collapse                   | no                            | `isAccessibilityExpanded`, setting it sends `Expand` / `Collapse`, notifications when it changes |
| Tree items                            | first level only, no disclosure | every visible row, disclosed state and level, disclosed rows both ways |
| Custom actions                        | no                            | in the VoiceOver actions menu (VO-Command-Space), sent as `CustomAction` |
| Label relation                        | no                            | `accessibilityTitleUIElement` from `labelled_by`                    |
| Invalid input                         | answered, not listed          | `AXInvalid` (`true`, `grammar`, `spelling`), listed                 |
| Headings                              | VoiceOver says "Heading"      | "heading level 2" (`AXHeading` role, level as value)                |
| Landmarks                             | VoiceOver says "group"        | "navigation", "main", "search" and the others                       |
| Rotor (VO-U)                          | no                            | headings, links, landmarks and form controls of the window          |
| Web content (`RootWebArea`)           | no searches                   | `AXUIElementsForSearchPredicate`, with which VoiceOver finds the next heading, link, table and so on |
| Language                              | of text only                  | `AXLanguage` of every element, by which VoiceOver chooses the voice |
| Disabled controls without `Click`     | "no action available"         | a press that is listed and refused, as `NSButton` has, for "dimmed" |
| Native views in the view              | hidden                        | next to the AccessKit elements, with `SubclassingAdapter`           |
| Added elements                        | not told                      | one `AXLayoutChanged` for each update                               |

Where a program leaves out `row_index`, `column_index`, spans or counts, they are worked out from
the tree (see [`table.rs`](crates/macos/src/table.rs)). [crates/macos/NOTICE.md](crates/macos/NOTICE.md)
lists every change from upstream.

The same information serves the other assistive technologies of macOS: **Voice Control** ("Click
Details", "Show numbers") needs a name, a frame and `AXPress` for every control; **Zoom** and
**Hover Text** need frames and hit testing; **scripts and UI tests** (AppleScript, Hammerspoon,
Swift through the AX API) find and press controls by name.
[`examples/ax-check`](examples/ax-check/ax-check.swift) checks a running program for all of these
(`swiftc -O examples/ax-check/ax-check.swift -o target/ax-check && target/ax-check <pid>`; the
program running it needs the Accessibility permission). [`examples/voiceover-demo`](examples/voiceover-demo)
is a winit program with one of everything, to try with VoiceOver.

### Known issues on macOS

Checked with VoiceOver on macOS 26:

- An invalid text field is not announced as "invalid data". `AXInvalid` is there and listed, but
  VoiceOver reads it only in web content, where Safari gives it through text markers.
- Pressing an expandable button does not announce the new state at once; VoiceOver says
  "expanded" or "collapsed" when it comes back to the button.
- VoiceOver does not say the number of rows and columns of a table, nor that a cell spans two
  columns, although the attributes are there.
- A polite announcement of a live region is dropped if VoiceOver is speaking. macOS has no priority
  that waits; `Live::Assertive` interrupts instead (from upstream,
  [AccessKit#852](https://github.com/AccessKit/accesskit/issues/852)).
- The selected state of ListBox items is not reported (from upstream,
  [AccessKit#520](https://github.com/AccessKit/accesskit/issues/520)).

## Platform support

`nexaccess-unix` talks to AT-SPI over D-Bus, so it only does something on Linux and the BSDs;
`nexaccess-macos` only on macOS, and it is empty elsewhere. The workspace builds on any target;
CI tests it on Linux and on macOS.

## Licence

The code keeps the licences of the code it was forked from; every file keeps its original
copyright header.

- `nexaccess-unix` and `nexaccess-atspi-adapter`: MIT OR Apache-2.0 (AccessKit), with parts of
  `nexaccess-atspi-adapter` derived from Chromium under a BSD-3-Clause licence
  ([`LICENSE.chromium`](crates/atspi-adapter/LICENSE.chromium)).
- `nexaccess-macos`: MIT OR Apache-2.0 (AccessKit), with parts of `node.rs` derived from Chromium
  under a BSD-3-Clause licence ([`LICENSE.chromium`](crates/macos/LICENSE.chromium)).
- `nexaccess-winit`: Apache-2.0 (AccessKit; `accesskit_winit` is not under the MIT licence).
- `nexaccess-atspi`, `nexaccess-atspi-common`, `nexaccess-atspi-connection`,
  `nexaccess-atspi-proxies`: Apache-2.0 OR MIT
  (atspi).

See [NOTICE.md](NOTICE.md) for the details and where each licence file is.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).
