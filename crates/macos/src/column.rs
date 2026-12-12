// Copyright 2026 The nexaccess-macos contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! The columns of a table, for `accessibilityColumns`.
//!
//! AccessKit has rows but no column nodes, so each column is a platform object of its own, made
//! here, as Chromium makes them: it has the cells that cover its column as children, its column
//! header as header, and the frame around its cells. The objects are kept in the context, one per
//! table and column, so that VoiceOver gets the same object every time it asks.

use accesskit::Rect;
use accesskit_consumer::{FullNodeId, NodeRef};
use objc2::{
    ClassType, DeclaredClass, declare_class, msg_send_id, mutability::InteriorMutable, rc::Id,
    runtime::AnyObject, runtime::Sel, sel,
};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSCopying, NSInteger, NSObject, NSRect};
use std::rc::{Rc, Weak};

use crate::{context::Context, node::PlatformNode, table, util::to_ns_rect};

pub(crate) struct PlatformColumnIvars {
    context: Weak<Context>,
    table: FullNodeId,
    index: usize,
}

declare_class!(
    #[derive(Debug)]
    pub(crate) struct PlatformColumn;

    unsafe impl ClassType for PlatformColumn {
        #[inherits(NSObject)]
        type Super = NSAccessibilityElement;
        type Mutability = InteriorMutable;
        const NAME: &'static str = "NexaccessColumn";
    }

    impl DeclaredClass for PlatformColumn {
        type Ivars = PlatformColumnIvars;
    }

    unsafe impl PlatformColumn {
        #[method_id(accessibilityRole)]
        fn role(&self) -> Id<NSAccessibilityRole> {
            unsafe { NSAccessibilityColumnRole }.copy()
        }

        #[method(isAccessibilityElement)]
        fn is_accessibility_element(&self) -> bool {
            self.resolve(|_, _| ()).is_some()
        }

        #[method(accessibilityIndex)]
        fn index(&self) -> NSInteger {
            self.ivars().index as NSInteger
        }

        #[method_id(accessibilityParent)]
        fn parent(&self) -> Option<Id<AnyObject>> {
            self.resolve(|table, context| {
                Id::into_super(Id::into_super(Id::into_super(
                    context.get_or_create_platform_node(table.id()),
                )))
            })
        }

        #[method_id(accessibilityChildren)]
        fn children(&self) -> Option<Id<NSArray<PlatformNode>>> {
            self.resolve(|table, context| {
                context.platform_nodes(table::cells_in_column(table, self.ivars().index))
            })
        }

        #[method_id(accessibilityHeader)]
        fn header(&self) -> Option<Id<AnyObject>> {
            self.resolve(|table, context| {
                table::column_header(table, self.ivars().index).map(|header| {
                    Id::into_super(Id::into_super(Id::into_super(
                        context.get_or_create_platform_node(header.id()),
                    )))
                })
            })
            .flatten()
        }

        #[method(accessibilityFrame)]
        fn frame(&self) -> NSRect {
            self.resolve(|table, context| {
                let view = context.view.load()?;
                // Without a window there is no screen to place the column on.
                view.window()?;
                let cells = table::cells_in_column(table, self.ivars().index);
                let union = |cells: &mut dyn Iterator<Item = &NodeRef>| {
                    cells
                        .filter_map(|cell| cell.bounding_box())
                        .reduce(|union: Rect, rect| union.union(rect))
                };
                // Cells that span other columns too would widen the column to theirs.
                let bounds = union(&mut cells.iter().filter(|cell| {
                    table::cell_column_range(cell).is_some_and(|(_, len)| len == 1)
                }))
                .or_else(|| union(&mut cells.iter()))?;
                Some(to_ns_rect(&view, bounds))
            })
            .flatten()
            .unwrap_or(NSRect::ZERO)
        }

        #[method_id(accessibilityWindow)]
        fn window(&self) -> Option<Id<AnyObject>> {
            self.table_platform_node()
                .and_then(|table| unsafe { msg_send_id![&*table, accessibilityWindow] })
        }

        #[method_id(accessibilityTopLevelUIElement)]
        fn top_level(&self) -> Option<Id<AnyObject>> {
            self.table_platform_node()
                .and_then(|table| unsafe { msg_send_id![&*table, accessibilityTopLevelUIElement] })
        }

        #[method(isAccessibilitySelectorAllowed:)]
        fn is_selector_allowed(&self, selector: Sel) -> bool {
            selector == sel!(accessibilityRole)
                || selector == sel!(accessibilityRoleDescription)
                || selector == sel!(isAccessibilityElement)
                || selector == sel!(accessibilityIndex)
                || selector == sel!(accessibilityParent)
                || selector == sel!(accessibilityChildren)
                || selector == sel!(accessibilityHeader)
                || selector == sel!(accessibilityFrame)
                || selector == sel!(accessibilityWindow)
                || selector == sel!(accessibilityTopLevelUIElement)
                || selector == sel!(isAccessibilitySelectorAllowed:)
        }
    }
);

impl PlatformColumn {
    fn new(context: Weak<Context>, table: FullNodeId, index: usize) -> Id<Self> {
        let this = Self::alloc().set_ivars(PlatformColumnIvars {
            context,
            table,
            index,
        });
        unsafe { msg_send_id![super(this), init] }
    }

    /// Runs `f` with the table, if it is still a table and still has this column.
    fn resolve<T>(&self, f: impl FnOnce(&NodeRef, &Rc<Context>) -> T) -> Option<T> {
        let context = self.ivars().context.upgrade()?;
        let tree = context.tree.borrow();
        let state = tree.state();
        let table = state.node_by_id(self.ivars().table)?;
        if !table::is_table(table.role()) || self.ivars().index >= table::column_count(&table) {
            return None;
        }
        Some(f(&table, &context))
    }

    fn table_platform_node(&self) -> Option<Id<PlatformNode>> {
        self.resolve(|table, context| context.get_or_create_platform_node(table.id()))
    }
}

/// The columns of `table`, made where needed. Columns the table no longer has are dropped.
pub(crate) fn columns(context: &Rc<Context>, table: &NodeRef) -> Id<NSArray<PlatformColumn>> {
    let count = table::column_count(table);
    let table_id = table.id();
    let mut cache = context.columns.borrow_mut();
    cache.retain(|(id, index), _| *id != table_id || *index < count);
    let columns = (0..count)
        .map(|index| {
            cache
                .entry((table_id, index))
                .or_insert_with(|| PlatformColumn::new(Rc::downgrade(context), table_id, index))
                .clone()
        })
        .collect();
    NSArray::from_vec(columns)
}
