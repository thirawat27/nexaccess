// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! The actions of a node, in the order of their AT-SPI indices.

use accesskit::{Action, ActionData};
use accesskit_consumer::NodeRef;

use crate::{Action as AtspiAction, filters::filtered_parent};

/// Actions without data, by the name AT-SPI clients see. `Click` is first, so that index 0 is
/// the default action wherever there is one.
///
/// Expand and collapse are both listed whatever the current state is: an index must not start
/// to mean something else between a client's request for the list and its choice.
const PLAIN_ACTIONS: &[(Action, &str)] = &[
    (Action::Click, "click"),
    (Action::Expand, "expand"),
    (Action::Collapse, "collapse"),
    (Action::Increment, "increment"),
    (Action::Decrement, "decrement"),
    (Action::ShowContextMenu, "show-context-menu"),
    (Action::ShowTooltip, "show-tooltip"),
    (Action::HideTooltip, "hide-tooltip"),
    (Action::ScrollUp, "scroll-up"),
    (Action::ScrollDown, "scroll-down"),
    (Action::ScrollLeft, "scroll-left"),
    (Action::ScrollRight, "scroll-right"),
];

pub(crate) struct NodeAction {
    pub(crate) action: Action,
    pub(crate) data: Option<ActionData>,
    pub(crate) name: String,
    pub(crate) key_binding: String,
}

impl From<NodeAction> for AtspiAction {
    fn from(action: NodeAction) -> Self {
        Self {
            localized_name: action.name,
            description: String::new(),
            key_binding: action.key_binding,
        }
    }
}

/// The same as `node.supports_action(action, &filter)` for each action, with the parent found
/// once instead of for every action the node does not have itself.
fn plain_actions<'a>(node: &NodeRef<'a>) -> impl Iterator<Item = (Action, &'static str)> + use<'a> {
    let node = *node;
    let parent = std::cell::OnceCell::new();
    PLAIN_ACTIONS.iter().copied().filter(move |(action, _)| {
        node.data().supports_action(*action)
            || parent
                .get_or_init(|| filtered_parent(&node))
                .is_some_and(|parent: NodeRef<'a>| parent.data().child_supports_action(*action))
    })
}

/// `parent` gives the node on the bus that `node` is in.
pub(crate) fn has_actions<'a>(
    node: &NodeRef<'_>,
    parent: impl FnOnce() -> Option<NodeRef<'a>>,
) -> bool {
    let data = node.data();
    !data.custom_actions().is_empty()
        || PLAIN_ACTIONS.iter().any(|(action, _)| data.supports_action(*action))
        || parent().is_some_and(|parent| {
            PLAIN_ACTIONS.iter().any(|(action, _)| parent.data().child_supports_action(*action))
        })
}

pub(crate) fn n_actions(node: &NodeRef<'_>) -> usize {
    plain_actions(node).count() + node.data().custom_actions().len()
}

pub(crate) fn actions(node: &NodeRef<'_>) -> impl Iterator<Item = NodeAction> {
    let plain = plain_actions(node).map(|(action, name)| NodeAction {
        action,
        data: None,
        name: name.into(),
        key_binding: match action {
            Action::Click => click_key_binding(node),
            _ => String::new(),
        },
    });
    let custom = node
        .data()
        .custom_actions()
        .iter()
        .map(|custom| NodeAction {
            action: Action::CustomAction,
            data: Some(ActionData::CustomAction(custom.id)),
            name: custom.description.to_string(),
            key_binding: String::new(),
        });
    plain.chain(custom)
}

/// AT-SPI's format is `mnemonic;sequence;shortcut`.
fn click_key_binding(node: &NodeRef<'_>) -> String {
    let mnemonic = node.data().access_key().unwrap_or_default();
    let shortcut = node.data().keyboard_shortcut().unwrap_or_default();
    if mnemonic.is_empty() && shortcut.is_empty() {
        String::new()
    } else {
        format!("{mnemonic};;{shortcut}")
    }
}
