// Copyright 2026 The nexaccess-macos contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! The custom rotors of a window: headings, links, landmarks and form controls, which VoiceOver
//! lists in its rotor (VO-U) and moves between with VO-Command-arrow keys.
//!
//! A search starts from where the VoiceOver cursor is, in document order, so "next heading" from
//! a button is the first heading after the button, as in a web page.

use accesskit::Role;
use accesskit_consumer::{FilterResult, FullNodeId, NodeRef};

use crate::filters::filter;

/// The label of the form controls rotor. VoiceOver has no rotor type for form controls, so this
/// one is a custom rotor with a label of its own.
pub(crate) const FORM_CONTROLS_LABEL: &str = "Form Controls";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RotorKind {
    Headings,
    Links,
    Landmarks,
    FormControls,
}

impl RotorKind {
    pub(crate) const ALL: [RotorKind; 4] = [
        RotorKind::Headings,
        RotorKind::Links,
        RotorKind::Landmarks,
        RotorKind::FormControls,
    ];

    pub(crate) fn matches(self, node: &NodeRef) -> bool {
        let role = node.role();
        match self {
            RotorKind::Headings => role == Role::Heading,
            RotorKind::Links => role == Role::Link,
            RotorKind::Landmarks => is_landmark(node),
            RotorKind::FormControls => is_form_control(role),
        }
    }
}

fn is_landmark(node: &NodeRef) -> bool {
    match node.role() {
        Role::Banner
        | Role::Complementary
        | Role::ContentInfo
        | Role::Main
        | Role::Navigation
        | Role::Search => true,
        // As in HTML, regions and forms are landmarks only when they have a name.
        Role::Region | Role::Form => node.label().is_some_and(|label| !label.is_empty()),
        _ => false,
    }
}

/// What VoiceOver says a landmark is. AppKit has no role descriptions for the landmark subroles,
/// so without these a landmark is a "group"; the words are those of Chromium and WebKit.
pub(crate) fn landmark_role_description(node: &NodeRef) -> Option<&'static str> {
    if !is_landmark(node) && !matches!(node.role(), Role::Header | Role::Footer) {
        return None;
    }
    Some(match node.role() {
        Role::Banner | Role::Header => "banner",
        Role::Complementary => "complementary",
        Role::ContentInfo | Role::Footer => "content information",
        Role::Main => "main",
        Role::Navigation => "navigation",
        Role::Search => "search",
        Role::Region => "region",
        Role::Form => "form",
        _ => return None,
    })
}

fn is_form_control(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::DefaultButton
            | Role::CheckBox
            | Role::RadioButton
            | Role::Switch
            | Role::TextInput
            | Role::MultilineTextInput
            | Role::SearchInput
            | Role::DateInput
            | Role::DateTimeInput
            | Role::WeekInput
            | Role::MonthInput
            | Role::TimeInput
            | Role::EmailInput
            | Role::NumberInput
            | Role::PasswordInput
            | Role::PhoneNumberInput
            | Role::UrlInput
            | Role::ColorWell
            | Role::ComboBox
            | Role::EditableComboBox
            | Role::ListBox
            | Role::Slider
            | Role::SpinButton
    )
}

/// The nodes under `root` (`root` included) that VoiceOver can reach, in document order.
pub(crate) fn document_order<'a>(root: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    fn visit<'a>(node: &NodeRef<'a>, out: &mut Vec<NodeRef<'a>>) {
        out.push(*node);
        for child in node.filtered_children(filter) {
            visit(&child, out);
        }
    }
    let mut out = Vec::new();
    if filter(root) == FilterResult::Include {
        visit(root, &mut out);
    } else {
        for child in root.filtered_children(filter) {
            visit(&child, &mut out);
        }
    }
    out
}

/// Whether `root` has anything for the rotor of `kind`.
pub(crate) fn has_items(root: &NodeRef, kind: RotorKind) -> bool {
    document_order(root).iter().any(|node| kind.matches(node))
}

/// The item of `kind` after (or, if not `forward`, before) `current` in document order, whose
/// label contains `filter_text` (ignoring case). Without `current`, or when `current` is not under
/// `root`, the search starts at the start (or end) of the document.
pub(crate) fn search(
    root: &NodeRef,
    kind: RotorKind,
    current: Option<FullNodeId>,
    forward: bool,
    filter_text: &str,
) -> Option<FullNodeId> {
    let nodes = document_order(root);
    let position = current.and_then(|id| nodes.iter().position(|node| node.id() == id));
    let filter_text = filter_text.to_lowercase();
    let wanted = |node: &&NodeRef| {
        kind.matches(node)
            && (filter_text.is_empty()
                || node
                    .label()
                    .is_some_and(|label| label.to_lowercase().contains(&filter_text)))
    };
    let found = if forward {
        let start = position.map_or(0, |position| position + 1);
        nodes[start..].iter().find(wanted)
    } else {
        let end = position.unwrap_or(nodes.len());
        nodes[..end].iter().rev().find(wanted)
    };
    found.map(|node| node.id())
}
