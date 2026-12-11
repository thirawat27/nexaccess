// Copyright 2022 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.
//
// Modified for nexaccess in 2026 (port to zbus 6; forked from accesskit_unix 0.24.2). See NOTICE.md.

use crate::atspi::OwnedObjectAddress;
use accesskit_atspi_common::{FullNodeId, PlatformNode};
use serde::{Serialize, Serializer};
use zbus::{
    names::UniqueName,
    ObjectPath, OwnedObjectPath, Signature, Structure, Type,
};

const ACCESSIBLE_PATH_PREFIX: &str = "/org/a11y/atspi/accessible/";
const ROOT_PATH: &str = "/org/a11y/atspi/accessible/root";
const CACHE_PATH: &str = "/org/a11y/atspi/cache";

pub(crate) fn cache_path() -> OwnedObjectPath {
    ObjectPath::from_str_unchecked(CACHE_PATH).into()
}

#[derive(Debug, PartialEq)]
pub(crate) enum ObjectId {
    Root,
    Node { adapter: usize, node: FullNodeId },
}

impl ObjectId {
    pub(crate) fn to_address(&self, bus_name: &UniqueName) -> OwnedObjectAddress {
        OwnedObjectAddress::new(bus_name, self.path())
    }

    pub(crate) fn path(&self) -> OwnedObjectPath {
        match self {
            Self::Root => ObjectPath::from_str_unchecked(ROOT_PATH),
            Self::Node { adapter, node } => ObjectPath::from_string_unchecked(format!(
                "{}{}/{}",
                ACCESSIBLE_PATH_PREFIX,
                adapter,
                u128::from(*node)
            )),
        }
        .into()
    }

    /// The adapter and the number of the node at `path`, the way [`Self::path`] writes them.
    pub(crate) fn parse_node_path(path: &str) -> Option<(usize, u128)> {
        let (adapter, node) = path.strip_prefix(ACCESSIBLE_PATH_PREFIX)?.split_once('/')?;
        Some((adapter.parse().ok()?, node.parse().ok()?))
    }
}

impl Serialize for ObjectId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Root => serializer.serialize_str("root"),
            Self::Node { node, .. } => serializer.serialize_str(&u128::from(*node).to_string()),
        }
    }
}

impl Type for ObjectId {
    const SIGNATURE: &'static Signature = <&str>::SIGNATURE;
}

impl From<ObjectId> for Structure<'_> {
    fn from(id: ObjectId) -> Self {
        Self::from((match id {
            ObjectId::Root => "root".into(),
            ObjectId::Node { node, .. } => u128::from(node).to_string(),
        },))
    }
}

impl From<&PlatformNode> for ObjectId {
    fn from(node: &PlatformNode) -> Self {
        Self::Node {
            adapter: node.adapter_id(),
            node: node.id(),
        }
    }
}
