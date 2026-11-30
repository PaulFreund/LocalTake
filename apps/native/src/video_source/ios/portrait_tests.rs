//! Real source/worker/archive boundaries; the SDK and AVC payload are synthetic.
use super::*;
#[path = "portrait_uhd_tests.rs"]
mod portrait_uhd_tests;
use crate::{
    video_source::{self, Color, State, Transfer},
    video_worker::{self, Binding, Spec, Worker, codec::Synthetic},
};
use localtake_native_core::originals::{Archive, CaptureWindow, Completion, SourceState};
use std::{
    sync::{Mutex, atomic::AtomicUsize},
    thread,
    time::Duration,
};

fn settings() -> Settings {
    Settings {
        width: 16,
        height: 32,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < deadline, "portrait owned fixture deadline");
        thread::sleep(Duration::from_millis(1));
    }
}
#[derive(Default)]
struct Shared {
    callback: Mutex<Option<Callback>>,
    prepared: AtomicUsize,
    starts: AtomicUsize,
    stops: AtomicUsize,
    drains: AtomicUsize,
}
struct Sdk(Arc<Shared>);
impl Registration for Sdk {
    fn prepare(&mut self, id: &str, layout: Layout, callback: Callback) -> Result<()> {
        assert_eq!(id, "private-portrait-fixture");
        assert_eq!((layout.width, layout.height, layout.bytes), (16, 32, 768));
        *self.0.callback.lock().unwrap() = Some(callback);
        self.0.prepared.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn check(&mut self) -> Result<()> {
        Ok(())
    }
    fn start(&mut self) -> Result<()> {
        self.0.starts.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.0.stops.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.0.drains.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}
fn camera(mode: Orientation) -> Camera {
    Camera::selected("private-portrait-fixture".into(), Lifecycle::default())
        .unwrap()
        .with_orientation(mode)
}
fn close(source: &mut video_source::Source) -> video_source::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(source.close())
}

#[test]
fn portrait_live_source_uses_rotated_dimensions_and_retires_the_same_owner() {
    let camera = camera(Orientation::Portrait);
    let shared = Arc::new(Shared::default());
    let sdk = shared.clone();
    let occupied = Arc::new(AtomicBool::new(false));
    let factory = camera.factory_with(
        Orientation::Portrait.output(settings()),
        occupied.clone(),
        move |_| Sdk(sdk.clone()),
    );
    assert_eq!(shared.prepared.load(Ordering::Acquire), 0);
    let (mut source, state) = factory(Instant::now() - Duration::from_secs(1)).unwrap();
    wait(|| *state.borrow() == State::Prepared);
    assert_eq!(
        (source.settings().width, source.settings().height),
        (16, 32)
    );
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    close(&mut source).unwrap();
    assert_eq!(shared.stops.load(Ordering::Acquire), 1);
    assert_eq!(shared.drains.load(Ordering::Acquire), 1);
    assert!(!occupied.load(Ordering::Acquire));
}

#[test]
fn source_rejects_a_stale_orientation_before_sdk_creation() {
    let (plan, _, _) = macos::original_tests::plans_with_span(400, 100);
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let spec = Spec {
        participant_name: "Synthetic portrait".into(),
        label: "Kamera 1".into(),
        settings: settings(),
    };
    let (recording, track) = video_worker::ios_camera::metadata(&plan, &spec);
    let (mut worker, input, status) = Worker::spawn_synthetic_ios_camera_track(
        archive,
        plan.clone(),
        spec,
        Binding { recording, track },
        Synthetic::default(),
    )
    .unwrap();
    wait(|| status.borrow().state == video_worker::State::Prepared);
    let created = Arc::new(AtomicUsize::new(0));
    let seen = created.clone();
    let camera = camera(Orientation::Sensor);
    let factory = camera.original_scoped_with(
        Arc::new(AtomicBool::new(false)),
        move |_| {
            seen.fetch_add(1, Ordering::AcqRel);
            Sdk(Arc::default())
        },
        None,
    );
    assert!(matches!(
        factory(plan, settings(), input),
        Err(video_source::Error::Input)
    ));
    assert_eq!(created.load(Ordering::Acquire), 0);
    worker.close_blocking().unwrap();
}

#[test]
fn portrait_original_retains_exact_geometry_orientation_clock_and_saved_reopen() {
    let (plan, start, stop) = macos::original_tests::plans_with_span(400, 100);
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let spec = Spec {
        participant_name: "Synthetic portrait".into(),
        label: "Kamera 1".into(),
        settings: settings(),
    };
    let (recording, track) = video_worker::ios_camera::metadata(&plan, &spec);
    assert_eq!((track.width, track.height), (Some(16), Some(32)));
    assert_eq!(
        track.settings["nativeIosCameraOrientation"],
        Orientation::Portrait.marker()
    );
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
    let camera = camera(Orientation::Portrait);
    let factory = camera.original_scoped_with(occupied.clone(), move |_| Sdk(sdk.clone()), None);
    let (mut source, state) = factory(plan.clone(), settings(), input.clone()).unwrap();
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
        let at = (start.local_start_ms() * 1_000_000.).round() as u64 + index * 1_000_000_000 / 30;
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
                    assert_eq!(out.len(), 768);
                    out.fill(40 + index as u8);
                    Ok(Color::Bt709Limited(Transfer::Bt709))
                }
            ),
            Ok(true)
        );
    }
    codec.wait_for_frames(2);
    close(&mut source).unwrap();
    input.stop(stop.clone()).unwrap();
    let result = worker.close_blocking().unwrap();
    assert_eq!(result.source.as_ref().unwrap().state, SourceState::Saved);
    assert!(result.status.error.is_none());
    assert_eq!(codec.trace.lock().unwrap().pixels, vec![40, 41, 42]);
    assert_eq!(codec.trace.lock().unwrap().dropped, 1);
    assert_eq!(
        (
            shared.stops.load(Ordering::Acquire),
            shared.drains.load(Ordering::Acquire)
        ),
        (1, 1)
    );
    assert!(!occupied.load(Ordering::Acquire));
    let report = archive
        .finish(
            &recording,
            &Completion {
                format_version: 1,
                recording_id: recording.recording_id,
                participant_id: recording.participant_id,
                finished_at: "2026-11-12T00:00:01.000Z".into(),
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
    // The archive contract is serialized JSON. Compare the complete metadata
    // after that boundary, rather than assuming bit-identical f64 parsing.
    let persisted: localtake_native_core::originals::Track =
        serde_json::from_slice(&serde_json::to_vec(&track).unwrap()).unwrap();
    assert_eq!(report.tracks[0], persisted);
    drop(archive);
    let reopened = Archive::open(root.path())
        .unwrap()
        .scan(recording.recording_id, recording.participant_id)
        .unwrap();
    assert!(reopened.complete, "{:?}", reopened.issues);
    assert_eq!(
        (reopened.tracks[0].width, reopened.tracks[0].height),
        (Some(16), Some(32))
    );
    assert_eq!(reopened.tracks[0].clock, persisted.clock);
    assert_eq!(reopened.tracks[0].settings, track.settings);
    assert_eq!(reopened.segments, report.segments);
}
