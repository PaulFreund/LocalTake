//! Child of the existing independent SPS fixture module. No Apple API or real
//! room transport/source is opened; this exercises the production Rust owner.
use super::{Fake, Signal, State as CodecState, settings, sps};
use crate::{
    macos_screen::{
        Error,
        live::{
            Input, Worker,
            policy::{self, Action, Kind},
        },
        source::Sink,
        stream::{
            Info, LiveCopy, Progress,
            codec_fixture::{Series, converted},
        },
    },
    video_encoder::{
        self, Settings, Time,
        macos::{Encoded, Session, screen::Screen as Codec},
    },
};
use localtake_native_core::live::Screen;
use std::{
    rc::Rc,
    sync::{Arc, Condvar, Mutex, atomic::AtomicUsize, mpsc},
    thread::{self, ThreadId},
    time::{Duration, Instant},
};
type Gate = Arc<(Mutex<bool>, Condvar)>;
#[derive(Default)]
struct Trace {
    threads: Vec<ThreadId>,
    creates: usize,
    encodes: usize,
    drops: usize,
    encode_gate: Option<Gate>,
    encode_at: Option<usize>,
    encode_started: Option<mpsc::Sender<()>>,
    drop_gate: Option<Gate>,
    drop_started: Option<mpsc::Sender<()>>,
    drop_panic: bool,
    oversized_output: bool,
}
struct NonSend {
    inner: Fake,
    trace: Arc<Mutex<Trace>>,
    _owner: Rc<()>,
}
fn gate_wait(gate: Option<Gate>) {
    if let Some(gate) = gate {
        let mut open = gate.0.lock().unwrap();
        while !*open {
            open = gate.1.wait(open).unwrap();
        }
    }
}
impl Session for NonSend {
    fn encode(&mut self, bytes: &[u8], time: Time, key: bool) -> video_encoder::Result<Encoded> {
        let (gate, started) = {
            let mut t = self.trace.lock().unwrap();
            t.threads.push(thread::current().id());
            t.encodes += 1;
            if t.encode_at == Some(t.encodes) {
                (t.encode_gate.clone(), t.encode_started.take())
            } else {
                (None, None)
            }
        };
        if let Some(started) = started {
            let _ = started.send(());
        }
        gate_wait(gate);
        let mut output = self.inner.encode(bytes, time, key)?;
        if self.trace.lock().unwrap().oversized_output {
            // Valid codec AVC length/NAL and below its16MiB budget, but above
            // the core's 2 MiB live frame limit (4K live since 25.11.). No
            // source pixels.
            let size = 2 * 1024 * 1024;
            output.avc = Vec::with_capacity(size + 4);
            output.avc.extend_from_slice(&(size as u32).to_be_bytes());
            output.avc.push(if key { 0x65 } else { 0x41 });
            output.avc.resize(size + 4, 0x55);
        }
        Ok(output)
    }
    fn complete(&mut self) -> video_encoder::Result<()> {
        self.trace
            .lock()
            .unwrap()
            .threads
            .push(thread::current().id());
        self.inner.complete()
    }
    fn reset(&mut self) -> video_encoder::Result<()> {
        self.trace
            .lock()
            .unwrap()
            .threads
            .push(thread::current().id());
        self.inner.reset()
    }
}
impl Drop for NonSend {
    fn drop(&mut self) {
        let (gate, started, panic) = {
            let mut t = self.trace.lock().unwrap();
            t.threads.push(thread::current().id());
            t.drops += 1;
            (t.drop_gate.clone(), t.drop_started.take(), t.drop_panic)
        };
        if let Some(started) = started {
            let _ = started.send(());
        }
        gate_wait(gate);
        assert!(!panic, "synthetic codec destruction panic");
    }
}
struct Release(Gate);
impl Release {
    fn new() -> Self {
        Self(Arc::new((Mutex::new(false), Condvar::new())))
    }
    fn open(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }
}
impl Drop for Release {
    fn drop(&mut self) {
        self.open();
    }
}
fn state() -> Arc<Mutex<CodecState>> {
    Arc::new(Mutex::new(CodecState {
        sps: sps(
            settings(),
            Signal {
                constraints: 0x40,
                ..Signal::default()
            },
        ),
        pps: vec![0x68, 0xce, 0x80],
        inputs: Vec::new(),
        resets: 0,
        completes: 0,
        encode_error: None,
        complete_error: false,
    }))
}
fn screen() -> Screen {
    let screen = Screen::default();
    screen.set_enabled(true);
    screen
}
fn origin() -> Instant {
    Instant::now() - Duration::from_secs(2)
}
fn now(origin: Instant) -> u64 {
    origin.elapsed().as_micros() as u64
}
fn spawn(
    screen: Screen,
    origin: Instant,
    trace: Arc<Mutex<Trace>>,
    state: Arc<Mutex<CodecState>>,
) -> (Worker, Input) {
    Worker::spawn_with(
        screen,
        settings(),
        origin,
        &AtomicUsize::new(0),
        move || {
            {
                let mut t = trace.lock().unwrap();
                t.creates += 1;
                t.threads.push(thread::current().id());
            }
            Codec::with_test_session(
                settings(),
                NonSend {
                    inner: Fake(state.clone()),
                    trace: trace.clone(),
                    _owner: Rc::new(()),
                },
            )
            .map_err(Error::Codec)
        },
    )
    .unwrap()
}
fn until(mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < end, "bounded asynchronous test deadline");
        thread::sleep(Duration::from_millis(2));
    }
}
fn finish(worker: &mut Worker) -> Progress {
    worker.request_close();
    let mut progress = Progress::Closing;
    until(|| {
        progress = worker.progress();
        matches!(progress, Progress::Ended(_))
    });
    progress
}
fn feed(series: &mut Series, input: &Input, at: u64, value: u8) {
    series.frame(at, value, |frame| {
        input
            .frame(Info::from_frame(frame).presentation_us(), frame)
            .unwrap()
    });
}

#[test]
fn live_policy_has_short_first_lookahead_and_half_second_explicit_holds() {
    assert_eq!(
        policy::choose(1000, Kind::Captured, 100_999, None),
        Ok(Action::Wait)
    );
    assert_eq!(
        policy::choose(1000, Kind::Captured, 101_000, None),
        Ok(Action::Emit(100_000))
    );
    assert_eq!(
        policy::choose(101_000, Kind::Held, 600_999, None),
        Ok(Action::Wait)
    );
    assert_eq!(
        policy::choose(101_000, Kind::Held, 601_000, None),
        Ok(Action::Emit(500_000))
    );
    assert_eq!(
        policy::choose(1000, Kind::Captured, 50_000, Some(34_333)),
        Ok(Action::Emit(33_333))
    );
    assert_eq!(
        policy::choose(1000, Kind::Held, 800_000, Some(800_000)),
        Ok(Action::Emit(500_000))
    );
}
#[test]
fn live_policy_rejects_stale_next_and_resets_long_gaps_without_unbounded_catchup() {
    for next in [999, 1000] {
        assert_eq!(
            policy::choose(1000, Kind::Held, 1001, Some(next)),
            Ok(Action::SkipNext)
        );
    }
    assert_eq!(
        policy::choose(1000, Kind::Held, 1_001_000, None),
        Ok(Action::Emit(500_000))
    );
    assert_eq!(
        policy::choose(1000, Kind::Held, 1_001_001, None),
        Ok(Action::Reset(1_001_001))
    );
    assert_eq!(
        policy::choose(1000, Kind::Captured, 1_001_001, Some(1_001_002)),
        Ok(Action::Reset(1_001_002))
    );
    assert_eq!(
        policy::choose(1000, Kind::Held, 999, None),
        Ok(Action::Wait)
    );
    assert_eq!(
        policy::choose(policy::MAX_TIME + 1, Kind::Held, 1, None),
        Err(Error::Time)
    );
    assert_eq!(
        policy::choose(1, Kind::Held, policy::MAX_TIME + 1, None),
        Err(Error::Time)
    );
}
#[test]
fn owned_copy_preserves_exact_bytes_metadata_and_proof_after_source_borrow_ends() {
    let mut copy = LiveCopy::new(settings()).unwrap();
    let ptr = converted(settings(), |frame| {
        copy.copy_from(frame).unwrap();
        assert_eq!(copy.bytes().unwrap(), frame.bytes());
        assert_eq!(copy.info().unwrap().meta(), frame.source_meta());
        assert_eq!(copy.info().unwrap().timing(), frame.timing());
        assert_eq!(copy.info().unwrap().sequence(), frame.sequence());
        copy.bytes().unwrap().as_ptr()
    });
    assert_eq!(copy.info().unwrap().meta().duration.flags, 16);
    assert_eq!(
        copy.info().unwrap().meta().display_time,
        Some(9_007_199_254_740_993)
    );
    converted(settings(), |frame| copy.copy_from(frame).unwrap());
    assert_eq!(copy.bytes().unwrap().as_ptr(), ptr);
    copy.clear();
    assert!(copy.info().is_none() && copy.bytes().is_none());
}
#[test]
fn unfilled_or_mismatched_owned_copy_cannot_enter_codec() {
    let mut copy = LiveCopy::new(settings()).unwrap();
    let (mut codec, _) = super::codec(Signal::default());
    codec.prime().unwrap();
    assert_eq!(
        codec.push_copy(&copy, super::time(0, 1), false, &mut |_| Ok(())),
        Err(video_encoder::Error::Input)
    );
    converted(settings(), |frame| copy.copy_from(frame).unwrap());
    converted(
        Settings {
            bitrate: 1_000_000,
            ..settings()
        },
        |frame| assert_eq!(copy.copy_from(frame), Err(Error::Format)),
    );
    assert!(copy.bytes().is_none());
}
#[test]
fn qualified_sink_uses_one_actual_non_send_codec_thread_and_preserves_capture_facts() {
    let screen = screen();
    let origin = origin();
    let trace = Arc::new(Mutex::new(Trace::default()));
    let state = state();
    let (mut worker, input) = spawn(screen.clone(), origin, trace.clone(), state.clone());
    let sink: Arc<dyn Sink> = Arc::new(input.clone());
    let mut series = Series::new(settings(), origin);
    let at = now(origin);
    series.frame(at, 37, |frame| sink.frame(at, frame).unwrap());
    until(|| input.stats().packets >= 1);
    let stats = input.stats();
    let facts = stats.last.unwrap();
    assert_eq!(facts.kind, Kind::Captured);
    assert_eq!(facts.at_us, at);
    assert_eq!(facts.capture_us, at);
    assert_eq!(facts.meta.pts.value, at as i64);
    assert_eq!(facts.meta.pts.scale, 1_000_000);
    assert_eq!(facts.meta.duration.flags, 16);
    assert!(screen.state().active);
    assert_eq!(finish(&mut worker), Progress::Ended(Ok(())));
    let t = trace.lock().unwrap();
    assert_eq!(t.creates, 1);
    assert_eq!(t.drops, 1);
    assert!(!t.threads.is_empty());
    assert!(
        t.threads
            .iter()
            .all(|id| *id == t.threads[0] && *id != thread::current().id())
    );
    let s = state.lock().unwrap();
    assert_eq!(s.resets, 1);
    assert!(s.inputs[1].1);
    assert_eq!(s.inputs[1].0.timestamp_us, at);
}
#[test]
fn static_screen_holds_keep_the_original_source_time_and_close_retires_publication() {
    let screen = screen();
    let origin = origin();
    let (mut worker, input) = spawn(
        screen.clone(),
        origin,
        Arc::new(Mutex::new(Trace::default())),
        state(),
    );
    let mut series = Series::new(settings(), origin);
    let at = now(origin);
    feed(&mut series, &input, at, 40);
    until(|| input.stats().held >= 1);
    let stats = input.stats();
    let facts = stats.last.unwrap();
    assert_eq!(stats.admitted, 1);
    assert_eq!(facts.kind, Kind::Held);
    assert!(facts.at_us > at);
    assert_eq!(facts.capture_us, at);
    assert_eq!(facts.meta.pts.value, at as i64);
    assert_eq!(facts.sequence, 1);
    assert!(facts.duration_us <= 500_000);
    input.close();
    assert!(!screen.state().active);
    assert_eq!(finish(&mut worker), Progress::Ended(Ok(())));
}
#[test]
fn source_copy_queue_replaces_latest_during_blocked_encode_without_capacity_wait() {
    let release = Release::new();
    let (started_tx, started_rx) = mpsc::channel();
    let trace = Arc::new(Mutex::new(Trace {
        encode_gate: Some(release.0.clone()),
        encode_at: Some(2),
        encode_started: Some(started_tx),
        ..Trace::default()
    }));
    let origin = origin();
    let (mut worker, input) = spawn(screen(), origin, trace, state());
    let mut series = Series::new(settings(), origin);
    let mut at = now(origin);
    feed(&mut series, &input, at, 10);
    started_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    for value in 11..50 {
        at = now(origin).max(at + 1);
        feed(&mut series, &input, at, value);
    }
    assert!(input.stats().admitted > 2);
    assert!(input.stats().replaced > 20);
    assert_eq!(input.progress(), Progress::Prepared);
    release.open();
    until(|| input.stats().packets >= 2);
    assert_eq!(finish(&mut worker), Progress::Ended(Ok(())));
}
#[test]
fn codec_factory_error_is_visible_and_does_not_publish_a_live_source() {
    let screen = screen();
    let error = Error::Codec(video_encoder::Error::Platform("synthetic create", -71));
    let origin = origin();
    let (mut worker, input) = Worker::spawn_with::<NonSend, _>(
        screen.clone(),
        settings(),
        origin,
        &AtomicUsize::new(0),
        move || Err(error),
    )
    .unwrap();
    let mut series = Series::new(settings(), origin);
    feed(&mut series, &input, now(origin), 30);
    until(|| matches!(worker.progress(), Progress::Ended(_)));
    assert_eq!(worker.progress(), Progress::Ended(Err(error)));
    assert!(!screen.state().active);
}
#[test]
fn invalid_actual_probe_sps_fails_closed_before_screen_publication() {
    let screen = screen();
    let origin = origin();
    let state = state();
    state.lock().unwrap().sps = sps(
        settings(),
        Signal {
            chroma: None,
            ..Signal::default()
        },
    );
    let (mut worker, input) = spawn(
        screen.clone(),
        origin,
        Arc::new(Mutex::new(Trace::default())),
        state,
    );
    let mut series = Series::new(settings(), origin);
    feed(&mut series, &input, now(origin), 30);
    until(|| matches!(worker.progress(), Progress::Ended(_)));
    assert_eq!(
        worker.progress(),
        Progress::Ended(Err(Error::Codec(video_encoder::Error::Bitstream)))
    );
    assert!(!screen.state().active);
}
#[test]
fn old_revision_cannot_publish_or_poison_a_fast_pause_resume() {
    let release = Release::new();
    let (tx, rx) = mpsc::channel();
    let trace = Arc::new(Mutex::new(Trace {
        encode_gate: Some(release.0.clone()),
        encode_at: Some(2),
        encode_started: Some(tx),
        ..Trace::default()
    }));
    let screen = screen();
    let origin = origin();
    let (mut worker, input) = spawn(screen.clone(), origin, trace, state());
    let mut series = Series::new(settings(), origin);
    feed(&mut series, &input, now(origin), 20);
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    screen.set_enabled(false);
    screen.set_enabled(true);
    release.open();
    until(|| matches!(worker.progress(), Progress::Ended(_)));
    assert_eq!(input.stats().packets, 0);
    assert!(!screen.state().active);
    assert!(screen.state().error.is_empty());
}
#[test]
fn dropping_owner_during_native_encode_never_joins_main_or_claims_early_end() {
    let release = Release::new();
    let (tx, rx) = mpsc::channel();
    let trace = Arc::new(Mutex::new(Trace {
        encode_gate: Some(release.0.clone()),
        encode_at: Some(2),
        encode_started: Some(tx),
        ..Trace::default()
    }));
    let origin = origin();
    let (worker, input) = spawn(screen(), origin, trace.clone(), state());
    let mut series = Series::new(settings(), origin);
    feed(&mut series, &input, now(origin), 30);
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let before = Instant::now();
    drop(worker);
    assert!(before.elapsed() < Duration::from_millis(500));
    assert_eq!(input.progress(), Progress::Closing);
    release.open();
    until(|| matches!(input.progress(), Progress::Ended(_)));
    assert_eq!(trace.lock().unwrap().drops, 1);
    assert_eq!(input.stats().packets, 0);
}
#[test]
fn actual_codec_destruction_and_real_join_are_required_before_ended() {
    let release = Release::new();
    let (tx, rx) = mpsc::channel();
    let trace = Arc::new(Mutex::new(Trace {
        drop_gate: Some(release.0.clone()),
        drop_started: Some(tx),
        ..Trace::default()
    }));
    let screen = screen();
    let origin = origin();
    let (worker, input) = spawn(screen.clone(), origin, trace, state());
    let mut series = Series::new(settings(), origin);
    feed(&mut series, &input, now(origin), 30);
    until(|| input.stats().packets >= 1);
    input.close();
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    drop(worker);
    assert_eq!(input.progress(), Progress::Closing);
    assert!(!screen.state().active);
    release.open();
    until(|| matches!(input.progress(), Progress::Ended(_)));
    assert_eq!(input.progress(), Progress::Ended(Ok(())));
}
#[test]
fn earlier_codec_error_survives_a_later_destruction_panic() {
    let trace = Arc::new(Mutex::new(Trace {
        drop_panic: true,
        ..Trace::default()
    }));
    let state = state();
    let error = video_encoder::Error::Platform("synthetic encode", -72);
    state.lock().unwrap().encode_error = Some(error);
    let origin = origin();
    let (mut worker, input) = spawn(screen(), origin, trace, state);
    let mut series = Series::new(settings(), origin);
    feed(&mut series, &input, now(origin), 30);
    until(|| matches!(worker.progress(), Progress::Ended(_)));
    assert_eq!(worker.progress(), Progress::Ended(Err(Error::Codec(error))));
}
#[test]
fn closing_before_first_image_never_constructs_or_primes_a_codec() {
    let trace = Arc::new(Mutex::new(Trace::default()));
    let (mut worker, input) = spawn(screen(), origin(), trace.clone(), state());
    input.close();
    assert_eq!(finish(&mut worker), Progress::Ended(Ok(())));
    assert_eq!(trace.lock().unwrap().creates, 0);
}
#[test]
fn invalid_origin_inactive_consent_and_exhausted_budget_prevent_codec_creation() {
    for count in [64, usize::MAX] {
        let result = Worker::spawn_with::<NonSend, _>(
            screen(),
            settings(),
            origin(),
            &AtomicUsize::new(count),
            || panic!("no factory"),
        );
        assert_eq!(result.err(), Some(Error::Limit));
    }
    assert_eq!(
        Worker::spawn_with::<NonSend, _>(
            Screen::default(),
            settings(),
            origin(),
            &AtomicUsize::new(0),
            || panic!("no factory")
        )
        .err(),
        Some(Error::State)
    );
    assert_eq!(
        Worker::spawn_with::<NonSend, _>(
            screen(),
            settings(),
            Instant::now() + Duration::from_secs(1),
            &AtomicUsize::new(0),
            || panic!("no factory")
        )
        .err(),
        Some(Error::Time)
    );
    assert_eq!(
        Worker::spawn_with::<NonSend, _>(
            screen(),
            Settings {
                width: 3842,
                ..settings()
            },
            origin(),
            &AtomicUsize::new(0),
            || panic!("no factory")
        )
        .err(),
        Some(Error::Format)
    );
}
#[test]
fn wrong_midpoint_future_stale_and_mismatched_settings_fail_before_encode() {
    for mode in 0..4 {
        let trace = Arc::new(Mutex::new(Trace::default()));
        let origin = origin();
        let (mut worker, input) = spawn(screen(), origin, trace.clone(), state());
        let settings = if mode == 3 {
            Settings {
                bitrate: 1_000_000,
                ..settings()
            }
        } else {
            settings()
        };
        let mut series = Series::new(settings, origin);
        let at = match mode {
            1 => now(origin) + 10_000,
            2 => now(origin) - 1_100_000,
            _ => now(origin),
        };
        series.frame(at, 30, |frame| {
            assert_eq!(
                input.frame(if mode == 0 { at + 1 } else { at }, frame),
                Err(if mode == 3 {
                    Error::Format
                } else {
                    Error::Time
                })
            );
        });
        until(|| matches!(worker.progress(), Progress::Ended(_)));
        assert_eq!(trace.lock().unwrap().creates, 0);
    }
}
#[test]
fn source_identity_and_duplicate_qualified_capture_are_not_rebound() {
    for changed in [false, true] {
        let origin = origin();
        let (mut worker, input) = spawn(
            screen(),
            origin,
            Arc::new(Mutex::new(Trace::default())),
            state(),
        );
        let mut series = Series::new(settings(), origin);
        let at = now(origin);
        if changed {
            feed(&mut series, &input, at, 30);
            let mut other = Series::new(settings(), origin);
            other.frame(now(origin).max(at + 1), 40, |frame| {
                let mut result = Ok(());
                for _ in 0..100 {
                    result = input.frame(Info::from_frame(frame).presentation_us(), frame);
                    if result.is_err() {
                        break;
                    }
                }
                assert_eq!(result, Err(Error::Changed));
            });
        } else {
            series.frame(at, 30, |frame| {
                input.frame(at, frame).unwrap();
                let mut result = Ok(());
                for _ in 0..100 {
                    result = input.frame(at, frame);
                    if result.is_err() {
                        break;
                    }
                }
                assert_eq!(result, Err(Error::Time));
            });
        }
        until(|| matches!(worker.progress(), Progress::Ended(_)));
    }
}

#[test]
fn stalled_codec_creates_a_new_epoch_after_full_retirement_without_source_time_rewrite() {
    let release = Release::new();
    let (tx, rx) = mpsc::channel();
    let trace = Arc::new(Mutex::new(Trace {
        encode_gate: Some(release.0.clone()),
        encode_at: Some(2),
        encode_started: Some(tx),
        ..Trace::default()
    }));
    let origin = origin();
    let (mut worker, input) = spawn(screen(), origin, trace.clone(), state());
    let mut series = Series::new(settings(), origin);
    feed(&mut series, &input, now(origin), 20);
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    thread::sleep(Duration::from_millis(1100));
    let capture = now(origin);
    feed(&mut series, &input, capture, 60);
    release.open();
    until(|| input.stats().epochs >= 2 && input.stats().packets >= 2);
    let stats = input.stats();
    assert!(stats.gap_resets >= 1);
    let facts = stats.last.unwrap();
    assert_eq!(facts.capture_us, capture);
    assert_eq!(facts.meta.pts.value, capture as i64);
    assert!(facts.at_us >= capture);
    let t = trace.lock().unwrap();
    assert!(t.creates >= 2 && t.drops >= 1);
    assert!(t.threads.iter().all(|id| *id == t.threads[0]));
    drop(t);
    assert_eq!(finish(&mut worker), Progress::Ended(Ok(())));
}

#[test]
fn late_encode_and_finish_errors_retire_publication_and_survive_actual_join() {
    for complete in [false, true] {
        let screen = screen();
        let origin = origin();
        let state = state();
        let (mut worker, input) = spawn(
            screen.clone(),
            origin,
            Arc::new(Mutex::new(Trace::default())),
            state.clone(),
        );
        let mut series = Series::new(settings(), origin);
        feed(&mut series, &input, now(origin), 30);
        until(|| input.stats().packets >= 1);
        let error = if complete {
            state.lock().unwrap().complete_error = true;
            video_encoder::Error::Platform("synthetic complete", -8)
        } else {
            let error = video_encoder::Error::Platform("synthetic late encode", -73);
            state.lock().unwrap().encode_error = Some(error);
            error
        };
        if complete {
            input.close();
        } else {
            feed(&mut series, &input, now(origin), 40);
        }
        until(|| matches!(worker.progress(), Progress::Ended(_)));
        assert_eq!(worker.progress(), Progress::Ended(Err(Error::Codec(error))));
        assert!(!screen.state().active);
        // The owner error above is explicit. No revision-scoped failure is
        // allowed to erase a newer publisher through the shared core state.
    }
}

#[test]
fn stale_input_after_end_cannot_clear_a_new_publisher_on_the_same_revision() {
    let screen = screen();
    let origin = origin();
    let (mut worker, input) = spawn(
        screen.clone(),
        origin,
        Arc::new(Mutex::new(Trace::default())),
        state(),
    );
    assert_eq!(finish(&mut worker), Progress::Ended(Ok(())));
    let mut header = vec![0, 0, 0, 1];
    header.extend(sps(
        settings(),
        Signal {
            constraints: 0x40,
            ..Signal::default()
        },
    ));
    header.extend([0, 0, 0, 1, 0x68, 0xce, 0x80]);
    let config = video_encoder::Config::from_annex_b(&header).unwrap();
    let mut source = screen
        .source_at_revision(screen.capture_revision().unwrap(), config.description())
        .unwrap();
    source.frame(1, true, &[0, 0, 0, 2, 0x65, 0x80]);
    assert!(screen.state().active);
    let mut series = Series::new(settings(), origin);
    series.frame(now(origin), 30, |frame| {
        assert_eq!(
            input.frame(Info::from_frame(frame).presentation_us(), frame),
            Err(Error::State)
        )
    });
    assert!(screen.state().active);
    assert_eq!(input.progress(), Progress::Ended(Ok(())));
}

#[test]
fn repeated_slow_warmup_without_any_output_is_bounded_and_requires_a_new_attempt() {
    let trace = Arc::new(Mutex::new(Trace::default()));
    let owner_trace = trace.clone();
    let state = state();
    let origin = origin();
    let (mut worker, input) = Worker::spawn_with(
        screen(),
        settings(),
        origin,
        &AtomicUsize::new(0),
        move || {
            thread::sleep(Duration::from_millis(1100));
            {
                let mut t = owner_trace.lock().unwrap();
                t.creates += 1;
                t.threads.push(thread::current().id());
            }
            Codec::with_test_session(
                settings(),
                NonSend {
                    inner: Fake(state.clone()),
                    trace: owner_trace.clone(),
                    _owner: Rc::new(()),
                },
            )
            .map_err(Error::Codec)
        },
    )
    .unwrap();
    let mut series = Series::new(settings(), origin);
    feed(&mut series, &input, now(origin), 30);
    until(|| matches!(worker.progress(), Progress::Ended(_)));
    assert_eq!(worker.progress(), Progress::Ended(Err(Error::Timeout)));
    assert_eq!(input.stats().packets, 0);
    let t = trace.lock().unwrap();
    assert_eq!(t.creates, 2);
    assert_eq!(t.drops, 2);
}

#[test]
fn core_rejection_of_codec_valid_oversized_packet_ends_owner_without_success_count() {
    let trace = Arc::new(Mutex::new(Trace {
        oversized_output: true,
        ..Trace::default()
    }));
    let screen = screen();
    let origin = origin();
    let (mut worker, input) = spawn(screen.clone(), origin, trace, state());
    let mut series = Series::new(settings(), origin);
    feed(&mut series, &input, now(origin), 30);
    until(|| matches!(worker.progress(), Progress::Ended(_)));
    assert_eq!(
        worker.progress(),
        Progress::Ended(Err(Error::Codec(video_encoder::Error::Bitstream)))
    );
    assert!(!screen.state().active);
    assert!(!screen.state().error.is_empty());
    assert_eq!(input.stats().packets, 0);
}

#[test]
fn first_static_image_waits_for_short_data_contention_instead_of_disappearing() {
    let origin = origin();
    let (mut worker, input) = spawn(
        screen(),
        origin,
        Arc::new(Mutex::new(Trace::default())),
        state(),
    );
    let release = Release::new();
    let gate = release.0.clone();
    let held = input.clone();
    let (locked_tx, locked_rx) = mpsc::channel();
    let holder = thread::spawn(move || {
        held.with_state_for_test(|| {
            locked_tx.send(()).unwrap();
            gate_wait(Some(gate));
        })
    });
    locked_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let producer = input.clone();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let sender = thread::spawn(move || {
        let mut series = Series::new(settings(), origin);
        series.frame(now(origin), 30, |frame| {
            entered_tx.send(()).unwrap();
            producer
                .frame(Info::from_frame(frame).presentation_us(), frame)
                .unwrap();
        });
        done_tx.send(()).unwrap();
    });
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(
        done_rx.recv_timeout(Duration::from_millis(50)),
        Err(mpsc::RecvTimeoutError::Timeout)
    );
    release.open();
    holder.join().unwrap();
    sender.join().unwrap();
    until(|| input.stats().packets >= 1);
    assert_eq!(input.stats().admitted, 1);
    assert_eq!(finish(&mut worker), Progress::Ended(Ok(())));
}
