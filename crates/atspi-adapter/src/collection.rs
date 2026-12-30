// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! The AT-SPI Collection interface: a client asks for "the next heading" in one call instead
//! of reading the tree node by node.

use accesskit::NodeId;
use accesskit_consumer::{FullNodeId, NodeRef, Tree};
use atspi_common::{Interface, MatchType, Role as AtspiRole, State, TreeTraversalType};
use std::{ops::ControlFlow, rc::Rc};

use crate::{
    Error, PlatformNode, Result,
    filters::{Scope, filtered_parent, has_children, scoped_children, siblings_filter},
    node::NodeWrapper,
};

/// What to look for. A `None` in a list is something this crate does not know, so that no node
/// has it.
#[derive(Clone, Debug, Default)]
pub struct MatchRule {
    pub states: Vec<Option<State>>,
    pub states_match: MatchType,
    /// Names and values; a name can be there more than once.
    pub attributes: Vec<(String, String)>,
    pub attributes_match: MatchType,
    pub roles: Vec<Option<AtspiRole>>,
    pub roles_match: MatchType,
    pub interfaces: Vec<Option<Interface>>,
    pub interfaces_match: MatchType,
    /// Look for the nodes that do not match instead.
    pub invert: bool,
}

/// `has_none` is whether the node has nothing of the kind in question.
fn criterion_matches<T>(
    wanted: &[T],
    how: MatchType,
    node_has: impl Fn(&T) -> bool,
    has_none: bool,
) -> bool {
    match how {
        MatchType::Invalid => true,
        MatchType::All => wanted.iter().all(node_has),
        MatchType::Any => wanted.is_empty() || wanted.iter().any(node_has),
        MatchType::NA => !wanted.iter().any(node_has),
        MatchType::Empty if wanted.is_empty() => has_none,
        MatchType::Empty => wanted.iter().all(node_has),
    }
}

impl MatchRule {
    fn matches(&self, node: &NodeRef<'_>, window_focused: bool) -> bool {
        let node = NodeWrapper::new(node);
        // From the cheapest to the most expensive.
        let matches = self.role_matches(&node)
            && self.interfaces_match(&node)
            && self.states_match(&node, window_focused)
            && self.attributes_match(&node);
        matches != self.invert
    }

    fn role_matches(&self, node: &NodeWrapper<'_>) -> bool {
        if self.roles_match == MatchType::Invalid {
            return true;
        }
        let role = Some(node.role());
        criterion_matches(&self.roles, self.roles_match, |r| *r == role, false)
    }

    fn interfaces_match(&self, node: &NodeWrapper<'_>) -> bool {
        if self.interfaces_match == MatchType::Invalid {
            return true;
        }
        let interfaces = node.interfaces();
        criterion_matches(
            &self.interfaces,
            self.interfaces_match,
            |interface| interface.is_some_and(|interface| interfaces.contains(interface)),
            false,
        )
    }

    fn states_match(&self, node: &NodeWrapper<'_>, window_focused: bool) -> bool {
        if self.states_match == MatchType::Invalid {
            return true;
        }
        let states = node.state(window_focused);
        criterion_matches(
            &self.states,
            self.states_match,
            |state| state.is_some_and(|state| states.contains(state)),
            states.is_empty(),
        )
    }

    fn attributes_match(&self, node: &NodeWrapper<'_>) -> bool {
        if self.attributes_match == MatchType::Invalid {
            return true;
        }
        let attributes = node.attributes();
        criterion_matches(
            &self.attributes,
            self.attributes_match,
            |(name, value)| attributes.get(name.as_str()) == Some(value),
            attributes.is_empty(),
        )
    }
}

type Visit<'v, 'a> = dyn FnMut(&NodeRef<'a>) -> ControlFlow<()> + 'v;

/// `node`'s descendants in reading order.
fn descend<'a>(node: &NodeRef<'a>, visit: &mut Visit<'_, 'a>) -> ControlFlow<()> {
    descend_in(node, Rc::new(Scope::of(node)), visit)
}

fn descend_in<'a>(
    node: &NodeRef<'a>,
    scope: Rc<Scope>,
    visit: &mut Visit<'_, 'a>,
) -> ControlFlow<()> {
    for (child, scope) in scoped_children(node, scope, false) {
        visit(&child)?;
        if has_children(&child) {
            descend_in(&child, scope.child(&child), visit)?;
        }
    }
    ControlFlow::Continue(())
}

/// `node`'s descendants, last one first.
fn descend_backward<'a>(node: &NodeRef<'a>, visit: &mut Visit<'_, 'a>) -> ControlFlow<()> {
    descend_backward_in(node, Rc::new(Scope::of(node)), visit)
}

fn descend_backward_in<'a>(
    node: &NodeRef<'a>,
    scope: Rc<Scope>,
    visit: &mut Visit<'_, 'a>,
) -> ControlFlow<()> {
    for (child, scope) in scoped_children(node, scope, true) {
        if has_children(&child) {
            descend_backward_in(&child, scope.child(&child), visit)?;
        }
        visit(&child)?;
    }
    ControlFlow::Continue(())
}

fn following_siblings<'a>(node: &NodeRef<'a>, visit: &mut Visit<'_, 'a>) -> ControlFlow<()> {
    for sibling in node.following_filtered_siblings(siblings_filter(node)) {
        visit(&sibling)?;
        descend(&sibling, visit)?;
    }
    ControlFlow::Continue(())
}

/// Nearest first.
fn preceding_siblings<'a>(node: &NodeRef<'a>, visit: &mut Visit<'_, 'a>) -> ControlFlow<()> {
    for sibling in node.preceding_filtered_siblings(siblings_filter(node)) {
        descend_backward(&sibling, visit)?;
        visit(&sibling)?;
    }
    ControlFlow::Continue(())
}

/// Everything in `root` after `node`, nearest first, without reading what comes before.
fn following<'a>(
    root: &NodeRef<'a>,
    node: &NodeRef<'a>,
    visit: &mut Visit<'_, 'a>,
) -> ControlFlow<()> {
    descend(node, visit)?;
    let mut current = *node;
    while current.id() != root.id() {
        following_siblings(&current, visit)?;
        match filtered_parent(&current) {
            Some(parent) => current = parent,
            None => break,
        }
    }
    ControlFlow::Continue(())
}

/// Everything in `root` before `node`, nearest first, without reading what comes after.
fn preceding<'a>(
    root: &NodeRef<'a>,
    node: &NodeRef<'a>,
    visit: &mut Visit<'_, 'a>,
) -> ControlFlow<()> {
    let mut current = *node;
    while current.id() != root.id() {
        preceding_siblings(&current, visit)?;
        match filtered_parent(&current) {
            Some(parent) => current = parent,
            None => break,
        }
        if current.id() != root.id() {
            visit(&current)?;
        }
    }
    ControlFlow::Continue(())
}

/// Collects what a walk finds, and puts it in the order that was asked for.
struct Search<'r> {
    rule: &'r MatchRule,
    window_focused: bool,
    /// 0 means no limit.
    limit: usize,
}

impl<'r> Search<'r> {
    fn new(tree: &Tree, rule: &'r MatchRule, limit: usize) -> Self {
        Self {
            rule,
            window_focused: tree.state().focus_id().is_some(),
            limit,
        }
    }

    /// `same_order` says whether `walk` goes in the order of the result. If so it can stop at
    /// the limit; if not, the first results are the last ones it comes across.
    fn run<'a>(
        self,
        same_order: bool,
        walk: impl FnOnce(&mut Visit<'_, 'a>) -> ControlFlow<()>,
    ) -> Vec<FullNodeId> {
        let mut found = Vec::new();
        let _ = walk(&mut |node| {
            if self.rule.matches(node, self.window_focused) {
                found.push(node.id());
                if same_order && self.limit != 0 && found.len() >= self.limit {
                    return ControlFlow::Break(());
                }
            }
            ControlFlow::Continue(())
        });
        if !same_order {
            found.reverse();
            if self.limit != 0 {
                found.truncate(self.limit);
            }
        }
        found
    }
}

/// The node with this id on the bus, if it is `root` or below it.
fn find_in<'a>(tree: &'a Tree, root: &NodeRef<'a>, id: u128) -> Option<NodeRef<'a>> {
    // The id holds the number of a subtree, which the consumer crate keeps to itself. Try the
    // root's own tree before looking through the subtrees that are grafted into it.
    let (_, tree_id) = root.locate();
    let node = u64::try_from(id >> 64)
        .ok()
        .and_then(|local_id| {
            tree.state()
                .node_by_tree_local_id(NodeId(local_id), tree_id)
        })
        .filter(|node| u128::from(node.id()) == id);
    if let Some(node) = node {
        return node.is_descendant_of(root).then_some(node);
    }
    let mut found = None;
    let _ = descend(root, &mut |node| {
        if u128::from(node.id()) == id {
            found = Some(*node);
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    });
    found
}

impl PlatformNode {
    fn resolve_for_collection<T>(
        &self,
        f: impl for<'a> FnOnce(NodeRef<'a>, &'a Tree) -> Result<T>,
    ) -> Result<T> {
        self.resolve_with_context(|node, tree, _| {
            if NodeWrapper::new(&node).supports_collection() {
                f(node, tree)
            } else {
                Err(Error::UnsupportedInterface)
            }
        })
    }

    pub fn supports_collection(&self) -> Result<bool> {
        self.resolve(|node| Ok(NodeWrapper::new(&node).supports_collection()))
    }

    /// The descendants that match, at most `limit` of them unless it is 0.
    pub fn matches(
        &self,
        rule: &MatchRule,
        reverse: bool,
        limit: usize,
    ) -> Result<Vec<FullNodeId>> {
        self.resolve_for_collection(|root, tree| {
            let search = Search::new(tree, rule, limit);
            Ok(if reverse {
                search.run(true, |visit| descend_backward(&root, visit))
            } else {
                search.run(true, |visit| descend(&root, visit))
            })
        })
    }

    /// The matches after `current`, which is the number of a node of the same adapter.
    pub fn matches_from(
        &self,
        current: u128,
        rule: &MatchRule,
        reverse: bool,
        scope: TreeTraversalType,
        limit: usize,
    ) -> Result<Vec<FullNodeId>> {
        self.resolve_for_collection(|root, tree| {
            let Some(current) = find_in(tree, &root, current) else {
                return Ok(Vec::new());
            };
            let search = Search::new(tree, rule, limit);
            Ok(search.run(!reverse, |visit| match scope {
                TreeTraversalType::RestrictChildren => descend(&current, visit),
                TreeTraversalType::RestrictSibling if current.id() != root.id() => {
                    following_siblings(&current, visit)
                }
                TreeTraversalType::RestrictSibling => ControlFlow::Continue(()),
                TreeTraversalType::Inorder => following(&root, &current, visit),
            }))
        })
    }

    /// The matches before `current`. In reverse order the nearest comes first, so that is the
    /// one to ask for with a limit. `limit_scope` leaves out what is not below `current`'s parent.
    pub fn matches_to(
        &self,
        current: u128,
        rule: &MatchRule,
        reverse: bool,
        scope: TreeTraversalType,
        limit_scope: bool,
        limit: usize,
    ) -> Result<Vec<FullNodeId>> {
        self.resolve_for_collection(|root, tree| {
            let Some(current) = find_in(tree, &root, current) else {
                return Ok(Vec::new());
            };
            let search = Search::new(tree, rule, limit);
            Ok(search.run(reverse, |visit| match scope {
                TreeTraversalType::RestrictChildren => descend_backward(&current, visit),
                TreeTraversalType::Inorder if !limit_scope => preceding(&root, &current, visit),
                // Everything before a node and below its parent is in an earlier sibling.
                _ if current.id() != root.id() => preceding_siblings(&current, visit),
                _ => ControlFlow::Continue(()),
            }))
        })
    }

    pub fn active_descendant(&self) -> Result<Option<FullNodeId>> {
        self.resolve_for_collection(|node, _| Ok(node.active_descendant().map(|node| node.id())))
    }
}
