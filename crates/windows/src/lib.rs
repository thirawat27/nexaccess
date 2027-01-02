// Copyright 2021 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Modified for nexaccess-windows: the `focus`, `scroll` and `table` modules, and an empty crate on
// other systems. See NOTICE.md.

//! Shows an [AccessKit](https://accesskit.dev/) tree to Narrator, NVDA and the other assistive
//! technologies of Windows, through UI Automation.
//!
//! `SubclassingAdapter` is for windows of others, such as those of a windowing library: it handles
//! the messages it needs by itself. If the window procedure is your own, give the messages to
//! `Adapter`. Both give back `QueuedEvents` for a change, which must be raised once nothing is
//! borrowed any more.
//!
//! The README has an example.

// Empty where UI Automation doesn't exist, so that a workspace with it builds on every system.
#![cfg(target_os = "windows")]

mod context;
mod filters;
mod focus;
mod node;
mod scroll;
mod table;
mod text;
mod util;
mod window_handle;

mod adapter;
pub use adapter::{Adapter, QueuedEvents};

mod subclass;
pub use subclass::SubclassingAdapter;

pub use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};

#[cfg(test)]
mod tests;
