// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Answers that take a walk over the tree to work out. They are kept until the tree changes,
//! because a screen reader asks for them one cell or one node at a time.

use accesskit_consumer::{FullNodeId, NodeRef, TreeState};
use std::{collections::HashMap, sync::Arc};

use crate::{
    context::Context,
    relations::{ReverseRelations, find_reverse_relations},
    table::TableModel,
};

#[derive(Default)]
pub(crate) struct Derived {
    tables: HashMap<FullNodeId, Arc<TableModel>>,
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

    pub(crate) fn reverse_relations(&self, state: &TreeState) -> Arc<ReverseRelations> {
        let mut derived = self.derived.lock().unwrap();
        let relations = derived
            .reverse_relations
            .get_or_insert_with(|| Arc::new(find_reverse_relations(state)));
        Arc::clone(relations)
    }

    pub(crate) fn clear_derived(&self) {
        *self.derived.lock().unwrap() = Derived::default();
    }
}
