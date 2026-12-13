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
use accesskit_consumer::{FullNodeId, NodeRef};
use objc2_app_kit::{
    NSAccessibilityNotificationName, NSAccessibilityRowCollapsedNotification,
    NSAccessibilityRowCountChangedNotification, NSAccessibilityRowExpandedNotification,
};
use objc2_foundation::ns_string;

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

/// The notifications for a change of the expanded state between `old` and `new`, by node: rows of
/// an outline tell it as NSOutlineView does, other nodes as WebKit does for `aria-expanded`.
pub(crate) fn expanded_notifications(
    old: &NodeRef,
    new: &NodeRef,
) -> Vec<(FullNodeId, &'static NSAccessibilityNotificationName)> {
    let expanded = new.data().is_expanded();
    if expanded.is_none() || expanded == old.data().is_expanded() {
        return Vec::new();
    }
    let expanded = expanded == Some(true);
    if is_outline_row(new.role()) {
        if let Some(outline) = containing_outline(new) {
            return vec![
                (new.id(), unsafe {
                    if expanded {
                        NSAccessibilityRowExpandedNotification
                    } else {
                        NSAccessibilityRowCollapsedNotification
                    }
                }),
                (outline.id(), unsafe {
                    NSAccessibilityRowCountChangedNotification
                }),
            ];
        }
    }
    vec![(new.id(), ns_string!("AXExpandedChanged"))]
}

fn containing_outline<'a>(row: &NodeRef<'a>) -> Option<NodeRef<'a>> {
    let mut current = row.parent();
    while let Some(candidate) = current {
        if is_outline(candidate.role()) {
            return Some(candidate);
        }
        current = candidate.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::Tree;

    use super::expanded_notifications;

    // A window with a button and a tree with one item, either expanded or collapsed.
    fn tree(expanded: bool) -> Tree {
        let mut button = Node::new(Role::Button);
        button.set_expanded(expanded);
        let mut item = Node::new(Role::TreeItem);
        item.set_expanded(expanded);
        let mut outline = Node::new(Role::Tree);
        outline.set_children(vec![NodeId(3)]);
        let mut window = Node::new(Role::Window);
        window.set_children(vec![NodeId(1), NodeId(2)]);
        Tree::new(
            TreeUpdate {
                nodes: vec![
                    (NodeId(0), window),
                    (NodeId(1), button),
                    (NodeId(2), outline),
                    (NodeId(3), item),
                ],
                tree: Some(TreeInfo::new(NodeId(0))),
                tree_id: TreeId::ROOT,
                focus: NodeId(0),
            },
            false,
        )
    }

    /// The notifications, by the role of the node each goes to.
    fn notifications(index: usize, from: bool, to: bool) -> Vec<(Role, String)> {
        let (old, new) = (tree(from), tree(to));
        let find = |tree: &Tree| {
            let root = tree.state().root();
            let mut nodes = vec![root];
            let mut i = 0;
            while i < nodes.len() {
                let children: Vec<_> = nodes[i].children().collect();
                nodes.extend(children);
                i += 1;
            }
            nodes[index].id()
        };
        let old_node = old.state().node_by_id(find(&old)).unwrap();
        let new_node = new.state().node_by_id(find(&new)).unwrap();
        expanded_notifications(&old_node, &new_node)
            .into_iter()
            .map(|(id, notification)| {
                (
                    new.state().node_by_id(id).unwrap().role(),
                    notification.to_string(),
                )
            })
            .collect()
    }

    #[test]
    fn a_button_tells_that_it_expanded() {
        // Breadth first: window, button, outline, item.
        assert_eq!(
            notifications(1, false, true),
            [(Role::Button, "AXExpandedChanged".to_string())]
        );
        assert!(notifications(1, true, true).is_empty());
    }

    #[test]
    fn an_outline_row_tells_it_as_nsoutlineview_does() {
        assert_eq!(
            notifications(3, false, true),
            [
                (Role::TreeItem, "AXRowExpanded".to_string()),
                (Role::Tree, "AXRowCountChanged".to_string()),
            ]
        );
        assert_eq!(notifications(3, true, false)[0].1, "AXRowCollapsed");
    }
}
