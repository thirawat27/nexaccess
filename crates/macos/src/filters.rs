// Copyright 2023 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Modified for nexaccess-macos: relations to nodes that are not in the tree. See NOTICE.md.

use accesskit::NodeId;
use accesskit_consumer::NodeRef;

pub(crate) use accesskit_consumer::common_filter as filter;

/// The nodes that `node` names in a relation. Those that are not in the tree are left out, where
/// accesskit_consumer panics (AccessKit #937).
fn related<'a>(node: &NodeRef<'a>, ids: &[NodeId]) -> Vec<NodeRef<'a>> {
    let (_, tree_id) = node.locate();
    ids.iter()
        .filter_map(|id| node.tree_state.node_by_tree_local_id(*id, tree_id))
        .collect()
}

/// The same as `node.controls()`, without what is not in the tree.
pub(crate) fn controls<'a>(node: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    related(node, node.data().controls())
}

/// The same as `node.labelled_by()`, without what is not in the tree.
pub(crate) fn labelled_by<'a>(node: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    let ids = node.data().labelled_by();
    if ids.is_empty() {
        // The labels can also be inside of the node.
        node.labelled_by().collect()
    } else {
        related(node, ids)
    }
}

/// The same as `node.label()`, without what is not in the tree.
pub(crate) fn label(node: &NodeRef) -> Option<String> {
    if node.data().label().is_some() || node.data().labelled_by().is_empty() {
        return node.label();
    }
    let labels: Vec<String> = labelled_by(node)
        .iter()
        .filter_map(|label| {
            if label.label_comes_from_value() {
                label.value()
            } else {
                label.data().label().map(Into::into)
            }
        })
        .collect();
    (!labels.is_empty()).then(|| labels.join(" "))
}
