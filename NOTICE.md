# NOTICE

nexaccess started as a fork of parts of two upstream projects and is maintained independently. It is not
affiliated with, sponsored by or endorsed by the AccessKit project, the Odilia project, or
the authors of either. The upstream names below are used only to say where the code comes from.

## What was forked

| nexaccess package          | Forked from (crates.io)        | Upstream repository and commit                                             | Upstream licence               |
|----------------------------|--------------------------------|----------------------------------------------------------------------------|--------------------------------|
| `nexaccess-unix`           | `accesskit_unix` 0.24.2        | https://github.com/AccessKit/accesskit `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8` (`adapters/unix`) | MIT OR Apache-2.0              |
| `nexaccess-atspi-adapter`  | `accesskit_atspi_common` 0.21.2| https://github.com/AccessKit/accesskit `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8` (`adapters/atspi-common`) | MIT OR Apache-2.0, parts BSD-3-Clause (Chromium) |
| `nexaccess-atspi`          | `atspi` 0.29.0                 | https://github.com/odilia-app/atspi `f486755b9bf993613f63a779133aafc54925004a` (`atspi`) | Apache-2.0 OR MIT              |
| `nexaccess-atspi-common`   | `atspi-common` 0.13.0          | https://github.com/odilia-app/atspi `f486755b9bf993613f63a779133aafc54925004a` (`atspi-common`) | Apache-2.0 OR MIT              |
| `nexaccess-atspi-connection` | `atspi-connection` 0.14.0    | https://github.com/odilia-app/atspi `7c3ce193accd9b48929c6c845afca9c6cf250710` (`atspi-connection`) | Apache-2.0 OR MIT              |
| `nexaccess-atspi-proxies`  | `atspi-proxies` 0.13.0         | https://github.com/odilia-app/atspi `f486755b9bf993613f63a779133aafc54925004a` (`atspi-proxies`) | Apache-2.0 OR MIT              |
| `nexaccess-macos`          | `accesskit_macos` 0.27.3       | https://github.com/AccessKit/accesskit `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8` (`adapters/macos`) | MIT OR Apache-2.0, parts BSD-3-Clause (Chromium) |
| `nexaccess-windows`        | `accesskit_windows` 0.35.3     | https://github.com/AccessKit/accesskit `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8` (`adapters/windows`) | MIT OR Apache-2.0, parts BSD-3-Clause (Chromium) |
| `nexaccess-winit`          | `accesskit_winit` 0.34.3       | https://github.com/AccessKit/accesskit `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8` (`adapters/winit`) | Apache-2.0                     |

The sources were taken from the published crates.io packages of the versions above. The shim
package `accesskit_unix` 0.24.2 under `shim/` is new code that only re-exports `nexaccess-unix`;
it is not meant to be published to crates.io (that name belongs to the AccessKit project) and is
used locally through `[patch.crates-io]`.

## Why

zbus 6 merged the `zvariant`, `zvariant_derive` and `zbus_names` crates into `zbus`, and the
standalone crates are no longer maintained (RUSTSEC-2026-0370, RUSTSEC-2026-0371,
RUSTSEC-2026-0372). The upstream releases above still depend on zbus 5 and those crates. This fork
ports them to zbus 6 so that a program using `accesskit_winit` on Linux no longer pulls them in.

`nexaccess-macos` and its shim `accesskit_macos` 0.27.3 have their own notice,
[crates/macos/NOTICE.md](crates/macos/NOTICE.md), which says what was changed in it and why. It
was developed in a repository of its own and merged into this one with its history.
`nexaccess-windows` and its shim `accesskit_windows` 0.35.3 have one too,
[crates/windows/NOTICE.md](crates/windows/NOTICE.md).

## What changed (Apache-2.0 section 4(b) notice)

Every source file that differs from its upstream copy carries a comment saying that it was
modified for nexaccess. In summary:

All packages
- Renamed the packages (`nexaccess-*`). Inside the code the crates are still reached under their
  upstream names (`atspi`, `atspi_common`, `atspi_proxies`, `accesskit_atspi_common`) through
  Cargo dependency renaming, which keeps the diff small.
- New version line, starting at 0.1.0. Minimum Rust version 1.89 (that of zbus 6).
- `zvariant::*` and `zbus_names::*` paths now point at their zbus 6 homes: the wire types at the
  `zbus` root (`Value` became `Variant`, `OwnedValue` became `OwnedVariant`; the code imports
  them under the old names), the codec items under `zbus::wire`, the bus names under `zbus::names`.

`nexaccess-atspi-common`
- Depends on `zbus` 6 (without default features) instead of `zvariant` 5 and `zbus_names` 4; the
  `zbus` feature now turns on `zbus/core` (messages) instead of the optional zbus 5 dependency.
- `zbus-lockstep` and `zbus-lockstep-macros` 0.5 → 0.8 (the releases built on zbus 6).
- `AtspiError`: zbus 6 has one error type, so the `ZBusNames` variant is gone and `zbus::Error`
  converts into the `Zvariant` variant (it used to convert into `Zbus(String)`).
- `Body::deserialize_unchecked` → `Body::deserialize_ignore_signature` (renamed in zbus 6).
- Message builders report their errors from `build()` in zbus 6, so the `?`/`unwrap()` after
  `Message::signal`, `method_call` and `sender` were removed.
- Dropped the dev-dependency on `atspi-connection`.
- `ObjectMatchRule` writes and reads its roles as a set of bits, and `MatchType` is read as a number.
- The body of an event may also be one structure that contains the fields, which zbus 6 tells apart
  from a list of fields. The idea is from https://github.com/odilia-app/atspi/pull/391.
- An `ObjectRef` can have a well-known name, and `AtspiError` gives the error behind it.
- New file `role_set.rs`: `RoleSet` from https://github.com/odilia-app/atspi/pull/358.
- `Role::Switch` (130, at-spi2-core 2.56), as in https://github.com/odilia-app/atspi/pull/356.
- Interfaces, roles, relations and states that are not known do not make what they came with
  unreadable. In an `ObjectMatchRule` they are an error.
- The registry strings of `CharWidthChangedEvent` and `UUshadeEvent` name their signals, table
  properties that are not strings are a `Property::Other`, and `CacheEvents` checks the body of
  `RemoveAccessible`.
- `EventListenerRegisteredEvent` also takes the body of at-spi2-core 2.55 and later, and
  `EventListenerEvents` checks the bodies.
- Documentation for the types that had none.

`nexaccess-atspi-proxies`
- zbus 6 with the `proxy` feature instead of zbus 5 with `async-io`.
- The D-Bus names of members that start with `N` (`NActions`, `GetNLinks`, ...) are spelled out,
  and their Rust names are `n_actions`, `get_n_links` and so on, as in atspi-proxies 0.14.0.
- `HyperlinkProxy::n_anchors` is an `i32`, which is what libatspi and applications send.
- `SocketProxy::embedded` sends the path as a string, as `Socket.xml` says.
- `DeviceEventController` follows the at-spi2-core 2.56 registry: `register_keystroke_listener_types`
  sends the event types as bits, `get_keystroke_listeners` is added, the keystroke listener's
  events are `ReceivedDeviceEvent`, and the device event listener methods are deprecated.
- New files `search.rs`, `concurrent.rs` and `uncached.rs`: searching with or without the Collection interface, and
  proxies that do not cache properties.
- `RegistryProxy::find_by_name` and `find_by_name_with`, from
  https://github.com/odilia-app/atspi/pull/329, and `Proxies::interfaces`.
- Documentation for the types that had none.

`nexaccess-atspi`
- The same features as `atspi` 0.30.0; the connection is `nexaccess-atspi-connection`.

`nexaccess-atspi-connection`
- zbus 6, which runs its connections itself, so tasks run on Tokio or on zbus's own runtime
  instead of on the executor of the connection.
- `p2p.rs` is rewritten with the same public API: peers are looked for without holding up the
  connection, an application that does not answer is left out, and a well-known name that goes
  away no longer takes the other peers with it.
- `remove_match_rule` removes the rule; upstream it added it again.
- Calls are answered while many events wait in `event_stream`: a task takes them off the
  connection (new files `event_stream.rs` and `listener.rs`), up to 64 MiB of them. The signal
  `Ready` of the cache is left out.
- New file `registrations.rs`: a new registry is told again which events are wanted.

`nexaccess-atspi-adapter`
- `zvariant` 5 → `zbus` 6 wire types; depends on `nexaccess-atspi-common`.
- Dropping the adapter unregisters the interfaces of its nodes.
- `value_text`, from AccessKit commit `f0a9cb9` (the `Text` property of the Value interface in
  `nexaccess-unix`).

- New files `collection.rs`, `derived.rs`, `editing.rs`, `node_actions.rs`, `node_attributes.rs`,
  `relations.rs` and `table.rs`: what the Table, TableCell and Collection interfaces answer,
  relations in both directions, all actions, more states and attributes, locale, and inserting and
  deleting text. `node.rs`, `adapter.rs` and `context.rs` call them.
- New files `hypertext.rs` and `multi_selection.rs`: links in text, and selecting all items, rows
  or columns.
- New file `paragraphs.rs`: text by sentence (with `unicode-segmentation`) and by paragraph, which
  no longer uses the search of `accesskit_consumer` that does not end if it meets a text run
  without text.
- `TextAttributesChanged` events, from AccessKit commit `c186b6f`; `text_attributes.rs` is that
  of the commit, with the neighbours of a text run found through the public API of
  `accesskit_consumer` 0.39. `phf` is no longer needed.
- Spelling and grammar errors as the text attribute `invalid`, after AccessKit commit `af860fa`,
  found through the public API of `accesskit_consumer` 0.39.
- The `Text` interface for headings and subtitles with text runs, and the attribute `valuetext` for
  combo boxes.
- Children are compared through sets instead of one by one, and of a text that changes only the runs
  that are not the same.
- What is on the bus is found from the parent down once per update, and kept until the tree changes
  (`filters.rs`, `derived.rs`), instead of walking up from each node. New files `text_index.rs`:
  where the text runs are in a text, for the questions of the Text interface, and `ids.rs`: maps of
  nodes with a faster hash.
- A node in `labelled_by` that is not in the tree is left out, where `accesskit_consumer` 0.39 panics.
  Hit tests stop at nodes that clip their children, the rows of a grid are items that can be
  selected, and of several changed selections the one with the focus is told first.
- Children that are hidden, shown or scrolled, also in plain containers, are told in `adapter.rs`
  (after AccessKit pull request 568); no change of the selection of a new container, nor of the name
  of a focused item; splitters that can be moved; and the relation of a window to its documents.
- New file `focus.rs`: a focus that is not in the tree goes to the root, where `accesskit_consumer`
  0.39 panics.

`nexaccess-unix`
- New files `collection.rs`, `table.rs` and `table_cell.rs` under `src/atspi/interfaces`: the
  D-Bus side of those interfaces. Key bindings, locale, help text, position and size, single
  characters, and inserting and deleting text in the existing ones.
- New files `clipboard.rs` (`set_clipboard`, for the clipboard methods of EditableText) and
  `src/atspi/interfaces/hypertext.rs`.
- Same public API otherwise, and same features (`async-io`, the default, and `tokio`) as `accesskit_unix` 0.24.2.
- zbus 6 drives its connections itself: `async-io` maps to zbus's `default-rt` runtime and the
  event-loop thread runs in `zbus::block_on`; `tokio` maps to zbus's `tokio` feature. The
  internal-executor switch, the tasks that ticked the connection executors and the crate's own
  `executor` module (with its `async-executor`/`async-task` dependencies) are gone, as is
  `futures-lite`.
- `connection::Builder::session()`/`address()` no longer return a `Result`, and
  `ObjectServer::at` returns the interface that was already there instead of `false`; the
  callers were adjusted to keep the old behaviour.
- The event loop (`context.rs`, `bus.rs`) connects again when the accessibility bus comes back,
  makes the application known to a new registry, and tries again if the bus can't be reached.

`nexaccess-winit`
- Depends on `nexaccess-unix`, `nexaccess-macos` and `nexaccess-windows` instead of
  `accesskit_unix`, `accesskit_macos` and `accesskit_windows` (`src/platform_impl/unix.rs`,
  `macos.rs` and `windows.rs`). Same public API and features. The adapters for iOS and Android are
  those of AccessKit.
- On iOS the window is put into the scene of the program (`src/platform_impl/ios.rs`, and
  `ios_scene.rs`, which is new), and the view takes pasted text (`ios_paste.rs`, which is new).
- The documentation of the crate in `src/lib.rs`, and the test `tests/a11y_bus.rs`. The examples of
  upstream are left out.

## Licences

The original copyright headers are kept in every file. The licence texts are in this repository
and in each package:

- `LICENSE-APACHE`, `LICENSE-MIT`, `AUTHORS`: AccessKit's licence files (the MIT text refers to
  the AccessKit authors listed in `AUTHORS`), taken from the AccessKit repository at the commit
  above, because the published crates do not contain them. Shipped with `nexaccess-unix` and
  `nexaccess-atspi-adapter`; `nexaccess-winit` has `LICENSE-APACHE` and `AUTHORS`, because
  `accesskit_winit` is under Apache-2.0 only.
- `crates/macos/LICENSE.chromium` and `crates/windows/LICENSE.chromium`: the same for the parts of
  `node.rs` of `nexaccess-macos` and `nexaccess-windows` that derive from Chromium.
- `LICENSE.chromium`: the BSD-3-Clause licence of the Chromium code that `adapter.rs` and
  `node.rs` of `nexaccess-atspi-adapter` derive from (see the headers of those files). It is
  in `crates/atspi-adapter` and ships with `nexaccess-atspi-adapter`. It is not at the repository
  root, because GitHub would then show it as the licence of everything here.
- `LICENSE-APACHE2.txt`, `LICENSE-MIT.txt` in the four atspi packages, and
  `LICENSE-APACHE2-atspi.txt`, `LICENSE-MIT-atspi.txt` at the repository root: the licence files
  of the atspi crates, unchanged.

The changes made for nexaccess are offered under the same terms as the file they are in: MIT OR
Apache-2.0 for the AccessKit-derived packages, Apache-2.0 alone for `nexaccess-winit`, Apache-2.0 OR
MIT for the atspi-derived ones.
