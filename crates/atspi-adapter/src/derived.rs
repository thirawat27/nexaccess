// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Answers that take a walk over the tree to work out. They are kept until the tree changes,
//! because a screen reader asks for them one cell or one node at a time.

use accesskit_consumer::{FullNodeId, NodeRef, TreeState};
use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, OnceLock},
};

use crate::{
    context::Context,
    filters::filtered_children,
    paragraphs::Paragraphs,
    relations::{ReverseRelations, find_reverse_relations},
    table::TableModel,
};

/// The children of a node that are on the bus, in order. A screen reader asks for them one at a
/// time, and for the place of each among the others; a walk for every question took time that
/// grows with the square of their number.
pub(crate) struct Children {
    pub(crate) ids: Vec<FullNodeId>,
    places: OnceLock<HashMap<FullNodeId, usize>>,
}

impl Children {
    fn new(node: &NodeRef<'_>) -> Self {
        Self {
            ids: filtered_children(node).map(|child| child.id()).collect(),
            places: OnceLock::new(),
        }
    }

    /// Where `child` is among the children, if it is one of them.
    pub(crate) fn place_of(&self, child: FullNodeId) -> Option<usize> {
        self.places
            .get_or_init(|| self.ids.iter().enumerate().map(|(place, id)| (*id, place)).collect())
            .get(&child)
            .copied()
    }
}

/// The links in a text, in order, with the characters each one covers.
pub(crate) type Links = Vec<(FullNodeId, Range<usize>)>;

#[derive(Default)]
pub(crate) struct Derived {
    tables: HashMap<FullNodeId, Arc<TableModel>>,
    links: HashMap<FullNodeId, Arc<Links>>,
    children: HashMap<FullNodeId, Arc<Children>>,
    paragraphs: HashMap<FullNodeId, Arc<Paragraphs>>,
    /// Kept by updates that change no relation, because a screen reader asks for the relations
    /// of the focus after nearly every update, and finding them takes a walk over the tree.
    reverse_relations: Option<Arc<ReverseRelations>>,
}

/// The caller must hold the read lock of the tree that the arguments come from. An update
/// clears the cache while it holds the write lock, so what is found here is never stale.
impl Context {
    pub(crate) fn table_model(&self, table: &NodeRef<'_>) -> Arc<TableModel> {
        let mut derived = self.derived.lock().unwrap();
        let model = derived
            .tables
            .entry(table.id())
            .or_insert_with(|| Arc::new(TableModel::new(table)));
        Arc::clone(model)
    }

    pub(crate) fn children(&self, node: &NodeRef<'_>) -> Arc<Children> {
        let mut derived = self.derived.lock().unwrap();
        let children = derived
            .children
            .entry(node.id())
            .or_insert_with(|| Arc::new(Children::new(node)));
        Arc::clone(children)
    }

    pub(crate) fn links(&self, text: &NodeRef<'_>, find: impl FnOnce() -> Links) -> Arc<Links> {
        let mut derived = self.derived.lock().unwrap();
        let links = derived
            .links
            .entry(text.id())
            .or_insert_with(|| Arc::new(find()));
        Arc::clone(links)
    }

    pub(crate) fn paragraphs(&self, text: &NodeRef<'_>) -> Arc<Paragraphs> {
        let mut derived = self.derived.lock().unwrap();
        let paragraphs = derived
            .paragraphs
            .entry(text.id())
            .or_insert_with(|| Arc::new(Paragraphs::new(text)));
        Arc::clone(paragraphs)
    }

    pub(crate) fn reverse_relations(&self, state: &TreeState) -> Arc<ReverseRelations> {
        let mut derived = self.derived.lock().unwrap();
        let relations = derived
            .reverse_relations
            .get_or_insert_with(|| Arc::new(find_reverse_relations(state)));
        Arc::clone(relations)
    }

    /// Forget what the tree has changed; the relations too, unless `relations_changed` is
    /// false.
    pub(crate) fn clear_derived(&self, relations_changed: bool) {
        let mut derived = self.derived.lock().unwrap();
        let reverse_relations = derived.reverse_relations.take();
        *derived = Derived::default();
        if !relations_changed {
            derived.reverse_relations = reverse_relations;
        }
    }
}
