// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

use accesskit_atspi_common::{FullNodeId, PlatformNode};
use zbus::{fdo, interface, names::OwnedUniqueName};

use crate::atspi::{ObjectId, OwnedObjectAddress};

pub(crate) struct TableInterface {
    bus_name: OwnedUniqueName,
    node: PlatformNode,
}

impl TableInterface {
    pub fn new(bus_name: OwnedUniqueName, node: PlatformNode) -> Self {
        Self { bus_name, node }
    }

    fn map_error(&self) -> impl '_ + FnOnce(accesskit_atspi_common::Error) -> fdo::Error {
        |error| crate::util::map_error_from_node(&self.node, error)
    }

    fn address(&self, node: Option<FullNodeId>) -> OwnedObjectAddress {
        node.map_or_else(OwnedObjectAddress::null, |node| {
            ObjectId::Node {
                adapter: self.node.adapter_id(),
                node,
            }
            .to_address(self.bus_name.inner())
        })
    }
}

#[interface(name = "org.a11y.atspi.Table")]
impl TableInterface {
    #[zbus(property)]
    fn n_rows(&self) -> fdo::Result<i32> {
        self.node.table_row_count().map_err(self.map_error())
    }

    #[zbus(property)]
    fn n_columns(&self) -> fdo::Result<i32> {
        self.node.table_column_count().map_err(self.map_error())
    }

    #[zbus(property)]
    fn caption(&self) -> fdo::Result<OwnedObjectAddress> {
        let caption = self.node.table_caption().map_err(self.map_error())?;
        Ok(self.address(caption))
    }

    /// AccessKit has nothing like it.
    #[zbus(property)]
    fn summary(&self) -> OwnedObjectAddress {
        OwnedObjectAddress::null()
    }

    #[zbus(property)]
    fn n_selected_rows(&self) -> fdo::Result<i32> {
        self.get_selected_rows().map(|rows| rows.len() as i32)
    }

    #[zbus(property)]
    fn n_selected_columns(&self) -> fdo::Result<i32> {
        self.get_selected_columns()
            .map(|columns| columns.len() as i32)
    }

    fn get_accessible_at(&self, row: i32, column: i32) -> fdo::Result<(OwnedObjectAddress,)> {
        let cell = self
            .node
            .table_cell_at(row, column)
            .map_err(self.map_error())?;
        Ok((self.address(cell),))
    }

    fn get_index_at(&self, row: i32, column: i32) -> fdo::Result<i32> {
        self.node
            .table_index_at(row, column)
            .map_err(self.map_error())
    }

    fn get_row_at_index(&self, index: i32) -> fdo::Result<i32> {
        let cell = self
            .node
            .table_extents_at_index(index)
            .map_err(self.map_error())?;
        Ok(cell.map_or(-1, |cell| cell.row))
    }

    fn get_column_at_index(&self, index: i32) -> fdo::Result<i32> {
        let cell = self
            .node
            .table_extents_at_index(index)
            .map_err(self.map_error())?;
        Ok(cell.map_or(-1, |cell| cell.column))
    }

    fn get_row_description(&self, row: i32) -> fdo::Result<String> {
        self.node
            .table_row_description(row)
            .map_err(self.map_error())
    }

    fn get_column_description(&self, column: i32) -> fdo::Result<String> {
        self.node
            .table_column_description(column)
            .map_err(self.map_error())
    }

    fn get_row_extent_at(&self, row: i32, column: i32) -> fdo::Result<i32> {
        let cell = self
            .node
            .table_extents_at(row, column)
            .map_err(self.map_error())?;
        Ok(cell.map_or(0, |cell| cell.row_span))
    }

    fn get_column_extent_at(&self, row: i32, column: i32) -> fdo::Result<i32> {
        let cell = self
            .node
            .table_extents_at(row, column)
            .map_err(self.map_error())?;
        Ok(cell.map_or(0, |cell| cell.column_span))
    }

    fn get_row_header(&self, row: i32) -> fdo::Result<(OwnedObjectAddress,)> {
        let header = self.node.table_row_header(row).map_err(self.map_error())?;
        Ok((self.address(header),))
    }

    fn get_column_header(&self, column: i32) -> fdo::Result<(OwnedObjectAddress,)> {
        let header = self
            .node
            .table_column_header(column)
            .map_err(self.map_error())?;
        Ok((self.address(header),))
    }

    fn get_selected_rows(&self) -> fdo::Result<Vec<i32>> {
        self.node.table_selected_rows().map_err(self.map_error())
    }

    fn get_selected_columns(&self) -> fdo::Result<Vec<i32>> {
        self.node.table_selected_columns().map_err(self.map_error())
    }

    fn is_row_selected(&self, row: i32) -> fdo::Result<bool> {
        Ok(self.get_selected_rows()?.contains(&row))
    }

    fn is_column_selected(&self, column: i32) -> fdo::Result<bool> {
        Ok(self.get_selected_columns()?.contains(&column))
    }

    fn is_selected(&self, row: i32, column: i32) -> fdo::Result<bool> {
        let cell = self
            .node
            .table_extents_at(row, column)
            .map_err(self.map_error())?;
        Ok(cell.is_some_and(|cell| cell.is_selected))
    }

    fn add_row_selection(&self, row: i32) -> fdo::Result<bool> {
        self.node
            .table_set_row_selected(row, true)
            .map_err(self.map_error())
    }

    fn remove_row_selection(&self, row: i32) -> fdo::Result<bool> {
        self.node
            .table_set_row_selected(row, false)
            .map_err(self.map_error())
    }

    fn add_column_selection(&self, column: i32) -> fdo::Result<bool> {
        self.node
            .table_set_column_selected(column, true)
            .map_err(self.map_error())
    }

    fn remove_column_selection(&self, column: i32) -> fdo::Result<bool> {
        self.node
            .table_set_column_selected(column, false)
            .map_err(self.map_error())
    }

    fn get_row_column_extents_at_index(
        &self,
        index: i32,
    ) -> fdo::Result<(bool, i32, i32, i32, i32, bool)> {
        let cell = self
            .node
            .table_extents_at_index(index)
            .map_err(self.map_error())?;
        Ok(cell.map_or((false, -1, -1, 0, 0, false), |cell| {
            (
                true,
                cell.row,
                cell.column,
                cell.row_span,
                cell.column_span,
                cell.is_selected,
            )
        }))
    }
}
