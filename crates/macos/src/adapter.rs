// Copyright 2022 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Modified for nexaccess-macos: no hit test without a window, a notification when
// the first tree replaces the placeholder, a focus also in a window that isn't the
// active one, and an event for the end of a scroll gesture. See NOTICE.md.

use crate::{
    context::{ActionHandlerNoMut, ActionHandlerWrapper, Context},
    event::{EventGenerator, QueuedEvent, QueuedEvents, focus_event},
    filters::{filter, node_at_point},
    focus::with_known_focus,
    node::{can_be_focused, focus_in_view},
    util::*,
};
use accesskit::{
    ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Role, TreeId, TreeInfo,
    TreeUpdate,
};
use accesskit_consumer::{FilterResult, FullNodeId, Tree, TreeState};
use objc2::rc::{Retained, Weak};
use objc2_app_kit::NSView;
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSPoint};
use std::fmt::{Debug, Formatter};
use std::{ffi::c_void, ptr::null_mut, rc::Rc};

const PLACEHOLDER_ROOT_ID: NodeId = NodeId(0);

/// The element that has the focus in the active window.
fn settled_focus(state: &TreeState) -> Option<FullNodeId> {
    let focus = state.focus()?;
    can_be_focused(&focus).then(|| focus.id())
}

enum State {
    Inactive {
        view: Weak<NSView>,
        is_view_focused: bool,
        action_handler: Rc<dyn ActionHandlerNoMut>,
        mtm: MainThreadMarker,
    },
    Placeholder {
        placeholder_context: Rc<Context>,
        is_view_focused: bool,
        action_handler: Rc<dyn ActionHandlerNoMut>,
    },
    Active(Rc<Context>),
}

impl Debug for State {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            State::Inactive {
                view,
                is_view_focused,
                action_handler: _,
                mtm,
            } => f
                .debug_struct("Inactive")
                .field("view", view)
                .field("is_view_focused", is_view_focused)
                .field("mtm", mtm)
                .finish(),
            State::Placeholder {
                placeholder_context,
                is_view_focused,
                action_handler: _,
            } => f
                .debug_struct("Placeholder")
                .field("placeholder_context", placeholder_context)
                .field("is_view_focused", is_view_focused)
                .finish(),
            State::Active(context) => f.debug_struct("Active").field("context", context).finish(),
        }
    }
}

struct PlaceholderActionHandler;

impl ActionHandler for PlaceholderActionHandler {
    fn do_action(&mut self, _request: ActionRequest) {}
}

/// Shows the AccessKit tree of one view to assistive technologies, for a view whose class is your
/// own. Otherwise use [`SubclassingAdapter`](crate::SubclassingAdapter).
#[derive(Debug)]
pub struct Adapter {
    state: State,
}

impl Adapter {
    /// Create a new macOS adapter. This function must be called on
    /// the main thread.
    ///
    /// The action handler will always be called on the main thread.
    ///
    /// # Safety
    ///
    /// `view` must be a valid, unreleased pointer to an `NSView`.
    pub unsafe fn new(
        view: *mut c_void,
        is_view_focused: bool,
        action_handler: impl 'static + ActionHandler,
    ) -> Self {
        let view = unsafe { Retained::retain(view as *mut NSView) }.unwrap();
        let view = Weak::from_retained(&view);
        let mtm = MainThreadMarker::new().unwrap();
        let state = State::Inactive {
            view,
            is_view_focused,
            action_handler: Rc::new(ActionHandlerWrapper::new(action_handler)),
            mtm,
        };
        Self { state }
    }

    /// If and only if the tree has been initialized, call the provided function
    /// and apply the resulting update. Note: If the caller's implementation of
    /// [`ActivationHandler::request_initial_tree`] initially returned `None`,
    /// the [`TreeUpdate`] returned by the provided function must contain
    /// a full tree.
    ///
    /// If a [`QueuedEvents`] instance is returned, the caller must call
    /// [`QueuedEvents::raise`] on it.
    pub fn update_if_active(
        &mut self,
        update_factory: impl FnOnce() -> TreeUpdate,
    ) -> Option<QueuedEvents> {
        match &self.state {
            State::Inactive { .. } => None,
            State::Placeholder {
                placeholder_context,
                is_view_focused,
                action_handler,
            } => {
                let tree = Tree::new(with_known_focus(update_factory(), None), *is_view_focused);
                let context = Context::new(
                    placeholder_context.view.clone(),
                    tree,
                    Rc::clone(action_handler),
                    placeholder_context.mtm,
                );
                let mut events = vec![QueuedEvent::LayoutChanged];
                if let Some(node) = context.tree.borrow().state().focus() {
                    events.push(focus_event(node.id()));
                }
                let result = QueuedEvents::new(Rc::clone(&context), events);
                self.state = State::Active(context);
                Some(result)
            }
            State::Active(context) => {
                let mut event_generator = EventGenerator::default();
                let mut tree = context.tree.borrow_mut();
                let update = with_known_focus(update_factory(), Some(tree.state()));
                tree.update_and_process_changes(update, &mut event_generator);
                Some(QueuedEvents::new(
                    context.clone(),
                    event_generator.into_events(),
                ))
            }
        }
    }

    /// Update the tree state based on whether the window is focused.
    ///
    /// If a [`QueuedEvents`] instance is returned, the caller must call
    /// [`QueuedEvents::raise`] on it.
    pub fn update_view_focus_state(&mut self, is_focused: bool) -> Option<QueuedEvents> {
        match &mut self.state {
            State::Inactive {
                is_view_focused, ..
            } => {
                *is_view_focused = is_focused;
                None
            }
            State::Placeholder {
                is_view_focused, ..
            } => {
                *is_view_focused = is_focused;
                None
            }
            State::Active(context) => {
                let mut event_generator = EventGenerator::default();
                let mut tree = context.tree.borrow_mut();
                tree.update_host_focus_state_and_process_changes(is_focused, &mut event_generator);
                Some(QueuedEvents::new(
                    context.clone(),
                    event_generator.into_events(),
                ))
            }
        }
    }

    /// Return an event that tells again that the focused element has the focus, if there is one,
    /// which makes VoiceOver move its cursor to where the element is now. Call this once at the
    /// end of a scroll gesture, not for every frame.
    ///
    /// If a [`QueuedEvents`] instance is returned, the caller must call
    /// [`QueuedEvents::raise`] on it.
    pub fn scroll_settled_event(&self) -> Option<QueuedEvents> {
        let State::Active(context) = &self.state else {
            return None;
        };
        let focus = settled_focus(context.tree.borrow().state())?;
        Some(QueuedEvents::new(
            Rc::clone(context),
            vec![focus_event(focus)],
        ))
    }

    fn get_or_init_context<H: ActivationHandler + ?Sized>(
        &mut self,
        activation_handler: &mut H,
    ) -> Rc<Context> {
        match &self.state {
            State::Inactive {
                view,
                is_view_focused,
                action_handler,
                mtm,
            } => match activation_handler.request_initial_tree() {
                Some(initial_state) => {
                    let tree = Tree::new(with_known_focus(initial_state, None), *is_view_focused);
                    let context = Context::new(view.clone(), tree, Rc::clone(action_handler), *mtm);
                    let result = Rc::clone(&context);
                    self.state = State::Active(context);
                    result
                }
                None => {
                    let placeholder_update = TreeUpdate {
                        nodes: vec![(PLACEHOLDER_ROOT_ID, Node::new(Role::Window))],
                        tree: Some(TreeInfo::new(PLACEHOLDER_ROOT_ID)),
                        tree_id: TreeId::ROOT,
                        focus: PLACEHOLDER_ROOT_ID,
                    };
                    let placeholder_tree = Tree::new(placeholder_update, false);
                    let placeholder_context = Context::new(
                        view.clone(),
                        placeholder_tree,
                        Rc::new(ActionHandlerWrapper::new(PlaceholderActionHandler {})),
                        *mtm,
                    );
                    let result = Rc::clone(&placeholder_context);
                    self.state = State::Placeholder {
                        placeholder_context,
                        is_view_focused: *is_view_focused,
                        action_handler: Rc::clone(action_handler),
                    };
                    result
                }
            },
            State::Placeholder {
                placeholder_context,
                ..
            } => Rc::clone(placeholder_context),
            State::Active(context) => Rc::clone(context),
        }
    }

    pub fn view_children<H: ActivationHandler + ?Sized>(
        &mut self,
        activation_handler: &mut H,
    ) -> *mut NSArray<NSObject> {
        let context = self.get_or_init_context(activation_handler);
        let tree = context.tree.borrow();
        let state = tree.state();
        let node = state.root();
        let platform_nodes = if filter(&node) == FilterResult::Include {
            vec![Retained::into_super(Retained::into_super(
                context.get_or_create_platform_node(node.id()),
            ))]
        } else {
            node.filtered_children(filter)
                .map(|node| {
                    Retained::into_super(Retained::into_super(
                        context.get_or_create_platform_node(node.id()),
                    ))
                })
                .collect::<Vec<Retained<NSObject>>>()
        };
        let array = NSArray::from_retained_slice(&platform_nodes);
        Retained::autorelease_return(array)
    }

    pub fn focus<H: ActivationHandler + ?Sized>(
        &mut self,
        activation_handler: &mut H,
    ) -> *mut NSObject {
        let context = self.get_or_init_context(activation_handler);
        let tree = context.tree.borrow();
        let state = tree.state();
        match focus_in_view(state) {
            Some(node) => {
                Retained::autorelease_return(context.get_or_create_platform_node(node.id()))
                    as *mut _
            }
            None => null_mut(),
        }
    }

    fn weak_view(&self) -> &Weak<NSView> {
        match &self.state {
            State::Inactive { view, .. } => view,
            State::Placeholder {
                placeholder_context,
                ..
            } => &placeholder_context.view,
            State::Active(context) => &context.view,
        }
    }

    pub fn hit_test<H: ActivationHandler + ?Sized>(
        &mut self,
        point: NSPoint,
        activation_handler: &mut H,
    ) -> *mut NSObject {
        let view = match self.weak_view().load() {
            Some(view) => view,
            None => {
                return null_mut();
            }
        };

        let context = self.get_or_init_context(activation_handler);
        let tree = context.tree.borrow();
        let state = tree.state();
        let root = state.root();
        let Some(point) = from_ns_point(&view, &root, point) else {
            return null_mut();
        };
        let node = node_at_point(&root, point).unwrap_or(root);
        Retained::autorelease_return(context.get_or_create_platform_node(node.id())) as *mut _
    }
}

#[cfg(test)]
mod tests {
    use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
    use accesskit_consumer::Tree;

    use super::settled_focus;

    #[test]
    fn the_focus_is_told_again_only_where_it_is() {
        let settled = |focus, is_host_focused| {
            let mut window = Node::new(Role::Window);
            window.set_children(vec![NodeId(1)]);
            let tree = Tree::new(
                TreeUpdate {
                    nodes: vec![(NodeId(0), window), (NodeId(1), Node::new(Role::Button))],
                    tree: Some(TreeInfo::new(NodeId(0))),
                    tree_id: TreeId::ROOT,
                    focus: NodeId(focus),
                },
                is_host_focused,
            );
            settled_focus(tree.state()).map(|id| tree.state().locate_node(id).unwrap().0)
        };
        assert_eq!(settled(1, true), Some(NodeId(1)));
        assert_eq!(settled(1, false), None);
        assert_eq!(settled(0, true), None, "the window itself");
    }
}
