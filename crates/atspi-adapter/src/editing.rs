// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Inserting and deleting text, for the AT-SPI EditableText interface.

use accesskit::{Action, ActionData};

use crate::{
    Error, PlatformNode, Result, filters::filter, node::action_request,
    util::text_range_from_offsets,
};

impl PlatformNode {
    /// Insert `text` before the character at `position`. False if the application offers no way
    /// to do that.
    pub fn insert_text(&self, position: i32, text: &str) -> Result<bool> {
        self.replace_text(position, position, text)
    }

    /// Delete the characters from `start` up to `end`.
    pub fn delete_text(&self, start: i32, end: i32) -> Result<bool> {
        self.replace_text(start, end, "")
    }

    fn replace_text(&self, start: i32, end: i32, text: &str) -> Result<bool> {
        self.request(|node, _| {
            if !node.is_text_input() || !node.supports_text_ranges() {
                return Err(Error::UnsupportedInterface);
            }
            if node.is_read_only_or_disabled() {
                return Ok(None);
            }
            let supports = |action| node.supports_action(action, &filter);
            let range = text_range_from_offsets(&node, start, end).ok_or(Error::IndexOutOfRange)?;
            if supports(Action::SetTextSelection) && supports(Action::ReplaceSelectedText) {
                let selection = ActionData::SetTextSelection(range.to_text_selection());
                let text = ActionData::Value(text.into());
                return Ok(Some(vec![
                    action_request(&node, Action::SetTextSelection, Some(selection)),
                    action_request(&node, Action::ReplaceSelectedText, Some(text)),
                ]));
            }
            // Otherwise send the whole new text, unless all we can read of it is bullets.
            if node.is_password_input() || !supports(Action::SetValue) {
                return Ok(None);
            }
            let start = range.start().to_global_usv_index();
            let end = range.end().to_global_usv_index();
            let old = node.document_range().text();
            let value: String = old
                .chars()
                .take(start)
                .chain(text.chars())
                .chain(old.chars().skip(end))
                .collect();
            let value = ActionData::Value(value.into());
            Ok(Some(vec![action_request(
                &node,
                Action::SetValue,
                Some(value),
            )]))
        })
    }
}
