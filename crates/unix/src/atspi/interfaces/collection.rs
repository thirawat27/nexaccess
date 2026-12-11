// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

use accesskit_atspi_common::{
    FullNodeId, Interface, MatchRule, MatchType, PlatformNode, Role, State, StateSet,
    TreeTraversalType,
};
use serde::Deserialize;
use std::collections::HashMap;
use zbus::{ObjectPath, Type, fdo, interface, names::OwnedUniqueName};

use crate::atspi::{ObjectId, OwnedObjectAddress};

/// A match rule as it is on the bus. States and roles are sets of bits, 32 to a number.
/// Anything goes here: a client may know roles and states that we do not.
#[derive(Debug, Deserialize, Type)]
pub(crate) struct RawMatchRule {
    states: Vec<i32>,
    states_match: i32,
    attributes: HashMap<String, String>,
    attributes_match: i32,
    roles: Vec<i32>,
    roles_match: i32,
    interfaces: Vec<String>,
    interfaces_match: i32,
    invert: bool,
}

fn match_type(value: i32) -> fdo::Result<MatchType> {
    MatchType::try_from(value).map_err(|_| fdo::Error::InvalidArgs("Unknown match type.".into()))
}

fn bits(words: &[i32]) -> impl Iterator<Item = u32> {
    (0..).zip(words).flat_map(|(index, word)| {
        (0..32)
            .filter(move |bit| word & (1 << bit) != 0)
            .map(move |bit| index * 32 + bit)
    })
}

fn state(bit: u32) -> Option<State> {
    let set = StateSet::from_bits(1u64.checked_shl(bit)?).ok()?;
    set.iter().next()
}

/// Clients write `org.a11y.atspi.Text`, `Text` or `text`.
fn interface_from_name(name: &str) -> Option<Interface> {
    const PREFIX: &str = "org.a11y.atspi.";
    let name = name.strip_prefix(PREFIX).unwrap_or(name);
    [
        ("Accessible", Interface::Accessible),
        ("Action", Interface::Action),
        ("Application", Interface::Application),
        ("Collection", Interface::Collection),
        ("Component", Interface::Component),
        ("Document", Interface::Document),
        ("EditableText", Interface::EditableText),
        ("Hyperlink", Interface::Hyperlink),
        ("Hypertext", Interface::Hypertext),
        ("Image", Interface::Image),
        ("Selection", Interface::Selection),
        ("Table", Interface::Table),
        ("TableCell", Interface::TableCell),
        ("Text", Interface::Text),
        ("Value", Interface::Value),
    ]
    .into_iter()
    .find(|(known, _)| known.eq_ignore_ascii_case(name))
    .map(|(_, interface)| interface)
}

/// One value can stand for several, separated by `:`; a `\` takes the next character as it is.
fn split_values(values: &str) -> Vec<String> {
    let mut result = vec![String::new()];
    let mut chars = values.chars();
    while let Some(c) = chars.next() {
        match c {
            ':' => result.push(String::new()),
            '\\' => result.last_mut().unwrap().extend(chars.next()),
            c => result.last_mut().unwrap().push(c),
        }
    }
    result
}

impl TryFrom<RawMatchRule> for MatchRule {
    type Error = fdo::Error;

    fn try_from(raw: RawMatchRule) -> fdo::Result<Self> {
        Ok(Self {
            states: bits(&raw.states).map(state).collect(),
            states_match: match_type(raw.states_match)?,
            attributes: raw
                .attributes
                .iter()
                .flat_map(|(name, values)| {
                    split_values(values)
                        .into_iter()
                        .map(|value| (name.clone(), value))
                })
                .collect(),
            attributes_match: match_type(raw.attributes_match)?,
            roles: bits(&raw.roles)
                .map(|role| Role::try_from(role).ok())
                .collect(),
            roles_match: match_type(raw.roles_match)?,
            interfaces: raw
                .interfaces
                .iter()
                .map(|name| interface_from_name(name))
                .collect(),
            interfaces_match: match_type(raw.interfaces_match)?,
            invert: raw.invert,
        })
    }
}

/// Reading order is the only order there is; the other ones (flow, tab) are taken as that.
fn is_reverse(sort_order: u32) -> bool {
    const REVERSE_CANONICAL: u32 = 4;
    sort_order >= REVERSE_CANONICAL
}

fn limit(count: i32) -> usize {
    usize::try_from(count).unwrap_or(0)
}

fn scope(tree: u32) -> fdo::Result<TreeTraversalType> {
    Ok(match tree {
        0 => TreeTraversalType::RestrictChildren,
        1 => TreeTraversalType::RestrictSibling,
        2 => TreeTraversalType::Inorder,
        _ => return Err(fdo::Error::InvalidArgs("Unknown tree traversal.".into())),
    })
}

pub(crate) struct CollectionInterface {
    bus_name: OwnedUniqueName,
    node: PlatformNode,
}

impl CollectionInterface {
    pub fn new(bus_name: OwnedUniqueName, node: PlatformNode) -> Self {
        Self { bus_name, node }
    }

    fn map_error(&self) -> impl '_ + FnOnce(accesskit_atspi_common::Error) -> fdo::Error {
        |error| crate::util::map_error_from_node(&self.node, error)
    }

    fn address(&self, node: FullNodeId) -> OwnedObjectAddress {
        ObjectId::Node {
            adapter: self.node.adapter_id(),
            node,
        }
        .to_address(self.bus_name.inner())
    }

    fn addresses(&self, nodes: Vec<FullNodeId>) -> Vec<OwnedObjectAddress> {
        nodes.into_iter().map(|node| self.address(node)).collect()
    }

    /// The number of the node at `path`, which must belong to the same adapter.
    fn node_number(&self, path: &ObjectPath<'_>) -> fdo::Result<u128> {
        ObjectId::parse_node_path(path.as_str())
            .filter(|(adapter, _)| *adapter == self.node.adapter_id())
            .map(|(_, node)| node)
            .ok_or_else(|| fdo::Error::InvalidArgs("Not an object of this collection.".into()))
    }
}

/// `traverse` says whether to look inside objects that manage their descendants. AccessKit has
/// no such objects, so there is nothing to leave out.
#[interface(name = "org.a11y.atspi.Collection")]
impl CollectionInterface {
    fn get_matches(
        &self,
        rule: RawMatchRule,
        sortby: u32,
        count: i32,
        _traverse: bool,
    ) -> fdo::Result<Vec<OwnedObjectAddress>> {
        self.node
            .matches(&rule.try_into()?, is_reverse(sortby), limit(count))
            .map(|nodes| self.addresses(nodes))
            .map_err(self.map_error())
    }

    #[allow(clippy::too_many_arguments)]
    fn get_matches_to(
        &self,
        current_object: ObjectPath<'_>,
        rule: RawMatchRule,
        sortby: u32,
        tree: u32,
        limit_scope: bool,
        count: i32,
        _traverse: bool,
    ) -> fdo::Result<Vec<OwnedObjectAddress>> {
        self.node
            .matches_to(
                self.node_number(&current_object)?,
                &rule.try_into()?,
                is_reverse(sortby),
                scope(tree)?,
                limit_scope,
                limit(count),
            )
            .map(|nodes| self.addresses(nodes))
            .map_err(self.map_error())
    }

    fn get_matches_from(
        &self,
        current_object: ObjectPath<'_>,
        rule: RawMatchRule,
        sortby: u32,
        tree: u32,
        count: i32,
        _traverse: bool,
    ) -> fdo::Result<Vec<OwnedObjectAddress>> {
        self.node
            .matches_from(
                self.node_number(&current_object)?,
                &rule.try_into()?,
                is_reverse(sortby),
                scope(tree)?,
                limit(count),
            )
            .map(|nodes| self.addresses(nodes))
            .map_err(self.map_error())
    }

    fn get_active_descendant(&self) -> fdo::Result<(OwnedObjectAddress,)> {
        let node = self.node.active_descendant().map_err(self.map_error())?;
        Ok((node.map_or_else(OwnedObjectAddress::null, |node| self.address(node)),))
    }
}

#[cfg(test)]
mod tests {
    use super::{RawMatchRule, bits, interface_from_name, split_values, state};
    use accesskit_atspi_common::{Interface, State};
    use zbus::Type;

    #[test]
    fn rule_has_the_signature_of_the_specification() {
        assert_eq!(RawMatchRule::SIGNATURE.to_string(), "(aiia{ss}iaiiasib)");
    }

    #[test]
    fn bits_are_numbered_across_words() {
        assert_eq!(
            bits(&[0b101, i32::MIN, 1]).collect::<Vec<_>>(),
            [0, 2, 63, 64]
        );
        assert_eq!(
            state((State::Focused as u64).trailing_zeros()),
            Some(State::Focused)
        );
        assert_eq!(state(64), None);
    }

    #[test]
    fn interface_names_come_in_several_forms() {
        for name in ["org.a11y.atspi.TableCell", "TableCell", "tablecell"] {
            assert_eq!(interface_from_name(name), Some(Interface::TableCell));
        }
        assert_eq!(interface_from_name("org.example.Table"), None);
    }

    #[test]
    fn attribute_values_are_split() {
        assert_eq!(split_values("main:a\\:b"), ["main", "a:b"]);
        assert_eq!(split_values(""), [""]);
    }
}
