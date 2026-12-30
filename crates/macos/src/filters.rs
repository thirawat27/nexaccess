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

#[cfg(test)]
mod tests {
    use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::{NodeRef, Tree};

    use super::{controls, label, labelled_by};

    fn ids(ids: &[u64]) -> Vec<NodeId> {
        ids.iter().copied().map(NodeId).collect()
    }

    fn node(role: Role, children: &[u64]) -> Node {
        let mut node = Node::new(role);
        node.set_children(ids(children));
        node
    }

    /// Node 0 is the root.
    fn tree(nodes: Vec<(u64, Node)>) -> Tree {
        let update = TreeUpdate {
            nodes: nodes
                .into_iter()
                .map(|(id, node)| (NodeId(id), node))
                .collect(),
            tree: Some(TreeInfo::new(NodeId(0))),
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        };
        Tree::new(update, false)
    }

    fn find(tree: &Tree, id: u64) -> NodeRef<'_> {
        let state = tree.state();
        state
            .node_by_tree_local_id(NodeId(id), TreeId::ROOT)
            .unwrap()
    }

    fn locals<'a>(nodes: impl IntoIterator<Item = NodeRef<'a>>) -> Vec<u64> {
        nodes.into_iter().map(|node| node.locate().0.0).collect()
    }

    #[test]
    fn what_is_not_in_the_tree_is_left_out_of_relations() {
        let mut first = Node::new(Role::Label);
        first.set_value("First");
        let mut second = Node::new(Role::Button);
        second.set_label("name");
        let mut input = Node::new(Role::TextInput);
        input.set_labelled_by(ids(&[1, 9, 2]));
        input.set_controls(ids(&[9, 2]));
        let mut lost = Node::new(Role::Button);
        lost.set_labelled_by(ids(&[9]));
        let tree = tree(vec![
            (0, node(Role::Window, &[1, 2, 3, 4, 5])),
            (1, first),
            (2, second),
            (3, input),
            (4, lost),
            (5, node(Role::Button, &[6])),
            (6, {
                let mut inside = Node::new(Role::Label);
                inside.set_value("inside");
                inside
            }),
        ]);
        let input = find(&tree, 3);
        assert_eq!(label(&input).as_deref(), Some("First name"));
        assert_eq!(locals(labelled_by(&input)), [1, 2]);
        assert_eq!(locals(controls(&input)), [2]);
        assert_eq!(label(&find(&tree, 4)), None);
        assert_eq!(label(&find(&tree, 5)).as_deref(), Some("inside"));
        assert_eq!(locals(labelled_by(&find(&tree, 5))), [6]);
    }
}
