//! Exceptional-exit fallback only, on the existing main thread. A run-loop
//! return value is never evidence that a worker/picker/session has finished.
use objc2::{MainThreadMarker, rc::autoreleasepool};
use std::{ffi::c_void, time::Duration};

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: u8) -> i32;
}
pub(super) fn pump() {
    let _main = MainThreadMarker::new().expect("iOS close must remain on main");
    autoreleasepool(|_| unsafe {
        // Real default mode, never the common-modes pseudo mode. A short pass
        // services UIKit/main-queue callbacks; poll still requires real joins.
        let mode = kCFRunLoopDefaultMode;
        assert!(!mode.is_null());
        let _ = CFRunLoopRunInMode(mode, 0.01, 1);
    });
    // Empty/stopped modes can return immediately; avoid spinning on failure.
    std::thread::sleep(Duration::from_millis(1));
}
