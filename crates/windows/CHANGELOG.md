# Changelog

All notable changes to nexaccess-windows are recorded here. The changelog of the upstream release it
was forked from is kept as `crates/windows/CHANGELOG-upstream.md`.

## 0.1.0 (unreleased)

The first version, from `accesskit_windows` 0.35.3, with the same Rust API. Not tried on Windows 10,
and not listened to with a screen reader yet. To go back, remove the patch line for
`accesskit_windows`, or use `nexaccess-winit` 0.1.1.

### Fixed
- On Windows 10 a program ended when a text field went away while NVDA was running: an event was sent
  for the field that was gone, and a question about it was answered with an error (AccessKit #931). An
  event that Windows doesn't take no longer ends the program either.
- NVDA said "unselected" and the old text when a text field lost the focus (AccessKit #920).
- Narrator called a window a region (AccessKit #938).
- Narrator read a minimum and maximum of 0 for a number that has none (AccessKit #939).
- A splitter was read-only, so that it couldn't be moved (AccessKit #866).
- A text range of another provider in the same process is refused. It was taken for one of ours, and
  memory was read that isn't ours (AccessKit #926).
- `SubclassingAdapter` takes its property off a window that is destroyed, and if it can't be installed.
  If something else has subclassed the window after it, that stays when the adapter is dropped
  (AccessKit #925).
- No panic if the focus is on a node that is not in the tree (the root has it then, AccessKit #587), if
  a relation names a node that is not in the tree (AccessKit #937), if the window goes away while a
  question is answered, or if a client sets a value that is not valid Unicode.
- What a scroll view clips is no longer found at a point outside of the view (AccessKit #848).
