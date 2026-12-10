# Contributing to nexaccess

Thanks for helping. nexaccess is a fork whose job is to stay close to upstream while running on
zbus 6, so a few rules keep it that way.

## Keep the diff small

- Fix zbus 6 porting problems and bugs in the fork here. For a bug that is also in upstream
  AccessKit or atspi, please report it there too, so both get the fix.
- Do not restyle or reorganise upstream code. Smaller diffs make it easy to take later upstream
  releases.
- Keep every copyright and licence header. A file you change for the first time gets the
  "Modified for nexaccess" notice comment under its header (Apache-2.0 section 4(b)); add a line
  to `NOTICE.md` when the change is more than a fix.
- Record user-facing changes in `CHANGELOG.md`.

## Before opening a pull request

Run, on Linux (or with `--target x86_64-unknown-linux-gnu` for the checks):

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo check -p nexaccess-unix --no-default-features --features tokio
```

With at-spi2-core installed, also run the test that reads an adapter back from a real
accessibility bus:

```sh
dbus-run-session -- cargo test -p nexaccess-unix --test a11y_bus -- --ignored
```

## Licence of contributions

Unless you say otherwise, a contribution is offered under the licence of the package it goes into:
MIT OR Apache-2.0 for `nexaccess-unix` and `nexaccess-atspi-adapter`, Apache-2.0 OR MIT for the
`nexaccess-atspi*` packages, without any additional terms or conditions.
