use super::*;
use crate::audio_source::{Format, Observer, State};
use std::{
    sync::{Condvar, Mutex, mpsc},
    time::Duration,
};
#[path = "duplex_tests.rs"]
pub(crate) mod duplex;
#[path = "playback_tests.rs"]
pub(crate) mod playback;

struct Data {
    selected_uid: String,
    calls: Mutex<Vec<&'static str>>,
    failures: Mutex<Vec<&'static str>>,
    authorized: AtomicBool,
    idle: AtomicBool,
    route: Mutex<(String, usize, f64, isize, bool)>,
    signal: Mutex<Option<Arc<Signal>>>,
    category_event: Mutex<Option<Event>>,
    route_event: AtomicBool,
    input_case: AtomicU8,
    input_lifecycle: Mutex<Option<Lifecycle>>,
}
impl Data {
    fn new() -> Arc<Self> {
        Self::for_input("private-selected-input")
    }
    fn for_input(uid: &str) -> Arc<Self> {
        Arc::new(Self {
            selected_uid: uid.to_owned(),
            calls: Mutex::new(Vec::new()),
            failures: Mutex::new(Vec::new()),
            authorized: AtomicBool::new(true),
            idle: AtomicBool::new(true),
            route: Mutex::new((uid.into(), 1, 48000.0, 2, true)),
            signal: Mutex::new(None),
            category_event: Mutex::new(None),
            route_event: AtomicBool::new(false),
            input_case: AtomicU8::new(0),
            input_lifecycle: Mutex::new(None),
        })
    }
    fn step(&self, name: &'static str) -> Result<()> {
        self.calls.lock().unwrap().push(name);
        if self.failures.lock().unwrap().contains(&name) {
            Err(Error::Platform(name))
        } else {
            Ok(())
        }
    }
    fn count(&self, name: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|s| **s == name)
            .count()
    }
    fn signal(&self) -> Arc<Signal> {
        self.signal.lock().unwrap().as_ref().unwrap().clone()
    }
}
struct Fake(Arc<Data>);
impl Backend for Fake {
    fn authorized(&self) -> bool {
        self.0.step("policy").unwrap();
        if self.0.input_case.load(Ordering::Acquire) == 6 && self.0.count("inputs") > 0 {
            self.0.signal().event(Event::Route);
        }
        self.0.authorized.load(Ordering::Acquire)
    }
    fn idle(&self) -> Result<()> {
        self.0.step("idle")?;
        if self.0.idle.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err(Error::Busy)
        }
    }
    fn category(&mut self) -> Result<()> {
        self.0.step("category")?;
        if let Some(event) = self.0.category_event.lock().unwrap().take() {
            self.0.signal().event(event);
        }
        Ok(())
    }
    fn activate(&mut self) -> Result<()> {
        self.0.step("activate")
    }
    fn select(&mut self, uid: &str) -> Result<()> {
        assert_eq!(uid, self.0.selected_uid);
        self.0.step("select")
    }
    fn inputs(&self) -> Result<Inventory> {
        self.0.step("inputs")?;
        assert_eq!(self.0.count("activate"), 1);
        assert_eq!(self.0.signal().phase.load(Ordering::Acquire), PREPARING);
        match self.0.input_case.load(Ordering::Acquire) {
            1 => self.0.signal().event(Event::Interruption),
            2 => self.0.signal().event(Event::Route),
            3 => self.0.authorized.store(false, Ordering::Release),
            4 => {
                let life = self.0.input_lifecycle.lock().unwrap();
                let life = life.as_ref().unwrap();
                life.suspend();
                life.resume();
            }
            _ => {}
        }
        let ports = if self.0.input_case.load(Ordering::Acquire) == 5 {
            Vec::new()
        } else {
            vec![super::super::inventory::Port {
                kind: crate::devices::Kind::Input,
                uid: "private-probe-input".into(),
                name: "Synthetic microphone".into(),
                port_type: "SyntheticPort".into(),
                current: false,
            }]
        };
        super::super::inventory::available(ports).map_err(|_| Error::Input)
    }
    fn route(&self) -> Result<Route> {
        self.0.step("route")?;
        let (uid, inputs, sample_rate, channels, configured) = self.0.route.lock().unwrap().clone();
        if self.0.route_event.swap(false, Ordering::AcqRel) {
            self.0.signal().event(Event::Route);
        }
        Ok(Route {
            uid,
            inputs,
            sample_rate,
            channels,
            configured,
        })
    }
    fn clear_preference(&mut self) -> Result<()> {
        self.0.step("clear")
    }
    fn deactivate(&mut self) -> Result<()> {
        self.0.step("deactivate")
    }
    fn restore_idle(&mut self) -> Result<()> {
        self.0.step("restore")
    }
}
fn slot() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}
fn make(data: &Arc<Data>, occupied: &Arc<AtomicBool>, lifecycle: Lifecycle) -> Result<Owner<Fake>> {
    let data = data.clone();
    Owner::prepare_with(
        "private-selected-input".into(),
        lifecycle,
        occupied.clone(),
        move |signal| {
            data.step("watch")?;
            *data.signal.lock().unwrap() = Some(signal);
            Ok(Fake(data))
        },
    )
}
fn owner(data: &Arc<Data>, occupied: &Arc<AtomicBool>) -> Owner<Fake> {
    make(data, occupied, Lifecycle::default()).unwrap()
}

// A test-only view of this same session owner for the shared iOS queue tests.
// No second session state machine or fabricated Source join acknowledgement.
pub(crate) struct QueueFixture {
    owner: Owner<Fake>,
    data: Arc<Data>,
    slot: Arc<AtomicBool>,
}
impl QueueFixture {
    pub(crate) fn new() -> Self {
        let data = Data::new();
        let slot = slot();
        let owner = owner(&data, &slot);
        Self { owner, data, slot }
    }
    pub(crate) fn access(&self) -> Access {
        self.owner.access().unwrap()
    }
    pub(crate) fn close(&mut self) -> Result<Close> {
        self.owner.close()
    }
    pub(crate) fn calls(&self) -> Vec<&'static str> {
        self.data.calls.lock().unwrap().clone()
    }
    pub(crate) fn occupied(&self) -> bool {
        self.slot.load(Ordering::Acquire)
    }
    pub(crate) fn revoker(&self) -> Arc<dyn Fn() + Send + Sync> {
        let signal = self.data.signal();
        Arc::new(move || signal.event(Event::Interruption))
    }
}

// Test-only preparation view for the worker/main bridge. Reuses this actual
// session transaction and process slot; no second owner or join state machine.
#[derive(Clone)]
pub(crate) struct BridgeFixture {
    data: Arc<Data>,
    slot: Arc<AtomicBool>,
}
impl BridgeFixture {
    pub(crate) fn new(slot: Arc<AtomicBool>) -> Self {
        Self {
            data: Data::new(),
            slot,
        }
    }
    pub(crate) fn prepare(self, life: Lifecycle) -> Result<Owner<impl Backend>> {
        make(&self.data, &self.slot, life)
    }
    pub(crate) fn count(&self, name: &str) -> usize {
        self.data.count(name)
    }
    pub(crate) fn calls(&self) -> Vec<&'static str> {
        self.data.calls.lock().unwrap().clone()
    }
    pub(crate) fn fail(&self, step: &'static str) {
        self.data.failures.lock().unwrap().push(step);
    }
    pub(crate) fn admitted(&self) -> bool {
        self.data.signal().phase.load(Ordering::Acquire) == READY
    }
}

#[test]
fn invalid_selection_and_suspended_lifecycle_never_construct_a_backend() {
    for id in [String::new(), "bad\0uid".into(), "😀".repeat(2049)] {
        assert!(matches!(
            Owner::<Fake>::prepare_with(id, Lifecycle::default(), slot(), |_| panic!(
                "no native construction"
            )),
            Err(Error::Input)
        ));
    }
    assert!(matches!(
        Owner::<Fake>::prepare_with(
            "selected".into(),
            Lifecycle::initially_suspended(),
            slot(),
            |_| panic!("no native construction")
        ),
        Err(Error::Interrupted)
    ));
}
#[test]
fn denied_permission_or_foreign_configuration_never_mutates_the_session() {
    for denied in [true, false] {
        let (d, s) = (Data::new(), slot());
        if denied {
            d.authorized.store(false, Ordering::Release);
        } else {
            d.idle.store(false, Ordering::Release);
        }
        assert!(matches!(
            make(&d, &s, Lifecycle::default()),
            Err(Error::Permission | Error::Busy)
        ));
        for name in [
            "category",
            "activate",
            "select",
            "clear",
            "deactivate",
            "restore",
        ] {
            assert_eq!(d.count(name), 0);
        }
        assert!(!s.load(Ordering::Acquire));
    }
}
#[test]
fn preparation_selects_only_the_explicit_input_and_uses_actual_route_format() {
    let (d, s) = (Data::new(), slot());
    d.route.lock().unwrap().2 = 44100.0;
    d.route.lock().unwrap().3 = 1;
    *d.category_event.lock().unwrap() = Some(Event::Route);
    let mut o = owner(&d, &s);
    let a = o.access().unwrap();
    assert_eq!(a.selected_uid(), "private-selected-input");
    assert_eq!(
        a.settings(),
        Settings {
            sample_rate: 44100,
            channels: 1
        }
    );
    assert_eq!(
        &d.calls.lock().unwrap()[..7],
        &[
            "watch", "policy", "idle", "category", "activate", "select", "route"
        ]
    );
    assert_eq!(o.close(), Ok(Close::Closed));
    assert_eq!(o.close(), Ok(Close::Closed));
    assert_eq!(d.count("deactivate"), 1);
    assert!(!s.load(Ordering::Acquire));
    assert!(a.check().is_err());
}
#[test]
fn nonexact_ambiguous_nonfinite_or_unconfigured_routes_have_no_fallback() {
    for case in 0..12 {
        let (d, s) = (Data::new(), slot());
        {
            let mut r = d.route.lock().unwrap();
            match case {
                0 => r.0 = "other-input".into(),
                1 => r.1 = 0,
                2 => r.1 = 2,
                3 => r.2 = f64::NAN,
                4 => r.2 = f64::INFINITY,
                5 => r.2 = 47999.5,
                6 => r.2 = 7999.0,
                7 => r.2 = 192001.0,
                8 => r.3 = -1,
                9 => r.3 = 0,
                10 => r.3 = 9,
                _ => r.4 = false,
            }
        }
        assert!(matches!(
            make(&d, &s, Lifecycle::default()),
            Err(Error::Route)
        ));
        assert_eq!(d.count("select"), 1);
        assert_eq!(d.count("deactivate"), 1);
        assert!(!s.load(Ordering::Acquire));
    }
}
#[test]
fn partial_setup_failure_cleans_all_attempted_stages_in_order() {
    for stage in ["watch", "category", "activate", "select", "route"] {
        let (d, s) = (Data::new(), slot());
        d.failures.lock().unwrap().push(stage);
        assert!(make(&d, &s, Lifecycle::default()).is_err());
        assert_eq!(d.count("restore"), usize::from(stage != "watch"));
        assert_eq!(
            d.count("deactivate"),
            usize::from(matches!(stage, "activate" | "select" | "route"))
        );
        assert_eq!(
            d.count("clear"),
            usize::from(matches!(stage, "select" | "route"))
        );
        assert!(!s.load(Ordering::Acquire));
    }
}
#[test]
fn uncertain_cleanup_attempts_remaining_steps_and_quarantines_without_retry() {
    for stage in ["clear", "deactivate", "restore"] {
        let (d, s) = (Data::new(), slot());
        let mut o = owner(&d, &s);
        d.failures.lock().unwrap().push(stage);
        let result = o.close();
        assert!(matches!(result, Err(Error::Release(_))));
        assert_eq!(o.close(), result);
        for name in ["clear", "deactivate", "restore"] {
            assert_eq!(d.count(name), 1);
        }
        drop(o);
        assert!(s.load(Ordering::Acquire));
        let other = Data::new();
        assert!(matches!(
            make(&other, &s, Lifecycle::default()),
            Err(Error::Busy)
        ));
        assert_eq!(other.count("watch"), 0);
    }
}
#[test]
fn joined_notification_threads_retire_route_interruption_and_media_events_without_resume() {
    for event in [
        Event::Route,
        Event::Interruption,
        Event::MediaLost,
        Event::MediaReset,
    ] {
        let (d, s) = (Data::new(), slot());
        let mut o = owner(&d, &s);
        let access = o.access().unwrap();
        let signal = d.signal();
        std::thread::spawn(move || signal.event(event))
            .join()
            .unwrap();
        assert!(access.check().is_err());
        assert!(o.access().is_err());
        assert_eq!(o.close(), Ok(Close::Closed));
    }
}
#[test]
fn changed_snapshot_epoch_interrupted_setup_and_counter_overflow_fail_closed() {
    let (d, s) = (Data::new(), slot());
    d.route_event.store(true, Ordering::Release);
    assert!(matches!(
        make(&d, &s, Lifecycle::default()),
        Err(Error::Route)
    ));
    assert!(!s.load(Ordering::Acquire));
    let (d, s) = (Data::new(), slot());
    *d.category_event.lock().unwrap() = Some(Event::Interruption);
    assert!(matches!(
        make(&d, &s, Lifecycle::default()),
        Err(Error::Interrupted)
    ));
    assert_eq!(d.count("activate"), 0);
    let (d, s) = (Data::new(), slot());
    let mut o = owner(&d, &s);
    let a = o.access().unwrap();
    d.signal().epoch.store(u64::MAX, Ordering::Release);
    d.signal().event(Event::Route);
    assert!(a.check().is_err());
    assert_eq!(o.close(), Ok(Close::Closed));
}
#[test]
fn quick_suspend_resume_and_fresh_route_or_permission_change_never_reauthorize_access() {
    for case in 0..3 {
        let (d, s, life) = (Data::new(), slot(), Lifecycle::default());
        let mut o = make(&d, &s, life.clone()).unwrap();
        let a = o.access().unwrap();
        match case {
            0 => {
                life.suspend();
                life.resume();
            }
            1 => d.authorized.store(false, Ordering::Release),
            _ => d.route.lock().unwrap().2 = 44100.0,
        }
        assert!(o.access().is_err());
        assert!(a.check().is_err());
        assert_eq!(o.close(), Ok(Close::Closed));
    }
}
#[test]
fn retired_callback_copies_cannot_invalidate_a_new_owner_using_the_same_slot() {
    let (d, s) = (Data::new(), slot());
    let mut first = owner(&d, &s);
    let old = d.signal();
    assert_eq!(first.close(), Ok(Close::Closed));
    let next = Data::new();
    let mut second = owner(&next, &s);
    drop(first);
    old.event(Event::MediaReset);
    old.event(Event::Route);
    assert!(second.access().is_ok());
    assert!(s.load(Ordering::Acquire));
    assert_eq!(second.close(), Ok(Close::Closed));
}

struct BlockingObserver {
    gate: Arc<(Mutex<bool>, Condvar)>,
    entered: tokio::sync::watch::Sender<bool>,
}
impl Observer for BlockingObserver {
    fn samples(&self, _: Settings, _: u64, _: &[f32]) {}
    fn close(&self) {
        self.entered.send_replace(true);
        let mut ready = self.gate.0.lock().unwrap();
        while !*ready {
            ready = self.gate.1.wait(ready).unwrap();
        }
    }
}
struct Held {
    source: Option<audio_source::Source>,
    updates: tokio::sync::watch::Receiver<State>,
    gate: Arc<(Mutex<bool>, Condvar)>,
}
impl Held {
    fn release(&self) {
        *self.gate.0.lock().unwrap() = true;
        self.gate.1.notify_all();
    }
}
impl Drop for Held {
    fn drop(&mut self) {
        self.release();
    }
}
async fn held(access: Access) -> Held {
    let (go, wait) = mpsc::sync_channel(1);
    let (source, mut updates) = access
        .spawn_live(Instant::now(), move |control, a| {
            a.check()?;
            control.prepared(Format::float(a.settings())?)?;
            wait.recv().unwrap();
            Ok(())
        })
        .unwrap();
    updates
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let (entered, mut observed) = tokio::sync::watch::channel(false);
    source
        .observe(Arc::new(BlockingObserver {
            gate: gate.clone(),
            entered,
        }))
        .unwrap();
    let result = Held {
        source: Some(source),
        updates,
        gate,
    };
    go.send(()).unwrap();
    observed.wait_for(|v| *v).await.unwrap();
    assert_eq!(*result.updates.borrow(), State::Ended(Ok(())));
    result
}
#[tokio::test(flavor = "current_thread")]
async fn ended_status_and_cancelled_close_do_not_release_before_the_actual_source_join() {
    let (d, s) = (Data::new(), slot());
    let mut o = owner(&d, &s);
    let mut h = held(o.access().unwrap()).await;
    assert!(
        tokio::time::timeout(
            Duration::from_millis(10),
            h.source.as_mut().unwrap().close()
        )
        .await
        .is_err()
    );
    assert_eq!(o.close(), Ok(Close::Pending));
    assert_eq!(d.count("deactivate"), 0);
    assert!(matches!(
        make(&Data::new(), &s, Lifecycle::default()),
        Err(Error::Busy)
    ));
    h.release();
    h.source.as_mut().unwrap().close().await.unwrap();
    assert_eq!(o.close(), Ok(Close::Closed));
    assert_eq!(d.count("deactivate"), 1);
    assert!(!s.load(Ordering::Acquire));
}
#[tokio::test(flavor = "current_thread")]
async fn synchronous_source_drop_also_settles_only_after_actual_join() {
    let (d, s) = (Data::new(), slot());
    let mut o = owner(&d, &s);
    let mut h = held(o.access().unwrap()).await;
    let source = h.source.take().unwrap();
    let dropping = std::thread::spawn(move || drop(source));
    assert_eq!(o.close(), Ok(Close::Pending));
    assert_eq!(d.count("deactivate"), 0);
    h.release();
    dropping.join().unwrap();
    assert_eq!(o.close(), Ok(Close::Closed));
}
#[tokio::test(flavor = "current_thread")]
async fn uncertain_provider_release_or_actual_thread_panic_prevents_session_deactivation() {
    for case in 0..3 {
        let (d, s) = (Data::new(), slot());
        let mut o = owner(&d, &s);
        let (mut source, mut updates) = o
            .access()
            .unwrap()
            .spawn_live(Instant::now(), move |_, _| match case {
                0 => Err(audio_source::Error::Release("synthetic dispose", 7)),
                1 => Err(audio_source::Error::Thread),
                _ => panic!("synthetic iOS input provider panic"),
            })
            .unwrap();
        updates
            .wait_for(|v| matches!(v, State::Ended(_)))
            .await
            .unwrap();
        assert!(source.close().await.is_err());
        assert!(matches!(o.close(), Err(Error::Release(_))));
        drop(source);
        drop(o);
        assert_eq!(d.count("deactivate"), 0);
        assert!(s.load(Ordering::Acquire));
    }
}
#[tokio::test(flavor = "current_thread")]
async fn ordinary_provider_failure_with_confirmed_thread_join_allows_cleanup() {
    let (d, s) = (Data::new(), slot());
    let mut o = owner(&d, &s);
    let (mut source, _) = o
        .access()
        .unwrap()
        .spawn_live(Instant::now(), |_, _| Err(audio_source::Error::Input))
        .unwrap();
    assert_eq!(source.close().await, Err(audio_source::Error::Input));
    assert_eq!(o.close(), Ok(Close::Closed));
    assert_eq!(d.count("deactivate"), 1);
}
#[tokio::test(flavor = "current_thread")]
async fn recording_source_waits_for_its_bound_start_and_keeps_session_until_join() {
    let (d, s) = (Data::new(), slot());
    let mut o = owner(&d, &s);
    let (_, plan, _, _) = crate::media_take::tests::plans();
    let (mut source, mut updates) = o
        .access()
        .unwrap()
        .spawn_recording(plan, |control, access| {
            access.check()?;
            control.prepared(Format::float(access.settings())?)?;
            assert!(
                control.wait_capture().is_none(),
                "no take or writer was submitted"
            );
            Ok(())
        })
        .unwrap();
    updates
        .wait_for(|v| matches!(v, State::Prepared(_)))
        .await
        .unwrap();
    assert_eq!(o.close(), Ok(Close::Pending));
    assert_eq!(d.count("deactivate"), 0);
    source.close().await.unwrap();
    assert_eq!(o.close(), Ok(Close::Closed));
}
#[test]
fn proven_source_constructor_failure_releases_its_reservation_without_inventing_a_join() {
    let (d, s) = (Data::new(), slot());
    let mut o = owner(&d, &s);
    assert!(matches!(
        o.access()
            .unwrap()
            .spawn_live(Instant::now() + Duration::from_secs(3600), |_, _| panic!(
                "no worker exists"
            )),
        Err(audio_source::Error::Timestamp)
    ));
    assert_eq!(o.access.signal.worker.load(Ordering::Acquire), UNUSED);
    assert_eq!(o.close(), Ok(Close::Closed));
    assert!(!s.load(Ordering::Acquire));
}
#[tokio::test(flavor = "current_thread")]
async fn dropping_a_pending_session_never_deactivates_or_reuses_an_unowned_active_session() {
    let (d, s) = (Data::new(), slot());
    let o = owner(&d, &s);
    let mut h = held(o.access().unwrap()).await;
    drop(o);
    assert_eq!(d.count("deactivate"), 0);
    assert!(s.load(Ordering::Acquire));
    h.release();
    h.source.as_mut().unwrap().close().await.unwrap();
    assert!(matches!(
        make(&Data::new(), &s, Lifecycle::default()),
        Err(Error::Busy)
    ));
    assert_eq!(d.count("deactivate"), 0);
}

fn probe(data: &Arc<Data>, occupied: &Arc<AtomicBool>, life: Lifecycle) -> Result<Inventory> {
    let data = data.clone();
    Owner::<Fake>::probe_with(life, occupied.clone(), move |signal| {
        data.step("watch")?;
        *data.signal.lock().unwrap() = Some(signal);
        Ok(Fake(data))
    })
}
#[test]
fn input_probe_returns_metadata_only_after_cleanup_and_releases_the_capture_slot() {
    let (d, s) = (Data::new(), slot());
    let list = probe(&d, &s, Lifecycle::default()).unwrap();
    assert_eq!(list.count(crate::devices::Kind::Input), 1);
    assert!(
        list.devices
            .iter()
            .all(|p| p.audio_format.is_none() && !p.is_default)
    );
    assert!(
        list.rows()
            .iter()
            .all(|row| !row.contains("private-probe-input"))
    );
    assert_eq!(
        d.calls.lock().unwrap().as_slice(),
        [
            "watch",
            "policy",
            "idle",
            "category",
            "activate",
            "inputs",
            "policy",
            "deactivate",
            "restore"
        ]
    );
    assert_eq!(d.signal().phase.load(Ordering::Acquire), RETIRED);
    assert_eq!(d.signal().worker.load(Ordering::Acquire), UNUSED);
    assert!(!s.load(Ordering::Acquire));
    let next = Data::new();
    assert_eq!(
        make(&next, &s, Lifecycle::default()).unwrap().close(),
        Ok(Close::Closed)
    );
}
#[test]
fn input_probe_requires_current_permission_idle_session_and_active_lifecycle() {
    assert!(matches!(
        Owner::<Fake>::probe_with(Lifecycle::initially_suspended(), slot(), |_| panic!(
            "no native construction"
        )),
        Err(Error::Interrupted)
    ));
    for denied in [true, false] {
        let (d, s) = (Data::new(), slot());
        if denied {
            d.authorized.store(false, Ordering::Release);
        } else {
            d.idle.store(false, Ordering::Release);
        }
        assert_eq!(
            probe(&d, &s, Lifecycle::default()).err(),
            Some(if denied {
                Error::Permission
            } else {
                Error::Busy
            })
        );
        for name in [
            "category",
            "activate",
            "inputs",
            "select",
            "clear",
            "deactivate",
            "restore",
        ] {
            assert_eq!(d.count(name), 0);
        }
        assert!(!s.load(Ordering::Acquire));
    }
}
#[test]
fn input_probe_partial_setup_and_read_failures_use_the_existing_rollback() {
    for failure in ["watch", "idle", "category", "activate", "inputs"] {
        let (d, s) = (Data::new(), slot());
        d.failures.lock().unwrap().push(failure);
        assert_eq!(
            probe(&d, &s, Lifecycle::default()).err(),
            Some(Error::Platform(failure))
        );
        assert!(!s.load(Ordering::Acquire));
        assert_eq!(d.count("select"), 0);
        assert_eq!(d.count("clear"), 0);
        assert_eq!(
            d.count("restore"),
            usize::from(matches!(failure, "category" | "activate" | "inputs"))
        );
        assert_eq!(
            d.count("deactivate"),
            usize::from(matches!(failure, "activate" | "inputs"))
        );
    }
}
#[test]
fn failed_probe_cleanup_hides_all_ports_and_quarantines_the_shared_slot_without_retry() {
    for failure in ["deactivate", "restore"] {
        let (d, s) = (Data::new(), slot());
        d.failures.lock().unwrap().extend(["inputs", failure]);
        assert!(matches!(
            probe(&d, &s, Lifecycle::default()),
            Err(Error::Release(_))
        ));
        assert!(s.load(Ordering::Acquire));
        assert_eq!(d.count("deactivate"), 1);
        assert_eq!(d.count("restore"), 1);
        let next = Data::new();
        assert_eq!(
            probe(&next, &s, Lifecycle::default()).err(),
            Some(Error::Busy)
        );
        assert_eq!(next.count("watch"), 0);
        assert!(matches!(
            make(&next, &s, Lifecycle::default()),
            Err(Error::Busy)
        ));
        assert_eq!(d.count("deactivate"), 1);
    }
}
#[test]
fn input_probe_discards_ports_after_route_interruption_permission_or_short_suspend_resume() {
    for case in [1, 2, 3, 4, 6] {
        let (d, s, life) = (Data::new(), slot(), Lifecycle::default());
        d.input_case.store(case, Ordering::Release);
        *d.input_lifecycle.lock().unwrap() = Some(life.clone());
        assert_eq!(
            probe(&d, &s, life).err(),
            Some(match case {
                2 | 6 => Error::Route,
                3 => Error::Permission,
                _ => Error::Interrupted,
            })
        );
        assert_eq!(d.count("deactivate"), 1);
        assert_eq!(d.count("restore"), 1);
        assert!(!s.load(Ordering::Acquire));
    }
}
#[test]
fn empty_active_input_list_has_no_default_port_or_capture_access() {
    let (d, s) = (Data::new(), slot());
    d.input_case.store(5, Ordering::Release);
    let list = probe(&d, &s, Lifecycle::default()).unwrap();
    assert!(list.devices.is_empty());
    assert!(
        list.rows()
            .iter()
            .any(|r| r.contains("keine verfügbaren Eingänge"))
    );
    assert_eq!(d.signal().worker.load(Ordering::Acquire), UNUSED);
    assert!(!s.load(Ordering::Acquire));
}

type SourceKeeper = super::super::sources::Sources<Fake>;
type Preparations = Arc<Mutex<Vec<Arc<Data>>>>;
fn keeper_with(
    lifecycle: Lifecycle,
    occupied: Arc<AtomicBool>,
    mut prepare: impl FnMut(Arc<Data>, Arc<AtomicBool>, Lifecycle) -> Result<Owner<Fake>> + 'static,
) -> (SourceKeeper, Preparations) {
    let records = Arc::new(Mutex::new(Vec::new()));
    let log = records.clone();
    let keeper = SourceKeeper::new(
        "private-selected-input".into(),
        lifecycle,
        move |uid, life| {
            assert_eq!(uid, "private-selected-input");
            let data = Data::new();
            log.lock().unwrap().push(data.clone());
            prepare(data, occupied.clone(), life)
        },
    )
    .unwrap();
    (keeper, records)
}
fn keeper(lifecycle: Lifecycle, occupied: Arc<AtomicBool>) -> (SourceKeeper, Preparations) {
    keeper_with(lifecycle, occupied, |data, slot, life| {
        make(&data, &slot, life)
    })
}
async fn held_by_keeper(keeper: &mut SourceKeeper) -> Held {
    let (go, wait) = mpsc::sync_channel(1);
    let (source, mut updates) = keeper
        .spawn_live(Instant::now(), move |control, access| {
            access.check()?;
            control.prepared(Format::float(access.settings())?)?;
            wait.recv().unwrap();
            Ok(())
        })
        .unwrap();
    updates
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let (entered, mut observed) = tokio::sync::watch::channel(false);
    source
        .observe(Arc::new(BlockingObserver {
            gate: gate.clone(),
            entered,
        }))
        .unwrap();
    let result = Held {
        source: Some(source),
        updates,
        gate,
    };
    go.send(()).unwrap();
    observed.wait_for(|v| *v).await.unwrap();
    assert_eq!(*result.updates.borrow(), State::Ended(Ok(())));
    result
}
fn wait_without_start(control: audio_source::Control, access: Access) -> audio_source::Result<()> {
    access.check()?;
    control.prepared(Format::float(access.settings())?)?;
    assert!(control.wait_capture().is_none());
    Ok(())
}

#[test]
fn source_keeper_validates_choice_and_origin_without_native_work() {
    for uid in [String::new(), "bad\0uid".into(), "😀".repeat(2049)] {
        assert!(matches!(
            SourceKeeper::new(uid, Lifecycle::default(), |_, _| panic!("no native work")),
            Err(Error::Input)
        ));
    }
    assert!(matches!(
        SourceKeeper::new(
            "selected".into(),
            Lifecycle::initially_suspended(),
            |_, _| panic!("no native work")
        ),
        Err(Error::Interrupted)
    ));
    let (mut keeper, records) = keeper(Lifecycle::default(), slot());
    assert_eq!(keeper.reap(), Ok(Close::Closed));
    assert_eq!(
        keeper
            .spawn_live(Instant::now() + Duration::from_secs(3600), |_, _| panic!(
                "no thread"
            ))
            .err(),
        Some(super::super::sources::Error::Source(
            audio_source::Error::Timestamp
        ))
    );
    assert!(records.lock().unwrap().is_empty());
    assert_eq!(keeper.close(), Ok(Close::Closed));
    assert_eq!(
        keeper
            .spawn_live(Instant::now(), |_, _| panic!("closed"))
            .err(),
        Some(super::super::sources::Error::Session(Error::Interrupted))
    );
    assert!(records.lock().unwrap().is_empty());
}
#[tokio::test(flavor = "current_thread")]
async fn source_keeper_busy_and_ended_status_leave_the_current_source_admitted_until_join() {
    let (mut keeper, records) = keeper(Lifecycle::default(), slot());
    let mut held = held_by_keeper(&mut keeper).await;
    let data = records.lock().unwrap()[0].clone();
    let calls = data.calls.lock().unwrap().clone();
    assert_eq!(keeper.reap(), Ok(Close::Pending));
    let (_, plan, _, _) = crate::media_take::tests::plans();
    assert_eq!(
        keeper.spawn_recording(plan, |_, _| panic!("busy")).err(),
        Some(super::super::sources::Error::Session(Error::Busy))
    );
    assert_eq!(data.signal().phase.load(Ordering::Acquire), READY);
    assert_eq!(data.signal().worker.load(Ordering::Acquire), HELD);
    assert_eq!(*data.calls.lock().unwrap(), calls);
    assert_eq!(records.lock().unwrap().len(), 1);
    held.release();
    held.source.as_mut().unwrap().close().await.unwrap();
    assert_eq!(keeper.reap(), Ok(Close::Closed));
    assert_eq!(data.count("deactivate"), 1);
}
#[tokio::test(flavor = "current_thread")]
async fn source_keeper_live_recording_live_each_prepare_a_fresh_session_after_actual_join() {
    let occupied = slot();
    let (mut keeper, records) = keeper(Lifecycle::default(), occupied.clone());
    let mut old_signal: Option<Arc<Signal>> = None;
    for step in 0..3 {
        let (mut source, mut updates) = if step == 1 {
            let (_, plan, _, _) = crate::media_take::tests::plans();
            keeper.spawn_recording(plan, wait_without_start).unwrap()
        } else {
            keeper
                .spawn_live(Instant::now(), wait_without_start)
                .unwrap()
        };
        updates
            .wait_for(|s| matches!(s, State::Prepared(_)))
            .await
            .unwrap();
        let data = records.lock().unwrap()[step].clone();
        assert_eq!(records.lock().unwrap().len(), step + 1);
        assert_eq!(data.count("activate"), 1);
        assert_eq!(data.count("select"), 1);
        assert_eq!(data.count("route"), 2);
        assert!(occupied.load(Ordering::Acquire));
        if let Some(old) = old_signal.take() {
            assert!(!Arc::ptr_eq(&old, &data.signal()));
            assert_eq!(old.phase.load(Ordering::Acquire), RETIRED);
            assert_eq!(old.worker.load(Ordering::Acquire), JOINED);
            old.event(Event::MediaReset);
            assert_eq!(data.signal().phase.load(Ordering::Acquire), READY);
            assert_eq!(records.lock().unwrap()[step - 1].count("deactivate"), 1);
        }
        source.close().await.unwrap();
        assert_eq!(
            data.count("deactivate"),
            0,
            "cleanup waits for main-thread reap"
        );
        old_signal = Some(data.signal());
    }
    assert_eq!(keeper.close(), Ok(Close::Closed));
    for data in records.lock().unwrap().iter() {
        for step in ["clear", "deactivate", "restore"] {
            assert_eq!(data.count(step), 1);
        }
    }
    assert!(!occupied.load(Ordering::Acquire));
}
#[tokio::test(flavor = "current_thread")]
async fn source_keeper_close_retains_ownership_through_cancelled_close_and_real_join() {
    let occupied = slot();
    let (mut keeper, records) = keeper(Lifecycle::default(), occupied.clone());
    let mut held = held_by_keeper(&mut keeper).await;
    let data = records.lock().unwrap()[0].clone();
    assert!(
        tokio::time::timeout(
            Duration::from_millis(10),
            held.source.as_mut().unwrap().close()
        )
        .await
        .is_err()
    );
    assert_eq!(keeper.close(), Ok(Close::Pending));
    assert_eq!(data.signal().phase.load(Ordering::Acquire), RETIRED);
    assert_eq!(keeper.reap(), Ok(Close::Pending));
    assert_eq!(data.count("deactivate"), 0);
    assert!(occupied.load(Ordering::Acquire));
    assert_eq!(
        keeper
            .spawn_live(Instant::now(), |_, _| panic!("closing"))
            .err(),
        Some(super::super::sources::Error::Session(Error::Interrupted))
    );
    held.release();
    held.source.as_mut().unwrap().close().await.unwrap();
    assert_eq!(keeper.close(), Ok(Close::Closed));
    assert_eq!(data.count("deactivate"), 1);
    assert!(!occupied.load(Ordering::Acquire));
    assert_eq!(records.lock().unwrap().len(), 1);
}
#[tokio::test(flavor = "current_thread")]
async fn source_keeper_uncertain_provider_release_thread_error_and_panic_forbid_replacement() {
    for case in 0..3 {
        let occupied = slot();
        let (mut keeper, records) = keeper(Lifecycle::default(), occupied.clone());
        let (mut source, _) = keeper
            .spawn_live(Instant::now(), move |_, _| match case {
                0 => Err(audio_source::Error::Release("synthetic dispose", 7)),
                1 => Err(audio_source::Error::Thread),
                _ => panic!("synthetic keeper provider panic"),
            })
            .unwrap();
        assert!(source.close().await.is_err());
        let error = keeper.reap().unwrap_err();
        assert!(matches!(error, Error::Release(_)));
        assert_eq!(
            keeper
                .spawn_live(Instant::now(), |_, _| panic!("quarantined"))
                .err(),
            Some(super::super::sources::Error::Session(error))
        );
        assert_eq!(keeper.close(), Err(error));
        let data = records.lock().unwrap()[0].clone();
        drop(keeper);
        assert_eq!(data.count("deactivate"), 0);
        assert!(occupied.load(Ordering::Acquire));
        assert_eq!(records.lock().unwrap().len(), 1);
    }
}
#[tokio::test(flavor = "current_thread")]
async fn source_keeper_failed_cleanup_attempts_all_steps_once_and_never_prepares_a_successor() {
    for failure in ["clear", "deactivate", "restore"] {
        let occupied = slot();
        let (mut keeper, records) = keeper(Lifecycle::default(), occupied.clone());
        let (mut source, _) = keeper.spawn_live(Instant::now(), |_, _| Ok(())).unwrap();
        source.close().await.unwrap();
        let data = records.lock().unwrap()[0].clone();
        data.failures.lock().unwrap().push(failure);
        let first = keeper
            .spawn_live(Instant::now(), |_, _| panic!("cleanup failed"))
            .err()
            .unwrap();
        assert!(matches!(
            first,
            super::super::sources::Error::Session(Error::Release(_))
        ));
        assert_eq!(
            keeper
                .spawn_live(Instant::now(), |_, _| panic!("no retry"))
                .err(),
            Some(first)
        );
        drop(keeper);
        for name in ["clear", "deactivate", "restore"] {
            assert_eq!(data.count(name), 1);
        }
        assert!(occupied.load(Ordering::Acquire));
        assert_eq!(records.lock().unwrap().len(), 1);
    }
}
#[test]
fn source_keeper_rechecks_policy_route_and_original_lifecycle_after_preparation() {
    for case in 0..4 {
        let occupied = slot();
        let (mut keeper, records) = keeper_with(
            Lifecycle::default(),
            occupied.clone(),
            move |data, slot, life| {
                if case == 3 {
                    life.suspend();
                    life.resume();
                }
                let owner = make(&data, &slot, life.clone())?;
                match case {
                    0 => data.authorized.store(false, Ordering::Release),
                    1 => data.route.lock().unwrap().2 = 44100.0,
                    2 => {
                        life.suspend();
                        life.resume();
                    }
                    _ => {}
                }
                Ok(owner)
            },
        );
        assert_eq!(
            keeper
                .spawn_live(Instant::now(), |_, _| panic!("no source"))
                .err(),
            Some(super::super::sources::Error::Session(match case {
                0 => Error::Permission,
                1 => Error::Route,
                _ => Error::Interrupted,
            }))
        );
        let data = records.lock().unwrap()[0].clone();
        assert_eq!(data.signal().worker.load(Ordering::Acquire), UNUSED);
        assert_eq!(data.signal().phase.load(Ordering::Acquire), RETIRED);
        assert_eq!(data.count("deactivate"), 1);
        assert_eq!(records.lock().unwrap().len(), 1);
        assert!(!occupied.load(Ordering::Acquire));
    }
}
#[test]
fn source_keeper_short_suspend_resume_requires_a_new_explicit_choice_scope() {
    let life = Lifecycle::default();
    let (mut keeper, records) = keeper(life.clone(), slot());
    life.suspend();
    life.resume();
    for _ in 0..2 {
        assert_eq!(
            keeper
                .spawn_live(Instant::now(), |_, _| panic!("stale choice"))
                .err(),
            Some(super::super::sources::Error::Session(Error::Interrupted))
        );
    }
    assert_eq!(keeper.reap(), Ok(Close::Closed));
    assert!(records.lock().unwrap().is_empty());
}
#[tokio::test(flavor = "current_thread")]
async fn source_keeper_drop_pending_quarantines_even_after_the_later_real_source_join() {
    let occupied = slot();
    let (mut keeper, records) = keeper(Lifecycle::default(), occupied.clone());
    let mut held = held_by_keeper(&mut keeper).await;
    let data = records.lock().unwrap()[0].clone();
    drop(keeper);
    assert_eq!(data.signal().phase.load(Ordering::Acquire), RETIRED);
    assert_eq!(data.count("deactivate"), 0);
    held.release();
    held.source.as_mut().unwrap().close().await.unwrap();
    let next = Data::new();
    assert_eq!(
        make(&next, &occupied, Lifecycle::default()).err(),
        Some(Error::Busy)
    );
    assert_eq!(next.count("watch"), 0);
    assert!(occupied.load(Ordering::Acquire));
    assert_eq!(data.count("deactivate"), 0);
}
#[tokio::test(flavor = "current_thread")]
async fn source_keeper_partial_setup_cleanup_failure_is_cached_without_a_blind_retry() {
    for uncertain in [false, true] {
        let occupied = slot();
        let mut first = true;
        let (mut keeper, records) = keeper_with(
            Lifecycle::default(),
            occupied.clone(),
            move |data, slot, life| {
                if first || uncertain {
                    data.failures.lock().unwrap().push("select");
                    if uncertain {
                        data.failures.lock().unwrap().push("deactivate");
                    }
                    first = false;
                }
                make(&data, &slot, life)
            },
        );
        let error = keeper
            .spawn_live(Instant::now(), |_, _| panic!("failed preparation"))
            .err()
            .unwrap();
        assert!(matches!(error, super::super::sources::Error::Session(_)));
        let data = records.lock().unwrap()[0].clone();
        for step in ["clear", "deactivate", "restore"] {
            assert_eq!(data.count(step), 1);
        }
        assert_eq!(records.lock().unwrap().len(), 1, "no automatic retry");
        if uncertain {
            assert!(matches!(
                error,
                super::super::sources::Error::Session(Error::Release(_))
            ));
            assert_eq!(
                keeper
                    .spawn_live(Instant::now(), |_, _| panic!("quarantined"))
                    .err(),
                Some(error)
            );
            assert!(occupied.load(Ordering::Acquire));
            assert_eq!(records.lock().unwrap().len(), 1);
        } else {
            assert_eq!(
                error,
                super::super::sources::Error::Session(Error::Platform("select"))
            );
            assert!(!occupied.load(Ordering::Acquire));
            assert_eq!(keeper.reap(), Ok(Close::Closed));
            let (mut source, mut updates) = keeper
                .spawn_live(Instant::now(), wait_without_start)
                .unwrap();
            updates
                .wait_for(|s| matches!(s, State::Prepared(_)))
                .await
                .unwrap();
            assert_eq!(records.lock().unwrap().len(), 2);
            source.close().await.unwrap();
            assert_eq!(keeper.close(), Ok(Close::Closed));
            assert!(!occupied.load(Ordering::Acquire));
        }
    }
}
