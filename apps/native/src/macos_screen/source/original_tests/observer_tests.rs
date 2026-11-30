//! Same original source/conversion, independently owned bounded live output.
use super::*;
use crate::macos_screen::{
    live::{Input as LiveInput, Worker as LiveWorker},
    source::{Observer, ObserverStatus, Sink},
    stream::{ChromaLocation, Info, LiveFrame},
};
use localtake_native_core::live::Screen;
struct Seen {
    at: u64,
    info: Info,
    bytes: Vec<u8>,
    settings: Settings,
    color: crate::video_source::Color,
    chroma: ChromaLocation,
    thread: thread::ThreadId,
}
#[derive(Default)]
struct Tap {
    seen: Mutex<Vec<Seen>>,
    closes: AtomicUsize,
    active: AtomicBool,
    error: Mutex<Option<Error>>,
    panic_frame: AtomicBool,
    panic_close: AtomicBool,
    on_frame: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    on_close: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    block: Mutex<Option<(usize, Arc<Latch>)>>,
}
struct Active<'a>(&'a AtomicBool);
impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
impl Sink for Tap {
    fn frame(&self, at: u64, frame: &LiveFrame<'_>) -> Result<()> {
        self.active.store(true, Ordering::Release);
        let _active = Active(&self.active);
        let count = {
            let mut seen = self.seen.lock().unwrap();
            seen.push(Seen {
                at,
                info: Info::from_frame(frame),
                bytes: frame.bytes().to_vec(),
                settings: frame.settings(),
                color: frame.color(),
                chroma: frame.chroma_location(),
                thread: thread::current().id(),
            });
            seen.len()
        };
        let callback = self.on_frame.lock().unwrap().clone();
        if let Some(callback) = callback {
            callback();
        }
        let block = self.block.lock().unwrap().clone();
        if let Some((at, latch)) = block {
            if at == count {
                latch.hold();
            }
        }
        assert!(
            !self.panic_frame.load(Ordering::Acquire),
            "synthetic observer frame panic"
        );
        self.error.lock().unwrap().map_or(Ok(()), Err)
    }
    fn close(&self) {
        assert!(
            !self.active.load(Ordering::Acquire),
            "close must wait for admitted callback return"
        );
        self.closes.fetch_add(1, Ordering::AcqRel);
        let callback = self.on_close.lock().unwrap().clone();
        if let Some(callback) = callback {
            callback();
        }
        assert!(
            !self.panic_close.load(Ordering::Acquire),
            "synthetic observer close panic"
        );
    }
}
fn attach(h: &mut H, sink: Arc<dyn Sink>) -> Observer {
    let observer = h.control.observe_original(sink).unwrap();
    h.b.reschedule();
    observer
}
fn live(h: &mut H, settings: Settings) -> (LiveWorker, LiveInput, Factory, Screen) {
    let screen = Screen::default();
    screen.set_enabled(true);
    let factory = Factory::new(settings);
    let create = factory.clone();
    let (worker, input) = LiveWorker::spawn_with(
        screen.clone(),
        settings,
        h.b.plan.origin(),
        &AtomicUsize::new(0),
        move || create.create(),
    )
    .unwrap();
    h.b.reschedule();
    (worker, input, factory, screen)
}
fn live_end(worker: &mut LiveWorker) -> Progress {
    worker.request_close();
    let mut result = Progress::Closing;
    wait(|| {
        result = worker.progress();
        matches!(result, Progress::Ended(_) | Progress::Retained(_))
    });
    result
}
#[test]
fn observer_registration_is_original_only_unique_and_before_authentic_start() {
    let mut h = H::new(180);
    let tap = Arc::new(Tap::default());
    let observer = attach(&mut h, tap.clone());
    assert_eq!(observer.status(), ObserverStatus::Open);
    assert!(
        h.control
            .observe_original(Arc::new(Tap::default()))
            .is_err()
    );
    h.begin();
    assert!(
        h.control
            .observe_original(Arc::new(Tap::default()))
            .is_err()
    );
    h.emit(10);
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 1);
    assert_eq!(observer.status(), ObserverStatus::Closed(Ok(())));
    let p = Probe::new(Instant::now());
    let sdk = p.clone();
    let source = Source::prepare_with(
        move || Ok(Fake(sdk, Rc::new(()))),
        plan(),
        settings(),
        p.origin,
        &AtomicUsize::new(0),
    )
    .unwrap();
    let control = source.control();
    let unused = Arc::new(Tap::default());
    assert!(control.observe_original(unused.clone()).is_err());
    assert_eq!(unused.closes.load(Ordering::Acquire), 0);
    drop(source);
    wait(|| control.worker_joined());
}
#[test]
fn observer_sees_the_same_qualified_pixels_clock_and_ordinals_as_the_original() {
    let mut h = H::new(180);
    let tap = Arc::new(Tap::default());
    let observer = attach(&mut h, tap.clone());
    h.begin();
    h.emit(10);
    h.emit(20);
    h.emit(30);
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 3);
    let seen = tap.seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    let original = h.b.factory.inputs();
    for (i, f) in seen.iter().enumerate() {
        assert_eq!(f.bytes, original[i + 1].2);
        assert_eq!(f.at, original[i + 1].0.timestamp_us);
        assert_eq!(f.at, f.info.presentation_us());
        assert_eq!(f.info.sequence(), i as u64 + 1);
        assert_eq!(f.info.meta().pts, f.info.timing().source());
        assert!(f.settings == settings());
        assert_eq!(
            f.color,
            crate::video_source::Color::Bt709Limited(crate::video_source::Transfer::Bt709)
        );
        assert_eq!(f.chroma, ChromaLocation::Center);
        assert_ne!(f.thread, thread::current().id());
        if i > 0 {
            assert_eq!(f.info.follows(&seen[i - 1].info), Ok(()));
        }
    }
    assert_eq!(tap.closes.load(Ordering::Acquire), 1);
    assert_eq!(observer.status(), ObserverStatus::Closed(Ok(())));
    assert_eq!(h.p.starts.load(Ordering::Acquire), 1);
}
#[test]
fn observer_error_closes_only_live_tap_and_original_still_saves_all_frames() {
    let mut h = H::new(180);
    let tap = Arc::new(Tap::default());
    *tap.error.lock().unwrap() = Some(Error::Color);
    let observer = attach(&mut h, tap.clone());
    h.begin();
    h.emit(10);
    h.emit(20);
    h.emit(30);
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 3);
    assert_eq!(observer.status(), ObserverStatus::Closed(Err(Error::Color)));
    assert_eq!(tap.seen.lock().unwrap().len(), 1);
    assert_eq!(tap.closes.load(Ordering::Acquire), 1);
}
#[test]
fn observer_frame_panic_is_isolated_from_durable_original() {
    let mut h = H::new(180);
    let tap = Arc::new(Tap::default());
    tap.panic_frame.store(true, Ordering::Release);
    let observer = attach(&mut h, tap.clone());
    h.begin();
    h.emit(10);
    h.emit(20);
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 2);
    assert_eq!(
        observer.status(),
        ObserverStatus::Closed(Err(Error::Worker))
    );
    assert_eq!(tap.closes.load(Ordering::Acquire), 1);
}
#[test]
fn observer_close_panic_does_not_poison_the_original_source_join() {
    let mut h = H::new(180);
    let tap = Arc::new(Tap::default());
    tap.panic_close.store(true, Ordering::Release);
    let observer = attach(&mut h, tap.clone());
    h.begin();
    h.emit(10);
    h.emit(20);
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 2);
    assert_eq!(
        observer.status(),
        ObserverStatus::Closed(Err(Error::Worker))
    );
    assert_eq!(tap.closes.load(Ordering::Acquire), 1);
}
#[test]
fn dropping_observer_before_start_keeps_original_and_forbids_rebinding() {
    let mut h = H::new(180);
    let tap = Arc::new(Tap::default());
    let observer = attach(&mut h, tap.clone());
    drop(observer);
    assert_eq!(tap.closes.load(Ordering::Acquire), 1);
    let unused = Arc::new(Tap::default());
    assert!(h.control.observe_original(unused.clone()).is_err());
    assert_eq!(unused.closes.load(Ordering::Acquire), 0);
    h.begin();
    h.emit(10);
    h.emit(20);
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 2);
    assert!(tap.seen.lock().unwrap().is_empty());
    assert_eq!(tap.closes.load(Ordering::Acquire), 1);
}
#[test]
fn reentrant_observer_close_runs_outside_both_source_and_observer_locks() {
    let mut h = H::new(180);
    let tap = Arc::new(Tap::default());
    let observer = Arc::new(attach(&mut h, tap.clone()));
    let weak = Arc::downgrade(&observer);
    let c = h.control.clone();
    *tap.on_frame.lock().unwrap() = Some(Arc::new(move || {
        let _ = c.progress();
        let observer = weak.upgrade().unwrap();
        observer.request_close();
        assert_eq!(observer.status(), ObserverStatus::Closing);
    }));
    let weak = Arc::downgrade(&observer);
    let c = h.control.clone();
    *tap.on_close.lock().unwrap() = Some(Arc::new(move || {
        let _ = c.progress();
        let observer = weak.upgrade().unwrap();
        observer.request_close();
        assert_eq!(observer.status(), ObserverStatus::Closing);
    }));
    h.begin();
    h.emit(10);
    h.emit(20);
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 2);
    assert_eq!(observer.status(), ObserverStatus::Closed(Ok(())));
    assert_eq!(tap.closes.load(Ordering::Acquire), 1);
}
#[test]
fn inflight_observer_close_is_deferred_and_cannot_fabricate_source_join() {
    let mut h = H::new(180);
    let tap = Arc::new(Tap::default());
    let observer = attach(&mut h, tap.clone());
    let latch = Arc::new(Latch::default());
    let release = Release(latch.clone());
    *tap.block.lock().unwrap() = Some((2, latch.clone()));
    h.begin();
    h.emit(10);
    h.emit(20);
    wait(|| latch.entered.load(Ordering::Acquire));
    observer.request_close();
    assert_eq!(observer.status(), ObserverStatus::Closing);
    assert_eq!(tap.closes.load(Ordering::Acquire), 0);
    h.control.stop();
    wait(|| {
        h.source.progress();
        h.p.disposed.load(Ordering::Acquire) == 1
    });
    assert!(!h.control.worker_joined());
    assert_ne!(h.source.progress(), Progress::Ended(Ok(())));
    assert!(
        h.b.archive
            .finish(
                &h.b.recording,
                &Completion {
                    format_version: 1,
                    recording_id: h.b.recording.recording_id,
                    participant_id: h.b.recording.participant_id,
                    finished_at: "2026-11-09T20:00:00.000Z".into(),
                    sources: vec![],
                    issues: vec![],
                    timing: None
                }
            )
            .is_err()
    );
    release.0.release();
    assert!(end(&mut h.source).is_err());
    h.b.finish(false, 1);
    assert_eq!(observer.status(), ObserverStatus::Closed(Ok(())));
    assert_eq!(tap.closes.load(Ordering::Acquire), 1);
}
#[test]
fn real_live_worker_and_original_share_one_capture_and_both_actual_outputs_close() {
    let mut h = H::new(400);
    let (mut worker, input, factory, _screen) = live(&mut h, settings());
    let observer = attach(&mut h, Arc::new(input.clone()));
    h.begin();
    h.emit(10);
    h.emit(20);
    wait(|| {
        worker.progress();
        input.stats().packets > 0
    });
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 2);
    assert_eq!(observer.status(), ObserverStatus::Closed(Ok(())));
    assert_eq!(live_end(&mut worker), Progress::Ended(Ok(())));
    assert_eq!(input.stats().admitted, 2);
    assert_eq!(factory.drops(), factory.creates());
    assert!(factory.creates() > 0);
    assert_eq!(h.p.starts.load(Ordering::Acquire), 1);
    assert_eq!(h.p.disposed.load(Ordering::Acquire), 1);
}
#[test]
fn live_encoder_failure_and_later_tap_error_leave_original_saved() {
    let mut h = H::new(600);
    let (mut worker, input, factory, _screen) = live(&mut h, settings());
    let observer = attach(&mut h, Arc::new(input.clone()));
    h.begin();
    h.emit(10);
    wait(|| {
        worker.progress();
        input.stats().packets > 0
    });
    factory.fail_encode();
    h.emit(20);
    wait(|| matches!(worker.progress(), Progress::Ended(Err(_))));
    h.emit(30);
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 3);
    assert!(matches!(observer.status(), ObserverStatus::Closed(Err(_))));
    assert_eq!(h.p.starts.load(Ordering::Acquire), 1);
}
#[test]
fn live_consent_revocation_does_not_revoke_original_permission() {
    let mut h = H::new(400);
    let (mut worker, input, _factory, screen) = live(&mut h, settings());
    let observer = attach(&mut h, Arc::new(input.clone()));
    h.begin();
    h.emit(10);
    wait(|| input.stats().admitted == 1);
    screen.set_enabled(false);
    h.emit(20);
    wait(|| matches!(observer.status(), ObserverStatus::Closed(Err(_))));
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 2);
    assert!(matches!(live_end(&mut worker), Progress::Ended(_)));
    assert!(screen.capture_revision().is_none());
}
#[test]
fn wrong_live_profile_is_rejected_without_changing_original_profile() {
    let mut h = H::new(180);
    let mut wrong = settings();
    wrong.bitrate += 1;
    let (mut worker, input, factory, _screen) = live(&mut h, wrong);
    let observer = attach(&mut h, Arc::new(input));
    h.begin();
    h.emit(10);
    h.emit(20);
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 2);
    assert_eq!(
        observer.status(),
        ObserverStatus::Closed(Err(Error::Format))
    );
    assert_eq!(factory.creates(), 0);
    assert!(matches!(
        live_end(&mut worker),
        Progress::Ended(Err(Error::Format))
    ));
}
#[test]
fn original_loss_closes_real_live_input_and_retains_only_original_prefix() {
    let mut h = H::new(400);
    let (mut worker, input, _factory, _screen) = live(&mut h, settings());
    let observer = attach(&mut h, Arc::new(input));
    h.begin();
    h.emit(10);
    h.emit(20);
    h.p.shared.pool.skip();
    h.p.shared.fail(Error::Loss);
    assert!(end(&mut h.source).is_err());
    h.b.finish(false, 1);
    assert_eq!(observer.status(), ObserverStatus::Closed(Err(Error::Loss)));
    assert!(matches!(live_end(&mut worker), Progress::Ended(_)));
}
#[test]
fn closed_observer_is_not_an_actual_live_encoder_destructor_or_global_join() {
    let mut b = Basic::new(400);
    let registry = Arc::new(crate::macos_screen::Registry::default());
    let proof = registry.retirement();
    let p = probe(b.plan.origin());
    let sdk = p.clone();
    let source = Source::prepare_original_observed(
        move || Ok(Fake(sdk, Rc::new(()))),
        plan(),
        settings(),
        b.plan.clone(),
        OriginalConsent::granted(7, true).unwrap(),
        b.input.clone(),
        &AtomicUsize::new(0),
        &proof,
    )
    .unwrap();
    b.reschedule();
    let control = source.control();
    let mut h = H {
        source,
        control,
        p,
        b,
    };
    let screen = Screen::default();
    screen.set_enabled(true);
    let factory = Factory::new(settings());
    let create = factory.clone();
    let (mut worker, input) = LiveWorker::spawn_observed(
        screen,
        settings(),
        h.b.plan.origin(),
        &AtomicUsize::new(0),
        move || create.create(),
        &proof,
    )
    .unwrap();
    let observer = attach(&mut h, Arc::new(input.clone()));
    let block = factory.block_drop(); // Released before any owners on a failed assertion.
    h.begin();
    h.emit(10);
    wait(|| {
        worker.progress();
        input.stats().packets > 0
    });
    proof.close();
    assert_eq!(h.stopped(), Ok(()));
    wait(|| block.entered());
    assert_eq!(observer.status(), ObserverStatus::Closed(Ok(())));
    assert!(h.control.worker_joined());
    assert!(!proof.workers_joined());
    assert!(!matches!(worker.progress(), Progress::Ended(_)));
    h.b.finish(true, 1); // Original outcome is separate from global/live retirement.
    block.open();
    wait(|| worker.progress() == Progress::Ended(Ok(())) && proof.workers_joined());
}
#[test]
fn dropping_prepared_original_closes_registered_tap_once_without_sdk_start() {
    let mut h = H::new(180);
    let tap = Arc::new(Tap::default());
    let observer = attach(&mut h, tap.clone());
    let H {
        source,
        control,
        p,
        mut b,
    } = h;
    drop(source);
    wait(|| control.worker_joined());
    assert_eq!(p.starts.load(Ordering::Acquire), 0);
    assert_eq!(p.disposed.load(Ordering::Acquire), 1);
    assert_eq!(tap.closes.load(Ordering::Acquire), 1);
    assert!(tap.seen.lock().unwrap().is_empty());
    assert_eq!(
        observer.status(),
        ObserverStatus::Closed(Err(Error::Interrupted))
    );
    let outcome = b.worker.close_blocking().unwrap();
    assert_ne!(outcome.status.state, video_worker::State::Saved);
    assert_eq!(outcome.status.frames, 0);
}
#[test]
fn original_held_presentations_are_not_fabricated_live_acquisitions() {
    let mut h = H::new(1200);
    let tap = Arc::new(Tap::default());
    let observer = attach(&mut h, tap.clone());
    h.begin();
    h.emit(10);
    assert!(!h.p.shared.pool.frame_status(1).unwrap());
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 3);
    assert_eq!(tap.seen.lock().unwrap().len(), 1);
    assert_eq!(observer.status(), ObserverStatus::Closed(Ok(())));
}
#[test]
fn panicking_last_sink_destructor_is_caught_without_poisoning_original() {
    struct DropPanic(Arc<AtomicUsize>);
    impl Sink for DropPanic {
        fn frame(&self, _: u64, _: &LiveFrame<'_>) -> Result<()> {
            Ok(())
        }
        fn close(&self) {
            self.0.fetch_add(1, Ordering::AcqRel);
        }
    }
    impl Drop for DropPanic {
        fn drop(&mut self) {
            panic!("synthetic last sink destructor");
        }
    }
    let mut h = H::new(180);
    let closes = Arc::new(AtomicUsize::new(0));
    let observer = attach(&mut h, Arc::new(DropPanic(closes.clone())));
    observer.request_close();
    assert_eq!(
        observer.status(),
        ObserverStatus::Closed(Err(Error::Worker))
    );
    assert_eq!(closes.load(Ordering::Acquire), 1);
    h.begin();
    h.emit(10);
    h.emit(20);
    assert_eq!(h.stopped(), Ok(()));
    h.b.finish(true, 2);
}
