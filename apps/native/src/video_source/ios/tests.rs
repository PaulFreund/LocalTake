use super::*;
#[path = "room_tests.rs"]
mod room_tests;
use crate::video_source::{self, Color, Observer, Source, State, Transfer};
use std::{
    cell::RefCell,
    sync::{Condvar, Mutex, atomic::AtomicUsize},
    thread,
    time::Duration,
};

fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
fn wait(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(3);
    while !ready() {
        assert!(Instant::now() < end, "owned iOS camera fixture deadline");
        thread::sleep(Duration::from_millis(1));
    }
}
struct Shared {
    callback: Mutex<Option<Callback>>,
    prepares: AtomicUsize,
    starts: AtomicUsize,
    stops: AtomicUsize,
    drains: AtomicUsize,
    permitted: AtomicBool,
    stop_fault: AtomicBool,
    stop_entered: AtomicBool,
    gate: (Mutex<bool>, Condvar),
}
impl Default for Shared {
    fn default() -> Self {
        Self {
            callback: Mutex::new(None),
            prepares: 0.into(),
            starts: 0.into(),
            stops: 0.into(),
            drains: 0.into(),
            permitted: true.into(),
            stop_fault: false.into(),
            stop_entered: false.into(),
            gate: (Mutex::new(false), Condvar::new()),
        }
    }
}
impl Shared {
    fn callback(&self) -> Callback {
        self.callback.lock().unwrap().as_ref().unwrap().clone()
    }
    fn release(&self) {
        *self.gate.0.lock().unwrap() = false;
        self.gate.1.notify_all();
    }
}
struct Fake(Arc<Shared>);
impl Registration for Fake {
    fn prepare(&mut self, id: &str, _: Layout, callback: Callback) -> Result<()> {
        assert_eq!(id, "explicit-ios-camera");
        self.0.prepares.fetch_add(1, Ordering::AcqRel);
        self.check()?;
        *self.0.callback.lock().unwrap() = Some(callback);
        Ok(())
    }
    fn check(&mut self) -> Result<()> {
        if self.0.permitted.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err(Error::Permission)
        }
    }
    fn start(&mut self) -> Result<()> {
        self.check()?;
        self.0.starts.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.0.stops.fetch_add(1, Ordering::AcqRel);
        self.0.stop_entered.store(true, Ordering::Release);
        let guard = self.0.gate.0.lock().unwrap();
        let (guard, timeout) = self
            .0
            .gate
            .1
            .wait_timeout_while(guard, Duration::from_secs(3), |held| *held)
            .unwrap();
        if timeout.timed_out() && *guard {
            return Err(Error::State);
        }
        if self.0.stop_fault.load(Ordering::Acquire) {
            Err(Error::State)
        } else {
            Ok(())
        }
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.0.drains.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}
fn camera(life: Lifecycle) -> Camera {
    Camera::selected("explicit-ios-camera".into(), life).unwrap()
}
fn factory(camera: &Camera, shared: Arc<Shared>, occupied: Arc<AtomicBool>) -> LiveFactory {
    camera.factory_with(settings(), occupied, move |_| Fake(shared.clone()))
}
fn spawn(factory: &LiveFactory) -> (Source, tokio::sync::watch::Receiver<State>, Instant) {
    let origin = Instant::now() - Duration::from_secs(1);
    let (source, state) = factory(origin).unwrap();
    (source, state, origin)
}
fn ready(state: &tokio::sync::watch::Receiver<State>) {
    wait(|| *state.borrow() == State::Prepared);
}
fn ended(state: &tokio::sync::watch::Receiver<State>) -> video_source::Result<()> {
    wait(|| matches!(*state.borrow(), State::Ended(_)));
    match *state.borrow() {
        State::Ended(result) => result,
        _ => unreachable!(),
    }
}
fn close(source: &mut Source) -> video_source::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(source.close())
}
#[derive(Default)]
struct View {
    frames: AtomicUsize,
    closed: AtomicBool,
}
impl Observer for View {
    fn frame(&self, s: Settings, c: Color, _: u64, bytes: &[u8]) {
        assert!(!self.closed.load(Ordering::Acquire));
        assert!(s == settings());
        assert_eq!(c, Color::Bt709Limited(Transfer::Bt709));
        assert!(bytes.iter().all(|b| *b == 37));
        self.frames.fetch_add(1, Ordering::AcqRel);
    }
    fn close(&self) {
        self.closed.store(true, Ordering::Release);
    }
}
fn stamp(origin: Instant) -> macos::Stamp {
    macos::original_tests::fact(
        origin,
        origin.elapsed().as_nanos() as u64,
        macos::Time {
            value: origin.elapsed().as_nanos() as i64,
            scale: 1_000_000_000,
            flags: 1,
            epoch: 0,
        },
        0,
    )
}

#[test]
fn invalid_and_suspended_choices_are_rejected_without_preparation() {
    for id in ["", "x\0y", "x\ny"] {
        assert!(matches!(
            Camera::selected(id.into(), Lifecycle::default()),
            Err(video_source::Error::Input)
        ));
    }
    assert!(matches!(
        Camera::selected("x".repeat(4097), Lifecycle::default()),
        Err(video_source::Error::Input)
    ));
    let life = Lifecycle::default();
    life.suspend();
    assert!(matches!(
        Camera::selected("camera".into(), life),
        Err(video_source::Error::Unavailable)
    ));
}
#[test]
fn constructing_choice_is_inert_and_old_factory_cannot_follow_same_uid_reselection() {
    let life = Lifecycle::default();
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let old = camera(life.clone());
    let old_factory = factory(&old, shared.clone(), occupied.clone());
    assert_eq!(shared.prepares.load(Ordering::Acquire), 0);
    drop(old);
    let _fresh = camera(life);
    assert!(matches!(
        old_factory(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    assert!(!occupied.load(Ordering::Acquire));
    assert_eq!(shared.prepares.load(Ordering::Acquire), 0);
}
#[test]
fn fast_scene_cycle_invalidates_old_factory_and_fresh_choice_can_prepare() {
    let life = Lifecycle::default();
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let old = camera(life.clone());
    let old_factory = factory(&old, shared.clone(), occupied.clone());
    life.suspend();
    life.resume();
    assert!(matches!(
        old_factory(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    let fresh = camera(life);
    let (mut source, state, _) = spawn(&factory(&fresh, shared.clone(), occupied.clone()));
    ready(&state);
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert_eq!(close(&mut source), Ok(()));
    assert!(!occupied.load(Ordering::Acquire));
    assert_eq!(shared.drains.load(Ordering::Acquire), 1);
}
#[test]
fn prepared_scene_cycle_cannot_start_and_still_stops_and_drains() {
    let life = Lifecycle::default();
    let choice = camera(life.clone());
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (mut source, state, _) = spawn(&factory(&choice, shared.clone(), occupied.clone()));
    ready(&state);
    life.suspend();
    life.resume();
    source.start_live(Arc::new(View::default())).unwrap();
    assert_eq!(ended(&state), Err(video_source::Error::Unavailable));
    assert_eq!(close(&mut source), Err(video_source::Error::Unavailable));
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert_eq!(shared.stops.load(Ordering::Acquire), 1);
    assert_eq!(shared.drains.load(Ordering::Acquire), 1);
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn inventory_revocation_denies_retained_factory_and_prepared_start_without_releasing_early() {
    let life = Lifecycle::default();
    let admitted = Arc::new(AtomicBool::new(true));
    let old = Camera::selected_under("explicit-ios-camera".into(), life.clone(), admitted.clone())
        .unwrap();
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let old_factory = factory(&old, shared.clone(), occupied.clone());
    let (mut source, state, _) = spawn(&old_factory);
    ready(&state);
    admitted.store(false, Ordering::Release);
    assert!(matches!(
        old_factory(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    assert!(occupied.load(Ordering::Acquire));
    source.start_live(Arc::new(View::default())).unwrap();
    assert_eq!(ended(&state), Err(video_source::Error::Unavailable));
    assert_eq!(close(&mut source), Err(video_source::Error::Unavailable));
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert_eq!(shared.stops.load(Ordering::Acquire), 1);
    assert_eq!(shared.drains.load(Ordering::Acquire), 1);
    assert!(!occupied.load(Ordering::Acquire));
    let fresh = Camera::selected_under(
        "explicit-ios-camera".into(),
        life,
        Arc::new(AtomicBool::new(true)),
    )
    .unwrap();
    assert!(fresh.current());
    assert!(!old.current());
    assert!(matches!(
        old_factory(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
}
#[test]
fn callback_rechecks_lifecycle_before_and_after_copy_and_retires_observer() {
    let life = Lifecycle::default();
    let choice = camera(life.clone());
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (mut source, state, origin) = spawn(&factory(&choice, shared.clone(), occupied.clone()));
    ready(&state);
    let view = Arc::new(View::default());
    source.start_live(view.clone()).unwrap();
    let callback = shared.callback();
    let first = stamp(origin);
    wait(|| {
        callback
            .fill_timed(first, |out| {
                out.fill(37);
                Ok(Color::Bt709Limited(Transfer::Bt709))
            })
            .unwrap()
    });
    wait(|| view.frames.load(Ordering::Acquire) == 1);
    let copied = AtomicBool::new(false);
    let next = stamp(origin);
    let mut result = Ok(false);
    wait(|| {
        result = callback.fill_timed(next, |out| {
            copied.store(true, Ordering::Release);
            out.fill(88);
            life.suspend();
            life.resume();
            Ok(Color::Bt709Limited(Transfer::Bt709))
        });
        copied.load(Ordering::Acquire)
    });
    assert_eq!(result, Err(Error::Changed));
    assert!(copied.load(Ordering::Acquire));
    callback.fail(Error::Changed);
    assert_eq!(
        callback.fill_timed(stamp(origin), |_| panic!("revoked callback must not copy")),
        Err(Error::Changed)
    );
    assert_eq!(ended(&state), Err(video_source::Error::Unavailable));
    assert_eq!(close(&mut source), Err(video_source::Error::Unavailable));
    assert_eq!(view.frames.load(Ordering::Acquire), 1);
    assert!(view.closed.load(Ordering::Acquire));
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn same_uid_reselection_waits_for_actual_stop_and_drain() {
    let life = Lifecycle::default();
    let old = camera(life.clone());
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (mut source, state, _) = spawn(&factory(&old, shared.clone(), occupied.clone()));
    ready(&state);
    *shared.gate.0.lock().unwrap() = true;
    drop(old);
    let joining = thread::spawn(move || close(&mut source));
    wait(|| shared.stop_entered.load(Ordering::Acquire));
    assert!(occupied.load(Ordering::Acquire));
    assert_eq!(shared.drains.load(Ordering::Acquire), 0);
    let fresh = camera(life);
    let next_factory = factory(&fresh, shared.clone(), occupied.clone());
    let (mut rejected, state, _) = spawn(&next_factory);
    assert_eq!(ended(&state), Err(video_source::Error::Unavailable));
    assert_eq!(close(&mut rejected), Err(video_source::Error::Unavailable));
    assert_eq!(shared.prepares.load(Ordering::Acquire), 1);
    shared.release();
    assert_eq!(joining.join().unwrap(), Ok(()));
    assert!(!occupied.load(Ordering::Acquire));
    let (mut next, state, _) = spawn(&next_factory);
    ready(&state);
    assert_eq!(close(&mut next), Ok(()));
    assert_eq!(shared.prepares.load(Ordering::Acquire), 2);
    assert_eq!(shared.drains.load(Ordering::Acquire), 2);
}
#[test]
fn failed_stop_quarantines_slot_and_does_not_attempt_a_replacement() {
    let life = Lifecycle::default();
    let choice = camera(life.clone());
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (mut source, state, _) = spawn(&factory(&choice, shared.clone(), occupied.clone()));
    ready(&state);
    shared.stop_fault.store(true, Ordering::Release);
    assert_eq!(close(&mut source), Err(video_source::Error::Thread));
    assert!(occupied.load(Ordering::Acquire));
    assert_eq!(shared.drains.load(Ordering::Acquire), 0);
    drop(choice);
    let fresh = camera(life);
    let (mut next, state, _) = spawn(&factory(&fresh, shared.clone(), occupied.clone()));
    assert_eq!(ended(&state), Err(video_source::Error::Unavailable));
    assert_eq!(close(&mut next), Err(video_source::Error::Unavailable));
    assert_eq!(shared.prepares.load(Ordering::Acquire), 1);
}
#[test]
fn permission_loss_while_prepared_never_starts_capture() {
    let choice = camera(Lifecycle::default());
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let (mut source, state, _) = spawn(&factory(&choice, shared.clone(), occupied.clone()));
    ready(&state);
    shared.permitted.store(false, Ordering::Release);
    source.start_live(Arc::new(View::default())).unwrap();
    assert_eq!(ended(&state), Err(video_source::Error::Unavailable));
    assert_eq!(close(&mut source), Err(video_source::Error::Unavailable));
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert_eq!(shared.stops.load(Ordering::Acquire), 1);
    assert_eq!(shared.drains.load(Ordering::Acquire), 1);
    assert!(!occupied.load(Ordering::Acquire));
}

struct Policy {
    state: RefCell<SessionState>,
    calls: RefCell<Vec<&'static str>>,
    ignore: u8,
}
impl Policy {
    fn new(ignore: u8) -> Self {
        Self {
            state: RefCell::new(SessionState {
                shared_audio: false,
                automatic_audio: true,
                input_priority: false,
                interrupted: false,
            }),
            calls: RefCell::new(Vec::new()),
            ignore,
        }
    }
}
impl Session for Policy {
    fn automatic_audio(&self, enabled: bool) {
        assert!(!enabled);
        self.calls.borrow_mut().push("automatic-off");
        if self.ignore & 1 == 0 {
            self.state.borrow_mut().automatic_audio = enabled;
        }
    }
    fn shared_audio(&self, enabled: bool) {
        assert!(enabled);
        self.calls.borrow_mut().push("shared-on");
        if self.ignore & 2 == 0 {
            self.state.borrow_mut().shared_audio = enabled;
        }
    }
    fn input_priority(&self) -> Result<()> {
        self.calls.borrow_mut().push("input-priority");
        if self.ignore & 4 == 0 {
            self.state.borrow_mut().input_priority = true;
        }
        Ok(())
    }
    fn state(&self) -> SessionState {
        *self.state.borrow()
    }
}
#[test]
fn application_audio_policy_is_explicit_and_later_change_is_terminal() {
    let policy = Policy::new(0);
    assert_eq!(configure_session(&policy), Ok(()));
    assert_eq!(
        *policy.calls.borrow(),
        ["automatic-off", "shared-on", "input-priority"]
    );
    policy.state.borrow_mut().automatic_audio = true;
    assert_eq!(check_session(&policy), Err(Error::Changed));
    assert_eq!(policy.calls.borrow().len(), 3);
}
#[test]
fn ignored_audio_policy_or_interruption_cannot_claim_camera_readiness() {
    for bit in [1, 2, 4] {
        assert_eq!(configure_session(&Policy::new(bit)), Err(Error::Changed));
    }
    let policy = Policy::new(0);
    policy.state.borrow_mut().interrupted = true;
    assert_eq!(configure_session(&policy), Err(Error::Changed));
}
