//! Actual source deadlines/joins; structural codec fixture, no real SDK.
use super::*;
fn assert_intervals(h: &H) -> u64 {
    let inputs = h.b.factory.inputs();
    let frames = &inputs[1..];
    assert!(!frames.is_empty());
    for f in frames {
        assert!((1..=500_000).contains(&f.0.duration_us));
    }
    for pair in frames.windows(2) {
        assert_eq!(
            pair[0].0.timestamp_us + u64::from(pair[0].0.duration_us),
            pair[1].0.timestamp_us
        );
    }
    let last = frames.last().unwrap().0;
    assert_eq!(
        last.timestamp_us + u64::from(last.duration_us),
        (h.b.stop.local_stop_ms() * 1000.).round() as u64
    );
    frames.len() as u64
}
#[test]
fn long_static_original_is_periodic_bounded_and_segmented_after_real_joins() {
    let mut h = H::new(4600);
    h.begin();
    h.emit(10);
    h.control.stop_original(h.b.stop.clone()).unwrap();
    assert!(!h.p.shared.pool.frame_status(1).unwrap()); // Idle grants no image.
    wait(|| {
        h.source.progress();
        h.b.factory.inputs().len() >= 3
    });
    assert!(!h.control.worker_joined());
    assert_eq!(h.p.starts.load(Ordering::Acquire), 1);
    assert_eq!(end(&mut h.source), Ok(()));
    let frames = assert_intervals(&h);
    let inputs = h.b.factory.inputs();
    for f in &inputs[2..] {
        assert_eq!(f.2, inputs[1].2);
    }
    let keys: Vec<_> = inputs[1..]
        .iter()
        .filter(|f| f.1)
        .map(|f| f.0.timestamp_us)
        .collect();
    assert_eq!(
        keys,
        vec![
            inputs[1].0.timestamp_us,
            inputs[1].0.timestamp_us + 2_000_000,
            inputs[1].0.timestamp_us + 4_000_000
        ]
    );
    let report = h.b.finish(true, frames);
    assert!(report.segments.len() >= 3);
    assert_eq!(h.p.disposed.load(Ordering::Acquire), 1);
    let H { source, b, .. } = h;
    drop(source);
    let Basic {
        worker,
        archive,
        root,
        recording,
        ..
    } = b;
    drop(worker);
    drop(archive);
    let again = Archive::open(root.path())
        .unwrap()
        .scan(recording.recording_id, recording.participant_id)
        .unwrap();
    assert!(again.complete);
    assert_eq!(again.segments, report.segments);
}
#[test]
fn next_real_capture_replaces_held_pixels_without_a_presentation_gap() {
    let mut h = H::new(1500);
    h.begin();
    h.emit(10);
    wait(|| {
        h.source.progress();
        h.b.factory.inputs().len() >= 2
    });
    h.emit(200);
    assert_eq!(h.stopped(), Ok(()));
    let frames = assert_intervals(&h);
    let inputs = h.b.factory.inputs();
    assert!(inputs[2..].iter().any(|f| f.2 != inputs[1].2));
    h.b.finish(true, frames);
}
#[test]
fn loss_after_a_held_prefix_never_saves_the_original() {
    let mut h = H::new(2000);
    h.begin();
    h.emit(10);
    wait(|| {
        h.source.progress();
        h.b.factory.inputs().len() >= 2
    });
    h.p.shared.pool.skip();
    h.p.shared.fail(Error::Loss);
    assert!(end(&mut h.source).is_err());
    let frames = h.b.factory.inputs().len() as u64 - 1;
    assert!(frames >= 1);
    h.b.finish(false, frames);
}
#[test]
fn backdated_stop_before_an_already_presented_hold_stays_partial() {
    let mut h = H::new(180);
    h.begin();
    h.emit(10);
    wait(|| {
        h.source.progress();
        h.b.factory.inputs().len() >= 2
    });
    assert!(h.stopped_at_planned_time().is_err());
    let frames = h.b.factory.inputs().len() as u64 - 1;
    h.b.finish(false, frames);
}
#[test]
fn stop_can_cut_a_recent_transition_that_was_already_seen_live() {
    let mut h = H::new(220);
    let preview = h.control.preview();
    assert!(preview.set_enabled(true));
    h.begin();
    h.emit(10);
    wait(|| preview.take().is_some());

    // Let an acquisition after the coordinator's stop reach the live view
    // before delivering the stop command to the original source.
    let stop = h.b.stop.local_stop_ms();
    wait(|| h.b.clock.now_ms() > stop + 2.);
    h.emit(200);
    wait(|| preview.take().is_some());
    assert_eq!(h.stopped_at_planned_time(), Ok(()));

    let frames = assert_intervals(&h);
    assert_eq!(frames, 1);
    assert!(h.b.finish(true, frames).complete);
}
#[test]
fn delayed_sdk_retirement_never_extends_a_static_presentation_past_stop() {
    let mut h = H::new(1400);
    h.begin();
    h.emit(10);
    h.p.hold_retire.store(true, Ordering::Release);
    h.control.stop_original(h.b.stop.clone()).unwrap();
    wait(|| {
        h.source.progress();
        h.p.shared.lock().progress() == Progress::Ended(Ok(()))
    });
    assert!(!h.control.worker_joined());
    let before = h.b.factory.inputs().len();
    thread::sleep(Duration::from_millis(180));
    h.source.progress();
    assert_eq!(h.b.factory.inputs().len(), before);
    assert!(
        h.b.factory.inputs()[1..]
            .iter()
            .all(|f| f.0.timestamp_us + u64::from(f.0.duration_us)
                <= (h.b.stop.local_stop_ms() * 1000.).round() as u64)
    );
    h.p.hold_retire.store(false, Ordering::Release);
    h.p.retire();
    assert_eq!(end(&mut h.source), Ok(()));
    let frames = assert_intervals(&h);
    h.b.finish(true, frames);
}
