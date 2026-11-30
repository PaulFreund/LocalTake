//! Real private source/worker over a fake main-owned SDK registration. All
//! pixels, clock facts, completions and drops here are synthetic, with no UI.
#[path = "../retirement/joins/source_tests.rs"]
mod joins;
#[path = "original_tests.rs"]
mod original;
#[path = "preview_source_tests.rs"]
mod preview_source_tests;
#[path = "../session/tests.rs"]
mod session;
use super::*;
use crate::{
    macos_screen::{
        MAX_GUARDS,
        source::{Control, Driver, Sink, Source},
    },
    video_encoder::Settings,
    video_source::{Color as VideoColor, Transfer},
};
use std::{
    rc::Rc,
    sync::{Condvar, atomic::AtomicUsize},
    thread::{self, ThreadId},
    time::{Duration, Instant},
};
fn plan() -> Plan {
    Plan {
        width: 16,
        height: 16,
        fps: 30,
        cursor: false,
    }
}
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
#[track_caller]
fn wait(mut condition: impl FnMut() -> bool) {
    let caller = std::panic::Location::caller();
    let end = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(
            Instant::now() < end,
            "synthetic source deadline at {caller}"
        );
        thread::sleep(Duration::from_millis(1));
    }
}
fn t(value: i64) -> Time {
    Time {
        value,
        scale: 1_000_000_000,
        flags: 1,
        epoch: 0,
    }
}
fn fact(origin: Instant, at: u64, checked: Instant) -> Stamp {
    let elapsed = checked.duration_since(origin).as_nanos() as i64;
    clock::project(
        origin,
        t(20_000_000_000 + at as i64),
        clock::Observation {
            status: 0,
            before: checked,
            host: t(100_000_000_000 + elapsed),
            after: checked,
            relation: clock::Relation {
                rate: 1.,
                source_anchor: t(20_000_000_000),
                host_anchor: t(100_000_000_000),
            },
            checked,
        },
    )
    .unwrap()
}
struct Probe {
    shared: Arc<Shared>,
    main: ThreadId,
    origin: Instant,
    starts: AtomicUsize,
    stops: AtomicUsize,
    disposed: AtomicUsize,
    hold_start: AtomicBool,
    hold_stop: AtomicBool,
    stop_error: AtomicBool,
    hold_retire: AtomicBool,
}
impl Probe {
    fn new(origin: Instant) -> Arc<Self> {
        Self::planned(origin, plan())
    }
    fn planned(origin: Instant, plan: Plan) -> Arc<Self> {
        let shared = Shared::timed(91, plan);
        shared.lock().registered = true;
        Arc::new(Self {
            shared,
            main: thread::current().id(),
            origin,
            starts: AtomicUsize::new(0),
            stops: AtomicUsize::new(0),
            disposed: AtomicUsize::new(0),
            hold_start: AtomicBool::new(false),
            hold_stop: AtomicBool::new(false),
            stop_error: AtomicBool::new(false),
            hold_retire: AtomicBool::new(false),
        })
    }
    fn main(&self) {
        assert_eq!(thread::current().id(), self.main);
    }
    fn finish_start(&self) {
        self.main();
        self.shared.started(Ok(()));
    }
    fn retire(&self) {
        self.main();
        if !self.shared.retired.load(Ordering::Acquire) {
            self.disposed.fetch_add(1, Ordering::AcqRel);
            self.shared.mark_retired();
        }
    }
    fn advance(&self) -> Progress {
        self.main();
        if self.shared.lock().needs_clock() && !self.hold_start.load(Ordering::Acquire) {
            self.shared.bind_clock();
        }
        loop {
            let action = self.shared.lock().next();
            match action {
                Action::Wait => break,
                Action::Stop => {
                    self.stops.fetch_add(1, Ordering::AcqRel);
                    if !self.hold_stop.load(Ordering::Acquire) {
                        self.shared
                            .lock()
                            .stopped(if self.stop_error.load(Ordering::Acquire) {
                                Err(Error::Platform)
                            } else {
                                Ok(())
                            });
                    } else {
                        break;
                    }
                }
                Action::Remove => self.shared.lock().removed(Ok(())),
                Action::Fence => self.shared.lock().drained = true,
                Action::Done => {
                    self.shared.pool.close();
                    if !self.hold_retire.load(Ordering::Acquire) {
                        self.retire();
                    }
                    break;
                }
            }
        }
        self.shared.changed();
        self.shared.lock().progress()
    }
    fn emit(&self, pixel: [u8; 4], color: Color) -> bool {
        let at = self.origin.elapsed().as_nanos() as u64;
        self.emit_at(pixel, color, at, Instant::now())
    }
    #[track_caller]
    fn emit_at(&self, pixel: [u8; 4], color: Color, at: u64, checked: Instant) -> bool {
        let stamp = fact(self.origin, at, checked);
        let meta = Meta {
            pts: stamp.source(),
            duration: Time {
                value: 1,
                scale: 30,
                flags: 1,
                epoch: 0,
            },
            display_time: Some(9_007_199_254_740_993),
            color,
        };
        // Serialize this deliberately successful synthetic acquisition with
        // reader/recycle bookkeeping, not with codec/SDK/observer work. Direct
        // pressure fixtures still call the productive admission path ungated.
        let callback = self.shared.pool.synthetic_callback();
        let accepted = self
            .shared
            .pool
            .fill_timed(meta, stamp, |out| {
                for target in out.chunks_exact_mut(4) {
                    target.copy_from_slice(&pixel);
                }
                Ok(())
            })
            .unwrap_or_else(|error| {
                panic!(
                    "synthetic callback at {at}ns, elapsed={:?}: {error:?}",
                    self.origin.elapsed()
                )
            });
        drop(callback);
        self.shared.changed();
        accepted
    }
}
struct Fake(Arc<Probe>, Rc<()>);
impl Driver for Fake {
    fn reader(&self) -> Result<Reader> {
        self.0.main();
        Ok(Reader(self.0.shared.clone()))
    }
    fn start(&mut self) -> Result<()> {
        self.0.main();
        self.0.shared.lock().start()?;
        self.0.starts.fetch_add(1, Ordering::AcqRel);
        if !self.0.hold_start.load(Ordering::Acquire) {
            self.0.finish_start();
        }
        Ok(())
    }
    fn progress(&mut self) -> Progress {
        self.0.advance()
    }
    fn stop(&mut self) -> Progress {
        self.0.main();
        self.0.shared.close();
        self.0.advance()
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.0.main();
        let _ = &self.1;
        self.0.shared.close();
        self.0.advance();
    }
}
fn source(probe: &Arc<Probe>) -> Source<Fake> {
    let p = probe.clone();
    Source::prepare_with(
        move || Ok(Fake(p, Rc::new(()))),
        plan(),
        settings(),
        probe.origin,
        &AtomicUsize::new(0),
    )
    .unwrap()
}
fn running(source: &mut Source<Fake>) {
    wait(|| source.progress() == Progress::Running);
}
fn end(source: &mut Source<Fake>) -> Result<()> {
    wait(|| matches!(source.progress(), Progress::Ended(_)));
    let Progress::Ended(end) = source.progress() else {
        unreachable!()
    };
    end
}
#[derive(Clone)]
struct Sample {
    at: u64,
    pts: Time,
    duration: Time,
    display: Option<u64>,
    bounds: (u64, u64),
    sequence: u64,
    bytes: Vec<u8>,
    thread: ThreadId,
}
#[derive(Default)]
struct View {
    samples: Mutex<Vec<Sample>>,
    closes: AtomicUsize,
    closed: AtomicBool,
    fail: AtomicBool,
    panic_frame: AtomicBool,
    panic_close: AtomicBool,
    hold: Mutex<bool>,
    entered: AtomicBool,
    released: Condvar,
}
impl View {
    fn count(&self) -> usize {
        self.samples.lock().unwrap().len()
    }
    fn release(&self) {
        *self.hold.lock().unwrap() = false;
        self.released.notify_all();
    }
}
impl Sink for View {
    fn frame(&self, at_us: u64, frame: &LiveFrame<'_>) -> Result<()> {
        assert!(!self.closed.load(Ordering::Acquire));
        assert_eq!(frame.color(), VideoColor::Bt709Limited(Transfer::Bt709));
        assert_eq!(frame.chroma_location(), ChromaLocation::Center);
        assert!(frame.settings() == settings());
        if self.panic_frame.load(Ordering::Acquire) {
            panic!("explicit synthetic sink panic");
        }
        self.entered.store(true, Ordering::Release);
        let held = self.hold.lock().unwrap();
        let (held, timed) = self
            .released
            .wait_timeout_while(held, Duration::from_secs(4), |held| *held)
            .unwrap();
        assert!(
            !*held && !timed.timed_out(),
            "synthetic sink release deadline"
        );
        drop(held);
        let meta = frame.source_meta();
        self.samples.lock().unwrap().push(Sample {
            at: at_us,
            pts: meta.pts,
            duration: meta.duration,
            display: meta.display_time,
            bounds: frame.timing().local_bounds_ns(),
            sequence: frame.sequence(),
            bytes: frame.bytes().to_vec(),
            thread: thread::current().id(),
        });
        if self.fail.load(Ordering::Acquire) {
            Err(Error::Color)
        } else {
            Ok(())
        }
    }
    fn close(&self) {
        self.closes.fetch_add(1, Ordering::AcqRel);
        self.closed.store(true, Ordering::Release);
        if self.panic_close.load(Ordering::Acquire) {
            panic!("explicit synthetic sink close panic");
        }
    }
}
fn started() -> (Source<Fake>, Arc<Probe>, Arc<View>, Control) {
    let p = Probe::new(Instant::now() - Duration::from_secs(1));
    let mut source = source(&p);
    let control = source.control();
    let view = Arc::new(View::default());
    control.start(view.clone()).unwrap();
    running(&mut source);
    (source, p, view, control)
}

#[test]
fn prepared_has_no_implicit_capture_or_sink_and_stops_without_start() {
    let p = Probe::new(Instant::now());
    let mut s = source(&p);
    let c = s.control();
    assert_eq!(s.progress(), Progress::Prepared);
    assert_eq!(p.starts.load(Ordering::Acquire), 0);
    assert!(!p.emit([0, 0, 0, 255], Color::Srgb));
    s.stop();
    assert_eq!(end(&mut s), Ok(()));
    assert!(c.worker_joined());
    assert_eq!(p.stops.load(Ordering::Acquire), 0);
    assert_eq!(p.disposed.load(Ordering::Acquire), 1);
}
#[test]
fn explicit_start_reaches_sdk_once_only_when_main_progress_is_driven() {
    let p = Probe::new(Instant::now() - Duration::from_secs(1));
    let mut s = source(&p);
    let c = s.control();
    let v = Arc::new(View::default());
    c.start(v.clone()).unwrap();
    assert_eq!(p.starts.load(Ordering::Acquire), 0);
    running(&mut s);
    for _ in 0..5 {
        s.progress();
    }
    assert_eq!(p.starts.load(Ordering::Acquire), 1);
    assert_eq!(c.start(v.clone()), Err(Error::State));
    s.stop();
    assert_eq!(end(&mut s), Ok(()));
    assert_eq!(v.closes.load(Ordering::Acquire), 1);
}
#[test]
fn control_and_reader_cross_threads_while_non_send_driver_stays_on_creator() {
    fn shared<T: Send + Sync>() {}
    shared::<Control>();
    shared::<Reader>();
    let p = Probe::new(Instant::now() - Duration::from_secs(1));
    let mut s = source(&p);
    let c = s.control();
    let v = Arc::new(View::default());
    let other = c.clone();
    thread::spawn(move || other.start(v))
        .join()
        .unwrap()
        .unwrap();
    running(&mut s);
    let other = c.clone();
    thread::spawn(move || other.stop()).join().unwrap();
    assert_eq!(p.stops.load(Ordering::Acquire), 0);
    assert_eq!(end(&mut s), Ok(()));
    assert!(c.worker_joined());
}
#[test]
fn actual_clock_binding_still_gates_source_frames_after_start_callback() {
    let p = Probe::new(Instant::now() - Duration::from_secs(1));
    p.hold_start.store(true, Ordering::Release);
    let mut s = source(&p);
    let v = Arc::new(View::default());
    s.control().start(v.clone()).unwrap();
    assert_eq!(s.progress(), Progress::Starting);
    p.finish_start();
    assert_eq!(s.progress(), Progress::Starting);
    assert!(!p.emit([0, 0, 255, 255], Color::Srgb));
    assert_eq!(v.count(), 0);
    p.hold_start.store(false, Ordering::Release);
    running(&mut s);
    assert!(p.emit([0, 0, 255, 255], Color::Srgb));
    wait(|| v.count() == 1);
    s.stop();
    assert_eq!(end(&mut s), Ok(()));
}
#[test]
fn qualified_conversion_and_exact_metadata_reach_typed_sink_on_worker() {
    let (mut s, p, v, _) = started();
    assert!(p.emit([0, 0, 255, 255], Color::Srgb));
    wait(|| v.count() == 1);
    let f = v.samples.lock().unwrap()[0].clone();
    assert_eq!(f.pts.scale, 1_000_000_000);
    assert_eq!(
        f.duration,
        Time {
            value: 1,
            scale: 30,
            flags: 1,
            epoch: 0
        }
    );
    assert_eq!(f.display, Some(9_007_199_254_740_993));
    assert_eq!(f.at, (f.bounds.0 + (f.bounds.1 - f.bounds.0) / 2) / 1000);
    assert_eq!(f.sequence, 1);
    assert!(f.bytes[..256].iter().all(|v| *v == 63));
    assert_ne!(f.thread, p.main);
    s.stop();
    assert_eq!(end(&mut s), Ok(()));
}
#[test]
fn static_screen_waits_beyond_start_deadline_without_generated_frames() {
    let (mut s, p, v, _) = started();
    assert!(p.emit([0, 0, 0, 255], Color::Srgb));
    wait(|| v.count() == 1);
    thread::sleep(Duration::from_millis(2050));
    assert_eq!(s.progress(), Progress::Running);
    assert_eq!(v.count(), 1);
    s.stop();
    assert_eq!(end(&mut s), Ok(()));
}
#[test]
fn unknown_color_closes_admission_and_preserves_first_error() {
    let (mut s, p, v, c) = started();
    assert!(p.emit([0, 0, 0, 255], Color::Unknown));
    wait(|| matches!(c.progress(), Progress::Closing));
    assert_eq!(end(&mut s), Err(Error::Color));
    assert_eq!(v.count(), 0);
    assert_eq!(v.closes.load(Ordering::Acquire), 1);
    assert!(!p.emit([0, 0, 0, 255], Color::Srgb));
}
#[test]
fn nonopaque_pixel_is_a_terminal_source_failure() {
    let (mut s, p, v, _) = started();
    assert!(p.emit([0, 0, 0, 254], Color::Srgb));
    assert_eq!(end(&mut s), Err(Error::Alpha));
    assert_eq!(v.count(), 0);
    assert_eq!(v.closes.load(Ordering::Acquire), 1);
}
#[test]
fn stale_qualified_frame_is_rejected_at_delivery_time() {
    let p = Probe::new(Instant::now() - Duration::from_secs(10));
    let mut s = source(&p);
    let v = Arc::new(View::default());
    s.control().start(v.clone()).unwrap();
    running(&mut s);
    assert!(p.emit_at(
        [0, 0, 0, 255],
        Color::Srgb,
        1_000_000_000,
        p.origin + Duration::from_secs(1)
    ));
    assert_eq!(end(&mut s), Err(Error::Time));
    assert_eq!(v.count(), 0);
}
#[test]
fn future_qualified_frame_is_rejected_without_arrival_time_substitution() {
    let (mut s, p, v, _) = started();
    let checked = Instant::now() + Duration::from_secs(1);
    let at = checked.duration_since(p.origin).as_nanos() as u64;
    assert!(p.emit_at([0, 0, 0, 255], Color::Srgb, at, checked));
    assert_eq!(end(&mut s), Err(Error::Time));
    assert_eq!(v.count(), 0);
}
#[test]
fn sink_failure_and_frame_panic_both_retire_without_false_success() {
    for panic in [false, true] {
        let (mut s, p, v, _) = started();
        if panic {
            v.panic_frame.store(true, Ordering::Release);
        } else {
            v.fail.store(true, Ordering::Release);
        }
        assert!(p.emit([0, 0, 0, 255], Color::Srgb));
        assert_eq!(
            end(&mut s),
            Err(if panic { Error::Worker } else { Error::Color })
        );
        assert_eq!(v.closes.load(Ordering::Acquire), 1);
    }
}
#[test]
fn sink_close_panic_is_caught_and_reported_after_worker_join() {
    let (mut s, _, v, c) = started();
    v.panic_close.store(true, Ordering::Release);
    s.stop();
    assert_eq!(end(&mut s), Err(Error::Worker));
    assert!(c.worker_joined());
    assert_eq!(v.closes.load(Ordering::Acquire), 1);
}
#[test]
fn earlier_native_fault_is_not_masked_by_later_inflight_sink_failure() {
    let (mut s, p, v, _) = started();
    v.fail.store(true, Ordering::Release);
    *v.hold.lock().unwrap() = true;
    assert!(p.emit([0, 0, 0, 255], Color::Srgb));
    wait(|| v.entered.load(Ordering::Acquire));
    p.shared.fail(Error::Platform);
    s.progress();
    v.release();
    assert_eq!(end(&mut s), Err(Error::Platform));
    assert_eq!(v.closes.load(Ordering::Acquire), 1);
}
#[test]
fn drop_does_not_block_main_on_inflight_sink_and_join_is_reported_later() {
    let (s, p, v, c) = started();
    *v.hold.lock().unwrap() = true;
    assert!(p.emit([0, 0, 0, 255], Color::Srgb));
    wait(|| v.entered.load(Ordering::Acquire));
    let before = Instant::now();
    drop(s);
    assert!(before.elapsed() < Duration::from_secs(1));
    assert!(!c.worker_joined());
    assert_eq!(c.progress(), Progress::Closing);
    assert_eq!(v.closes.load(Ordering::Acquire), 0);
    v.release();
    wait(|| c.worker_joined());
    assert_eq!(c.progress(), Progress::Ended(Ok(())));
    assert_eq!(v.closes.load(Ordering::Acquire), 1);
}
#[test]
fn native_done_without_actual_selection_disposal_is_not_source_end() {
    let (mut s, p, _, c) = started();
    p.hold_retire.store(true, Ordering::Release);
    s.stop();
    wait(|| {
        s.progress();
        c.worker_joined()
    });
    assert!(p.shared.lock().closed);
    assert_eq!(c.progress(), Progress::Closing);
    assert_eq!(p.disposed.load(Ordering::Acquire), 0);
    p.retire();
    assert_eq!(end(&mut s), Ok(()));
}
#[test]
fn unknown_stop_retains_native_after_worker_join_and_source_drop() {
    let (mut s, p, v, c) = started();
    p.hold_stop.store(true, Ordering::Release);
    s.stop();
    wait(|| {
        s.progress();
        c.worker_joined()
    });
    assert_eq!(c.progress(), Progress::Closing);
    assert_eq!(p.disposed.load(Ordering::Acquire), 0);
    drop(s);
    assert_eq!(c.progress(), Progress::Closing);
    assert_eq!(v.closes.load(Ordering::Acquire), 1);
    p.shared.lock().stopped(Ok(()));
    p.hold_stop.store(false, Ordering::Release);
    p.advance();
    assert_eq!(c.progress(), Progress::Ended(Ok(())));
}
#[test]
fn failed_sdk_stop_stays_retained_even_after_worker_join() {
    let (mut s, p, _, c) = started();
    p.stop_error.store(true, Ordering::Release);
    assert_eq!(s.stop(), Progress::Retained(Error::Platform));
    wait(|| {
        s.progress();
        c.worker_joined()
    });
    assert_eq!(c.progress(), Progress::Retained(Error::Platform));
    assert_eq!(p.disposed.load(Ordering::Acquire), 0);
}
#[test]
fn stop_during_unresolved_start_never_claims_join_as_sdk_completion() {
    let p = Probe::new(Instant::now() - Duration::from_secs(1));
    p.hold_start.store(true, Ordering::Release);
    let mut s = source(&p);
    let c = s.control();
    let v = Arc::new(View::default());
    c.start(v.clone()).unwrap();
    assert_eq!(s.progress(), Progress::Starting);
    s.stop();
    wait(|| {
        s.progress();
        c.worker_joined()
    });
    assert_eq!(c.progress(), Progress::Closing);
    assert_eq!(p.stops.load(Ordering::Acquire), 0);
    p.finish_start();
    p.hold_start.store(false, Ordering::Release);
    assert_eq!(end(&mut s), Ok(()));
    assert_eq!(p.stops.load(Ordering::Acquire), 1);
    assert_eq!(v.closes.load(Ordering::Acquire), 1);
}
#[test]
fn stop_before_worker_takes_start_still_closes_accepted_sink_once() {
    let p = Probe::new(Instant::now() - Duration::from_secs(1));
    let mut s = source(&p);
    let c = s.control();
    let v = Arc::new(View::default());
    c.start(v.clone()).unwrap();
    c.stop();
    assert_eq!(end(&mut s), Ok(()));
    assert_eq!(p.starts.load(Ordering::Acquire), 0);
    assert_eq!(v.count(), 0);
    assert_eq!(v.closes.load(Ordering::Acquire), 1);
    assert_eq!(c.start(v), Err(Error::State));
}
#[test]
fn unresolved_start_times_out_but_keeps_unconfirmed_sdk_owner() {
    let p = Probe::new(Instant::now() - Duration::from_secs(1));
    p.hold_start.store(true, Ordering::Release);
    let mut s = source(&p);
    let c = s.control();
    c.start(Arc::new(View::default())).unwrap();
    s.progress();
    wait(|| {
        s.progress();
        c.worker_joined()
    });
    assert_eq!(c.progress(), Progress::Closing);
    assert!(!p.shared.retired.load(Ordering::Acquire));
    p.finish_start();
    p.hold_start.store(false, Ordering::Release);
    assert_eq!(end(&mut s), Err(Error::Timeout));
}
#[test]
fn future_origin_and_invalid_settings_fail_before_driver_creation() {
    let created = AtomicUsize::new(0);
    let p = Probe::new(Instant::now());
    for (origin, settings, expected) in [
        (
            Instant::now() + Duration::from_secs(1),
            settings(),
            Error::Time,
        ),
        (
            p.origin,
            Settings {
                width: 18,
                ..settings()
            },
            Error::Format,
        ),
    ] {
        let r = Source::prepare_with(
            || {
                created.fetch_add(1, Ordering::AcqRel);
                Ok(Fake(p.clone(), Rc::new(())))
            },
            plan(),
            settings,
            origin,
            &AtomicUsize::new(0),
        );
        assert!(matches!(r,Err(actual) if actual==expected));
    }
    assert_eq!(created.load(Ordering::Acquire), 0);
}
#[test]
fn process_budget_is_checked_without_overflow_or_driver_creation() {
    for count in [MAX_GUARDS, usize::MAX] {
        let budget = AtomicUsize::new(count);
        let created = AtomicUsize::new(0);
        let p = Probe::new(Instant::now());
        let r = Source::prepare_with(
            || {
                created.fetch_add(1, Ordering::AcqRel);
                Ok(Fake(p.clone(), Rc::new(())))
            },
            plan(),
            settings(),
            p.origin,
            &budget,
        );
        assert!(matches!(r, Err(Error::Limit)));
        assert_eq!(created.load(Ordering::Acquire), 0);
        assert_eq!(budget.load(Ordering::Acquire), count);
    }
}
#[test]
fn reader_subscription_cannot_rebind_and_retires_its_wake_allocation() {
    let p = Probe::new(Instant::now());
    let reader = Reader(p.shared.clone());
    let token = Arc::new(());
    let weak = Arc::downgrade(&token);
    reader
        .subscribe(Arc::new(move || {
            let _ = &token;
        }))
        .unwrap();
    assert_eq!(reader.subscribe(Arc::new(|| {})), Err(Error::State));
    assert!(weak.upgrade().is_some());
    let mut driver = Fake(p.clone(), Rc::new(()));
    assert_eq!(driver.stop(), Progress::Ended(Ok(())));
    assert!(weak.upgrade().is_none());
    assert_eq!(reader.subscribe(Arc::new(|| {})), Err(Error::State));
    assert_eq!(reader.progress(), Progress::Ended(Ok(())));
}
