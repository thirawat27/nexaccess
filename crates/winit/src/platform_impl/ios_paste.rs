// Copyright 2027 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file).

//! Takes what is pasted with Cmd+V, which winit 0.30 doesn't do.
//!
//! UIKit keeps that shortcut for itself and sends `paste:` to the view that is written into. The
//! view of winit has no such method, and the program hears nothing of it. Here the view gets one,
//! which types the text like the keyboard on the screen does, so the program gets the usual
//! `WindowEvent::KeyboardInput`.

use objc2::{
    ffi, msg_send,
    runtime::{AnyClass, AnyObject, NSObjectProtocol, Sel},
    sel,
};
use objc2_foundation::NSString;
use objc2_ui_kit::{UIPasteboard, UIView};

/// Lets the view take pasted text, unless it does already or can't be written into.
pub fn accept(view: &UIView) {
    if view.respondsToSelector(sel!(paste:)) || !view.respondsToSelector(sel!(insertText:)) {
        return;
    }
    let object: &AnyObject = view;
    // The class that accesskit_ios made for the view. That of winit stays as it is.
    let class: *const AnyClass = object.class();
    let paste: unsafe extern "C" fn(&UIView, Sel, *mut AnyObject) = paste;
    // SAFETY: The function has the arguments that the types tell: nothing is returned, and the
    // object, the selector and the sender are passed. Classes may get methods at any time.
    unsafe {
        ffi::class_addMethod(
            class.cast_mut().cast(),
            sel!(paste:).as_ptr(),
            Some(std::mem::transmute::<
                unsafe extern "C" fn(&UIView, Sel, *mut AnyObject),
                unsafe extern "C" fn(),
            >(paste)),
            c"v@:@".as_ptr(),
        );
    }
}

unsafe extern "C" fn paste(view: &UIView, _cmd: Sel, _sender: *mut AnyObject) {
    // SAFETY: UIKit calls this on the main thread.
    let Some(text) = (unsafe { UIPasteboard::generalPasteboard().string() }) else {
        return;
    };
    let text = typed(&text.to_string());
    if !text.is_empty() {
        // SAFETY: The view has the method, which takes a string and returns nothing.
        unsafe {
            let _: () = msg_send![view, insertText: &*NSString::from_str(&text)];
        }
    }
}

/// The text as it can be typed. A line break would be the Return key, which sends a form in the
/// middle of the text, so the lines are joined.
fn typed(text: &str) -> String {
    let lines = text.split(['\r', '\n']).filter(|line| !line.is_empty());
    lines.collect::<Vec<_>>().join(" ")
}
