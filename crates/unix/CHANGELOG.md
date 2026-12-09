# Changelog

All notable changes to the nexaccess packages are recorded here. The changelogs of the upstream
releases that nexaccess was forked from are kept as `CHANGELOG-upstream.md` in the
AccessKit-derived packages.

## 0.1.0 - unreleased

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
