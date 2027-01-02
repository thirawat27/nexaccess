# nexaccess

Accessibility for [AccessKit](https://accesskit.dev/) programs (egui, winit, Bevy and the others),
with more than the original adapters, and a library for programs that read other programs, such as
screen readers:

- **Linux and the BSDs**: `nexaccess-unix`, with more of AT-SPI than `accesskit_unix`, on
  [zbus](https://crates.io/crates/zbus) 6, for Orca.
- **macOS**: `nexaccess-macos`, with more of NSAccessibility than `accesskit_macos`, for VoiceOver,
  Voice Control, Zoom and the other assistive technologies of macOS.
- **Windows**: `nexaccess-windows`, with more of UI Automation than `accesskit_windows`, for Narrator,
  NVDA, JAWS and the other assistive technologies of Windows.
- **Assistive technologies on Linux**: `nexaccess-atspi`, which listens to applications, reads them
  and searches in them, on zbus 6.

The adapters have the Rust API of the AccessKit ones they replace. A program that uses
`accesskit_winit` or eframe gets them with a `[patch.crates-io]` and no change to its code.

nexaccess started as a fork of `accesskit_unix` and `atspi` and is now a project of its own, with
its own features and releases. It is here to stay, also when the upstream crates move to zbus 6.
It is not affiliated with or endorsed by the AccessKit project or the Odilia project (atspi); bugs
in nexaccess belong in this repository, not upstream.

## Contents

- [Which package do I need?](#which-package-do-i-need)
- [Getting started](#getting-started): [egui and `accesskit_winit`](#under-accesskit_winit-eguieframe-anything-that-depends-on-accesskit_unix),
  [winit](#with-winit), [your own windows](#directly), [a screen reader](#for-assistive-technologies)
- [Does it work?](#does-it-work) and [If something goes wrong](#if-something-goes-wrong)
- [What it adds on Linux](#what-it-adds-on-linux)
- [macOS](#macos)
- [Windows](#windows)
- [How it fits together](#how-it-fits-together)
- [Requirements](#requirements)
- [Packages](#packages), [Why it started](#why-it-started), [Licence](#licence), [Contributing](#contributing)

## Which package do I need?

| Your program                                                       | What to do                                                                    |
|--------------------------------------------------------------------|-------------------------------------------------------------------------------|
| uses egui/eframe, or anything else that brings `accesskit_winit`   | [patch the adapters](#under-accesskit_winit-eguieframe-anything-that-depends-on-accesskit_unix); your code stays as it is |
| uses winit itself                                                  | [`nexaccess-winit`](#with-winit)                                              |
| makes its windows without winit                                    | [`nexaccess-unix`, `nexaccess-macos` and `nexaccess-windows`](#directly)      |
| reads other programs: a screen reader, a test tool                 | [`nexaccess-atspi`](#for-assistive-technologies)                              |

The other packages are parts of these, and come with them.

## Getting started

### Under `accesskit_winit`, `egui`/`eframe` (anything that depends on `accesskit_unix`)

You don't change your code. Add these lines to the `Cargo.toml` of your workspace root:

```toml
[patch.crates-io]
accesskit_unix = { git = "https://github.com/thirawat27/nexaccess", tag = "nexaccess-unix-v0.3.16" }
accesskit_macos = { git = "https://github.com/thirawat27/nexaccess", tag = "nexaccess-macos-v0.5.5" }
accesskit_windows = { git = "https://github.com/thirawat27/nexaccess", tag = "nexaccess-windows-v0.1.0" }
```

Take only the line you need if your program is for one system. Each adapter has its own tags,
because each has its own releases; all lines are safe in a program for all systems, as each patch
is empty on the others.

Cargo then builds a forwarding shim, [`shim/accesskit_unix`](shim/accesskit_unix),
[`shim/accesskit_macos`](shim/accesskit_macos) or [`shim/accesskit_windows`](shim/accesskit_windows),
wherever `accesskit_unix` 0.24, `accesskit_macos` 0.27 or `accesskit_windows` 0.35 was asked for. A shim has the name, version and features of the original and re-exports the
nexaccess package. It is not published to crates.io, because the name belongs to AccessKit.

Then check that it is used:

```sh
cargo tree -i nexaccess-unix --target x86_64-unknown-linux-gnu
cargo tree -i nexaccess-macos --target aarch64-apple-darwin
cargo tree -i nexaccess-windows --target x86_64-pc-windows-msvc
```

and, on Linux, that the zbus 5 stack is gone:

```sh
cargo tree -i zvariant      # error: package ID specification `zvariant` did not match any packages
cargo tree -i zbus_names    # same
```

CI does this with a fresh program that uses `accesskit_winit`, on every change.

**Offline and vendored builds.** If you can't fetch from git when you build, copy
`shim/accesskit_unix` into your repository, change its `nexaccess-unix` dependency from `path`
to `"0.3"`, and patch with `{ path = "third_party/accesskit_unix" }` instead. The same goes for
`shim/accesskit_macos`, whose dependency `nexaccess-macos` becomes `"0.5"`, and for
`shim/accesskit_windows`, whose dependency `nexaccess-windows` becomes `"0.1"`.

**To go back**, remove the lines and run `cargo update`.

### With winit

`nexaccess-winit` has the API and features of `accesskit_winit` 0.34.3, and uses `nexaccess-unix` on
Linux and the BSDs, `nexaccess-macos` on macOS and `nexaccess-windows` on Windows. It needs no patch:

```toml
[dependencies]
accesskit = "0.25"
nexaccess-winit = "0.1"
winit = "0.30"
```

and `use nexaccess_winit::Adapter` where you would use `accesskit_winit::Adapter`. On iOS and
Android it has the adapters of AccessKit. Its [README](crates/winit/README.md) has a whole program
to start from.

### Directly

For windows that don't come from winit, take the adapter of each system:

```toml
[target.'cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))'.dependencies]
nexaccess-unix = "0.3"

[target.'cfg(target_os = "macos")'.dependencies]
nexaccess-macos = "0.5"

[target.'cfg(target_os = "windows")'.dependencies]
nexaccess-windows = "0.1"
```

Use `nexaccess_unix::Adapter` where you would use `accesskit_unix::Adapter`, and the `Adapter` or
`SubclassingAdapter` of `nexaccess_macos` and `nexaccess_windows` where you would use those of
`accesskit_macos` and `accesskit_windows`. How to use them is in the READMEs of
[`nexaccess-unix`](crates/unix/README.md), [`nexaccess-macos`](crates/macos/README.md) and
[`nexaccess-windows`](crates/windows/README.md).

### For assistive technologies

```toml
[dependencies]
nexaccess-atspi = "0.5"
```

It has everything `atspi` 0.30 has: events, proxies and direct (peer-to-peer) connections. It can
also search applications that cannot search themselves, and goes on hearing events when the registry
of the accessibility bus is started again. Its [README](crates/atspi/README.md) explains events,
reading and searching with examples, and how to move from `atspi`.

## Does it work?

### On Linux

1. Install `at-spi2-core`, if your desktop has not done so, and start your program.
2. Turn accessibility on. Orca does it when it starts. Without Orca:

   ```sh
   dbus-send --session --print-reply --dest=org.a11y.Bus /org/a11y/bus org.freedesktop.DBus.Properties.Set \
     string:org.a11y.Status string:IsEnabled variant:boolean:true
   ```

3. Print what an assistive technology sees, from a checkout of this repository. The name is that of
   the application, or leave it out for all of them:

   ```sh
   cargo run -p nexaccess-atspi --example tree -- my-program
   ```

`cargo run -p nexaccess-unix --example demo` is a program to compare with. Accerciser shows the
same with a window around it.

### On macOS

Turn VoiceOver on with Command-F5 and move through your window with the VO keys (Control-Option)
and the arrows. Accessibility Inspector, which comes with Xcode, shows the attributes;
[`examples/ax-dump`](examples/ax-dump) prints them without Xcode.

### On Windows

Turn Narrator on with Ctrl-Windows-Enter and move through your window with Caps Lock and the arrows.
[Accessibility Insights](https://accessibilityinsights.io/) shows the properties and patterns of each
element.

## If something goes wrong

| What you see | Why, and what to do |
|---|---|
| Cargo warns ``Patch `accesskit_unix v0.24.2` was not used in the crate graph`` | Nothing asks for `accesskit_unix` 0.24. Look at the version with `cargo tree -i accesskit_unix`, and run `cargo update` if `Cargo.lock` is older than the patch. The patch must be in the `Cargo.toml` of the workspace root. |
| `zvariant` is still there after the patch | Another dependency uses zbus 5. `cargo tree -i zvariant` says which. |
| ``Both "async-io" (default) and "tokio" features cannot be enabled at the same time`` | Turn off the default features where you turn on `tokio`. They are on if any package in the tree asks for them. |
| A panic that the adapter `must be created before the window is shown` | Create the window with `with_visible(false)`, then the adapter, then call `set_visible(true)`. |
| A screen reader says nothing on Linux | Accessibility is off, or `at-spi2-core` is missing: see [Does it work?](#does-it-work). If the program is listed but empty, it has not answered the request for the first tree. |
| Objects are at the wrong place under Wayland | A program can't know where its window is there. |
| Copy, cut and paste do nothing | Give nexaccess [your clipboard](crates/unix/README.md#copy-cut-and-paste). |

If that doesn't help, open an [issue](https://github.com/thirawat27/nexaccess/issues) with the
system, the versions from `cargo tree`, and what the `tree` example or `ax-dump` prints.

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

An application also stays there for screen readers when the accessibility bus or its registry is
started again while it runs.

## macOS

`nexaccess-macos` is a fork of `accesskit_macos` 0.27.3 with the same Rust API.
[Getting started](#getting-started) says how to use it, and its [README](crates/macos/README.md) has
an example.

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

## Windows

`nexaccess-windows` is a fork of `accesskit_windows` 0.35.3 with the same Rust API.
[Getting started](#getting-started) says how to use it, and its [README](crates/windows/README.md) has
an example.

### What it adds on Windows

| For a screen reader                  | `accesskit_windows` 0.35.3 | nexaccess-windows                                                    |
|--------------------------------------|----------------------------|----------------------------------------------------------------------|
| Tables (`Table`, `Grid`, `TreeGrid`) | no                         | rows, columns, cell at a row and column, spans, headers of each cell |
| Selected rows                        | no                         | can be selected, and are told                                        |
| Scrolling                            | one element into view      | also the position, by item, by page and to a percentage              |
| Headings                             | no level                   | level 1 to 9                                                         |
| Landmarks                            | ARIA role only             | main, navigation, search, form and the others                        |
| Access keys and shortcuts            | no                         | yes                                                                  |
| Relations                            | `ControllerFor`            | also what labels it, what describes it and what comes after it       |
| Invalid input                        | no                         | invalid, spelling or grammar, with the error message                 |
| A text field that goes away          | ends the program on Windows 10 with NVDA | nothing happens                                        |

[crates/windows/CHANGELOG.md](crates/windows/CHANGELOG.md) lists the fixes, and
[crates/windows/NOTICE.md](crates/windows/NOTICE.md) every change from upstream.

All of this is tested through UI Automation on Windows 11. What Narrator and NVDA say of it has not
been listened to yet, and it has not been tried on Windows 10.

## How it fits together

```text
   your program                                  a screen reader, a test tool
        |                                                    |
   AccessKit tree                                     nexaccess-atspi
        |                                              |          |
   nexaccess-winit  (or your own windows)   -connection: events  -proxies: questions
     |           |                                     |          |
nexaccess-macos  nexaccess-unix                        +----+-----+
     |           (nexaccess-atspi-adapter                   |
NSAccessibility   translates the tree)                      |
     |                  |                                   |
 VoiceOver              +--------- accessibility bus -------+
```

On Windows it is as on macOS, with `nexaccess-windows`, UI Automation and Narrator or NVDA.

The program describes its window as a tree of nodes: what each one is, what it says and what can be
done with it. The adapter keeps that tree, answers questions about it, and tells what has changed.
What the user does through the assistive technology comes back to the program as an
`accesskit::ActionRequest`. All of it starts when an assistive technology is there; before that, no
tree is made.

`nexaccess-atspi-common` has the types both sides use.

## Requirements

- Rust 1.89 or later, which is what zbus 6 needs.
- On Linux and the BSDs `at-spi2-core` while the program runs, not to build it. Without it
  the program runs as usual, and nobody can read it. Building with winit takes `libwayland-dev` and
  `libxkbcommon-dev`, or what your distribution calls them.
- `nexaccess-unix` does something on Linux and the BSDs only, `nexaccess-macos` on macOS only and
  `nexaccess-windows` on Windows only. The workspace builds on any target; CI tests it on Linux, on
  macOS and on Windows.
- On iOS and Android, `nexaccess-winit` has the adapters of AccessKit.

## Packages

| Package                   | Fork of                         |
|---------------------------|---------------------------------|
| [`nexaccess-unix`](crates/unix/README.md) | `accesskit_unix` 0.24.2         |
| [`nexaccess-atspi-adapter`](crates/atspi-adapter/README.md) | `accesskit_atspi_common` 0.21.2 |
| [`nexaccess-atspi`](crates/atspi/README.md) | `atspi` 0.29.0                  |
| [`nexaccess-atspi-common`](crates/atspi-common/README.md) | `atspi-common` 0.13.0           |
| [`nexaccess-atspi-connection`](crates/atspi-connection/README.md) | `atspi-connection` 0.14.0    |
| [`nexaccess-atspi-proxies`](crates/atspi-proxies/README.md) | `atspi-proxies` 0.13.0          |
| [`nexaccess-macos`](crates/macos/README.md) | `accesskit_macos` 0.27.3        |
| [`nexaccess-windows`](crates/windows/README.md) | `accesskit_windows` 0.35.3  |
| [`nexaccess-winit`](crates/winit/README.md) | `accesskit_winit` 0.34.3        |

Every package is on crates.io and has a README of its own. [NOTICE.md](NOTICE.md) lists every change
from upstream, and [CHANGELOG.md](CHANGELOG.md) what is new.

## Why it started

zbus 6 merged `zvariant`, `zvariant_derive` and `zbus_names` into `zbus`, and the standalone
crates are no longer maintained (RUSTSEC-2026-0370, RUSTSEC-2026-0371, RUSTSEC-2026-0372).
`accesskit_unix` 0.24 and `atspi` 0.29 still depend on zbus 5 and those crates, so every program
that uses `accesskit_winit` on Linux pulls them in. nexaccess began as the same code on zbus 6.

## Licence

The code keeps the licences of the code it was forked from; every file keeps its original
copyright header.

- `nexaccess-unix` and `nexaccess-atspi-adapter`: MIT OR Apache-2.0 (AccessKit), with parts of
  `nexaccess-atspi-adapter` derived from Chromium under a BSD-3-Clause licence
  ([`LICENSE.chromium`](crates/atspi-adapter/LICENSE.chromium)).
- `nexaccess-macos` and `nexaccess-windows`: MIT OR Apache-2.0 (AccessKit), with parts of `node.rs`
  derived from Chromium under a BSD-3-Clause licence
  ([`LICENSE.chromium`](crates/macos/LICENSE.chromium)).
- `nexaccess-winit`: Apache-2.0 (AccessKit; `accesskit_winit` is not under the MIT licence).
- `nexaccess-atspi`, `nexaccess-atspi-common`, `nexaccess-atspi-connection`,
  `nexaccess-atspi-proxies`: Apache-2.0 OR MIT
  (atspi).

See [NOTICE.md](NOTICE.md) for the details and where each licence file is.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).
