// Copyright 2023 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Modified for nexaccess-windows: a window that is gone is no panic, and the layouts of tables. See
// NOTICE.md.

use accesskit::{ActionHandler, ActionRequest, Point};
use accesskit_consumer::{FullNodeId, NodeRef, Tree};
use hashbrown::HashMap;
use std::fmt::{Debug, Formatter};
use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard, atomic::AtomicBool};
use windows::core::ComObject;

use crate::{node::PlatformNode, table::Layout, util::*, window_handle::WindowHandle};

pub(crate) trait ActionHandlerNoMut {
    fn do_action(&self, request: ActionRequest);
}

pub(crate) struct ActionHandlerWrapper<H: ActionHandler + Send>(Mutex<H>);

impl<H: 'static + ActionHandler + Send> ActionHandlerWrapper<H> {
    pub(crate) fn new(inner: H) -> Self {
        Self(Mutex::new(inner))
    }
}

impl<H: ActionHandler + Send> ActionHandlerNoMut for ActionHandlerWrapper<H> {
    fn do_action(&self, request: ActionRequest) {
        self.0.lock().unwrap().do_action(request)
    }
}

pub(crate) struct Context {
    pub(crate) hwnd: WindowHandle,
    tree: RwLock<Tree>,
    pub(crate) action_handler: Arc<dyn ActionHandlerNoMut + Send + Sync>,
    pub(crate) is_placeholder: AtomicBool,
    platform_nodes: Mutex<HashMap<FullNodeId, ComObject<PlatformNode>>>,
    /// Those of the tree as it is, for the tables that were asked about.
    table_layouts: Mutex<HashMap<FullNodeId, Arc<Layout>>>,
}

impl Debug for Context {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context")
            .field("hwnd", &self.hwnd)
            .field("tree", &self.tree)
            .field("action_handler", &"ActionHandler")
            .field("is_placeholder", &self.is_placeholder)
            .finish()
    }
}

impl Context {
    pub(crate) fn new(
        hwnd: WindowHandle,
        tree: Tree,
        action_handler: Arc<dyn ActionHandlerNoMut + Send + Sync>,
        is_placeholder: bool,
    ) -> Arc<Self> {
        Arc::new(Self {
            hwnd,
            tree: RwLock::new(tree),
            action_handler,
            is_placeholder: AtomicBool::new(is_placeholder),
            platform_nodes: Mutex::new(HashMap::new()),
            table_layouts: Mutex::new(HashMap::new()),
        })
    }

    pub(crate) fn read_tree(&self) -> RwLockReadGuard<'_, Tree> {
        self.tree.read().unwrap()
    }

    /// The only way to change the tree, because what is known of the old one is forgotten.
    pub(crate) fn write_tree(&self) -> RwLockWriteGuard<'_, Tree> {
        let tree = self.tree.write().unwrap();
        self.table_layouts.lock().unwrap().clear();
        tree
    }

    /// `table` must be from `read_tree`.
    pub(crate) fn table_layout(&self, table: &NodeRef) -> Arc<Layout> {
        if let Some(layout) = self.table_layouts.lock().unwrap().get(&table.id()) {
            return Arc::clone(layout);
        }
        let layout = Arc::new(Layout::new(table));
        let mut layouts = self.table_layouts.lock().unwrap();
        layouts.insert(table.id(), Arc::clone(&layout));
        layout
    }

    pub(crate) fn client_top_left(&self) -> windows::core::Result<Point> {
        client_top_left(self.hwnd)
    }

    pub(crate) fn do_action(&self, request: ActionRequest) {
        self.action_handler.do_action(request);
    }

    pub(crate) fn get_or_create_platform_node(
        self: &Arc<Self>,
        id: FullNodeId,
    ) -> ComObject<PlatformNode> {
        let mut platform_nodes = self.platform_nodes.lock().unwrap();
        if let Some(result) = platform_nodes.get(&id) {
            return result.clone();
        }

        let result = PlatformNode::new(self, id);
        platform_nodes.insert(id, result.clone());
        result
    }

    pub(crate) fn remove_platform_node(&self, id: FullNodeId) {
        let mut platform_nodes = self.platform_nodes.lock().unwrap();
        platform_nodes.remove(&id);
    }
}
