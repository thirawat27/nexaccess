// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Text by sentence. Applications tell AccessKit where words start but not where sentences do,
//! so this follows the rules of Unicode (UAX #29).

use accesskit_consumer::{NodeRef, TextPosition, TextRange};
use unicode_segmentation::UnicodeSegmentation;

use crate::paragraphs::paragraph_around;

/// The sentence at `position`, up to the start of the next one. A paragraph always ends one.
pub(crate) fn sentence_around<'a>(
    node: &'a NodeRef<'_>,
    position: TextPosition<'a>,
) -> Option<TextRange<'a>> {
    let range = paragraph_around(node, position)?;
    let first = range.start().to_global_usv_index();
    let wanted = position.to_global_usv_index();
    let (mut start, mut end) = (first, first);
    for sentence in range.text().split_sentence_bounds() {
        start = end;
        end = start + sentence.chars().count();
        if wanted < end {
            break;
        }
    }
    let mut range = node
        .text_position_from_global_usv_index(start)?
        .to_degenerate_range();
    range.set_end(node.text_position_from_global_usv_index(end)?);
    Some(range)
}
