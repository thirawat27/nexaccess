// Copyright 2022 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.
//
// Modified for nexaccess in 2026 (port to zbus 6, clipboard, documentation; forked from accesskit_unix 0.24.2). See NOTICE.md.

//! Shows an [AccessKit](accesskit) tree to the screen readers of Linux and the BSDs, over AT-SPI.
//!
//! Create an [`Adapter`] for each window, with a handler that gives the first tree, one that does
//! what an assistive technology asks for, and one that hears when nobody needs the tree any more.
//! Then tell it about changes with [`Adapter::update_if_active`], and whether the window has the
//! focus with [`Adapter::update_window_focus_state`]. It does nothing until an assistive technology
//! turns accessibility on, so it costs an application next to nothing otherwise.
//!
//! [`set_clipboard`] lets assistive technologies copy, cut and paste text.
//!
//! The README has a program to start from, and what to look at if a screen reader says nothing.
//!
//! ## Compatibility with async runtimes
//!
//! While this crate's API is purely blocking, it internally spawns asynchronous tasks on an executor.
//!
//! - If you use tokio, make sure to enable the `tokio` feature of this crate.
//! - If you use another async runtime or if you don't use one at all, the default feature will suit your needs.

#[cfg(all(not(feature = "async-io"), not(feature = "tokio")))]
compile_error!("Either \"async-io\" (default) or \"tokio\" feature must be enabled.");

#[cfg(all(feature = "async-io", feature = "tokio"))]
compile_error!(
    "Both \"async-io\" (default) and \"tokio\" features cannot be enabled at the same time."
);

mod adapter;
mod atspi;
mod clipboard;
mod context;
mod util;

pub use adapter::Adapter;
pub use clipboard::{Clipboard, set_clipboard};
