// Copyright 2023 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Modified for nexaccess-macos: relations to nodes that are not in the tree, hit tests in nodes
// that clip, and the rows of grids as items. See NOTICE.md.

use accesskit::{NodeId, Point};
use accesskit_consumer::{FilterResult, NodeRef};

pub(crate) use accesskit_consumer::common_filter as filter;

use crate::table;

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

/// The same as `node.items(filter)`, with the rows if `node` is a table, which accesskit_consumer
/// leaves out (AccessKit #932).
pub(crate) fn items<'a>(node: &NodeRef<'a>) -> impl Iterator<Item = NodeRef<'a>> + use<'a> {
    let has_rows = table::is_table(node.role());
    node.filtered_children(move |child| match filter(child) {
        FilterResult::Include if child.is_item_like() => FilterResult::Include,
        FilterResult::Include if has_rows && table::is_row(child.role()) => FilterResult::Include,
        FilterResult::Include => FilterResult::ExcludeNode,
        result => result,
    })
}

/// The container that `node` can be selected in, if it is an item of one.
pub(crate) fn selection_container<'a>(node: &NodeRef<'a>) -> Option<NodeRef<'a>> {
    if table::is_row(node.role()) {
        // A plain table can be inside of another container, but its rows are not items of that.
        table::containing_table(node).filter(NodeRef::is_container_with_selectable_children)
    } else if node.is_item_like() {
        node.selection_container(&filter)
    } else {
        None
    }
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

#[cfg(test)]
mod tests {
    use accesskit::{Node, NodeId, Point, Rect, Role, TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::{NodeRef, Tree};

    use super::{controls, items, label, labelled_by, node_at_point, selection_container};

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

    #[test]
    fn the_rows_of_a_grid_are_its_items() {
        // A toolbar with a grid of a row group and a plain table.
        let tree = tree(vec![
            (0, node(Role::Window, &[1])),
            (1, node(Role::Toolbar, &[2, 3])),
            (2, node(Role::Grid, &[4, 5])),
            (3, node(Role::Table, &[6])),
            (4, node(Role::RowGroup, &[7])),
            (5, node(Role::Row, &[])),
            (6, node(Role::Row, &[])),
            (7, node(Role::Row, &[])),
        ]);
        let container = |id| {
            let node = find(&tree, id);
            selection_container(&node).map(|node| node.locate().0.0)
        };
        assert_eq!(locals(items(&find(&tree, 2))), [7, 5]);
        assert_eq!(container(7), Some(2));
        assert_eq!(container(5), Some(2));
        assert_eq!(container(6), None);
        assert_eq!(locals(items(&find(&tree, 1))), [0; 0]);
    }

    #[test]
    fn what_is_clipped_is_not_at_a_point() {
        let at = |mut node: Node, y0: f64, y1: f64| {
            node.set_bounds(Rect::new(0., y0, 200., y1));
            node
        };
        let hit = |clips: bool, (y0, y1): (f64, f64), y: f64| {
            let mut view = at(node(Role::ScrollView, &[3, 4]), 50., 300.);
            if clips {
                view.set_clips_children();
            }
            let tree = tree(vec![
                (0, at(node(Role::Window, &[1, 2]), 0., 300.)),
                (1, at(Node::new(Role::Button), 0., 50.)),
                (2, view),
                (3, at(node(Role::Group, &[5]), y0, y1)),
                (4, at(Node::new(Role::Button), 90., 120.)),
                (5, at(Node::new(Role::Button), y0, y1 + 100.)),
            ]);
            let found = node_at_point(&tree.state().root(), Point::new(100., y));
            found.map(|node| node.locate().0.0)
        };
        // Scrolled out of sight, but in the tree because it is next to one in sight.
        assert_eq!(hit(true, (10., 40.), 25.), Some(1));
        assert_eq!(hit(true, (10., 40.), 100.), Some(4));
        assert_eq!(hit(true, (10., 40.), 130.), Some(5));
        assert_eq!(hit(true, (10., 40.), 290.), Some(2));
        // Partly in sight.
        assert_eq!(hit(true, (30., 80.), 40.), Some(1));
        assert_eq!(hit(true, (30., 80.), 60.), Some(5));
        // What sticks out of a node that doesn't clip can be hit.
        assert_eq!(hit(false, (30., 80.), 40.), Some(5));
    }
}
