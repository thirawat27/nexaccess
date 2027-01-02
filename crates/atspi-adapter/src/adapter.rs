// Copyright 2022 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.
//
// Modified for nexaccess in 2026 (objects are unregistered on drop, only changed text runs are compared, child events of nodes that are hidden, shown or scrolled; forked from accesskit_atspi_common 0.21.2). See NOTICE.md.

// Derived from Chromium's accessibility abstraction.
// Copyright 2017 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE.chromium file.

use crate::{
    AdapterCallback, CacheEvent, DocumentEvent, Event, ObjectEvent, WindowEvent,
    context::{ActionHandlerNoMut, ActionHandlerWrapper, AppContext, Context},
    filters::{
        Place, Scope, Scopes, focus_apart, has_children, node_filter, scoped_children,
        selection_container,
    },
    focus::with_known_focus,
    ids::IdSet,
    node::{NodeIdOrRoot, NodeWrapper, PlatformNode, PlatformRoot},
    text_attributes::{UnchangedFormats, changed_children_differ_from_neighbors, supports_text},
    text_index::offset_of,
    util::WindowBounds,
};
use accesskit::{ActionHandler, NodeId, Role, TreeId, TreeUpdate};
use accesskit_consumer::{FilterResult, FullNodeId, NodeRef, Tree, TreeChangeHandler, TreeState};
use atspi_common::{InterfaceSet, Politeness, State};
use std::fmt::{Debug, Formatter};
use std::{
    iter::successors,
    rc::Rc,
    sync::{
        Arc, RwLock,
        atomic::{AtomicUsize, Ordering},
    },
};

struct AdapterChangeHandler<'a> {
    adapter: &'a Adapter,
    added_nodes: IdSet,
    removed_nodes: IdSet,
    checked_children: IdSet,
    checked_text_change: IdSet,
    text_attributes_changed: IdSet,
    selection_changed: IdSet,
    /// Whether the relations that nodes declare to each other may not be the same any more.
    relations_changed: bool,
    old_scopes: Scopes,
    new_scopes: Scopes,
    unchanged_formats: UnchangedFormats,
    /// The node of an update that has no other one.
    only_changed: Option<(NodeId, TreeId)>,
    checked_focus: bool,
}

impl<'a> AdapterChangeHandler<'a> {
    fn new(adapter: &'a Adapter) -> Self {
        Self {
            adapter,
            added_nodes: IdSet::default(),
            removed_nodes: IdSet::default(),
            checked_children: IdSet::default(),
            checked_text_change: IdSet::default(),
            text_attributes_changed: IdSet::default(),
            selection_changed: IdSet::default(),
            relations_changed: false,
            old_scopes: Scopes::default(),
            new_scopes: Scopes::default(),
            unchanged_formats: UnchangedFormats::default(),
            only_changed: None,
            checked_focus: false,
        }
    }

    /// Add `node`, at `place` in the new state, to the bus. `old_state` is the state in which it was
    /// not there, if it can have been in the tree already.
    fn add_node(&mut self, node: &NodeRef, place: Place, old_state: Option<&TreeState>) {
        let id = node.id();
        if !self.added_nodes.insert(id) {
            return;
        }

        let role = node.role();
        let is_root = node.is_root();
        let wrapper = NodeWrapper::with_place(node, place);
        let interfaces = wrapper.interfaces();
        self.adapter.register_interfaces(node.id(), interfaces);
        self.adapter.emit_cache_added(node.id());
        if is_root && role == Role::Window {
            let adapter_index = self
                .adapter
                .context
                .read_app_context()
                .adapter_index(self.adapter.id)
                .unwrap();
            self.adapter.window_created(adapter_index, node.id());
        }

        let live = wrapper.live();
        if live != Politeness::None
            // Going back in a live log must not speak it again.
            && !old_state.is_some_and(|state| was_scrolled_away(node, state))
            && let Some(name) = wrapper.name() {
                self.adapter
                    .emit_object_event(node.id(), ObjectEvent::Announcement(name, live));
            }
    }

    /// Add `node`, which was not on the bus in `old_state`, with what is in it.
    fn add_subtree(&mut self, node: &NodeRef, old_state: &TreeState) {
        let (place, scope) = (self.new_scopes.place(node), Rc::new(self.new_scopes.of(node)));
        let old_result = filter_in(node, old_state, &self.old_scopes);
        self.add_subtree_in(node, place, scope, old_state, old_result);
    }

    /// `place` and `scope` are that of `node` and that of what is in it, and `old_result` is what
    /// [`filter_in`] gives for it in `old_state`.
    fn add_subtree_in(
        &mut self,
        node: &NodeRef,
        place: Place,
        scope: Rc<Scope>,
        old_state: &TreeState,
        old_result: Option<FilterResult>,
    ) {
        if old_result != Some(FilterResult::Include) {
            self.add_node(node, place, Some(old_state));
        }
        if !has_children(node) {
            return;
        }
        for (child, scope) in scoped_children(node, scope, false) {
            let old_result = filter_below(&child, node, old_result, old_state, &self.old_scopes);
            let place = Place::below(Some(*node), &scope);
            self.add_subtree_in(&child, place, scope.child(&child), old_state, old_result);
        }
    }

    /// Remove `node`, which was at `place` in the old state, from the bus.
    fn remove_node(&mut self, node: &NodeRef, place: Place) {
        let id = node.id();
        if !self.removed_nodes.insert(id) {
            return;
        }

        let role = node.role();
        let is_root = node.is_root();
        let wrapper = NodeWrapper::with_place(node, place);
        if is_root && role == Role::Window {
            self.adapter.window_destroyed(node.id());
        }
        self.adapter
            .emit_object_event(node.id(), ObjectEvent::StateChanged(State::Defunct, true));
        self.adapter.emit_cache_removed(node.id());
        self.adapter
            .unregister_interfaces(node.id(), wrapper.interfaces());
    }

    /// Remove `node`, which is not on the bus in `new_state`, with what is in it.
    fn remove_subtree(&mut self, node: &NodeRef, new_state: &TreeState) {
        let (place, scope) = (self.old_scopes.place(node), Rc::new(self.old_scopes.of(node)));
        let new_result = filter_in(node, new_state, &self.new_scopes);
        self.remove_subtree_in(node, place, scope, new_state, new_result);
    }

    /// `place` and `scope` are that of `node` and that of what is in it, and `new_result` is what
    /// [`filter_in`] gives for it in `new_state`.
    fn remove_subtree_in(
        &mut self,
        node: &NodeRef,
        place: Place,
        scope: Rc<Scope>,
        new_state: &TreeState,
        new_result: Option<FilterResult>,
    ) {
        for (child, scope) in scoped_children(node, scope, false) {
            let new_result = filter_below(&child, node, new_result, new_state, &self.new_scopes);
            let place = Place::below(Some(*node), &scope);
            self.remove_subtree_in(&child, place, scope.child(&child), new_state, new_result);
        }
        if new_result != Some(FilterResult::Include) {
            self.remove_node(node, place);
        }
    }

    /// Add a node on the bus with what is in it, as far as it was not there in `old_state`.
    fn add_if_new(&mut self, node: &NodeRef, old_state: &TreeState) {
        match filter_in(node, old_state, &self.old_scopes) {
            Some(FilterResult::Include) => {}
            // What is in it was there already.
            Some(FilterResult::ExcludeNode) => {
                self.add_node(node, self.new_scopes.place(node), Some(old_state));
            }
            _ => self.add_subtree(node, old_state),
        }
    }

    /// Remove a node that was on the bus with what is in it, as far as it is not there in
    /// `new_state`. One that is not in the tree any more is removed in `node_removed`.
    fn remove_if_gone(&mut self, node: &NodeRef, new_state: &TreeState) {
        match filter_in(node, new_state, &self.new_scopes) {
            None | Some(FilterResult::Include) => {}
            Some(FilterResult::ExcludeNode) => self.remove_node(node, self.old_scopes.place(node)),
            Some(FilterResult::ExcludeSubtree) => self.remove_subtree(node, new_state),
        }
    }

    /// Tell which children a node on the bus has got and lost. A child can come or go without a
    /// change of its own, if what it is in is scrolled or a node beside it moves, so this also
    /// puts those on the bus that were not there, and takes away those that no longer are.
    fn check_children(&mut self, old_node: &NodeRef, new_node: &NodeRef) {
        let id = new_node.id();
        if !self.checked_children.insert(id) {
            return;
        }
        let old_children = self.old_scopes.children(old_node);
        let new_children = self.new_scopes.children(new_node);
        // A node is the child of one parent once, so what the lists share at either end is in
        // both and needs no set; only what lies between them can have come or gone.
        let is_same = |(old, new): &(&NodeRef, &NodeRef)| old.id() == new.id();
        let prefix = old_children.iter().zip(&new_children).take_while(is_same).count();
        let suffix = old_children[prefix..]
            .iter()
            .rev()
            .zip(new_children[prefix..].iter().rev())
            .take_while(is_same)
            .count();
        let old_middle = &old_children[prefix..old_children.len() - suffix];
        let new_middle = &new_children[prefix..new_children.len() - suffix];
        // Sets, because comparing two long lists item by item takes quadratic time.
        let old_ids: IdSet = old_middle.iter().map(NodeRef::id).collect();
        let new_ids: IdSet = new_middle.iter().map(NodeRef::id).collect();
        for (index, child) in new_middle.iter().enumerate() {
            if !old_ids.contains(&child.id()) {
                self.add_if_new(child, old_node.tree_state);
                self.adapter
                    .emit_object_event(id, ObjectEvent::ChildAdded(prefix + index, child.id()));
            }
        }
        for child in old_middle {
            if !new_ids.contains(&child.id()) {
                self.adapter
                    .emit_object_event(id, ObjectEvent::ChildRemoved(child.id()));
                self.remove_if_gone(child, new_node.tree_state);
            }
        }
    }

    /// [`Self::check_children`] for a changed node, unless its change can't make a difference to
    /// them. What changes in the children themselves is checked when they are gone through.
    fn check_own_children(&mut self, old_node: &NodeRef, new_node: &NodeRef) {
        let (old, new) = (old_node.data(), new_node.data());
        if old.children() != new.children()
            || old.tree_id() != new.tree_id()
            || (has_children(new_node) && self.old_scopes.of(old_node) != self.new_scopes.of(new_node))
        {
            self.check_children(old_node, new_node);
        }
    }

    /// [`Self::check_children`] for a node that keeps the focus, if what it is in is hidden or shown.
    /// It stays on the bus, without a change of its own, but what is in it doesn't.
    fn check_children_of_focus(&mut self, old_state: &TreeState, new_state: &TreeState) {
        if std::mem::replace(&mut self.checked_focus, true) {
            return;
        }
        if let (Some(old_focus), Some(new_focus)) = (old_state.focus(), new_state.focus())
            && old_focus.id() == new_focus.id()
            && old_focus.is_hidden() != new_focus.is_hidden()
        {
            self.check_children(&old_focus, &new_focus);
        }
    }

    /// [`Self::check_children`] for the node on the bus that a changed node is in.
    fn check_children_of_parent(&mut self, old_place: &Place, new_place: &Place) {
        // If it has moved, what it was in and what it is in have changed themselves.
        if let (Some(old_parent), Some(new_parent)) = (old_place.parent, new_place.parent)
            && old_parent.id() == new_parent.id()
        {
            self.check_children(&old_parent, &new_parent);
        }
    }

    /// What is in a node has another parent when the node itself comes to the bus or leaves it,
    /// and may come or leave with it: only a node on the bus clips what is in it.
    fn check_children_of_other_parent(&mut self, old_node: &NodeRef, new_node: &NodeRef) {
        for child in self.new_scopes.children(new_node) {
            if filter_in(&child, old_node.tree_state, &self.old_scopes) == Some(FilterResult::Include) {
                NodeWrapper::new(&child).emit_parent_changed(self.adapter);
            }
            self.add_if_new(&child, old_node.tree_state);
        }
        for child in self.old_scopes.children(old_node) {
            self.remove_if_gone(&child, new_node.tree_state);
        }
    }

    fn emit_text_change_if_needed_parent(&mut self, old_node: &NodeRef, new_node: &NodeRef) {
        let id = new_node.id();
        if self.checked_text_change.contains(&id)
            || !supports_text(new_node)
            || !supports_text(old_node)
        {
            return;
        }
        self.checked_text_change.insert(id);
        let (start_index, old_text, new_text) = changed_text(old_node, new_node);

        let mut old_chars = old_text.chars();
        let mut new_chars = new_text.chars();
        let mut prefix_usv_count = start_index;
        let mut prefix_byte_count = 0;
        loop {
            match (old_chars.next(), new_chars.next()) {
                (Some(old_char), Some(new_char)) if old_char == new_char => {
                    prefix_usv_count += 1;
                    prefix_byte_count += new_char.len_utf8();
                }
                (None, None) => return,
                _ => break,
            }
        }

        let suffix_byte_count = old_text[prefix_byte_count..]
            .chars()
            .rev()
            .zip(new_text[prefix_byte_count..].chars().rev())
            .take_while(|(old_char, new_char)| old_char == new_char)
            .fold(0, |count, (c, _)| count + c.len_utf8());

        let old_content = &old_text[prefix_byte_count..old_text.len() - suffix_byte_count];
        if let Ok(length) = old_content.chars().count().try_into()
            && length > 0 {
                self.adapter.emit_object_event(
                    id,
                    ObjectEvent::TextRemoved {
                        start_index: prefix_usv_count,
                        length,
                        content: old_content.to_string(),
                    },
                );
            }

        let new_content = &new_text[prefix_byte_count..new_text.len() - suffix_byte_count];
        if let Ok(length) = new_content.chars().count().try_into()
            && length > 0 {
                self.adapter.emit_object_event(
                    id,
                    ObjectEvent::TextInserted {
                        start_index: prefix_usv_count,
                        length,
                        content: new_content.to_string(),
                    },
                );
            }
    }

    fn emit_text_change_if_needed(
        &mut self,
        (old_node, old_place): (&NodeRef, &Place),
        (new_node, new_place): (&NodeRef, &Place),
    ) {
        // For example, when the caret moves in a long text.
        if self.only_changed == Some(new_node.locate()) && !may_change_text(old_node, new_node) {
            return;
        }
        if let Role::TextRun | Role::GenericContainer = new_node.role() {
            if let (Some(old_parent), Some(new_parent)) = (old_place.parent, new_place.parent) {
                self.emit_text_change_if_needed_parent(&old_parent, &new_parent);
            }
        } else {
            self.emit_text_change_if_needed_parent(old_node, new_node);
        }
    }

    fn emit_text_attributes_change_if_needed(
        &mut self,
        (old_node, old_place): (&NodeRef, &Place),
        (new_node, new_place): (&NodeRef, &Place),
    ) {
        let (old_root, new_root) = if supports_text(new_node) {
            (*old_node, *new_node)
        } else if let Role::TextRun | Role::GenericContainer = new_node.role() {
            match (old_place.parent, new_place.parent) {
                (Some(old_parent), Some(new_parent)) => (old_parent, new_parent),
                _ => return,
            }
        } else {
            return;
        };
        if !supports_text(&old_root)
            || !supports_text(&new_root)
            || self.text_attributes_changed.contains(&new_root.id())
        {
            return;
        }
        if self.unchanged_formats.differ(old_node, new_node)
            || (old_node.data().children() != new_node.data().children()
                && (changed_children_differ_from_neighbors(new_node, old_node, &new_root)
                    || changed_children_differ_from_neighbors(old_node, new_node, &old_root)))
        {
            self.text_attributes_changed.insert(new_root.id());
            self.adapter
                .emit_object_event(new_root.id(), ObjectEvent::TextAttributesChanged);
        }
    }

    fn emit_text_selection_change(&self, old_node: Option<&NodeRef>, new_node: &NodeRef) {
        if !supports_text(new_node) {
            return;
        }
        let Some(old_node) = old_node else {
            if let Some(selection) = new_node.text_selection()
                && !selection.is_degenerate() {
                    self.adapter
                        .emit_object_event(new_node.id(), ObjectEvent::TextSelectionChanged);
                }
            if let Some(selection_focus) = new_node.text_selection_focus()
                && let Ok(offset) = offset_of(new_node, &selection_focus).try_into() {
                    self.adapter
                        .emit_object_event(new_node.id(), ObjectEvent::CaretMoved(offset));
                }
            return;
        };
        if !old_node.is_focused() || new_node.raw_text_selection() == old_node.raw_text_selection()
        {
            return;
        }

        if let Some(selection) = new_node.text_selection()
            && (!selection.is_degenerate()
                || old_node
                    .text_selection()
                    .map(|selection| !selection.is_degenerate())
                    .unwrap_or(false))
            {
                self.adapter
                    .emit_object_event(new_node.id(), ObjectEvent::TextSelectionChanged);
            }

        let old_caret_position = old_node
            .raw_text_selection()
            .map(|selection| selection.focus);
        let new_caret_position = new_node
            .raw_text_selection()
            .map(|selection| selection.focus);
        if old_caret_position != new_caret_position
            && let Some(selection_focus) = new_node.text_selection_focus()
                && let Ok(offset) = offset_of(new_node, &selection_focus).try_into() {
                    self.adapter
                        .emit_object_event(new_node.id(), ObjectEvent::CaretMoved(offset));
                }
    }

    fn enqueue_selection_changed_if_needed_parent(&mut self, node: NodeRef) {
        if !node.is_container_with_selectable_children() {
            return;
        }
        let id = node.id();
        if self.selection_changed.contains(&id) {
            return;
        }
        self.selection_changed.insert(id);
    }

    fn enqueue_selection_changed_if_needed(&mut self, node: &NodeRef) {
        if let Some(node) = selection_container(node) {
            self.enqueue_selection_changed_if_needed_parent(node);
        }
    }

    /// `focus` has the focused node and its ancestors, from there up. Orca follows the first of
    /// several containers whose selections change together, so the one with the focus goes first
    /// (AccessKit #936).
    fn emit_selection_changed(&mut self, focus: &[FullNodeId]) {
        // A container that has just come has a selection, but no other one than before. Orca takes
        // only one of several at once, which should be what the user has chosen (AccessKit #667).
        let mut changed: Vec<_> = self
            .selection_changed
            .iter()
            .filter(|id| !self.removed_nodes.contains(id) && !self.added_nodes.contains(id))
            .copied()
            .collect();
        changed.sort_by_key(|id| focus.iter().position(|node| node == id).unwrap_or(usize::MAX));
        for id in changed {
            self.adapter
                .emit_object_event(id, ObjectEvent::SelectionChanged);
        }
    }
}

impl TreeChangeHandler for AdapterChangeHandler<'_> {
    fn node_added(&mut self, node: &NodeRef) {
        self.relations_changed = true;
        let place = self.new_scopes.place(node);
        if place.result == FilterResult::Include {
            self.add_node(node, place, None);
            if node.is_selected() == Some(true) {
                self.enqueue_selection_changed_if_needed(node);
            }
        }
    }

    fn node_updated(&mut self, old_node: &NodeRef, new_node: &NodeRef) {
        if old_node.data().is_hidden() != new_node.data().is_hidden()
            || old_node.parent_id() != new_node.parent_id()
        {
            self.check_children_of_focus(old_node.tree_state, new_node.tree_state);
        }
        let old_place = self.old_scopes.place(old_node);
        let new_place = self.new_scopes.place(new_node);
        self.emit_text_change_if_needed((old_node, &old_place), (new_node, &new_place));
        self.emit_text_attributes_change_if_needed((old_node, &old_place), (new_node, &new_place));
        let filter_old = old_place.result;
        let filter_new = new_place.result;
        self.relations_changed |=
            filter_new != filter_old || may_change_relations(old_node, new_node, &new_place);
        if filter_new != filter_old {
            if filter_new == FilterResult::Include {
                if filter_old == FilterResult::ExcludeSubtree {
                    self.add_subtree(new_node, old_node.tree_state);
                } else {
                    self.add_node(new_node, new_place, Some(old_node.tree_state));
                    self.check_children_of_other_parent(old_node, new_node);
                }
            } else if filter_old == FilterResult::Include {
                if filter_new == FilterResult::ExcludeSubtree {
                    self.remove_subtree(old_node, new_node.tree_state);
                } else {
                    self.remove_node(old_node, old_place);
                    self.check_children_of_other_parent(old_node, new_node);
                }
            }
        } else if filter_new == FilterResult::Include {
            let old_wrapper = NodeWrapper::with_place(old_node, old_place);
            let new_wrapper = NodeWrapper::with_place(new_node, new_place);
            let old_interfaces = old_wrapper.interfaces();
            let new_interfaces = new_wrapper.interfaces();
            let kept_interfaces = old_interfaces & new_interfaces;
            self.adapter
                .unregister_interfaces(new_wrapper.id(), old_interfaces ^ kept_interfaces);
            self.adapter
                .register_interfaces(new_node.id(), new_interfaces ^ kept_interfaces);
            let bounds = *self.adapter.context.read_root_window_bounds();
            new_wrapper.notify_changes(&bounds, self.adapter, &old_wrapper);
            self.check_own_children(old_node, new_node);
            new_wrapper.notify_document_changes(self.adapter, &old_wrapper);
            self.emit_text_selection_change(Some(old_node), new_node);
        }
        if filter_new != filter_old || may_change_siblings(old_node, new_node, &new_place) {
            self.check_children_of_parent(&old_place, &new_place);
        }
        // Not if an item that is selected all along is only scrolled out of sight or into it.
        if new_node.is_selected() != old_node.is_selected() {
            if filter_new == FilterResult::Include {
                self.enqueue_selection_changed_if_needed(new_node);
            } else if filter_old == FilterResult::Include {
                self.enqueue_selection_changed_if_needed(old_node);
            }
        }
    }

    fn focus_moved(&mut self, old_node: Option<&NodeRef>, new_node: Option<&NodeRef>) {
        // A node with the focus is on the bus even if it is hidden, and so is what is in it.
        self.relations_changed |= match (old_node, new_node) {
            (Some(old_node), Some(new_node)) => {
                filter_differs(old_node, new_node.tree_state)
                    || filter_differs(new_node, old_node.tree_state)
            }
            _ => true,
        };
        if let (None, Some(new_node)) = (old_node, new_node) {
            if let Some(root_window) = root_window(new_node.tree_state) {
                self.adapter.window_activated(&NodeWrapper::new(&root_window));
            }
        } else if let (Some(old_node), None) = (old_node, new_node)
            && let Some(root_window) = root_window(old_node.tree_state) {
                self.adapter.window_deactivated(&NodeWrapper::new(&root_window));
            }
        if let Some(node) = new_node {
            self.adapter
                .emit_object_event(node.id(), ObjectEvent::StateChanged(State::Focused, true));
            self.emit_text_selection_change(None, node);
        }
        if let Some(node) = old_node {
            self.adapter
                .emit_object_event(node.id(), ObjectEvent::StateChanged(State::Focused, false));
        }
    }

    fn node_removed(&mut self, node: &NodeRef) {
        self.relations_changed = true;
        let place = self.old_scopes.place(node);
        if place.result == FilterResult::Include {
            self.remove_node(node, place);
            if node.is_selected() == Some(true) {
                self.enqueue_selection_changed_if_needed(node);
            }
        }
    }
}

/// What may differ between the texts of two states of a node, and the index of the character it
/// starts at. The text runs before and after are the same in both and are left out, so that a key
/// press in a long document doesn't copy and compare all of it.
fn changed_text(old_node: &NodeRef, new_node: &NodeRef) -> (i32, String, String) {
    changed_runs(old_node, new_node).unwrap_or_else(|| {
        (
            0,
            old_node.document_range().text(),
            new_node.document_range().text(),
        )
    })
}

/// [`changed_text`] if all children are text runs. `None` too for a password input, whose text is
/// masked or not depending on all of it.
fn changed_runs(old_node: &NodeRef, new_node: &NodeRef) -> Option<(i32, String, String)> {
    if old_node.is_password_input() || new_node.is_password_input() {
        return None;
    }
    let is_same = |old: &NodeRef, new: &NodeRef| {
        Some(old.id() == new.id() && run_text(old)? == run_text(new)?)
    };
    let mut old_runs = old_node.children().peekable();
    let mut new_runs = new_node.children().peekable();
    let mut start = 0;
    while let (Some(old), Some(new)) = (old_runs.peek(), new_runs.peek())
        && is_same(old, new)?
    {
        start += run_text(new)?.chars().count();
        old_runs.next();
        new_runs.next();
    }
    // Then from the last, up to those that are not the same, which are the last ones that differ.
    let (old_last, new_last) = loop {
        match (old_runs.next_back(), new_runs.next_back()) {
            (Some(old), Some(new)) if is_same(&old, &new)? => {}
            last => break last,
        }
    };
    Some((
        start.try_into().ok()?,
        old_runs.chain(old_last).map(|run| run_text(&run)).collect::<Option<_>>()?,
        new_runs.chain(new_last).map(|run| run_text(&run)).collect::<Option<_>>()?,
    ))
}

/// The text of a text run. `None` if it is not one, or says that it has text but not which.
fn run_text<'a>(node: &NodeRef<'a>) -> Option<&'a str> {
    let data = node.data();
    if data.role() != Role::TextRun {
        return None;
    }
    match data.character_lengths() {
        [] => Some(""),
        _ => data.value(),
    }
}

/// Whether a node was in `state` too, and not hidden, but out of sight in one that clips it.
fn was_scrolled_away(node: &NodeRef, state: &TreeState) -> bool {
    state
        .node_by_id(node.id())
        .is_some_and(|old| !old.is_hidden() && node_filter(&old) == FilterResult::ExcludeSubtree)
}

/// Whether a node of one state of the tree is on the bus in another state, if it is in that.
/// `scopes` are those of `state`.
fn filter_in(node: &NodeRef, state: &TreeState, scopes: &Scopes) -> Option<FilterResult> {
    state.node_by_id(node.id()).map(|node| scopes.filter(&node))
}

/// [`filter_in`] for a node that is in `parent`, given what that gives for `parent`. If it is left
/// out with what is in it, that need not be found again for each child, unless it has the focus, or
/// it is in a plain container that has it, or something was moved.
fn filter_below(
    node: &NodeRef,
    parent: &NodeRef,
    parent_result: Option<FilterResult>,
    state: &TreeState,
    scopes: &Scopes,
) -> Option<FilterResult> {
    let node = state.node_by_id(node.id())?;
    let is_left_out = parent_result == Some(FilterResult::ExcludeSubtree)
        && node.parent_id() == Some(parent.id())
        && !node.is_focused();
    Some(if is_left_out { FilterResult::ExcludeSubtree } else { scopes.filter(&node) })
}

/// Whether the text that `new_node` is or has can be another one, if nothing else has changed.
fn may_change_text(old_node: &NodeRef, new_node: &NodeRef) -> bool {
    let (old, new) = (old_node.data(), new_node.data());
    // What is hidden or has the focus decides which node the text is in.
    old_node.tree_state.focus_id() != new_node.tree_state.focus_id()
        || old.is_hidden() != new.is_hidden()
        || old.role() != new.role()
        || old.children() != new.children()
        || old.tree_id() != new.tree_id()
        || (new.role() == Role::TextRun
            && (old.value() != new.value() || old.character_lengths() != new.character_lengths()))
}

/// Whether a change of a node, other than of its own filter, can put other nodes that are in the
/// same node on the bus, or take them away. `place` is that of `new_node`.
fn may_change_siblings(old_node: &NodeRef, new_node: &NodeRef, place: &Place) -> bool {
    let (old, new) = (old_node.data(), new_node.data());
    // The children of a node that is not on the bus are those of the node it is in. Where that is
    // clipped, accesskit_consumer doesn't look past a hidden node with children for the next one.
    ((place.result == FilterResult::ExcludeNode || (new.is_hidden() && place.in_clipped))
        && old.children() != new.children())
        || (old.transform() != new.transform() && place.in_clipped)
        || (old.bounds() != new.bounds() && is_clipped(new_node, place))
}

/// Whether a node that is in two states of the tree is on the bus in one but not the other.
fn filter_differs(node: &NodeRef, other_state: &TreeState) -> bool {
    other_state.node_by_id(node.id()).map(|node| node_filter(&node)) != Some(node_filter(node))
}

/// Whether the relations that `new_node` declares, or the nodes that are on the bus, may differ
/// from those of `old_node`, other than through its own filter. What is in a node is on the bus
/// or not depending on where the node is and whether it clips what is in it. `place` is that of
/// `new_node`.
fn may_change_relations(old_node: &NodeRef, new_node: &NodeRef, place: &Place) -> bool {
    let (old, new) = (old_node.data(), new_node.data());
    old.role() != new.role()
        || old.children() != new.children()
        || old.controls() != new.controls()
        || old.labelled_by() != new.labelled_by()
        || old.described_by() != new.described_by()
        || old.details() != new.details()
        || old.flow_to() != new.flow_to()
        || old.owns() != new.owns()
        || old.radio_group() != new.radio_group()
        || old.member_of() != new.member_of()
        || old.popup_for() != new.popup_for()
        || old.error_message() != new.error_message()
        || old.invalid() != new.invalid()
        || old.transform() != new.transform()
        || old.clips_children() != new.clips_children()
        || (old.bounds() != new.bounds() && (new.clips_children() || is_clipped(new_node, place)))
}

/// Whether the bounds of `node` decide what of it, or of the nodes beside it, is on the bus.
/// Text runs and plain containers are only on it themselves if they have the focus.
fn is_clipped(node: &NodeRef, place: &Place) -> bool {
    place.in_clipped
        && (place.result == FilterResult::Include
            || !matches!(node.role(), Role::TextRun | Role::GenericContainer))
}

/// The nodes that are published on the bus, the root first, with their interfaces.
fn published(state: &TreeState) -> Vec<(FullNodeId, InterfaceSet)> {
    let root = state.root();
    let mut objects = Vec::new();
    objects.push((root.id(), NodeWrapper::with_place(&root, Place::of(&root)).interfaces()));
    add_children(root, Rc::new(Scope::of(&root)), &mut objects);
    if let Some((node, place, scope)) = focus_apart(state) {
        objects.push((node.id(), NodeWrapper::with_place(&node, place).interfaces()));
        add_children(node, scope, &mut objects);
    }
    objects
}

/// Append the descendants of `node`, whose children are in `scope`.
fn add_children(
    node: NodeRef<'_>,
    scope: Rc<Scope>,
    objects: &mut Vec<(FullNodeId, InterfaceSet)>,
) {
    for (child, scope) in scoped_children(&node, scope, false) {
        let wrapper = NodeWrapper::with_place(&child, Place::below(Some(node), &scope));
        objects.push((child.id(), wrapper.interfaces()));
        if has_children(&child) {
            add_children(child, scope.child(&child), objects);
        }
    }
}

static NEXT_ADAPTER_ID: AtomicUsize = AtomicUsize::new(0);

/// If you use this function, you must ensure that only one adapter at a time
/// has a given ID.
pub fn next_adapter_id() -> usize {
    NEXT_ADAPTER_ID.fetch_add(1, Ordering::Relaxed)
}

pub struct Adapter {
    id: usize,
    callback: Box<dyn AdapterCallback + Send + Sync>,
    context: Arc<Context>,
}

impl Debug for Adapter {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Adapter")
            .field("id", &self.id)
            .field("callback", &"AdapterCallback")
            .field("context", &self.context)
            .finish()
    }
}

impl Adapter {
    pub fn new(
        app_context: &Arc<RwLock<AppContext>>,
        callback: impl 'static + AdapterCallback + Send + Sync,
        initial_state: TreeUpdate,
        is_window_focused: bool,
        root_window_bounds: WindowBounds,
        action_handler: impl 'static + ActionHandler + Send,
    ) -> Self {
        let id = next_adapter_id();
        Self::with_id(
            id,
            app_context,
            callback,
            initial_state,
            is_window_focused,
            root_window_bounds,
            action_handler,
        )
    }

    pub fn with_id(
        id: usize,
        app_context: &Arc<RwLock<AppContext>>,
        callback: impl 'static + AdapterCallback + Send + Sync,
        initial_state: TreeUpdate,
        is_window_focused: bool,
        root_window_bounds: WindowBounds,
        action_handler: impl 'static + ActionHandler + Send,
    ) -> Self {
        Self::with_wrapped_action_handler(
            id,
            app_context,
            callback,
            initial_state,
            is_window_focused,
            root_window_bounds,
            Arc::new(ActionHandlerWrapper::new(action_handler)),
        )
    }

    /// This is an implementation detail of `accesskit_unix`, required for
    /// robust state transitions with minimal overhead.
    pub fn with_wrapped_action_handler(
        id: usize,
        app_context: &Arc<RwLock<AppContext>>,
        callback: impl 'static + AdapterCallback + Send + Sync,
        initial_state: TreeUpdate,
        is_window_focused: bool,
        root_window_bounds: WindowBounds,
        action_handler: Arc<dyn ActionHandlerNoMut + Send + Sync>,
    ) -> Self {
        let tree = Tree::new(with_known_focus(initial_state, None), is_window_focused);
        let focus_id = tree.state().focus().map(|node| node.id());
        let context = Context::new(app_context, tree, action_handler, root_window_bounds);
        context.write_app_context().push_adapter(id, &context);
        let adapter = Self {
            id,
            callback: Box::new(callback),
            context,
        };
        adapter.register_tree();
        if let Some(id) = focus_id {
            adapter.emit_object_event(id, ObjectEvent::StateChanged(State::Focused, true));
        }
        adapter
    }

    fn register_tree(&self) {
        let (adapter_index, root_id, objects_to_add) = {
            let tree = self.context.read_tree();
            let tree_state = tree.state();
            let mut app_context = self.context.write_app_context();
            app_context.toolkit_name = Some(tree_state.toolkit_name().to_string());
            app_context.toolkit_version = tree_state.toolkit_version().map(|s| s.to_string());
            let adapter_index = app_context.adapter_index(self.id).unwrap();
            (adapter_index, tree_state.root_id(), published(tree_state))
        };

        for (id, interfaces) in objects_to_add {
            self.register_interfaces(id, interfaces);
            if id == root_id {
                self.window_created(adapter_index, id);
            }
        }
    }

    pub fn platform_node(&self, id: FullNodeId) -> PlatformNode {
        PlatformNode::new(&self.context, self.id, id)
    }

    pub fn root_id(&self) -> FullNodeId {
        self.context.read_tree().state().root_id()
    }

    pub fn platform_root(&self) -> PlatformRoot {
        PlatformRoot::new(&self.context.app_context)
    }

    fn register_interfaces(&self, id: FullNodeId, new_interfaces: InterfaceSet) {
        if new_interfaces == InterfaceSet::empty() {
            return;
        }
        self.callback.register_interfaces(self, id, new_interfaces);
    }

    fn unregister_interfaces(&self, id: FullNodeId, old_interfaces: InterfaceSet) {
        if old_interfaces == InterfaceSet::empty() {
            return;
        }
        self.callback
            .unregister_interfaces(self, id, old_interfaces);
    }

    pub(crate) fn emit_object_event(&self, target: FullNodeId, event: ObjectEvent) {
        let target = NodeIdOrRoot::Node(target);
        self.callback
            .emit_event(self, Event::Object { target, event });
    }

    fn emit_root_object_event(&self, event: ObjectEvent) {
        let target = NodeIdOrRoot::Root;
        self.callback
            .emit_event(self, Event::Object { target, event });
    }

    pub(crate) fn emit_document_event(&self, target: FullNodeId, event: DocumentEvent) {
        self.callback
            .emit_event(self, Event::Document { target, event });
    }

    fn emit_cache_added(&self, target: FullNodeId) {
        self.callback
            .emit_event(self, Event::Cache(CacheEvent::Added(target)));
    }

    fn emit_cache_removed(&self, target: FullNodeId) {
        self.callback
            .emit_event(self, Event::Cache(CacheEvent::Removed(target)));
    }

    pub fn set_root_window_bounds(&mut self, new_bounds: WindowBounds) {
        let mut bounds = self.context.root_window_bounds.write().unwrap();
        *bounds = new_bounds;
    }

    pub fn update(&mut self, update: TreeUpdate) {
        let mut handler = AdapterChangeHandler::new(self);
        if let [(id, _)] = update.nodes[..] {
            handler.only_changed = Some((id, update.tree_id));
        }
        let mut tree = self.context.tree.write().unwrap();
        let update = with_known_focus(update, Some(tree.state()));
        tree.update_and_process_changes(update, &mut handler);
        self.context.clear_derived(handler.relations_changed);
        let focus: Vec<_> = successors(tree.state().focus(), NodeRef::parent)
            .map(|node| node.id())
            .collect();
        drop(tree);
        handler.emit_selection_changed(&focus);
    }

    pub fn update_window_focus_state(&mut self, is_focused: bool) {
        let mut handler = AdapterChangeHandler::new(self);
        let mut tree = self.context.tree.write().unwrap();
        tree.update_host_focus_state_and_process_changes(is_focused, &mut handler);
        self.context.clear_derived(true);
    }

    fn window_created(&self, adapter_index: usize, window: FullNodeId) {
        self.emit_root_object_event(ObjectEvent::ChildAdded(adapter_index, window));
    }

    fn window_activated(&self, window: &NodeWrapper<'_>) {
        self.callback.emit_event(
            self,
            Event::Window {
                target: window.id(),
                name: window.name().unwrap_or_default(),
                event: WindowEvent::Activated,
            },
        );
        self.emit_object_event(window.id(), ObjectEvent::StateChanged(State::Active, true));
        self.emit_root_object_event(ObjectEvent::ActiveDescendantChanged(window.id()));
    }

    fn window_deactivated(&self, window: &NodeWrapper<'_>) {
        self.callback.emit_event(
            self,
            Event::Window {
                target: window.id(),
                name: window.name().unwrap_or_default(),
                event: WindowEvent::Deactivated,
            },
        );
        self.emit_object_event(window.id(), ObjectEvent::StateChanged(State::Active, false));
    }

    fn window_destroyed(&self, window: FullNodeId) {
        self.emit_root_object_event(ObjectEvent::ChildRemoved(window));
    }

    pub fn id(&self) -> usize {
        self.id
    }

    pub fn is_window_focused(&self) -> bool {
        self.context.read_tree().state().is_host_focused()
    }

    pub fn root_window_bounds(&self) -> WindowBounds {
        *self.context.read_root_window_bounds()
    }

    /// This is an implementation detail of `accesskit_unix`, required for
    /// robust state transitions with minimal overhead.
    pub fn wrapped_action_handler(&self) -> Arc<dyn ActionHandlerNoMut + Send + Sync> {
        Arc::clone(&self.context.action_handler)
    }
}

fn root_window(current_state: &TreeState) -> Option<NodeRef<'_>> {
    const WINDOW_ROLES: &[Role] = &[Role::AlertDialog, Role::Dialog, Role::Window];
    let root = current_state.root();
    if WINDOW_ROLES.contains(&root.role()) {
        Some(root)
    } else {
        None
    }
}

impl Drop for Adapter {
    fn drop(&mut self) {
        let (root_id, objects) = {
            let tree = self.context.read_tree();
            (tree.state().root_id(), published(tree.state()))
        };
        self.window_destroyed(root_id);
        // The object server owns the interfaces of every node until they are
        // unregistered; without this they outlive the adapter.
        for (id, interfaces) in objects {
            self.unregister_interfaces(id, interfaces);
        }
        // Note: We deliberately do the following here, not in a Drop
        // implementation on context, because AppContext owns a second
        // strong reference to Context, and we need that to be released.
        self.context.write_app_context().remove_adapter(self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::Adapter;
    use crate::{AdapterCallback, AppContext, CacheEvent, Event, InterfaceSet, WindowBounds};
    use accesskit::{
        ActionHandler, ActionRequest, Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate,
    };
    use accesskit_consumer::FullNodeId;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum CacheOp {
        Added(FullNodeId),
        Removed(FullNodeId),
    }

    struct CapturingCallback {
        ops: Arc<Mutex<Vec<CacheOp>>>,
    }

    impl AdapterCallback for CapturingCallback {
        fn register_interfaces(&self, _: &Adapter, _: FullNodeId, _: InterfaceSet) {}
        fn unregister_interfaces(&self, _: &Adapter, _: FullNodeId, _: InterfaceSet) {}
        fn emit_event(&self, _: &Adapter, event: Event) {
            let mut ops = self.ops.lock().unwrap();
            match event {
                Event::Cache(CacheEvent::Added(id)) => ops.push(CacheOp::Added(id)),
                Event::Cache(CacheEvent::Removed(id)) => ops.push(CacheOp::Removed(id)),
                _ => {}
            }
        }
    }

    /// Keeps the interfaces that are registered, as the object server does.
    struct RegistryCallback {
        registered: Arc<Mutex<HashMap<FullNodeId, InterfaceSet>>>,
    }

    impl AdapterCallback for RegistryCallback {
        fn register_interfaces(&self, _: &Adapter, id: FullNodeId, interfaces: InterfaceSet) {
            let mut registered = self.registered.lock().unwrap();
            let entry = registered.entry(id).or_insert_with(InterfaceSet::empty);
            *entry = *entry | interfaces;
        }
        fn unregister_interfaces(&self, _: &Adapter, id: FullNodeId, interfaces: InterfaceSet) {
            let mut registered = self.registered.lock().unwrap();
            let entry = registered.get_mut(&id).unwrap();
            *entry = *entry ^ interfaces;
            if *entry == InterfaceSet::empty() {
                registered.remove(&id);
            }
        }
        fn emit_event(&self, _: &Adapter, _: Event) {}
    }

    struct NoOpActionHandler;
    impl ActionHandler for NoOpActionHandler {
        fn do_action(&mut self, _request: ActionRequest) {}
    }

    fn with_children(role: Role, children: &[NodeId]) -> Node {
        let mut node = Node::new(role);
        node.set_children(children.to_vec());
        node
    }

    fn build(initial: TreeUpdate) -> (Adapter, Arc<Mutex<Vec<CacheOp>>>) {
        let ops = Arc::new(Mutex::new(Vec::new()));
        let app_context = AppContext::new(None);
        let adapter = Adapter::new(
            &app_context,
            CapturingCallback { ops: ops.clone() },
            initial,
            false,
            WindowBounds::default(),
            NoOpActionHandler,
        );
        (adapter, ops)
    }

    fn initial_tree() -> TreeUpdate {
        TreeUpdate {
            nodes: vec![
                (NodeId(0), with_children(Role::Window, &[NodeId(1)])),
                (NodeId(1), Node::new(Role::Button)),
            ],
            tree: Some(TreeInfo::new(NodeId(0))),
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        }
    }

    fn update(nodes: Vec<(NodeId, Node)>) -> TreeUpdate {
        TreeUpdate {
            nodes,
            tree: None,
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        }
    }

    #[test]
    fn drop_unregisters_every_node() {
        let registered = Arc::new(Mutex::new(HashMap::new()));
        let mut hidden = with_children(Role::Group, &[NodeId(3)]);
        hidden.set_hidden();
        let mut adapter = Adapter::new(
            &AppContext::new(None),
            RegistryCallback {
                registered: registered.clone(),
            },
            TreeUpdate {
                nodes: vec![
                    (
                        NodeId(0),
                        with_children(Role::Window, &[NodeId(1), NodeId(2)]),
                    ),
                    (NodeId(1), Node::new(Role::Button)),
                    (NodeId(2), hidden),
                    (NodeId(3), Node::new(Role::Button)),
                ],
                tree: Some(TreeInfo::new(NodeId(0))),
                tree_id: TreeId::ROOT,
                focus: NodeId(0),
            },
            false,
            WindowBounds::default(),
            NoOpActionHandler,
        );
        assert_eq!(registered.lock().unwrap().len(), 2);
        // Nodes added and changed later count too.
        adapter.update(update(vec![
            (NodeId(1), with_children(Role::Group, &[NodeId(4)])),
            (NodeId(4), Node::new(Role::CheckBox)),
        ]));
        assert_eq!(registered.lock().unwrap().len(), 3);
        drop(adapter);
        assert!(registered.lock().unwrap().is_empty());
    }

    #[test]
    fn no_cache_events_on_construction() {
        let (_adapter, ops) = build(initial_tree());
        assert!(ops.lock().unwrap().is_empty());
    }

    #[test]
    fn add_node_emits_one_added() {
        let (mut adapter, ops) = build(initial_tree());
        ops.lock().unwrap().clear();
        adapter.update(update(vec![
            (
                NodeId(0),
                with_children(Role::Window, &[NodeId(1), NodeId(2)]),
            ),
            (NodeId(2), Node::new(Role::Button)),
        ]));
        let ops = ops.lock().unwrap();
        assert_eq!(ops.len(), 1);
        assert!(matches!(ops[0], CacheOp::Added(_)));
    }

    #[test]
    fn remove_node_emits_removed_for_same_id() {
        let (mut adapter, ops) = build(initial_tree());
        adapter.update(update(vec![
            (
                NodeId(0),
                with_children(Role::Window, &[NodeId(1), NodeId(2)]),
            ),
            (NodeId(2), Node::new(Role::Button)),
        ]));
        let added_id = match ops.lock().unwrap().as_slice() {
            [CacheOp::Added(id)] => *id,
            other => panic!("expected exactly one Added, got {other:?}"),
        };
        ops.lock().unwrap().clear();
        adapter.update(update(vec![(
            NodeId(0),
            with_children(Role::Window, &[NodeId(1)]),
        )]));
        assert_eq!(*ops.lock().unwrap(), vec![CacheOp::Removed(added_id)]);
    }

    #[test]
    fn subtree_add_emits_added_per_node() {
        let (mut adapter, ops) = build(initial_tree());
        ops.lock().unwrap().clear();
        adapter.update(update(vec![
            (
                NodeId(0),
                with_children(Role::Window, &[NodeId(1), NodeId(2)]),
            ),
            (
                NodeId(2),
                with_children(Role::Group, &[NodeId(3), NodeId(4)]),
            ),
            (NodeId(3), Node::new(Role::Button)),
            (NodeId(4), Node::new(Role::Button)),
        ]));
        let ops = ops.lock().unwrap();
        assert_eq!(ops.len(), 3);
        assert!(ops.iter().all(|op| matches!(op, CacheOp::Added(_))));
    }

    #[test]
    fn subtree_remove_emits_removed_per_node() {
        let (mut adapter, ops) = build(initial_tree());
        adapter.update(update(vec![
            (
                NodeId(0),
                with_children(Role::Window, &[NodeId(1), NodeId(2)]),
            ),
            (
                NodeId(2),
                with_children(Role::Group, &[NodeId(3), NodeId(4)]),
            ),
            (NodeId(3), Node::new(Role::Button)),
            (NodeId(4), Node::new(Role::Button)),
        ]));
        ops.lock().unwrap().clear();
        adapter.update(update(vec![(
            NodeId(0),
            with_children(Role::Window, &[NodeId(1)]),
        )]));
        let ops = ops.lock().unwrap();
        assert_eq!(ops.len(), 3);
        assert!(ops.iter().all(|op| matches!(op, CacheOp::Removed(_))));
    }

    #[test]
    fn filter_transition_into_tree_emits_added() {
        let mut hidden = Node::new(Role::Button);
        hidden.set_hidden();
        let (mut adapter, ops) = build(TreeUpdate {
            nodes: vec![
                (
                    NodeId(0),
                    with_children(Role::Window, &[NodeId(1), NodeId(2)]),
                ),
                (NodeId(1), Node::new(Role::Button)),
                (NodeId(2), hidden),
            ],
            tree: Some(TreeInfo::new(NodeId(0))),
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        });
        ops.lock().unwrap().clear();
        adapter.update(update(vec![(NodeId(2), Node::new(Role::Button))]));
        let ops = ops.lock().unwrap();
        assert_eq!(ops.len(), 1);
        assert!(matches!(ops[0], CacheOp::Added(_)));
    }

    #[test]
    fn filter_transition_out_of_tree_emits_removed() {
        let (mut adapter, ops) = build(initial_tree());
        ops.lock().unwrap().clear();
        let mut hidden = Node::new(Role::Button);
        hidden.set_hidden();
        adapter.update(update(vec![(NodeId(1), hidden)]));
        let ops = ops.lock().unwrap();
        assert_eq!(ops.len(), 1);
        assert!(matches!(ops[0], CacheOp::Removed(_)));
    }
}
