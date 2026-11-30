//! Build/run the ignored own-window compositor test explicitly; never capture
//! an arbitrary HWND or the user's display from a command-line argument.
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../src/screen_capture.rs"]
mod screen_capture;

fn main() {
    eprintln!(
        "Use cargo test -p localtake-native --example screen_capture_probe -- --ignored --nocapture --test-threads=1. Only a newly created synthetic test window is captured."
    );
}
