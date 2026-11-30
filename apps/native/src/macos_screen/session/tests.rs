//! Child of the existing source tests: uses its exact fake SDK/clock/pool.
//! The production coordinator, Source, live Worker and both reapers are real.
#[path = "../controller/tests.rs"]
mod controller;
use super::*;
use crate::{
    macos_screen::session::{Handle, Reason, Session, Status},
    video_encoder::{self, macos::screen::session_fixture::Factory},
};
use localtake_native_core::live::Screen;

fn screen() -> Screen {
    let screen = Screen::default();
    screen.set_enabled(true);
    screen
}
fn prepare(p: &Arc<Probe>, screen: Screen, factory: Factory) -> Session<Fake> {
    let probe = p.clone();
    Session::prepare_with(
        move || Ok(Fake(probe, Rc::new(()))),
        screen,
        plan(),
        settings(),
        p.origin,
        &[AtomicUsize::new(0), AtomicUsize::new(0)],
        move || factory.create(),
    )
    .unwrap()
}
fn setup() -> (Session<Fake>, Arc<Probe>, Screen, Factory) {
    let p = Probe::new(Instant::now() - Duration::from_secs(2));
    let screen = screen();
    let factory = Factory::new(settings());
    (
        prepare(&p, screen.clone(), factory.clone()),
        p,
        screen,
        factory,
    )
}
fn capture(session: &mut Session<Fake>) {
    wait(|| session.progress().source == Progress::Running);
}
fn live(session: &mut Session<Fake>, p: &Probe) {
    session.start().unwrap();
    capture(session);
    // Live callback admission may reject transient pool contention. Keep the
    // real bounded injector and its drop count; wait for one accepted picture.
    wait(|| p.emit([0, 0, 255, 255], Color::Srgb));
    wait(|| session.progress().progress() == Progress::Running);
}
fn ended(session: &mut Session<Fake>) -> Status {
    let mut status = session.progress();
    wait(|| {
        status = session.progress();
        matches!(status.progress(), Progress::Ended(_))
    });
    status
}
fn handle_ended(handle: &Handle) -> Status {
    let mut status = handle.progress();
    wait(|| {
        status = handle.progress();
        matches!(status.progress(), Progress::Ended(_))
    });
    status
}
fn ok(status: &Status) {
    assert_eq!(status.progress(), Progress::Ended(Ok(())));
    assert_eq!(status.source, Progress::Ended(Ok(())));
    assert_eq!(status.encoder, Progress::Ended(Ok(())));
    assert!(status.source_worker_joined);
}

#[test]
fn prepare_and_progress_never_implicitly_start_capture_or_codec() {
    let (mut s, p, screen, f) = setup();
    for _ in 0..10 {
        let status = s.progress();
        assert_eq!(status.progress(), Progress::Prepared);
        assert_eq!(status.source, Progress::Prepared);
        assert_eq!(status.encoder, Progress::Prepared);
        assert_eq!(status.stats.admitted, 0);
        assert_eq!(status.stats.packets, 0);
    }
    assert_eq!(p.starts.load(Ordering::Acquire), 0);
    assert_eq!(f.creates(), 0);
    assert!(!screen.state().active);
    s.stop();
    ok(&ended(&mut s));
    assert_eq!(p.disposed.load(Ordering::Acquire), 1);
    assert_eq!(f.creates(), 0);
}
#[test]
fn actual_source_converter_and_non_send_codec_share_exact_origin_and_profile() {
    let (mut s, p, screen, f) = setup();
    live(&mut s, &p);
    let status = s.progress();
    let last = status.stats.last.unwrap();
    assert_eq!(last.sequence, 1);
    assert_eq!(last.meta.pts, last.timing.source());
    assert_eq!(
        last.meta.duration,
        Time {
            value: 1,
            scale: 30,
            flags: 1,
            epoch: 0
        }
    );
    assert_eq!(last.meta.display_time, Some(9_007_199_254_740_993));
    assert_eq!(
        last.capture_us,
        (last.timing.local_bounds_ns().0
            + (last.timing.local_bounds_ns().1 - last.timing.local_bounds_ns().0) / 2)
            / 1000
    );
    let inputs = f.inputs();
    assert!(inputs.len() >= 2); // discarded probe and actual frame
    assert_eq!(inputs[1].2.len(), 384);
    assert!(inputs[1].2[..256].iter().all(|v| *v == 63));
    assert!(screen.state().active);
    s.stop();
    ok(&ended(&mut s));
    assert!(!screen.state().active);
    let threads = f.threads();
    assert!(!threads.is_empty());
    assert!(threads.iter().all(|id| *id != p.main && *id == threads[0]));
    assert_eq!(f.creates(), 1);
    assert_eq!(f.drops(), 1);
}
#[test]
fn running_requires_both_capture_and_real_codec_output() {
    let (mut s, p, _, f) = setup();
    s.start().unwrap();
    capture(&mut s);
    let status = s.progress();
    assert_eq!(status.progress(), Progress::Starting);
    assert_eq!(status.source, Progress::Running);
    assert_eq!(status.encoder, Progress::Prepared);
    assert_eq!(f.creates(), 0);
    assert!(p.emit([0, 0, 0, 255], Color::Srgb));
    wait(|| s.progress().progress() == Progress::Running);
    assert_eq!(s.start(), Err(Error::State));
    s.stop();
    ok(&ended(&mut s));
}
#[test]
fn stop_after_queued_start_prevents_sdk_start_and_is_idempotent() {
    let (mut s, p, _, f) = setup();
    s.start().unwrap();
    let handle = s.handle();
    handle.stop();
    handle.stop();
    s.stop();
    ok(&ended(&mut s));
    assert_eq!(p.starts.load(Ordering::Acquire), 0);
    assert_eq!(f.creates(), 0);
    assert_eq!(s.start(), Err(Error::State));
    assert_eq!(handle.progress().reason, Some(Reason::Requested));
}
#[test]
fn shared_handle_can_stop_from_another_thread_without_moving_sdk_owner() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Handle>();
    let (mut s, p, _, _) = setup();
    s.start().unwrap();
    capture(&mut s);
    let handle = s.handle();
    thread::spawn(move || {
        handle.stop();
        assert_eq!(handle.progress().progress(), Progress::Closing);
    })
    .join()
    .unwrap();
    assert_eq!(p.stops.load(Ordering::Acquire), 0);
    s.progress();
    ok(&ended(&mut s));
    assert_eq!(p.stops.load(Ordering::Acquire), 1);
}
#[test]
fn asynchronous_factory_failure_stops_static_capture_without_another_frame() {
    let (mut s, p, screen, f) = setup();
    f.fail_factory();
    s.start().unwrap();
    capture(&mut s);
    wait(|| p.emit([0, 0, 0, 255], Color::Srgb));
    let status = ended(&mut s);
    assert_eq!(
        status.progress(),
        Progress::Ended(Err(Error::Codec(video_encoder::Error::Platform(
            "synthetic factory",
            -19
        ))))
    );
    assert_eq!(status.source, Progress::Ended(Ok(())));
    assert_eq!(status.reason, Some(Reason::Encoder));
    assert_eq!(p.stops.load(Ordering::Acquire), 1);
    assert_eq!(p.disposed.load(Ordering::Acquire), 1);
    assert!(!screen.state().active);
}
#[test]
fn asynchronous_encode_failure_stops_capture_and_preserves_the_codec_error() {
    let (mut s, p, screen, f) = setup();
    live(&mut s, &p);
    f.fail_encode();
    // Held output exercises the asynchronous failure with no second source callback.
    let status = ended(&mut s);
    assert_eq!(
        status.encoder,
        Progress::Ended(Err(Error::Codec(video_encoder::Error::Platform(
            "synthetic encode",
            -17
        ))))
    );
    assert_eq!(status.progress(), status.encoder);
    assert_eq!(p.stops.load(Ordering::Acquire), 1);
    assert!(!screen.state().active);
}
#[test]
fn revoked_and_reenabled_consent_cannot_restart_the_old_attempt() {
    let (mut s, p, screen, _) = setup();
    live(&mut s, &p);
    screen.set_enabled(false);
    screen.set_enabled(true);
    let status = ended(&mut s);
    ok(&status);
    assert_eq!(status.reason, Some(Reason::ConsentChanged));
    assert_eq!(s.start(), Err(Error::State));
    assert!(!p.emit([0, 0, 0, 255], Color::Srgb));
    assert!(screen.capture_revision().is_some());
}
#[test]
fn consent_revoked_before_explicit_start_records_failure_and_retires_both() {
    let (mut s, p, screen, f) = setup();
    screen.set_enabled(false);
    assert_eq!(s.start(), Err(Error::State));
    let status = ended(&mut s);
    assert_eq!(status.progress(), Progress::Ended(Err(Error::State)));
    assert_eq!(status.start_error, Some(Error::State));
    assert_eq!(p.starts.load(Ordering::Acquire), 0);
    assert_eq!(f.creates(), 0);
}
#[test]
fn sdk_stop_waits_for_unresolved_start_while_encoder_already_ended() {
    let (mut s, p, _, f) = setup();
    p.hold_start.store(true, Ordering::Release);
    s.start().unwrap();
    assert_eq!(s.progress().source, Progress::Starting);
    s.stop();
    wait(|| s.progress().source_worker_joined);
    wait(|| matches!(s.progress().encoder, Progress::Ended(_)));
    let status = s.progress();
    assert_eq!(status.progress(), Progress::Closing);
    assert_eq!(status.encoder, Progress::Ended(Ok(())));
    assert_eq!(p.stops.load(Ordering::Acquire), 0);
    assert_eq!(p.disposed.load(Ordering::Acquire), 0);
    assert_eq!(f.creates(), 0);
    p.finish_start();
    p.hold_start.store(false, Ordering::Release);
    ok(&ended(&mut s));
    assert_eq!(p.stops.load(Ordering::Acquire), 1);
}
#[test]
fn native_done_and_source_join_do_not_replace_actual_selection_retirement() {
    let (mut s, p, _, _) = setup();
    s.start().unwrap();
    capture(&mut s);
    p.hold_retire.store(true, Ordering::Release);
    s.stop();
    wait(|| s.progress().source_worker_joined);
    wait(|| matches!(s.progress().encoder, Progress::Ended(_)));
    assert!(p.shared.lock().closed);
    assert_eq!(s.progress().progress(), Progress::Closing);
    assert_eq!(p.disposed.load(Ordering::Acquire), 0);
    p.retire();
    ok(&ended(&mut s));
}
#[test]
fn codec_destructor_blocks_encoder_end_without_blocking_main_stop() {
    let (mut s, p, screen, f) = setup();
    live(&mut s, &p);
    let block = f.block_drop();
    let before = Instant::now();
    s.stop();
    assert!(before.elapsed() < Duration::from_secs(1));
    wait(|| block.entered());
    wait(|| matches!(s.progress().source, Progress::Ended(_)));
    let status = s.progress();
    assert_eq!(status.encoder, Progress::Closing);
    assert_eq!(status.progress(), Progress::Closing);
    assert!(!screen.state().active);
    block.open();
    ok(&ended(&mut s));
}
#[test]
fn failed_native_stop_is_retained_even_after_codec_and_source_worker_join() {
    let (mut s, p, _, _) = setup();
    live(&mut s, &p);
    p.stop_error.store(true, Ordering::Release);
    s.stop();
    wait(|| s.progress().source_worker_joined);
    wait(|| matches!(s.progress().encoder, Progress::Ended(_)));
    assert_eq!(s.progress().progress(), Progress::Retained(Error::Platform));
    assert_eq!(p.disposed.load(Ordering::Acquire), 0);
    let handle = s.handle();
    drop(s);
    assert_eq!(
        handle.progress().progress(),
        Progress::Retained(Error::Platform)
    );
}
#[test]
fn independent_source_and_finish_errors_both_survive_summary_and_actual_joins() {
    let (mut s, p, _, f) = setup();
    live(&mut s, &p);
    f.fail_finish();
    p.shared.fail(Error::Platform);
    let status = ended(&mut s);
    assert_eq!(status.source, Progress::Ended(Err(Error::Platform)));
    assert_eq!(
        status.encoder,
        Progress::Ended(Err(Error::Codec(video_encoder::Error::Platform(
            "synthetic complete",
            -8
        ))))
    );
    assert_eq!(status.progress(), Progress::Ended(Err(Error::Platform)));
    assert!(status.source_worker_joined);
}
#[test]
fn dropped_main_session_keeps_join_and_native_completion_observable() {
    let (mut s, p, screen, f) = setup();
    let block = f.block_encode(2);
    s.start().unwrap();
    capture(&mut s);
    assert!(p.emit([0, 0, 0, 255], Color::Srgb));
    wait(|| block.entered());
    let handle = s.handle();
    let before = Instant::now();
    drop(s);
    assert!(before.elapsed() < Duration::from_secs(1));
    assert_eq!(handle.progress().progress(), Progress::Closing);
    assert!(!screen.state().active);
    block.open();
    ok(&handle_ended(&handle));
    assert_eq!(f.drops(), 1);
    assert_eq!(p.disposed.load(Ordering::Acquire), 1);
}
#[test]
fn stale_session_handle_cannot_close_replacement_publisher_at_same_revision() {
    let (mut s, p, screen, f) = setup();
    live(&mut s, &p);
    s.stop();
    ok(&ended(&mut s));
    let old = s.handle();
    drop(s);
    let mut replacement = screen
        .source_at_revision(screen.capture_revision().unwrap(), &f.avcc())
        .unwrap();
    replacement.frame(1, true, &[0, 0, 0, 2, 0x65, 0x80]);
    assert!(screen.state().active);
    old.stop();
    ok(&old.progress());
    assert!(screen.state().active);
    drop(old);
    assert!(screen.state().active);
    replacement.stopper().close();
}
#[test]
fn encoder_budget_failure_rolls_back_prepared_source_without_starting_sdk() {
    let p = Probe::new(Instant::now());
    let screen = screen();
    let factory = Factory::new(settings());
    let probe = p.clone();
    let budgets = [AtomicUsize::new(0), AtomicUsize::new(MAX_GUARDS)];
    let result = Session::prepare_with(
        move || Ok(Fake(probe, Rc::new(()))),
        screen,
        plan(),
        settings(),
        p.origin,
        &budgets,
        move || factory.create(),
    );
    assert!(matches!(result, Err(Error::Limit)));
    assert_eq!(p.starts.load(Ordering::Acquire), 0);
    assert!(p.shared.retired.load(Ordering::Acquire));
    assert_eq!(p.disposed.load(Ordering::Acquire), 1);
    assert_eq!(budgets[0].load(Ordering::Acquire), 1);
    assert_eq!(budgets[1].load(Ordering::Acquire), MAX_GUARDS);
}
#[test]
fn disabled_consent_and_invalid_profile_fail_before_driver_or_codec_factory() {
    let p = Probe::new(Instant::now());
    let called = AtomicUsize::new(0);
    let disabled = Screen::default();
    let factory = Factory::new(settings());
    let clone = factory.clone();
    let result = Session::prepare_with(
        || {
            called.fetch_add(1, Ordering::AcqRel);
            Ok(Fake(p.clone(), Rc::new(())))
        },
        disabled,
        plan(),
        settings(),
        p.origin,
        &[AtomicUsize::new(0), AtomicUsize::new(0)],
        move || clone.create(),
    );
    assert!(matches!(result, Err(Error::State)));
    let clone = factory.clone();
    let result = Session::prepare_with(
        || {
            called.fetch_add(1, Ordering::AcqRel);
            Ok(Fake(p.clone(), Rc::new(())))
        },
        screen(),
        plan(),
        Settings {
            width: 18,
            ..settings()
        },
        p.origin,
        &[AtomicUsize::new(0), AtomicUsize::new(0)],
        move || clone.create(),
    );
    assert!(matches!(result, Err(Error::Format)));
    assert_eq!(called.load(Ordering::Acquire), 0);
    assert_eq!(factory.creates(), 0);
}
