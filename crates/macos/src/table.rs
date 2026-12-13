// Copyright 2026 The nexaccess-macos contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Table geometry for NSAccessibility: which rows a table has, where each cell sits, and which
//! cell is at a given column and row.
//!
//! AccessKit lets a program give `row_index`, `column_index`, spans and counts explicitly. Where it
//! leaves them out they are worked out from the tree: rows are the `Row` descendants of the table
//! (looking through row groups and excluded containers), and a cell's column is the sum of the
//! column spans of the cells before it in its row. Cells that span rows from an earlier row are
//! not accounted for in that fallback; programs with such tables should set the indices.

use accesskit::Role;
use accesskit_consumer::NodeRef;

use crate::filters::filter;

pub(crate) fn is_table(role: Role) -> bool {
    matches!(role, Role::Table | Role::Grid | Role::TreeGrid)
}

pub(crate) fn is_row(role: Role) -> bool {
    role == Role::Row
}

pub(crate) fn is_cell(role: Role) -> bool {
    matches!(
        role,
        Role::Cell | Role::GridCell | Role::RowHeader | Role::ColumnHeader
    )
}

/// The rows of `table`, in order, looking through row groups.
pub(crate) fn rows<'a>(table: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    let mut out = Vec::new();
    collect_rows(table, &mut out);
    out
}

fn collect_rows<'a>(node: &NodeRef<'a>, out: &mut Vec<NodeRef<'a>>) {
    for child in node.filtered_children(filter) {
        let role = child.role();
        if is_row(role) {
            out.push(child);
        } else if role == Role::RowGroup {
            collect_rows(&child, out);
        }
    }
}

/// The cells of `row`, in order.
pub(crate) fn cells<'a>(row: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    row.filtered_children(filter)
        .filter(|child| is_cell(child.role()))
        .collect()
}

fn ancestor<'a>(node: &NodeRef<'a>, wanted: impl Fn(Role) -> bool) -> Option<NodeRef<'a>> {
    let mut current = node.parent();
    while let Some(candidate) = current {
        if wanted(candidate.role()) {
            return Some(candidate);
        }
        if is_table(candidate.role()) {
            // Don't walk out of the nearest table.
            return None;
        }
        current = candidate.parent();
    }
    None
}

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

fn span(value: Option<usize>) -> usize {
    value.unwrap_or(1).max(1)
}

/// The index of `row` among the rows of its table.
pub(crate) fn row_index(row: &NodeRef) -> Option<usize> {
    if let Some(index) = row.data().row_index() {
        return Some(index);
    }
    let table = containing_table(row)?;
    rows(&table).iter().position(|other| other.id() == row.id())
}

/// The first row and the number of rows `cell` covers.
pub(crate) fn cell_row_range(cell: &NodeRef) -> Option<(usize, usize)> {
    let start = match cell.data().row_index() {
        Some(index) => index,
        None => row_index(&ancestor(cell, is_row)?)?,
    };
    Some((start, span(cell.data().row_span())))
}

/// The first column and the number of columns `cell` covers.
pub(crate) fn cell_column_range(cell: &NodeRef) -> Option<(usize, usize)> {
    let length = span(cell.data().column_span());
    if let Some(index) = cell.data().column_index() {
        return Some((index, length));
    }
    let row = ancestor(cell, is_row)?;
    let mut start = 0;
    for other in cells(&row) {
        if other.id() == cell.id() {
            return Some((start, length));
        }
        start += span(other.data().column_span());
    }
    None
}

pub(crate) fn row_count(table: &NodeRef) -> usize {
    table
        .data()
        .row_count()
        .unwrap_or_else(|| rows(table).len())
}

pub(crate) fn column_count(table: &NodeRef) -> usize {
    if let Some(count) = table.data().column_count() {
        return count;
    }
    rows(table)
        .iter()
        .flat_map(cells)
        .filter_map(|cell| cell_column_range(&cell).map(|(start, len)| start + len))
        .max()
        .unwrap_or(0)
}

/// Every cell of `table`, row by row.
pub(crate) fn all_cells<'a>(table: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
    rows(table).iter().flat_map(cells).collect()
}

/// The cell that covers `column` and `row`.
pub(crate) fn cell_at<'a>(table: &NodeRef<'a>, column: usize, row: usize) -> Option<NodeRef<'a>> {
    all_cells(table).into_iter().find(|cell| {
        let covers = |range: Option<(usize, usize)>, at: usize| {
            range.is_some_and(|(start, len)| start <= at && at < start + len)
        };
        covers(cell_row_range(cell), row) && covers(cell_column_range(cell), column)
    })
}

pub(crate) fn headers<'a>(table: &NodeRef<'a>, role: Role) -> Vec<NodeRef<'a>> {
    all_cells(table)
        .into_iter()
        .filter(|cell| cell.role() == role)
        .collect()
}

/// The cells that cover `column`, row by row. A cell that spans several columns is in each.
pub(crate) fn cells_in_column<'a>(table: &NodeRef<'a>, column: usize) -> Vec<NodeRef<'a>> {
    all_cells(table)
        .into_iter()
        .filter(|cell| {
            cell_column_range(cell)
                .is_some_and(|(start, len)| start <= column && column < start + len)
        })
        .collect()
}

/// The first column header that covers `column`.
pub(crate) fn column_header<'a>(table: &NodeRef<'a>, column: usize) -> Option<NodeRef<'a>> {
    cells_in_column(table, column)
        .into_iter()
        .find(|cell| cell.role() == Role::ColumnHeader)
}
