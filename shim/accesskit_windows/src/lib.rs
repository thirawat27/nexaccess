// Forwarding shim for nexaccess-windows. See crates/windows/NOTICE.md in the nexaccess repository.
//
// The public API of accesskit_windows 0.35.3 is `Adapter`, `SubclassingAdapter`, `QueuedEvents` and
// the re-exported `HWND`, `LPARAM`, `LRESULT` and `WPARAM`; nexaccess-windows keeps all of them.

#![cfg(target_os = "windows")]
#![doc = "Re-exports [`nexaccess_windows`] under the `accesskit_windows` name."]

pub use nexaccess_windows::*;
