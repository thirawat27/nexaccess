# NOTICE

nexaccess-macos started as a fork of an AccessKit package and is maintained independently. It is
not affiliated with, sponsored by or endorsed by the AccessKit project or its authors. The upstream
names below are used only to say where the code comes from.

## What was forked

| nexaccess-macos package | Forked from (crates.io)  | Upstream repository and commit                                                              | Upstream licence |
|-------------------------|--------------------------|---------------------------------------------------------------------------------------------|------------------|
| `nexaccess-macos`       | `accesskit_macos` 0.27.3 | https://github.com/AccessKit/accesskit `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8` (`adapters/macos`) | MIT OR Apache-2.0, parts BSD-3-Clause (Chromium) |

The sources were taken from the published crates.io package. Its changelog is kept as
`crates/macos/CHANGELOG-upstream.md`. The shim package `accesskit_macos` 0.27.3 under `shim/` is
new code that only re-exports `nexaccess-macos`; it is not meant to be published to crates.io
(that name belongs to the AccessKit project) and is used locally through `[patch.crates-io]`.

## Why

`accesskit_macos` exposes the basics of NSAccessibility. VoiceOver can do much more with tables,
expandable controls, custom actions and relations, and AccessKit programs already describe these;
nexaccess-macos passes them on.

## What changed (Apache-2.0 section 4(b) notice)

Every source file that differs from its upstream copy carries a comment saying that it was
modified for nexaccess-macos. In summary:

- Renamed the package `nexaccess-macos` (library `nexaccess_macos`). New version line, starting at
  0.4.0, the version of the nexaccess project it joined. Same dependencies as upstream, except that
  `objc2` 0.6, `objc2-foundation` 0.3 and `objc2-app-kit` 0.3 replace 0.5, 0.2 and 0.2 (since
  0.5.0; the source follows their API), plus the `NSAccessibilityCustomAction` and
  `NSAccessibilityCustomRotor` features of `objc2-app-kit`.
- `src/table.rs` (new): table geometry, from explicit indices or worked out from the tree.
- `src/outline.rs` (new): the visible rows of a tree, and which row discloses which.
- `src/rotor.rs` (new): what each custom rotor lists, and the search from the VoiceOver cursor.
- `src/search.rs` (new): what the searches in web content find, with the keys of WebKit and Chromium.
- `src/column.rs` (new): column objects for tables, which AccessKit has no nodes for.
- `src/node.rs`: tables (`accessibilityRowCount`, `accessibilityColumnCount`,
  `accessibilityCellForColumn:row:`, `accessibilityRowIndexRange`, `accessibilityColumnIndexRange`,
  `accessibilityColumnHeaderUIElements`, `accessibilityRowHeaderUIElements`,
  `accessibilityVisibleCells`, `accessibilityIndex`, `accessibilityColumns`,
  `accessibilityVisibleColumns`, and `accessibilityRows` for tables);
  expand and collapse (`isAccessibilityExpanded`, `setAccessibilityExpanded:`,
  `isAccessibilityDisclosed`, `setAccessibilityDisclosed:`, `accessibilityDisclosureLevel`);
  outlines (`accessibilityRows` and `accessibilitySelectedRows` with every visible row,
  `accessibilityDisclosedRows`, `accessibilityDisclosedByRow`);
  custom rotors (`accessibilityCustomRotors` on the root, which is also their
  `NSAccessibilityCustomRotorItemSearchDelegate`);
  custom actions (`accessibilityCustomActions`, performed through the
  `nexaccessPerformCustomAction:` method); `accessibilityTitleUIElement`; the `AXInvalid`
  attribute; heading levels as values; the `AXHeading` role for headings, where upstream has
  `Heading`; role descriptions for landmarks; `accessibilityAttributeNames`, which lists the
  attributes only `accessibilityAttributeValue:` answers for; toggles as 0, 1 and 2
  (`Value::Toggled`, from AccessKit commit `82f3f8e`); `accessibilityValueDescription`;
  `setAccessibilitySelectedText:`; `AXLanguage` and `AXDescription`; searches in web content
  (`accessibilityParameterizedAttributeNames`, `accessibilityAttributeValue:forParameter:`);
  `accessibilityVisibleCharacterRange`; misspelled text in attributed strings; the press of disabled
  controls; the values of splitters; links in attributed strings; `AXMenuItemMarkChar`;
  `accessibilityWindow` and `accessibilityTopLevelUIElement`, which are the window of the view; the
  focus of windows that aren't the active one. `isAccessibilitySelectorAllowed:` answers for all of them, and
  `respondsToSelector:` for text and for setting the value.
- `src/event.rs`: notifications when a node expands or collapses (`AXExpandedChanged`, and
  `AXRowExpanded`, `AXRowCollapsed` and `AXRowCountChanged` for outline rows), one
  `AXLayoutChanged` for an update that adds or moves nodes (moves after AccessKit pull request 826),
  and announcements when the value of a live region changes. No change of value for a tab or radio
  button that was turned off, nor of the selected rows of a new container. `src/adapter.rs` and
  `src/subclass.rs`: `scroll_settled_event`, from the same pull request. `src/adapter.rs`: the
  same notification when the first tree replaces the placeholder, and the focus of windows that
  aren't the active one.
- `src/filters.rs`: relations without the nodes that are not in the tree, where `accesskit_consumer`
  0.39 panics; hit tests that stop at nodes that clip their children, and that ask the filter only
  about nodes at the point; and the rows of a grid as items that can be selected.
- `src/focus.rs` (new): a focus that is not in the tree goes to the root, where `accesskit_consumer`
  0.39 panics.
- `src/subclass.rs`: the native subviews of the view, after the AccessKit nodes and in hit tests.
- `src/util.rs`, `src/adapter.rs`: a view without a window has no place on the screen, where
  upstream panics; line numbers and the character at a position with text runs without text.
- `src/util.rs`, `src/node.rs`: `AXKeyShortcutsValue`, with the names that WebKit gives the keys.
- `src/context.rs`: `Context::platform_nodes`, a helper, and the column objects of tables.
- `src/lib.rs`: the `column`, `table`, `outline`, `rotor` and `search` modules, and the crate is empty
  on systems other than macOS, where upstream doesn't build; its dependencies are macOS-only
  too. The integration tests do nothing there.
- Tests: the `nexaccess_features` suite in `tests/integration`.

## Licence files

- `LICENSE-APACHE`, `LICENSE-MIT`: the licences of AccessKit, which cover all of the code.
- `crates/macos/LICENSE.chromium`: the BSD-3-Clause licence of the Chromium-derived parts of
  `src/node.rs`.
