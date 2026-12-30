# nexaccess-macos

The macOS (NSAccessibility) adapter for [AccessKit](https://accesskit.dev/) programs, with more of
NSAccessibility than `accesskit_macos`, for VoiceOver, Voice Control, Zoom and the other assistive
technologies of macOS:

- tables with rows, columns, cells at a column and row, spans and headers, and column objects;
- trees as outlines, with every visible row, disclosure and levels;
- expand and collapse, and notifications when they change;
- custom actions in the VoiceOver actions menu;
- custom rotors for headings, links, landmarks and form controls;
- headings with their level, landmarks that say what they are;
- searches for headings, links, tables and the like in web content;
- the language of every element, for the voice of VoiceOver;
- native views next to the AccessKit elements;
- `accessibilityTitleUIElement` from `labelled_by`, and `AXInvalid`.

It is a fork of `accesskit_macos` 0.27.3 with the same Rust API: use `nexaccess_macos::Adapter`
or `nexaccess_macos::SubclassingAdapter` where you would use the `accesskit_macos` ones. To use it
under `accesskit_winit`, egui or anything else that depends on `accesskit_macos`, see the
[README of the repository](https://github.com/thirawat27/nexaccess#macos).

Not affiliated with or endorsed by the AccessKit project.

## Known issues

- VoiceOver doesn't say "invalid data" for an invalid text field outside web content.
- Pressing an expandable button doesn't announce the new state at once.
- VoiceOver doesn't say the number of rows and columns of a table.
- A polite announcement of a live region is dropped if VoiceOver is speaking; `Live::Assertive`
  interrupts instead (from upstream,
  [AccessKit#852](https://github.com/AccessKit/accesskit/issues/852)).
- The selected state of ListBox items is not reported (from upstream,
  [AccessKit#520](https://github.com/AccessKit/accesskit/issues/520)).
