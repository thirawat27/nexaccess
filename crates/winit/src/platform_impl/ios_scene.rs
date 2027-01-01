// Copyright 2027 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file).

//! Puts the window into the scene of the program, which winit 0.30 doesn't do.
//!
//! A program that is built with the SDK of iOS 27 only starts if its `Info.plist` has a
//! `UIApplicationSceneManifest`, and then UIKit shows no window without a scene. See
//! <https://github.com/rust-windowing/winit/issues/4224>. Once winit does it on its own, the window
//! is in the scene already, and nothing happens here.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::{
    ClassType,
    rc::Retained,
    runtime::{AnyClass, NSObjectProtocol},
};
use objc2_foundation::{
    MainThreadMarker, NSBundle, NSNotification, NSNotificationCenter, NSObject, ns_string,
};
use objc2_ui_kit::{UIApplication, UICoordinateSpace, UIScene, UIView, UIWindow, UIWindowScene};

/// Waits for scenes as long as it exists.
pub struct SceneObserver(Retained<NSObject>);

impl SceneObserver {
    /// Puts the window of this view into the scene of the program, now if there is one, and when
    /// it connects otherwise. `None` if the program doesn't use scenes.
    pub fn new(view: Retained<UIView>) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        if !uses_scenes() {
            return None;
        }
        if let Some(scene) = connected_scenes(mtm).first() {
            join(&view, scene, mtm);
        }
        // A scene can also go away while the program is in the background, and another one comes.
        let connected = RcBlock::new(move |notification: NonNull<NSNotification>| {
            // SAFETY: UIKit passes a valid notification, on the main thread, and its object is the
            // scene.
            let scene = unsafe { notification.as_ref().object() }
                .map(|scene| unsafe { Retained::cast::<UIScene>(scene) });
            if let Some(scene) = scene.and_then(as_program_scene) {
                join(&view, &scene, mtm);
            }
        });
        // SAFETY: The block takes what the center passes. Without a queue it runs on the thread that
        // posts the notification, which is the main thread, so the view never leaves that.
        let observer = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                // Not the constant, without which a program would not start before iOS 13.
                Some(ns_string!("UISceneWillConnectNotification")),
                None,
                None,
                &connected,
            )
        };
        Some(Self(observer))
    }
}

impl Drop for SceneObserver {
    fn drop(&mut self) {
        // SAFETY: It is the observer that the center returned.
        unsafe { NSNotificationCenter::defaultCenter().removeObserver(&self.0) };
    }
}

/// Whether the program uses scenes. Without the manifest UIKit takes care of the windows itself.
fn uses_scenes() -> bool {
    // There are none before iOS 13.
    AnyClass::get("UIWindowScene").is_some()
        // SAFETY: The value is only looked at for whether it is there.
        && unsafe {
            NSBundle::mainBundle()
                .objectForInfoDictionaryKey(ns_string!("UIApplicationSceneManifest"))
        }
        .is_some()
}

/// The scene if it is for windows of the program. The system connects others as well, for example
/// when the program runs on a Mac, and a window in those is never seen.
fn as_program_scene(scene: Retained<UIScene>) -> Option<Retained<UIWindowScene>> {
    if !scene.isKindOfClass(UIWindowScene::class()) {
        return None;
    }
    // SAFETY: The class was just checked.
    let scene: Retained<UIWindowScene> = unsafe { Retained::cast(scene) };
    // SAFETY: Each scene has a session with a role.
    let role = unsafe { scene.session().role() };
    (*role == *ns_string!("UIWindowSceneSessionRoleApplication")).then_some(scene)
}

fn connected_scenes(mtm: MainThreadMarker) -> Vec<Retained<UIWindowScene>> {
    // SAFETY: This is the main thread.
    let scenes = unsafe { UIApplication::sharedApplication(mtm).connectedScenes() };
    scenes
        .to_vec_retained()
        .into_iter()
        .filter_map(as_program_scene)
        .collect()
}

/// Puts the window of the view into the scene, unless it is in one that is there.
fn join(view: &UIView, scene: &UIWindowScene, mtm: MainThreadMarker) {
    let Some(window) = view.window() else {
        return;
    };
    // SAFETY: This is the main thread, and these methods only read.
    let current = unsafe { window.windowScene() };
    if current.is_some_and(|current| connected_scenes(mtm).contains(&current)) {
        return;
    }
    // SAFETY: This is the main thread, and the scene is connected.
    unsafe { window.setWindowScene(Some(scene)) };
    // It keeps the size it had, which is that of the screen or the one that the program asked for.
    // SAFETY: As above.
    window.setFrame(unsafe { scene.coordinateSpace() }.bounds());
    set_root_again(&window);
    // winit has shown the window already, which had no effect without a scene.
    if !window.isHidden() {
        window.makeKeyAndVisible();
    }
}

/// The view controller only learns how the scene is turned when it is set after that. Otherwise a
/// program in landscape format gets the safe area of one in portrait format.
fn set_root_again(window: &UIWindow) {
    let Some(root) = window.rootViewController() else {
        return;
    };
    // Taking it out would close what it presents.
    // SAFETY: This is the main thread, and the method only reads.
    if unsafe { root.presentedViewController() }.is_none() {
        window.setRootViewController(None);
        window.setRootViewController(Some(&root));
    }
}
