// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! The relations between nodes, in both directions: AccessKit only stores "labelled by", but
//! AT-SPI clients also ask a label what it is the label for. And those between a window and the
//! documents in it, which no node declares.

use accesskit::{NodeId, Role};
use accesskit_consumer::{FilterResult, FullNodeId, NodeRef, TreeState};
use atspi_common::RelationType;
use std::{collections::HashMap, rc::Rc};

use crate::{
    filters::{Scope, node_filter, scoped_children},
    ids::IdMap,
};

pub(crate) type ReverseRelations = IdMap<Vec<(RelationType, FullNodeId)>>;

/// Call `f` with every relation that `node` itself declares to a node that is on the bus.
fn for_each_declared(node: &NodeRef<'_>, mut f: impl FnMut(RelationType, FullNodeId)) {
    let data = node.data();
    let (_, tree_id) = node.locate();
    let mut add = |relation, ids: &[NodeId]| {
        for id in ids {
            if let Some(target) = node.tree_state.node_by_tree_local_id(*id, tree_id)
                && node_filter(&target) == FilterResult::Include
            {
                f(relation, target.id());
            }
        }
    };
    add(RelationType::ControllerFor, data.controls());
    add(RelationType::LabelledBy, data.labelled_by());
    add(RelationType::DescribedBy, data.described_by());
    add(RelationType::Details, data.details());
    add(RelationType::FlowsTo, data.flow_to());
    add(RelationType::NodeParentOf, data.owns());
    add(RelationType::MemberOf, data.radio_group());
    add(RelationType::MemberOf, data.member_of().as_slice());
    add(RelationType::PopupFor, data.popup_for().as_slice());
    // As in ARIA, an error message only counts while there is an error.
    if data.invalid().is_some() {
        add(RelationType::ErrorMessage, data.error_message().as_slice());
    }
}

fn reciprocal(relation: RelationType) -> Option<RelationType> {
    Some(match relation {
        RelationType::ControllerFor => RelationType::ControlledBy,
        RelationType::LabelledBy => RelationType::LabelFor,
        RelationType::DescribedBy => RelationType::DescriptionFor,
        RelationType::Details => RelationType::DetailsFor,
        RelationType::FlowsTo => RelationType::FlowsFrom,
        RelationType::NodeParentOf => RelationType::NodeChildOf,
        RelationType::PopupFor => RelationType::ParentWindowOf,
        RelationType::ErrorMessage => RelationType::ErrorFor,
        _ => return None,
    })
}

pub(crate) fn find_reverse_relations(state: &TreeState) -> ReverseRelations {
    /// `documents` gets those that are in no other one.
    fn visit(
        node: &NodeRef<'_>,
        scope: Rc<Scope>,
        found: &mut ReverseRelations,
        documents: &mut Vec<FullNodeId>,
        in_document: bool,
    ) {
        for_each_declared(node, |relation, target| {
            if let Some(reciprocal) = reciprocal(relation) {
                found
                    .entry(target)
                    .or_default()
                    .push((reciprocal, node.id()));
            }
        });
        for (child, scope) in scoped_children(node, scope, false) {
            let is_document = child.role() == Role::RootWebArea;
            if is_document && !in_document {
                documents.push(child.id());
            }
            let scope = scope.child(&child);
            visit(&child, scope, found, documents, in_document || is_document);
        }
    }
    let mut found = ReverseRelations::default();
    let mut documents = Vec::new();
    let root = state.root();
    visit(&root, Rc::new(Scope::of(&root)), &mut found, &mut documents, false);
    // As in Firefox and Chromium, a window embeds the documents that are shown in it, which is
    // where Orca looks for the document of a browser (AccessKit #778). Those in a document are not
    // told.
    if root.role() == Role::Window {
        for document in documents {
            let mut add = |source, relation, target| {
                found.entry(source).or_default().push((relation, target));
            };
            add(root.id(), RelationType::Embeds, document);
            add(document, RelationType::EmbeddedBy, root.id());
        }
    }
    found
}

/// Every relation of `node`, its own and those that [`find_reverse_relations`] found.
pub(crate) fn relations(
    node: &NodeRef<'_>,
    reverse: &ReverseRelations,
) -> HashMap<RelationType, Vec<FullNodeId>> {
    let mut relations: HashMap<RelationType, Vec<FullNodeId>> = HashMap::new();
    let mut add = |relation, target| {
        let targets = relations.entry(relation).or_default();
        if !targets.contains(&target) {
            targets.push(target);
        }
    };
    for_each_declared(node, &mut add);
    for (relation, source) in reverse.get(&node.id()).into_iter().flatten() {
        add(*relation, *source);
    }
    relations
}
