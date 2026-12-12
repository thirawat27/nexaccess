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

## First session on a Mac

The first version was written and type-checked on Windows. None of it has run yet. In order:

1. **Build and run the tests.** `cargo test --workspace`. The integration tests need the main
   thread (`harness = false`) and run one at a time. Fix what fails; the most likely places are
   the `msg_send!` return types in `tests/integration/nexaccess_features.rs`.
2. **Try it under VoiceOver** with `examples/voiceover-demo`, a winit program patched with the
   shim as in the README, which has one of each of the things below
   (`cargo run --manifest-path examples/voiceover-demo/Cargo.toml`). Turn VoiceOver on with
   Command-F5, and check:
   - [ ] A table: VO-arrow keys move by cell; VoiceOver says the row and column, and the header
         when you move to another column. "Table, 3 rows, 2 columns".
   - [ ] A merged cell is read once and covers both columns.
   - [ ] An expandable button says "collapsed"/"expanded"; VO-Space and VO-\ change it.
   - [ ] A tree: VoiceOver says the level and whether a row is disclosed.
   - [ ] Custom actions appear in the actions menu (VO-Command-Space) and run.
   - [ ] A heading says "heading level 2"; VO-Command-H moves between headings.
   - [ ] An invalid text field says "invalid data".
   - [ ] Accessibility Inspector (Xcode > Open Developer Tool) shows the new attributes. Without
         Xcode, `examples/ax-dump` prints them: `swiftc examples/ax-dump/ax-dump.swift -o
         target/ax-dump && target/ax-dump <pid>`. Whatever runs it needs the Accessibility
         permission (System Settings > Privacy & Security > Accessibility).
3. **Watch for double reading.** `accessibilityTitleUIElement` and `accessibilityTitle` both give
   the label; if VoiceOver reads it twice, drop the title when a title element is given.
   Checked on macOS 26 with the demo's email field, which has both: VoiceOver reads the label
   once, so the title stays.
4. **Add the macOS CI** to the GitHub repository and let it run (`.github/workflows/ci.yml`).

## What to do next

Roughly in order of how much they help VoiceOver users:

- **Custom rotors** (`accessibilityCustomRotors`): headings, links, landmarks and form controls in
  the VoiceOver rotor. This is the macOS side of what `Collection` does in nexaccess.
- **Columns** (`accessibilityColumns`): AccessKit has no column nodes, so these need synthetic
  platform objects, as Chromium makes.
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
   `CHANGELOG.md`, `NOTICE.md` and the versions in the README.
2. Merge that to `main`, tag it (`git tag v0.1.0 && git push origin v0.1.0`) and publish
   `nexaccess-macos` with `cargo publish -p nexaccess-macos`. The shim is never published.

## Licence of contributions

Unless you say otherwise, a contribution you submit is licensed as MIT OR Apache-2.0, without any
additional terms or conditions.
