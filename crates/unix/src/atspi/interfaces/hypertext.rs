// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

use accesskit_atspi_common::PlatformNode;
use zbus::{fdo, interface, names::OwnedUniqueName};

use crate::atspi::{ObjectId, OwnedObjectAddress};

pub(crate) struct HypertextInterface {
    bus_name: OwnedUniqueName,
    node: PlatformNode,
}

impl HypertextInterface {
    pub fn new(bus_name: OwnedUniqueName, node: PlatformNode) -> Self {
        Self { bus_name, node }
    }

    fn map_error(&self) -> impl '_ + FnOnce(accesskit_atspi_common::Error) -> fdo::Error {
        |error| crate::util::map_error_from_node(&self.node, error)
    }
}

#[interface(name = "org.a11y.atspi.Hypertext")]
impl HypertextInterface {
    #[zbus(name = "GetNLinks")]
    fn get_n_links(&self) -> fdo::Result<i32> {
        self.node.n_links().map_err(self.map_error())
    }

    fn get_link(&self, link_index: i32) -> fdo::Result<(OwnedObjectAddress,)> {
        let link = self
            .node
            .link(link_index)
            .map_err(self.map_error())?
            .map(|node| ObjectId::Node {
                adapter: self.node.adapter_id(),
                node,
            });
        Ok(super::optional_object_address(&self.bus_name, link))
    }

    fn get_link_index(&self, character_index: i32) -> fdo::Result<i32> {
        self.node
            .link_index(character_index)
            .map_err(self.map_error())
    }
}
