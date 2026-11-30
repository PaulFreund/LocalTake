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
#[path = "../../../tests/windows-screen-cadence/os_probe.rs"]
mod probe;
#[cfg(windows)]
#[path = "../src/screen_cadence.rs"]
#[allow(dead_code)]
mod screen_cadence;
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
        "Run screen_cadence::tests, video_worker::screen::tests and the ignored probe::own_static_window_holds_and_durable_segments test. No real screen/window argument is accepted."
    );
}
