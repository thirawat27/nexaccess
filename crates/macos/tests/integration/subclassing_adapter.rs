// Copyright 2026 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Modified for nexaccess-macos: the crate is `nexaccess_macos`, and
// native subviews. See NOTICE.md.

use std::{
    ffi::c_void,
    panic::{self, AssertUnwindSafe},
    rc::Rc,
};

use nexaccess_macos::SubclassingAdapter;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{NSAccessibility, NSView};
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSPoint, NSRect, NSSize, NSString};

use crate::harness::{Test, tests};
use crate::util::*;

pub const TESTS: &[Test] = tests![
    the_view_is_subclassed,
    querying_the_view_requests_the_tree,
    dropping_restores_the_view_class,
    dropping_releases_the_handlers,
    a_view_can_get_a_new_adapter,
    observers_can_be_removed_after_dropping,
    an_observed_view_can_get_a_new_adapter,
    a_view_observed_before_the_adapter_is_rejected,
    native_subviews_are_next_to_the_nodes,
];

fn adapter_for(view: &NSView) -> (SubclassingAdapter, Rc<HandlerEvents>) {
    let events = Rc::new(HandlerEvents::default());
    let adapter = unsafe {
        SubclassingAdapter::new(
            view as *const NSView as *mut c_void,
            NoTree(Rc::clone(&events)),
            NoActions,
        )
    };
    (adapter, events)
}

fn query_accessibility(view: &NSView) {
    let _: *mut NSArray<NSObject> = unsafe { msg_send![view, accessibilityChildren] };
    let _: *mut AnyObject = unsafe { msg_send![view, accessibilityFocusedUIElement] };
    let superclass: &AnyClass = unsafe { msg_send![view, superclass] };
    assert_eq!(superclass.name(), c"NSResponder");
}

// The adapter can only hit test a view that is in a window, but the
// fallback doesn't need one.
fn query_accessibility_without_adapter(view: &NSView) {
    query_accessibility(view);
    let _: *mut AnyObject = unsafe { msg_send![view, accessibilityHitTest: NSPoint::new(0., 0.)] };
}

struct Observation {
    observer: Retained<NSObject>,
    key_path: Retained<NSString>,
}

// AppKit observes the first responder this way.
fn observe(view: &NSView) -> Observation {
    let observer = NSObject::new();
    let key_path = NSString::from_str("nextResponder");
    let no_context: *mut c_void = std::ptr::null_mut();
    let _: () = unsafe {
        msg_send![view, addObserver: &*observer, forKeyPath: &*key_path, options: 0usize, context: no_context]
    };
    Observation { observer, key_path }
}

fn stop_observing(view: &NSView, observation: Observation) {
    let _: () = unsafe {
        msg_send![view, removeObserver: &*observation.observer, forKeyPath: &*observation.key_path]
    };
}

fn the_view_is_subclassed() {
    let view = new_view();
    let (_adapter, _) = adapter_for(&view);
    assert_eq!(class_name(&view), "AccessKitSubclassOfNSView");
}

fn querying_the_view_requests_the_tree() {
    let view = new_view();
    let (_adapter, events) = adapter_for(&view);
    assert!(!events.tree_requested.get());
    query_accessibility(&view);
    assert!(events.tree_requested.get());
}

fn dropping_restores_the_view_class() {
    let view = new_view();
    let (adapter, _) = adapter_for(&view);
    drop(adapter);
    assert_eq!(class_name(&view), "NSView");
    query_accessibility_without_adapter(&view);
}

fn dropping_releases_the_handlers() {
    let view = new_view();
    let (adapter, events) = adapter_for(&view);
    drop(adapter);
    assert!(events.dropped.get());
}

fn a_view_can_get_a_new_adapter() {
    let view = new_view();
    drop(adapter_for(&view));
    let (adapter, events) = adapter_for(&view);
    assert_eq!(class_name(&view), "AccessKitSubclassOfNSView");
    query_accessibility(&view);
    assert!(events.tree_requested.get());
    drop(adapter);
    assert_eq!(class_name(&view), "NSView");
}

fn observers_can_be_removed_after_dropping() {
    let view = new_view();
    let (adapter, events) = adapter_for(&view);
    let observation = observe(&view);
    assert_eq!(
        class_name(&view),
        "NSKVONotifying_AccessKitSubclassOfNSView"
    );

    drop(adapter);
    assert!(events.dropped.get());
    assert_eq!(
        class_name(&view),
        "NSKVONotifying_AccessKitSubclassOfNSView"
    );
    query_accessibility_without_adapter(&view);

    stop_observing(&view, observation);
    assert_eq!(class_name(&view), "AccessKitSubclassOfNSView");
    query_accessibility_without_adapter(&view);
}

fn an_observed_view_can_get_a_new_adapter() {
    let view = new_view();
    let (adapter, _) = adapter_for(&view);
    let observation = observe(&view);
    drop(adapter);

    let (adapter, events) = adapter_for(&view);
    assert_eq!(
        class_name(&view),
        "NSKVONotifying_AccessKitSubclassOfNSView"
    );
    query_accessibility(&view);
    assert!(events.tree_requested.get());
    drop(adapter);
    assert!(events.dropped.get());

    stop_observing(&view, observation);
    let (adapter, events) = adapter_for(&view);
    assert_eq!(class_name(&view), "AccessKitSubclassOfNSView");
    query_accessibility(&view);
    assert!(events.tree_requested.get());
    drop(adapter);
    assert_eq!(class_name(&view), "NSView");
}

fn a_view_observed_before_the_adapter_is_rejected() {
    let view = new_view();
    let observation = observe(&view);
    let result = panic::catch_unwind(AssertUnwindSafe(|| adapter_for(&view)));
    assert!(result.is_err());
    assert_eq!(class_name(&view), "NSKVONotifying_NSView");

    stop_observing(&view, observation);
    assert_eq!(class_name(&view), "NSView");
    query_accessibility_without_adapter(&view);
}

define_class!(
    // SAFETY: NSView has no requirements for subclasses that these methods break.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NexaccessTestWebView"]
    struct WebView;

    impl WebView {
        #[unsafe(method(isAccessibilityElement))]
        fn is_element(&self) -> bool {
            true
        }

        #[unsafe(method_id(accessibilityHitTest:))]
        fn hit_test(&self, _point: NSPoint) -> Option<Retained<AnyObject>> {
            Some(self.retain().into())
        }
    }
);

fn native_subviews_are_next_to_the_nodes() {
    let view = new_view();
    let (_adapter, _) = adapter_for(&view);
    let children = || -> Vec<Retained<NSObject>> {
        let children: Option<Retained<NSArray<NSObject>>> =
            unsafe { msg_send![&*view, accessibilityChildren] };
        children
            .map(|children| children.to_vec())
            .unwrap_or_default()
    };
    let hit_test = |x, y| -> *mut NSObject {
        unsafe { msg_send![&*view, accessibilityHitTest: NSPoint::new(x, y)] }
    };
    let nodes = children().len();

    // A web view, say, in a plain container.
    let container = new_view();
    let web_view: Retained<WebView> =
        unsafe { msg_send![WebView::alloc(MainThreadMarker::new().unwrap()), init] };
    let frame = NSRect::new(NSPoint::new(10., 10.), NSSize::new(20., 20.));
    container.setAccessibilityFrame(frame);
    web_view.setAccessibilityFrame(frame);
    container.addSubview(&web_view);
    view.addSubview(&container);
    let web_view_object: *const NSObject = Retained::as_ptr(&web_view).cast();

    let with_web_view = children();
    assert_eq!(with_web_view.len(), nodes + 1);
    assert_eq!(Retained::as_ptr(&with_web_view[nodes]), web_view_object);
    assert_eq!(hit_test(15., 15.).cast_const(), web_view_object);
    assert_ne!(hit_test(5., 5.).cast_const(), web_view_object);

    container.setHidden(true);
    assert_eq!(children().len(), nodes);
    assert_ne!(hit_test(15., 15.).cast_const(), web_view_object);
}
