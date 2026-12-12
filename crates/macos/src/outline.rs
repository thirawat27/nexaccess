// Copyright 2026 The nexaccess-macos contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Outlines (AccessKit trees) as NSOutlineView shows them to VoiceOver: one flat list of the
//! visible rows, each row knowing which rows it discloses and which row discloses it.
//!
//! In AccessKit the items of a tree are nested: a tree item's children are the items it shows when
//! it is expanded. Between items there may be groups, which are looked through.

use accesskit::Role;
use accesskit_consumer::NodeRef;

use crate::filters::filter;

pub(crate) fn is_outline(role: Role) -> bool {
    role == Role::Tree
}

pub(crate) fn is_outline_row(role: Role) -> bool {
    role == Role::TreeItem
}

/// The tree items `node` shows directly, looking through anything that is not a tree item.
pub(crate) fn disclosed_rows<'a>(node: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    fn collect<'a>(node: &NodeRef<'a>, out: &mut Vec<NodeRef<'a>>) {
        for child in node.filtered_children(filter) {
            if is_outline_row(child.role()) {
                out.push(child);
            } else if !is_outline(child.role()) {
                collect(&child, out);
            }
        }
    }
    let mut out = Vec::new();
    // A collapsed item shows nothing, even if the program left its children in the tree.
    if node.data().is_expanded() != Some(false) {
        collect(node, &mut out);
    }
    out
}

/// Every visible row of `outline`, in the order they are shown.
pub(crate) fn rows<'a>(outline: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    fn collect<'a>(node: &NodeRef<'a>, out: &mut Vec<NodeRef<'a>>) {
        for row in disclosed_rows(node) {
            out.push(row);
            collect(&row, out);
        }
    }
    let mut out = Vec::new();
    collect(outline, &mut out);
    out
}

/// The row that discloses `row`, if `row` is not at the top level of its outline.
pub(crate) fn disclosed_by<'a>(row: &NodeRef<'a>) -> Option<NodeRef<'a>> {
    let mut current = row.parent();
    while let Some(candidate) = current {
        if is_outline_row(candidate.role()) {
            return Some(candidate);
        }
        if is_outline(candidate.role()) {
            return None;
        }
        current = candidate.parent();
    }
    None
}

/// Whether `row` is a row of an outline.
pub(crate) fn in_outline(row: &NodeRef) -> bool {
    let mut current = row.parent();
    while let Some(candidate) = current {
        if is_outline(candidate.role()) {
            return true;
        }
        current = candidate.parent();
    }
    false
}
