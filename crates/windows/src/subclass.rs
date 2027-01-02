// Copyright 2022 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Modified for nexaccess-windows: leaves nothing on the window, and stays out of the way of other
// subclasses. See NOTICE.md.

use accesskit::{ActionHandler, ActivationHandler, TreeUpdate};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    mem::{ManuallyDrop, transmute},
};
use windows::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::*,
};

use crate::{Adapter, QueuedEvents};

// Work around a difference between the SetWindowLongPtrW API definition
// in windows-rs on 32-bit and 64-bit Windows.
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
type LongPtr = isize;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
type LongPtr = i32;

const PROP_NAME: PCWSTR = w!("AccessKitAdapter");

struct SubclassState {
    adapter: Adapter,
    activation_handler: Box<dyn ActivationHandler>,
}

struct SubclassImpl {
    hwnd: HWND,
    /// `None` once the adapter is gone, if the window still calls `wnd_proc`.
    state: RefCell<Option<SubclassState>>,
    /// What the window has as its procedure while nothing else is on top of ours.
    own_wnd_proc: LongPtr,
    prev_wnd_proc: WNDPROC,
    window_destroyed: Cell<bool>,
}

extern "system" fn wnd_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(r#impl) = (unsafe { SubclassImpl::on(window).as_ref() }) else {
        // Somebody else removed the property, or kept our procedure for longer than the window.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    let prev_wnd_proc = r#impl.prev_wnd_proc;
    match message {
        WM_GETOBJECT => {
            let mut state = r#impl.state.borrow_mut();
            let result = state.as_mut().and_then(|state| {
                let handler = &mut *state.activation_handler;
                state.adapter.handle_wm_getobject(wparam, lparam, handler)
            });
            drop(state);
            if let Some(result) = result {
                return result.into();
            }
        }
        WM_SETFOCUS | WM_EXITMENULOOP | WM_EXITSIZEMOVE => {
            r#impl.update_window_focus_state(true);
        }
        WM_KILLFOCUS | WM_ENTERMENULOOP | WM_ENTERSIZEMOVE => {
            r#impl.update_window_focus_state(false);
        }
        WM_NCDESTROY => {
            // This is the last message. Nothing of ours may be left on the window after it.
            r#impl.window_destroyed.set(true);
            let _ = unsafe { RemovePropW(window, PROP_NAME) };
            if r#impl.state.borrow().is_none() {
                // SAFETY: The adapter left it to the window when it went away.
                drop(unsafe { Box::from_raw(std::ptr::from_ref(r#impl).cast_mut()) });
            }
        }
        _ => (),
    }
    unsafe { CallWindowProcW(prev_wnd_proc, window, message, wparam, lparam) }
}

impl SubclassImpl {
    fn new(
        hwnd: HWND,
        activation_handler: impl 'static + ActivationHandler,
        action_handler: impl 'static + ActionHandler + Send,
    ) -> Box<Self> {
        let adapter = Adapter::new(hwnd, false, action_handler);
        let state = RefCell::new(Some(SubclassState {
            adapter,
            activation_handler: Box::new(activation_handler),
        }));
        Box::new(Self {
            hwnd,
            state,
            own_wnd_proc: 0,
            prev_wnd_proc: None,
            window_destroyed: Cell::new(false),
        })
    }

    /// The one that `window` has, or null.
    fn on(window: HWND) -> *mut Self {
        unsafe { GetPropW(window, PROP_NAME) }.0.cast()
    }

    fn set_property(&self) {
        let data = HANDLE(std::ptr::from_ref(self).cast_mut().cast());
        unsafe { SetPropW(self.hwnd, PROP_NAME, Some(data)) }.unwrap();
    }

    fn install(&mut self) {
        let other = Self::on(self.hwnd);
        if let Some(r#impl) = unsafe { other.as_ref() } {
            if r#impl.state.borrow().is_some() {
                panic!(
                    "subclassing adapter already instantiated on window {:?}",
                    self.hwnd.0
                );
            }
            // An adapter that is gone had to leave our procedure on the window. Take its place.
            self.own_wnd_proc = r#impl.own_wnd_proc;
            self.prev_wnd_proc = r#impl.prev_wnd_proc;
            self.set_property();
            drop(unsafe { Box::from_raw(other) });
            return;
        }
        self.set_property();
        self.own_wnd_proc = wnd_proc as *const c_void as _;
        let result = unsafe { SetWindowLongPtrW(self.hwnd, GWLP_WNDPROC, self.own_wnd_proc) };
        if result == 0 {
            let error = Error::from_thread();
            let _ = unsafe { RemovePropW(self.hwnd, PROP_NAME) };
            panic!("{error}");
        }
        self.prev_wnd_proc = unsafe { transmute::<LongPtr, WNDPROC>(result) };
    }

    fn update_window_focus_state(&self, is_focused: bool) {
        let mut state = self.state.borrow_mut();
        let events = state
            .as_mut()
            .and_then(|state| state.adapter.update_window_focus_state(is_focused));
        drop(state);
        if let Some(events) = events {
            events.raise();
        }
    }

    /// Takes our procedure off the window. Returns false if that can't be done: with another
    /// subclass on top of it, that one would be lost, and goes on calling ours.
    fn uninstall(&self) -> bool {
        if self.window_destroyed.get() {
            return true;
        }
        if unsafe { GetWindowLongPtrW(self.hwnd, GWLP_WNDPROC) } != self.own_wnd_proc {
            return false;
        }
        let result = unsafe {
            SetWindowLongPtrW(
                self.hwnd,
                GWLP_WNDPROC,
                transmute::<WNDPROC, LongPtr>(self.prev_wnd_proc),
            )
        };
        if result == 0 {
            return false;
        }
        let _ = unsafe { RemovePropW(self.hwnd, PROP_NAME) };
        true
    }
}

/// Uses [Win32 subclassing] to handle `WM_GETOBJECT` messages on a window
/// that provides no other way of adding custom message handlers.
///
/// [Win32 subclassing]: https://docs.microsoft.com/en-us/windows/win32/controls/subclassing-overview
pub struct SubclassingAdapter(ManuallyDrop<Box<SubclassImpl>>);

impl SubclassingAdapter {
    /// Creates a new Windows platform adapter using window subclassing.
    /// This must be done before the window is shown or focused
    /// for the first time.
    ///
    /// This must be called on the thread that owns the window. The activation
    /// handler will always be called on that thread. The action handler
    /// may or may not be called on that thread.
    ///
    /// # Panics
    ///
    /// Panics if the window is already visible.
    pub fn new(
        hwnd: HWND,
        activation_handler: impl 'static + ActivationHandler,
        action_handler: impl 'static + ActionHandler + Send,
    ) -> Self {
        if unsafe { IsWindowVisible(hwnd) }.into() {
            panic!(
                "The AccessKit Windows subclassing adapter must be created before the window is shown (made visible) for the first time."
            );
        }

        let mut r#impl = SubclassImpl::new(hwnd, activation_handler, action_handler);
        r#impl.install();
        Self(ManuallyDrop::new(r#impl))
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
        // SAFETY: We use `RefCell::borrow_mut` here, even though
        // `RefCell::get_mut` is allowed (because this method takes
        // a mutable self reference), just in case there's some way
        // this method can be called from within the subclassed window
        // procedure, e.g. via `ActivationHandler`.
        let mut state = self.0.state.borrow_mut();
        state.as_mut()?.adapter.update_if_active(update_factory)
    }
}

impl Drop for SubclassingAdapter {
    fn drop(&mut self) {
        // SAFETY: It isn't used after this.
        let r#impl = unsafe { ManuallyDrop::take(&mut self.0) };
        if !r#impl.uninstall() {
            // `wnd_proc` can still be called, and needs this to pass the messages on. It is freed
            // with the window.
            let state = r#impl.state.borrow_mut().take();
            let _ = Box::into_raw(r#impl);
            drop(state);
        }
    }
}
