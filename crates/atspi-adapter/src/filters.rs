// Copyright 2023 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

pub(crate) use accesskit_consumer::common_filter as filter;

use accesskit::Role;
use accesskit_consumer::{FilterResult, FullNodeId, NodeRef};

/// The same as [`filter`] for the children of one node, without asking again for each child
/// what all of them share: whether the parent is hidden or left out with what is in it, where the
/// focus is, and whether an ancestor clips them. [`filter`] walks up through every ancestor for
/// each child, several times over, so a long list in a deep tree took the length times the
/// square of the depth.
///
/// A node that is not a child of `parent`, as the children of a child that is left out are, goes
/// to [`filter`] itself, and so does every child of a node whose content is clipped.
pub(crate) fn children_filter<'a>(
    parent: &NodeRef<'a>,
) -> impl Fn(&NodeRef) -> FilterResult + use<'a> {
    let parent_id = parent.id();
    let parent_hidden = parent.is_hidden();
    let parent_excludes_subtree = filter(parent) == FilterResult::ExcludeSubtree;
    let focus = parent.tree_state.focus_id();
    let focused_descendant = focus
        .and_then(|id| parent.tree_state.node_by_id(id))
        .and_then(|focused| focused.active_descendant())
        .map(|descendant| descendant.id());
    // The first ancestor of the children that the filter would keep, not counting what is above.
    let clipped = std::iter::successors(Some(*parent), |node| node.parent())
        .find(|node| base(node, node.is_hidden(), focus, focused_descendant).is_none_or(|r| r == FilterResult::Include))
        .is_some_and(|ancestor| ancestor.clips_children());
    move |node: &NodeRef| {
        if clipped || node.parent_id() != Some(parent_id) {
            return filter(node);
        }
        let hidden = parent_hidden || node.data().is_hidden();
        if let Some(result) = base(node, hidden, focus, focused_descendant) {
            return result;
        }
        if parent_excludes_subtree {
            return FilterResult::ExcludeSubtree;
        }
        FilterResult::Include
    }
}

/// What the filter of accesskit_consumer decides from the node alone, given whether it is hidden.
fn base(
    node: &NodeRef,
    hidden: bool,
    focus: Option<FullNodeId>,
    focused_descendant: Option<FullNodeId>,
) -> Option<FilterResult> {
    let id = node.id();
    let is_focused = if focus == Some(id) {
        focused_descendant.is_none()
    } else {
        focus.is_some() && focused_descendant == Some(id)
    };
    if is_focused {
        return Some(FilterResult::Include);
    }
    if hidden {
        return Some(FilterResult::ExcludeSubtree);
    }
    if node.is_graft() {
        return Some(FilterResult::ExcludeNode);
    }
    let role = node.role();
    if role == Role::GenericContainer || role == Role::TextRun {
        return Some(FilterResult::ExcludeNode);
    }
    None
}

/// [`children_filter`] for the siblings of `node`, or [`filter`] if it has no parent.
pub(crate) fn siblings_filter<'a>(node: &NodeRef<'a>) -> impl Fn(&NodeRef) -> FilterResult + use<'a> {
    let shared = node.parent().map(|parent| children_filter(&parent));
    move |sibling: &NodeRef| shared.as_ref().map_or_else(|| filter(sibling), |f| f(sibling))
}

/// The same nodes, in the same order, as `node.filtered_children(filter)`, from the front only.
/// Walking the children directly skips the search for the last of them and the sibling lookups
/// that iterator does for each child.
pub(crate) fn filtered_children<'a>(node: &NodeRef<'a>) -> impl Iterator<Item = NodeRef<'a>> + use<'a> {
    let filter = children_filter(node);
    let mut stack = vec![node.children()];
    std::iter::from_fn(move || {
        while let Some(children) = stack.last_mut() {
            if let Some(child) = children.next() {
                match filter(&child) {
                    FilterResult::Include => return Some(child),
                    FilterResult::ExcludeNode => stack.push(child.children()),
                    FilterResult::ExcludeSubtree => {}
                }
            } else {
                stack.pop();
            }
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::{children_filter, filter, filtered_children, siblings_filter};
    use accesskit::{Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::{NodeRef, Tree};

    fn node(role: Role, children: &[u64]) -> Node {
        let mut node = Node::new(role);
        node.set_children(children.iter().copied().map(NodeId).collect::<Vec<_>>());
        node
    }

    /// Hidden nodes, containers in containers, a clipping list with items out of sight, and
    /// the focus on lists with an active descendant, one of them hidden.
    fn tree(focus: u64) -> Tree {
        let mut hidden = node(Role::Group, &[21, 22]);
        hidden.set_hidden();
        let mut hidden_leaf = Node::new(Role::Button);
        hidden_leaf.set_hidden();
        let mut clipping = node(Role::List, &[31, 32, 33, 34]);
        clipping.set_clips_children();
        clipping.set_bounds(Rect::new(0.0, 0.0, 100.0, 100.0));
        let item = |y: f64| {
            let mut item = Node::new(Role::ListItem);
            item.set_bounds(Rect::new(0.0, y, 100.0, y + 50.0));
            item
        };
        let mut hidden_owner = node(Role::ListBox, &[71, 72]);
        hidden_owner.set_hidden();
        hidden_owner.set_active_descendant(NodeId(71));
        let mut listbox = node(Role::ListBox, &[41, 42, 43]);
        listbox.set_active_descendant(NodeId(42));
        let nodes = vec![
            (NodeId(0), node(Role::Window, &[1, 2, 3, 4, 5, 6, 7])),
            (NodeId(1), node(Role::GenericContainer, &[11, 12, 13])),
            (NodeId(11), Node::new(Role::Button)),
            (NodeId(12), node(Role::GenericContainer, &[121, 122])),
            (NodeId(121), Node::new(Role::Label)),
            (NodeId(122), node(Role::TextRun, &[])),
            (NodeId(13), hidden_leaf),
            (NodeId(2), hidden),
            (NodeId(21), Node::new(Role::Button)),
            (NodeId(22), Node::new(Role::GenericContainer)),
            (NodeId(3), clipping),
            (NodeId(31), item(0.0)),
            (NodeId(32), item(200.0)),
            (NodeId(33), item(300.0)),
            (NodeId(34), node(Role::GenericContainer, &[341])),
            (NodeId(341), item(400.0)),
            (NodeId(4), listbox),
            (NodeId(41), Node::new(Role::ListBoxOption)),
            (NodeId(42), Node::new(Role::ListBoxOption)),
            (NodeId(43), Node::new(Role::ListBoxOption)),
            (NodeId(5), Node::new(Role::Button)),
            (NodeId(6), node(Role::Group, &[])),
            (NodeId(7), hidden_owner),
            (NodeId(71), Node::new(Role::ListBoxOption)),
            (NodeId(72), Node::new(Role::ListBoxOption)),
        ];
        Tree::new(
            TreeUpdate {
                nodes,
                tree: Some(TreeInfo::new(NodeId(0))),
                tree_id: TreeId::ROOT,
                focus: NodeId(focus),
            },
            true,
        )
    }

    fn all<'a>(node: NodeRef<'a>, out: &mut Vec<NodeRef<'a>>) {
        out.push(node);
        for child in node.children() {
            all(child, out);
        }
    }

    #[test]
    fn same_as_the_filter_of_accesskit_consumer() {
        for focus in [0, 5, 4, 42, 13, 21, 32, 121, 7, 71] {
            let tree = tree(focus);
            let mut nodes = Vec::new();
            all(tree.state().root(), &mut nodes);
            for node in &nodes {
                let shared = children_filter(node);
                for child in node.children() {
                    assert_eq!(shared(&child), filter(&child), "child {:?}, focus {focus}", child.id());
                }
                let expected: Vec<_> = node.filtered_children(filter).map(|n| n.id()).collect();
                let actual: Vec<_> = filtered_children(node).map(|n| n.id()).collect();
                assert_eq!(actual, expected, "children of {:?}, focus {focus}", node.id());
                let expected = node.preceding_filtered_siblings(filter).count();
                let actual = node.preceding_filtered_siblings(siblings_filter(node)).count();
                assert_eq!(actual, expected, "index of {:?}, focus {focus}", node.id());
            }
        }
    }
}
