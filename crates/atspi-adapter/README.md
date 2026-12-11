# nexaccess-atspi-adapter

> **Independent fork.** `nexaccess-atspi-adapter` started as `accesskit_atspi_common 0.21.2`. It runs on zbus 6, has more
> of AT-SPI (tables, searches, relations, actions), and is maintained on its own in
> [nexaccess](https://github.com/thirawat27/nexaccess). It is not affiliated with or endorsed by
> the upstream project; see NOTICE.md for what changed.

This crate contains common logic for translating between AccessKit and AT-SPI. `nexaccess-unix` builds on it.
Parts of it are derived from Chromium's accessibility abstraction (see `LICENSE.chromium`).
