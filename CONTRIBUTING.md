# Contributing to nexaccess

Thanks for helping. nexaccess started as a fork and is now a project of its own: it has features
the upstream crates do not have, and does not wait for them. Two things come from its history.

## The code it started from

- The Rust API of `nexaccess-unix` stays that of `accesskit_unix`, so that the shim keeps working
  under `accesskit_winit`.
- Put new features in files of their own where that makes sense, and do not restyle the files that
  came from upstream. That keeps it possible to take fixes from there. For a bug that is also in
  AccessKit or atspi, please report it there too.
- A new D-Bus interface needs a test that goes over a real accessibility bus
  (`crates/unix/tests/a11y_bus.rs`).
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
dbus-run-session -- cargo test -p nexaccess-atspi-connection --test a11y_bus -- --ignored --test-threads=1
```

## Releasing

1. Raise the version of each package that changed, in its `Cargo.toml` and where others depend on
   it, and update `CHANGELOG.md`, `NOTICE.md` (copy both to the packages) and the versions in the
   READMEs.
2. Merge that to `main`.
3. Tag it with the version of `nexaccess-unix` and push the tag: `git tag v0.3.0 && git push origin v0.3.0`.

The release workflow then runs CI and publishes to crates.io every package whose version is not
there yet. It needs the repository secret `CARGO_REGISTRY_TOKEN`. Started by hand, it does all of
this except publishing. If it fails halfway, run it again: it continues with what is missing.

## Licence of contributions

Unless you say otherwise, a contribution is offered under the licence of the package it goes into:
MIT OR Apache-2.0 for `nexaccess-unix` and `nexaccess-atspi-adapter`, Apache-2.0 OR MIT for the
`nexaccess-atspi*` packages, without any additional terms or conditions.
