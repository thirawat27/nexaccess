# NOTICE

nexaccess-windows started as a fork of an AccessKit package and is maintained independently. It is
not affiliated with, sponsored by or endorsed by the AccessKit project or its authors. The upstream
names below are used only to say where the code comes from.

## What was forked

| nexaccess-windows package | Forked from (crates.io)    | Upstream repository and commit                                                              | Upstream licence |
|---------------------------|----------------------------|---------------------------------------------------------------------------------------------|------------------|
| `nexaccess-windows`       | `accesskit_windows` 0.35.3 | https://github.com/AccessKit/accesskit `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8` (`adapters/windows`) | MIT OR Apache-2.0, parts BSD-3-Clause (Chromium) |

The sources were taken from the published crates.io package. Its changelog is kept as
`crates/windows/CHANGELOG-upstream.md`. The shim package `accesskit_windows` 0.35.3 under `shim/` is
new code that only re-exports `nexaccess-windows`; it is not meant to be published to crates.io
(that name belongs to the AccessKit project) and is used locally through `[patch.crates-io]`.

## Why

`accesskit_windows` has the basics of UI Automation. Screen readers can do more with tables, headings,
landmarks and relations, and AccessKit programs already describe these; nexaccess-windows passes them
on.

## What changed (Apache-2.0 section 4(b) notice)

Every source file that differs from its upstream copy carries a comment saying that it was
modified for nexaccess-windows. In summary:

- Renamed the package `nexaccess-windows` (library `nexaccess_windows`). New version line, starting at
  0.1.0. Same dependencies as upstream.
- `src/table.rs` (new): where the cells of a table are, from explicit indices or worked out from the
  tree, and which headers they have.
- `src/scroll.rs` (new): the scroll position in percent, and the requests for scrolling.
- `src/focus.rs` (new; from `nexaccess-macos`): a focus that is not in the tree goes to the root, where
  `accesskit_consumer` 0.39 panics.
- `src/node.rs`: the patterns Grid, GridItem, Table, TableItem and Scroll; heading levels, access keys,
  keyboard shortcuts, landmarks, valid data, and `invalid` in the ARIA properties; the relations
  LabeledBy, DescribedBy and FlowsTo, told like ControllerFor when they change; descriptions from other
  nodes; rows that can be selected. The framework and the description of the provider are answered for
  nodes that are gone. No ARIA role for windows, an error instead of 0 for a range without limits, whose
  number is given as a text too, splitters that are not read-only, and no change of the text selection
  for a node that loses the focus. Values that are not valid Unicode.
- `src/adapter.rs`: events for changed text only for nodes that are in the tree, the selected rows and
  cells of tables, and no panic if an event can't be sent.
- `src/filters.rs`: relations without the nodes that are not in the tree, where `accesskit_consumer`
  0.39 panics; selected items in tables and in other items; and hit tests that stop at nodes that clip
  their children. Partly from `nexaccess-macos`.
- `src/text.rs`: text ranges of other providers are refused.
- `src/subclass.rs`: what is on the window is taken off when the window is destroyed or the subclass
  can't be installed, and it stays, without the adapter, while another subclass is on top of it.
- `src/util.rs`, `src/context.rs`: a window that is gone is an error, where upstream panics.
  `src/context.rs` also keeps where the cells of a table are until the tree changes.
- `src/lib.rs`: the new modules, documentation, and the crate is empty on systems other than Windows,
  where upstream doesn't build; its dependencies are Windows-only too.
- Tests: `src/tests/headless.rs`, `fixes.rs` and `features.rs` (new), and helpers in
  `src/tests/mod.rs`. The examples of upstream are left out.

## Licence files

- `LICENSE-APACHE`, `LICENSE-MIT`: the licences of AccessKit, which cover all of the code.
- `crates/windows/LICENSE.chromium`: the BSD-3-Clause licence of the Chromium-derived parts of
  `src/node.rs`.
