//! Isolated own-window Screen original test, never an arbitrary desktop/ID.
#[path = "../src/audio_worker.rs"]
#[allow(dead_code)]
mod audio_worker;
#[path = "../src/media_take.rs"]
#[allow(dead_code)]
mod media_take;
#[path = "../src/preview.rs"]
#[allow(dead_code)]
mod preview;
#[cfg(all(windows, test))]
#[path = "../../../tests/windows-screen-track/os_probe.rs"]
mod probe;
#[cfg(windows)]
#[path = "../src/screen_capture.rs"]
#[allow(dead_code)]
mod screen_capture;
#[cfg(windows)]
#[path = "../src/screen_frame.rs"]
#[allow(dead_code)]
mod screen_frame;
#[path = "../src/video_encoder.rs"]
#[allow(dead_code)]
mod video_encoder;
#[path = "../src/video_source.rs"]
#[allow(dead_code)]
mod video_source;
#[path = "../src/video_worker.rs"]
#[allow(dead_code)]
mod video_worker;
fn main() {
    eprintln!(
        "Run the isolated screen_frame::tests and explicit ignored probe::own_compositor_screen_original test. No real screen/window argument is accepted."
    );
}
