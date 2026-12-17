// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Text by paragraph. The consumer's own search for the start of one never ends if it meets a
//! text run without text, as some editors have for a page break, so this goes by the text alone.

use accesskit_consumer::{NodeRef, TextPosition, TextRange};

/// The paragraph at `position`, with the newline that ends it.
pub(crate) fn paragraph_around<'a>(
    node: &'a NodeRef<'_>,
    position: TextPosition<'a>,
) -> Option<TextRange<'a>> {
    let text: Vec<char> = node.document_range().text().chars().collect();
    let offset = position.to_global_usv_index().min(text.len());
    // The end of the text belongs to the last paragraph, unless it is on a new line.
    let is_after_last = offset == text.len() && !position.is_line_start();
    let before = if is_after_last {
        offset.saturating_sub(1)
    } else {
        offset
    };
    let start = text[..before]
        .iter()
        .rposition(|c| *c == '\n')
        .map_or(0, |newline| newline + 1);
    let end = text[start..]
        .iter()
        .position(|c| *c == '\n')
        .map_or(text.len(), |newline| start + newline + 1);

    let mut range = node
        .text_position_from_global_usv_index(start)?
        .to_degenerate_range();
    range.set_end(node.text_position_from_global_usv_index(end)?);
    Some(range)
}
