# nexaccess-atspi-proxies

> **Independent fork.** `nexaccess-atspi-proxies` is `atspi-proxies 0.13.0` ported to zbus 6, maintained in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

An internal crate used by the other `nexaccess-atspi*` crates.
This handles direct communication with DBus.

`search` finds objects in any application, and `uncached` makes proxies that do not cache
properties; the rest is one module for each AT-SPI interface.
