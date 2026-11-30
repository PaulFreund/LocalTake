use super::super::tests::{Observed, buffer, pair, settings, stamp};
use super::*;
use std::{
    ptr,
    sync::{Mutex, mpsc},
    thread::{self, JoinHandle},
};

struct Access {
    policy: AtomicBool,
    authorization: AtomicBool,
    route: AtomicBool,
    preflights: std::sync::atomic::AtomicUsize,
    checks: std::sync::atomic::AtomicUsize,
    routes: std::sync::atomic::AtomicUsize,
    hold: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
    check_hold: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
    route_hold: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
}
impl Default for Access {
    fn default() -> Self {
        Self {
            policy: AtomicBool::new(true),
            authorization: AtomicBool::new(true),
            route: AtomicBool::new(true),
            preflights: 0.into(),
            checks: 0.into(),
            routes: 0.into(),
            hold: Mutex::new(None),
            check_hold: Mutex::new(None),
            route_hold: Mutex::new(None),
        }
    }
}
impl Access {
    fn preflight(&self) -> Result<()> {
        self.preflights.fetch_add(1, Ordering::AcqRel);
        let hold = self.hold.lock().unwrap().take();
        if let Some((entered, release)) = hold {
            entered.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(3)).unwrap();
        }
        if self.policy.load(Ordering::Acquire) && self.authorization.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err(Error::Permission)
        }
    }
    fn authorized(&self) -> bool {
        self.checks.fetch_add(1, Ordering::AcqRel);
        let hold = self.check_hold.lock().unwrap().take();
        if let Some((entered, release)) = hold {
            entered.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(3)).unwrap();
        }
        self.authorization.load(Ordering::Acquire)
    }
    fn check_route(&self) -> Result<()> {
        self.routes.fetch_add(1, Ordering::AcqRel);
        let hold = self.route_hold.lock().unwrap().take();
        if let Some((entered, release)) = hold {
            entered.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(3)).unwrap();
        }
        if self.route.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err(Error::Unavailable)
        }
    }
}

#[derive(Default)]
struct Trace(Mutex<Vec<&'static str>>);
impl Trace {
    fn add(&self, value: &'static str) {
        self.0.lock().unwrap().push(value);
    }
    fn rows(&self) -> Vec<&'static str> {
        self.0.lock().unwrap().clone()
    }
}
struct Fake {
    trace: Arc<Trace>,
    _permit: Permit,
    start: Result<()>,
    stop: Result<()>,
    dispose: Result<()>,
    access: Arc<Access>,
}
impl Registration for Fake {
    fn preflight(&self) -> Result<()> {
        self.access.preflight()?;
        self.access.check_route()
    }
    fn authorized(&self) -> bool {
        self.access.authorized()
    }
    fn check_route(&self) -> Result<()> {
        self.access.check_route()
    }
    fn check_event(&self) -> Result<()> {
        Ok(())
    }
    fn start(&mut self) -> Result<()> {
        self.trace.add("start");
        self.start
    }
    fn drain_callbacks(&self) {
        self.trace.add("drain");
    }
    fn stop(&mut self) -> Result<()> {
        self.trace.add("stop");
        self.stop
    }
    fn dispose(&mut self) -> Result<()> {
        self.trace.add("dispose");
        self.dispose
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.trace.add("drop");
    }
}
fn fake() -> (Owned<Fake>, input::Consumer, Arc<Trace>, Arc<AtomicBool>) {
    let (p, c) = pair();
    let trace = Arc::new(Trace::default());
    let slot = Arc::new(AtomicBool::new(false));
    let r = Fake {
        trace: trace.clone(),
        _permit: Permit::acquire(&slot).unwrap(),
        start: Ok(()),
        stop: Ok(()),
        dispose: Ok(()),
        access: Arc::new(Access::default()),
    };
    (Owned::new(r, Callback::new(p)), c, trace, slot)
}

fn scoped_admission() -> (
    super::super::selection::Input,
    super::super::selection::Room,
    super::super::selection::Admission,
) {
    use super::super::selection::Input;
    let saved = Arc::new(Mutex::new(None));
    let observed = saved.clone();
    let mut input = Input::new(
        "private-mac-input".into(),
        settings(),
        localtake_native_core::Lifecycle::default(),
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(true)),
        Arc::new(move |_, _, _, admission| {
            *observed.lock().unwrap() = Some(admission);
            Err(Error::Unavailable)
        }),
    )
    .unwrap();
    let room = input.bind();
    let crate::media_recorder::Spec::Audio {
        live_source: Some(live),
        ..
    } = room.spec()
    else {
        panic!()
    };
    assert_eq!(live(Instant::now()).err(), Some(Error::Unavailable));
    let admission = saved.lock().unwrap().take().unwrap();
    (input, room, admission)
}
fn guard_fake(
    mut old: Owned<Fake>,
    admission: super::super::selection::Admission,
) -> Owned<super::super::selection::Guarded<Fake>> {
    let inner = old.registration.take().unwrap();
    let callback = old.callback.clone();
    old.closed = Some(Ok(()));
    Owned::new(
        super::super::selection::Guarded { inner, admission },
        callback,
    )
}

#[test]
fn scoped_room_revocation_still_stops_disposes_and_releases_the_queue_slot() {
    let (_input, room, admission) = scoped_admission();
    let (owner, _consumer, trace, slot) = fake();
    let mut owner = guard_fake(owner, admission);
    assert!(owner.start(|| true).unwrap());
    drop(room);
    assert_eq!(owner.check_event(), Err(Error::State));
    assert!(Permit::acquire(&slot).is_err());
    assert_eq!(owner.shutdown(), Err(Error::State));
    drop(owner);
    assert_eq!(
        trace.rows(),
        ["start", "drain", "stop", "dispose", "drain", "drop"]
    );
    assert!(Permit::acquire(&slot).is_ok());
}

#[test]
fn scoped_permission_denial_is_permanent_even_if_native_access_returns() {
    let (_input, _room, admission) = scoped_admission();
    let retained = admission.clone();
    let (owner, _consumer, trace, slot) = fake();
    let access = owner.registration.as_ref().unwrap().access.clone();
    access.authorization.store(false, Ordering::Release);
    let mut owner = guard_fake(owner, admission);
    assert_eq!(owner.start(|| true), Err(Error::Permission));
    access.authorization.store(true, Ordering::Release);
    assert_eq!(retained.check(), Err(Error::State));
    assert_eq!(owner.start(|| true), Err(Error::State));
    assert_eq!(owner.shutdown(), Err(Error::State));
    drop(owner);
    assert_eq!(trace.rows(), ["drain", "dispose", "drain", "drop"]);
    assert!(Permit::acquire(&slot).is_ok());
}

#[test]
fn scoped_route_loss_cannot_reopen_after_the_same_route_returns() {
    let (_input, _room, admission) = scoped_admission();
    let retained = admission.clone();
    let (owner, _consumer, _trace, slot) = fake();
    let access = owner.registration.as_ref().unwrap().access.clone();
    let mut owner = guard_fake(owner, admission);
    assert!(owner.start(|| true).unwrap());
    access.route.store(false, Ordering::Release);
    assert_eq!(owner.check_route(), Err(Error::Unavailable));
    access.route.store(true, Ordering::Release);
    assert_eq!(retained.check(), Err(Error::State));
    assert_eq!(owner.shutdown(), Err(Error::State));
    drop(owner);
    assert!(Permit::acquire(&slot).is_ok());
}

#[tokio::test(flavor = "current_thread")]
async fn scoped_source_join_waits_for_the_actual_held_stop_after_room_revocation() {
    struct Held {
        inner: Fake,
        entered: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
    }
    impl Registration for Held {
        fn preflight(&self) -> Result<()> {
            self.inner.preflight()
        }
        fn authorized(&self) -> bool {
            self.inner.authorized()
        }
        fn check_route(&self) -> Result<()> {
            self.inner.check_route()
        }
        fn check_event(&self) -> Result<()> {
            self.inner.check_event()
        }
        fn start(&mut self) -> Result<()> {
            self.inner.start()
        }
        fn drain_callbacks(&self) {
            self.inner.drain_callbacks();
        }
        fn stop(&mut self) -> Result<()> {
            self.entered.send(()).unwrap();
            self.release.recv_timeout(Duration::from_secs(3)).unwrap();
            self.inner.stop()
        }
        fn dispose(&mut self) -> Result<()> {
            self.inner.dispose()
        }
    }
    let (_input, room, admission) = scoped_admission();
    let (mut old, consumer, trace, slot) = fake();
    let inner = old.registration.take().unwrap();
    let callback = old.callback.clone();
    old.closed = Some(Ok(()));
    drop(old);
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let owner = Owned::new(
        super::super::selection::Guarded {
            inner: Held {
                inner,
                entered: entered_tx,
                release: release_rx,
            },
            admission,
        },
        callback,
    );
    let origin = Instant::now();
    let (mut source, mut state) = super::super::super::Source::spawn_live(origin, move |control| {
        run(owner, consumer, control, || Ok(clock(origin)))
    })
    .unwrap();
    prepared(&mut state).await;
    source.start_live(Arc::new(Observed::default())).unwrap();
    tokio::time::timeout(
        Duration::from_secs(3),
        state.wait_for(|s| matches!(s, crate::audio_source::State::Running)),
    )
    .await
    .unwrap()
    .unwrap();
    drop(room);
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let close = source.close();
    tokio::pin!(close);
    assert!(
        tokio::time::timeout(Duration::from_millis(20), close.as_mut())
            .await
            .is_err()
    );
    assert!(Permit::acquire(&slot).is_err());
    assert!(!trace.rows().contains(&"dispose"));
    release_tx.send(()).unwrap();
    assert_eq!(close.await, Err(Error::State));
    assert_eq!(
        trace.rows(),
        ["start", "drain", "stop", "dispose", "drain", "drop"]
    );
    assert!(Permit::acquire(&slot).is_ok());
}

#[test]
fn unstarted_partial_registration_is_disposed_once_without_a_stop() {
    let (mut o, mut c, trace, slot) = fake();
    assert!(Permit::acquire(&slot).is_err());
    assert_eq!(o.shutdown(), Ok(()));
    assert_eq!(o.shutdown(), Ok(()));
    assert_eq!(o.start(|| true), Err(Error::State));
    drop(o);
    assert_eq!(trace.rows(), ["drain", "dispose", "drain", "drop"]);
    assert!(Permit::acquire(&slot).is_ok());
    assert_eq!(c.next().err(), Some(Error::Thread));
}

#[test]
fn failed_start_still_stops_and_disposes_and_drop_does_not_retry() {
    let (mut o, _c, trace, slot) = fake();
    o.registration_mut().unwrap().start = Err(Error::Platform("start", -10));
    assert_eq!(o.start(|| true), Err(Error::Platform("start", -10)));
    assert_eq!(o.start(|| true), Err(Error::State));
    assert_eq!(o.shutdown(), Ok(()));
    drop(o);
    assert_eq!(
        trace.rows(),
        ["start", "drain", "stop", "dispose", "drain", "drop"]
    );
    assert!(Permit::acquire(&slot).is_ok());
}

#[test]
fn disposal_failure_retains_registration_and_permit_and_has_error_priority() {
    let (mut o, _c, trace, slot) = fake();
    assert!(o.start(|| true).unwrap());
    let r = o.registration_mut().unwrap();
    r.stop = Err(Error::Platform("stop", -11));
    r.dispose = Err(Error::Release("dispose", -12));
    assert_eq!(o.shutdown(), Err(Error::Release("dispose", -12)));
    assert_eq!(o.shutdown(), Err(Error::Release("dispose", -12)));
    assert!(o.shutdown().unwrap_err().blocks_reuse());
    drop(o);
    assert_eq!(trace.rows(), ["start", "drain", "stop", "dispose"]);
    assert!(Permit::acquire(&slot).is_err());
    // One tiny deliberately retained synthetic registration; no OS handle,
    // buffer/thread or device is created by this failure-injection test.
}

#[test]
fn callback_before_start_and_after_close_does_not_read_or_enqueue() {
    let (mut o, mut c, _trace, _slot) = fake();
    let late = o.callback.clone();
    for _ in 0..2 {
        unsafe {
            late.complete(ptr::null(), ptr::null(), 0, ptr::null(), || {
                panic!("must not enqueue")
            });
        }
        assert!(c.next().unwrap().is_none());
        o.shutdown().unwrap();
    }
}

#[test]
fn callback_recycles_empty_input_and_enqueue_error_or_panic_retires_it() {
    for panic in [false, true] {
        let (mut o, mut c, _trace, _slot) = fake();
        assert!(o.start(|| true).unwrap());
        let mut bytes = [];
        let empty = buffer(&mut bytes);
        let count = std::sync::atomic::AtomicUsize::new(0);
        unsafe {
            o.callback
                .complete(&empty, ptr::null(), 0, ptr::null(), || {
                    count.fetch_add(1, Ordering::AcqRel);
                    Ok(())
                });
        }
        assert_eq!(count.load(Ordering::Acquire), 1);
        unsafe {
            o.callback
                .complete(&empty, ptr::null(), 0, ptr::null(), || {
                    if panic {
                        panic!("synthetic callback failure");
                    }
                    Err(Error::Platform("enqueue", -13))
                });
        }
        assert_eq!(
            c.next().err(),
            Some(if panic { Error::Thread } else { Error::Input })
        );
        unsafe {
            o.callback
                .complete(ptr::null(), ptr::null(), 0, ptr::null(), || panic!("late"));
        }
        o.shutdown().unwrap();
    }
}

#[test]
fn retiring_waits_for_an_admitted_callback_before_native_stop() {
    let (mut o, _c, trace, _slot) = fake();
    assert!(o.start(|| true).unwrap());
    let cb = o.callback.clone();
    let (entered_tx, entered_rx) = mpsc::sync_channel(0);
    let (release_tx, release_rx) = mpsc::sync_channel(0);
    let worker = thread::spawn(move || {
        let mut bytes = [0u8; 4];
        let b = buffer(&mut bytes);
        let t = stamp(0., 1_000_000_000);
        unsafe {
            cb.complete(&b, &t, 1, ptr::null(), || {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                Ok(())
            });
        }
    });
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    struct Joining {
        inner: Fake,
        worker: Mutex<Option<JoinHandle<()>>>,
        entered: mpsc::Sender<()>,
    }
    impl Registration for Joining {
        fn preflight(&self) -> Result<()> {
            self.inner.preflight()
        }
        fn authorized(&self) -> bool {
            self.inner.authorized()
        }
        fn check_route(&self) -> Result<()> {
            self.inner.check_route()
        }
        fn check_event(&self) -> Result<()> {
            self.inner.check_event()
        }
        fn start(&mut self) -> Result<()> {
            self.inner.start()
        }
        fn drain_callbacks(&self) {
            if let Some(worker) = self.worker.lock().unwrap().take() {
                self.entered.send(()).unwrap();
                worker.join().unwrap();
            }
            self.inner.drain_callbacks();
        }
        fn stop(&mut self) -> Result<()> {
            self.inner.stop()
        }
        fn dispose(&mut self) -> Result<()> {
            self.inner.dispose()
        }
    }
    let (drain_tx, drain_rx) = mpsc::channel();
    let r = o.registration.take().unwrap();
    let callback = o.callback.clone();
    let mut owned = Owned::new(
        Joining {
            inner: r,
            worker: Mutex::new(Some(worker)),
            entered: drain_tx,
        },
        callback.clone(),
    );
    owned.attempted_start = true;
    o.closed = Some(Ok(())); // transfer the already-started synthetic registration
    let closing = thread::spawn(move || owned.shutdown());
    drain_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(!callback.input.is_open());
    assert_eq!(trace.rows(), ["start"]);
    release_tx.send(()).unwrap();
    closing.join().unwrap().unwrap();
    assert_eq!(
        trace.rows(),
        ["start", "drain", "stop", "dispose", "drain", "drop"]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn clock_failure_disposes_before_native_start_and_closes_the_live_attempt() {
    let origin = Instant::now();
    let trace = Arc::new(Trace::default());
    let t = trace.clone();
    let observed = Arc::new(Observed::default());
    let (mut source, mut state) = super::super::super::Source::spawn_live(origin, move |control| {
        let (mut owner, input, _, _) = fake();
        owner.registration_mut().unwrap().trace = t;
        run(owner, input, control, || Err(Error::Timestamp))
    })
    .unwrap();
    prepared(&mut state).await;
    source.start_live(observed.clone()).unwrap();
    tokio::time::timeout(
        Duration::from_secs(3),
        state.wait_for(|s| matches!(s, super::super::super::State::Ended(_))),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(source.close().await, Err(Error::Timestamp));
    assert!(observed.rows.lock().unwrap().is_empty());
    assert!(observed.closed.load(Ordering::Acquire));
    assert_eq!(trace.rows(), ["drain", "dispose", "drain", "drop"]);
}

enum Message {
    Packet,
    Barrier(mpsc::Sender<()>),
    End,
}
struct Threaded {
    tx: mpsc::Sender<Message>,
    worker: Option<JoinHandle<()>>,
    trace: Arc<Trace>,
    stop: Result<()>,
    access: Arc<Access>,
    change_on_start: bool,
}
impl Threaded {
    fn new(callback: Arc<Callback>, trace: Arc<Trace>, stop: Result<()>) -> Self {
        let (tx, rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut position = 0u64;
            while let Ok(message) = rx.recv() {
                match message {
                    Message::Packet => {
                        let mut bytes = vec![0u8; 480 * 4];
                        for sample in bytes.chunks_exact_mut(4) {
                            sample.copy_from_slice(&0.125f32.to_le_bytes());
                        }
                        let b = buffer(&mut bytes);
                        let t = stamp(
                            position as f64,
                            1_000_000_000 + position * 1_000_000_000 / 48000,
                        );
                        position += 480;
                        unsafe {
                            callback.complete(&b, &t, 480, ptr::null(), || Ok(()));
                        }
                    }
                    Message::Barrier(ack) => {
                        ack.send(()).unwrap();
                    }
                    Message::End => break,
                }
            }
        });
        Self {
            tx,
            worker: Some(worker),
            trace,
            stop,
            access: Arc::new(Access::default()),
            change_on_start: false,
        }
    }
}
impl Registration for Threaded {
    fn preflight(&self) -> Result<()> {
        self.access.preflight()?;
        self.access.check_route()
    }
    fn authorized(&self) -> bool {
        self.access.authorized()
    }
    fn check_route(&self) -> Result<()> {
        self.access.check_route()
    }
    fn check_event(&self) -> Result<()> {
        Ok(())
    }
    fn start(&mut self) -> Result<()> {
        self.trace.add("start");
        self.tx.send(Message::Packet).map_err(|_| Error::Thread)?;
        if self.change_on_start {
            self.access.route.store(false, Ordering::Release);
        }
        self.access.check_route()
    }
    fn drain_callbacks(&self) {
        self.trace.add("drain");
        if self.worker.is_some() {
            let (tx, rx) = mpsc::channel();
            self.tx.send(Message::Barrier(tx)).unwrap();
            rx.recv_timeout(Duration::from_secs(3)).unwrap();
        }
    }
    fn stop(&mut self) -> Result<()> {
        self.trace.add("stop");
        self.stop
    }
    fn dispose(&mut self) -> Result<()> {
        self.trace.add("dispose");
        self.tx.send(Message::End).map_err(|_| Error::Thread)?;
        self.worker
            .take()
            .ok_or(Error::Thread)?
            .join()
            .map_err(|_| Error::Thread)?;
        self.trace.add("joined");
        Ok(())
    }
}
impl Drop for Threaded {
    fn drop(&mut self) {
        self.trace.add("drop");
    }
}

struct Watching<'a, R> {
    inner: R,
    token: super::super::events::Token<'a>,
    events: &'a super::super::events::Slot,
    hold: Arc<Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>>,
    event_on_stop: bool,
}
fn event_queue() -> *mut ffi::Queue {
    ptr::without_provenance_mut(0x4000)
}
impl<R: Registration> Registration for Watching<'_, R> {
    fn preflight(&self) -> Result<()> {
        self.token.check()?;
        self.inner.preflight()?;
        self.token.check()
    }
    fn authorized(&self) -> bool {
        self.inner.authorized()
    }
    fn check_route(&self) -> Result<()> {
        self.token.check()?;
        self.inner.check_route()?;
        self.token.check()
    }
    fn check_event(&self) -> Result<()> {
        if let Some((entered, release)) = self.hold.lock().unwrap().take() {
            entered.send(()).map_err(|_| Error::Thread)?;
            release
                .recv_timeout(Duration::from_secs(3))
                .map_err(|_| Error::Thread)?;
        }
        self.token.check()
    }
    fn start(&mut self) -> Result<()> {
        self.token.check()?;
        self.inner.start()?;
        self.token.check()
    }
    fn drain_callbacks(&self) {
        self.inner.drain_callbacks();
    }
    fn stop(&mut self) -> Result<()> {
        let result = self.inner.stop();
        if self.event_on_stop {
            self.events
                .notify(self.token.context(), event_queue(), ffi::CURRENT_DEVICE);
        }
        result
    }
    fn dispose(&mut self) -> Result<()> {
        self.token.close();
        self.inner.dispose()
    }
}

#[test]
fn callback_event_admission_ignores_retired_input_but_preserves_active_event_failure() {
    let events = super::super::events::Slot::new();
    let token = events.reserve().unwrap();
    token.bind(event_queue()).unwrap();
    let (mut owner, mut input, _, _) = fake();
    assert!(!owner.callback.admit(token, ptr::null_mut()));
    assert!(input.next().unwrap().is_none());
    owner.start(|| true).unwrap();
    assert!(owner.callback.admit(token, event_queue()));
    events.notify(token.context(), event_queue(), ffi::STREAM_DESCRIPTION);
    assert!(!owner.callback.admit(token, event_queue()));
    assert_eq!(input.next().err(), Some(Error::Unavailable));
    // A late callback after ordinary close must not invent an event error.
    let (mut clean, mut tail, _, _) = fake();
    clean.start(|| true).unwrap();
    clean.shutdown().unwrap();
    token.close();
    assert!(!clean.callback.admit(token, ptr::null_mut()));
    assert!(tail.next().unwrap().is_none());
    owner.shutdown().unwrap();
}

#[test]
fn event_at_stop_survives_owner_close_and_dispose_failure_keeps_priority_and_permit() {
    for fail in [false, true] {
        let events = super::super::events::Slot::new();
        let token = events.reserve().unwrap();
        token.bind(event_queue()).unwrap();
        let (mut previous, _input, trace, permit) = fake();
        let mut inner = previous.registration.take().unwrap();
        if fail {
            inner.dispose = Err(Error::Release("dispose after event", -94));
        }
        previous.closed = Some(Ok(()));
        let mut owner = Owned::new(
            Watching {
                inner,
                token,
                events: &events,
                hold: Arc::new(Mutex::new(None)),
                event_on_stop: true,
            },
            previous.callback.clone(),
        );
        assert!(owner.start(|| true).unwrap());
        assert_eq!(
            owner.shutdown(),
            Err(if fail {
                Error::Release("dispose after event", -94)
            } else {
                Error::Unavailable
            })
        );
        assert_eq!(token.check(), Err(Error::Unavailable));
        assert_eq!(Permit::acquire(&permit).is_err(), fail);
        assert!(!owner.callback.input.is_open());
        assert_eq!(
            trace.rows(),
            if fail {
                vec!["start", "drain", "stop", "dispose"]
            } else {
                vec!["start", "drain", "stop", "dispose", "drain", "drop"]
            }
        );
        // On failure only the tiny synthetic registration is retained; it
        // owns no real callback, OS handle, buffer or live worker.
    }
}

#[tokio::test(flavor = "current_thread")]
async fn reported_change_and_revert_between_status_reads_rejects_queued_wav_tail_and_joins() {
    use super::super::super::timeline::tests::writer;
    use crate::media_take::tests::{prepared_plan, start_plan};
    let (clock_source, plan, wire) = prepared_plan();
    let origin = plan.origin();
    let format = Format::float(settings()).unwrap();
    let (_root, _archive, mut take, samples) = writer(plan.clone(), format).await;
    let events = Arc::new(super::super::events::Slot::new());
    let access = Arc::new(Access::default());
    let trace = Arc::new(Trace::default());
    let hold = Arc::new(Mutex::new(None));
    let observed = Arc::new(Observed::default());
    let (worker_tx, worker_rx) = mpsc::channel();
    let (e, a, t, h) = (events.clone(), access.clone(), trace.clone(), hold.clone());
    let (mut source, mut state) =
        super::super::super::Source::spawn(plan.clone(), move |control| {
            let token = e.reserve()?;
            token.bind(event_queue())?;
            let (p, c) = pair();
            let callback = Callback::new(p);
            let mut inner = Threaded::new(callback.clone(), t, Ok(()));
            inner.access = a;
            worker_tx
                .send((inner.tx.clone(), token.context().addr()))
                .unwrap();
            let registration = Watching {
                inner,
                token,
                events: &e,
                hold: h,
                event_on_stop: false,
            };
            run(Owned::new(registration, callback), c, control, || {
                Ok(clock(origin))
            })
        })
        .unwrap();
    prepared(&mut state).await;
    source.observe(observed.clone()).unwrap();
    let (start, stop) = start_plan(&clock_source, &plan, wire);
    take.start(start.clone()).unwrap();
    source.start(start, samples).unwrap();
    delivered(&observed).await;
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *hold.lock().unwrap() = Some((entered_tx, release_rx));
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let status_before = (
        access.checks.load(Ordering::Acquire),
        access.routes.load(Ordering::Acquire),
    );
    let (tx, context) = worker_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    tx.send(Message::Packet).unwrap();
    let (ack_tx, ack_rx) = mpsc::channel();
    tx.send(Message::Barrier(ack_tx)).unwrap();
    ack_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    access.route.store(false, Ordering::Release);
    events.notify(
        ptr::without_provenance_mut(context),
        event_queue(),
        ffi::CURRENT_DEVICE,
    );
    access.route.store(true, Ordering::Release);
    release_tx.send(()).unwrap();
    ended(&mut state).await;
    assert_eq!(source.close().await, Err(Error::Unavailable));
    assert_eq!(observed.rows.lock().unwrap().len(), 1);
    assert!(observed.closed.load(Ordering::Acquire));
    assert_eq!(
        (
            access.checks.load(Ordering::Acquire),
            access.routes.load(Ordering::Acquire)
        ),
        status_before
    );
    let report = take.close(Some(stop)).await.unwrap();
    assert!(!report.complete);
    assert_eq!(report.segments.len(), 1);
    assert_eq!(report.segments[0].sample_count, Some(480));
    assert_eq!(report.segments[0].byte_length, 1976);
    assert_eq!(
        trace.rows(),
        [
            "start", "drain", "stop", "dispose", "joined", "drain", "drop"
        ]
    );
}
fn clock(origin: Instant) -> Correlation {
    let now = Instant::now();
    Correlation::new(origin, now, 10_000_000, now).unwrap()
}
async fn prepared(state: &mut tokio::sync::watch::Receiver<super::super::super::State>) {
    tokio::time::timeout(
        Duration::from_secs(3),
        state.wait_for(|s| matches!(s, super::super::super::State::Prepared(_))),
    )
    .await
    .unwrap()
    .unwrap();
}
async fn delivered(o: &Observed) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while o.rows.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn actual_source_close_before_start_disposes_without_asking_for_a_clock_or_starting() {
    let origin = Instant::now();
    let trace = Arc::new(Trace::default());
    let t = trace.clone();
    let (mut source, mut state) = super::super::super::Source::spawn_live(origin, move |control| {
        let (mut owner, input, _, _) = fake();
        owner.registration_mut().unwrap().trace = t;
        run(owner, input, control, || {
            panic!("clock before explicit start")
        })
    })
    .unwrap();
    prepared(&mut state).await;
    source.close().await.unwrap();
    assert_eq!(trace.rows(), ["drain", "dispose", "drain", "drop"]);
}

#[tokio::test(flavor = "current_thread")]
async fn source_driver_delivers_real_live_timeline_and_joins_both_owned_threads() {
    let origin = Instant::now();
    let trace = Arc::new(Trace::default());
    let t = trace.clone();
    let observed = Arc::new(Observed::default());
    let (late_tx, late_rx) = mpsc::channel();
    let (mut source, mut state) = super::super::super::Source::spawn_live(origin, move |control| {
        let (p, c) = pair();
        let cb = Callback::new(p);
        late_tx.send(cb.clone()).unwrap();
        let r = Threaded::new(cb.clone(), t, Ok(()));
        run(Owned::new(r, cb), c, control, || Ok(clock(origin)))
    })
    .unwrap();
    prepared(&mut state).await;
    assert!(trace.rows().is_empty());
    source.start_live(observed.clone()).unwrap();
    delivered(&observed).await;
    source.close().await.unwrap();
    assert_eq!(observed.rows.lock().unwrap()[0].1, vec![0.125; 480]);
    assert!(observed.closed.load(Ordering::Acquire));
    assert_eq!(
        trace.rows(),
        [
            "start", "drain", "stop", "dispose", "joined", "drain", "drop"
        ]
    );
    unsafe {
        late_rx
            .recv()
            .unwrap()
            .complete(ptr::null(), ptr::null(), 0, ptr::null(), || {
                panic!("late enqueue")
            });
    }
}

#[tokio::test(flavor = "current_thread")]
async fn stop_failure_keeps_the_valid_wav_prefix_and_cannot_confirm_a_take() {
    use super::super::super::timeline::tests::writer;
    use crate::media_take::tests::{prepared_plan, start_plan};
    let (clock_source, plan, wire) = prepared_plan();
    let origin = plan.origin();
    let format = Format::float(settings()).unwrap();
    let (_root, _archive, mut take, samples) = writer(plan.clone(), format).await;
    let trace = Arc::new(Trace::default());
    let t = trace.clone();
    let observed = Arc::new(Observed::default());
    let (mut source, mut state) =
        super::super::super::Source::spawn(plan.clone(), move |control| {
            let (p, c) = pair();
            let cb = Callback::new(p);
            let r = Threaded::new(cb.clone(), t, Err(Error::Platform("stop", -14)));
            run(Owned::new(r, cb), c, control, || Ok(clock(origin)))
        })
        .unwrap();
    prepared(&mut state).await;
    source.observe(observed.clone()).unwrap();
    let (start, stop) = start_plan(&clock_source, &plan, wire);
    take.start(start.clone()).unwrap();
    source.start(start, samples).unwrap();
    delivered(&observed).await;
    assert_eq!(source.close().await, Err(Error::Platform("stop", -14)));
    let report = take.close(Some(stop)).await.unwrap();
    assert!(!report.complete);
    assert_eq!(report.segments.len(), 1);
    assert_eq!(report.segments[0].sample_count, Some(480));
    assert_eq!(report.segments[0].byte_length, 1976);
    assert_eq!(
        trace.rows(),
        [
            "start", "drain", "stop", "dispose", "joined", "drain", "drop"
        ]
    );
}

#[test]
fn denied_start_does_not_arm_or_call_native_start_and_regrant_does_not_retry_it() {
    let (mut owner, _input, trace, slot) = fake();
    let access = owner.registration.as_ref().unwrap().access.clone();
    access.policy.store(false, Ordering::Release);
    assert_eq!(
        owner.start(|| panic!("denied before active check")),
        Err(Error::Permission)
    );
    assert!(!owner.callback.armed.load(Ordering::Acquire));
    assert!(!owner.callback.input.is_open());
    assert!(trace.rows().is_empty());
    assert!(Permit::acquire(&slot).is_err());
    access.policy.store(true, Ordering::Release);
    assert_eq!(owner.start(|| true), Err(Error::State));
    assert_eq!(access.preflights.load(Ordering::Acquire), 1);
    owner.shutdown().unwrap();
    assert_eq!(trace.rows(), ["drain", "dispose", "drain", "drop"]);
    assert!(Permit::acquire(&slot).is_ok());
}

#[test]
fn revocation_retires_packet_admission_before_disposal_and_regrant_cannot_reopen() {
    let (mut owner, _input, trace, slot) = fake();
    let access = owner.registration.as_ref().unwrap().access.clone();
    assert!(owner.start(|| true).unwrap());
    access.authorization.store(false, Ordering::Release);
    assert_eq!(owner.check_authorization(), Err(Error::Permission));
    assert!(!owner.callback.input.is_open());
    assert_eq!(trace.rows(), ["start"]);
    assert!(Permit::acquire(&slot).is_err());
    unsafe {
        owner
            .callback
            .complete(ptr::null(), ptr::null(), 0, ptr::null(), || {
                panic!("retired enqueue")
            });
    }
    access.authorization.store(true, Ordering::Release);
    assert_eq!(owner.check_authorization(), Err(Error::State));
    assert_eq!(owner.start(|| true), Err(Error::State));
    assert_eq!(access.preflights.load(Ordering::Acquire), 1);
    assert_eq!(access.checks.load(Ordering::Acquire), 1);
    owner.shutdown().unwrap();
    assert_eq!(
        trace.rows(),
        ["start", "drain", "stop", "dispose", "drain", "drop"]
    );
    assert!(Permit::acquire(&slot).is_ok());
}

#[test]
fn status_check_does_not_mask_a_pending_callback_error_with_a_state_error() {
    let (mut owner, mut input, _trace, _slot) = fake();
    assert!(owner.start(|| true).unwrap());
    owner.callback.fail(Error::Timestamp);
    assert!(!owner.callback.input.is_open());
    assert_eq!(owner.check_authorization(), Ok(()));
    assert_eq!(input.next().err(), Some(Error::Timestamp));
    owner.shutdown().unwrap();
}

async fn ended(state: &mut tokio::sync::watch::Receiver<super::super::super::State>) {
    tokio::time::timeout(
        Duration::from_secs(3),
        state.wait_for(|s| matches!(s, super::super::super::State::Ended(_))),
    )
    .await
    .unwrap()
    .unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn close_while_full_start_policy_is_blocked_does_not_arm_or_start() {
    let origin = Instant::now();
    let access = Arc::new(Access::default());
    let trace = Arc::new(Trace::default());
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *access.hold.lock().unwrap() = Some((entered_tx, release_rx));
    let (a, t) = (access.clone(), trace.clone());
    let observed = Arc::new(Observed::default());
    let (mut source, mut state) = super::super::super::Source::spawn_live(origin, move |control| {
        let (mut owner, input, _, _) = fake();
        let r = owner.registration_mut().unwrap();
        r.access = a;
        r.trace = t;
        run(owner, input, control, || Ok(clock(origin)))
    })
    .unwrap();
    prepared(&mut state).await;
    source.start_live(observed.clone()).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    source.request_close();
    release_tx.send(()).unwrap();
    assert_eq!(source.close().await, Ok(()));
    assert!(observed.closed.load(Ordering::Acquire));
    assert!(observed.rows.lock().unwrap().is_empty());
    assert_eq!(access.preflights.load(Ordering::Acquire), 1);
    assert_eq!(access.checks.load(Ordering::Acquire), 0);
    assert_eq!(trace.rows(), ["drain", "dispose", "drain", "drop"]);
}

#[tokio::test(flavor = "current_thread")]
async fn denied_live_start_closes_the_observer_and_disposal_failure_still_has_priority() {
    for dispose_error in [false, true] {
        let origin = Instant::now();
        let access = Arc::new(Access::default());
        let trace = Arc::new(Trace::default());
        let (a, t) = (access.clone(), trace.clone());
        let observed = Arc::new(Observed::default());
        let (mut source, mut state) =
            super::super::super::Source::spawn_live(origin, move |control| {
                let (mut owner, input, _, _) = fake();
                let r = owner.registration_mut().unwrap();
                r.access = a;
                r.trace = t;
                if dispose_error {
                    r.dispose = Err(Error::Release("dispose", -15));
                }
                run(owner, input, control, || Ok(clock(origin)))
            })
            .unwrap();
        prepared(&mut state).await;
        access.policy.store(false, Ordering::Release);
        source.start_live(observed.clone()).unwrap();
        ended(&mut state).await;
        let expected = if dispose_error {
            Err(Error::Release("dispose", -15))
        } else {
            Err(Error::Permission)
        };
        assert_eq!(source.close().await, expected);
        assert!(observed.closed.load(Ordering::Acquire));
        assert!(observed.rows.lock().unwrap().is_empty());
        assert_eq!(access.preflights.load(Ordering::Acquire), 1);
        assert_eq!(access.checks.load(Ordering::Acquire), 0);
        assert_eq!(
            trace.rows(),
            if dispose_error {
                vec!["drain", "dispose"]
            } else {
                vec!["drain", "dispose", "drain", "drop"]
            }
        );
    }
}

#[tokio::test(flavor = "current_thread")]
async fn running_live_revocation_closes_and_joins_without_repeating_the_full_policy() {
    let origin = Instant::now();
    let access = Arc::new(Access::default());
    let trace = Arc::new(Trace::default());
    let (a, t) = (access.clone(), trace.clone());
    let observed = Arc::new(Observed::default());
    let (mut source, mut state) = super::super::super::Source::spawn_live(origin, move |control| {
        let (p, c) = pair();
        let cb = Callback::new(p);
        let mut r = Threaded::new(cb.clone(), t, Ok(()));
        r.access = a;
        run(Owned::new(r, cb), c, control, || Ok(clock(origin)))
    })
    .unwrap();
    prepared(&mut state).await;
    source.start_live(observed.clone()).unwrap();
    delivered(&observed).await;
    access.authorization.store(false, Ordering::Release);
    ended(&mut state).await;
    assert_eq!(source.close().await, Err(Error::Permission));
    assert!(observed.closed.load(Ordering::Acquire));
    assert_eq!(observed.rows.lock().unwrap().len(), 1);
    assert_eq!(access.preflights.load(Ordering::Acquire), 1);
    assert_eq!(access.checks.load(Ordering::Acquire), 1);
    assert_eq!(
        trace.rows(),
        [
            "start", "drain", "stop", "dispose", "joined", "drain", "drop"
        ]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn revocation_discards_the_queued_tail_and_keeps_only_the_accepted_wav_prefix() {
    rejected_check_discards_tail(true).await;
}

#[tokio::test(flavor = "current_thread")]
async fn route_change_discards_the_queued_tail_and_keeps_only_the_accepted_wav_prefix() {
    rejected_check_discards_tail(false).await;
}

async fn rejected_check_discards_tail(permission: bool) {
    use super::super::super::timeline::tests::writer;
    use crate::media_take::tests::{prepared_plan, start_plan};
    let (clock_source, plan, wire) = prepared_plan();
    let origin = plan.origin();
    let format = Format::float(settings()).unwrap();
    let (_root, _archive, mut take, samples) = writer(plan.clone(), format).await;
    let access = Arc::new(Access::default());
    let trace = Arc::new(Trace::default());
    let (a, t) = (access.clone(), trace.clone());
    let observed = Arc::new(Observed::default());
    let (worker_tx, worker_rx) = mpsc::channel();
    let (mut source, mut state) =
        super::super::super::Source::spawn(plan.clone(), move |control| {
            let (p, c) = pair();
            let cb = Callback::new(p);
            let mut r = Threaded::new(cb.clone(), t, Ok(()));
            r.access = a;
            worker_tx.send((r.tx.clone(), cb.clone())).unwrap();
            run(Owned::new(r, cb), c, control, || Ok(clock(origin)))
        })
        .unwrap();
    prepared(&mut state).await;
    source.observe(observed.clone()).unwrap();
    let (start, stop) = start_plan(&clock_source, &plan, wire);
    take.start(start.clone()).unwrap();
    source.start(start, samples).unwrap();
    delivered(&observed).await;
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    if permission {
        *access.check_hold.lock().unwrap() = Some((entered_tx, release_rx));
        access.authorization.store(false, Ordering::Release);
    } else {
        *access.route_hold.lock().unwrap() = Some((entered_tx, release_rx));
        access.route.store(false, Ordering::Release);
    }
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    // A second real synthetic callback is copied while the status read is
    // held. The denied result must retire admission and skip its final drain.
    let (tx, late) = worker_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    tx.send(Message::Packet).unwrap();
    let (ack_tx, ack_rx) = mpsc::channel();
    tx.send(Message::Barrier(ack_tx)).unwrap();
    ack_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    release_tx.send(()).unwrap();
    ended(&mut state).await;
    assert_eq!(
        source.close().await,
        Err(if permission {
            Error::Permission
        } else {
            Error::Unavailable
        })
    );
    assert_eq!(observed.rows.lock().unwrap().len(), 1);
    assert!(observed.closed.load(Ordering::Acquire));
    assert!(!late.input.is_open());
    unsafe {
        late.complete(ptr::null(), ptr::null(), 0, ptr::null(), || {
            panic!("late after revocation")
        });
    }
    let report = take.close(Some(stop)).await.unwrap();
    assert!(!report.complete);
    assert_eq!(report.segments.len(), 1);
    assert_eq!(report.segments[0].sample_count, Some(480));
    assert_eq!(report.segments[0].byte_length, 1976);
    assert_eq!(access.preflights.load(Ordering::Acquire), 1);
    assert_eq!(access.checks.load(Ordering::Acquire), 1);
    assert_eq!(
        access.routes.load(Ordering::Acquire),
        if permission { 2 } else { 3 }
    );
    assert_eq!(
        trace.rows(),
        [
            "start", "drain", "stop", "dispose", "joined", "drain", "drop"
        ]
    );
}

#[test]
fn mismatched_route_preflight_never_arms_or_starts_and_slot_waits_for_disposal() {
    let (mut owner, _input, trace, slot) = fake();
    owner
        .registration
        .as_ref()
        .unwrap()
        .access
        .route
        .store(false, Ordering::Release);
    assert_eq!(
        owner.start(|| panic!("bad route must not arm")),
        Err(Error::Unavailable)
    );
    assert!(!owner.callback.armed.load(Ordering::Acquire));
    assert!(!owner.callback.input.is_open());
    assert!(trace.rows().is_empty());
    assert!(Permit::acquire(&slot).is_err());
    owner.shutdown().unwrap();
    assert_eq!(trace.rows(), ["drain", "dispose", "drain", "drop"]);
    assert!(Permit::acquire(&slot).is_ok());
}

#[tokio::test(flavor = "current_thread")]
async fn post_start_route_mismatch_prevents_the_first_live_delivery_and_joins() {
    live_route_failure(true).await;
}

#[tokio::test(flavor = "current_thread")]
async fn running_route_mismatch_retires_live_and_joins_both_owned_threads() {
    live_route_failure(false).await;
}

async fn live_route_failure(post_start: bool) {
    let origin = Instant::now();
    let trace = Arc::new(Trace::default());
    let access = Arc::new(Access::default());
    let observed = Arc::new(Observed::default());
    let (t, a) = (trace.clone(), access.clone());
    let (mut source, mut state) = super::super::super::Source::spawn_live(origin, move |control| {
        let (p, c) = pair();
        let cb = Callback::new(p);
        let mut r = Threaded::new(cb.clone(), t, Ok(()));
        r.access = a;
        r.change_on_start = post_start;
        run(Owned::new(r, cb), c, control, || Ok(clock(origin)))
    })
    .unwrap();
    prepared(&mut state).await;
    source.start_live(observed.clone()).unwrap();
    if !post_start {
        delivered(&observed).await;
        access.route.store(false, Ordering::Release);
    }
    ended(&mut state).await;
    assert_eq!(source.close().await, Err(Error::Unavailable));
    assert!(observed.closed.load(Ordering::Acquire));
    assert_eq!(
        observed.rows.lock().unwrap().len(),
        usize::from(!post_start)
    );
    assert_eq!(access.preflights.load(Ordering::Acquire), 1);
    assert_eq!(
        access.routes.load(Ordering::Acquire),
        if post_start { 2 } else { 3 }
    );
    assert_eq!(
        trace.rows(),
        [
            "start", "drain", "stop", "dispose", "joined", "drain", "drop"
        ]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn recording_policy_is_fresh_after_the_scheduled_start_wait() {
    use super::super::super::timeline::tests::writer;
    use crate::media_take::tests::{prepared_plan, start_plan};
    let (clock_source, plan, wire) = prepared_plan();
    let origin = plan.origin();
    let format = Format::float(settings()).unwrap();
    let (_root, _archive, mut take, samples) = writer(plan.clone(), format).await;
    let access = Arc::new(Access::default());
    let trace = Arc::new(Trace::default());
    let (a, t) = (access.clone(), trace.clone());
    let (mut source, mut state) =
        super::super::super::Source::spawn(plan.clone(), move |control| {
            let (mut owner, input, _, _) = fake();
            let r = owner.registration_mut().unwrap();
            r.access = a;
            r.trace = t;
            run(owner, input, control, || Ok(clock(origin)))
        })
        .unwrap();
    prepared(&mut state).await;
    let (start, stop) = start_plan(&clock_source, &plan, wire);
    take.start(start.clone()).unwrap();
    source.start(start, samples).unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(access.preflights.load(Ordering::Acquire), 0);
    access.policy.store(false, Ordering::Release);
    ended(&mut state).await;
    assert_eq!(source.close().await, Err(Error::Permission));
    assert_eq!(access.preflights.load(Ordering::Acquire), 1);
    assert_eq!(access.checks.load(Ordering::Acquire), 0);
    assert_eq!(trace.rows(), ["drain", "dispose", "drain", "drop"]);
    let report = take.close(Some(stop)).await.unwrap();
    assert!(!report.complete);
    assert!(report.segments.is_empty());
}
