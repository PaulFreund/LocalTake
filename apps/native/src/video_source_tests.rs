use super::*;
use localtake_native_core::{RecorderTake, SessionClock, originals::Archive};
use uuid::Uuid;

#[test]
fn camera_jfif_gray_roundtrip_through_actual_color_route_and_preview_keeps_srgb() {
    // The production C kernel was independently checked byte-for-byte against
    // this same portable route. This test composes that arithmetic with the
    // actual thumbnail, rather than comparing two copies of its transfer LUT.
    let s = Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    };
    android_format::prepare();
    let mut maximum = 0_u8;
    for gray in 0..=255_u8 {
        let mut bytes = vec![gray; 16 * 16];
        bytes.extend(vec![128; 16 * 16 / 2]);
        android_format::route(android_format::CAMERA_JFIF, true)
            .unwrap()
            .apply(s, &mut bytes)
            .unwrap();
        let encoded = bytes.clone();
        let frame =
            crate::preview::thumbnail(s, Color::Bt709Limited(Transfer::Bt709), 0, &bytes).unwrap();
        maximum = maximum.max(frame.rgb[0].abs_diff(gray));
        assert!(
            frame.rgb.iter().all(|v| v.abs_diff(gray) <= 2),
            "sRGB gray={gray} -> {}",
            frame.rgb[0]
        );
        assert_eq!(bytes, encoded);
    }
    eprintln!("camera JFIF -> BT709 limited -> preview sRGB: 256 grays, maximum error {maximum}");
}

#[derive(Default)]
struct Observation {
    frames: Mutex<Vec<u64>>,
    closed: std::sync::atomic::AtomicBool,
}
impl Observer for Observation {
    fn frame(&self, settings: Settings, _: Color, at_us: u64, bytes: &[u8]) {
        assert_eq!(bytes.len(), settings.frame_bytes().unwrap());
        self.frames.lock().unwrap().push(at_us);
    }
    fn close(&self) {
        self.closed
            .store(true, std::sync::atomic::Ordering::Release);
    }
}
fn live_control(settings: Settings) -> Control {
    Control {
        mailbox: Arc::new(Mailbox::default()),
        plan: Capture::Live(Instant::now()),
        settings,
        updates: watch::channel(State::Preparing).0,
    }
}
#[test]
fn provider_notifications_and_stop_wake_prepared_waits_without_a_timer() {
    use std::sync::mpsc;
    for stop in [false, true] {
        let control = live_control(settings());
        let generation = control.generation();
        let waiting = control.clone();
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            tx.send(waiting.wait_change(generation)).unwrap();
        });
        // Signal may precede the actual wait: no lost notification.
        if stop {
            control.stop();
        } else {
            control.wake();
        }
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), !stop);
        worker.join().unwrap();
    }
}
#[test]
fn explicit_start_changes_the_provider_generation_and_can_be_taken_once() {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (source, _) = Source::spawn_live(Instant::now(), settings(), move |control| {
        assert!(control.prepared());
        let generation = control.generation();
        ready_tx.send(()).unwrap();
        assert!(control.wait_change(generation));
        assert!(matches!(
            control.take_capture(),
            Some(CaptureStart::Live(_))
        ));
        assert!(control.take_capture().is_none());
        started_tx.send(()).unwrap();
        Ok(())
    })
    .unwrap();
    ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    source.start_live(Arc::new(Observation::default())).unwrap();
    started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    drop(source); // actual source worker join
}
#[test]
fn live_timeline_has_no_recording_buffer_and_rejects_bad_sequences_terminally() {
    let control = live_control(settings());
    let observer = Arc::new(Observation::default());
    control.mailbox.commands.lock().unwrap().observer = Some(observer.clone());
    let bytes = vec![128; settings().frame_bytes().unwrap()];
    let mut timeline = Timeline::live(100_000, settings()).unwrap();
    timeline.set_color(Color::Bt709Limited(Transfer::Bt709));
    timeline.push(&control, 99_999, bytes.clone()).unwrap();
    timeline.push(&control, 100_000, bytes.clone()).unwrap();
    timeline.push(&control, 133_333, bytes.clone()).unwrap();
    assert!(
        timeline.pending.is_none(),
        "no original lookahead allocation in live-only mode"
    );
    assert_eq!(*observer.frames.lock().unwrap(), vec![100_000, 133_333]);
    assert_eq!(
        timeline.push(&control, 133_333, bytes.clone()),
        Err(Error::Timestamp)
    );
    assert_eq!(
        timeline.push(&control, 166_666, bytes.clone()),
        Err(Error::Timestamp)
    );
    assert_eq!(timeline.finish(&control), Err(Error::Timestamp));
    // Live may skip pictures under load (TASK-0261): a gap of several frame
    // intervals is ordered normally, beyond one second it stays terminal.
    let mut skipped = Timeline::live(100_000, settings()).unwrap();
    skipped.push(&control, 100_000, bytes.clone()).unwrap();
    skipped.push(&control, 200_000, bytes.clone()).unwrap();
    skipped.push(&control, 1_200_000, bytes.clone()).unwrap();
    for (at, b, error) in [
        (1_100_001, bytes.clone(), Error::Timestamp),
        (133_333, vec![0; 3], Error::Input),
        (9_007_199_254_740_992, bytes.clone(), Error::Timestamp),
    ] {
        let mut t = Timeline::live(100_000, settings()).unwrap();
        t.push(&control, 100_000, bytes.clone()).unwrap();
        assert_eq!(t.push(&control, at, b), Err(error));
        assert_eq!(t.finish(&control), Err(error));
    }
    let mut foreign = live_control(settings());
    foreign.settings.bitrate += 1;
    let mut t = Timeline::live(0, settings()).unwrap();
    assert_eq!(t.push(&foreign, 1, bytes), Err(Error::Input));
    assert!(Timeline::live(9_007_199_254_740_992, settings()).is_err());
}
#[tokio::test(flavor = "current_thread")]
async fn live_source_requires_explicit_distinct_start_and_stops_observer_before_actual_join() {
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let held = gate.clone();
    let (mut source, mut state) = Source::spawn_live(Instant::now(), settings(), move |control| {
        assert!(control.prepared());
        let Some(CaptureStart::Live(at)) = control.wait_capture() else {
            return Ok(());
        };
        let mut timeline = Timeline::live(at, control.settings)?;
        timeline.push(
            &control,
            at,
            vec![128; control.settings.frame_bytes().unwrap()],
        )?;
        control.wait_until(Instant::now() + Duration::from_secs(3600));
        let mut released = held.0.lock().unwrap();
        while !*released {
            released = held.1.wait(released).unwrap();
        }
        timeline.finish(&control)
    })
    .unwrap();
    state.wait_for(|s| *s == State::Prepared).await.unwrap();
    let observer = Arc::new(Observation::default());
    assert_eq!(source.observe(observer.clone()), Err(Error::Input));
    let (_, start) = plans();
    assert_eq!(source.start(start()), Err(Error::Input));
    assert!(observer.frames.lock().unwrap().is_empty());
    source.start_live(observer.clone()).unwrap();
    assert_eq!(source.start_live(observer.clone()), Err(Error::Input));
    tokio::time::timeout(Duration::from_secs(3), async {
        while observer.frames.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let blocked = tokio::time::timeout(Duration::from_millis(15), source.close())
        .await
        .is_err();
    let retired = observer.closed.load(std::sync::atomic::Ordering::Acquire);
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    source.close().await.unwrap();
    assert!(blocked && retired);
    assert_eq!(*state.borrow(), State::Ended(Ok(())));
    assert_eq!(source.start_live(observer), Err(Error::Input));
}
#[test]
fn live_source_invalid_inputs_never_spawn_and_stopped_preparation_cannot_publish_ready() {
    assert!(matches!(
        Source::spawn_live(
            Instant::now() + Duration::from_secs(1),
            settings(),
            |_| panic!("must not spawn")
        ),
        Err(Error::Timestamp)
    ));
    let mut invalid = settings();
    invalid.rate_num = 0;
    assert!(matches!(
        Source::spawn_live(Instant::now(), invalid, |_| panic!("must not spawn")),
        Err(Error::Input)
    ));
    let control = live_control(settings());
    control.stop();
    assert!(!control.prepared());
    assert_eq!(*control.updates.borrow(), State::Preparing);
    assert!(control.wait_capture().is_none());
}

#[test]
fn camera_permission_has_no_default_and_rejects_invalid_private_ids() {
    for id in [String::new(), "a\0b".into(), "x".repeat(4097)] {
        assert!(matches!(Camera::selected(id), Err(Error::Input)));
    }
    // Obtaining a factory has no side effects; the ID never enters diagnostics.
    let _factory = Camera::selected("synthetic-private-camera-ÄΩ".into())
        .unwrap()
        .factory();
}
#[test]
fn device_clock_preserves_room_origin_and_rejects_unmeasured_time() {
    let origin = Instant::now();
    let before = origin + Duration::from_millis(100);
    let clock = DeviceClock::new(
        origin,
        before,
        10_000_000,
        before + Duration::from_millis(2),
    )
    .unwrap();
    assert_eq!(clock.local_us(10_200_000, 130_000), Ok(121_000));
    assert_eq!(clock.local_us(9_900_000, 100_000), Ok(91_000));
    assert_eq!(clock.local_us(12_000_000, 110_000), Err(Error::Timestamp));
    assert_eq!(clock.local_us(10_000_000, 1_101_001), Err(Error::Timestamp));
    assert_eq!(clock.local_us(0, 100_000), Err(Error::Timestamp));
    assert!(DeviceClock::new(origin, before, -1, before).is_err());
    assert!(DeviceClock::new(origin, before, 10, before + Duration::from_micros(5001)).is_err());
    assert!(DeviceClock::new(origin, before, 10, before - Duration::from_micros(1)).is_err());
    assert!(DeviceClock::new(origin, origin - Duration::from_micros(1), 10, before).is_err());
}
fn plans() -> (PreparedTake, impl FnOnce() -> StartedTake) {
    let mut clock = SessionClock::new();
    clock.welcome("synthetic-source-clock");
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(2));
        let now = clock.now_ms();
        let t1 = clock.probe(now).unwrap();
        assert!(clock.accept(
            t1,
            now + 500.1,
            now + 500.1,
            now + 0.2,
            "synthetic-source-clock"
        ));
    }
    std::thread::sleep(Duration::from_millis(1));
    let participant = Uuid::new_v4();
    let mut take: RecorderTake = serde_json::from_value(serde_json::json!({"id":Uuid::new_v4(),"commandId":Uuid::new_v4(),"createdAt":"2026-11-03T12:00:00Z","phase":"preparing","participants":[participant],"ready":[]})).unwrap();
    let prepared = clock
        .prepare_take(Uuid::new_v4(), participant, take.clone())
        .unwrap();
    let start_plan = prepared.clone();
    // Issue the synthetic start only after encoder/source preparation. Planning
    // it beforehand races the production late-start guard under parallel load.
    (prepared, move || {
        take.phase = "recording".into();
        take.ready.push(participant);
        take.start_at = Some(clock.now_ms() + 1500.);
        start_plan.start(&take, &clock).unwrap()
    })
}
fn settings() -> Settings {
    Settings {
        width: 320,
        height: 180,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}

#[cfg(windows)]
#[tokio::test(flavor = "current_thread")]
async fn source_start_is_bound_waits_are_woken_and_cancelled_close_keeps_real_owner() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (plan, start) = plans();
    let (mut worker, frames, mut worker_state) = video_worker::Worker::spawn(
        archive.clone(),
        plan.clone(),
        video_worker::Spec {
            participant_name: "Synthetic source test".into(),
            label: "Synthetic".into(),
            settings: settings(),
        },
    )
    .unwrap();
    tokio::time::timeout(
        Duration::from_secs(10),
        worker_state.wait_for(|s| s.state != video_worker::State::Preparing),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(worker_state.borrow().state, video_worker::State::Prepared);
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let held = gate.clone();
    let owner = archive.clone();
    let (observed, mut observation) = watch::channel(false);
    let (mut source, mut state) = Source::spawn(plan, settings(), frames, move |control| {
        control.prepared();
        let Some(_start) = control.wait_start() else {
            return Ok(());
        };
        let generation = control.generation();
        control.wake();
        assert_eq!(
            control.wait_event(generation, Instant::now() + Duration::from_secs(1)),
            Ok(true)
        );
        observed.send_replace(true);
        // A stop wakes a provider even while its nominal next frame is hours away.
        assert!(!control.wait_until(Instant::now() + Duration::from_secs(3600)));
        let mut released = held.0.lock().unwrap();
        while !*released {
            released = held.1.wait(released).unwrap();
        }
        drop(owner);
        Ok(())
    })
    .unwrap();
    tokio::time::timeout(
        Duration::from_secs(5),
        state.wait_for(|s| *s == State::Prepared),
    )
    .await
    .unwrap()
    .unwrap();
    let (_, foreign) = plans();
    let foreign = foreign();
    let start = start();
    let preview = Arc::new(Observation::default());
    source.observe(preview.clone()).unwrap();
    assert_eq!(source.observe(preview.clone()), Err(Error::Input));
    assert_eq!(source.start(foreign), Err(Error::Input));
    source.start(start.clone()).unwrap();
    assert_eq!(source.observe(preview.clone()), Err(Error::Input));
    assert_eq!(source.start(start), Err(Error::Input));
    observation.wait_for(|s| *s).await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(10), source.close())
            .await
            .is_err()
    );
    assert!(
        preview.closed.load(std::sync::atomic::Ordering::Acquire),
        "preview retires while source join is still held"
    );
    worker.close().await.unwrap();
    drop(worker);
    drop(archive);
    assert!(matches!(
        Archive::open(root.path()),
        Err(localtake_native_core::originals::OriginalError::Busy)
    ));
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    source.close().await.unwrap();
    drop(source);
    assert_eq!(*state.borrow(), State::Ended(Ok(())));
    assert!(Archive::open(root.path()).is_ok());
}

#[cfg(windows)]
#[tokio::test(flavor = "current_thread")]
async fn timestamp_regressions_and_missing_frames_cannot_turn_into_success() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (plan, start) = plans();
    let (mut worker, frames, mut worker_state) = video_worker::Worker::spawn(
        archive,
        plan.clone(),
        video_worker::Spec {
            participant_name: "Synthetic timing test".into(),
            label: "Synthetic".into(),
            settings: settings(),
        },
    )
    .unwrap();
    tokio::time::timeout(
        Duration::from_secs(10),
        worker_state.wait_for(|s| s.state != video_worker::State::Preparing),
    )
    .await
    .unwrap()
    .unwrap();
    let start_frames = frames.clone();
    let (mut source, mut state) = Source::spawn(plan, settings(), frames, move |control| {
        control.prepared();
        let test_start = control.wait_start().unwrap();
        let at = (test_start.local_start_ms() * 1000.).round() as u64;
        let bytes = vec![128; settings().frame_bytes().unwrap()];
        let mut timeline = Timeline::new(&test_start, settings())?;
        timeline.push(&control, at - 1, bytes.clone())?;
        assert!(timeline.pending.is_none());
        timeline.push(&control, at, bytes.clone())?;
        for next in [at, at - 1, at + 100_000] {
            // Before-start frames are ignored; duplicates and a missing interval fail.
            if next >= at {
                assert_eq!(
                    timeline.push(&control, next, bytes.clone()),
                    Err(Error::Timestamp)
                );
            }
        }
        assert_eq!(
            timeline.push(&control, at + 33_333, vec![]),
            Err(Error::Input)
        );
        timeline.push(&control, at + 33_333, bytes)?;
        assert_eq!(timeline.pending.as_ref().unwrap().0, at + 33_333);
        // Intentional failure: only the accepted prefix is safe to retain.
        Err(Error::Timestamp)
    })
    .unwrap();
    tokio::time::timeout(
        Duration::from_secs(5),
        state.wait_for(|s| *s == State::Prepared),
    )
    .await
    .unwrap()
    .unwrap();
    let preview = Arc::new(Observation::default());
    source.observe(preview.clone()).unwrap();
    let start = start();
    start_frames.start(start.clone()).unwrap();
    let first_us = (start.local_start_ms() * 1000.).round() as u64;
    source.start(start).unwrap();
    state
        .wait_for(|s| matches!(s, State::Ended(_)))
        .await
        .unwrap();
    assert_eq!(source.close().await, Err(Error::Timestamp));
    // The picture before the start is shown (live/preview), never recorded.
    assert_eq!(
        *preview.frames.lock().unwrap(),
        vec![first_us - 1, first_us, first_us + 33_333]
    );
    assert!(preview.closed.load(std::sync::atomic::Ordering::Acquire));
    let outcome = worker.close().await.unwrap();
    assert_eq!(outcome.status.frames, 1, "{:?}", outcome.status);
    assert_eq!(outcome.status.state, video_worker::State::Partial);
    assert!(outcome.report.is_some_and(|r| !r.complete));
}
