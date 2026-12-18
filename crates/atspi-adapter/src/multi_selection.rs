// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Selecting more than one thing at once: all items of a container, or a row or column of a table.

use accesskit::{Action, ActionRequest};
use accesskit_consumer::NodeRef;

use crate::{Error, PlatformNode, Result, filters::{filter, supports_action}, node::action_request, table::is_table};

/// What to send so that all of `candidates` are selected, or none. Empty if they are already.
///
/// AccessKit has no action to select something, so this clicks, like selecting a single child
/// does. It is all or nothing: `None` if one of them cannot be clicked, or if they cannot all be
/// selected together. What is disabled or cannot be selected at all is left out.
pub(crate) fn selection_requests<'a>(
    candidates: impl IntoIterator<Item = NodeRef<'a>>,
    selected: bool,
    is_multiselectable: bool,
) -> Option<Vec<ActionRequest>> {
    let mut count = 0;
    let mut requests = Vec::new();
    for candidate in candidates.into_iter().filter(NodeRef::is_selectable) {
        count += 1;
        if candidate.is_selected() != Some(selected) {
            if !supports_action(&candidate, Action::Click) {
                return None;
            }
            requests.push(action_request(&candidate, Action::Click, None));
        }
    }
    let is_possible = count > 0 && (!selected || count == 1 || is_multiselectable);
    is_possible.then_some(requests)
}

/// The items of a container, with those inside other items, as in a tree.
fn collect_items<'a>(container: &NodeRef<'a>, parent: &NodeRef<'a>, items: &mut Vec<NodeRef<'a>>) {
    for item in parent.items(filter) {
        // Not those of a submenu, for example.
        if item
            .selection_container(&filter)
            .is_some_and(|owner| owner.id() == container.id())
        {
            items.push(item);
            collect_items(container, &item, items);
        }
    }
}

impl PlatformNode {
    /// Select all items. False if that is not possible.
    pub fn select_all(&self) -> Result<bool> {
        self.set_all_selected(true)
    }

    /// Deselect all items. False if that is not possible.
    pub fn clear_selection(&self) -> Result<bool> {
        self.set_all_selected(false)
    }

    fn set_all_selected(&self, selected: bool) -> Result<bool> {
        self.request(|node, context| {
            if !node.is_container_with_selectable_children() {
                return Err(Error::UnsupportedInterface);
            }
            let mut items = Vec::new();
            if is_table(&node) {
                let table = context.table_model(&node);
                let find = |id| node.tree_state.node_by_id(id);
                items.extend(table.row_ids().filter_map(find));
                if !items.iter().any(NodeRef::is_selectable) {
                    items = table.data_cell_ids().filter_map(find).collect();
                }
            } else {
                collect_items(&node, &node, &mut items);
            }
            Ok(selection_requests(
                items,
                selected,
                node.is_multiselectable(),
            ))
        })
    }
}
