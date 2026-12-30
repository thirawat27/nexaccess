// Copyright 2026 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.
//
// Modified for nexaccess in 2026 (finds text runs by itself, headings have text; from accesskit c186b6f and af860fa). See NOTICE.md.

use accesskit::{Color, Node, Role, TextAlign, TextDecorationStyle};
use accesskit_consumer::{FilterResult, FullNodeId, NodeRef};
use std::collections::HashMap;

use crate::{ids::IdMap, text_index::text_runs};

trait AttributeValue {
    fn to_attribute_string(&self) -> String;
}

impl AttributeValue for &str {
    fn to_attribute_string(&self) -> String {
        (*self).into()
    }
}

impl AttributeValue for f32 {
    fn to_attribute_string(&self) -> String {
        self.to_string()
    }
}

impl AttributeValue for Color {
    fn to_attribute_string(&self) -> String {
        format!("{},{},{}", self.red, self.green, self.blue)
    }
}

impl AttributeValue for TextAlign {
    fn to_attribute_string(&self) -> String {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
            Self::Justify => "fill",
        }
        .into()
    }
}

#[derive(PartialEq)]
struct Italic;

impl AttributeValue for Italic {
    fn to_attribute_string(&self) -> String {
        "italic".into()
    }
}

#[derive(PartialEq)]
struct Strikethrough;

impl AttributeValue for Strikethrough {
    fn to_attribute_string(&self) -> String {
        "true".into()
    }
}

#[derive(PartialEq)]
enum Underline {
    Single,
    Double,
}

impl AttributeValue for Underline {
    fn to_attribute_string(&self) -> String {
        match self {
            Self::Single => "single",
            Self::Double => "double",
        }
        .into()
    }
}

#[derive(PartialEq)]
pub(crate) enum Invalid {
    Spelling,
    Grammar,
}

impl AttributeValue for Invalid {
    fn to_attribute_string(&self) -> String {
        match self {
            Self::Spelling => "spelling",
            Self::Grammar => "grammar",
        }
        .into()
    }
}

fn style(node: &NodeRef) -> Option<Italic> {
    node.is_italic().then_some(Italic)
}

fn strikethrough(node: &NodeRef) -> Option<Strikethrough> {
    node.strikethrough().map(|_| Strikethrough)
}

fn underline(node: &NodeRef) -> Option<Underline> {
    node.underline().map(|underline| match underline.style {
        TextDecorationStyle::Double => Underline::Double,
        _ => Underline::Single,
    })
}

/// Whether `node` or something it is in has `flag`, as `NodeRef::is_italic` finds it.
fn inherited_flag(node: &NodeRef, flag: fn(&Node) -> bool) -> bool {
    let mut current = Some(*node);
    while let Some(node) = current {
        if flag(node.data()) {
            return true;
        }
        current = node.parent();
    }
    false
}

pub(crate) fn invalid(node: &NodeRef) -> Option<Invalid> {
    if inherited_flag(node, Node::is_spelling_error) {
        Some(Invalid::Spelling)
    } else if inherited_flag(node, Node::is_grammar_error) {
        Some(Invalid::Grammar)
    } else {
        None
    }
}

macro_rules! text_attributes {
    ($(($name:literal, $getter:path)),+) => {
        pub(crate) fn text_attribute(node: &NodeRef, name: &str) -> Option<String> {
            match name {
                $($name => $getter(node).map(|value| value.to_attribute_string()),)+
                _ => None,
            }
        }

        pub(crate) fn text_attributes(
            node: &NodeRef,
            defaults: Option<&NodeRef>,
        ) -> HashMap<&'static str, String> {
            let mut result = HashMap::new();
            $({
                let value = $getter(node);
                if defaults.is_none_or(|defaults| $getter(defaults) != value) {
                    if let Some(value) = value {
                        result.insert($name, value.to_attribute_string());
                    }
                }
            })+
            result
        }

        pub(crate) fn text_attributes_differ(old_node: &NodeRef, new_node: &NodeRef) -> bool {
            $(if $getter(old_node) != $getter(new_node) {
                return true;
            })+
            false
        }
    };
}

text_attributes! {
    ("family-name", NodeRef::font_family),
    ("size", NodeRef::font_size),
    ("weight", NodeRef::font_weight),
    ("style", style),
    ("strikethrough", strikethrough),
    ("underline", underline),
    ("bg-color", NodeRef::background_color),
    ("fg-color", NodeRef::foreground_color),
    ("language", NodeRef::language),
    ("justification", NodeRef::text_align),
    ("invalid", invalid)
}

/// Whether everything that `text_attributes` looks for, first in the node itself, is the same.
fn has_same_format(a: &Node, b: &Node) -> bool {
    macro_rules! same {
        ($($name:ident),+) => { $(a.$name() == b.$name())&&+ };
    }
    same!(
        font_family,
        font_size,
        font_weight,
        is_italic,
        strikethrough,
        underline,
        background_color,
        foreground_color,
        language,
        text_align,
        is_spelling_error,
        is_grammar_error
    )
}

/// Which nodes have the same format in two states of the tree, with all that they are in. The
/// text runs that change together are in the same few, which are gone through once and not for
/// each attribute of each run.
#[derive(Default)]
pub(crate) struct UnchangedFormats(IdMap<bool>);

impl UnchangedFormats {
    /// The same as [`text_attributes_differ`] for a node in both states.
    pub(crate) fn differ(&mut self, old_node: &NodeRef, new_node: &NodeRef) -> bool {
        !self.contains(old_node, new_node) && text_attributes_differ(old_node, new_node)
    }

    fn contains(&mut self, old_node: &NodeRef, new_node: &NodeRef) -> bool {
        has_same_format(old_node.data(), new_node.data())
            && match (old_node.parent(), new_node.parent()) {
                (None, None) => true,
                (Some(old), Some(new)) if old.id() == new.id() => match self.0.get(&old.id()) {
                    Some(is_unchanged) => *is_unchanged,
                    None => {
                        let is_unchanged = self.contains(&old, &new);
                        self.0.insert(old.id(), is_unchanged);
                        is_unchanged
                    }
                },
                _ => false,
            }
    }
}

/// A filter for the text runs of a node.
fn text_runs_of(root_id: FullNodeId) -> impl Fn(&NodeRef) -> FilterResult {
    move |node| {
        if node.id() == root_id || node.role() == Role::TextRun {
            FilterResult::Include
        } else {
            FilterResult::ExcludeNode
        }
    }
}

/// Whether `node` has the Text interface. Unlike `NodeRef::supports_text_ranges`, this includes
/// headings with text runs: Orca takes the words of a heading from there.
pub(crate) fn supports_text(node: &NodeRef) -> bool {
    (node.is_text_input()
        || matches!(
            node.role(),
            Role::Label | Role::Document | Role::Terminal | Role::Heading | Role::DocSubtitle
        ))
        && text_runs(node).next().is_some()
}

/// The part of `start..end`, offsets in the text of `root`, around `run` where the spelling and
/// grammar marks are the same. `accesskit_consumer` doesn't look at those for its format runs.
pub(crate) fn range_with_same_marks(
    root: &NodeRef,
    run: &NodeRef,
    start: usize,
    end: usize,
) -> (usize, usize) {
    if root.is_password_input() {
        // Its text is masked, so the offsets aren't those of the runs.
        return (start, end);
    }
    let wanted = invalid(run);
    let mut range_start = start;
    let mut found = false;
    let mut run_end = 0;
    for other in root.filtered_children(text_runs_of(root.id())) {
        let run_start = run_end;
        run_end += other.data().value().unwrap_or_default().chars().count();
        if run_start >= end && found {
            break;
        }
        if other.id() == run.id() {
            found = true;
        } else if run_end > start && invalid(&other) != wanted {
            if found {
                return (range_start, run_start.min(end));
            }
            range_start = run_end.max(start);
        }
    }
    (range_start, end)
}

/// Whether the children that only `parent` has, and not `other_parent`, look different from the
/// text beside them.
pub(crate) fn changed_children_differ_from_neighbors(
    parent: &NodeRef,
    other_parent: &NodeRef,
    text_root: &NodeRef,
) -> bool {
    let child_ids = parent.data().children();
    let other_child_ids = other_parent.data().children();
    let common_prefix_len = child_ids
        .iter()
        .zip(other_child_ids)
        .take_while(|(id, other_id)| id == other_id)
        .count();
    let common_suffix_len = child_ids[common_prefix_len..]
        .iter()
        .rev()
        .zip(other_child_ids[common_prefix_len..].iter().rev())
        .take_while(|(id, other_id)| id == other_id)
        .count();
    parent
        .child_ids()
        .skip(common_prefix_len)
        .take(child_ids.len() - common_prefix_len - common_suffix_len)
        .filter_map(|id| parent.tree_state.node_by_id(id))
        .any(|child| {
            child
                .preceding_filtered_siblings(text_runs_of(text_root.id()))
                .next()
                .is_some_and(|neighbor| text_attributes_differ(&child, &neighbor))
                || child
                    .following_filtered_siblings(text_runs_of(text_root.id()))
                    .next()
                    .is_some_and(|neighbor| text_attributes_differ(&child, &neighbor))
        })
}

#[cfg(test)]
mod tests {
    use super::{UnchangedFormats, text_attributes_differ};
    use accesskit::{Color, Node, NodeId, Role, TextAlign, TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::Tree;

    /// Two runs in a container in a paragraph in a window, with `set` applied to some of them.
    fn tree(set: fn(&mut Node), on: &[u64]) -> Tree {
        let nodes = [
            (0, Role::Window, vec![1]),
            (1, Role::Label, vec![2]),
            (2, Role::GenericContainer, vec![3, 4]),
            (3, Role::TextRun, vec![]),
            (4, Role::TextRun, vec![]),
        ]
        .map(|(id, role, children)| {
            let mut node = Node::new(role);
            node.set_children(children.into_iter().map(NodeId).collect::<Vec<_>>());
            if on.contains(&id) {
                set(&mut node);
            }
            (NodeId(id), node)
        });
        let update = TreeUpdate {
            nodes: nodes.into(),
            tree: Some(TreeInfo::new(NodeId(0))),
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        };
        Tree::new(update, true)
    }

    #[test]
    fn unchanged_formats_differ_like_text_attributes() {
        let attributes: [fn(&mut Node); 10] = [
            |node| node.set_font_family("Noto"),
            |node| node.set_font_size(12.0),
            |node| node.set_font_weight(700.0),
            |node| node.set_italic(),
            |node| node.set_language("th"),
            |node| node.set_text_align(TextAlign::Right),
            |node| node.set_is_spelling_error(),
            |node| node.set_is_grammar_error(),
            |node| {
                node.set_background_color(Color { red: 1, green: 2, blue: 3, alpha: 255 });
            },
            |node| {
                node.set_foreground_color(Color { red: 1, green: 2, blue: 3, alpha: 255 });
            },
        ];
        let places: [&[u64]; 8] = [&[], &[0], &[1], &[2], &[3], &[4], &[1, 3], &[0, 2]];
        for (index, set) in attributes.into_iter().enumerate() {
            for (old_on, new_on) in places.iter().flat_map(|old| places.map(|new| (*old, new))) {
                let (old, new) = (tree(set, old_on), tree(set, new_on));
                let mut formats = UnchangedFormats::default();
                for id in [3, 4, 1, 3] {
                    let find = |tree: &Tree| {
                        tree.state().node_by_tree_local_id(NodeId(id), TreeId::ROOT).unwrap().id()
                    };
                    let old_node = old.state().node_by_id(find(&old)).unwrap();
                    let new_node = new.state().node_by_id(find(&new)).unwrap();
                    assert_eq!(
                        formats.differ(&old_node, &new_node),
                        text_attributes_differ(&old_node, &new_node),
                        "attribute {index} of {id}, from {old_on:?} to {new_on:?}"
                    );
                }
            }
        }
    }
}
