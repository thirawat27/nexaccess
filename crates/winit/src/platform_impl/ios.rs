// Copyright 2026 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file).

// Modified for nexaccess: puts the window into the scene of the program, and takes pasted text. See NOTICE.md.

#[cfg(feature = "rwh_05")]
use crate::raw_window_handle::{HasRawWindowHandle, RawWindowHandle};
#[cfg(feature = "rwh_06")]
use crate::raw_window_handle::{HasWindowHandle, RawWindowHandle};

use accesskit::{ActionHandler, ActivationHandler, DeactivationHandler, TreeUpdate};
use accesskit_ios::SubclassingAdapter;
use objc2::rc::Retained;
use objc2_ui_kit::UIView;
use winit::{event::WindowEvent, event_loop::ActiveEventLoop, window::Window};

#[path = "ios_paste.rs"]
mod paste;
#[path = "ios_scene.rs"]
mod scene;

pub struct Adapter {
    adapter: SubclassingAdapter,
    _scenes: Option<scene::SceneObserver>,
}

impl Adapter {
    pub fn new(
        _event_loop: &ActiveEventLoop,
        window: &Window,
        activation_handler: impl 'static + ActivationHandler,
        action_handler: impl 'static + ActionHandler,
        deactivation_handler: impl 'static + DeactivationHandler,
    ) -> Self {
        #[cfg(feature = "rwh_05")]
        let view = match window.raw_window_handle() {
            RawWindowHandle::UiKit(handle) => handle.ui_view,
            _ => unreachable!(),
        };
        #[cfg(feature = "rwh_06")]
        let view = match window.window_handle().unwrap().as_raw() {
            RawWindowHandle::UiKit(handle) => handle.ui_view.as_ptr(),
            _ => unreachable!(),
        };

        let adapter = unsafe {
            SubclassingAdapter::new(
                view,
                activation_handler,
                action_handler,
                deactivation_handler,
            )
        };
        // SAFETY: The view belongs to the window, which is there, and this is the main thread.
        let view = unsafe { Retained::retain(view.cast::<UIView>()) };
        // After the adapter, whose class for the view gets the method.
        if let Some(view) = &view {
            paste::accept(view);
        }
        // After the adapter, which has to come before the view is shown.
        let scenes = view.and_then(scene::SceneObserver::new);
        Self {
            adapter,
            _scenes: scenes,
        }
    }

    pub fn update_if_active(&mut self, updater: impl FnOnce() -> TreeUpdate) {
        if let Some(events) = self.adapter.update_if_active(updater) {
            events.raise();
        }
    }

    pub fn process_event(&mut self, _window: &Window, _event: &WindowEvent) {}
}
