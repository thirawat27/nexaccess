# Contributing to nexaccess-macos

Thanks for helping. nexaccess-macos started as a fork of `accesskit_macos` and is a project of its
own, the macOS sibling of [nexaccess](https://github.com/thirawat27/nexaccess).

## The code it started from

- The Rust API of `nexaccess-macos` stays that of `accesskit_macos`, so that the shim keeps working
  under `accesskit_winit`.
- Put new features in files of their own where that makes sense (like `src/table.rs`), and do not
  restyle the files that came from upstream, so fixes from there can still be taken.
- Keep every copyright and licence header. A file you change for the first time gets the
  "Modified for nexaccess-macos" comment under its header (Apache-2.0 section 4(b)); add a line to
  `NOTICE.md` when the change is more than a fix.
- A new NSAccessibility method needs a case in `isAccessibilitySelectorAllowed:` and a test in
  `tests/integration/nexaccess_features.rs`.
- Record user-facing changes in `CHANGELOG.md`.

## Before opening a pull request

On a Mac:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
cargo check --manifest-path shim/accesskit_macos/Cargo.toml
```

On another system you can only type-check:

```sh
rustup target add aarch64-apple-darwin
cargo clippy --workspace --all-targets --target aarch64-apple-darwin -- -D warnings
```

## Checking with VoiceOver

1. **Run the tests.** `cargo test --workspace`. The integration tests need the main thread
   (`harness = false`) and run one at a time.
2. **Try it under VoiceOver** with `examples/voiceover-demo`, a winit program patched with the
   shim as in the README, which has one of each of the things below
   (`cargo run --manifest-path examples/voiceover-demo/Cargo.toml`). Turn VoiceOver on with
   Command-F5. What was heard on macOS 26 for 0.1.0:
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

## What to do next

Roughly in order of how much they help VoiceOver users:

- **Selected cells** (`accessibilitySelectedCells`) and row selection in grids.
- **More relations**: `described_by`, `details`, `error_message`, `flow_to` through the
  `AXLinkedUIElements` and `AXDetailsElements` attributes.
- **Text editing**: insert and delete through `setAccessibilityValue:` and
  `setAccessibilitySelectedText:`.
- **Live regions**: `AXARIALive`, `AXARIAAtomic` and announcements for updates.
- **objc2 0.6**: upstream uses objc2 0.5 and objc2-app-kit 0.2. Moving to 0.6 / 0.3 removes the
  `downcast_ref` copy in `node.rs`, but touches every `declare_class!`; do it in its own change.

## Releasing

1. Raise the version in `crates/macos/Cargo.toml` and in the shim's dependency, update
   `CHANGELOG.md`, `NOTICE.md` and the versions in the README, and copy `CHANGELOG.md` and
   `NOTICE.md` into `crates/macos`, which is what goes to crates.io.
2. Merge that to `main` and push a tag for it (`git tag v0.1.0 && git push origin v0.1.0`). The
   release workflow (`.github/workflows/release.yml`) checks the tag against the version, runs the
   checks, publishes `nexaccess-macos` to crates.io and makes the GitHub release from the
   CHANGELOG. The shim is never published.

   crates.io access: for the first release, put a crates.io API token in the repository secret
   `CARGO_REGISTRY_TOKEN`. Once the crate exists, set up trusted publishing on crates.io (the
   crate's Settings > Trusted Publishing: this repository, workflow `release.yml`, environment
   `release`) and delete the secret; the workflow then needs no token. Protect the `release`
   environment in the repository settings to have each release approved before it publishes.

## Licence of contributions

Unless you say otherwise, a contribution you submit is licensed as MIT OR Apache-2.0, without any
additional terms or conditions.
