// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Links inside text, for the AT-SPI Hypertext interface.
//!
//! The text of a link is part of the text it is in. Offsets count characters of the latter.

use accesskit_consumer::{FilterResult, FullNodeId, NodeRef};
use std::{ops::Range, sync::Arc};

use crate::{
    Error, PlatformNode, Result, context::Context, derived::Links, filters::node_filter,
    text_attributes::supports_text,
};

/// The links in the text of `node`, in order. A screen reader asks for them one at a time,
/// and each time the whole text would be walked, so they are kept until the tree changes.
fn links(node: &NodeRef<'_>, context: &Context) -> Arc<Links> {
    context.links(node, || find_links(node))
}

fn find_links(node: &NodeRef<'_>) -> Links {
    let mut links: Links = Vec::new();
    let mut offset = 0;
    node.document_range().traverse_text(|run, text| {
        let start = offset;
        offset += text.chars().count();
        if let Some(link) = link_around(run, node) {
            match links.last_mut() {
                Some((last, range)) if *last == link => range.end = offset,
                _ => links.push((link, start..offset)),
            }
        }
        None::<()>
    });
    links
}

fn link_around(run: &NodeRef<'_>, text: &NodeRef<'_>) -> Option<FullNodeId> {
    let mut ancestor = run.parent();
    while let Some(node) = ancestor {
        if node.id() == text.id() {
            return None;
        }
        if node.supports_url() && node_filter(&node) == FilterResult::Include {
            return Some(node.id());
        }
        ancestor = node.parent();
    }
    None
}

/// Where `link` is in the text around it.
fn range_in_text(link: &NodeRef<'_>, context: &Context) -> Option<Range<usize>> {
    let mut ancestor = link.parent();
    while let Some(node) = ancestor {
        if supports_text(&node) {
            return links(&node, context)
                .iter()
                .find(|(id, _)| *id == link.id())
                .map(|(_, range)| range.clone());
        }
        ancestor = node.parent();
    }
    None
}

fn to_i32(value: usize) -> Result<i32> {
    i32::try_from(value).map_err(|_| Error::TooManyCharacters)
}

impl PlatformNode {
    fn with_links<T>(&self, f: impl FnOnce(&Links) -> Result<T>) -> Result<T> {
        self.resolve_with_context(|node, _, context| {
            if supports_text(&node) {
                f(&links(&node, context))
            } else {
                Err(Error::UnsupportedInterface)
            }
        })
    }

    pub fn n_links(&self) -> Result<i32> {
        self.with_links(|links| to_i32(links.len()))
    }

    pub fn link(&self, index: i32) -> Result<Option<FullNodeId>> {
        self.with_links(|links| {
            let index = usize::try_from(index).ok();
            Ok(index.and_then(|index| links.get(index)).map(|(id, _)| *id))
        })
    }

    /// The index of the link at a character, or -1.
    pub fn link_index(&self, offset: i32) -> Result<i32> {
        self.with_links(|links| {
            let Ok(offset) = usize::try_from(offset) else {
                return Ok(-1);
            };
            links
                .iter()
                .position(|(_, range)| range.contains(&offset))
                .map_or(Ok(-1), to_i32)
        })
    }

    /// Where the link starts in the text around it; -1 if it is not in a text.
    pub fn hyperlink_start_index(&self) -> Result<i32> {
        self.resolve_with_context(|node, _, context| {
            range_in_text(&node, context).map_or(Ok(-1), |range| to_i32(range.start))
        })
    }

    /// Where the link ends in the text around it; -1 if it is not in a text.
    pub fn hyperlink_end_index(&self) -> Result<i32> {
        self.resolve_with_context(|node, _, context| {
            range_in_text(&node, context).map_or(Ok(-1), |range| to_i32(range.end))
        })
    }
}
