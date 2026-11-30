//! Exceptional event-loop return: service the existing Mac Main owners until
//! real joins and callback/filter retirement are observed by the close barrier.
use objc2::{MainThreadMarker, rc::autoreleasepool};
use std::{ffi::c_void, time::Duration};
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: u8) -> i32;
}
pub(super) fn pump() {
    let _main = MainThreadMarker::new().expect("Mac screen close requires main");
    autoreleasepool(|_| unsafe {
        let mode = kCFRunLoopDefaultMode;
        assert!(!mode.is_null());
        let _ = CFRunLoopRunInMode(mode, 0.01, 1);
    });
    std::thread::sleep(Duration::from_millis(1));
}
