//! Actual common SDK owner, FIFO, OS consumer thread and joint retirement.
//! Synthetic callbacks/pixels/consumer only; no encoder, recording or Apple SDK.
use super::*;
use crate::ios_screen::{
    Callbacks,
    frames::{
        Chroma, Key, Meta, Orientation, Tag, Time, VIDEO,
        ordered::Frame,
        pixels::{Info, Pixel},
    },
};
use localtake_native_core::Lifecycle;
use std::{
    rc::Rc,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread::{self, ThreadId},
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(5);
const PLAN: Plan = Plan {
    width: 4,
    height: 4,
};
fn meta(index: u64, received: Instant) -> Meta {
    Meta {
        pts: Time {
            value: 90_000 + index as i64 * 3_003,
            scale: 90_000,
            flags: 1,
            epoch: 0,
        },
        duration: Time {
            value: 1_001,
            scale: 30_000,
            flags: 1,
            epoch: 0,
        },
        received,
        orientation: Orientation::Exif(6),
    }
}
struct PixelBytes([u8; 24]);
// SAFETY: Fixed owned, tightly packed Y/UV planes remain alive through unlock.
unsafe impl Pixel for PixelBytes {
    fn info(&self) -> Info {
        Info {
            format: VIDEO,
            width: 4,
            height: 4,
            planes: 2,
            y_width: 4,
            y_height: 4,
            uv_width: 2,
            uv_height: 2,
            y_stride: 4,
            uv_stride: 4,
            bytes: 24,
        }
    }
    fn lock(&self) -> Result<()> {
        Ok(())
    }
    fn unlock(&self) -> Result<()> {
        Ok(())
    }
    unsafe fn plane(&self, index: usize) -> *const u8 {
        unsafe { self.0.as_ptr().add(if index == 0 { 0 } else { 16 }) }
    }
    fn tag(&self, key: Key) -> Tag {
        match key {
            Key::Transfer => Tag::Srgb,
            _ => Tag::Bt709,
        }
    }
    fn chroma(&self) -> Chroma {
        Chroma::Center
    }
}
struct Sdk {
    callbacks: Mutex<Option<Callbacks>>,
    calls: Mutex<Vec<(&'static str, ThreadId)>>,
    initial: usize,
    at: Instant,
    preflight: bool,
}
impl Sdk {
    fn new(initial: usize) -> Arc<Self> {
        Arc::new(Self {
            callbacks: Mutex::new(None),
            calls: Mutex::new(Vec::new()),
            initial,
            at: Instant::now(),
            preflight: false,
        })
    }
    fn cb(&self) -> Callbacks {
        self.callbacks.lock().unwrap().as_ref().unwrap().clone()
    }
    fn call(&self, name: &'static str) {
        self.calls
            .lock()
            .unwrap()
            .push((name, thread::current().id()));
    }
    fn count(&self, name: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, _)| *n == name)
            .count()
    }
    fn sample(&self, index: u64) -> bool {
        let cb = self.cb();
        cb.sample(0, false, || {
            cb.copy_ordered(meta(index, self.at), &PixelBytes([10 + index as u8; 24]))
        })
    }
}
struct Fake(Arc<Sdk>);
impl Backend for Fake {
    fn start(&mut self, cb: Callbacks) -> Result<()> {
        self.0.call("start");
        if self.0.preflight {
            return Err(Error::Unavailable);
        }
        *self.0.callbacks.lock().unwrap() = Some(cb.clone());
        cb.started(Ok(()));
        // Queue the finite prefix synchronously before the reader is spawned.
        for index in 0..self.0.initial {
            assert!(self.0.sample(index as u64));
        }
        Ok(())
    }
    fn check(&self) -> Result<()> {
        self.0.call("check");
        Ok(())
    }
    fn stop(&mut self, _: Callbacks) {
        self.0.call("stop");
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.0.call("drop");
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Good,
    FrameError,
    FramePanic,
    FinishError,
    FinishPanic,
    DropPanic,
}
#[derive(Debug)]
enum Event {
    Created(ThreadId),
    Frame(u64, Meta, usize, ThreadId),
    Finish(Result<()>, ThreadId),
    DropEntered(ThreadId),
    Dropped(ThreadId),
}
struct TestConsumer {
    // Explicitly !Send. The factory alone crosses the thread boundary.
    local: Rc<()>,
    send: mpsc::SyncSender<Event>,
    frame_gate: Option<mpsc::Receiver<()>>,
    drop_gate: Option<mpsc::Receiver<()>>,
    mode: Mode,
    at: Instant,
}
impl Consumer for TestConsumer {
    fn frame(&mut self, frame: &Frame) -> Result<()> {
        assert_eq!(Rc::strong_count(&self.local), 1);
        let index = frame.sequence() - 1;
        assert_eq!(frame.plan(), PLAN);
        assert_eq!(frame.bytes(), &[10 + index as u8; 24]);
        let expected = meta(index, self.at);
        let actual = frame.meta();
        assert_eq!(
            (
                actual.pts.value,
                actual.pts.scale,
                actual.pts.flags,
                actual.pts.epoch
            ),
            (
                expected.pts.value,
                expected.pts.scale,
                expected.pts.flags,
                expected.pts.epoch
            )
        );
        assert_eq!(
            (
                actual.duration.value,
                actual.duration.scale,
                actual.duration.flags,
                actual.duration.epoch
            ),
            (1_001, 30_000, 1, 0)
        );
        assert_eq!(actual.received, self.at);
        assert_eq!(actual.orientation, Orientation::Exif(6));
        assert_eq!(frame.chroma(), Chroma::Center);
        assert_eq!(
            frame.color(),
            crate::video_source::Color::Bt709Limited(crate::video_source::Transfer::Srgb)
        );
        assert_eq!(
            frame.relative_pts_ns().0,
            index * 33_366_666 + index * 2 / 3
        );
        self.send
            .send(Event::Frame(
                frame.sequence(),
                actual,
                frame.bytes().as_ptr() as usize,
                thread::current().id(),
            ))
            .unwrap();
        if let Some(gate) = self.frame_gate.take() {
            gate.recv_timeout(WAIT).unwrap();
        }
        match self.mode {
            Mode::FrameError => Err(Error::Format),
            Mode::FramePanic => panic!("synthetic consumer frame panic"),
            _ => Ok(()),
        }
    }
    fn finish(&mut self, input: Result<()>) -> Result<()> {
        self.send
            .send(Event::Finish(input, thread::current().id()))
            .unwrap();
        match self.mode {
            Mode::FinishError => Err(Error::Format),
            Mode::FinishPanic => panic!("synthetic consumer finish panic"),
            _ => Ok(()),
        }
    }
}
impl Drop for TestConsumer {
    fn drop(&mut self) {
        self.send
            .send(Event::DropEntered(thread::current().id()))
            .unwrap();
        if let Some(gate) = self.drop_gate.take() {
            gate.recv_timeout(WAIT).unwrap();
        }
        self.send
            .send(Event::Dropped(thread::current().id()))
            .unwrap();
        if self.mode == Mode::DropPanic {
            panic!("synthetic consumer destructor panic");
        }
    }
}
struct Harness {
    sdk: Arc<Sdk>,
    lifecycle: Lifecycle,
    sdk_occupied: Arc<AtomicBool>,
    occupied: Arc<AtomicBool>,
    wakes: Arc<AtomicUsize>,
}
impl Harness {
    fn new(initial: usize) -> Self {
        Self {
            sdk: Sdk::new(initial),
            lifecycle: Lifecycle::default(),
            sdk_occupied: Default::default(),
            occupied: Default::default(),
            wakes: Default::default(),
        }
    }
    fn open(
        &self,
        mode: Mode,
        frame_gate: Option<mpsc::Receiver<()>>,
        drop_gate: Option<mpsc::Receiver<()>>,
    ) -> (Owner<Fake>, mpsc::Receiver<Event>) {
        let (send, events) = mpsc::sync_channel(32);
        let at = self.sdk.at;
        let wakes = self.wakes.clone();
        let owner = Owner::start(
            Consent::app_screen(self.lifecycle.clone()).unwrap(),
            PLAN,
            self.sdk_occupied.clone(),
            self.occupied.clone(),
            Fake(self.sdk.clone()),
            Arc::new(move || {
                wakes.fetch_add(1, Ordering::AcqRel);
            }),
            move || {
                send.send(Event::Created(thread::current().id())).unwrap();
                Ok(TestConsumer {
                    local: Rc::new(()),
                    send,
                    frame_gate,
                    drop_gate,
                    mode,
                    at,
                })
            },
        )
        .unwrap();
        (owner, events)
    }
    fn end(&self, owner: &mut Owner<Fake>, result: Result<()>) {
        let until = Instant::now() + WAIT;
        loop {
            let phase = owner.poll();
            if matches!(phase, Phase::Ended(_)) {
                assert_eq!(phase, Phase::Ended(result));
                break;
            }
            assert!(Instant::now() < until, "owner never completed: {phase:?}");
            thread::yield_now();
        }
        assert!(
            owner.worker_result.is_some(),
            "actual join must be harvested"
        );
        assert!(!self.occupied.load(Ordering::Acquire));
        assert!(!self.sdk_occupied.load(Ordering::Acquire));
        assert_eq!(self.sdk.count("drop"), 1);
        assert!(
            self.sdk
                .calls
                .lock()
                .unwrap()
                .iter()
                .all(|(_, id)| *id == thread::current().id())
        );
        assert_eq!(owner.poll(), Phase::Ended(result));
    }
}
fn event(events: &mpsc::Receiver<Event>) -> Event {
    events.recv_timeout(WAIT).unwrap()
}
fn created(events: &mpsc::Receiver<Event>) -> ThreadId {
    let Event::Created(id) = event(events) else {
        panic!("expected worker construction");
    };
    assert_ne!(id, thread::current().id());
    id
}
fn frame(events: &mpsc::Receiver<Event>, sequence: u64, id: ThreadId) -> usize {
    let Event::Frame(actual, meta, pointer, on) = event(events) else {
        panic!("expected ordered frame");
    };
    assert_eq!((actual, on), (sequence, id));
    assert_eq!(meta.pts.value, 90_000 + (sequence as i64 - 1) * 3_003);
    pointer
}
fn finished(events: &mpsc::Receiver<Event>, expected: Result<()>, id: ThreadId) {
    assert!(matches!(event(events), Event::Finish(result, on) if result == expected && on == id));
}
fn dropped(events: &mpsc::Receiver<Event>, id: ThreadId) {
    assert!(matches!(event(events), Event::DropEntered(on) if on == id));
    assert!(matches!(event(events), Event::Dropped(on) if on == id));
}

#[test]
fn sdk_retired_first_keeps_joint_lease_and_gate_until_actual_consumer_drop_and_join() {
    let h = Harness::new(3);
    let (release, held) = mpsc::sync_channel(1);
    let (mut owner, events) = h.open(Mode::Good, None, Some(held));
    let lease = owner.lease();
    let mut updates = lease.updates();
    let id = created(&events);
    let pointers = [
        frame(&events, 1, id),
        frame(&events, 2, id),
        frame(&events, 3, id),
    ];
    assert_eq!(
        pointers
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        3
    );
    lease.request_close();
    assert_eq!(owner.poll(), Phase::Closing);
    h.sdk.cb().stopped(Ok(()));
    finished(&events, Ok(()), id);
    assert!(matches!(event(&events), Event::DropEntered(on) if on == id));
    assert_eq!(owner.poll(), Phase::Closing);
    assert_eq!(h.sdk.count("drop"), 1);
    assert!(!h.sdk_occupied.load(Ordering::Acquire));
    assert!(h.occupied.load(Ordering::Acquire));
    assert_eq!(*updates.borrow_and_update(), Phase::Closing);
    let other = Sdk::new(0);
    let attempted = Owner::start(
        Consent::app_screen(h.lifecycle.clone()).unwrap(),
        PLAN,
        h.sdk_occupied.clone(),
        h.occupied.clone(),
        Fake(other.clone()),
        Arc::new(|| {}),
        || -> Result<TestConsumer> {
            panic!("busy source constructed consumer");
        },
    );
    assert!(matches!(attempted, Err(Error::Busy)));
    assert_eq!(other.count("start"), 0);
    release.send(()).unwrap();
    assert!(matches!(event(&events), Event::Dropped(on) if on == id));
    h.end(&mut owner, Ok(()));
    assert_eq!(lease.phase(), Phase::Ended(Ok(())));
    assert_eq!(*updates.borrow_and_update(), Phase::Ended(Ok(())));
    let fresh = Harness {
        sdk_occupied: h.sdk_occupied.clone(),
        occupied: h.occupied.clone(),
        ..Harness::new(1)
    };
    let (mut next, events) = fresh.open(Mode::Good, None, None);
    let id = created(&events);
    frame(&events, 1, id);
    lease.request_close();
    h.sdk.cb().stopped(Err(Error::Platform));
    assert!(!h.sdk.cb().sample(0, true, || panic!("old SDK copied")));
    assert_eq!(owner.poll(), Phase::Ended(Ok(())));
    assert_eq!(next.poll(), Phase::Running);
    next.lease().request_close();
    next.poll();
    fresh.sdk.cb().stopped(Ok(()));
    finished(&events, Ok(()), id);
    dropped(&events, id);
    fresh.end(&mut next, Ok(()));
}

#[test]
fn consumer_join_first_keeps_sdk_and_joint_gates_until_real_stop_ack() {
    let h = Harness::new(1);
    let (mut owner, events) = h.open(Mode::Good, None, None);
    let id = created(&events);
    frame(&events, 1, id);
    owner.lease().request_close();
    owner.poll();
    finished(&events, Ok(()), id);
    dropped(&events, id);
    let until = Instant::now() + WAIT;
    while owner.worker_result.is_none() {
        assert_eq!(owner.poll(), Phase::Closing);
        assert!(Instant::now() < until);
        thread::yield_now();
    }
    assert!(h.occupied.load(Ordering::Acquire));
    assert!(h.sdk_occupied.load(Ordering::Acquire));
    assert_eq!(h.sdk.count("drop"), 0);
    h.sdk.cb().stopped(Ok(()));
    h.end(&mut owner, Ok(()));
}

#[test]
fn sleeping_reader_wakes_on_stop_and_notifications_are_one_bounded_token_and_one_reader() {
    let port = Port::new(PLAN).unwrap();
    let receive = port.attach_reader().unwrap();
    assert!(matches!(port.attach_reader(), Err(Error::Busy)));
    assert!(matches!(receive.try_recv(), Err(mpsc::TryRecvError::Empty)));
    for _ in 0..100 {
        port.reported_loss();
    }
    receive.recv_timeout(WAIT).unwrap();
    assert!(matches!(receive.try_recv(), Err(mpsc::TryRecvError::Empty)));
    let h = Harness::new(0);
    let (mut owner, events) = h.open(Mode::Good, None, None);
    let id = created(&events);
    for _ in 0..5 {
        assert_eq!(owner.poll(), Phase::Running);
    }
    assert!(matches!(events.try_recv(), Err(mpsc::TryRecvError::Empty)));
    owner.lease().request_close();
    owner.poll();
    h.sdk.cb().stopped(Ok(()));
    finished(&events, Ok(()), id);
    dropped(&events, id);
    h.end(&mut owner, Ok(()));
}

#[test]
fn full_port_including_held_consumer_frame_reports_loss_and_finishes_prefix_as_failed() {
    let h = Harness::new(3);
    let (release, held) = mpsc::sync_channel(1);
    let (mut owner, events) = h.open(Mode::Good, Some(held), None);
    let id = created(&events);
    frame(&events, 1, id);
    assert!(!h.sdk.sample(3));
    assert_eq!(owner.poll(), Phase::Closing);
    h.sdk.cb().stopped(Ok(()));
    assert_eq!(owner.poll(), Phase::Closing);
    assert_eq!(h.sdk.count("drop"), 0);
    release.send(()).unwrap();
    frame(&events, 2, id);
    frame(&events, 3, id);
    finished(&events, Err(Error::Loss), id);
    dropped(&events, id);
    h.end(&mut owner, Err(Error::Loss));
}

#[test]
fn admitted_callback_before_reservation_outlives_stop_ack_then_is_consumed_and_joined() {
    let h = Harness::new(0);
    let (mut owner, events) = h.open(Mode::Good, None, None);
    let id = created(&events);
    let cb = h.sdk.cb();
    let at = h.sdk.at;
    let (entered, wait) = mpsc::sync_channel(1);
    let (release, held) = mpsc::sync_channel(1);
    let copy = thread::spawn(move || {
        cb.sample(0, false, || {
            entered.send(()).unwrap();
            held.recv_timeout(WAIT).unwrap();
            cb.copy_ordered(meta(0, at), &PixelBytes([10; 24]))
        })
    });
    wait.recv_timeout(WAIT).unwrap();
    owner.lease().request_close();
    owner.poll();
    h.sdk.cb().stopped(Ok(()));
    assert_eq!(owner.poll(), Phase::Closing);
    assert!(matches!(events.try_recv(), Err(mpsc::TryRecvError::Empty)));
    assert!(h.occupied.load(Ordering::Acquire));
    release.send(()).unwrap();
    assert!(!copy.join().unwrap());
    owner.poll();
    frame(&events, 1, id);
    finished(&events, Ok(()), id);
    dropped(&events, id);
    h.end(&mut owner, Ok(()));
}

#[test]
fn consumer_errors_and_panics_close_input_before_held_drop_and_actual_join_is_not_faked() {
    for mode in [
        Mode::FrameError,
        Mode::FramePanic,
        Mode::FinishError,
        Mode::FinishPanic,
        Mode::DropPanic,
    ] {
        let h = Harness::new(1);
        let (release, held) = mpsc::sync_channel(1);
        let (mut owner, events) = h.open(mode, None, Some(held));
        let id = created(&events);
        frame(&events, 1, id);
        if matches!(
            mode,
            Mode::FinishError | Mode::FinishPanic | Mode::DropPanic
        ) {
            owner.lease().request_close();
            owner.poll();
        }
        if mode != Mode::FramePanic {
            finished(
                &events,
                if mode == Mode::FrameError {
                    Err(Error::Format)
                } else {
                    Ok(())
                },
                id,
            );
        }
        assert!(matches!(event(&events), Event::DropEntered(on) if on == id));
        assert_eq!(owner.poll(), Phase::Closing);
        assert_eq!(h.sdk.count("stop"), 1);
        h.sdk.cb().stopped(Ok(()));
        assert_eq!(owner.poll(), Phase::Closing);
        assert!(h.occupied.load(Ordering::Acquire));
        assert!(owner.worker_result.is_none());
        assert!(
            !h.sdk
                .cb()
                .sample(0, false, || panic!("failed consumer admitted more pixels"))
        );
        release.send(()).unwrap();
        assert!(matches!(event(&events), Event::Dropped(on) if on == id));
        h.end(
            &mut owner,
            Err(if matches!(mode, Mode::FrameError | Mode::FinishError) {
                Error::Format
            } else {
                Error::Thread
            }),
        );
    }
}

#[test]
fn factory_error_or_panic_joins_its_actual_thread_and_preflight_never_constructs_consumer() {
    for panic in [false, true] {
        let h = Harness::new(3);
        let (entered, wait) = mpsc::sync_channel(1);
        let mut owner = Owner::start(
            Consent::app_screen(h.lifecycle.clone()).unwrap(),
            PLAN,
            h.sdk_occupied.clone(),
            h.occupied.clone(),
            Fake(h.sdk.clone()),
            Arc::new(|| {}),
            move || -> Result<TestConsumer> {
                entered.send(thread::current().id()).unwrap();
                if panic {
                    panic!("synthetic factory panic");
                }
                Err(Error::Format)
            },
        )
        .unwrap();
        assert_ne!(wait.recv_timeout(WAIT).unwrap(), thread::current().id());
        let until = Instant::now() + WAIT;
        while h.sdk.count("stop") == 0 {
            owner.poll();
            assert!(Instant::now() < until);
            thread::yield_now();
        }
        assert!(h.occupied.load(Ordering::Acquire));
        h.sdk.cb().stopped(Ok(()));
        h.end(
            &mut owner,
            Err(if panic { Error::Thread } else { Error::Format }),
        );
    }
    let mut h = Harness::new(0);
    Arc::get_mut(&mut h.sdk).unwrap().preflight = true;
    let result = Owner::start(
        Consent::app_screen(h.lifecycle.clone()).unwrap(),
        PLAN,
        h.sdk_occupied.clone(),
        h.occupied.clone(),
        Fake(h.sdk.clone()),
        Arc::new(|| {}),
        || -> Result<TestConsumer> {
            panic!("preflight constructed consumer");
        },
    );
    assert!(matches!(result, Err(Error::Unavailable)));
    assert!(!h.occupied.load(Ordering::Acquire));
    assert!(!h.sdk_occupied.load(Ordering::Acquire));
    assert_eq!(h.sdk.count("drop"), 1);
}

#[test]
fn brief_lifecycle_interrupt_with_held_reader_never_resumes_or_completes_successfully() {
    let h = Harness::new(1);
    let (release, held) = mpsc::sync_channel(1);
    let (mut owner, events) = h.open(Mode::Good, Some(held), None);
    let id = created(&events);
    frame(&events, 1, id);
    h.lifecycle.suspend();
    h.lifecycle.resume();
    assert_eq!(owner.poll(), Phase::Closing);
    h.sdk.cb().stopped(Ok(()));
    assert_eq!(owner.poll(), Phase::Closing);
    assert!(
        !h.sdk
            .cb()
            .sample(0, false, || panic!("resumed old original"))
    );
    release.send(()).unwrap();
    finished(&events, Err(Error::Interrupted), id);
    dropped(&events, id);
    h.end(&mut owner, Err(Error::Interrupted));
}

#[test]
fn failed_stop_retains_both_gates_after_consumer_thread_has_actually_joined() {
    let h = Harness::new(1);
    let (mut owner, events) = h.open(Mode::Good, None, None);
    let id = created(&events);
    frame(&events, 1, id);
    owner.lease().request_close();
    owner.poll();
    h.sdk.cb().stopped(Err(Error::Platform));
    assert_eq!(owner.poll(), Phase::Retained(Error::Platform));
    // Input was gracefully closed before the stop failure; the worker may have
    // observed either that closure or the later failure. Neither retires SDK.
    let Event::Finish(input, on) = event(&events) else {
        panic!("missing finish");
    };
    assert_eq!(on, id);
    assert!(input == Ok(()) || input == Err(Error::Platform));
    dropped(&events, id);
    let until = Instant::now() + WAIT;
    while owner.worker_result.is_none() {
        assert_eq!(owner.poll(), Phase::Retained(Error::Platform));
        assert!(Instant::now() < until);
        thread::yield_now();
    }
    assert_eq!(h.sdk.count("drop"), 0);
    assert!(h.sdk_occupied.load(Ordering::Acquire));
    assert!(h.occupied.load(Ordering::Acquire));
    h.sdk.cb().stopped(Ok(()));
    assert_eq!(owner.poll(), Phase::Retained(Error::Platform));
    drop(owner);
    // Only bounded synthetic SDK Rust ownership/gates remain; OS thread joined.
    assert!(h.occupied.load(Ordering::Acquire));
    assert!(h.sdk_occupied.load(Ordering::Acquire));
    assert_eq!(h.sdk.count("drop"), 0);
}
