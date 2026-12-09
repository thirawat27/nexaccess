# nexaccess

A community-maintained fork of the Linux accessibility stack that
[AccessKit](https://accesskit.dev/) uses, ported to [zbus](https://crates.io/crates/zbus) 6.

nexaccess is maintained independently. It is not affiliated with or endorsed by the AccessKit
project or the Odilia project (atspi); bugs in this fork belong in this repository, not upstream.
If the upstream crates move to zbus 6 themselves, prefer them.

## Why it exists

zbus 6 merged `zvariant`, `zvariant_derive` and `zbus_names` into `zbus`, and the standalone
crates are no longer maintained (RUSTSEC-2026-0370, RUSTSEC-2026-0371, RUSTSEC-2026-0372).
`accesskit_unix` 0.24 and `atspi` 0.29 still depend on zbus 5 and those crates, so every program
that uses `accesskit_winit` on Linux pulls them in. nexaccess is the same code on zbus 6.

## Packages

| Package                   | Fork of                         |
|---------------------------|---------------------------------|
| `nexaccess-unix`          | `accesskit_unix` 0.24.2         |
| `nexaccess-atspi-adapter` | `accesskit_atspi_common` 0.21.2 |
| `nexaccess-atspi`         | `atspi` 0.29.0                  |
| `nexaccess-atspi-common`  | `atspi-common` 0.13.0           |
| `nexaccess-atspi-proxies` | `atspi-proxies` 0.13.0          |

`nexaccess-unix` has the same public API and features as `accesskit_unix` 0.24.2: `async-io`
(default) for programs without an async runtime or with one other than Tokio, and `tokio`.
[NOTICE.md](NOTICE.md) lists every change from upstream.

## Using it

### Directly

```toml
[target.'cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))'.dependencies]
nexaccess-unix = "0.1"
```

and use `nexaccess_unix::Adapter` where you would use `accesskit_unix::Adapter`.

### Under `accesskit_winit` (or anything else that depends on `accesskit_unix`)

Crates such as `accesskit_winit` depend on `accesskit_unix` by name. Cargo can swap that
dependency for a local package of the same name and version with `[patch.crates-io]`. This
repository has such a package, a forwarding shim at [`shim/accesskit_unix`](shim/accesskit_unix):
it is called `accesskit_unix`, has version 0.24.2 and the same features, and re-exports
`nexaccess-unix`. It is not published to crates.io (the name belongs to AccessKit); copy it into
your repository, or add this repository as a git submodule, and patch:

```toml
[patch.crates-io]
accesskit_unix = { path = "third_party/accesskit_unix" }
```

Then check that the zbus 5 stack is gone:

```sh
cargo tree -i zvariant      # error: package ID specification `zvariant` did not match any packages
cargo tree -i zbus_names    # same
```

When the shim lives outside this repository, change its `nexaccess-unix` dependency from `path`
to the crates.io version.

## Platform support

The adapter talks to AT-SPI over D-Bus, so it only does something on Linux and the BSDs, like
upstream. The workspace builds on any target; CI tests it on Linux.

## Licence

The code keeps the licences of the code it was forked from; every file keeps its original
copyright header.

- `nexaccess-unix` and `nexaccess-atspi-adapter`: MIT OR Apache-2.0 (AccessKit), with parts of
  `nexaccess-atspi-adapter` derived from Chromium under a BSD-3-Clause licence (`LICENSE.chromium`).
- `nexaccess-atspi`, `nexaccess-atspi-common`, `nexaccess-atspi-proxies`: Apache-2.0 OR MIT
  (atspi).

See [NOTICE.md](NOTICE.md) for the details and where each licence file is.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).
