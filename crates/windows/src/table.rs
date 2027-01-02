// Copyright 2027 The nexaccess contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Which rows a table has, and where its cells are.
//!
//! A program can give the indices of rows and columns. Where it doesn't, they are worked out as a
//! browser does for HTML: a row comes after the one before it, and a cell takes the first column
//! that is free, next to the cell before it and below cells that span several rows.

use accesskit::Role;
use accesskit_consumer::{FullNodeId, NodeRef};
use hashbrown::HashMap;
use std::ops::Range;

use crate::filters::filter;

pub(crate) fn is_table(role: Role) -> bool {
    matches!(
        role,
        Role::Table | Role::Grid | Role::TreeGrid | Role::ListGrid
    )
}

pub(crate) fn is_cell(role: Role) -> bool {
    matches!(
        role,
        Role::Cell | Role::GridCell | Role::RowHeader | Role::ColumnHeader
    )
}

/// The nearest table that `node` is in.
pub(crate) fn containing_table<'a>(node: &NodeRef<'a>) -> Option<NodeRef<'a>> {
    let mut current = node.parent();
    while let Some(candidate) = current {
        if is_table(candidate.role()) {
            return Some(candidate);
        }
        current = candidate.parent();
    }
    None
}

/// The rows of `table`, in order, also those in row groups.
fn rows<'a>(table: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    fn collect<'a>(node: &NodeRef<'a>, rows: &mut Vec<NodeRef<'a>>) {
        for child in node.filtered_children(filter) {
            match child.role() {
                Role::Row => rows.push(child),
                Role::RowGroup => collect(&child, rows),
                _ => (),
            }
        }
    }
    let mut result = Vec::new();
    collect(table, &mut result);
    result
}

struct Cell {
    id: FullNodeId,
    role: Role,
    rows: Range<usize>,
    columns: Range<usize>,
}

fn overlap(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

pub(crate) fn row_span(cell: &NodeRef) -> usize {
    cell.data().row_span().unwrap_or(1).max(1)
}

pub(crate) fn column_span(cell: &NodeRef) -> usize {
    cell.data().column_span().unwrap_or(1).max(1)
}

/// It takes a look at the whole table to make this, so `Context` keeps it for the next question.
pub(crate) struct Layout {
    /// Row by row.
    cells: Vec<Cell>,
    index_by_id: HashMap<FullNodeId, usize>,
    row_count: usize,
    column_count: usize,
}

impl Layout {
    pub(crate) fn new(table: &NodeRef) -> Self {
        let mut cells: Vec<Cell> = Vec::new();
        // Those that go on in later rows.
        let mut spanning: Vec<(Range<usize>, Range<usize>)> = Vec::new();
        let mut next_row = 0;
        let mut row_count = 0;
        for row in rows(table) {
            let row_index = row.data().row_index().unwrap_or(next_row);
            next_row = row_index.saturating_add(1);
            row_count = row_count.max(next_row);
            spanning.retain(|(rows, _)| rows.end > row_index);
            let first_of_row = cells.len();
            let mut next_column = 0;
            for cell in row.filtered_children(filter) {
                if !is_cell(cell.role()) {
                    continue;
                }
                let first_row = cell.data().row_index().unwrap_or(row_index);
                let column = cell.data().column_index().unwrap_or_else(|| {
                    let covering = |column: usize| {
                        let mut spanning = spanning.iter();
                        spanning.find(|(_, columns)| columns.contains(&column))
                    };
                    let mut column = next_column;
                    while let Some((_, columns)) = covering(column) {
                        column = columns.end;
                    }
                    column
                });
                next_column = column.saturating_add(column_span(&cell));
                cells.push(Cell {
                    id: cell.id(),
                    role: cell.role(),
                    rows: first_row..first_row.saturating_add(row_span(&cell)),
                    columns: column..next_column,
                });
            }
            let new = cells[first_of_row..].iter();
            spanning.extend(
                new.filter(|cell| cell.rows.end > next_row)
                    .map(|cell| (cell.rows.clone(), cell.columns.clone())),
            );
        }
        let data = table.data();
        let last_column = cells.iter().map(|cell| cell.columns.end).max();
        Self {
            row_count: data.row_count().unwrap_or(row_count),
            column_count: data
                .column_count()
                .unwrap_or_else(|| last_column.unwrap_or(0)),
            index_by_id: cells
                .iter()
                .enumerate()
                .map(|(index, cell)| (cell.id, index))
                .collect(),
            cells,
        }
    }

    pub(crate) fn row_count(&self) -> usize {
        self.row_count
    }

    pub(crate) fn column_count(&self) -> usize {
        self.column_count
    }

    /// The cell that covers a place.
    pub(crate) fn cell_at(&self, row: usize, column: usize) -> Option<FullNodeId> {
        self.cells
            .iter()
            .find(|cell| cell.rows.contains(&row) && cell.columns.contains(&column))
            .map(|cell| cell.id)
    }

    fn find(&self, id: FullNodeId) -> Option<&Cell> {
        self.index_by_id.get(&id).map(|index| &self.cells[*index])
    }

    /// The first row and the first column of a cell.
    pub(crate) fn place(&self, cell: FullNodeId) -> Option<(usize, usize)> {
        let cell = self.find(cell)?;
        Some((cell.rows.start, cell.columns.start))
    }

    pub(crate) fn headers(&self, role: Role) -> Vec<FullNodeId> {
        self.cells
            .iter()
            .filter(|cell| cell.role == role)
            .map(|cell| cell.id)
            .collect()
    }

    /// The headers of the columns that a cell is in. A column header can be below another one.
    pub(crate) fn column_headers_of(&self, cell: FullNodeId) -> Vec<FullNodeId> {
        self.headers_of(cell, Role::ColumnHeader, |header, cell| {
            overlap(&header.columns, &cell.columns)
                && (cell.role != Role::ColumnHeader || header.rows.end <= cell.rows.start)
        })
    }

    /// The headers of the rows that a cell is in. A row header can be next to another one.
    pub(crate) fn row_headers_of(&self, cell: FullNodeId) -> Vec<FullNodeId> {
        self.headers_of(cell, Role::RowHeader, |header, cell| {
            overlap(&header.rows, &cell.rows)
                && (cell.role != Role::RowHeader || header.columns.end <= cell.columns.start)
        })
    }

    fn headers_of(
        &self,
        cell: FullNodeId,
        role: Role,
        is_header_of: impl Fn(&Cell, &Cell) -> bool,
    ) -> Vec<FullNodeId> {
        let Some(cell) = self.find(cell) else {
            return Vec::new();
        };
        self.cells
            .iter()
            .filter(|header| header.role == role && is_header_of(header, cell))
            .map(|header| header.id)
            .collect()
    }
}
