// Copyright 2026 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Modified for nexaccess-macos: the `nexaccess_features` suite. See NOTICE.md.

#[cfg(target_os = "macos")]
mod harness;
#[cfg(target_os = "macos")]
mod nexaccess_features;
#[cfg(target_os = "macos")]
mod subclassing_adapter;
#[cfg(target_os = "macos")]
mod util;

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    harness::run(&[
        ("subclassing_adapter", subclassing_adapter::TESTS),
        ("nexaccess_features", nexaccess_features::TESTS),
    ])
}

#[cfg(not(target_os = "macos"))]
fn main() {}
