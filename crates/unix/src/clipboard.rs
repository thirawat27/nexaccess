// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

use std::sync::{Mutex, PoisonError};

/// The system's clipboard, for assistive technologies that copy, cut and paste text.
///
/// Neither AccessKit nor this crate has access to a clipboard, but the application usually does.
/// See [`set_clipboard`].
pub trait Clipboard: Send {
    /// The text on the clipboard, or `None` if there is none.
    fn read_text(&mut self) -> Option<String>;

    /// Put `text` on the clipboard. Returns whether that worked.
    fn write_text(&mut self, text: &str) -> bool;
}

static CLIPBOARD: Mutex<Option<Box<dyn Clipboard>>> = Mutex::new(None);

/// Let assistive technologies copy, cut and paste text with this clipboard, in all windows of the
/// application. Without one, these three operations are not supported.
///
/// It is for the whole process, so it also works where something else creates the [`Adapter`],
/// such as `accesskit_winit`. (If the program gets this crate through a patch of `accesskit_unix`,
/// call `accesskit_unix::set_clipboard`, or it is set in a second copy of this crate.) It is called on a thread of this crate.
///
/// With the `arboard` crate, for example:
///
/// ```ignore
/// struct SystemClipboard(arboard::Clipboard);
///
/// impl nexaccess_unix::Clipboard for SystemClipboard {
///     fn read_text(&mut self) -> Option<String> {
///         self.0.get_text().ok()
///     }
///
///     fn write_text(&mut self, text: &str) -> bool {
///         self.0.set_text(text).is_ok()
///     }
/// }
///
/// nexaccess_unix::set_clipboard(SystemClipboard(arboard::Clipboard::new()?));
/// ```
///
/// [`Adapter`]: crate::Adapter
pub fn set_clipboard(clipboard: impl Clipboard + 'static) {
    *CLIPBOARD.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(clipboard));
}

/// `None` if the application has not set a clipboard.
pub(crate) fn with_clipboard<T>(f: impl FnOnce(&mut dyn Clipboard) -> T) -> Option<T> {
    let mut clipboard = CLIPBOARD.lock().unwrap_or_else(PoisonError::into_inner);
    clipboard.as_mut().map(|clipboard| f(clipboard.as_mut()))
}
