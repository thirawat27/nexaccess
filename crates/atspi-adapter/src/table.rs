// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Rows and columns, for the AT-SPI Table and TableCell interfaces.
//!
//! Both interfaces count the rows and columns that exist in the tree. Where a table only
//! creates the rows in view, the position in the whole table is in the `rowindex`, `colindex`,
//! `rowcount` and `colcount` attributes.

use accesskit::{ActionRequest, Role};
use accesskit_consumer::{FullNodeId, NodeRef};
use std::{
    collections::{BTreeSet, HashMap},
    rc::Rc,
};

use crate::{
    Error, PlatformNode, Result,
    filters::{Scope, filtered_parent, scoped_children},
    multi_selection::selection_requests,
};

/// No real cell spans more columns; keeps a bad value from filling the memory.
const MAX_COLUMN_SPAN: usize = 1000;

pub(crate) fn is_table(node: &NodeRef<'_>) -> bool {
    matches!(
        node.role(),
        Role::Table | Role::Grid | Role::ListGrid | Role::TreeGrid
    )
}

pub(crate) fn is_cell(node: &NodeRef<'_>) -> bool {
    matches!(
        node.role(),
        Role::Cell | Role::GridCell | Role::RowHeader | Role::ColumnHeader
    )
}

pub(crate) struct Cell {
    id: FullNodeId,
    role: Role,
    selected: bool,
    row: usize,
    column: usize,
    row_span: usize,
    column_span: usize,
}

impl Cell {
    fn is_header(&self) -> bool {
        matches!(self.role, Role::ColumnHeader | Role::RowHeader)
    }

    fn covers_column(&self, column: usize) -> bool {
        (self.column..self.column + self.column_span).contains(&column)
    }

    fn covers_row(&self, row: usize) -> bool {
        (self.row..self.row + self.row_span).contains(&row)
    }

    fn shares_column_with(&self, other: &Cell) -> bool {
        self.column < other.column + other.column_span
            && other.column < self.column + self.column_span
    }

    fn shares_row_with(&self, other: &Cell) -> bool {
        self.row < other.row + other.row_span && other.row < self.row + self.row_span
    }
}

/// A cell as the tree describes it, before its place is known.
struct FoundCell {
    id: FullNodeId,
    role: Role,
    selected: bool,
    column_index: Option<usize>,
    row_span: usize,
    column_span: usize,
}

#[derive(Default)]
struct FoundRow {
    /// Not there when cells are direct children of the table.
    id: Option<FullNodeId>,
    selected: bool,
    cells: Vec<FoundCell>,
}

#[derive(Default)]
struct Collector {
    caption: Option<FullNodeId>,
    rows: Vec<FoundRow>,
    /// The row that cells without a row element go to, and the index they declare for it.
    loose_row: Option<(usize, Option<usize>)>,
}

impl Collector {
    fn visit(&mut self, node: &NodeRef<'_>, scope: Rc<Scope>, row: Option<usize>) {
        for (child, scope) in scoped_children(node, scope, false) {
            if is_table(&child) {
                continue;
            }
            if is_cell(&child) {
                let row = row.unwrap_or_else(|| self.loose_row(&child));
                let data = child.data();
                self.rows[row].cells.push(FoundCell {
                    id: child.id(),
                    role: child.role(),
                    selected: child.is_selected() == Some(true),
                    column_index: data.column_index(),
                    row_span: data.row_span().unwrap_or(1).max(1),
                    column_span: data.column_span().unwrap_or(1).clamp(1, MAX_COLUMN_SPAN),
                });
            } else if child.role() == Role::Row {
                self.loose_row = None;
                self.rows.push(FoundRow {
                    id: Some(child.id()),
                    selected: child.is_selected() == Some(true),
                    cells: Vec::new(),
                });
                self.visit(&child, scope.child(&child), Some(self.rows.len() - 1));
            } else {
                if child.role() == Role::Caption && self.caption.is_none() {
                    self.caption = Some(child.id());
                }
                self.visit(&child, scope.child(&child), row);
            }
        }
    }

    fn loose_row(&mut self, cell: &NodeRef<'_>) -> usize {
        let index = cell.data().row_index();
        match self.loose_row {
            Some((row, current)) if current == index => row,
            _ => {
                self.rows.push(FoundRow::default());
                let row = self.rows.len() - 1;
                self.loose_row = Some((row, index));
                row
            }
        }
    }
}

struct Row {
    id: Option<FullNodeId>,
    selected: bool,
}

pub(crate) struct TableModel {
    caption: Option<FullNodeId>,
    rows: Vec<Row>,
    n_columns: usize,
    /// In reading order; AT-SPI's "index" of a cell is its position here.
    cells: Vec<Cell>,
    by_id: HashMap<FullNodeId, usize>,
    by_position: HashMap<(usize, usize), usize>,
}

impl TableModel {
    pub(crate) fn new(table: &NodeRef<'_>) -> Self {
        let mut collector = Collector::default();
        collector.visit(table, Rc::new(Scope::of(table)), None);
        let Collector { caption, rows, .. } = collector;

        // When every cell says which column it is in, believe it: a row may leave cells out.
        // The columns that occur are numbered without gaps.
        let declared_columns: Option<BTreeSet<usize>> = rows
            .iter()
            .flat_map(|row| &row.cells)
            .map(|cell| cell.column_index)
            .collect();
        let declared_columns: Option<Vec<usize>> =
            declared_columns.map(|columns| columns.into_iter().collect());

        let n_rows = rows.len();
        let mut model = Self {
            caption,
            rows: Vec::with_capacity(n_rows),
            n_columns: 0,
            cells: Vec::new(),
            by_id: HashMap::new(),
            by_position: HashMap::new(),
        };
        for (row_index, row) in rows.into_iter().enumerate() {
            model.rows.push(Row {
                id: row.id,
                selected: row.selected,
            });
            let mut next_column = 0;
            for cell in row.cells {
                let (column, column_span) = match (&declared_columns, cell.column_index) {
                    (Some(columns), Some(index)) => {
                        let end = index.saturating_add(cell.column_span);
                        let first = columns.partition_point(|column| *column < index);
                        let last = columns.partition_point(|column| *column < end);
                        (first, last - first)
                    }
                    _ => {
                        // Skip what a cell of an earlier row reaches down into.
                        while model.by_position.contains_key(&(row_index, next_column)) {
                            next_column += 1;
                        }
                        (next_column, cell.column_span)
                    }
                };
                next_column = column + column_span;
                model.n_columns = model.n_columns.max(next_column);
                model.add_cell(Cell {
                    id: cell.id,
                    role: cell.role,
                    selected: cell.selected,
                    row: row_index,
                    column,
                    row_span: cell.row_span.min(n_rows - row_index),
                    column_span,
                });
            }
        }
        model
    }

    fn add_cell(&mut self, cell: Cell) {
        let index = self.cells.len();
        for row in cell.row..cell.row + cell.row_span {
            for column in cell.column..cell.column + cell.column_span {
                self.by_position.entry((row, column)).or_insert(index);
            }
        }
        self.by_id.insert(cell.id, index);
        self.cells.push(cell);
    }

    pub(crate) fn row_ids(&self) -> impl Iterator<Item = FullNodeId> {
        self.rows.iter().filter_map(|row| row.id)
    }

    /// The cells that are not headers.
    pub(crate) fn data_cell_ids(&self) -> impl Iterator<Item = FullNodeId> {
        self.cells
            .iter()
            .filter(|cell| !cell.is_header())
            .map(|cell| cell.id)
    }

    fn index_at(&self, row: i32, column: i32) -> Option<usize> {
        let position = (usize::try_from(row).ok()?, usize::try_from(column).ok()?);
        self.by_position.get(&position).copied()
    }

    fn cell_at(&self, row: i32, column: i32) -> Option<&Cell> {
        self.index_at(row, column).map(|index| &self.cells[index])
    }

    fn cell_at_index(&self, index: i32) -> Option<&Cell> {
        self.cells.get(usize::try_from(index).ok()?)
    }

    fn cell(&self, id: FullNodeId) -> Option<&Cell> {
        self.by_id.get(&id).map(|index| &self.cells[*index])
    }

    fn extents(&self, cell: &Cell) -> Result<CellExtents> {
        Ok(CellExtents {
            row: to_i32(cell.row)?,
            column: to_i32(cell.column)?,
            row_span: to_i32(cell.row_span)?,
            column_span: to_i32(cell.column_span)?,
            is_selected: cell.selected || self.rows[cell.row].selected,
        })
    }

    /// A row is selected if it says so itself, or if all its cells are.
    fn selected_rows(&self) -> Vec<i32> {
        let mut cells = vec![AllSelected::default(); self.rows.len()];
        for cell in &self.cells {
            for row in &mut cells[cell.row..cell.row + cell.row_span] {
                row.add(cell);
            }
        }
        indices_where(
            self.rows
                .iter()
                .zip(cells)
                .map(|(row, cells)| row.selected || cells.get()),
        )
    }

    /// A column is selected if all its cells are, not counting the headers.
    fn selected_columns(&self) -> Vec<i32> {
        let mut columns = vec![AllSelected::default(); self.n_columns];
        for cell in &self.cells {
            if cell.role != Role::ColumnHeader {
                for column in &mut columns[cell.column..cell.column + cell.column_span] {
                    column.add(cell);
                }
            }
        }
        indices_where(columns.into_iter().map(AllSelected::get))
    }

    fn column_header(&self, column: i32) -> Option<FullNodeId> {
        let column = usize::try_from(column).ok()?;
        self.cells
            .iter()
            .find(|cell| cell.role == Role::ColumnHeader && cell.covers_column(column))
            .map(|cell| cell.id)
    }

    fn row_header(&self, row: i32) -> Option<FullNodeId> {
        let row = usize::try_from(row).ok()?;
        self.cells
            .iter()
            .find(|cell| cell.role == Role::RowHeader && cell.covers_row(row))
            .map(|cell| cell.id)
    }
}

/// Whether there were any cells, and all of them were selected.
#[derive(Clone, Copy, Default)]
struct AllSelected {
    any: bool,
    unselected: bool,
}

impl AllSelected {
    fn add(&mut self, cell: &Cell) {
        self.any = true;
        self.unselected |= !cell.selected;
    }

    fn get(self) -> bool {
        self.any && !self.unselected
    }
}

fn indices_where(flags: impl Iterator<Item = bool>) -> Vec<i32> {
    (0..)
        .zip(flags)
        .filter_map(|(index, flag)| flag.then_some(index))
        .collect()
}

fn to_i32(value: usize) -> Result<i32> {
    i32::try_from(value).map_err(|_| Error::IndexOutOfRange)
}

/// Where a cell is, and how many rows and columns it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellExtents {
    pub row: i32,
    pub column: i32,
    pub row_span: i32,
    pub column_span: i32,
    pub is_selected: bool,
}

/// The AT-SPI Table interface. A position that does not exist is not an error: it gives no
/// object, -1, or an empty string.
impl PlatformNode {
    fn with_table<T>(&self, f: impl FnOnce(&TableModel) -> Result<T>) -> Result<T> {
        self.resolve_with_context(|node, _, context| {
            if is_table(&node) {
                f(&context.table_model(&node))
            } else {
                Err(Error::UnsupportedInterface)
            }
        })
    }

    pub fn supports_table(&self) -> Result<bool> {
        self.resolve(|node| Ok(is_table(&node)))
    }

    pub fn table_row_count(&self) -> Result<i32> {
        self.with_table(|table| to_i32(table.rows.len()))
    }

    pub fn table_column_count(&self) -> Result<i32> {
        self.with_table(|table| to_i32(table.n_columns))
    }

    pub fn table_caption(&self) -> Result<Option<FullNodeId>> {
        self.with_table(|table| Ok(table.caption))
    }

    pub fn table_cell_at(&self, row: i32, column: i32) -> Result<Option<FullNodeId>> {
        self.with_table(|table| Ok(table.cell_at(row, column).map(|cell| cell.id)))
    }

    pub fn table_index_at(&self, row: i32, column: i32) -> Result<i32> {
        self.with_table(|table| table.index_at(row, column).map_or(Ok(-1), to_i32))
    }

    pub fn table_extents_at(&self, row: i32, column: i32) -> Result<Option<CellExtents>> {
        self.with_table(|table| {
            let cell = table.cell_at(row, column);
            cell.map(|cell| table.extents(cell)).transpose()
        })
    }

    pub fn table_extents_at_index(&self, index: i32) -> Result<Option<CellExtents>> {
        self.with_table(|table| {
            let cell = table.cell_at_index(index);
            cell.map(|cell| table.extents(cell)).transpose()
        })
    }

    pub fn table_row_header(&self, row: i32) -> Result<Option<FullNodeId>> {
        self.with_table(|table| Ok(table.row_header(row)))
    }

    pub fn table_column_header(&self, column: i32) -> Result<Option<FullNodeId>> {
        self.with_table(|table| Ok(table.column_header(column)))
    }

    /// The name of the row's header.
    pub fn table_row_description(&self, row: i32) -> Result<String> {
        self.name_of(self.table_row_header(row)?)
    }

    /// The name of the column's header.
    pub fn table_column_description(&self, column: i32) -> Result<String> {
        self.name_of(self.table_column_header(column)?)
    }

    fn name_of(&self, id: Option<FullNodeId>) -> Result<String> {
        id.map_or(Ok(String::new()), |id| self.relative(id).name())
    }

    pub fn table_selected_rows(&self) -> Result<Vec<i32>> {
        self.with_table(|table| Ok(table.selected_rows()))
    }

    pub fn table_selected_columns(&self) -> Result<Vec<i32>> {
        self.with_table(|table| Ok(table.selected_columns()))
    }

    /// Select or deselect a row, or all its cells if rows cannot be selected. False if that is
    /// not possible.
    pub fn table_set_row_selected(&self, row: i32, selected: bool) -> Result<bool> {
        self.request_in_table(|node, table| {
            let row = usize::try_from(row).ok()?;
            let find = |id| node.tree_state.node_by_id(id);
            let element = table.rows.get(row)?.id.and_then(find);
            if element.is_some_and(|row| row.is_selectable()) {
                return selection_requests(element, selected, node.is_multiselectable());
            }
            let cells = table.cells.iter().filter(|cell| cell.covers_row(row));
            let cells = cells.filter(|cell| !cell.is_header());
            selection_requests(
                cells.filter_map(|cell| find(cell.id)),
                selected,
                node.is_multiselectable(),
            )
        })
    }

    /// Select or deselect all cells of a column. False if that is not possible.
    ///
    /// This leaves the header alone, since clicking that usually sorts the table.
    pub fn table_set_column_selected(&self, column: i32, selected: bool) -> Result<bool> {
        self.request_in_table(|node, table| {
            let column = usize::try_from(column).ok()?;
            let cells = table.cells.iter().filter(|cell| cell.covers_column(column));
            let cells = cells.filter(|cell| !cell.is_header());
            selection_requests(
                cells.filter_map(|cell| node.tree_state.node_by_id(cell.id)),
                selected,
                node.is_multiselectable(),
            )
        })
    }

    fn request_in_table(
        &self,
        f: impl FnOnce(&NodeRef<'_>, &TableModel) -> Option<Vec<ActionRequest>>,
    ) -> Result<bool> {
        self.request(|node, context| {
            if is_table(&node) {
                Ok(f(&node, &context.table_model(&node)))
            } else {
                Err(Error::UnsupportedInterface)
            }
        })
    }
}

/// The AT-SPI TableCell interface.
impl PlatformNode {
    /// `f` gets the table's id too, and nothing at all if the cell is not in a table.
    fn with_cell<T>(
        &self,
        f: impl FnOnce(Option<(FullNodeId, &TableModel, &Cell)>) -> Result<T>,
    ) -> Result<T> {
        self.resolve_with_context(|node, _, context| {
            if !is_cell(&node) {
                return Err(Error::UnsupportedInterface);
            }
            let mut ancestor = filtered_parent(&node);
            while let Some(table) = ancestor {
                if is_table(&table) {
                    let model = context.table_model(&table);
                    let cell = model.cell(node.id());
                    return f(cell.map(|cell| (table.id(), &*model, cell)));
                }
                ancestor = filtered_parent(&table);
            }
            f(None)
        })
    }

    fn headers(&self, is_header: impl Fn(&Cell, &Cell) -> bool) -> Result<Vec<FullNodeId>> {
        self.with_cell(|cell| {
            let Some((_, table, cell)) = cell else {
                return Ok(Vec::new());
            };
            Ok(table
                .cells
                .iter()
                .filter(|header| is_header(header, cell))
                .map(|header| header.id)
                .collect())
        })
    }

    pub fn supports_table_cell(&self) -> Result<bool> {
        self.resolve(|node| Ok(is_cell(&node)))
    }

    pub fn cell_table(&self) -> Result<Option<FullNodeId>> {
        self.with_cell(|cell| Ok(cell.map(|(table, _, _)| table)))
    }

    pub fn cell_extents(&self) -> Result<Option<CellExtents>> {
        self.with_cell(|cell| cell.map(|(_, table, cell)| table.extents(cell)).transpose())
    }

    /// The headers above this cell, from the top down.
    pub fn cell_column_headers(&self) -> Result<Vec<FullNodeId>> {
        self.headers(|header, cell| {
            header.role == Role::ColumnHeader
                && header.row < cell.row
                && header.shares_column_with(cell)
        })
    }

    /// The headers of the rows this cell is in.
    pub fn cell_row_headers(&self) -> Result<Vec<FullNodeId>> {
        self.headers(|header, cell| {
            header.role == Role::RowHeader && header.id != cell.id && header.shares_row_with(cell)
        })
    }
}
