// Forwarding shim for nexaccess. See NOTICE.md at the root of the nexaccess repository.
//
// The public API of accesskit_unix 0.24.2 is the single type `Adapter`; nexaccess-unix keeps it
// and adds `set_clipboard`.

#![cfg(all(unix, not(any(target_vendor = "apple", target_os = "android"))))]
#![doc = "Re-exports [`nexaccess_unix`] under the `accesskit_unix` name."]

pub use nexaccess_unix::*;
