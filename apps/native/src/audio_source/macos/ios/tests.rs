use super::super::queue::{self, Owned, Permit, Registration};
use super::*;
use crate::{
    audio_source::{Control, Correlation, Format, State, timeline::tests::writer},
    ios_audio::session::{Close, tests::QueueFixture},
};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

struct Properties(Mutex<PropertyData>);
struct PropertyData {
    stream: ffi::StreamFormat,
    size_delta: i32,
    error: i32,
    running: u32,
    reads: Vec<u32>,
}
impl Properties {
    fn new(stream: ffi::StreamFormat) -> Box<Self> {
        Box::new(Self(Mutex::new(PropertyData {
            stream,
            size_delta: 0,
            error: 0,
            running: 7,
            reads: Vec::new(),
        })))
    }
    fn queue(&self) -> *mut ffi::Queue {
        ptr::from_ref(self).cast_mut().cast()
    }
}
unsafe extern "C" fn get(
    queue: *mut ffi::Queue,
    property: u32,
    value: *mut c_void,
    bytes: *mut u32,
) -> i32 {
    let properties = unsafe { &*queue.cast::<Properties>() };
    let mut d = properties.0.lock().unwrap();
    d.reads.push(property);
    if d.error != 0 {
        return d.error;
    }
    let (source, length) = match property {
        ffi::STREAM_DESCRIPTION => (
            ptr::from_ref(&d.stream).cast::<u8>(),
            size_of::<ffi::StreamFormat>(),
        ),
        ffi::IS_RUNNING => (ptr::from_ref(&d.running).cast::<u8>(), size_of::<u32>()),
        _ => return -90, // No queue UID property exists in this synthetic API.
    };
    if unsafe { *bytes as usize } < length {
        return -91;
    }
    unsafe {
        ptr::copy_nonoverlapping(source, value.cast(), length);
        *bytes = (length as i32 + d.size_delta) as u32;
    }
    0
}
static API: Api = Api { get };

#[test]
fn queue_readback_requires_exact_session_format_and_property_sizes_without_uid_calls() {
    let mut session = QueueFixture::new();
    let b = Binding::new(session.access()).unwrap();
    let p = Properties::new(b.stream);
    assert_eq!(b.check(&API, p.queue(), false), Ok(()));
    assert_eq!(*p.0.lock().unwrap().reads, [ffi::STREAM_DESCRIPTION]);
    assert_eq!(b.check(&API, p.queue(), true), Ok(())); // Any nonzero running UInt32.
    assert_eq!(
        b.check(&API, ptr::null_mut(), false),
        Err(Error::Unavailable)
    );
    for case in 0..12 {
        let mut actual = b.stream;
        match case {
            0 => actual.sample_rate = 44100.0,
            1 => actual.sample_rate = f64::NAN,
            2 => actual.channels = 1,
            3 => actual.flags = 1,
            4 => actual.format = 0,
            5 => actual.bytes_per_packet += 4,
            6 => actual.frames_per_packet = 2,
            7 => actual.bytes_per_frame += 4,
            8 => actual.bits = 16,
            9 => actual.reserved = 1,
            10 | 11 => {}
            _ => unreachable!(),
        }
        let p = Properties::new(actual);
        if case == 10 {
            p.0.lock().unwrap().size_delta = -1;
        }
        if case == 11 {
            p.0.lock().unwrap().error = -92;
        }
        assert!(b.check(&API, p.queue(), false).is_err(), "case {case}");
        assert_eq!(p.0.lock().unwrap().reads, [ffi::STREAM_DESCRIPTION]);
    }
    p.0.lock().unwrap().running = 0;
    assert_eq!(b.check(&API, p.queue(), true), Err(Error::Unavailable));
    assert_eq!(b.check(&API, p.queue(), false), Ok(())); // No premature IsRunning after Start.
    assert_eq!(session.close(), Ok(Close::Closed));
}

#[test]
fn retired_session_rejects_bind_and_readback_before_any_native_getter() {
    let mut session = QueueFixture::new();
    let access = session.access();
    let b = Binding::new(access.clone()).unwrap();
    let p = Properties::new(b.stream);
    session.revoker()();
    assert!(Binding::new(access).is_err());
    assert_eq!(b.check(&API, p.queue(), true), Err(Error::Unavailable));
    assert!(p.0.lock().unwrap().reads.is_empty());
    assert_eq!(session.close(), Ok(Close::Closed));
}

#[derive(Default)]
struct Trace {
    calls: Mutex<Vec<&'static str>>,
    recycled: AtomicUsize,
    slot: Arc<AtomicBool>,
    dispose_error: AtomicBool,
    start_error: AtomicBool,
    stop_error: AtomicBool,
    revoke: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    hold_drain: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
    start_delay_ms: AtomicU64,
    origin: Mutex<Option<Instant>>,
    clock_anchor: Mutex<Option<Instant>>,
    hold_callbacks: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
    timing: Mutex<Vec<String>>,
}
impl Trace {
    fn add(&self, value: &'static str) {
        self.calls.lock().unwrap().push(value);
    }
    fn rows(&self) -> Vec<&'static str> {
        self.calls.lock().unwrap().clone()
    }
    fn time(&self, event: String) {
        let local_ns = self.origin.lock().unwrap().map(|o| o.elapsed().as_nanos());
        self.timing
            .lock()
            .unwrap()
            .push(format!("local_ns={local_ns:?} {event}"));
    }
    fn times(&self) -> Vec<String> {
        self.timing.lock().unwrap().clone()
    }
}
struct Fake<'a, 'scope> {
    properties: Box<Properties>,
    binding: Binding,
    callback: InputCallback<'a>,
    trace: Arc<Trace>,
    begin: Mutex<Option<mpsc::Sender<()>>>,
    producer: Mutex<Option<std::thread::ScopedJoinHandle<'scope, ()>>>,
    _permit: Permit,
}
impl Fake<'_, '_> {
    fn join_batch(&self) {
        // No start (or a failed start) must also release the idle executor.
        self.begin.lock().unwrap().take();
        if let Some(producer) = self.producer.lock().unwrap().take() {
            producer.join().unwrap();
            self.trace.time("start_batch_joined".into());
        }
    }
}
fn produce(callback: InputCallback<'_>, queue: usize, trace: Arc<Trace>) {
    if let Some((entered, release)) = trace.hold_callbacks.lock().unwrap().take() {
        entered.send(()).unwrap();
        release.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    let anchor = trace.clock_anchor.lock().unwrap().unwrap();
    for n in 0..5 {
        // Absolute synthetic acquisition deadlines: a late wake catches up
        // rather than adding five independent sleep overruns to Start.
        let deadline = anchor + Duration::from_millis(n * 20);
        if let Some(wait) = deadline.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        let mut bytes: Vec<u8> = (0..960)
            .flat_map(|_| [0.25f32, -0.5].into_iter().flat_map(f32::to_le_bytes))
            .collect();
        let mut buffer = super::super::tests::buffer(&mut bytes);
        let stamp = super::super::tests::stamp((n * 960) as f64, 1_000_000_000 + n * 20_000_000);
        trace.time(format!(
            "callback_before index={n} sample_position={} host_ticks={} timebase=1/1 mapped_hns={}",
            n * 960,
            1_000_000_000 + n * 20_000_000,
            10_000_000 + n * 200_000
        ));
        unsafe {
            callback.receive(
                ptr::without_provenance_mut(queue),
                &mut buffer,
                &stamp,
                0,
                ptr::null(),
                || {
                    trace.recycled.fetch_add(1, Ordering::AcqRel);
                    bytes.fill(0); // SDK memory reuse must not alter delivered copies.
                    Ok(())
                },
            );
        }
        trace.time(format!(
            "callback_after index={n} recycled={}",
            trace.recycled.load(Ordering::Acquire)
        ));
    }
}
impl Registration for Fake<'_, '_> {
    fn preflight(&self) -> Result<()> {
        self.binding.check(&API, self.properties.queue(), false)
    }
    fn authorized(&self) -> bool {
        self.binding.access.check().is_ok()
    }
    fn check_route(&self) -> Result<()> {
        self.binding.check(&API, self.properties.queue(), true)
    }
    fn check_event(&self) -> Result<()> {
        self.binding.access.check()?;
        self.callback.events.check()
    }
    fn start(&mut self) -> Result<()> {
        self.trace.add("start");
        self.trace.time(format!(
            "start_enter delay_ms={}",
            self.trace.start_delay_ms.load(Ordering::Acquire)
        ));
        if self.trace.start_error.load(Ordering::Acquire) {
            return Err(Error::Platform("synthetic Start", -93));
        }
        std::thread::sleep(Duration::from_millis(
            self.trace.start_delay_ms.load(Ordering::Acquire),
        ));
        self.begin.lock().unwrap().take().unwrap().send(()).unwrap();
        // These two negative fixtures deliberately withhold Start's return:
        // revoke before ANY delivery, or present an already stale first PTS.
        if self.trace.start_delay_ms.load(Ordering::Acquire) != 0
            || self.trace.revoke.lock().unwrap().is_some()
        {
            self.join_batch();
        }
        if let Some(revoke) = self.trace.revoke.lock().unwrap().take() {
            revoke();
            unsafe {
                self.callback.receive(
                    self.properties.queue(),
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                    ptr::null(),
                    || panic!("revoked recycle"),
                );
            }
        }
        let result = self.binding.check(&API, self.properties.queue(), false);
        self.trace.time("start_returned".into());
        result
    }
    fn drain_callbacks(&self) {
        self.trace.add("drain");
        self.join_batch();
        if let Some((entered, release)) = self.trace.hold_drain.lock().unwrap().take() {
            entered.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(5)).unwrap();
        }
    }
    fn stop(&mut self) -> Result<()> {
        self.trace.add("stop");
        if self.trace.stop_error.load(Ordering::Acquire) {
            Err(Error::Platform("synthetic Stop", -94))
        } else {
            Ok(())
        }
    }
    fn dispose(&mut self) -> Result<()> {
        self.trace.add("dispose");
        self.callback.events.close();
        if self.trace.dispose_error.load(Ordering::Acquire) {
            Err(Error::Release("synthetic Dispose", -95))
        } else {
            Ok(())
        }
    }
}
impl Drop for Fake<'_, '_> {
    fn drop(&mut self) {
        // Both before Start and after the shared owner closes its pool, null
        // extents must be ignored without reads or a recycle attempt.
        unsafe {
            self.callback.receive(
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
                0,
                ptr::null(),
                || panic!("late recycle"),
            );
        }
        self.trace.add("drop");
    }
}
fn run(control: Control, access: Access, trace: Arc<Trace>) -> Result<()> {
    *trace.origin.lock().unwrap() = Some(control.plan.origin());
    let binding = Binding::new(access.clone())?;
    let properties = Properties::new(binding.stream);
    let events = events::Slot::new();
    let token = events.reserve()?;
    token.bind(properties.queue())?;
    let (producer, mut consumer) = input::pool(binding.stream, input::Timebase::new(1, 1)?)?;
    let data = Callback::new(producer);
    let callback = InputCallback {
        access,
        data: data.clone(),
        events: token,
    };
    unsafe {
        callback.receive(
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
            0,
            ptr::null(),
            || panic!("early recycle"),
        );
    }
    assert!(consumer.next()?.is_none());
    std::thread::scope(|scope| {
        let (begin, started) = mpsc::channel();
        let worker_callback = callback.clone();
        let worker_trace = trace.clone();
        let queue = properties.queue().addr();
        let producer = scope.spawn(move || {
            if started.recv().is_ok() {
                produce(worker_callback, queue, worker_trace);
            }
        });
        let registration = Fake {
            properties,
            binding,
            callback,
            _permit: Permit::acquire(&trace.slot)?,
            trace: trace.clone(),
            begin: Mutex::new(Some(begin)),
            producer: Mutex::new(Some(producer)),
        };
        let origin = control.plan.origin();
        queue::run(Owned::new(registration, data), consumer, control, || {
            let now = Instant::now();
            *trace.clock_anchor.lock().unwrap() = Some(now);
            trace.time(format!(
                "correlation before_ns={} after_ns={} qpc_hns=10000000",
                now.duration_since(origin).as_nanos(),
                now.duration_since(origin).as_nanos()
            ));
            Correlation::new(origin, now, 10_000_000, now)
        })
    })
}
async fn state(state: &mut tokio::sync::watch::Receiver<State>, prepared: bool) {
    tokio::time::timeout(
        Duration::from_secs(5),
        state.wait_for(|s| {
            if prepared {
                matches!(s, State::Prepared(_))
            } else {
                matches!(s, State::Ended(_))
            }
        }),
    )
    .await
    .unwrap()
    .unwrap();
}
async fn delivered(
    o: &super::super::tests::Observed,
    status: &tokio::sync::watch::Receiver<State>,
    trace: &Trace,
) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while o
            .rows
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.1.len())
            .sum::<usize>()
            != 9600
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        let samples: usize = o.rows.lock().unwrap().iter().map(|r| r.1.len()).sum();
        panic!("iOS audio delivery predicate samples==9600: actual={samples}, state={:?}, recycled={}, calls={:?}, timing={:?}", *status.borrow(), trace.recycled.load(Ordering::Acquire), trace.rows(), trace.times());
    });
}

#[tokio::test(flavor = "current_thread")]
async fn explicit_live_start_delivers_owned_stereo_pcm_and_joins_before_session_cleanup() {
    let mut session = QueueFixture::new();
    let access = session.access();
    let before = session.calls();
    let trace = Arc::new(Trace::default());
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *trace.hold_callbacks.lock().unwrap() = Some((entered_tx, release_rx));
    let t = trace.clone();
    let (mut source, mut status) = access
        .spawn_live(Instant::now(), move |c, a| run(c, a, t))
        .unwrap();
    state(&mut status, true).await;
    assert!(trace.rows().is_empty());
    let observed = Arc::new(super::super::tests::Observed::default());
    source.start_live(observed.clone()).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    tokio::time::timeout(
        Duration::from_secs(5),
        status.wait_for(|s| *s == State::Running),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(trace.recycled.load(Ordering::Acquire), 0);
    assert!(observed.rows.lock().unwrap().is_empty());
    assert!(trace.times().iter().any(|t| t.contains("start_returned")));
    assert!(
        !trace
            .times()
            .iter()
            .any(|t| t.contains("start_batch_joined"))
    );
    release_tx.send(()).unwrap();
    delivered(&observed, &status, &trace).await;
    assert_eq!(source.close().await, Ok(()));
    assert_eq!(session.calls(), before); // No native session getter/mutation on worker/callback.
    assert!(access.check().is_err());
    assert_eq!(session.close(), Ok(Close::Closed));
    assert!(!session.occupied());
    assert!(!trace.slot.load(Ordering::Acquire));
    assert_eq!(
        trace.rows(),
        ["start", "drain", "stop", "dispose", "drain", "drop"]
    );
    assert_eq!(trace.recycled.load(Ordering::Acquire), 5);
    let timing = trace.times();
    assert!(timing.iter().any(|t| t.contains("correlation before_ns=")));
    assert_eq!(
        timing
            .iter()
            .filter(|t| t.contains("callback_before"))
            .count(),
        5
    );
    assert_eq!(
        timing
            .iter()
            .filter(|t| t.contains("callback_after"))
            .count(),
        5
    );
    assert!(timing.iter().any(|t| t.contains("start_batch_joined")));
    let rows = observed.rows.lock().unwrap();
    assert_eq!(rows.len(), 5);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row.0, rows[0].0 + i as u64 * 960);
        assert_eq!(row.1, [0.25, -0.5].repeat(960));
    }
}

#[tokio::test(flavor = "current_thread")]
async fn recording_requires_bound_start_and_preserves_the_exact_4800_frame_wav() {
    let mut session = QueueFixture::new();
    let access = session.access();
    let (clock, plan, wire) = crate::media_take::tests::prepared_plan();
    let format = Format::float(access.settings()).unwrap();
    let (root, _archive, mut take, samples) = writer(plan.clone(), format).await;
    let trace = Arc::new(Trace::default());
    let t = trace.clone();
    let (mut source, mut status) = access
        .spawn_recording(plan.clone(), move |c, a| run(c, a, t))
        .unwrap();
    state(&mut status, true).await;
    assert!(trace.rows().is_empty());
    let observed = Arc::new(super::super::tests::Observed::default());
    source.observe(observed.clone()).unwrap();
    let (start, stop) = crate::media_take::tests::start_plan(&clock, &plan, wire);
    take.start(start.clone()).unwrap();
    source.start(start, samples).unwrap();
    delivered(&observed, &status, &trace).await;
    assert_eq!(source.close().await, Ok(()));
    assert_eq!(session.close(), Ok(Close::Closed));
    let report = take.close(Some(stop)).await.unwrap();
    assert_eq!(report.segments.len(), 1);
    assert_eq!(report.segments[0].sample_count, Some(4800));
    assert_eq!(report.segments[0].byte_length, 38456);
    let mut waves = Vec::new();
    fn visit(at: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(at).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                visit(&p, found);
            } else if p.extension().is_some_and(|e| e == "wav") {
                found.push(p);
            }
        }
    }
    visit(root.path(), &mut waves); // This test's fresh TempDir only.
    assert_eq!(waves.len(), 1);
    let wav = std::fs::read(&waves[0]).unwrap();
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(&wav[48..52], b"data");
    assert_eq!(
        &wav[56..],
        &[0.25f32, -0.5]
            .repeat(4800)
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>()
    );
    assert_eq!(std::fs::read(&waves[0]).unwrap(), wav);
}

#[tokio::test(flavor = "current_thread")]
async fn session_retirement_before_first_delivery_discards_all_copied_tail() {
    let mut session = QueueFixture::new();
    let access = session.access();
    let trace = Arc::new(Trace::default());
    *trace.revoke.lock().unwrap() = Some(session.revoker());
    let t = trace.clone();
    let (mut source, mut status) = access
        .spawn_live(Instant::now(), move |c, a| run(c, a, t))
        .unwrap();
    state(&mut status, true).await;
    let observed = Arc::new(super::super::tests::Observed::default());
    source.start_live(observed.clone()).unwrap();
    state(&mut status, false).await;
    assert_eq!(source.close().await, Err(Error::Unavailable));
    assert!(observed.rows.lock().unwrap().is_empty());
    assert!(observed.closed.load(Ordering::Acquire));
    assert_eq!(trace.recycled.load(Ordering::Acquire), 5);
    assert_eq!(session.close(), Ok(Close::Closed));
    assert!(!session.occupied());
}

#[tokio::test(flavor = "current_thread")]
async fn drain_and_actual_source_join_precede_main_thread_session_deactivation() {
    let mut session = QueueFixture::new();
    let access = session.access();
    let trace = Arc::new(Trace::default());
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *trace.hold_drain.lock().unwrap() = Some((entered_tx, release_rx));
    let t = trace.clone();
    let (mut source, mut status) = access
        .spawn_live(Instant::now(), move |c, a| run(c, a, t))
        .unwrap();
    state(&mut status, true).await;
    source.request_close();
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(session.close(), Ok(Close::Pending));
    assert!(session.occupied());
    assert!(!session.calls().contains(&"deactivate"));
    release_tx.send(()).unwrap();
    assert_eq!(source.close().await, Err(Error::Unavailable));
    assert_eq!(session.close(), Ok(Close::Closed));
    assert_eq!(trace.rows(), ["drain", "dispose", "drain", "drop"]);
    assert_eq!(trace.recycled.load(Ordering::Acquire), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn close_joins_the_actual_callback_executor_before_stop_and_session_cleanup() {
    let mut session = QueueFixture::new();
    let access = session.access();
    let trace = Arc::new(Trace::default());
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *trace.hold_callbacks.lock().unwrap() = Some((entered_tx, release_rx));
    let t = trace.clone();
    let (mut source, mut status) = access
        .spawn_live(Instant::now(), move |c, a| run(c, a, t))
        .unwrap();
    state(&mut status, true).await;
    let observed = Arc::new(super::super::tests::Observed::default());
    source.start_live(observed.clone()).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    tokio::time::timeout(
        Duration::from_secs(5),
        status.wait_for(|s| *s == State::Running),
    )
    .await
    .unwrap()
    .unwrap();
    source.request_close();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !trace.rows().contains(&"drain") {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(trace.rows(), ["start", "drain"]);
    assert!(
        !trace
            .times()
            .iter()
            .any(|t| t.contains("start_batch_joined"))
    );
    assert_eq!(session.close(), Ok(Close::Pending));
    assert!(session.occupied());
    assert!(!session.calls().contains(&"deactivate"));
    release_tx.send(()).unwrap();
    // Pending close already retired Access; the final event check must retain
    // that error after the actual executor join rather than report success.
    assert_eq!(source.close().await, Err(Error::Unavailable));
    assert_eq!(*status.borrow(), State::Ended(Err(Error::Unavailable)));
    assert!(
        trace
            .times()
            .iter()
            .any(|t| t.contains("start_batch_joined"))
    );
    assert_eq!(
        trace.rows(),
        ["start", "drain", "stop", "dispose", "drain", "drop"]
    );
    assert_eq!(trace.recycled.load(Ordering::Acquire), 0);
    assert!(observed.rows.lock().unwrap().is_empty());
    assert!(observed.closed.load(Ordering::Acquire));
    assert_eq!(session.close(), Ok(Close::Closed));
    assert!(!session.occupied());
    assert!(!trace.slot.load(Ordering::Acquire));
}

#[tokio::test(flavor = "current_thread")]
async fn partial_start_stop_and_uncertain_dispose_keep_correct_release_and_session_ownership() {
    for case in 0..3 {
        let mut session = QueueFixture::new();
        let access = session.access();
        let trace = Arc::new(Trace::default());
        trace.start_error.store(case == 0, Ordering::Release);
        trace.stop_error.store(case == 1, Ordering::Release);
        trace.dispose_error.store(case == 2, Ordering::Release);
        let t = trace.clone();
        let (mut source, mut status) = access
            .spawn_live(Instant::now(), move |c, a| run(c, a, t))
            .unwrap();
        state(&mut status, true).await;
        let observed = Arc::new(super::super::tests::Observed::default());
        source.start_live(observed.clone()).unwrap();
        if case == 0 {
            state(&mut status, false).await;
        } else {
            delivered(&observed, &status, &trace).await;
        }
        let result = source.close().await;
        assert_eq!(
            result,
            Err(match case {
                0 => Error::Platform("synthetic Start", -93),
                1 => Error::Platform("synthetic Stop", -94),
                _ => Error::Release("synthetic Dispose", -95),
            })
        );
        assert_eq!(trace.slot.load(Ordering::Acquire), case == 2);
        if case == 2 {
            assert!(matches!(
                session.close(),
                Err(crate::ios_audio::session::Error::Release(_))
            ));
            assert!(session.occupied());
            assert!(!session.calls().contains(&"deactivate"));
            assert!(!trace.rows().contains(&"drop"));
            // One tiny synthetic registration is deliberately retained. It
            // owns no native queue, callback thread or real session.
        } else {
            assert_eq!(session.close(), Ok(Close::Closed));
            assert!(!session.occupied());
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn delayed_callback_batch_keeps_timestamp_rejection_and_reports_terminal_source_state() {
    let mut session = QueueFixture::new();
    let access = session.access();
    let trace = Arc::new(Trace::default());
    trace.start_delay_ms.store(1200, Ordering::Release);
    let t = trace.clone();
    let (mut source, mut status) = access
        .spawn_live(Instant::now(), move |c, a| run(c, a, t))
        .unwrap();
    state(&mut status, true).await;
    let observed = Arc::new(super::super::tests::Observed::default());
    source.start_live(observed.clone()).unwrap();
    state(&mut status, false).await;
    assert_eq!(source.close().await, Err(Error::Timestamp));
    assert!(observed.rows.lock().unwrap().is_empty());
    assert!(observed.closed.load(Ordering::Acquire));
    assert_eq!(trace.recycled.load(Ordering::Acquire), 5);
    assert_eq!(
        trace.rows(),
        ["start", "drain", "stop", "dispose", "drain", "drop"]
    );
    assert_eq!(session.close(), Ok(Close::Closed));
    assert!(!session.occupied());
    assert!(!trace.slot.load(Ordering::Acquire));
}
