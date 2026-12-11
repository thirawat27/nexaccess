// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Inserting and deleting text, for the AT-SPI EditableText interface.

use accesskit::{Action, ActionData};
use accesskit_consumer::NodeRef;

use crate::{
    Error, PlatformNode, Result, filters::filter, node::action_request,
    util::text_range_from_offsets,
};

#[derive(PartialEq, Eq)]
enum EditMethod {
    /// Select what is to be replaced, and replace it.
    Selection,
    /// Send the whole new text.
    Value,
}

fn edit_method(node: &NodeRef<'_>) -> Option<EditMethod> {
    let supports = |action| node.supports_action(action, &filter);
    if node.is_read_only_or_disabled() {
        None
    } else if supports(Action::SetTextSelection) && supports(Action::ReplaceSelectedText) {
        Some(EditMethod::Selection)
    } else if supports(Action::SetValue) && !node.is_password_input() {
        // All we can read of a password is bullets.
        Some(EditMethod::Value)
    } else {
        None
    }
}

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

    /// The characters from `start` up to `end`, to be put on the clipboard. `None` for a
    /// password, of which only bullets can be read.
    pub fn text_to_copy(&self, start: i32, end: i32) -> Result<Option<String>> {
        let is_password = self.resolve(|node| Ok(node.is_password_input()))?;
        (!is_password).then(|| self.text(start, end)).transpose()
    }

    /// Whether inserting and deleting text can work.
    pub fn can_edit_text(&self) -> Result<bool> {
        self.resolve(|node| Ok(node.is_text_input() && edit_method(&node).is_some()))
    }

    fn replace_text(&self, start: i32, end: i32, text: &str) -> Result<bool> {
        self.request(|node, _| {
            if !node.is_text_input() || !node.supports_text_ranges() {
                return Err(Error::UnsupportedInterface);
            }
            let Some(method) = edit_method(&node) else {
                return Ok(None);
            };
            let range = text_range_from_offsets(&node, start, end).ok_or(Error::IndexOutOfRange)?;
            if method == EditMethod::Selection {
                let selection = ActionData::SetTextSelection(range.to_text_selection());
                let text = ActionData::Value(text.into());
                return Ok(Some(vec![
                    action_request(&node, Action::SetTextSelection, Some(selection)),
                    action_request(&node, Action::ReplaceSelectedText, Some(text)),
                ]));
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
