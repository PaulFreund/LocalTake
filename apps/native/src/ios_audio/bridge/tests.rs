use super::*;
#[path = "output_tests.rs"]
mod output;
use crate::{
    audio_source::{Error, Format, Observer},
    audio_worker::Settings,
};
use session::tests::BridgeFixture;
use std::{rc::Rc, sync::Condvar};

type Hook = Rc<RefCell<Option<Box<dyn Fn()>>>>;
type Records = Rc<RefCell<Vec<BridgeFixture>>>;
fn setup_with(
    life: Lifecycle,
    run: Run,
    hook: Hook,
) -> (
    Owner<impl session::Backend>,
    Client,
    mpsc::Receiver<Wake>,
    Records,
    Arc<AtomicBool>,
) {
    let (send, receive) = mpsc::sync_channel(1);
    let dispatch: Dispatch = Arc::new(move |wake| send.try_send(wake).map_err(|_| ()));
    let slot = Arc::new(AtomicBool::new(false));
    let preparations: Records = Rc::new(RefCell::new(Vec::new()));
    let records = preparations.clone();
    let occupied = slot.clone();
    let main = thread::current().id();
    let sources = Sources::new(
        "private-selected-input".into(),
        life.clone(),
        move |_, life| {
            assert_eq!(thread::current().id(), main);
            if let Some(hook) = hook.borrow().as_ref() {
                hook();
            }
            let fixture = BridgeFixture::new(occupied.clone());
            records.borrow_mut().push(fixture.clone());
            fixture.prepare(life)
        },
    )
    .unwrap();
    let (owner, client) = Owner::new(sources, life, dispatch, run).unwrap();
    (owner, client, receive, preparations, slot)
}
fn quiet(control: Control, access: Access) -> Result<()> {
    access.check()?;
    control.prepared(Format::float(access.settings())?)?;
    assert!(control.wait_capture().is_none()); // no Start/StartedTake/writer submitted
    Ok(())
}
fn setup(
    life: Lifecycle,
    run: Run,
) -> (
    Owner<impl session::Backend>,
    Client,
    mpsc::Receiver<Wake>,
    Records,
    Arc<AtomicBool>,
) {
    setup_with(life, run, Rc::new(RefCell::new(None)))
}
fn deliver<B: session::Backend>(receive: &mpsc::Receiver<Wake>, owner: &Owner<B>) -> Result<Close> {
    receive
        .recv_timeout(Duration::from_secs(3))
        .unwrap()
        .deliver(owner)
}
fn flush<B: session::Backend>(receive: &mpsc::Receiver<Wake>, owner: &Owner<B>) {
    while let Ok(wake) = receive.try_recv() {
        let _ = wake.deliver(owner);
    }
}
fn source<B: session::Backend>(
    client: &Client,
    receive: &mpsc::Receiver<Wake>,
    owner: &Owner<B>,
    recording: bool,
) -> Spawned {
    let client = client.clone();
    let worker = thread::spawn(move || {
        if recording {
            let (_, plan, _, _) = crate::media_take::tests::plans();
            (client.factory())(plan)
        } else {
            (client.live_factory())(Instant::now())
        }
    });
    deliver(receive, owner).unwrap();
    let result = worker.join().unwrap().unwrap();
    flush(receive, owner);
    result
}

#[test]
fn main_caller_and_future_origin_never_dispatch_or_prepare() {
    let (owner, client, receive, records, _) = setup(Lifecycle::default(), Arc::new(quiet));
    assert!(matches!(
        (client.live_factory())(Instant::now()),
        Err(Error::Session(session::Error::Platform(_)))
    ));
    let other = client.clone();
    assert_eq!(
        thread::spawn(
            move || (other.live_factory())(Instant::now() + Duration::from_secs(30)).err()
        )
        .join()
        .unwrap(),
        Some(Error::Timestamp)
    );
    assert!(receive.try_recv().is_err());
    assert!(records.borrow().is_empty());
    assert_eq!(owner.close(), Ok(Close::Closed));
}
#[test]
fn capacity_one_and_close_wake_a_blocked_worker_without_native_work() {
    let (owner, client, receive, records, _) = setup(Lifecycle::default(), Arc::new(quiet));
    let first = client.clone();
    let worker = thread::spawn(move || (first.live_factory())(Instant::now()).err());
    let late = receive.recv_timeout(Duration::from_secs(3)).unwrap();
    let second = client.clone();
    assert_eq!(
        thread::spawn(move || (second.live_factory())(Instant::now()).err())
            .join()
            .unwrap(),
        Some(Error::Session(session::Error::Busy))
    );
    assert!(receive.try_recv().is_err());
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(worker.join().unwrap(), Some(interrupted()));
    assert_eq!(late.deliver(&owner), Ok(Close::Closed));
    assert!(records.borrow().is_empty());
}
#[test]
fn timed_out_request_and_its_late_reply_cannot_create_a_source() {
    let (owner, client, receive, records, _) =
        setup(Lifecycle::default(), Arc::new(|_, _| panic!("no Source")));
    let worker = thread::spawn(move || (client.live_factory())(Instant::now()).err());
    let late = receive.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(worker.join().unwrap(), Some(Error::Timeout));
    assert_eq!(late.deliver(&owner), Ok(Close::Closed));
    assert!(records.borrow().is_empty());
}
#[tokio::test(flavor = "current_thread")]
async fn live_recording_live_join_wakes_main_and_prepares_fresh_sessions() {
    let (owner, client, receive, records, slot) = setup(Lifecycle::default(), Arc::new(quiet));
    for step in 0..3 {
        let (mut source, mut updates) = source(&client, &receive, &owner, step == 1);
        updates
            .wait_for(|s| matches!(s, State::Prepared(_)))
            .await
            .unwrap();
        assert_eq!(records.borrow().len(), step + 1);
        let data = records.borrow()[step].clone();
        assert_eq!(data.count("activate"), 1);
        assert_eq!(data.count("select"), 1);
        assert!(slot.load(Ordering::Acquire));
        assert!(data.admitted());
        source.close().await.unwrap();
        assert_eq!(data.count("deactivate"), 0); // worker join itself is not native release
        assert_eq!(deliver(&receive, &owner), Ok(Close::Closed));
        assert_eq!(data.count("deactivate"), 1);
        assert_eq!(data.count("restore"), 1);
        assert!(!slot.load(Ordering::Acquire));
    }
    assert_eq!(owner.close(), Ok(Close::Closed));
}
struct Blocked {
    gate: Arc<(Mutex<bool>, Condvar)>,
    entered: watch::Sender<bool>,
}
impl Observer for Blocked {
    fn samples(&self, _: Settings, _: u64, _: &[f32]) {}
    fn close(&self) {
        self.entered.send_replace(true);
        let mut open = self.gate.0.lock().unwrap();
        while !*open {
            open = self.gate.1.wait(open).unwrap();
        }
    }
}
struct Gate(Arc<(Mutex<bool>, Condvar)>);
impl Drop for Gate {
    fn drop(&mut self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }
}
#[tokio::test(flavor = "current_thread")]
async fn ended_and_cancelled_close_do_not_wake_release_before_real_join() {
    let (go, wait) = mpsc::sync_channel(1);
    let wait = Mutex::new(Some(wait));
    let run: Run = Arc::new(move |c, a| {
        a.check()?;
        c.prepared(Format::float(a.settings())?)?;
        wait.lock().unwrap().take().unwrap().recv().unwrap();
        Ok(())
    });
    let (owner, client, receive, records, slot) = setup(Lifecycle::default(), run);
    let (mut source, mut updates) = source(&client, &receive, &owner, false);
    updates
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    let gate = Gate(Arc::new((Mutex::new(false), Condvar::new())));
    let (entered, mut observed) = watch::channel(false);
    source
        .observe(Arc::new(Blocked {
            gate: gate.0.clone(),
            entered,
        }))
        .unwrap();
    go.send(()).unwrap();
    observed.wait_for(|v| *v).await.unwrap();
    assert_eq!(*updates.borrow(), State::Ended(Ok(())));
    assert!(
        tokio::time::timeout(Duration::from_millis(10), source.close())
            .await
            .is_err()
    );
    assert!(receive.try_recv().is_err());
    assert_eq!(owner.close(), Ok(Close::Pending));
    let data = records.borrow()[0].clone();
    assert_eq!(data.count("deactivate"), 0);
    assert!(slot.load(Ordering::Acquire));
    drop(gate);
    source.close().await.unwrap();
    assert_eq!(deliver(&receive, &owner), Ok(Close::Closed));
    assert_eq!(data.count("deactivate"), 1);
    assert!(!slot.load(Ordering::Acquire));
}
#[test]
fn close_after_reply_before_source_construction_revokes_the_grant() {
    let (owner, client, receive, records, slot) =
        setup(Lifecycle::default(), Arc::new(|_, _| panic!("no Source")));
    let (ready, got) = mpsc::sync_channel(1);
    let (go, wait) = mpsc::sync_channel(1);
    let worker = thread::spawn(move || {
        let grant = client.prepare(Instant::now()).unwrap();
        ready.send(()).unwrap();
        wait.recv().unwrap();
        grant.spawn(Capture::Live(Instant::now())).err()
    });
    deliver(&receive, &owner).unwrap();
    got.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert!(!slot.load(Ordering::Acquire));
    go.send(()).unwrap();
    assert_eq!(worker.join().unwrap(), Some(interrupted()));
    flush(&receive, &owner);
    assert_eq!(records.borrow()[0].count("deactivate"), 1);
}
#[test]
fn short_suspend_resume_rejects_queued_work_without_reauthorization() {
    let life = Lifecycle::default();
    let (owner, client, receive, records, _) = setup(life.clone(), Arc::new(quiet));
    let next = client.clone();
    let worker = thread::spawn(move || (next.live_factory())(Instant::now()).err());
    let wake = receive.recv_timeout(Duration::from_secs(3)).unwrap();
    life.suspend();
    life.resume();
    assert_eq!(wake.deliver(&owner), Ok(Close::Closed));
    assert_eq!(worker.join().unwrap(), Some(interrupted()));
    assert!(records.borrow().is_empty());
    assert_eq!(
        thread::spawn(move || (client.live_factory())(Instant::now()).err())
            .join()
            .unwrap(),
        Some(interrupted())
    );
}
#[test]
fn reentrant_close_during_prepare_defers_native_borrow_and_discards_reply() {
    let hook: Hook = Rc::new(RefCell::new(None));
    let (owner, client, receive, records, slot) = setup_with(
        Lifecycle::default(),
        Arc::new(|_, _| panic!("no Source")),
        hook.clone(),
    );
    let owner = Rc::new(owner);
    let weak = Rc::downgrade(&owner);
    *hook.borrow_mut() = Some(Box::new(move || {
        assert_eq!(weak.upgrade().unwrap().close(), Ok(Close::Pending))
    }));
    let worker = thread::spawn(move || (client.live_factory())(Instant::now()).err());
    assert_eq!(deliver(&receive, &owner), Ok(Close::Closed));
    assert_eq!(worker.join().unwrap(), Some(interrupted()));
    assert_eq!(records.borrow()[0].count("deactivate"), 1);
    assert!(!slot.load(Ordering::Acquire));
}
#[test]
fn old_wake_cannot_target_a_replacement_owner_and_missing_owner_fails_promptly() {
    let (old, client, receive, records, _) = setup(Lifecycle::default(), Arc::new(quiet));
    let worker = thread::spawn(move || (client.live_factory())(Instant::now()).err());
    let wake = receive.recv_timeout(Duration::from_secs(3)).unwrap();
    let (new, _, _, new_records, _) = setup(Lifecycle::default(), Arc::new(quiet));
    assert_eq!(wake.deliver(&new), Err(interrupted()));
    assert_eq!(worker.join().unwrap(), Some(Error::Thread));
    assert!(records.borrow().is_empty());
    assert!(new_records.borrow().is_empty());
    assert_eq!(old.close(), Ok(Close::Closed));
    let (owner, client, receive, records, _) = setup(Lifecycle::default(), Arc::new(quiet));
    let worker = thread::spawn(move || (client.live_factory())(Instant::now()).err());
    receive.recv_timeout(Duration::from_secs(3)).unwrap().fail();
    assert_eq!(worker.join().unwrap(), Some(Error::Thread));
    assert!(records.borrow().is_empty());
    assert_eq!(owner.close(), Ok(Close::Closed));
}
#[test]
fn dispatcher_failure_or_panic_and_poison_fail_closed_without_native_work() {
    for panic in [false, true] {
        let (owner, mut client, _, records, _) = setup(Lifecycle::default(), Arc::new(quiet));
        let calls = Arc::new(AtomicU8::new(0));
        let invoked = calls.clone();
        client.dispatch = Arc::new(move |_| {
            invoked.fetch_add(1, Ordering::AcqRel);
            if panic {
                panic!("synthetic dispatcher panic")
            } else {
                Err(())
            }
        });
        assert_eq!(
            thread::spawn(move || (client.live_factory())(Instant::now()).err())
                .join()
                .unwrap(),
            Some(Error::Thread)
        );
        assert!(records.borrow().is_empty());
        assert_eq!(calls.load(Ordering::Acquire), 1);
        assert_eq!(owner.close(), Ok(Close::Closed));
    }
    let (owner, client, _, records, _) = setup(Lifecycle::default(), Arc::new(quiet));
    let wire = client.wire.clone();
    assert!(
        thread::spawn(move || {
            let _locked = wire.state.lock().unwrap();
            panic!("synthetic poison")
        })
        .join()
        .is_err()
    );
    assert_eq!(
        thread::spawn(move || (client.live_factory())(Instant::now()).err())
            .join()
            .unwrap(),
        Some(Error::Thread)
    );
    assert!(records.borrow().is_empty());
    assert_eq!(owner.close(), Ok(Close::Closed));
}
#[tokio::test(flavor = "current_thread")]
async fn actual_provider_failure_or_panic_quarantines_session_without_native_retry() {
    for failure in [Error::Release("synthetic dispose", 7), Error::Thread] {
        let (owner, client, receive, records, slot) = setup(
            Lifecycle::default(),
            Arc::new(move |_, _| {
                if failure == Error::Thread {
                    panic!("synthetic provider panic")
                } else {
                    Err(failure)
                }
            }),
        );
        let (mut source, _) = source(&client, &receive, &owner, false);
        assert_eq!(source.close().await, Err(failure));
        assert!(matches!(
            deliver(&receive, &owner),
            Err(Error::Session(session::Error::Release(_)))
        ));
        let calls = records.borrow()[0].calls();
        assert_eq!(records.borrow()[0].count("deactivate"), 0);
        assert!(slot.load(Ordering::Acquire));
        assert!(owner.close().unwrap_err().blocks_reuse());
        flush(&receive, &owner);
        assert_eq!(records.borrow()[0].calls(), calls);
        assert!(
            thread::spawn(move || (client.live_factory())(Instant::now())
                .err()
                .unwrap()
                .blocks_reuse())
            .join()
            .unwrap()
        );
    }
}
#[tokio::test(flavor = "current_thread")]
async fn native_cleanup_error_stays_typed_and_is_never_retried() {
    let (owner, client, receive, records, slot) = setup(Lifecycle::default(), Arc::new(quiet));
    let (mut source, mut updates) = source(&client, &receive, &owner, false);
    updates
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    let data = records.borrow()[0].clone();
    data.fail("deactivate");
    source.close().await.unwrap();
    let failure = deliver(&receive, &owner).unwrap_err();
    assert!(matches!(
        failure,
        Error::Session(session::Error::Release(_))
    ));
    assert!(failure.blocks_reuse());
    assert!(!failure.to_string().contains("0x"));
    assert_eq!(data.count("clear"), 1);
    assert_eq!(data.count("deactivate"), 1);
    assert_eq!(data.count("restore"), 1);
    let calls = data.calls();
    assert_eq!(owner.close(), Err(failure));
    assert_eq!(data.calls(), calls);
    assert!(slot.load(Ordering::Acquire));
}
#[tokio::test(flavor = "current_thread")]
async fn busy_request_cancellation_cannot_retire_the_previous_running_source() {
    let (owner, client, receive, records, _) = setup(Lifecycle::default(), Arc::new(quiet));
    let (mut source, mut updates) = source(&client, &receive, &owner, false);
    updates
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    let data = records.borrow()[0].clone();
    let calls = data.calls();
    let next = client.clone();
    let worker = thread::spawn(move || (next.live_factory())(Instant::now()).err());
    deliver(&receive, &owner).unwrap();
    assert_eq!(
        worker.join().unwrap(),
        Some(Error::Session(session::Error::Busy))
    );
    flush(&receive, &owner);
    assert!(data.admitted());
    assert_eq!(data.calls(), calls);
    source.close().await.unwrap();
    assert_eq!(deliver(&receive, &owner), Ok(Close::Closed));
    assert_eq!(data.count("deactivate"), 1);
}
#[tokio::test(flavor = "current_thread")]
async fn panicking_join_notification_cannot_bypass_actual_join_publication() {
    let mut fixture = session::tests::QueueFixture::new();
    let (mut source, mut updates) = fixture.access().spawn_live(Instant::now(), quiet).unwrap();
    updates
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    source
        .notify_ios_join(Arc::new(|| panic!("synthetic notification panic")))
        .unwrap();
    assert_eq!(source.notify_ios_join(Arc::new(|| {})), Err(Error::State));
    source.close().await.unwrap();
    drop(source);
    assert_eq!(fixture.close(), Ok(Close::Closed));
    assert!(!fixture.occupied());
}
