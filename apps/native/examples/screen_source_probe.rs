//! Own synthetic Screen fixture with the production Source/Recorder Take owner.
//! No actual room or arbitrary desktop target is opened.
#[cfg(test)]
#[path = "../src/android_audio_contract.rs"]
#[allow(dead_code)]
mod android_audio_contract;
#[cfg(test)]
#[path = "../src/android_inputs.rs"]
#[allow(dead_code)]
mod android_inputs;
#[path = "../src/audio_filter.rs"]
mod audio_filter;
#[path = "../src/audio_source.rs"]
#[allow(dead_code, unused_imports)]
mod audio_source;
#[path = "../src/audio_worker.rs"]
#[allow(dead_code)]
mod audio_worker;
#[path = "../src/devices.rs"]
#[allow(dead_code)]
mod devices;
#[path = "../src/idle_audio.rs"]
#[allow(dead_code)]
mod idle_audio;
#[path = "../src/idle_video.rs"]
#[allow(dead_code)]
mod idle_video;
#[path = "../src/live_audio.rs"]
#[allow(dead_code)]
mod live_audio;
#[path = "../src/live_camera.rs"]
#[allow(dead_code)]
mod live_camera;
#[path = "../src/media_recorder.rs"]
#[allow(dead_code)]
mod media_recorder;
#[path = "../src/media_take.rs"]
#[allow(dead_code)]
mod media_take;
#[path = "../src/opus_encoder.rs"]
#[allow(dead_code)]
mod opus_encoder;
#[path = "../src/preview.rs"]
#[allow(dead_code)]
mod preview;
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
#[cfg(windows)]
#[path = "../src/screen_source.rs"]
#[allow(dead_code)]
mod screen_source;
#[path = "../src/source_choices.rs"]
#[allow(dead_code)]
mod source_choices;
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
    eprintln!("Only explicit screen-source tests; no desktop/window argument.");
}
