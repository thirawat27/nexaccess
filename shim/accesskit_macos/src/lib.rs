// Forwarding shim for nexaccess-macos. See NOTICE.md at the root of the nexaccess-macos repository.
//
// The public API of accesskit_macos 0.27.3 is `Adapter`, `SubclassingAdapter`, `QueuedEvents`,
// `add_focus_forwarder_to_window_class` and the re-exported `NSArray`, `NSObject` and `NSPoint`;
// nexaccess-macos keeps all of them.

#![cfg(target_os = "macos")]
#![doc = "Re-exports [`nexaccess_macos`] under the `accesskit_macos` name."]

pub use nexaccess_macos::*;
