// Copyright 2027 The nexaccess contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! A focus that is not in the tree, where `accesskit_consumer` panics (AccessKit #587).

use accesskit::TreeUpdate;
use accesskit_consumer::TreeState;

/// Gives the focus to the root of the tree that `update` is for, if the node that it names is
/// not there. A program can name one that it has just removed, or that a list has scrolled away.
/// `state` is what the update is applied to, or `None` for the first one.
pub(crate) fn with_known_focus(mut update: TreeUpdate, state: Option<&TreeState>) -> TreeUpdate {
    let root = match &update.tree {
        Some(tree) => Some(tree.root),
        None => state.and_then(|state| {
            let root = state.subtree_root(update.tree_id)?;
            state.locate_node(root).map(|(id, _)| id)
        }),
    };
    if let Some(root) = root
        && !is_focus_known(&update, state)
    {
        update.focus = root;
    }
    update
}

/// Whether the focus of `update` is in the tree after it. What the update contains counts as
/// being there.
fn is_focus_known(update: &TreeUpdate, state: Option<&TreeState>) -> bool {
    let updated = |id| {
        update
            .nodes
            .iter()
            .find(|(other, _)| *other == id)
            .map(|(_, node)| node)
    };
    if updated(update.focus).is_some() {
        return true;
    }
    let Some(mut node) =
        state.and_then(|state| state.node_by_tree_local_id(update.focus, update.tree_id))
    else {
        return false;
    };
    // It was there, and stays if none of the nodes that it is in is taken out.
    loop {
        let (id, _) = node.locate();
        let parent = node
            .parent()
            .filter(|parent| parent.locate().1 == update.tree_id);
        let Some(parent) = parent else {
            return update.tree.as_ref().is_none_or(|tree| tree.root == id)
                || update
                    .nodes
                    .iter()
                    .any(|(_, node)| node.children().contains(&id));
        };
        if let Some(new_parent) = updated(parent.locate().0) {
            return new_parent.children().contains(&id)
                || update.tree.as_ref().is_some_and(|tree| tree.root == id)
                || update
                    .nodes
                    .iter()
                    .any(|(_, node)| node.children().contains(&id));
        }
        node = parent;
    }
}

#[cfg(test)]
mod tests {
    use super::with_known_focus;
    use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler};

    struct NoChanges;

    impl TreeChangeHandler for NoChanges {
        fn node_added(&mut self, _: &NodeRef) {}
        fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
        fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
        fn node_removed(&mut self, _: &NodeRef) {}
    }

    /// Nodes with their children, the first of them the root if this is a whole tree.
    fn update(nodes: &[(u64, &[u64])], is_whole: bool, focus: u64) -> TreeUpdate {
        TreeUpdate {
            nodes: nodes
                .iter()
                .map(|(id, children)| {
                    let mut node = Node::new(Role::Group);
                    node.set_children(children.iter().copied().map(NodeId).collect::<Vec<_>>());
                    (NodeId(*id), node)
                })
                .collect(),
            tree: is_whole.then(|| TreeInfo::new(NodeId(nodes[0].0))),
            tree_id: TreeId::ROOT,
            focus: NodeId(focus),
        }
    }

    /// Where the focus is after `update`, which is given to a tree 0 > (1 > (2 > 3), 4).
    fn focus_after(update: TreeUpdate) -> u64 {
        let nodes: &[(u64, &[u64])] = &[(0, &[1, 4]), (1, &[2]), (2, &[3]), (3, &[]), (4, &[])];
        let first = self::update(nodes, true, 3);
        let mut tree = Tree::new(with_known_focus(first, None), true);
        let update = with_known_focus(update, Some(tree.state()));
        tree.update_and_process_changes(update, &mut NoChanges);
        tree.state().focus().unwrap().locate().0.0
    }

    #[test]
    fn a_focus_that_is_there_is_kept() {
        assert_eq!(focus_after(update(&[], false, 3)), 3);
        assert_eq!(focus_after(update(&[(4, &[])], false, 3)), 3);
        assert_eq!(focus_after(update(&[(0, &[1])], false, 3)), 3);
        assert_eq!(focus_after(update(&[(4, &[5]), (5, &[])], false, 5)), 5);
        // What it is in is moved to another node.
        assert_eq!(focus_after(update(&[(1, &[]), (4, &[2])], false, 3)), 3);
        assert_eq!(focus_after(update(&[(0, &[4]), (4, &[1])], false, 3)), 3);
        // A new root, over the old one or from within it.
        assert_eq!(focus_after(update(&[(9, &[0])], true, 3)), 3);
        assert_eq!(focus_after(update(&[(2, &[3])], true, 3)), 3);
    }

    #[test]
    fn a_focus_that_is_not_there_goes_to_the_root() {
        assert_eq!(focus_after(update(&[], false, 7)), 0);
        assert_eq!(focus_after(update(&[(2, &[])], false, 3)), 0);
        assert_eq!(focus_after(update(&[(1, &[])], false, 3)), 0);
        assert_eq!(focus_after(update(&[(0, &[4])], false, 3)), 0);
        assert_eq!(focus_after(update(&[(9, &[])], true, 3)), 9);
    }

    #[test]
    fn the_first_tree_can_have_an_unknown_focus() {
        let tree = Tree::new(with_known_focus(update(&[(0, &[])], true, 7), None), true);
        assert_eq!(tree.state().focus().unwrap().locate().0, NodeId(0));
    }

    #[test]
    fn a_tree_in_another_has_a_focus_of_its_own() {
        let other = TreeId(accesskit::Uuid::from_u128(1));
        let mut first = update(&[(0, &[1]), (1, &[])], true, 1);
        first.nodes[1].1.set_tree_id(other);
        let mut tree = Tree::new(
            with_known_focus(
                TreeUpdate {
                    focus: NodeId(0),
                    ..first.clone()
                },
                None,
            ),
            true,
        );
        // The same ids as in the tree around it.
        for (update, focus) in [
            (update(&[(5, &[1]), (1, &[])], true, 1), 1),
            (update(&[(5, &[])], false, 1), 5),
            (update(&[], false, 0), 5),
        ] {
            let update = TreeUpdate {
                tree_id: other,
                ..update
            };
            let update = with_known_focus(update, Some(tree.state()));
            tree.update_and_process_changes(update, &mut NoChanges);
            let outer = TreeUpdate {
                nodes: vec![],
                tree: None,
                ..first.clone()
            };
            let outer = with_known_focus(outer, Some(tree.state()));
            tree.update_and_process_changes(outer, &mut NoChanges);
            assert_eq!(
                tree.state().focus().unwrap().locate(),
                (NodeId(focus), other)
            );
        }
    }
}
