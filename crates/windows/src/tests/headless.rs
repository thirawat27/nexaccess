// Copyright 2027 The nexaccess contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! An adapter without a window, whose providers and events are looked at directly. That shows what
//! UI Automation gets, and what it is not supposed to get.

use accesskit::{
    ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Role, TreeId, TreeInfo,
    TreeUpdate,
};
use accesskit_consumer::FullNodeId;
use std::sync::{Arc, Mutex};
use windows::{
    Win32::{Foundation::*, System::Variant::*, UI::Accessibility::*},
    core::*,
};

use crate::{Adapter, adapter::State, context::Context, node::PlatformNode, util::QueuedEvent};

pub(super) fn node(role: Role, children: &[u64]) -> Node {
    let mut node = Node::new(role);
    node.set_children(ids(children));
    node
}

pub(super) fn labelled(role: Role, label: &str) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    node
}

pub(super) fn ids(ids: &[u64]) -> Vec<NodeId> {
    ids.iter().copied().map(NodeId).collect()
}

/// An update with a new tree, whose root is the first node.
pub(super) fn whole(nodes: Vec<(u64, Node)>, focus: u64) -> TreeUpdate {
    TreeUpdate {
        tree: Some(TreeInfo::new(NodeId(nodes[0].0))),
        ..part(nodes, focus)
    }
}

pub(super) fn part(nodes: Vec<(u64, Node)>, focus: u64) -> TreeUpdate {
    TreeUpdate {
        nodes: nodes
            .into_iter()
            .map(|(id, node)| (NodeId(id), node))
            .collect(),
        tree: None,
        tree_id: TreeId::ROOT,
        focus: NodeId(focus),
    }
}

#[derive(Clone, Default)]
pub(super) struct Actions(Arc<Mutex<Vec<ActionRequest>>>);

impl Actions {
    pub(super) fn take(&self) -> Vec<ActionRequest> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        self.0.lock().unwrap().push(request);
    }
}

pub(super) struct Tree(pub(super) Option<TreeUpdate>);

impl ActivationHandler for Tree {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.take()
    }
}

pub(super) struct Headless {
    adapter: Adapter,
    pub(super) actions: Actions,
}

impl Headless {
    pub(super) fn new(tree: TreeUpdate) -> Self {
        Self::with_window(HWND::default(), tree)
    }

    pub(super) fn with_window(window: HWND, tree: TreeUpdate) -> Self {
        let actions = Actions::default();
        let mut adapter = Adapter::new(window, true, actions.clone());
        let root = LPARAM(UiaRootObjectId as isize);
        // The provider is not given to UI Automation.
        let _ = adapter.handle_wm_getobject(WPARAM(0), root, &mut Tree(Some(tree)));
        Self { adapter, actions }
    }

    fn context(&self) -> &Arc<Context> {
        match &self.adapter.state {
            State::Active(context) => context,
            _ => unreachable!(),
        }
    }

    fn full_id(&self, id: u64) -> FullNodeId {
        let tree = self.context().read_tree();
        let node = tree.state().node_by_tree_local_id(NodeId(id), TreeId::ROOT);
        node.unwrap().id()
    }

    pub(super) fn element(&self, id: u64) -> IRawElementProviderSimple {
        let id = self.full_id(id);
        self.context()
            .get_or_create_platform_node(id)
            .into_interface()
    }

    pub(super) fn property(&self, id: u64, property: UIA_PROPERTY_ID) -> VARIANT {
        unsafe { self.element(id).GetPropertyValue(property) }.unwrap()
    }

    pub(super) fn text(&self, id: u64, property: UIA_PROPERTY_ID) -> String {
        as_text(&self.property(id, property))
    }

    pub(super) fn number(&self, id: u64, property: UIA_PROPERTY_ID) -> Option<i32> {
        let value = self.property(id, property);
        (!value.is_empty()).then(|| i32::try_from(&value).unwrap())
    }

    pub(super) fn flag(&self, id: u64, property: UIA_PROPERTY_ID) -> Option<bool> {
        let value = self.property(id, property);
        (!value.is_empty()).then(|| bool::try_from(&value).unwrap())
    }

    pub(super) fn pattern<T: Interface>(&self, id: u64, pattern: UIA_PATTERN_ID) -> Option<T> {
        let provider = unsafe { self.element(id).GetPatternProvider(pattern) }.ok()?;
        Some(provider.cast().unwrap())
    }

    /// The events that an update leads to.
    pub(super) fn update(&mut self, update: TreeUpdate) -> Vec<QueuedEvent> {
        self.adapter.update_if_active(|| update).unwrap().0
    }

    pub(super) fn raise(&mut self, update: TreeUpdate) {
        self.adapter.update_if_active(|| update).unwrap().raise();
    }
}

pub(super) fn as_text(value: &VARIANT) -> String {
    if value.is_empty() {
        return String::new();
    }
    assert_eq!(value.vt(), VT_BSTR);
    unsafe { value.Anonymous.Anonymous.Anonymous.bstrVal.to_string() }
}

/// The node that a provider is for.
pub(super) fn id_of(element: &impl Interface) -> u64 {
    let node = element.cast_object_ref::<PlatformNode>().unwrap();
    (u128::from(node.node_id.unwrap()) >> 64) as u64
}

/// The nodes that have the event `id`.
pub(super) fn nodes_with(events: &[QueuedEvent], id: UIA_EVENT_ID) -> Vec<u64> {
    events
        .iter()
        .filter_map(|event| match event {
            QueuedEvent::Simple { element, event_id } if *event_id == id => Some(id_of(element)),
            _ => None,
        })
        .collect()
}

/// The nodes of which the property `id` is told to have changed.
pub(super) fn nodes_with_new(events: &[QueuedEvent], id: UIA_PROPERTY_ID) -> Vec<u64> {
    events
        .iter()
        .filter_map(|event| match event {
            QueuedEvent::PropertyChanged {
                element,
                property_id,
                ..
            } if *property_id == id => Some(id_of(element)),
            _ => None,
        })
        .collect()
}
