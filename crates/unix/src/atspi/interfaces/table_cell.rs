// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

use accesskit_atspi_common::{CellExtents, FullNodeId, PlatformNode};
use zbus::{fdo, interface, names::OwnedUniqueName};

use crate::atspi::{ObjectId, OwnedObjectAddress};

pub(crate) struct TableCellInterface {
    bus_name: OwnedUniqueName,
    node: PlatformNode,
}

impl TableCellInterface {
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

    fn extents(&self) -> fdo::Result<Option<CellExtents>> {
        self.node.cell_extents().map_err(self.map_error())
    }
}

#[interface(name = "org.a11y.atspi.TableCell")]
impl TableCellInterface {
    #[zbus(property)]
    fn column_span(&self) -> fdo::Result<i32> {
        Ok(self.extents()?.map_or(1, |cell| cell.column_span))
    }

    /// Row and column.
    #[zbus(property)]
    fn position(&self) -> fdo::Result<(i32, i32)> {
        Ok(self
            .extents()?
            .map_or((-1, -1), |cell| (cell.row, cell.column)))
    }

    #[zbus(property)]
    fn row_span(&self) -> fdo::Result<i32> {
        Ok(self.extents()?.map_or(1, |cell| cell.row_span))
    }

    #[zbus(property)]
    fn table(&self) -> fdo::Result<OwnedObjectAddress> {
        let table = self.node.cell_table().map_err(self.map_error())?;
        Ok(table.map_or_else(OwnedObjectAddress::null, |table| self.address(table)))
    }

    fn get_row_column_span(&self) -> fdo::Result<(bool, i32, i32, i32, i32)> {
        Ok(self.extents()?.map_or((false, -1, -1, 0, 0), |cell| {
            (true, cell.row, cell.column, cell.row_span, cell.column_span)
        }))
    }

    fn get_column_header_cells(&self) -> fdo::Result<Vec<OwnedObjectAddress>> {
        let headers = self.node.cell_column_headers().map_err(self.map_error())?;
        Ok(headers.into_iter().map(|id| self.address(id)).collect())
    }

    fn get_row_header_cells(&self) -> fdo::Result<Vec<OwnedObjectAddress>> {
        let headers = self.node.cell_row_headers().map_err(self.map_error())?;
        Ok(headers.into_iter().map(|id| self.address(id)).collect())
    }
}
