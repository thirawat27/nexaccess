// Copyright 2022 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.
//
// Modified for nexaccess in 2026 (new modules; forked from accesskit_atspi_common 0.21.2). See NOTICE.md.

//! Translates an [AccessKit](accesskit) tree into the terms of AT-SPI, without a bus.
//!
//! An [`Adapter`] holds the tree. For a change of it, it calls an [`AdapterCallback`] with the
//! objects that come and go and the [`Event`]s to send. A [`PlatformNode`] answers what an assistive
//! technology can ask about an object, and a [`PlatformRoot`] about the application.
//!
//! This is the inner part of `nexaccess-unix`, which puts it on D-Bus; a program wants that one.
//! The feature `simplified-api` adds the module `simplified`, which is closer to the API of
//! libatspi, for bindings to other languages.

mod action;
mod adapter;
mod callback;
mod collection;
mod context;
mod derived;
mod editing;
mod error;
mod events;
mod filters;
mod focus;
mod hypertext;
mod ids;
mod multi_selection;
mod node;
mod node_actions;
mod node_attributes;
mod paragraphs;
mod rect;
mod relations;
#[cfg(feature = "simplified-api")]
pub mod simplified;
mod table;
mod text_attributes;
mod text_index;
mod util;

pub use accesskit_consumer::FullNodeId;
pub use atspi_common::{
    CoordType, Granularity, Interface, InterfaceSet, Layer, MatchType, RelationType, Role,
    ScrollType, State, StateSet, TreeTraversalType,
};

pub use action::*;
pub use adapter::{Adapter, next_adapter_id};
pub use callback::AdapterCallback;
pub use collection::MatchRule;
pub use context::{ActionHandlerNoMut, ActionHandlerWrapper, AppContext};
pub use error::*;
pub use events::*;
pub use node::{CacheNode, NodeIdOrRoot, PlatformNode, PlatformRoot};
pub use rect::*;
pub use table::CellExtents;
pub use util::WindowBounds;
