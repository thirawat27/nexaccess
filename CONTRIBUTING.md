# Contributing to nexaccess

Thanks for helping. nexaccess started as a fork and is now a project of its own: it has features
the upstream crates do not have, and does not wait for them. Two things come from its history.

## The code it started from

- The Rust API of `nexaccess-unix` stays that of `accesskit_unix`, so that the shim keeps working
  under `accesskit_winit`.
- Put new features in files of their own where that makes sense, and do not restyle the files that
  came from upstream. That keeps it possible to take fixes from there. For a bug that is also in
  AccessKit or atspi, please report it there too.
- A new D-Bus interface needs a test that goes over a real accessibility bus
  (`crates/unix/tests/a11y_bus.rs`).
- Keep every copyright and licence header. A file you change for the first time gets the
  "Modified for nexaccess" notice comment under its header (Apache-2.0 section 4(b)); add a line
  to `NOTICE.md` when the change is more than a fix.
- Record user-facing changes in `CHANGELOG.md`.
- The Rust API and the features of `nexaccess-winit` stay those of `accesskit_winit`, so that a
  program only has to change the name.

## Where things are

| Directory                 | What is in it                                                                  |
|---------------------------|--------------------------------------------------------------------------------|
| `crates/unix`             | the adapter for Linux and the BSDs: D-Bus, and when to connect                 |
| `crates/atspi-adapter`    | what it says: AccessKit in the terms of AT-SPI, without a bus                  |
| `crates/macos`            | the adapter for macOS                                                          |
| `crates/windows`          | the adapter for Windows                                                        |
| `crates/winit`            | all of them for winit windows                                                  |
| `crates/atspi`            | for assistive technologies: re-exports the three below, and has the examples   |
| `crates/atspi-common`     | the types: objects, roles, states, events                                      |
| `crates/atspi-connection` | the connection and its events                                                  |
| `crates/atspi-proxies`    | the questions to objects, and searches                                         |
| `shim`                    | the packages that stand in for `accesskit_unix`, `accesskit_macos` and `accesskit_windows`; not in the workspace |
| `examples`                | programs for macOS; not in the workspace                                       |
| `.github`                 | CI, the release, and the scripts they use                                      |

An answer of an object on Linux is usually wrong in `atspi-adapter`, and missing in
`crates/unix/src/atspi/interfaces`.

## Before opening a pull request

You need Rust 1.89 or later. `nexaccess-winit` needs the packages `libwayland-dev` and
`libxkbcommon-dev` to build on Linux. CI runs everything below, and on macOS and Windows what is
in the sections for those.

Run, on Linux (or with `--target x86_64-unknown-linux-gnu` for the checks):

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo test -p nexaccess-unix --no-default-features --features tokio
cargo test -p nexaccess-atspi -p nexaccess-atspi-connection --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
python3 .github/release.py check
```

On Windows and macOS `cargo test --workspace` runs too, but without what needs AT-SPI.

With `at-spi2-core` and `dbus` installed, also run the tests that use a real accessibility bus. They
are ignored otherwise, and need a session bus of their own, because they end and start what is on it:

```sh
dbus-run-session -- cargo test -p nexaccess-unix --test a11y_bus -- --ignored
dbus-run-session -- cargo test -p nexaccess-unix --test early_calls -- --ignored
dbus-run-session -- cargo test -p nexaccess-unix --test late_bus -- --ignored
dbus-run-session -- cargo test -p nexaccess-unix --test recovery -- --ignored
dbus-run-session -- cargo test -p nexaccess-atspi-connection --test a11y_bus -- --ignored --test-threads=1
dbus-run-session -- cargo test -p nexaccess-atspi-connection --test registry -- --ignored --test-threads=1
```

| Test         | What it shows                                                                         |
|--------------|---------------------------------------------------------------------------------------|
| `a11y_bus`   | what a screen reader reads from an adapter, and what a connection hears               |
| `early_calls`| calls that come before the objects are there                                          |
| `late_bus`   | an accessibility bus that can't be reached at first                                   |
| `recovery`   | an application while the bus or its registry ends and starts again                    |
| `registry`   | an assistive technology while the registry ends and starts again, and what the registry tells |

and, with an X server (`xvfb` will do), the one that opens a winit window:

```sh
xvfb-run -a dbus-run-session -- cargo test -p nexaccess-winit --test a11y_bus -- --ignored
```

A fix comes with a test that fails without it. If you change the examples in a README, build them:
nothing does that for you.

## macOS (`nexaccess-macos`)

The same rules, and:

- The Rust API stays that of `accesskit_macos` 0.27.3, so that `shim/accesskit_macos` keeps working.
- A file from upstream that you change for the first time gets the "Modified for nexaccess-macos"
  comment; changes go in [crates/macos/NOTICE.md](crates/macos/NOTICE.md) and
  [crates/macos/CHANGELOG.md](crates/macos/CHANGELOG.md).
- A new NSAccessibility method needs a case in `isAccessibilitySelectorAllowed:` and a test in
  `crates/macos/tests/integration/nexaccess_features.rs`.
- `nexaccess-macos` is formatted with rustfmt, unlike the packages from atspi.

On a Mac:

```sh
cargo test -p nexaccess-macos
cargo clippy -p nexaccess-macos --all-targets -- -D warnings
cargo fmt --check -p nexaccess-macos
cargo check --manifest-path shim/accesskit_macos/Cargo.toml
```

Elsewhere you can only type-check it:
`cargo clippy -p nexaccess-macos --all-targets --target aarch64-apple-darwin`.

### Checking with VoiceOver

1. **Run the tests.** `cargo test -p nexaccess-macos`. The integration tests need the main thread
   (`harness = false`) and run one at a time.
2. **Try it under VoiceOver** with `examples/voiceover-demo`, a winit program patched with the
   shim as in the README, which has one of each of the things below
   (`cargo run --manifest-path examples/voiceover-demo/Cargo.toml`). Turn VoiceOver on with
   Command-F5. What was heard on macOS 26 for 0.4.0:
   - [x] A table: VO-arrow keys move by cell, and VoiceOver says the column and row.
   - [ ] "Table, 3 rows, 2 columns", the header when moving to another column, and "spans 2
         columns" for the merged cell: Safari says these for a web table, VoiceOver doesn't for
         ours although the attributes are there.
   - [x] An expandable button says "collapsed"/"expanded"; VO-Space changes it.
   - [ ] The new state is announced at once when the button is pressed (it is posted as
         `AXExpandedChanged`, as Safari does, but VoiceOver says nothing until it comes back).
   - [ ] A tree: VoiceOver says the level and whether a row is disclosed (not heard yet).
   - [ ] Custom actions appear in the actions menu (VO-Command-Space) and run (not heard yet;
         the actions are there, as `ax-dump` shows).
   - [x] A heading says "heading level 2". VO-Command-H not tried yet.
   - [x] The navigation landmark says "Site navigation".
   - [ ] An invalid text field says "invalid data": VoiceOver reads `AXInvalid` only in web
         content.
   - [ ] The rotor (VO-U) has Headings, Links, Landmarks and Form Controls; choosing an item moves
         the VoiceOver cursor there, and typing narrows the list (not heard yet; the rotors are
         there).
   - [x] The label of the email field, which has both `accessibilityTitle` and
         `accessibilityTitleUIElement`, is read once.
3. **Read the attributes.** Accessibility Inspector (Xcode > Open Developer Tool) shows them.
   Without Xcode, `examples/ax-dump` prints the tree (`swiftc examples/ax-dump/ax-dump.swift -o
   target/ax-dump && target/ax-dump <pid>`) and `examples/ax-check` checks what Voice Control,
   Zoom and Hover Text need (see the README). Whatever runs them needs the Accessibility
   permission (System Settings > Privacy & Security > Accessibility).
4. **Compare with Safari** when VoiceOver says something unexpected: the same thing as HTML in
   Safari shows what VoiceOver can say and which attributes and notifications it reads.

### What to do next on macOS

Roughly in order of how much they help VoiceOver users:

- **Selected cells** (`accessibilitySelectedCells`) and row selection in grids.
- **More relations**: `described_by`, `details`, `error_message`, `flow_to` through the
  `AXLinkedUIElements` and `AXDetailsElements` attributes.
- **Text editing**: insert and delete through `setAccessibilityValue:`.
- **Live regions**: `AXARIALive`, `AXARIAAtomic` and announcements for updates.

## Windows (`nexaccess-windows`)

The same rules, and:

- The Rust API stays that of `accesskit_windows` 0.35.3, so that `shim/accesskit_windows` keeps working.
- A file from upstream that you change for the first time gets the "Modified for nexaccess-windows"
  comment; changes go in [crates/windows/NOTICE.md](crates/windows/NOTICE.md) and
  [crates/windows/CHANGELOG.md](crates/windows/CHANGELOG.md).
- UI Automation asks on threads of its own. A panic in an answer ends the process: return an error.
- A new property or pattern needs a test in `crates/windows/src/tests/features.rs`, and a fix one in
  `fixes.rs`. Most need no window; `headless.rs` looks at the providers and events directly.
- `nexaccess-windows` is formatted with rustfmt, unlike the packages from atspi.

On Windows, with a desktop, as the tests open windows:

```sh
cargo test -p nexaccess-windows -p nexaccess-winit
cargo clippy -p nexaccess-windows --all-targets -- -D warnings
cargo fmt --check -p nexaccess-windows
cargo check --manifest-path shim/accesskit_windows/Cargo.toml
```

Elsewhere you can only type-check it:
`cargo clippy -p nexaccess-windows --all-targets --target x86_64-pc-windows-msvc`.

Listened to with Narrator and NVDA on Windows 11: tables, headings, landmarks, invalid fields, descriptions,
access keys, numbers without limits, and a text field that goes away. Still to be listened to: the
text field on Windows 10.

## Performance

Measure before and after, in turns, and keep only what gets faster by more than the runs differ.
The `bench_*` examples of `nexaccess-atspi-adapter` and `nexaccess-atspi-proxies` are for that.
Tried already, and not worth it:

- Waking only the call that got its answer in `Search`, instead of polling all 64 of them: no
  difference (115 to 124 ms against 116 to 125 ms). The time goes into the calls themselves.
- Asking 128 objects at the same time instead of 64: no difference. 16 and 32 are slower.
- Comparing a text before and after typing in blocks of bytes instead of by character: no
  difference in 10 000 lines, where it varies between 4 and 12 ms. Leaving out the text runs that
  are the same did help; what is left there is in `accesskit_consumer`, the caret and the names.
- Reading events: 0.33 us for one, so there is nothing to win.
- Registering objects on the bus: 20 401 of them are there 116 ms after the program starts. Asking
  for the introspection data of all of them meanwhile makes it look like 800 ms.
- An application that sends its whole tree again though nothing in it is different: all but 0.1 % of
  that is `accesskit_consumer`, which compares every node. Only sending less of it helps.
- Copying the `Scope` of `filters.rs` for each child instead of sharing it: adding to a list takes a
  fifth longer.

## Releasing

1. Raise the version of each package that changed, in its `Cargo.toml` and where others depend on
   it, and update `CHANGELOG.md`, `NOTICE.md` (copy both to the packages) and the versions in the
   READMEs. The entry in `CHANGELOG.md` says `unreleased` until the release, then the date, and the
   `tag` in the READMEs changes with it.
2. Merge that to `main`.
3. Tag it with the name and version of the adapter that is released, and push the tag:
   `python3 .github/release.py check nexaccess-unix-v0.3.8`, then
   `git tag nexaccess-unix-v0.3.8 && git push origin nexaccess-unix-v0.3.8`. Each adapter has its
   own versions and tags, `nexaccess-unix-v...`, `nexaccess-macos-v...` and `nexaccess-windows-v...`;
   if several are released, push a tag for each. If none of them changed, use the package that did, as in
   `nexaccess-atspi-v0.5.1`, and put its name in the heading in `CHANGELOG.md`.
   `nexaccess-macos` and `nexaccess-windows` have a `CHANGELOG.md` and `NOTICE.md` of their own; the
   ones at the root are not copied into them.

The release workflow then runs CI and publishes to crates.io every package whose version is not
there yet. It needs the repository secret `CARGO_REGISTRY_TOKEN`. Started by hand, it does all of
this except publishing. If it fails halfway, run it again: it continues with what is missing.

## Licence of contributions

Unless you say otherwise, a contribution is offered under the licence of the package it goes into:
MIT OR Apache-2.0 for `nexaccess-unix`, `nexaccess-atspi-adapter`, `nexaccess-macos` and
`nexaccess-windows`, Apache-2.0 for `nexaccess-winit`, Apache-2.0 OR MIT for the `nexaccess-atspi*` packages, without any additional
terms or conditions.
