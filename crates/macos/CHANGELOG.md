# Changelog

All notable changes to nexaccess-macos are recorded here. The changelog of the upstream release it
was forked from is kept as `crates/macos/CHANGELOG-upstream.md`.

## 0.5.5 (unreleased)

Not tried with VoiceOver yet. Nothing in the API is changed. To go back, use the tag
`nexaccess-macos-v0.5.4`.

### Fixed
- An application no longer panics if the focus is on a node that is not in the tree, for example
  because it was removed or a list has scrolled it away. The root has the focus then (AccessKit #587).

### Documentation
- The README says which adapter to take and how to use it.

## 0.5.4 (2026-12-31)

None of this has been tried with VoiceOver yet. To go back, use the tag `nexaccess-macos-v0.5.3`.

### Added
- `Adapter::scroll_settled_event` and `SubclassingAdapter::scroll_settled_event`, for the end of a
  scroll gesture: VoiceOver moves its cursor to where the focused element is then (from AccessKit
  pull request 826).
- `AXKeyShortcutsValue` from `keyboard_shortcut`, with `Command` and `Option` for `Meta` and `Alt`, as
  in WebKit (AccessKit #869).

### Changed
- A hit test no longer asks for each node whether it is in the tree of the screen reader, which goes
  up through all its ancestors, but only for those at the point: 0.3 ms instead of 4 ms in a list of
  5 000 items, six levels deep.

### Fixed
- One `AXLayoutChanged` is posted for an update that moves or resizes elements, so that VoiceOver can
  follow them (from AccessKit pull request 826).
- No change of the selected rows is posted for a table or outline that has just been added or shown
  (AccessKit #667).
- An item of a live region, for example of a log, is not announced again when it is scrolled back
  into sight.

## 0.5.3 (2026-12-30)

None of this has been tried with VoiceOver yet. Nothing in the API is changed. To go back, use the
tag `nexaccess-macos-v0.5.2`.

### Fixed
- An application no longer panics if `labelled_by` or `controls` has a node that is not in the tree,
  for example because it was removed. That node is left out (AccessKit #937).
- A point outside of a node that clips its children finds none of them (AccessKit #848).
- The rows of a grid can be selected, and are in `AXSelectedRows` and `AXSelectedChildren`. A change
  of them is told (AccessKit #932).
- No change of value is posted for the tab or radio button that was left, which VoiceOver announced
  instead of the one that was pressed (AccessKit #933).

## 0.5.2 (2026-12-28)

None of this has been tried with VoiceOver yet. Nothing in the API is changed. To go back, use the
tag `nexaccess-macos-v0.5.1`.

### Fixed
- A checked menu item has an `AXMenuItemMarkChar`, by which VoiceOver says that it is checked
  (AccessKit #928).
- The window of an element is the window, also if the view is in a scroll view or a split view
  (from AccessKit pull request 801).
- A window that isn't the active one has a focused element too, as AppKit expects (from AccessKit
  pull request 812).

### Added
- Links in a text are in its attributed string, as `AXLink` (from AccessKit pull request 831).

## 0.5.1 (2026-12-22)

None of this has been tried with VoiceOver yet.

### Fixed
- Levels are counted from 0, as AccessKit documents them and as the Linux adapter reads them. A
  heading with `set_level(1)`, which is level 2, was read as level 1, and the rows of an outline were
  told to be a level higher than they are. **A program that counted from 1 to make up for this has to
  count from 0 now.**
- Only elements with text answer for text, and only values that can be set are told to be settable.
  Every button had both for other processes (AccessKit #900).
- Links and groups have an `AXDescription`, by which VoiceOver reads them (AccessKit #901).
- Every element has the `AXLanguage` that the program gives it, by which VoiceOver chooses the voice
  (AccessKit #902).
- One `AXLayoutChanged` for each update that adds elements, and when the first tree replaces the
  placeholder (AccessKit #903).
- `AXVisibleCharacterRange` of text, which VoiceOver needs to read the previous word (AccessKit #906).
- A disabled control has a press even if the program gives it no `Click`, so that VoiceOver says
  "dimmed" and not "no action available". Pressing a disabled control does nothing (AccessKit #851).
- `SubclassingAdapter` no longer hides the native views in the view, such as a web view. They come
  after the AccessKit elements (AccessKit #859).
- A splitter that can be focused has its number as the value and its text as the value description,
  as sliders have (from AccessKit commit `0e67cb5`).

### Added
- `AXUIElementsForSearchPredicate` and `AXUIElementCountForSearchPredicate` for `RootWebArea`, with
  which VoiceOver finds headings, links, tables and the like in web content (AccessKit #905).
  Searches for fonts and styles find nothing.
- Misspelled text is marked in attributed strings (from AccessKit commit `af860fa`).

## 0.5.0 (2026-12-18)

### Changed
- Breaking: built on objc2 0.6, objc2-foundation 0.3 and objc2-app-kit 0.3 (from 0.5 and 0.2). The
  re-exported `NSArray`, `NSObject` and `NSPoint` are now the objc2-foundation 0.3 types, so code
  that passes them to or from objc2 0.5 code no longer compiles. The rest of the API is unchanged,
  and accesskit_winit uses only `SubclassingAdapter`, whose API is unchanged.

## 0.4.1 (2026-12-17)

The tests run these on macOS, all but the announcements; none has been tried with VoiceOver yet.

### Added
- Text can be inserted at the selection (`setAccessibilitySelectedText:`), as dictation and text
  expansion do, in text fields that offer `ReplaceSelectedText` (AccessKit #876).

### Fixed
- A partly checked checkbox has the value 2; it was read as checked (AccessKit #898).
- A slider, spin button, progress bar, meter or scroll bar with both a number and a text has the
  number as its value and the text as its value description; the number was lost (AccessKit #907).
- A change of the value of a live region is announced, not only one of its label (AccessKit #910).
- No panic when VoiceOver asks for a position while the view is in no window (AccessKit #889).
- Text runs without text: asking for the line of a position could hang the program (AccessKit
  #837, #864), and asking for the character at one could panic (AccessKit #836).

## 0.4.0 (2026-12-13)

First version, forked from `accesskit_macos` 0.27.3. Its version follows that of the nexaccess
project, released with the tag `v0.4.0`.

### Added
- Tables: row and column counts, the cell at a column and row, the rows and columns each cell
  covers, row and column headers, and the index of each row. Indices and spans the program leaves
  out are worked out from the tree.
- Table columns: AccessKit has no column nodes, so each column is an object of its own, with the
  cells that cover it, its header and its frame.
- Expand and collapse: the expanded state, and setting it from VoiceOver sends `Expand` or
  `Collapse`. Tree items report whether they are disclosed and their level.
- Trees are outlines as NSOutlineView shows them: every visible row in one list, at every level,
  and each row knows the rows it discloses and the row that discloses it.
- Custom actions in the VoiceOver actions menu, sent to the program as `CustomAction`.
- Custom rotors for the headings, links, landmarks and form controls of a window, in the VoiceOver
  rotor (VO-U). Moving to the next or previous item starts where the VoiceOver cursor is, and
  typing in the rotor narrows the list.
- Expanding and collapsing are told to assistive technologies: `AXExpandedChanged` as WebKit
  posts it, and for outline rows the notifications of NSOutlineView.
- `accessibilityTitleUIElement` for a node labelled by exactly one other node.
- The `AXInvalid` attribute.
- A heading's level is its value, so VoiceOver says "heading level 2".
- The `accesskit_macos` forwarding shim, for `[patch.crates-io]` under `accesskit_winit`.
- The crate is empty on other systems, so a workspace or program that has it builds everywhere.
- Lives in the [nexaccess](https://github.com/thirawat27/nexaccess) repository, next to the Linux
  adapter, and is released with the same `vX.Y.Z` tags.

### Fixed
- Headings have the role `AXHeading`. Upstream gives them `Heading`, which VoiceOver doesn't know,
  so it said "Heading" and never the level.
- Landmarks say what they are ("Site navigation"); VoiceOver called them all "group".
- `AXInvalid`, `AXBrailleLabel`, `AXBrailleRoleDescription` and `AXDOMIdentifier` are listed in
  the attribute names. Upstream answers for them but never lists them, so assistive technologies,
  which read the names first, never asked.
