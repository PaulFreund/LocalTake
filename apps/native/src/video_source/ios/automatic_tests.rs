//! Synthetic AVFoundation pixels and codec; real guarded source, writer and archive.
use super::*;
use crate::video_source::{self, Color, State, Transfer};
use crate::video_worker::{self, Binding, Spec, Worker, codec::Synthetic};
use localtake_native_core::{
    Quality,
    originals::{Archive, CaptureWindow, Completion, SourceState},
};
use std::{
    sync::{Mutex, atomic::AtomicUsize},
    thread,
    time::Duration,
};

fn wait(mut condition: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(
            Instant::now() < until,
            "automatic orientation fixture deadline"
        );
        thread::sleep(Duration::from_millis(1));
    }
}
#[derive(Default)]
struct Shared {
    callback: Mutex<Option<Callback>>,
    prepared: AtomicUsize,
    stopped: AtomicUsize,
    drained: AtomicUsize,
}
struct Sdk(Arc<Shared>, Settings);
impl Registration for Sdk {
    fn prepare(&mut self, id: &str, layout: Layout, callback: Callback) -> Result<()> {
        assert_eq!(id, "private-auto-camera");
        assert_eq!(
            (layout.width, layout.height, layout.bytes),
            (
                self.1.width as usize,
                self.1.height as usize,
                self.1.frame_bytes().unwrap()
            )
        );
        *self.0.callback.lock().unwrap() = Some(callback);
        self.0.prepared.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn check(&mut self) -> Result<()> {
        Ok(())
    }
    fn start(&mut self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.0.stopped.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.0.drained.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}
fn profile(mode: Orientation) -> Settings {
    mode.output(Settings {
        width: 32,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    })
}
fn spec(mode: Orientation) -> Spec {
    Spec {
        participant_name: "Synthetic automatic".into(),
        label: "Kamera 1".into(),
        settings: profile(mode),
    }
}
fn camera(mode: Orientation) -> Camera {
    Camera::selected("private-auto-camera".into(), Lifecycle::default())
        .unwrap()
        .with_orientation(mode)
}
fn close(source: &mut video_source::Source) {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(source.close())
        .unwrap();
}

#[test]
fn cardinal_angles_preserve_quality_budgets_sensor_geometry_and_exact_connection() {
    let modes = [
        Orientation::Sensor,
        Orientation::Portrait,
        Orientation::Sensor180,
        Orientation::Portrait270,
    ];
    for (i, mode) in modes.into_iter().enumerate() {
        assert_eq!(Orientation::from_angle(i as f64 * 90.), Some(mode));
        assert_eq!(Orientation::from_marker(mode.marker()), Some(mode));
        for quality in [Quality::P720, Quality::P1080, Quality::P2160] {
            let sensor = crate::media_recorder::quality_settings(quality);
            let output = (mode.quality_settings())(quality);
            assert!(output == mode.output(sensor));
            assert_eq!(output.frame_bytes(), sensor.frame_bytes());
            assert!(mode.validate(output).is_ok());
            let layout = mode.sensor_layout(Layout {
                width: output.width as usize,
                height: output.height as usize,
                bytes: output.frame_bytes().unwrap(),
                period: macos::Time {
                    value: 1,
                    scale: 30,
                    flags: 1,
                    epoch: 0,
                },
            });
            assert_eq!(
                (layout.width, layout.height),
                (sensor.width as usize, sensor.height as usize)
            );
        }
        for other in modes {
            assert_eq!(
                mode.check_connection(other.angle(), false, false).is_ok(),
                mode == other
            );
        }
        assert!(mode.check_connection(mode.angle(), true, false).is_err());
        assert!(mode.check_connection(mode.angle(), false, true).is_err());
    }
    for bad in [f64::NAN, f64::INFINITY, -90., 45., 89.999, 360.] {
        assert!(Orientation::from_angle(bad).is_none());
    }
    assert!(Orientation::from_marker("changed").is_none());
}

#[test]
fn original_roundtrip_keeps_each_explicit_angle_clock_pixels_and_saved_reopen() {
    for mode in [
        Orientation::Sensor,
        Orientation::Portrait,
        Orientation::Sensor180,
        Orientation::Portrait270,
    ] {
        let (plan, start, stop) = macos::original_tests::plans_with_span(400, 100);
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let spec = spec(mode);
        let (recording, track) = video_worker::ios_camera::metadata_oriented(&plan, &spec, mode);
        let codec = Synthetic::default();
        let (mut worker, input, status) = Worker::spawn_synthetic_ios_camera_track(
            archive.clone(),
            plan.clone(),
            spec,
            Binding {
                recording: recording.clone(),
                track: track.clone(),
            },
            codec.clone(),
        )
        .unwrap();
        wait(|| status.borrow().state == video_worker::State::Prepared);
        let shared = Arc::new(Shared::default());
        let sdk = shared.clone();
        let occupied = Arc::new(AtomicBool::new(false));
        let camera = camera(mode);
        let settings = profile(mode);
        let factory = camera.original_scoped_with(
            occupied.clone(),
            move |_| Sdk(sdk.clone(), settings),
            None,
        );
        let (mut source, state) = factory(plan.clone(), settings, input.clone()).unwrap();
        wait(|| *state.borrow() == State::Prepared);
        input.start(start.clone()).unwrap();
        source.start(start.clone()).unwrap();
        wait(|| {
            shared
                .callback
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(Callback::original_running)
        });
        for index in 0..3u64 {
            let at =
                (start.local_start_ms() * 1_000_000.).round() as u64 + index * 1_000_000_000 / 30;
            if let Some(delay) = Duration::from_nanos(at).checked_sub(plan.origin().elapsed()) {
                thread::sleep(delay);
            }
            let stamp = macos::original_tests::fact(
                plan.origin(),
                at,
                macos::Time {
                    value: 60 + index as i64,
                    scale: 30,
                    flags: 1,
                    epoch: 0,
                },
                0,
            );
            let callback = shared.callback.lock().unwrap().as_ref().unwrap().clone();
            assert_eq!(
                callback.fill_original(
                    stamp,
                    macos::Time {
                        value: 1,
                        scale: 30,
                        flags: 1,
                        epoch: 0
                    },
                    |out| {
                        out.fill(40 + index as u8);
                        Ok(Color::Bt709Limited(Transfer::Bt709))
                    }
                ),
                Ok(true)
            );
        }
        codec.wait_for_frames(2);
        close(&mut source);
        input.stop(stop.clone()).unwrap();
        let result = worker.close_blocking().unwrap();
        assert_eq!(result.source.as_ref().unwrap().state, SourceState::Saved);
        assert!(result.status.error.is_none());
        assert_eq!(codec.trace.lock().unwrap().pixels, vec![40, 41, 42]);
        assert_eq!(
            (
                shared.prepared.load(Ordering::Acquire),
                shared.stopped.load(Ordering::Acquire),
                shared.drained.load(Ordering::Acquire)
            ),
            (1, 1, 1)
        );
        assert!(!occupied.load(Ordering::Acquire));
        let report = archive
            .finish(
                &recording,
                &Completion {
                    format_version: 1,
                    recording_id: recording.recording_id,
                    participant_id: recording.participant_id,
                    finished_at: "2026-11-13T00:00:01.000Z".into(),
                    sources: vec![result.source.unwrap()],
                    issues: vec![],
                    timing: Some(CaptureWindow {
                        start_ms: start.local_start_ms(),
                        stop_ms: stop.local_stop_ms(),
                    }),
                },
            )
            .unwrap();
        assert!(report.complete, "{:?}", report.issues);
        drop(archive);
        let reopened = Archive::open(root.path())
            .unwrap()
            .scan(recording.recording_id, recording.participant_id)
            .unwrap();
        assert!(reopened.complete, "{:?}", reopened.issues);
        assert_eq!(
            (reopened.tracks[0].width, reopened.tracks[0].height),
            (Some(settings.width), Some(settings.height))
        );
        assert_eq!(reopened.tracks[0].settings, track.settings);
        let persisted: localtake_native_core::originals::Track =
            serde_json::from_slice(&serde_json::to_vec(&track).unwrap()).unwrap();
        assert_eq!(reopened.tracks[0].clock, persisted.clock);
        assert_eq!(reopened.segments, report.segments);
    }
}

#[test]
fn same_geometry_opposite_angle_cannot_borrow_an_original_worker() {
    for (declared, actual) in [
        (Orientation::Sensor, Orientation::Sensor180),
        (Orientation::Portrait270, Orientation::Portrait),
    ] {
        let (plan, _, _) = macos::original_tests::plans_with_span(400, 100);
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let spec = spec(declared);
        let (recording, track) =
            video_worker::ios_camera::metadata_oriented(&plan, &spec, declared);
        let (mut worker, input, status) = Worker::spawn_synthetic_ios_camera_track(
            archive,
            plan.clone(),
            spec,
            Binding { recording, track },
            Synthetic::default(),
        )
        .unwrap();
        wait(|| status.borrow().state == video_worker::State::Prepared);
        let shared = Arc::new(Shared::default());
        let sdk = shared.clone();
        let camera = camera(actual);
        let settings = profile(actual);
        let factory = camera.original_scoped_with(
            Arc::new(AtomicBool::new(false)),
            move |_| Sdk(sdk.clone(), settings),
            None,
        );
        assert!(factory(plan, settings, input).is_err());
        assert_eq!(shared.prepared.load(Ordering::Acquire), 0);
        worker.close_blocking().unwrap();
    }
}

#[test]
fn unknown_or_geometrically_stale_angle_is_rejected_before_codec_creation() {
    for marker in ["changed", Orientation::Portrait270.marker()] {
        let (plan, _, _) = macos::original_tests::plans_with_span(400, 100);
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let spec = spec(Orientation::Sensor180);
        let (recording, mut track) =
            video_worker::ios_camera::metadata_oriented(&plan, &spec, Orientation::Sensor180);
        track
            .settings
            .insert("nativeIosCameraOrientation".into(), marker.into());
        let codec = Synthetic::default();
        assert!(
            Worker::spawn_synthetic_ios_camera_track(
                archive,
                plan,
                spec,
                Binding { recording, track },
                codec.clone()
            )
            .is_err()
        );
        assert!(codec.trace.lock().unwrap().pixels.is_empty());
    }
}
