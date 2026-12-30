// Copyright 2026 The nexaccess-macos contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! `AXUIElementsForSearchPredicate`, with which VoiceOver looks for headings, links, tables and
//! the like in web content (a `RootWebArea`), instead of the custom rotors it uses elsewhere.
//!
//! The keys and what they find are those of WebKit and Chromium. A key that is not known here, or
//! that needs something AccessKit doesn't say (such as a change of font), finds nothing.

use accesskit::{Live, Role};
use accesskit_consumer::{FullNodeId, NodeRef};

use crate::{
    filters::label,
    rotor::{RotorKind, document_order},
    table,
};

pub(crate) struct Search {
    /// What to look for. A node that any of the keys finds is a result; without keys, every node is.
    pub(crate) keys: Vec<String>,
    /// The search goes on from here, or from the start (or end) of the content.
    pub(crate) start: Option<FullNodeId>,
    pub(crate) forward: bool,
    pub(crate) limit: Option<usize>,
    /// Look only at the children of the web area.
    pub(crate) children_only: bool,
    /// Text to be found in the label or the value, ignoring case.
    pub(crate) text: String,
}

impl Search {
    /// The results in the web area `root`, nearest to the start first.
    pub(crate) fn run(&self, root: &NodeRef) -> Vec<FullNodeId> {
        let nodes = document_order(root);
        let position = self
            .start
            .and_then(|id| nodes.iter().position(|node| node.id() == id));
        let start = position.map(|position| nodes[position]);
        let text = self.text.to_lowercase();
        let found = |node: &&NodeRef| {
            node.id() != root.id()
                && (!self.children_only
                    || node
                        .filtered_parent(&crate::filters::filter)
                        .is_some_and(|parent| parent.id() == root.id()))
                && (self.keys.is_empty()
                    || self
                        .keys
                        .iter()
                        .any(|key| matches(key, node, start.as_ref())))
                && (text.is_empty()
                    || [label(node), node.value()]
                        .into_iter()
                        .flatten()
                        .any(|s| s.to_lowercase().contains(&text)))
        };
        let limit = self.limit.unwrap_or(usize::MAX);
        if self.forward {
            let from = position.map_or(0, |position| position + 1);
            ids(nodes[from..].iter().filter(found).take(limit))
        } else {
            let to = position.unwrap_or(nodes.len());
            ids(nodes[..to].iter().rev().filter(found).take(limit))
        }
    }
}

fn ids<'a, 'b: 'a>(nodes: impl Iterator<Item = &'a NodeRef<'b>>) -> Vec<FullNodeId> {
    nodes.map(|node| node.id()).collect()
}

/// Whether `key` finds `node` in a search that started at `start`.
fn matches(key: &str, node: &NodeRef, start: Option<&NodeRef>) -> bool {
    let role = node.role();
    match key {
        "AXAnyTypeSearchKey" => true,
        "AXArticleSearchKey" => role == Role::Article,
        "AXBlockquoteSearchKey" => role == Role::Blockquote,
        "AXButtonSearchKey" => matches!(
            role,
            Role::Button | Role::DefaultButton | Role::ComboBox | Role::Switch
        ),
        "AXCheckBoxSearchKey" => matches!(role, Role::CheckBox | Role::MenuItemCheckBox),
        "AXControlSearchKey" => RotorKind::FormControls.matches(node),
        "AXDifferentTypeSearchKey" => start.is_some_and(|start| start.role() != role),
        "AXFrameSearchKey" => matches!(role, Role::Iframe | Role::IframePresentational),
        "AXGraphicSearchKey" => matches!(
            role,
            Role::Canvas
                | Role::DocCover
                | Role::GraphicsSymbol
                | Role::Image
                | Role::SvgRoot
                | Role::Video
        ),
        "AXHeadingSearchKey" => RotorKind::Headings.matches(node),
        "AXHeadingLevel1SearchKey" => is_heading_of_level(node, 1),
        "AXHeadingLevel2SearchKey" => is_heading_of_level(node, 2),
        "AXHeadingLevel3SearchKey" => is_heading_of_level(node, 3),
        "AXHeadingLevel4SearchKey" => is_heading_of_level(node, 4),
        "AXHeadingLevel5SearchKey" => is_heading_of_level(node, 5),
        "AXHeadingLevel6SearchKey" => is_heading_of_level(node, 6),
        "AXHeadingSameLevelSearchKey" => {
            RotorKind::Headings.matches(node)
                && start.is_some_and(|start| {
                    RotorKind::Headings.matches(start) && start.level() == node.level()
                })
        }
        "AXLandmarkSearchKey" => RotorKind::Landmarks.matches(node),
        "AXLinkSearchKey" => is_link(role),
        "AXListSearchKey" => matches!(role, Role::DescriptionList | Role::List | Role::ListBox),
        "AXLiveRegionSearchKey" => node.data().live().is_some_and(|live| live != Live::Off),
        "AXOutlineSearchKey" => role == Role::Tree,
        "AXRadioGroupSearchKey" => role == Role::RadioGroup,
        "AXSameTypeSearchKey" => start.is_some_and(|start| start.role() == role),
        "AXStaticTextSearchKey" => role == Role::Label,
        "AXTableSearchKey" => table::is_table(role),
        "AXTextFieldSearchKey" => node.is_text_input(),
        "AXUnvisitedLinkSearchKey" => is_link(role) && !node.data().is_visited(),
        "AXVisitedLinkSearchKey" => is_link(role) && node.data().is_visited(),
        _ => false,
    }
}

/// AccessKit counts levels from 0.
fn is_heading_of_level(node: &NodeRef, level: usize) -> bool {
    RotorKind::Headings.matches(node) && node.level().is_some_and(|l| l + 1 == level)
}

/// The roles that are `AXLink`.
fn is_link(role: Role) -> bool {
    matches!(
        role,
        Role::Link | Role::DocBackLink | Role::DocGlossRef | Role::DocNoteRef
    )
}

#[cfg(test)]
mod tests {
    use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::{FullNodeId, NodeRef, Tree};

    use super::Search;

    /// A web area with a heading, a navigation landmark with two links (one visited), a heading a
    /// level below, and a checkbox.
    fn page() -> Tree {
        let node = |role, label: &str, children: &[u64]| {
            let mut node = Node::new(role);
            node.set_label(label);
            node.set_children(children.iter().copied().map(NodeId).collect::<Vec<_>>());
            node
        };
        let mut title = node(Role::Heading, "Title", &[]);
        title.set_level(0);
        let mut section = node(Role::Heading, "Section", &[]);
        section.set_level(1);
        let mut seen = node(Role::Link, "Seen", &[]);
        seen.set_visited();
        let nodes = [
            node(Role::RootWebArea, "Page", &[1, 2, 5, 6]),
            title,
            node(Role::Navigation, "Site", &[3, 4]),
            node(Role::Link, "New", &[]),
            seen,
            section,
            node(Role::CheckBox, "Agree", &[]),
        ];
        let update = TreeUpdate {
            nodes: (0..).map(NodeId).zip(nodes).collect(),
            tree: Some(TreeInfo::new(NodeId(0))),
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        };
        Tree::new(update, true)
    }

    fn all(keys: &[&str]) -> Search {
        Search {
            keys: keys.iter().map(|key| key.to_string()).collect(),
            start: None,
            forward: true,
            limit: None,
            children_only: false,
            text: String::new(),
        }
    }

    fn id(tree: &Tree, label: &str) -> FullNodeId {
        fn find<'a>(node: NodeRef<'a>, label: &str) -> Option<NodeRef<'a>> {
            if node.label().as_deref() == Some(label) {
                return Some(node);
            }
            node.children().find_map(|child| find(child, label))
        }
        find(tree.state().root(), label).unwrap().id()
    }

    fn labels(tree: &Tree, search: &Search) -> Vec<String> {
        let state = tree.state();
        search
            .run(&state.root())
            .into_iter()
            .map(|id| state.node_by_id(id).unwrap().label().unwrap())
            .collect()
    }

    #[test]
    fn keys_find_nodes_by_kind() {
        let tree = page();
        let found = |keys: &[&str]| labels(&tree, &all(keys));
        assert_eq!(found(&["AXLinkSearchKey"]), ["New", "Seen"]);
        assert_eq!(found(&["AXVisitedLinkSearchKey"]), ["Seen"]);
        assert_eq!(found(&["AXHeadingSearchKey"]), ["Title", "Section"]);
        assert_eq!(found(&["AXHeadingLevel1SearchKey"]), ["Title"]);
        assert_eq!(found(&["AXHeadingLevel2SearchKey"]), ["Section"]);
        assert_eq!(found(&["AXLandmarkSearchKey"]), ["Site"]);
        assert_eq!(
            found(&["AXCheckBoxSearchKey", "AXLandmarkSearchKey"]),
            ["Site", "Agree"]
        );
        assert!(found(&["AXFontChangeSearchKey"]).is_empty());
        // The web area is where the search is, not a result.
        assert_eq!(found(&["AXAnyTypeSearchKey"]).len(), 6);
        assert_eq!(found(&[]).len(), 6);
    }

    #[test]
    fn a_search_goes_on_from_its_start() {
        let tree = page();
        let mut search = all(&["AXHeadingSearchKey"]);
        search.start = Some(id(&tree, "New"));
        assert_eq!(labels(&tree, &search), ["Section"]);
        search.forward = false;
        assert_eq!(labels(&tree, &search), ["Title"]);
        // Backwards, the nearest is first.
        search.start = None;
        assert_eq!(labels(&tree, &search), ["Section", "Title"]);

        let mut links = all(&["AXSameTypeSearchKey"]);
        links.start = Some(id(&tree, "New"));
        assert_eq!(labels(&tree, &links), ["Seen"]);
    }

    #[test]
    fn a_search_can_be_narrowed() {
        let tree = page();
        let mut search = all(&["AXAnyTypeSearchKey"]);
        search.limit = Some(2);
        assert_eq!(labels(&tree, &search), ["Title", "Site"]);
        search.limit = None;
        search.children_only = true;
        assert_eq!(
            labels(&tree, &search),
            ["Title", "Site", "Section", "Agree"]
        );
        search.children_only = false;
        search.text = "SE".into();
        assert_eq!(labels(&tree, &search), ["Seen", "Section"]);
    }
}
