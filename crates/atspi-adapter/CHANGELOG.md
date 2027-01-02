# Changelog

All notable changes to the nexaccess packages are recorded here. The changelogs of the upstream
releases that nexaccess was forked from are kept as `CHANGELOG-upstream.md` in the
AccessKit-derived packages.

## nexaccess-unix 0.3.16 - unreleased

`nexaccess-unix` 0.3.16, with `nexaccess-atspi-adapter` 0.6.7, `nexaccess-atspi` 0.5.7,
`nexaccess-atspi-common` 0.4.6, `nexaccess-atspi-connection` 0.4.7, `nexaccess-atspi-proxies` 0.5.5
and `nexaccess-winit` 0.1.2, which has `nexaccess-windows` on Windows.
`cargo update` gives an application the new versions. Nothing in the API is changed. To go back, use
the tag `nexaccess-unix-v0.3.15`.

### Added
- On Windows `nexaccess-winit` has [`nexaccess-windows`](https://github.com/thirawat27/nexaccess/tree/main/crates/windows)
  instead of `accesskit_windows`: tables, scrolling, headings, landmarks and more for screen readers,
  and fixes. Its [changelog](https://github.com/thirawat27/nexaccess/blob/main/crates/windows/CHANGELOG.md)
  lists them. To go back, use `nexaccess-winit` 0.1.1.

### Fixed
- An application that runs while the accessibility bus or its registry ends and starts again is there
  for screen readers again. Until now it had to be restarted. `accesskit_unix` 0.24.2 does the same.
- If the accessibility bus can't be reached when accessibility is turned on, it is looked for again,
  after a second at first and then up to every minute. Until now that was never done.
- An application no longer stays away from screen readers for good if the state of accessibility can't
  be read once.
- An application no longer connects anew, without its windows, if it hears again that accessibility
  is turned on.
- An application no longer panics if the focus is on a node that is not in the tree, for example
  because it was removed or a list has scrolled it away. The root has the focus then (AccessKit #587).
- For assistive technologies: an `AccessibilityConnection` goes on hearing events when the registry of
  the accessibility bus ends and another one starts. It registers for them again, as libatspi does.
  Until now it heard nothing more. That needs the feature `p2p` or `wrappers`; both are on by default.
- `EventListenerRegisteredEvent` can be made from the signal of at-spi2-core 2.55 and later, which has
  the wanted properties too. It was an error. They are not kept.
- `EventListenerEvents`, and with it `Event`, checks the body of these signals, as the events
  themselves do.
- `event_stream` leaves out the signal `Ready`, which applications with at-spi2-atk send when they
  start, such as those of GTK 3. It was an error, which ended the loop of clients that read
  `while let Some(Ok(event))`.

### Documentation
- The READMEs are guides now: which package to take, programs to start from, and what to look at if
  something goes wrong. All of the API of `nexaccess-atspi-common`, `nexaccess-atspi-proxies` and
  `nexaccess-winit` is documented, and the adapters have a page about the crate.

## nexaccess-unix 0.3.15 - 2027-01-01

`nexaccess-unix` 0.3.15, with `nexaccess-atspi-adapter` 0.6.6, `nexaccess-atspi` 0.5.6,
`nexaccess-atspi-common` 0.4.5, `nexaccess-atspi-connection` 0.4.6 and `nexaccess-atspi-proxies`
0.5.4. `cargo update` gives an application the new versions. Nothing in the API is changed. To go
back, use the tag `nexaccess-unix-v0.3.14`.

### Security
- Needs zbus 6.12. With an older one, a service that registers or removes an object while it answers a
  call can wait for itself forever, and then answers nothing more (RUSTSEC-2026-0752).

## nexaccess-winit 0.1.1 - 2027-01-01

`nexaccess-winit` 0.1.1. The other packages are unchanged. Nothing in the API is changed.

### Fixed
- On iOS the window of a program with a `UIApplicationSceneManifest` is put into its scene. winit 0.30
  doesn't do that, and the screen stayed black. Programs that are built with the SDK of iOS 27 don't
  start without the manifest. The [README](https://github.com/thirawat27/nexaccess/blob/main/crates/winit/README.md#ios)
  says what belongs into the `Info.plist`. Tried in the simulators of iPhone and iPad, not on a device.
- On iOS Cmd+V reaches the program. UIKit asks the view to paste, which that of winit can't, and nothing
  happened. Now the text comes as if it was typed, in `WindowEvent::KeyboardInput`, with its lines
  joined by spaces. Not tried yet.

## nexaccess-unix 0.3.14 - 2026-12-31

`nexaccess-unix` 0.3.14, with `nexaccess-atspi-adapter` 0.6.5. The other packages are unchanged.
`cargo update` gives an application the new versions. Nothing in the API is changed. To go back, use
the tag `nexaccess-unix-v0.3.13`.

### Added
- A window `Embeds` the documents that are shown in it, and they are `EmbeddedBy` it, as in Firefox
  and Chromium. Orca looks for the document of a browser that way (AccessKit #778).

### Changed
- Orca no longer speaks every change of the name of the row, cell, tree item or list box option that
  has the focus, for example one that shows the progress of a download. What is `live` is still
  announced. These nodes have the state `Transient`, so that libatspi asks for the name each time
  instead of keeping it (AccessKit #934).
- A splitter with a number that can have the focus is a `SplitPane` instead of a `Separator`. Orca
  speaks its value when it is moved, which it doesn't for a separator (AccessKit #935).
- Faster, with the same events and answers; the times are against this version without it. What is on
  the bus is found once per update, from the parent down: when all 5 000 items of a list move, 31 ms
  instead of 64 ms, and 100 hit tests there take 46 ms instead of 515 ms. Questions about a text no
  longer go through all of it: in 5 000 lines, 100 words take 0.02 ms instead of 28 ms, and the
  attributes 50 times 0.02 ms instead of 181 ms. Moving the caret there takes 0.8 ms instead of
  3.4 ms, as only what the change can have touched is compared. An application with 2 000 items is on the bus after
  45 ms instead of 61 ms.

### Fixed
- `ChildrenChanged` events tell which children come and go when a node is hidden or shown, or is in a
  plain container (from AccessKit pull request 568), and what is scrolled into sight in a node that
  clips its children is on the bus. To find it, a scrolled list is compared with what it was: 0.2 ms
  for 1 000 items and 3 ms for 5 000, if all of them are in the tree.
- What is in a plain container that is out of sight is not on the bus either.
- When a plain container that has the focus moves in a node that clips its children, what is beside it
  comes to the bus with it.
- What has the focus is on the bus from the start, and in `GetItems`, also if it is in something that
  is hidden or out of sight, as it already was after an update. Events are sent for it. It is also
  taken off the bus with the application's window; until now it was left there.
- What is in the node with the focus leaves the bus when what that node is in is hidden, comes back
  when it is shown, and stays when a plain container around it gets the focus.
- A window that is hidden stays on the bus, as it is still a child of the application.
- An item of a live region, for example of a log, is not announced again when it is scrolled back
  into sight.
- No `SelectionChanged` is sent for a container that has just been added or shown. Orca takes only
  one of several at once, which could be the wrong one (AccessKit #667).

## nexaccess-unix 0.3.13 - 2026-12-30

`nexaccess-unix` 0.3.13, with `nexaccess-atspi-adapter` 0.6.4, `nexaccess-atspi` 0.5.5,
`nexaccess-atspi-common` 0.4.4, `nexaccess-atspi-connection` 0.4.5 and `nexaccess-atspi-proxies`
0.5.3. `cargo update` gives an application the new versions. Nothing in the API is changed. To go
back, use the tag `nexaccess-unix-v0.3.12`.

### Security
- Needs zbus 6.11.1. With an older one, a message of an unknown type cuts a peer-to-peer connection
  off (GHSA-v9rf-3vmw-55xv), and an invalid message of another program the connection to the bus.

### Fixed
- An application no longer panics if `labelled_by` has a node that is not in the tree, for example
  because it was removed. That node is left out of the name (AccessKit #937).
- A point outside of a node that clips its children finds none of them, so that a mouse review
  doesn't read what is scrolled out of sight (AccessKit #848).
- A grid tells which of its rows are selected, and when that changes (AccessKit #932).
- If the selections of several containers change together, the event of the one with the focus
  comes first. Orca follows the first one, and the order was random (AccessKit #936).
- `nexaccess-atspi-common`: the registry strings of `CharWidthChangedEvent` and `UUshadeEvent` have
  the names of their signals, `terminal:charwidth-changed` and `window:u-ushade`. Registering for them
  had no effect (atspi #410).
- `nexaccess-atspi-common`: a change of a table's caption, header or summary that comes as an object
  or a number is a `Property::Other`. It was an error (atspi #409).
- `nexaccess-atspi-common`: `CacheEvents` and `Event` refuse a `RemoveAccessible` with a wrong body,
  as `RemoveAccessibleEvent` does (atspi #407).
- `nexaccess-atspi-common`: the error for a signal that no event matches names the signal (atspi
  #400).

## nexaccess-winit 0.1.0 - 2026-12-29

`nexaccess-winit` 0.1.0, a new package. The others are unchanged.

### Added
- `nexaccess-winit`, a fork of `accesskit_winit` 0.34.3 with the same API and features, on
  `nexaccess-unix` and `nexaccess-macos`. A program that uses winit gets both without a
  `[patch.crates-io]` and without `unsafe` code of its own: it changes the dependency and the name in
  its `use` lines. Not tried with VoiceOver yet.

## nexaccess-unix 0.3.12 - 2026-12-28

`nexaccess-unix` 0.3.12, with `nexaccess-atspi-adapter` 0.6.3, `nexaccess-atspi` 0.5.4,
`nexaccess-atspi-common` 0.4.3, `nexaccess-atspi-connection` 0.4.4 and `nexaccess-atspi-proxies`
0.5.2. `cargo update` gives an application the new versions. Nothing in the API is changed. To go
back, use the tag `nexaccess-unix-v0.3.11`.

### Security
- Needs zbus 6.9. With an older one, a message with a header field that zbus doesn't know cuts the
  program off from the bus (RUSTSEC-2026-0724), so that a screen reader no longer reads it.

### Changed
- Typing in a long text takes less time, because only the lines that changed are compared (AccessKit
  #929): 0.2 ms instead of 0.3 ms for a key press in 1 000 lines, and about 4 ms instead of 7 ms in
  10 000, where it varies.
- If one of several equal lines next to each other is added or removed, the `TextChanged` event says
  which one it was, instead of the last of them. The text that a screen reader has afterwards is the
  same.

## nexaccess-unix 0.3.11 - 2026-12-22

`nexaccess-unix` 0.3.11. The other packages are unchanged; `cargo update` gives an application the
new version. Nothing in the API is changed.

### Fixed
- An application answers a screen reader that asks about it as soon as the registry announces it.
  It announced itself before it had its `Accessible` and `Cache` interfaces, so such a call could
  fail with `UnknownInterface`. `accesskit_unix` 0.24.2 does the same.

## nexaccess-unix 0.3.10 - 2026-12-22

`nexaccess-unix` 0.3.10. The other packages are unchanged. Nothing in the API is changed.

### Changed
- Needs `nexaccess-atspi-adapter` 0.6.2, so that an application that patches `accesskit_unix` with
  the tag of this version has its fixes for Orca too: the text of headings, the value of combo boxes,
  and spelling and grammar errors.

## nexaccess-atspi-adapter 0.6.2 - 2026-12-22

`nexaccess-atspi-adapter` 0.6.2. The other packages for Linux are unchanged; `cargo update` gives an
application the new version. Nothing in the API is changed.

### Fixed
- Orca can read a heading by character and word. A heading or a subtitle with text runs has the
  `Text` interface (AccessKit #854).
- Orca reads the value of a combo box whose text is not in a text field, and is told when it
  changes. It is in the attribute `valuetext` (AccessKit #824). Orca 51 says the new value at once.
  Orca 48 says it only when the combo box gets the focus again: it leaves out changes of a value that
  is not a number.

### Added
- Spelling and grammar errors are the text attribute `invalid`, `spelling` or `grammar`, and a run of
  attributes ends where an error does (from AccessKit commit `af860fa`).

## nexaccess-unix 0.3.9 - 2026-12-19

`nexaccess-unix` 0.3.9. The other packages are unchanged; `cargo update` gives an application the
new version. Nothing in the API is changed.

### Fixed
- Odilia reads applications that use `nexaccess-unix`. They had no `HelpText`, and Odilia skips an
  object if it cannot read that property. It is empty, as AccessKit has no help text.

### Added
- What else screen readers ask for and got an error: `GetPosition` and `GetSize` of Component,
  `GetCharacterAtOffset` and `GetDefaultAttributeSet` of Text, and `GetAttributes` and
  `GetLocalizedRoleName` of the application itself.

## nexaccess-atspi 0.5.3 - 2026-12-19

`nexaccess-atspi` 0.5.3, which brings `nexaccess-atspi-connection` 0.4.3. The other packages are
unchanged; `cargo update` gives an application the new versions. Nothing in the API is changed.

### Fixed
- `AccessibilityConnection::new` and `from_address` can be used in `tokio::spawn` again, as with
  `atspi-connection`. Their futures were not `Send`, so that did not compile.
- `AccessibilityConnection::new` and `from_address` no longer wait forever if more than 64 names on
  the bus come, go or change their owner while they look for applications. Connecting takes as long
  as before.

## nexaccess-atspi 0.5.2 - 2026-12-19

`nexaccess-atspi` 0.5.2, which brings `nexaccess-atspi-common` 0.4.2 and
`nexaccess-atspi-connection` 0.4.2. The other packages are unchanged; `cargo update` gives an
application the new versions. Nothing in the API is changed.

### Fixed
- `nexaccess-atspi-common`: an `ObjectMatchRule` with an interface that is not in `Interface` is an
  error again. 0.4.1 left the interface out, and such a rule could match objects that nobody asked
  for. `nexaccess-unix` reads rules in its own way and was not affected.
- `nexaccess-atspi-common`: a state that is not in `State` no longer makes everything that came with
  it unreadable, such as the whole cache of an application. It is left out of the `StateSet`. In an
  `ObjectMatchRule` it is still an error, and so it is for `StateSet::from_bits`.
- `nexaccess-atspi-connection`: events that nobody reads take about 65 MB of memory at most, room
  for some 100 000. With 0.4.1, 400 000 of them took 272 MB, and after a million every call waited
  forever. If there are more, the oldest are dropped, and the `tracing` feature logs a warning.
  Reading events is as fast as before.
- `nexaccess-atspi-connection`: an application that takes a well-known name while it is still being
  reached directly can be found by that name. Before, the name was missed for good.

## nexaccess-atspi 0.5.1 - 2026-12-19

`nexaccess-atspi` 0.5.1, which brings `nexaccess-atspi-common` 0.4.1, `nexaccess-atspi-proxies`
0.5.1 and `nexaccess-atspi-connection` 0.4.1, and `nexaccess-atspi-adapter` 0.6.1. The adapters
`nexaccess-unix` and `nexaccess-macos` are unchanged; `cargo update` gives an application the new
versions of the others. Nothing in the API is changed. Times are medians.

### Fixed
- `nexaccess-atspi-connection`: with more than 64 messages waiting in `event_stream`, every call on
  the connection waited forever, because its answer was behind them. A client that asks an object
  for its name because of an event ran into this when many events came at once. Now about a million
  can wait, and with 20 000 waiting a call is answered in 0.4 ms.
- `nexaccess-atspi-common`: an interface that is not in `Interface`, or a number that is not in
  `Role` or `RelationType`, no longer makes everything that came with it unreadable, such as all
  interfaces of an object or the whole cache of an application. Such an interface is left out, the
  role is `Role::Invalid` and the relation `RelationType::Null`.

### Changed
- `nexaccess-atspi-adapter`: reading a text of 10 000 lines by paragraph takes less than 0.001 ms
  for each instead of 4.8 ms, and by sentence 0.001 ms instead of 6.6 ms. The first one after a
  change of the text takes 1 ms.
- `search::Search` asks up to 64 objects at the same time where it goes through them itself. All
  headings among 2 041 objects take 85 ms instead of 1 200 ms, the next one, 50 objects away,
  8.6 ms instead of 31 ms, and the previous one 6 ms instead of 31 ms. With a limit it starts with
  one object and doubles that, so a result two objects away takes 1.4 ms instead of 1.2 ms.
- `search::Search` asks an object for its state and children only if its `ChildCount` is not 0.
- `RegistryProxy::find_by_name` and `find_by_name_with` ask all applications at the same time:
  1.1 ms instead of 8 ms for 40 applications, and 6.4 ms instead of 216 ms if each takes 5 ms to
  answer. The predicate is still called for one after the other, in their order.

## 0.3.8 - 2026-12-19

`nexaccess-unix` 0.3.8, with the same code as 0.3.7. The other packages are unchanged.

### Changed
- The tags of the repository say which package they are of: `nexaccess-unix-v0.3.8` and
  `nexaccess-macos-v0.5.0`, where they were `v0.3.7` and `v0.5.0`. The old names are gone, so a
  `[patch.crates-io]` with one of them needs the new name. The README shows the new ones.

## 0.3.7 - 2026-12-19

`nexaccess-atspi-common` 0.4.0, `nexaccess-atspi-proxies` 0.5.0, `nexaccess-atspi-connection`
0.4.0, `nexaccess-atspi` 0.5.0, `nexaccess-atspi-adapter` 0.6.0 and `nexaccess-unix` 0.3.7. The
last two only take the new versions; `nexaccess-macos` is unchanged.

### Fixed
- `nexaccess-atspi-common`: an object whose application goes by a well-known name, as the web
  process of WebKitGTK does in Flatpak, could not be read, and neither could the whole list of
  children it was in (atspi #349). **This is a breaking change:** the `name` of an `ObjectRef` is
  a `BusName` instead of a `UniqueName`. See below.
- `nexaccess-atspi-connection`: an application that the registry lists by a well-known name
  becomes a peer.
- `nexaccess-atspi-common`: the documentation also builds on Windows.

### Added
- `nexaccess-atspi-proxies`: `search::Search` finds all matches, the next or the previous ones. It
  lets the application search if that has the `Collection` interface, and goes through the objects
  one by one if not, or if it only says that it has.
- `nexaccess-atspi-proxies`: `uncached::object` and `uncached::builder` make proxies that do not
  cache properties, which many applications do not support.
- `nexaccess-atspi-common`: `ObjectRef::unique_name` and `ObjectRefOwned::unique_name`.
- `nexaccess-atspi-common`: `AtspiError::source` gives the error behind an error.
- As in the coming atspi 0.15: `RoleSet`, `Role::LAST_VARIANT` and `ACCESSIBLE_ROOT_PATH` in
  `nexaccess-atspi-common`; `RegistryProxy::find_by_name` and `find_by_name_with`, and
  `Proxies::interfaces`, in `nexaccess-atspi-proxies`. `ObjectMatchRule::roles` stays a list; the
  builder takes a `RoleSet` with `role_set`.
- `nexaccess-atspi`: the examples `focus`, `headings` and `tree`.

### Moving to the new `ObjectRef`
Code that passes an `ObjectRef` on, or uses `name_as_str`, stays as it is. Where a `UniqueName` is
needed:

```rust
// before
let name: Option<&UniqueName> = object.name();
// after; None for a well-known name
let name: Option<&UniqueName> = object.unique_name();
```

Where any name will do, such as for the destination of a proxy, `name()` is now a `BusName`
already, so a `BusName::from(...)` around it can go. `try_from_bus_name_and_path` takes every name.
An event always has a unique name as its sender; `sender()` panics for one that was made by hand
from an object with a well-known name, as it did for the null object.

## 0.5.0 - 2026-12-18

`nexaccess-macos` 0.5.0, whose changes are in [crates/macos/CHANGELOG.md](crates/macos/CHANGELOG.md):
it is built on objc2 0.6, objc2-foundation 0.3 and objc2-app-kit 0.3. The re-exported `NSArray`,
`NSObject` and `NSPoint` are the objc2-foundation 0.3 types, so this is a breaking change. The
other packages are unchanged.

## 0.3.6 - 2026-12-18

`nexaccess-atspi-proxies` 0.4.1 and `nexaccess-unix` 0.3.6, which only takes the version of the
release. The other packages are unchanged. Checked against the at-spi2-core 2.56 registry; nothing
in the API is removed or changed.

### Fixed
- `nexaccess-atspi-proxies`: `register_keystroke_listener` sends the event types as a list (`au`),
  which the registry refuses; the new `register_keystroke_listener_types` sends them as the set of
  bits it takes (`u`), and the old method is deprecated.
- `nexaccess-atspi-proxies`: a keystroke listener could not take the events the registry sends it,
  `(uiuuisb)`, with `DeviceEvent`, `(uiiiisb)`. The new `ReceivedDeviceEvent` has that shape.
  `DeviceEvent` stays as it is, since `NotifyListenersSync` and `NotifyListenersAsync` take only
  signed `hw_code` and `modifiers`, whatever the registry's introspection data says.

### Added
- `nexaccess-atspi-proxies`: `get_keystroke_listeners`, with `KeystrokeListener`.

### Deprecated
- `nexaccess-atspi-proxies`: `register_device_event_listener` and
  `deregister_device_event_listener`. The registry no longer has these methods and does not answer
  them, so a call waits until the bus gives up.

## 0.3.5 - 2026-12-18

`nexaccess-atspi-common` 0.3.0, `nexaccess-atspi-proxies` 0.4.0, `nexaccess-atspi-connection`
0.3.0, `nexaccess-atspi` 0.4.0, `nexaccess-atspi-adapter` 0.5.0 and `nexaccess-unix` 0.3.5.
`nexaccess-macos` is unchanged.

### Fixed
- `nexaccess-atspi-common`: the role of a switch (130, at-spi2-core 2.56, which GTK 4 uses for
  `GtkSwitch`) could not be read: `GetRole` and the `accessible-role` property gave an error
  instead of a role. `Role` has the new variant `Switch` (atspi #356); as `Role` can be matched
  exhaustively, that is a breaking change, so the packages that hand out its types have new
  minor versions. Nothing else in their API changed. `nexaccess-unix` hands none of them out,
  and the adapter still says `toggle button` for a switch, which older screen readers know.

## 0.3.4 - 2026-12-18

`nexaccess-unix` 0.3.4, `nexaccess-atspi-adapter` 0.4.1 and `nexaccess-atspi-connection` 0.2.2.
The other packages are unchanged. Speed only: the public API is the same.

### Changed
- `nexaccess-unix`: needs `nexaccess-atspi-adapter` 0.4.1, so that it has the changes below.
- `nexaccess-atspi-adapter`: a screen reader that goes through a long list one child at a time,
  asking for each child and its place, no longer takes time that grows with the square of its
  length: for 20 000 items, 1.7 ms instead of 20 s. The children of a node are kept until the
  tree changes, and finding them no longer walks up through every ancestor for each child.
  Adding to a list of 20 000 takes about 3 ms instead of 12 ms (`bench_updates`); the new
  `bench_queries` example measures the queries.
- `nexaccess-atspi-connection`: the applications that are there when a connection is made are
  reached at the same time, so ones that do not answer hold it up for one second in all, not
  one second each.
- `nexaccess-atspi-adapter`: in a deep document, finding every heading through `Collection`
  takes 3.5 ms instead of 42 ms (26 001 nodes, the new `bench_collection` example), and making
  the adapter 30 ms instead of 210 ms. Whether a node is kept is now worked out once on the way
  down instead of again for each ancestor, also for a node's parent and its actions.
  `is_child_selected`, `select_child` and `deselect_child` use the children that are kept, so
  asking for every item of a list of 20 000 takes 5 ms instead of 20 s.
- `nexaccess-atspi-connection`: an application that appears while others do not answer becomes
  a peer at once, not after them (5.7 ms instead of 3 s behind three); one that leaves while
  it is being reached does not become a peer. Looking up a unique name asks the bus for the
  owners of all well-known names at the same time: 21 ms instead of 144 ms with 1 000 names.

## 0.4.1 - 2026-12-17

`nexaccess-unix` 0.3.3, `nexaccess-atspi-adapter` 0.4.0, `nexaccess-atspi-common` 0.2.2,
`nexaccess-atspi-connection` 0.2.1 and `nexaccess-macos` 0.4.1, whose changes are in
[crates/macos/CHANGELOG.md](crates/macos/CHANGELOG.md). The other packages are unchanged.

### Added
- `nexaccess-atspi-adapter`, `nexaccess-unix`: `object:text-attributes-changed` is sent when text
  gets another look, such as bold or a spelling mark, without being changed. From AccessKit
  (c186b6f). `ObjectEvent` has the new variant `TextAttributesChanged`, so the version of the
  adapter is 0.4.0.
- `nexaccess-atspi-adapter`: the current item of a set (`aria_current`) has the state `ACTIVE`
  (AccessKit #865).

### Fixed
- `nexaccess-atspi-adapter`: reading by paragraph or by sentence never returned, and the program
  hung, if the text had a run without text before the position, such as that of a page break.
- `nexaccess-atspi-adapter`: an item that says how large its set is has that as `setsize`; it was
  ignored in favour of a count of the container (AccessKit #875).
- `nexaccess-atspi-adapter`: the largest possible position, level, row or column index no longer
  panics in a debug build (AccessKit #869).
- `nexaccess-atspi-common`: reading an object reference with a null path or an empty name panicked;
  it is now the null reference, or an error.
- `nexaccess-atspi-common`: `ChildrenChanged` events are sent with `add` and `remove`, as AT-SPI
  has it, not `insert` and `delete`; the match rule of the document `Reload` event names that
  event; `object_ref()` of an event with a null path keeps the sender.
- `nexaccess-atspi-connection`: an application that has a peer-to-peer socket but does not answer
  on it no longer holds up the others; it is left out after a second (atspi #381).

### Changed
- The lock files have the newest compatible releases, among them zruntime 0.2.5 and tokio 1.54.2.
  `nexaccess-atspi-adapter` no longer depends on `phf`.

## 0.4.0 - 2026-12-13

### Added
- `nexaccess-macos` 0.4.0, the macOS adapter: a fork of `accesskit_macos` 0.27.3 with tables,
  outlines, expand and collapse, custom actions, custom rotors, headings and landmarks for
  VoiceOver, and the `accesskit_macos` shim for `[patch.crates-io]`. Its own changelog is
  [crates/macos/CHANGELOG.md](crates/macos/CHANGELOG.md).

The other packages are unchanged; `nexaccess-macos-v0.4.0` is the tag to patch both adapters from.

## 0.3.2 - 2026-12-12

`nexaccess-unix` 0.3.2 and `nexaccess-atspi-adapter` 0.3.1. `nexaccess-unix` itself is
unchanged; it asks for the new adapter.

### Changed
- `nexaccess-atspi-adapter`: the relations of nodes are kept between updates that change no
  relation, so a screen reader that asks for the relations of the focus after each key press no
  longer has the whole tree walked each time. The links of a text are kept until the tree
  changes, so listing the links of a long page no longer takes time that grows with the square
  of their number.

### Fixed
- `nexaccess-atspi-adapter`: `GetLinkIndex` at a negative offset returns -1, as AT-SPI asks,
  instead of an error.

## 0.3.1 - 2026-12-11

`nexaccess-unix` 0.3.1, `nexaccess-atspi` and `nexaccess-atspi-proxies` 0.3.0,
`nexaccess-atspi-connection` 0.2.0 and `nexaccess-atspi-common` 0.2.1. `nexaccess-unix` itself is
unchanged, and so is `nexaccess-atspi-adapter`, which stays at 0.3.0.

### Changed
- `nexaccess-atspi-proxies`: `SocketProxy::embedded` takes a `&str` instead of an `ObjectPath`.

### Fixed
- `nexaccess-atspi-common`: events whose body is one structure were refused with
  `AtspiError::SignatureMatch`, among them the `AddAccessible` and `RemoveAccessible` signals of
  applications that use `nexaccess-unix`.
- `nexaccess-atspi-proxies`: `SocketProxy::embedded` failed, because it sent the path as an object
  path and not as the string that AT-SPI asks for.

## 0.3.0 - 2026-12-11

`nexaccess-unix` and `nexaccess-atspi-adapter` 0.3.0, `nexaccess-atspi`, `nexaccess-atspi-common`
and `nexaccess-atspi-proxies` 0.2.0, and the new `nexaccess-atspi-connection` 0.1.0.

### Added
- `nexaccess-unix`: `set_clipboard`. With the clipboard of your program, assistive technologies
  can copy, cut and paste text. Passwords are never copied.
- The AT-SPI `Hypertext` interface: the links in a text and where they are.
- Text by sentence, by the rules of Unicode.
- Selecting all items of a container, clearing the selection, and selecting table columns. Rows
  whose cells can be selected but not the row itself can be selected too. AccessKit has no action
  for selecting, so this clicks the items; when not all of them can be clicked, it does nothing.
- The locale of documents and images.
- `nexaccess-atspi-connection`, forked from `atspi-connection` 0.14.0, and with it the
  `connection`, `p2p` and `tracing` features of `nexaccess-atspi`. `connection` and `p2p` are on by
  default, as upstream.

### Changed
- `nexaccess-atspi-proxies`: the Rust names are those of atspi-proxies 0.14: `n_actions`,
  `get_n_links`, `n_selected_children`, `n_columns`, `n_rows`, `n_selected_columns`,
  `n_selected_rows` and `get_n_selections` (they were `nactions`, `get_nlinks` and so on).

### Fixed
- `nexaccess-atspi-proxies`: `HyperlinkProxy::n_anchors` failed, because it expected a 16-bit
  number.
- Compared with `atspi-connection` 0.14.0: deregistering an event stops it from arriving; an
  application that gives up a name no longer makes the connection forget all the others; an
  application that does not answer no longer holds up connecting.

## 0.2.0 - 2026-12-11

`nexaccess-unix` 0.2.0, `nexaccess-atspi-adapter` 0.2.0 and `nexaccess-atspi-common` 0.1.2.
nexaccess is now a project of its own rather than a stand-in until upstream moves to zbus 6. The
Rust API of `nexaccess-unix` is still that of `accesskit_unix` 0.24.2.

### Added
- The AT-SPI `Table` and `TableCell` interfaces: rows, columns, spans, headers, caption, and
  selecting rows.
- The AT-SPI `Collection` interface, with which a screen reader finds "the next heading" in one
  call.
- Relations: besides `ControllerFor` also labels, descriptions, details, error messages, reading
  flow, groups, owned nodes and popups, with their counterparts (`LabelFor` and so on).
- Actions: besides `click` also expand, collapse, increment, decrement, context menu, tooltip,
  scrolling, and custom actions; access keys and shortcuts as key bindings.
- States: expandable, expanded, collapsed, invalid, has popup, has tooltip, supports
  autocompletion, visited, default.
- Attributes: heading level, landmark type (`xml-roles`), role description, current item, popup
  type, sort direction, live region, position in a table, and others.
- The `Locale` property, from the language of the node or its ancestors.
- `InsertText` and `DeleteText` of the `EditableText` interface.
- `cargo run -p nexaccess-unix --example demo` publishes a document to try a screen reader on.

### Changed
- Working out which children changed takes linear time. It was quadratic: adding one item to a
  list of 20 000 took about 150 ms, now about 9 ms.
- `DoAction` returns false for a node without actions; it used to send a click.

### Fixed
- `nexaccess-atspi-common`: the roles of an `ObjectMatchRule` are sent as a set of bits, as libatspi
  does. They were sent as a list of numbers, so that searches through `CollectionProxy` looked for
  the wrong roles. A `MatchType` can be read from the bus.

## 0.1.2 - 2026-12-10

- `nexaccess-unix` 0.1.2, `nexaccess-atspi-adapter` 0.1.1: dropping an adapter takes its nodes
  off the accessibility bus. They used to stay there, and in memory, until the program ended, so
  a program that opens and closes windows kept growing (AccessKit/accesskit#877, not fixed
  upstream yet).
- `nexaccess-unix` 0.1.2, `nexaccess-atspi-adapter` 0.1.1: the `Text` property of the AT-SPI
  Value interface, for sliders and progress bars whose value has a textual form (from upstream,
  AccessKit/accesskit#891).
- `nexaccess-atspi-proxies` 0.1.1: `nactions`, `get_nlinks`, `get_nselections`,
  `nselected_children`, `ncolumns`, `nrows`, `nselected_columns` and `nselected_rows` asked for
  D-Bus members that do not exist (`Nactions` instead of `NActions`). Fixed as in atspi 0.30;
  the Rust names are unchanged.

## 0.1.1 - 2026-12-09

- One line in `[patch.crates-io]` swaps `accesskit_unix` for nexaccess under
  `accesskit_winit` and `egui`/`eframe`: the forwarding shim is used straight from this git
  repository, and is empty on systems without AT-SPI. CI checks this on a new program.
- `nexaccess-atspi-common` 0.1.1: the D-Bus signature checks (`zbus-lockstep-macros`) are only
  built for its tests, not for programs that use it.
- `nexaccess-unix` 0.1.1: the crates.io page shows both ways to use it.

## 0.1.0 - 2026-12-09

First release of the fork. The five packages are the code of `accesskit_unix` 0.24.2,
`accesskit_atspi_common` 0.21.2, `atspi` 0.29.0, `atspi-common` 0.13.0 and `atspi-proxies`
0.13.0, renamed and ported to zbus 6.

### Changed
- Depend on `zbus` 6 instead of `zbus` 5, `zvariant` 5 and `zbus_names` 4, and on
  `zbus-lockstep` 0.8 instead of 0.5.
- Minimum Rust version 1.89.
- `nexaccess-atspi-common`: `AtspiError::ZBusNames` is gone; `zbus::Error` converts into
  `AtspiError::Zvariant`.
- `nexaccess-unix`: the `async-io` feature runs the connections on zbus's own runtime
  (`default-rt`), the `tokio` feature on Tokio. The public API is that of `accesskit_unix` 0.24.2.

### Removed
- `nexaccess-atspi`: the `connection`, `p2p` and `tracing` features (they need
  `atspi-connection`, which is not part of the fork).
