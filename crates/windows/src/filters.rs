// Copyright 2023 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Modified for nexaccess-windows: relations to nodes that are not in the tree, selected rows and
// cells, and hit tests in nodes that clip. See NOTICE.md.

use accesskit::{NodeId, Point, Role};
use accesskit_consumer::{FilterResult, NodeRef};
use std::fmt::{self, Write};

pub(crate) use accesskit_consumer::{
    common_filter as filter, common_filter_with_root_exception as filter_with_root_exception,
};

/// The nodes that `node` names in a relation. Those that are not in the tree are left out, where
/// accesskit_consumer panics (AccessKit #937).
fn related<'a>(node: &NodeRef<'a>, ids: &[NodeId]) -> Vec<NodeRef<'a>> {
    if ids.is_empty() {
        return Vec::new();
    }
    let (_, tree_id) = node.locate();
    ids.iter()
        .filter_map(|id| node.tree_state.node_by_tree_local_id(*id, tree_id))
        .collect()
}

/// The same as `node.controls()`, without what is not in the tree.
pub(crate) fn controls<'a>(node: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    related(node, node.data().controls())
}

/// The nodes that describe `node`. The error message does only if there is an error.
pub(crate) fn described_by<'a>(node: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    let data = node.data();
    let mut result = related(node, data.described_by());
    if data.invalid().is_some() {
        result.extend(related(node, data.error_message().as_slice()));
    }
    result
}

/// The nodes that `node` says are to be read after it.
pub(crate) fn flows_to<'a>(node: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    related(node, node.data().flow_to())
}

/// The nodes that `node` names as its labels, without what is not in the tree.
pub(crate) fn labelled_by<'a>(node: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    related(node, node.data().labelled_by())
}

/// The same as `node.write_label()`, without what is not in the tree.
pub(crate) fn write_label(node: &NodeRef, writer: &mut impl Write) -> Result<bool, fmt::Error> {
    if node.data().label().is_some() || node.data().labelled_by().is_empty() {
        return node.write_label(writer);
    }
    write_texts(&labelled_by(node), writer)
}

/// What `nodes` say, with spaces in between. Returns whether there is anything.
pub(crate) fn write_texts(nodes: &[NodeRef], writer: &mut impl Write) -> Result<bool, fmt::Error> {
    let mut is_first = true;
    for node in nodes {
        let text = if node.label_comes_from_value() {
            node.value()
        } else {
            node.data().label().map(Into::into)
        };
        if let Some(text) = text {
            if !is_first {
                writer.write_char(' ')?;
            }
            writer.write_str(&text)?;
            is_first = false;
        }
    }
    Ok(!is_first)
}

/// What is selected in a container. accesskit_consumer doesn't look for rows and cells
/// (AccessKit #932), nor for items inside of other items.
pub(crate) fn selected_items<'a>(container: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    fn collect<'a>(node: &NodeRef<'a>, in_combo_box: bool, found: &mut Vec<NodeRef<'a>>) {
        for child in node.filtered_children(filter) {
            let is_item =
                child.is_item_like() || matches!(child.role(), Role::Row | Role::GridCell);
            if is_item && child.is_selected() == Some(true) {
                found.push(child);
            }
            // What is in another container is selected in that one. The list of a combo box is
            // part of it.
            if in_combo_box || !child.is_container_with_selectable_children() {
                collect(&child, in_combo_box, found);
            }
        }
    }
    let in_combo_box = matches!(container.role(), Role::ComboBox | Role::EditableComboBox);
    let mut found = Vec::new();
    collect(container, in_combo_box, &mut found);
    found
}

/// The same as `node.node_at_point(point, &filter)`, except that a node that clips its children
/// has none of them outside of its bounds (AccessKit #848).
pub(crate) fn node_at_point<'a>(node: &NodeRef<'a>, point: Point) -> Option<NodeRef<'a>> {
    let bounds = node.raw_bounds();
    let is_inside = bounds.is_some_and(|bounds| bounds.contains(point));
    let mut found = None;
    if bounds.is_none() || is_inside || !node.clips_children() {
        found = node.children().rev().find_map(|child| {
            let point = match child.data().transform() {
                Some(transform) => transform.inverse() * point,
                None => point,
            };
            node_at_point(&child, point)
        });
    }
    if found.is_none() && !is_inside {
        return None;
    }
    // Only now, because it goes up through all ancestors, and most nodes are somewhere else.
    match filter(node) {
        FilterResult::Include => found.or(Some(*node)),
        FilterResult::ExcludeNode => found,
        FilterResult::ExcludeSubtree => None,
    }
}
