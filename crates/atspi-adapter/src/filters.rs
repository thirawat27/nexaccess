// Copyright 2023 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.
//
// Modified for nexaccess in 2026 (faster filters, each found from that of the parent, plain containers out of sight, hit tests in nodes that clip, rows as items; forked from accesskit_atspi_common 0.21.2). See NOTICE.md.

/// The root is always on the bus, also if it is hidden, because it is a child of the application.
pub(crate) use accesskit_consumer::common_filter_with_root_exception as filter;

use accesskit::{Affine, Live, Point, Rect, Role};
use accesskit_consumer::{FilterResult, FullNodeId, NodeRef, TreeState};

use std::{cell::RefCell, iter::successors, rc::Rc};

use crate::{ids::IdMap, table::is_table};

/// What the children of one node share for [`filter`]: whether the node is hidden or left out
/// with what is in it, where the focus is, and what an ancestor clips them to. [`filter`] walks
/// up through every ancestor for each node, several times over, so a long list in a deep tree
/// took the length times the square of the depth. A scope is found once for a node, and that of
/// each child from it without a walk.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Scope {
    parent: FullNodeId,
    /// The node on the bus that the children are in.
    parent_on_bus: Option<FullNodeId>,
    hidden: bool,
    excludes_subtree: bool,
    focus: Option<FullNodeId>,
    focused_descendant: Option<FullNodeId>,
    clip: Option<Clip>,
    /// Whether any ancestor clips what is in it, also one that is not on the bus.
    in_clipped: bool,
    /// What the children are if they don't say it themselves.
    live: Live,
}

/// The node that clips the children of a [`Scope`].
#[derive(Clone, Copy, PartialEq)]
struct Clip {
    bounds: Rect,
    /// From the coordinates of the children to those of `bounds`.
    transform: Affine,
}

impl Clip {
    fn new(node: &NodeRef<'_>) -> Option<Self> {
        node.clips_children().then(|| node.bounding_box()).flatten().map(|bounds| Self {
            bounds,
            transform: node.transform(),
        })
    }

    /// Whether a child is at least partly inside; `None` if that is too close to say, because
    /// `NodeRef::bounding_box` may round otherwise.
    fn shows(&self, child: &NodeRef<'_>) -> Option<bool> {
        const MARGIN: f64 = 1e-3;
        let Some(bounds) = child.raw_bounds() else {
            return Some(false);
        };
        let bounds = (self.transform * child.direct_transform()).transform_rect_bbox(bounds);
        let width = bounds.x1.min(self.bounds.x1) - bounds.x0.max(self.bounds.x0);
        let height = bounds.y1.min(self.bounds.y1) - bounds.y0.max(self.bounds.y0);
        if width > MARGIN && height > MARGIN {
            Some(true)
        } else if width < -MARGIN || height < -MARGIN {
            Some(false)
        } else {
            None
        }
    }
}

impl Scope {
    /// The scope of the children of the root of a tree, or of a node detached from it, whose
    /// own result is `result`.
    fn top(node: &NodeRef<'_>, result: FilterResult) -> Self {
        let focus = node.tree_state.focus_id();
        let focused_descendant = focus
            .and_then(|id| node.tree_state.node_by_id(id))
            .and_then(|focused| focused.active_descendant())
            .map(|descendant| descendant.id());
        let hidden = node.data().is_hidden();
        let keeps = keeps_itself(base(node, hidden, focus, focused_descendant));
        Self {
            parent: node.id(),
            parent_on_bus: (result == FilterResult::Include).then(|| node.id()),
            hidden,
            excludes_subtree: result == FilterResult::ExcludeSubtree,
            focus,
            focused_descendant,
            clip: if keeps { Clip::new(node) } else { None },
            in_clipped: node.clips_children(),
            live: node.live(),
        }
    }

    /// The scope of the children of `parent`, found from the top of the tree down in one walk.
    pub(crate) fn of(parent: &NodeRef<'_>) -> Self {
        match parent.parent() {
            None => Self::top(parent, filter(parent)),
            Some(grandparent) => Self::of(&grandparent).below(parent),
        }
    }

    /// The scope of the children of `child`, a child of the node of this scope.
    fn below(&self, child: &NodeRef<'_>) -> Self {
        self.child_with(child, self.filter(child))
    }

    /// The same as [`filter`] for a child of the node of this scope, except that what is in a node
    /// that is left out with what is in it is left out also through a plain container, which
    /// [`filter`] takes for one that is not left out. A node that is not a child goes to [`filter`]
    /// itself.
    pub(crate) fn filter(&self, node: &NodeRef<'_>) -> FilterResult {
        if node.parent_id() != Some(self.parent) {
            return filter(node);
        }
        self.filter_child(node)
    }

    /// [`Self::filter`] for what is known to be a child.
    #[inline]
    fn filter_child(&self, node: &NodeRef<'_>) -> FilterResult {
        match self.base(node) {
            Some(FilterResult::Include) => FilterResult::Include,
            _ if self.excludes_subtree => FilterResult::ExcludeSubtree,
            Some(result) => result,
            None => match &self.clip {
                None => FilterResult::Include,
                Some(clip) => self.filter_clipped(node, clip).unwrap_or_else(|| filter(node)),
            },
        }
    }

    /// What is out of sight is left out, unless the node beside it is in sight, so that one can
    /// go on to it. `None` if it is too close to say.
    fn filter_clipped(&self, node: &NodeRef<'_>, clip: &Clip) -> Option<FilterResult> {
        let is_shown = !node.has_bounds()
            || clip.shows(node)?
            || self.is_neighbor_shown(node.following_siblings(), clip)?
            || self.is_neighbor_shown(node.preceding_siblings(), clip)?;
        Some(if is_shown {
            FilterResult::Include
        } else {
            FilterResult::ExcludeSubtree
        })
    }

    /// Whether the first of `siblings` that the filter keeps is in sight. `None` too if that is
    /// not one of them, but in or beside a plain container.
    fn is_neighbor_shown<'a>(
        &self,
        siblings: impl Iterator<Item = NodeRef<'a>>,
        clip: &Clip,
    ) -> Option<bool> {
        for sibling in siblings {
            match self.base(&sibling) {
                None | Some(FilterResult::Include) => return clip.shows(&sibling),
                Some(FilterResult::ExcludeNode) => return None,
                Some(FilterResult::ExcludeSubtree) => {}
            }
        }
        self.is_end_shown()
    }

    /// [`Self::is_neighbor_shown`] beside the first or the last child.
    fn is_end_shown(&self) -> Option<bool> {
        (self.parent_on_bus == Some(self.parent)).then_some(false)
    }

    fn base(&self, child: &NodeRef<'_>) -> Option<FilterResult> {
        let hidden = self.hidden || child.data().is_hidden();
        base(child, hidden, self.focus, self.focused_descendant)
    }

    /// The scope of the children of `child`, a child of the node of this scope that is on the bus.
    /// If it has none, this one will do.
    pub(crate) fn child(self: &Rc<Self>, child: &NodeRef<'_>) -> Rc<Self> {
        if has_children(child) {
            Rc::new(self.child_with(child, FilterResult::Include))
        } else {
            Rc::clone(self)
        }
    }

    /// The scope of the children of `child`, a child of the node of this scope; `result` is what
    /// the filter decides for it.
    fn child_with(&self, child: &NodeRef<'_>, result: FilterResult) -> Self {
        let clip = if keeps_itself(self.base(child)) {
            Clip::new(child)
        } else {
            self.clip.map(|clip| Clip {
                transform: clip.transform * child.direct_transform(),
                ..clip
            })
        };
        Self {
            parent: child.id(),
            parent_on_bus: match result {
                FilterResult::Include => Some(child.id()),
                _ => self.parent_on_bus,
            },
            hidden: self.hidden || child.data().is_hidden(),
            excludes_subtree: result == FilterResult::ExcludeSubtree,
            clip,
            in_clipped: self.in_clipped || child.clips_children(),
            live: child.data().live().unwrap_or(self.live),
            ..*self
        }
    }
}

/// What its ancestors decide about a node.
#[derive(Clone, Copy)]
pub(crate) struct Place<'a> {
    pub(crate) result: FilterResult,
    /// The node on the bus that it is in.
    pub(crate) parent: Option<NodeRef<'a>>,
    /// Whether it is in a node that clips what is in it.
    pub(crate) in_clipped: bool,
    /// What it is if it doesn't say so itself.
    live: Live,
}

impl<'a> Place<'a> {
    /// That of a node on the bus, found by going down from `parent`, the one that it is in.
    pub(crate) fn below(parent: Option<NodeRef<'a>>, scope: &Scope) -> Self {
        Self {
            result: FilterResult::Include,
            parent,
            in_clipped: scope.in_clipped,
            live: scope.live,
        }
    }

    pub(crate) fn of(node: &NodeRef<'a>) -> Self {
        Self::in_scope(node, |parent| Scope::of(parent))
    }

    /// `scope_of` gives the scope of the children of a node.
    fn in_scope(node: &NodeRef<'a>, scope_of: impl FnOnce(&NodeRef<'a>) -> Scope) -> Self {
        let Some(parent) = node.parent() else {
            return Self {
                result: filter(node),
                parent: None,
                in_clipped: false,
                live: Live::Off,
            };
        };
        let scope = scope_of(&parent);
        Self {
            result: scope.filter_child(node),
            parent: match scope.parent_on_bus {
                Some(id) if id == parent.id() => Some(parent),
                other => other.and_then(|id| node.tree_state.node_by_id(id)),
            },
            in_clipped: scope.in_clipped,
            live: scope.live,
        }
    }

    /// The same as `node.live()`, for the node that this is the place of.
    pub(crate) fn live(&self, node: &NodeRef<'_>) -> Live {
        node.data().live().unwrap_or(self.live)
    }
}

/// The scopes in one state of the tree, kept while its changes are gone through: many of the nodes
/// that change together are in the same few.
#[derive(Default)]
pub(crate) struct Scopes(RefCell<IdMap<Scope>>);

impl Scopes {
    /// The same as [`Scope::of`].
    pub(crate) fn of(&self, parent: &NodeRef<'_>) -> Scope {
        if let Some(scope) = self.0.borrow().get(&parent.id()) {
            return *scope;
        }
        let scope = match parent.parent() {
            None => Scope::top(parent, filter(parent)),
            Some(grandparent) => self.of(&grandparent).below(parent),
        };
        self.0.borrow_mut().insert(parent.id(), scope);
        scope
    }

    /// The same as [`Place::of`].
    pub(crate) fn place<'a>(&self, node: &NodeRef<'a>) -> Place<'a> {
        Place::in_scope(node, |parent| self.of(parent))
    }

    /// The same as [`node_filter`].
    pub(crate) fn filter(&self, node: &NodeRef<'_>) -> FilterResult {
        match node.parent() {
            Some(parent) => self.of(&parent).filter(node),
            None => filter(node),
        }
    }

    /// The same as [`filtered_children`].
    pub(crate) fn children<'a>(&self, node: &NodeRef<'a>) -> Vec<NodeRef<'a>> {
        let mut children = Vec::with_capacity(node.child_ids().len());
        if has_children(node) {
            collect_children(node, &self.of(node), &mut children);
        }
        children
    }
}

/// The same as `node.filtered_parent(&filter)`, which works out the filter of each ancestor by
/// walking up through all of theirs; this goes down from the top once.
pub(crate) fn filtered_parent<'a>(node: &NodeRef<'a>) -> Option<NodeRef<'a>> {
    let scope = Scope::of(&node.parent()?);
    node.tree_state.node_by_id(scope.parent_on_bus?)
}

/// The node with the focus, with its place and the scope of what is in it, if it is on the bus
/// although what it is in is left out: hidden, or out of sight. A walk down from the root does not
/// come to it.
pub(crate) fn focus_apart(state: &TreeState) -> Option<(NodeRef<'_>, Place<'_>, Rc<Scope>)> {
    let node = state.focus()?;
    let place = Place::of(&node);
    let is_apart =
        place.result == FilterResult::Include && Scope::of(&node.parent()?).excludes_subtree;
    is_apart.then(|| (node, place, Rc::new(Scope::of(&node))))
}

/// The same as [`filter`], going down from the top once instead of walking up through the
/// ancestors over and over.
pub(crate) fn node_filter(node: &NodeRef<'_>) -> FilterResult {
    match node.parent() {
        Some(parent) => Scope::of(&parent).filter(node),
        None => filter(node),
    }
}

/// The same as `node.supports_action(action, &filter)`.
pub(crate) fn supports_action(node: &NodeRef<'_>, action: accesskit::Action) -> bool {
    node.data().supports_action(action)
        || filtered_parent(node).is_some_and(|parent| parent.data().child_supports_action(action))
}

/// Whether a node is one of several things to choose from. The rows of a table are too, which
/// `is_item_like` leaves out (AccessKit #932).
pub(crate) fn is_item(node: &NodeRef<'_>) -> bool {
    node.is_item_like() || node.role() == Role::Row
}

/// The same as `node.items(filter)`, with the rows if `node` is a table.
pub(crate) fn items<'a>(node: &NodeRef<'a>) -> impl Iterator<Item = NodeRef<'a>> + use<'a> {
    let has_rows = is_table(node);
    let is_item = move |child: &NodeRef<'a>| {
        child.is_item_like() || (has_rows && child.role() == Role::Row)
    };
    nearest(node, Rc::new(Scope::of(node)), false, is_item).map(|(item, _)| item)
}

/// The container that `node` can be selected in, if it is an item of one.
pub(crate) fn selection_container<'a>(node: &NodeRef<'a>) -> Option<NodeRef<'a>> {
    // The filter comes last, because it takes the longest.
    let mut ancestors = successors(node.parent(), NodeRef::parent);
    if node.is_item_like() {
        ancestors.find(|parent| {
            parent.is_container_with_selectable_children()
                && filter(parent) == FilterResult::Include
        })
    } else if node.role() == Role::Row {
        // A plain table can be inside of another container, but its rows are not items of that.
        ancestors
            .find(|parent| is_table(parent) && filter(parent) == FilterResult::Include)
            .filter(NodeRef::is_container_with_selectable_children)
    } else {
        None
    }
}

/// The same as `node.size_of_set_from_container(&filter)`.
pub(crate) fn size_of_set_from_container(node: &NodeRef<'_>) -> Option<usize> {
    successors(node.parent(), NodeRef::parent)
        .find(|parent| parent.size_of_set().is_some() && filter(parent) == FilterResult::Include)?
        .size_of_set()
}

/// The same as `node.node_at_point(point, &filter)`, except that a node that clips its children
/// has none of them outside of its bounds (AccessKit #848).
pub(crate) fn node_at_point<'a>(node: &NodeRef<'a>, point: Point) -> Option<NodeRef<'a>> {
    let bounds = node.raw_bounds();
    let is_inside = bounds.is_some_and(|bounds| bounds.contains(point));
    let mut found = None;
    if bounds.is_none() || is_inside || !node.clips_children() {
        found = node.children().rev().find_map(|child| {
            let point = match child.data().transform() {
                Some(transform) => transform.inverse() * point,
                None => point,
            };
            node_at_point(&child, point)
        });
    }
    if found.is_none() && !is_inside {
        return None;
    }
    // Only now, because it goes up through all ancestors, and most nodes are somewhere else.
    match filter(node) {
        FilterResult::Include => found.or(Some(*node)),
        FilterResult::ExcludeNode => found,
        FilterResult::ExcludeSubtree => None,
    }
}

/// Whether the filter keeps a node, apart from what its ancestors decide.
fn keeps_itself(base: Option<FilterResult>) -> bool {
    base.is_none_or(|result| result == FilterResult::Include)
}

/// [`Scope::filter`] for the children of `parent`.
#[cfg(test)]
pub(crate) fn children_filter<'a>(
    parent: &NodeRef<'a>,
) -> impl Fn(&NodeRef) -> FilterResult + use<'a> {
    let scope = Scope::of(parent);
    move |node: &NodeRef| scope.filter(node)
}

/// What the filter of accesskit_consumer decides from the node alone, given whether it is hidden.
fn base(
    node: &NodeRef,
    hidden: bool,
    focus: Option<FullNodeId>,
    focused_descendant: Option<FullNodeId>,
) -> Option<FilterResult> {
    let id = node.id();
    let is_focused = if focus == Some(id) {
        focused_descendant.is_none()
    } else {
        focus.is_some() && focused_descendant == Some(id)
    };
    if is_focused {
        return Some(FilterResult::Include);
    }
    if hidden {
        return Some(FilterResult::ExcludeSubtree);
    }
    if node.is_graft() {
        return Some(FilterResult::ExcludeNode);
    }
    let role = node.role();
    if role == Role::GenericContainer || role == Role::TextRun {
        return Some(FilterResult::ExcludeNode);
    }
    None
}

/// [`Scope::filter`] for the siblings of `node`, or [`filter`] if it has no parent.
pub(crate) fn siblings_filter<'a>(node: &NodeRef<'a>) -> impl Fn(&NodeRef) -> FilterResult + use<'a> {
    let scope = node.parent().map(|parent| Scope::of(&parent));
    move |sibling: &NodeRef| scope.map_or_else(|| filter(sibling), |scope| scope.filter(sibling))
}

/// The children that `node.filtered_children(filter)` gives, in the same order, each with the
/// scope it is in: [`Scope::child`] of that is the scope of its own children. They are found by
/// walking the children directly, not through that iterator, which looks for the last child first
/// and for each sibling in its parent. The scope is shared, as it is long to copy for each child.
pub(crate) fn scoped_children<'a>(
    node: &NodeRef<'a>,
    scope: Rc<Scope>,
    backward: bool,
) -> impl Iterator<Item = (NodeRef<'a>, Rc<Scope>)> + use<'a> {
    nearest(node, scope, backward, |_| true)
}

/// The same as `node.child_ids().len() != 0`.
pub(crate) fn has_children(node: &NodeRef<'_>) -> bool {
    !node.data().children().is_empty() || node.is_graft()
}

/// Append what [`scoped_children`] gives, without a scope for each.
fn collect_children<'a>(node: &NodeRef<'a>, scope: &Scope, found: &mut Vec<NodeRef<'a>>) {
    if scope.clip.is_some() {
        found.extend(scoped_children(node, Rc::new(*scope), false).map(|(child, _)| child));
        return;
    }
    for child in node.children() {
        match scope.filter_child(&child) {
            FilterResult::Include => found.push(child),
            FilterResult::ExcludeNode if has_children(&child) => {
                let scope = scope.child_with(&child, FilterResult::ExcludeNode);
                collect_children(&child, &scope, found);
            }
            _ => {}
        }
    }
}

/// The nodes on the bus in `node` that are `wanted`, but not those inside of another one, like
/// [`scoped_children`].
fn nearest<'a, F: Fn(&NodeRef<'a>) -> bool>(
    node: &NodeRef<'a>,
    scope: Rc<Scope>,
    backward: bool,
    wanted: F,
) -> impl Iterator<Item = (NodeRef<'a>, Rc<Scope>)> + use<'a, F> {
    let walk = move |node: &NodeRef<'a>, scope| {
        let mut children = node.children();
        let next = move || if backward { children.next_back() } else { children.next() };
        Walk::new(next, scope, backward)
    };
    let mut children = has_children(node).then(|| walk(node, scope));
    // Those of the nodes around, for which there is no need to get memory if there are none.
    let mut outer = Vec::new();
    std::iter::from_fn(move || {
        while let Some(current) = &mut children {
            let Some((child, result)) = current.next() else {
                children = outer.pop();
                continue;
            };
            match result {
                FilterResult::Include if wanted(&child) => {
                    return Some((child, Rc::clone(&current.scope)));
                }
                FilterResult::ExcludeSubtree => {}
                _ if !has_children(&child) => {}
                result => {
                    let inner = Rc::new(current.scope.child_with(&child, result));
                    outer.extend(children.replace(walk(&child, inner)));
                }
            }
        }
        None
    })
}

/// The children of a node from the first or from the last, each with what the filter decides for
/// it. If they are clipped, that depends on the children beside it as well, so what is known of
/// those is kept: finding it again for each child took most of the time of scrolling a list.
struct Walk<'a, F> {
    next: F,
    scope: Rc<Scope>,
    is_clipped: bool,
    backward: bool,
    /// The child after the last one, if that had to be looked at.
    ahead: Option<Seen<'a>>,
    /// The sight of the nearest child before, other than those that are left out anyway.
    before: Option<Sight>,
}

struct Seen<'a> {
    node: NodeRef<'a>,
    base: Option<FilterResult>,
    /// `None` if it is left out anyway.
    sight: Option<Sight>,
}

/// Where a clipped child is.
#[derive(Clone, Copy, PartialEq)]
enum Sight {
    In,
    Out,
    /// Too close to say, or there are other nodes in its place.
    Unclear,
}

impl From<Option<bool>> for Sight {
    fn from(is_shown: Option<bool>) -> Self {
        match is_shown {
            Some(true) => Self::In,
            Some(false) => Self::Out,
            None => Self::Unclear,
        }
    }
}

impl<'a, F: FnMut() -> Option<NodeRef<'a>>> Walk<'a, F> {
    fn new(next: F, scope: Rc<Scope>, backward: bool) -> Self {
        Self {
            next,
            is_clipped: scope.clip.is_some() && !scope.excludes_subtree,
            scope,
            backward,
            ahead: None,
            before: None,
        }
    }

    #[inline]
    fn next(&mut self) -> Option<(NodeRef<'a>, FilterResult)> {
        if self.is_clipped {
            return self.next_clipped();
        }
        let child = (self.next)()?;
        Some((child, self.scope.filter_child(&child)))
    }

    #[inline(never)]
    fn next_clipped(&mut self) -> Option<(NodeRef<'a>, FilterResult)> {
        let scope = Rc::clone(&self.scope);
        let clip = scope.clip.as_ref()?;
        let child = match self.ahead.take() {
            Some(child) => child,
            None => self.look_at_next(clip)?,
        };
        let result = match (child.base, child.sight) {
            (Some(result), _) => result,
            (None, Some(Sight::Out)) if child.node.has_bounds() => {
                // One that is out of sight is there if the one beside it is in sight.
                let beside = [self.sight_ahead(clip), self.before.unwrap_or(self.sight_of_end())];
                if beside.contains(&Sight::In) {
                    FilterResult::Include
                } else if beside.contains(&Sight::Unclear) {
                    filter(&child.node)
                } else {
                    FilterResult::ExcludeSubtree
                }
            }
            (None, Some(Sight::Unclear)) => filter(&child.node),
            (None, _) => FilterResult::Include,
        };
        self.before = child.sight.or(self.before);
        Some((child.node, result))
    }

    fn look_at_next(&mut self, clip: &Clip) -> Option<Seen<'a>> {
        let node = (self.next)()?;
        let base = self.scope.base(&node);
        let sight = match base {
            None | Some(FilterResult::Include) => Some(clip.shows(&node).into()),
            Some(FilterResult::ExcludeNode) => Some(Sight::Unclear),
            Some(FilterResult::ExcludeSubtree) => None,
        };
        Some(Seen { node, base, sight })
    }

    fn sight_ahead(&mut self, clip: &Clip) -> Sight {
        if self.ahead.is_none() {
            self.ahead = self.look_at_next(clip);
        }
        match &self.ahead {
            None => self.sight_of_end(),
            Some(Seen { sight: Some(sight), .. }) => *sight,
            Some(Seen { node, .. }) if self.backward => {
                self.scope.is_neighbor_shown(node.preceding_siblings(), clip).into()
            }
            Some(Seen { node, .. }) => {
                self.scope.is_neighbor_shown(node.following_siblings(), clip).into()
            }
        }
    }

    /// That of what is beside the first or the last child, which is only in this node if this is
    /// on the bus.
    fn sight_of_end(&self) -> Sight {
        self.scope.is_end_shown().into()
    }
}

/// The same nodes, in the same order, as `node.filtered_children(filter)`.
#[cfg(test)]
pub(crate) fn filtered_children<'a>(node: &NodeRef<'a>) -> impl Iterator<Item = NodeRef<'a>> + use<'a> {
    scoped_children(node, Rc::new(Scope::of(node)), false).map(|(child, _)| child)
}

/// [`filtered_children`] from the last to the first.
#[cfg(test)]
pub(crate) fn filtered_children_backward<'a>(
    node: &NodeRef<'a>,
) -> impl Iterator<Item = NodeRef<'a>> + use<'a> {
    scoped_children(node, Rc::new(Scope::of(node)), true).map(|(child, _)| child)
}

#[cfg(test)]
mod tests {
    use super::{
        Scope, children_filter, filter, filtered_children, filtered_children_backward,
        scoped_children, siblings_filter,
    };
    use accesskit::{Action, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::{FilterResult, NodeRef, Tree};
    use std::rc::Rc;

    fn node(role: Role, children: &[u64]) -> Node {
        let mut node = Node::new(role);
        node.set_children(children.iter().copied().map(NodeId).collect::<Vec<_>>());
        node
    }

    /// Hidden nodes, containers in containers, a clipping list with items out of sight, and
    /// the focus on lists with an active descendant, one of them hidden, and on a container in a
    /// hidden group.
    fn tree(focus: u64, root_clips: bool) -> Tree {
        let mut hidden = node(Role::Group, &[21, 22]);
        hidden.set_hidden();
        let mut hidden_leaf = Node::new(Role::Button);
        hidden_leaf.set_hidden();
        let mut clipping = node(Role::List, &[31, 32, 33, 34]);
        clipping.set_clips_children();
        clipping.set_bounds(Rect::new(0.0, 0.0, 100.0, 100.0));
        let item = |y: f64| {
            let mut item = Node::new(Role::ListItem);
            item.set_bounds(Rect::new(0.0, y, 100.0, y + 50.0));
            item
        };
        let mut hidden_owner = node(Role::ListBox, &[71, 72]);
        hidden_owner.set_hidden();
        hidden_owner.set_active_descendant(NodeId(71));
        let mut listbox = node(Role::ListBox, &[41, 42, 43, 44]);
        listbox.set_active_descendant(NodeId(42));
        // Its options can be clicked, also the one in a plain container.
        listbox.add_child_action(Action::Click);
        let nodes = vec![
            (NodeId(0), {
                let mut root = node(Role::Window, &[1, 2, 3, 4, 5, 6, 7]);
                if root_clips {
                    root.set_clips_children();
                    root.set_bounds(Rect::new(0.0, 0.0, 1000.0, 1000.0));
                }
                root
            }),
            (NodeId(1), node(Role::GenericContainer, &[11, 12, 13])),
            (NodeId(11), Node::new(Role::Button)),
            (NodeId(12), node(Role::GenericContainer, &[121, 122])),
            (NodeId(121), Node::new(Role::Label)),
            (NodeId(122), node(Role::TextRun, &[])),
            (NodeId(13), hidden_leaf),
            (NodeId(2), hidden),
            (NodeId(21), Node::new(Role::Button)),
            (NodeId(22), node(Role::GenericContainer, &[221])),
            (NodeId(221), Node::new(Role::Button)),
            (NodeId(3), clipping),
            (NodeId(31), item(0.0)),
            (NodeId(32), item(200.0)),
            (NodeId(33), {
                let mut item = item(300.0);
                item.set_children(vec![NodeId(331), NodeId(332)]);
                item
            }),
            (NodeId(331), Node::new(Role::Button)),
            (NodeId(332), node(Role::GenericContainer, &[333])),
            (NodeId(333), Node::new(Role::Button)),
            (NodeId(34), node(Role::GenericContainer, &[341])),
            (NodeId(341), item(400.0)),
            (NodeId(4), listbox),
            (NodeId(41), {
                let mut option = Node::new(Role::ListBoxOption);
                option.add_action(Action::Focus);
                option
            }),
            (NodeId(42), Node::new(Role::ListBoxOption)),
            (NodeId(43), Node::new(Role::ListBoxOption)),
            (NodeId(44), node(Role::GenericContainer, &[441])),
            (NodeId(441), Node::new(Role::ListBoxOption)),
            // Out of sight when the root clips.
            (NodeId(5), {
                let mut button = Node::new(Role::Button);
                button.set_bounds(Rect::new(2000.0, 0.0, 2100.0, 50.0));
                button
            }),
            (NodeId(6), node(Role::Group, &[])),
            (NodeId(7), hidden_owner),
            (NodeId(71), Node::new(Role::ListBoxOption)),
            (NodeId(72), Node::new(Role::ListBoxOption)),
        ];
        Tree::new(
            TreeUpdate {
                nodes,
                tree: Some(TreeInfo::new(NodeId(0))),
                tree_id: TreeId::ROOT,
                focus: NodeId(focus),
            },
            true,
        )
    }

    fn all<'a>(node: NodeRef<'a>, out: &mut Vec<NodeRef<'a>>) {
        out.push(node);
        for child in node.children() {
            all(child, out);
        }
    }

    /// accesskit_consumer's filter, for a node that may be in a plain container that is in a node
    /// that is left out with what is in it.
    fn reachable_filter(node: &NodeRef<'_>) -> FilterResult {
        let result = filter(node);
        let is_left_out = !node.is_focused()
            && node
                .parent()
                .is_some_and(|parent| reachable_filter(&parent) == FilterResult::ExcludeSubtree);
        if is_left_out { FilterResult::ExcludeSubtree } else { result }
    }

    /// Everything below `node` that is on the bus, found with accesskit_consumer's filter.
    fn expected_descendants(node: NodeRef<'_>, backward: bool, out: &mut Vec<u128>) {
        let children: Vec<_> = if backward {
            node.filtered_children(reachable_filter).rev().collect()
        } else {
            node.filtered_children(reachable_filter).collect()
        };
        for child in children {
            out.push(child.id().into());
            expected_descendants(child, backward, out);
        }
    }

    /// The same, with each scope found from that of the parent.
    fn descendants(node: NodeRef<'_>, scope: Rc<Scope>, backward: bool, out: &mut Vec<u128>) {
        for (child, scope) in scoped_children(&node, scope, backward) {
            out.push(child.id().into());
            descendants(child, scope.child(&child), backward, out);
        }
    }

    #[test]
    fn same_as_the_filter_of_accesskit_consumer() {
        for (focus, root_clips) in [0, 5, 4, 42, 13, 21, 22, 32, 121, 7, 71]
            .into_iter()
            .flat_map(|focus| [(focus, false), (focus, true)])
        {
            let tree = tree(focus, root_clips);
            let mut nodes = Vec::new();
            all(tree.state().root(), &mut nodes);
            for node in &nodes {
                for backward in [false, true] {
                    let (mut expected, mut actual) = (Vec::new(), Vec::new());
                    expected_descendants(*node, backward, &mut expected);
                    descendants(*node, Rc::new(Scope::of(node)), backward, &mut actual);
                    assert_eq!(actual, expected, "below {:?}, focus {focus}", node.id());
                }
                assert_eq!(super::node_filter(node), reachable_filter(node), "{:?}, focus {focus}", node.id());
                for action in [Action::Click, Action::Focus, Action::Expand, Action::ScrollDown] {
                    assert_eq!(
                        super::supports_action(node, action),
                        node.supports_action(action, &reachable_filter),
                        "{action:?} of {:?}, focus {focus}",
                        node.id()
                    );
                }
                assert_eq!(
                    super::filtered_parent(node).map(|n| n.id()),
                    node.filtered_parent(&reachable_filter).map(|n| n.id()),
                    "parent of {:?}, focus {focus}",
                    node.id()
                );
                let shared = children_filter(node);
                for child in node.children() {
                    assert_eq!(shared(&child), reachable_filter(&child), "child {:?}, focus {focus}", child.id());
                }
                let expected: Vec<_> = node.filtered_children(reachable_filter).map(|n| n.id()).collect();
                let actual: Vec<_> = filtered_children(node).map(|n| n.id()).collect();
                assert_eq!(actual, expected, "children of {:?}, focus {focus}", node.id());
                let expected: Vec<_> =
                    node.filtered_children(reachable_filter).rev().map(|n| n.id()).collect();
                let actual: Vec<_> = filtered_children_backward(node).map(|n| n.id()).collect();
                assert_eq!(actual, expected, "children of {:?} backward, focus {focus}", node.id());
                let expected = node.preceding_filtered_siblings(reachable_filter).count();
                let actual = node.preceding_filtered_siblings(siblings_filter(node)).count();
                assert_eq!(actual, expected, "index of {:?}, focus {focus}", node.id());
            }
        }
    }

    /// Clipped children in every order: in sight, out of it, hidden, focused, without bounds, just
    /// touching the edge, moved, and in containers that are not on the bus.
    #[test]
    fn clipped_children_are_those_of_accesskit_consumer() {
        let mut seed = 7u64;
        let mut random = |end: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % end
        };
        for case in 0..2000 {
            let mut nodes = Vec::new();
            let mut children = Vec::new();
            for id in 10..11 + random(9) {
                let mut child = match random(8) {
                    0 => node(Role::GenericContainer, &[id + 100]),
                    1 => node(Role::ListItem, &[id + 100]),
                    _ => Node::new(Role::ListItem),
                };
                if !child.children().is_empty() {
                    let mut inner = Node::new(Role::Button);
                    let y = random(12) as f64 * 10.0;
                    inner.set_bounds(Rect::new(0.0, y, 10.0, y + 10.0));
                    nodes.push((NodeId(id + 100), inner));
                }
                match random(8) {
                    0 => {}
                    1 => {
                        child.set_bounds(Rect::new(0.0, 0.0, 10.0, 10.0));
                        let y = random(12) as f64 * 10.0;
                        child.set_transform(accesskit::Affine::translate((0.0, y)));
                    }
                    _ => {
                        let y = random(24) as f64 * 5.0;
                        child.set_bounds(Rect::new(0.0, y, 10.0, y + 10.0));
                    }
                }
                if random(5) == 0 {
                    child.set_hidden();
                }
                nodes.push((NodeId(id), child));
                children.push(id);
            }
            let focus = if random(4) == 0 { children[0] } else { 0 };
            let mut list = node(Role::List, &children);
            list.set_clips_children();
            list.set_bounds(Rect::new(0.0, 40.0, 10.0, 70.0));
            nodes.push((NodeId(1), list));
            nodes.push((NodeId(0), node(Role::Window, &[1])));
            let update = TreeUpdate {
                nodes,
                tree: Some(TreeInfo::new(NodeId(0))),
                tree_id: TreeId::ROOT,
                focus: NodeId(focus),
            };
            let tree = Tree::new(update, true);
            let list = tree.state().root().children().next().unwrap();
            let ids = |nodes: Vec<NodeRef<'_>>| nodes.iter().map(NodeRef::id).collect::<Vec<_>>();
            assert_eq!(
                ids(filtered_children(&list).collect()),
                ids(list.filtered_children(filter).collect()),
                "tree {case}"
            );
            assert_eq!(
                ids(filtered_children_backward(&list).collect()),
                ids(list.filtered_children(filter).rev().collect()),
                "tree {case}, backward"
            );
        }
    }
}
