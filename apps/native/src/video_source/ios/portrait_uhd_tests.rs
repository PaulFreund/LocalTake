//! Full-size NV12/source/archive exercise; SDK callbacks and AVC are synthetic.
use super::*;
fn uhd_settings() -> Settings {
    Settings {
        width: 2160,
        height: 3840,
        rate_num: 30,
        rate_den: 1,
        bitrate: 50_000_000,
    }
}
struct UhdSdk(Sdk);
impl Registration for UhdSdk {
    fn prepare(&mut self, id: &str, layout: Layout, callback: Callback) -> Result<()> {
        assert_eq!(id, "private-portrait-fixture");
        assert_eq!(
            (layout.width, layout.height, layout.bytes),
            (2160, 3840, 12_441_600)
        );
        *self.0.0.callback.lock().unwrap() = Some(callback);
        self.0.0.prepared.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn check(&mut self) -> Result<()> {
        self.0.check()
    }
    fn start(&mut self) -> Result<()> {
        self.0.start()
    }
    fn stop(&mut self) -> Result<()> {
        self.0.stop()
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.0.detach_and_drain()
    }
}
#[test]
fn uhd_portrait_original_keeps_full_geometry_clock_and_saved_archive() {
    let (plan, start, stop) = macos::original_tests::plans_with_span(800, 100);
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let spec = Spec {
        participant_name: "Synthetic portrait".into(),
        label: "Kamera 1".into(),
        settings: uhd_settings(),
    };
    let (recording, track) = video_worker::ios_camera::metadata(&plan, &spec);
    assert_eq!((track.width, track.height), (Some(2160), Some(3840)));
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
    let factory =
        camera.original_scoped_with(occupied.clone(), move |_| UhdSdk(Sdk(sdk.clone())), None);
    let (mut source, state) = factory(plan.clone(), uhd_settings(), input.clone()).unwrap();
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
                    assert_eq!(out.len(), 12_441_600);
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
        (Some(2160), Some(3840))
    );
    assert_eq!(reopened.tracks[0].clock, persisted.clock);
    assert_eq!(reopened.tracks[0].settings, track.settings);
    assert_eq!(reopened.segments, report.segments);
}
