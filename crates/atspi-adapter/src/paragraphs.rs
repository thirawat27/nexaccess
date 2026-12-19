// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Text by paragraph and by sentence. The consumer's own search for the start of a paragraph never
//! ends if it meets a text run without text, as some editors have for a page break, so this goes by
//! the text alone.

use accesskit_consumer::NodeRef;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// The text of a node, and where its paragraphs are. A screen reader reads a document one sentence
/// after the other, and going through the whole text for each took time that grows with the square
/// of its length, so this is kept until the tree changes.
pub(crate) struct Paragraphs {
    text: String,
    /// Where each paragraph starts, in characters and in bytes.
    starts: Vec<(usize, usize)>,
    /// In characters.
    length: usize,
}

impl Paragraphs {
    pub(crate) fn new(node: &NodeRef<'_>) -> Self {
        let text = node.document_range().text();
        let mut starts = vec![(0, 0)];
        let mut length = 0;
        for (byte, c) in text.char_indices() {
            length += 1;
            if c == '\n' {
                starts.push((length, byte + 1));
            }
        }
        Self {
            text,
            starts,
            length,
        }
    }

    /// In characters.
    pub(crate) fn length(&self) -> usize {
        self.length
    }

    /// The paragraph at a character, with the newline that ends it, and which characters it is.
    /// At the end of the text that is the last paragraph, or what is after its newline.
    pub(crate) fn paragraph(&self, offset: usize) -> (&str, Range<usize>) {
        let next = self.starts.partition_point(|(start, _)| *start <= offset);
        let (start, first_byte) = self.starts[next - 1];
        let (end, last_byte) = match self.starts.get(next) {
            Some(next) => *next,
            None => (self.length, self.text.len()),
        };
        (&self.text[first_byte..last_byte], start..end)
    }

    /// The sentence at a character, up to the start of the next one. A paragraph always ends one.
    /// Applications tell AccessKit where words start but not where sentences do, so this follows
    /// the rules of Unicode (UAX #29).
    pub(crate) fn sentence(&self, offset: usize) -> (&str, Range<usize>) {
        let (paragraph, range) = self.paragraph(offset);
        let (mut found, mut start, mut end) = ("", range.start, range.start);
        for sentence in paragraph.split_sentence_bounds() {
            found = sentence;
            start = end;
            end = start + sentence.chars().count();
            if offset < end {
                break;
            }
        }
        (found, start..end)
    }
}
