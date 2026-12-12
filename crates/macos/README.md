# nexaccess-macos

The macOS (NSAccessibility) adapter for [AccessKit](https://accesskit.dev/) programs, with more of
NSAccessibility than `accesskit_macos`: tables, expand and collapse, custom actions, relations,
invalid input and heading levels, for VoiceOver.

It is a fork of `accesskit_macos` 0.27.3 with the same Rust API: use `nexaccess_macos::Adapter`
or `nexaccess_macos::SubclassingAdapter` where you would use the `accesskit_macos` ones. To use it
under `accesskit_winit`, egui or anything else that depends on `accesskit_macos`, see the
[README of the repository](https://github.com/thirawat27/nexaccess-macos#readme).

Not affiliated with or endorsed by the AccessKit project.

## Known issues

- The selected state of ListBox items is not reported (from upstream,
  [AccessKit#520](https://github.com/AccessKit/accesskit/issues/520)).
