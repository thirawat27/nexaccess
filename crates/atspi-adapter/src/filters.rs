// Copyright 2023 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.
//
// Modified for nexaccess in 2026 (faster filters, plain containers out of sight, hit tests in nodes that clip, rows as items; forked from accesskit_atspi_common 0.21.2). See NOTICE.md.

pub(crate) use accesskit_consumer::common_filter as filter;

use accesskit::{Point, Role};
use accesskit_consumer::{FilterResult, FullNodeId, NodeRef};

use crate::table::is_table;

/// What the children of one node share for [`filter`]: whether the node is hidden or left out
/// with what is in it, where the focus is, and whether an ancestor clips them. [`filter`] walks
/// up through every ancestor for each node, several times over, so a long list in a deep tree
/// took the length times the square of the depth. A scope is found once for a node, and that of
/// each child from it without a walk.
#[derive(Clone, Copy)]
pub(crate) struct Scope {
    parent: FullNodeId,
    hidden: bool,
    excludes_subtree: bool,
    focus: Option<FullNodeId>,
    focused_descendant: Option<FullNodeId>,
    clipped: bool,
}

impl Scope {
    /// The scope of the children of the root of a tree, or of a node detached from it, whose
    /// own result is `result`.
    fn top(node: &NodeRef<'_>, result: FilterResult) -> Self {
        let focus = node.tree_state.focus_id();
        let focused_descendant = focus
            .and_then(|id| node.tree_state.node_by_id(id))
            .and_then(|focused| focused.active_descendant())
            .map(|descendant| descendant.id());
        let hidden = node.data().is_hidden();
        let keeps = keeps_itself(base(node, hidden, focus, focused_descendant));
        Self {
            parent: node.id(),
            hidden,
            excludes_subtree: result == FilterResult::ExcludeSubtree,
            focus,
            focused_descendant,
            clipped: keeps && node.clips_children(),
        }
    }

    /// The scope of the children of `parent`, found from the top of the tree down in one walk.
    pub(crate) fn of(parent: &NodeRef<'_>) -> Self {
        Self::down_to(parent, &mut |_, _| {})
    }

    /// The scope of the children of `node`, with what the filter decides for `node` and each of
    /// its ancestors given to `each`, from the top down.
    fn down_to<'a>(node: &NodeRef<'a>, each: &mut dyn FnMut(NodeRef<'a>, FilterResult)) -> Self {
        match node.parent() {
            None => {
                let result = filter(node);
                each(*node, result);
                Self::top(node, result)
            }
            Some(parent) => {
                let scope = Self::down_to(&parent, each);
                let result = scope.filter(node);
                each(*node, result);
                scope.child_with(node, result == FilterResult::ExcludeSubtree)
            }
        }
    }

    /// The same as [`filter`] for a child of the node of this scope, except that what is in a node
    /// that is left out with what is in it is left out also through a plain container, which
    /// [`filter`] takes for one that is not left out. A node that is not a child, and every child
    /// of a node whose content is clipped, goes to [`filter`] itself.
    pub(crate) fn filter(&self, node: &NodeRef<'_>) -> FilterResult {
        if node.parent_id() != Some(self.parent) || (self.clipped && !self.excludes_subtree) {
            return filter(node);
        }
        let hidden = self.hidden || node.data().is_hidden();
        match base(node, hidden, self.focus, self.focused_descendant) {
            Some(FilterResult::Include) => FilterResult::Include,
            _ if self.excludes_subtree => FilterResult::ExcludeSubtree,
            result => result.unwrap_or(FilterResult::Include),
        }
    }

    /// The scope of the children of `child`, a child of the node of this scope that the filter
    /// does not leave out with what is in it.
    pub(crate) fn child(&self, child: &NodeRef<'_>) -> Self {
        self.child_with(child, false)
    }

    /// The scope of the children of `child`, a child of the node of this scope; `excludes_subtree`
    /// is whether the filter leaves `child` out with what is in it.
    fn child_with(&self, child: &NodeRef<'_>, excludes_subtree: bool) -> Self {
        let hidden = self.hidden || child.data().is_hidden();
        let keeps = keeps_itself(base(child, hidden, self.focus, self.focused_descendant));
        Self {
            parent: child.id(),
            hidden,
            excludes_subtree,
            clipped: if keeps { child.clips_children() } else { self.clipped },
            ..*self
        }
    }
}

/// The same as `node.filtered_parent(&filter)`, which works out the filter of each ancestor by
/// walking up through all of theirs; this goes down from the top once.
pub(crate) fn filtered_parent<'a>(node: &NodeRef<'a>) -> Option<NodeRef<'a>> {
    let parent = node.parent()?;
    let mut found = None;
    Scope::down_to(&parent, &mut |ancestor, result| {
        if result == FilterResult::Include {
            found = Some(ancestor);
        }
    });
    found
}

/// The same as [`filter`], going down from the top once instead of walking up through the
/// ancestors over and over.
pub(crate) fn node_filter(node: &NodeRef<'_>) -> FilterResult {
    match node.parent() {
        Some(parent) => Scope::of(&parent).filter(node),
        None => filter(node),
    }
}

/// The same as `node.supports_action(action, &filter)`.
pub(crate) fn supports_action(node: &NodeRef<'_>, action: accesskit::Action) -> bool {
    node.data().supports_action(action)
        || filtered_parent(node).is_some_and(|parent| parent.data().child_supports_action(action))
}

/// Whether a node is one of several things to choose from. The rows of a table are too, which
/// `is_item_like` leaves out (AccessKit #932).
pub(crate) fn is_item(node: &NodeRef<'_>) -> bool {
    node.is_item_like() || node.role() == Role::Row
}

/// The same as `node.items(filter)`, with the rows if `node` is a table.
pub(crate) fn items<'a>(node: &NodeRef<'a>) -> impl Iterator<Item = NodeRef<'a>> + use<'a> {
    let has_rows = is_table(node);
    node.filtered_children(move |child| match filter(child) {
        FilterResult::Include if child.is_item_like() => FilterResult::Include,
        FilterResult::Include if has_rows && child.role() == Role::Row => FilterResult::Include,
        FilterResult::Include => FilterResult::ExcludeNode,
        result => result,
    })
}

/// The container that `node` can be selected in, if it is an item of one.
pub(crate) fn selection_container<'a>(node: &NodeRef<'a>) -> Option<NodeRef<'a>> {
    if node.is_item_like() {
        node.selection_container(&filter)
    } else if node.role() == Role::Row {
        // A plain table can be inside of another container, but its rows are not items of that.
        node.filtered_parent(&|parent| match filter(parent) {
            FilterResult::Include if !is_table(parent) => FilterResult::ExcludeNode,
            result => result,
        })
        .filter(NodeRef::is_container_with_selectable_children)
    } else {
        None
    }
}

/// The same as `node.node_at_point(point, &filter)`, except that a node that clips its children
/// has none of them outside of its bounds (AccessKit #848).
pub(crate) fn node_at_point<'a>(node: &NodeRef<'a>, point: Point) -> Option<NodeRef<'a>> {
    let result = filter(node);
    if result == FilterResult::ExcludeSubtree {
        return None;
    }
    let bounds = node.raw_bounds();
    let is_inside = bounds.is_some_and(|bounds| bounds.contains(point));
    if bounds.is_none() || is_inside || !node.clips_children() {
        let found = node
            .children()
            .rev()
            .find_map(|child| node_at_point(&child, child.direct_transform().inverse() * point));
        if found.is_some() {
            return found;
        }
    }
    (is_inside && result == FilterResult::Include).then_some(*node)
}

/// Whether the filter keeps a node, apart from what its ancestors decide.
fn keeps_itself(base: Option<FilterResult>) -> bool {
    base.is_none_or(|result| result == FilterResult::Include)
}

/// [`Scope::filter`] for the children of `parent`.
#[cfg(test)]
pub(crate) fn children_filter<'a>(
    parent: &NodeRef<'a>,
) -> impl Fn(&NodeRef) -> FilterResult + use<'a> {
    let scope = Scope::of(parent);
    move |node: &NodeRef| scope.filter(node)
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

/// [`Scope::filter`] for the siblings of `node`, or [`filter`] if it has no parent.
pub(crate) fn siblings_filter<'a>(node: &NodeRef<'a>) -> impl Fn(&NodeRef) -> FilterResult + use<'a> {
    let scope = node.parent().map(|parent| Scope::of(&parent));
    move |sibling: &NodeRef| scope.map_or_else(|| filter(sibling), |scope| scope.filter(sibling))
}

/// The children that `node.filtered_children(filter)` gives, in the same order, each with the
/// scope it is in: [`Scope::child`] of that is the scope of its own children. They are found by walking the children directly, not through
/// that iterator, which looks for the last child first and for each sibling in its parent.
pub(crate) fn scoped_children<'a>(
    node: &NodeRef<'a>,
    scope: Scope,
    backward: bool,
) -> impl Iterator<Item = (NodeRef<'a>, Scope)> + use<'a> {
    let order = move |node: &NodeRef<'a>| Ordered {
        children: node.children(),
        backward,
    };
    let mut stack = vec![(order(node), scope)];
    std::iter::from_fn(move || {
        while let Some((children, scope)) = stack.last_mut() {
            let scope = *scope;
            if let Some(child) = children.next() {
                match scope.filter(&child) {
                    FilterResult::Include => return Some((child, scope)),
                    FilterResult::ExcludeNode => {
                        let inner = scope.child(&child);
                        stack.push((order(&child), inner));
                    }
                    FilterResult::ExcludeSubtree => {}
                }
            } else {
                stack.pop();
            }
        }
        None
    })
}

/// Children from the first or from the last.
struct Ordered<I> {
    children: I,
    backward: bool,
}

impl<I: DoubleEndedIterator> Iterator for Ordered<I> {
    type Item = I::Item;

    fn next(&mut self) -> Option<I::Item> {
        if self.backward {
            self.children.next_back()
        } else {
            self.children.next()
        }
    }
}

/// The same nodes, in the same order, as `node.filtered_children(filter)`.
pub(crate) fn filtered_children<'a>(node: &NodeRef<'a>) -> impl Iterator<Item = NodeRef<'a>> + use<'a> {
    scoped_children(node, Scope::of(node), false).map(|(child, _)| child)
}

/// [`filtered_children`] from the last to the first.
#[cfg(test)]
pub(crate) fn filtered_children_backward<'a>(
    node: &NodeRef<'a>,
) -> impl Iterator<Item = NodeRef<'a>> + use<'a> {
    scoped_children(node, Scope::of(node), true).map(|(child, _)| child)
}

#[cfg(test)]
mod tests {
    use super::{
        Scope, children_filter, filter, filtered_children, filtered_children_backward,
        scoped_children, siblings_filter,
    };
    use accesskit::{Action, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::{FilterResult, NodeRef, Tree};

    fn node(role: Role, children: &[u64]) -> Node {
        let mut node = Node::new(role);
        node.set_children(children.iter().copied().map(NodeId).collect::<Vec<_>>());
        node
    }

    /// Hidden nodes, containers in containers, a clipping list with items out of sight, and
    /// the focus on lists with an active descendant, one of them hidden, and on a container in a
    /// hidden group.
    fn tree(focus: u64, root_clips: bool) -> Tree {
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
        let mut listbox = node(Role::ListBox, &[41, 42, 43, 44]);
        listbox.set_active_descendant(NodeId(42));
        // Its options can be clicked, also the one in a plain container.
        listbox.add_child_action(Action::Click);
        let nodes = vec![
            (NodeId(0), {
                let mut root = node(Role::Window, &[1, 2, 3, 4, 5, 6, 7]);
                if root_clips {
                    root.set_clips_children();
                    root.set_bounds(Rect::new(0.0, 0.0, 1000.0, 1000.0));
                }
                root
            }),
            (NodeId(1), node(Role::GenericContainer, &[11, 12, 13])),
            (NodeId(11), Node::new(Role::Button)),
            (NodeId(12), node(Role::GenericContainer, &[121, 122])),
            (NodeId(121), Node::new(Role::Label)),
            (NodeId(122), node(Role::TextRun, &[])),
            (NodeId(13), hidden_leaf),
            (NodeId(2), hidden),
            (NodeId(21), Node::new(Role::Button)),
            (NodeId(22), node(Role::GenericContainer, &[221])),
            (NodeId(221), Node::new(Role::Button)),
            (NodeId(3), clipping),
            (NodeId(31), item(0.0)),
            (NodeId(32), item(200.0)),
            (NodeId(33), {
                let mut item = item(300.0);
                item.set_children(vec![NodeId(331), NodeId(332)]);
                item
            }),
            (NodeId(331), Node::new(Role::Button)),
            (NodeId(332), node(Role::GenericContainer, &[333])),
            (NodeId(333), Node::new(Role::Button)),
            (NodeId(34), node(Role::GenericContainer, &[341])),
            (NodeId(341), item(400.0)),
            (NodeId(4), listbox),
            (NodeId(41), {
                let mut option = Node::new(Role::ListBoxOption);
                option.add_action(Action::Focus);
                option
            }),
            (NodeId(42), Node::new(Role::ListBoxOption)),
            (NodeId(43), Node::new(Role::ListBoxOption)),
            (NodeId(44), node(Role::GenericContainer, &[441])),
            (NodeId(441), Node::new(Role::ListBoxOption)),
            // Out of sight when the root clips.
            (NodeId(5), {
                let mut button = Node::new(Role::Button);
                button.set_bounds(Rect::new(2000.0, 0.0, 2100.0, 50.0));
                button
            }),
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

    /// accesskit_consumer's filter, for a node that may be in a plain container that is in a node
    /// that is left out with what is in it.
    fn reachable_filter(node: &NodeRef<'_>) -> FilterResult {
        let result = filter(node);
        let is_left_out = !node.is_focused()
            && node
                .parent()
                .is_some_and(|parent| reachable_filter(&parent) == FilterResult::ExcludeSubtree);
        if is_left_out { FilterResult::ExcludeSubtree } else { result }
    }

    /// Everything below `node` that is on the bus, found with accesskit_consumer's filter.
    fn expected_descendants(node: NodeRef<'_>, backward: bool, out: &mut Vec<u128>) {
        let children: Vec<_> = if backward {
            node.filtered_children(reachable_filter).rev().collect()
        } else {
            node.filtered_children(reachable_filter).collect()
        };
        for child in children {
            out.push(child.id().into());
            expected_descendants(child, backward, out);
        }
    }

    /// The same, with each scope found from that of the parent.
    fn descendants(node: NodeRef<'_>, scope: Scope, backward: bool, out: &mut Vec<u128>) {
        for (child, scope) in scoped_children(&node, scope, backward) {
            out.push(child.id().into());
            descendants(child, scope.child(&child), backward, out);
        }
    }

    #[test]
    fn same_as_the_filter_of_accesskit_consumer() {
        for (focus, root_clips) in [0, 5, 4, 42, 13, 21, 22, 32, 121, 7, 71]
            .into_iter()
            .flat_map(|focus| [(focus, false), (focus, true)])
        {
            let tree = tree(focus, root_clips);
            let mut nodes = Vec::new();
            all(tree.state().root(), &mut nodes);
            for node in &nodes {
                for backward in [false, true] {
                    let (mut expected, mut actual) = (Vec::new(), Vec::new());
                    expected_descendants(*node, backward, &mut expected);
                    descendants(*node, Scope::of(node), backward, &mut actual);
                    assert_eq!(actual, expected, "below {:?}, focus {focus}", node.id());
                }
                assert_eq!(super::node_filter(node), reachable_filter(node), "{:?}, focus {focus}", node.id());
                for action in [Action::Click, Action::Focus, Action::Expand, Action::ScrollDown] {
                    assert_eq!(
                        super::supports_action(node, action),
                        node.supports_action(action, &reachable_filter),
                        "{action:?} of {:?}, focus {focus}",
                        node.id()
                    );
                }
                assert_eq!(
                    super::filtered_parent(node).map(|n| n.id()),
                    node.filtered_parent(&reachable_filter).map(|n| n.id()),
                    "parent of {:?}, focus {focus}",
                    node.id()
                );
                let shared = children_filter(node);
                for child in node.children() {
                    assert_eq!(shared(&child), reachable_filter(&child), "child {:?}, focus {focus}", child.id());
                }
                let expected: Vec<_> = node.filtered_children(reachable_filter).map(|n| n.id()).collect();
                let actual: Vec<_> = filtered_children(node).map(|n| n.id()).collect();
                assert_eq!(actual, expected, "children of {:?}, focus {focus}", node.id());
                let expected: Vec<_> =
                    node.filtered_children(reachable_filter).rev().map(|n| n.id()).collect();
                let actual: Vec<_> = filtered_children_backward(node).map(|n| n.id()).collect();
                assert_eq!(actual, expected, "children of {:?} backward, focus {focus}", node.id());
                let expected = node.preceding_filtered_siblings(reachable_filter).count();
                let actual = node.preceding_filtered_siblings(siblings_filter(node)).count();
                assert_eq!(actual, expected, "index of {:?}, focus {focus}", node.id());
            }
        }
    }
}
