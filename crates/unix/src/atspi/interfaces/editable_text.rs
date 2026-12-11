// Copyright 2026 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.
//
// Modified for nexaccess in 2026 (insert, delete and the clipboard; forked from accesskit_unix 0.24.2). See NOTICE.md.

use accesskit_atspi_common::PlatformNode;
use zbus::{fdo, interface};

use crate::clipboard::with_clipboard;

fn unsupported() -> fdo::Error {
    fdo::Error::NotSupported("the application has not set a clipboard".into())
}

pub(crate) struct EditableTextInterface(PlatformNode);

impl EditableTextInterface {
    pub fn new(node: PlatformNode) -> Self {
        Self(node)
    }

    fn map_error(&self) -> impl '_ + FnOnce(accesskit_atspi_common::Error) -> fdo::Error {
        |error| crate::util::map_error_from_node(&self.0, error)
    }
}

impl EditableTextInterface {
    /// Whether the text is on the clipboard now.
    fn copy(&self, start: i32, end: i32) -> fdo::Result<bool> {
        let text = self.0.text_to_copy(start, end).map_err(self.map_error())?;
        with_clipboard(|clipboard| text.is_some_and(|text| clipboard.write_text(&text)))
            .ok_or_else(unsupported)
    }
}

#[interface(name = "org.a11y.atspi.EditableText")]
impl EditableTextInterface {
    fn set_text_contents(&self, new_contents: &str) -> fdo::Result<bool> {
        self.0
            .set_text_contents(new_contents)
            .map_err(self.map_error())
    }

    fn insert_text(&self, position: i32, text: &str, length: i32) -> fdo::Result<bool> {
        // Some clients count bytes here and some characters. Characters are never more than
        // bytes, so this takes the whole text from the former.
        let text = match usize::try_from(length) {
            Ok(length) => match text.char_indices().nth(length) {
                Some((end, _)) => &text[..end],
                None => text,
            },
            Err(_) => text,
        };
        self.0.insert_text(position, text).map_err(self.map_error())
    }

    fn copy_text(&self, start_pos: i32, end_pos: i32) -> fdo::Result<()> {
        self.copy(start_pos, end_pos).map(|_| ())
    }

    fn cut_text(&self, start_pos: i32, end_pos: i32) -> fdo::Result<bool> {
        // Only delete what is safely on the clipboard, and leave that alone if deleting cannot
        // work.
        Ok(self.0.can_edit_text().map_err(self.map_error())?
            && self.copy(start_pos, end_pos)?
            && self.delete_text(start_pos, end_pos)?)
    }

    fn delete_text(&self, start_pos: i32, end_pos: i32) -> fdo::Result<bool> {
        self.0
            .delete_text(start_pos, end_pos)
            .map_err(self.map_error())
    }

    fn paste_text(&self, position: i32) -> fdo::Result<bool> {
        let text = with_clipboard(|clipboard| clipboard.read_text()).ok_or_else(unsupported)?;
        text.map_or(Ok(false), |text| {
            self.0
                .insert_text(position, &text)
                .map_err(self.map_error())
        })
    }
}
