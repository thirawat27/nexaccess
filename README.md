# nexaccess-macos

The macOS accessibility adapter for [AccessKit](https://accesskit.dev/) programs, with more of
NSAccessibility than the original, so that VoiceOver can do more with them.

nexaccess-macos is a fork of `accesskit_macos` 0.27.3 and the macOS sibling of
[nexaccess](https://github.com/thirawat27/nexaccess) (Linux). It is not affiliated with or endorsed
by the AccessKit project; bugs in nexaccess-macos belong in this repository, not upstream.

> **Status: 0.1.0.** The tests pass on macOS 26 and the features were checked with VoiceOver and
> the macOS accessibility API on a demo program. Some things VoiceOver does not say yet; they are
> listed under [Known issues](#known-issues).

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
| Headings                              | VoiceOver says "Heading"      | "heading level 2" (`AXHeading` role)                                |
| Landmarks                             | VoiceOver says "group"        | "navigation", "main", "search" and the others                       |
| Expanding and collapsing told         | no                            | `AXExpandedChanged`; for outline rows, as NSOutlineView             |
| Attributes listed                     | `AXInvalid` and braille attributes answered but not listed | listed, so assistive technologies find them |

### Beyond VoiceOver

The same information serves the other assistive technologies of macOS:

- **Voice Control** ("Click Details", "Show numbers") needs a name, a frame and `AXPress` for
  every control.
- **Zoom** follows the keyboard focus, and **Hover Text** shows the text under the pointer; both
  need frames and hit testing that finds the element under a point.
- **Scripts and UI tests** (AppleScript, Hammerspoon, Swift through the AX API) can find and press
  the controls of the program by name.

[`examples/ax-check`](examples/ax-check/ax-check.swift) checks a running program for these: every
element has a frame, hit testing at its centre finds it, every control has a name, and everything
that can be pressed has `AXPress`. It found nothing to fix in the demo.

```sh
swiftc -O examples/ax-check/ax-check.swift -o target/ax-check && target/ax-check <pid>
```

The program running it needs the Accessibility permission (System Settings > Privacy & Security >
Accessibility).

Where a program leaves out `row_index`, `column_index`, spans or counts, they are worked out from
the tree (see [`table.rs`](crates/macos/src/table.rs)).

## Known issues

Checked with VoiceOver on macOS 26:

- An invalid text field is not announced as "invalid data". `AXInvalid` is there and listed, but
  VoiceOver reads it only in web content, where Safari gives it through text markers.
- Pressing an expandable button does not announce the new state at once; VoiceOver says
  "expanded" or "collapsed" when it comes back to the button.
- VoiceOver does not say the number of rows and columns of a table, nor that a cell spans two
  columns, although the attributes are there. It reads tables of native programs that way.
- The selected state of ListBox items is not reported (from upstream,
  [AccessKit#520](https://github.com/AccessKit/accesskit/issues/520)).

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
