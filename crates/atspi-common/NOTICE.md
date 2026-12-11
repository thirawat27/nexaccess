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
| `nexaccess-atspi-proxies`  | `atspi-proxies` 0.13.0         | https://github.com/odilia-app/atspi `f486755b9bf993613f63a779133aafc54925004a` (`atspi-proxies`) | Apache-2.0 OR MIT              |

The sources were taken from the published crates.io packages of the versions above. The shim
package `accesskit_unix` 0.24.2 under `shim/` is new code that only re-exports `nexaccess-unix`;
it is not meant to be published to crates.io (that name belongs to the AccessKit project) and is
used locally through `[patch.crates-io]`.

## Why

zbus 6 merged the `zvariant`, `zvariant_derive` and `zbus_names` crates into `zbus`, and the
standalone crates are no longer maintained (RUSTSEC-2026-0370, RUSTSEC-2026-0371,
RUSTSEC-2026-0372). The upstream releases above still depend on zbus 5 and those crates. This fork
ports them to zbus 6 so that a program using `accesskit_winit` on Linux no longer pulls them in.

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
- Dropped the dev-dependency on `atspi-connection`, which this fork does not include.
- `ObjectMatchRule` writes and reads its roles as a set of bits, and `MatchType` is read as a number.

`nexaccess-atspi-proxies`
- zbus 6 with the `proxy` feature instead of zbus 5 with `async-io`.
- The D-Bus names of members that start with `N` (`NActions`, `GetNLinks`, ...) are spelled out,
  as in atspi-proxies 0.14.0. The Rust names are still those of 0.13.0.

`nexaccess-atspi`
- The `connection`, `p2p` and `tracing` features and the `atspi-connection` re-export were removed
  (`atspi-connection` is not part of this fork). Default features are `proxies` and `wrappers`.

`nexaccess-atspi-adapter`
- `zvariant` 5 → `zbus` 6 wire types; depends on `nexaccess-atspi-common`.
- Dropping the adapter unregisters the interfaces of its nodes.
- `value_text`, from AccessKit commit `f0a9cb9` (the `Text` property of the Value interface in
  `nexaccess-unix`).

- New files `collection.rs`, `derived.rs`, `editing.rs`, `node_actions.rs`, `node_attributes.rs`,
  `relations.rs` and `table.rs`: what the Table, TableCell and Collection interfaces answer,
  relations in both directions, all actions, more states and attributes, locale, and inserting and
  deleting text. `node.rs`, `adapter.rs` and `context.rs` call them.
- Children are compared through sets instead of one by one.

`nexaccess-unix`
- New files `collection.rs`, `table.rs` and `table_cell.rs` under `src/atspi/interfaces`: the
  D-Bus side of those interfaces. Key bindings, locale, and inserting and deleting text in the
  existing ones.
- Same public API and features (`async-io`, the default, and `tokio`) as `accesskit_unix` 0.24.2.
- zbus 6 drives its connections itself: `async-io` maps to zbus's `default-rt` runtime and the
  event-loop thread runs in `zbus::block_on`; `tokio` maps to zbus's `tokio` feature. The
  internal-executor switch, the tasks that ticked the connection executors and the crate's own
  `executor` module (with its `async-executor`/`async-task` dependencies) are gone, as is
  `futures-lite`.
- `connection::Builder::session()`/`address()` no longer return a `Result`, and
  `ObjectServer::at` returns the interface that was already there instead of `false`; the
  callers were adjusted to keep the old behaviour.

## Licences

The original copyright headers are kept in every file. The licence texts are in this repository
and in each package:

- `LICENSE-APACHE`, `LICENSE-MIT`, `AUTHORS`: AccessKit's licence files (the MIT text refers to
  the AccessKit authors listed in `AUTHORS`), taken from the AccessKit repository at the commit
  above, because the published crates do not contain them. Shipped with `nexaccess-unix` and
  `nexaccess-atspi-adapter`.
- `LICENSE.chromium`: the BSD-3-Clause licence of the Chromium code that `adapter.rs` and
  `node.rs` of `nexaccess-atspi-adapter` derive from (see the headers of those files). Shipped
  with `nexaccess-atspi-adapter`.
- `LICENSE-APACHE2.txt`, `LICENSE-MIT.txt` in the three atspi packages, and
  `LICENSE-APACHE2-atspi.txt`, `LICENSE-MIT-atspi.txt` at the repository root: the licence files
  of the atspi crates, unchanged.

The changes made for nexaccess are offered under the same terms as the file they are in: MIT OR
Apache-2.0 for the AccessKit-derived packages, Apache-2.0 OR MIT for the atspi-derived ones.
