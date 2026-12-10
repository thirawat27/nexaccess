# Changelog

All notable changes to the nexaccess packages are recorded here. The changelogs of the upstream
releases that nexaccess was forked from are kept as `CHANGELOG-upstream.md` in the
AccessKit-derived packages.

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
