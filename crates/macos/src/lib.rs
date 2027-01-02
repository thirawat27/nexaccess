// Copyright 2022 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Modified for nexaccess-macos: the `column`, `table`, `outline`, `rotor` and
// `search` modules, and an empty crate on other systems. See NOTICE.md.

//! Shows an [AccessKit](https://accesskit.dev/) tree to VoiceOver and the other assistive technologies of macOS,
//! through NSAccessibility.
//!
//! `SubclassingAdapter` is for views of others, such as that of a windowing library: it takes over
//! the accessibility methods of the view by itself. If the `NSView` class is your own, implement
//! these methods with `Adapter`. Both give back `QueuedEvents` for a change, which must be
//! raised once nothing is borrowed any more.
//!
//! The README has an example, and what VoiceOver does not say yet.

// Empty where AppKit doesn't exist, so that a workspace with it builds on every system.
#![cfg(target_os = "macos")]
#![deny(unsafe_op_in_unsafe_fn)]

mod column;
mod context;
mod filters;
mod focus;
mod node;
mod outline;
mod rotor;
mod search;
mod table;
mod util;

mod adapter;
pub use adapter::Adapter;

mod event;
pub use event::QueuedEvents;

mod patch;
pub use patch::add_focus_forwarder_to_window_class;

mod subclass;
pub use subclass::SubclassingAdapter;

pub use objc2_foundation::{NSArray, NSObject, NSPoint};
