//! Child of Session tests; retains their real Source/codec fixtures. The fake
//! picker uses the existing Registry/Gate, including its exact pending lease.
#[path = "local_preview_tests.rs"]
mod local_preview_tests;
#[path = "../normal/tests.rs"]
mod normal_ui;
#[path = "../pump/tests.rs"]
mod pump;
#[path = "../room/tests.rs"]
mod room;
use super::*;
use crate::macos_screen::{
    self, Availability, Gate, Pending, Registry,
    controller::{Controller, Id, Platform, Request, Stage},
};
use std::cell::RefCell;

struct Env {
    registry: Arc<Registry>,
    gates: Vec<Arc<Gate<()>>>,
    kinds: Vec<macos_screen::Kind>,
    probes: Vec<Arc<Probe>>,
    preview_controls: Vec<crate::macos_screen::source::Control>,
    factories: Vec<Factory>,
    main: ThreadId,
    present_error: Option<Error>,
    prepare_error: Option<Error>,
    wrong_kind: bool,
    change_on_take: Option<Screen>,
    change_on_prepare: Option<Screen>,
    #[cfg(windows)]
    windows_codec: bool,
}
#[derive(Clone)]
struct FakePlatform(Rc<RefCell<Env>>);
struct Pick {
    pending: Option<Pending<()>>,
    kind: macos_screen::Kind,
}
struct Chosen {
    _pending: Pending<()>,
    kind: macos_screen::Kind,
}
struct Captured {
    fake: Fake,
    _selection: Chosen,
}
impl Driver for Captured {
    fn reader(&self) -> Result<Reader> {
        self.fake.reader()
    }
    fn start(&mut self) -> Result<()> {
        self.fake.start()
    }
    fn progress(&mut self) -> Progress {
        self.fake.progress()
    }
    fn stop(&mut self) -> Progress {
        self.fake.stop()
    }
}
impl FakePlatform {
    fn new() -> Self {
        Self(Rc::new(RefCell::new(Env {
            registry: Arc::new(Registry::default()),
            gates: Vec::new(),
            kinds: Vec::new(),
            probes: Vec::new(),
            preview_controls: Vec::new(),
            factories: Vec::new(),
            main: thread::current().id(),
            present_error: None,
            prepare_error: None,
            wrong_kind: false,
            change_on_take: None,
            change_on_prepare: None,
            #[cfg(windows)]
            windows_codec: false,
        })))
    }
    fn main(&self) {
        assert_eq!(thread::current().id(), self.0.borrow().main);
    }
    fn complete(&self, index: usize, result: Result<()>) {
        self.main();
        let gate = self.0.borrow().gates[index].clone();
        if gate.claim(99, false) {
            assert!(gate.complete(result));
        }
    }
    fn probe(&self, index: usize) -> Arc<Probe> {
        self.0.borrow().probes[index].clone()
    }
    fn factory(&self, index: usize) -> Factory {
        self.0.borrow().factories[index].clone()
    }
    fn picks(&self) -> usize {
        self.0.borrow().gates.len()
    }
    #[cfg(windows)]
    fn real_windows_codec(&self) {
        self.0.borrow_mut().windows_codec = true;
    }
}
impl Platform for FakePlatform {
    type Pending = Pick;
    type Selection = Chosen;
    type Capture = Captured;
    fn prepare_preview(&mut self, selection: Chosen, request: Request) -> Result<Source<Captured>> {
        local_preview_tests::prepare(self, selection, request)
    }
    fn prepare_original(
        &mut self,
        selection: Chosen,
        request: Request,
        binding: &crate::macos_screen::room::Binding,
        consent: crate::macos_screen::stream::original::OriginalConsent,
    ) -> Result<Source<Captured>> {
        room::prepare(self, selection, request, binding, consent)
    }
    fn retirement(&self) -> macos_screen::Retirement {
        self.0.borrow().registry.retirement()
    }
    fn present(&mut self, kind: macos_screen::Kind) -> Result<Pick> {
        self.main();
        let mut env = self.0.borrow_mut();
        if let Some(error) = env.present_error {
            return Err(error);
        }
        let pending = env.registry.begin(
            Availability {
                major: 14,
                framework: true,
                classes: true,
                protocol: true,
                selectors: true,
                main_thread: true,
            },
            kind,
            99,
            false,
        )?;
        env.gates.push(pending.gate.clone());
        env.kinds.push(kind);
        Ok(Pick {
            pending: Some(pending),
            kind,
        })
    }
    fn take(&mut self, pick: &mut Pick) -> Result<Option<Chosen>> {
        self.main();
        if pick.pending.as_ref().unwrap().gate.take()?.is_none() {
            return Ok(None);
        }
        let mut env = self.0.borrow_mut();
        if let Some(screen) = env.change_on_take.take() {
            screen.set_enabled(false);
            screen.set_enabled(true);
        }
        Ok(Some(Chosen {
            _pending: pick.pending.take().unwrap(),
            kind: if env.wrong_kind {
                macos_screen::Kind::Display
            } else {
                pick.kind
            },
        }))
    }
    fn close(&mut self, pick: &mut Pick) {
        self.main();
        pick.pending.take();
    }
    fn kind(&self, selection: &Chosen) -> macos_screen::Kind {
        selection.kind
    }
    fn prepare(
        &mut self,
        selection: Chosen,
        screen: Screen,
        request: Request,
    ) -> Result<Session<Captured>> {
        self.main();
        let mut env = self.0.borrow_mut();
        if let Some(error) = env.prepare_error {
            return Err(error);
        }
        let p = Probe::planned(request.origin, request.plan);
        let f = Factory::new(request.settings);
        #[cfg(windows)]
        if env.windows_codec {
            f.real_windows();
        }
        env.probes.push(p.clone());
        env.factories.push(f.clone());
        let change = env.change_on_prepare.take();
        drop(env);
        let session = Session::prepare_with(
            move || {
                Ok(Captured {
                    fake: Fake(p, Rc::new(())),
                    _selection: selection,
                })
            },
            screen,
            request.plan,
            request.settings,
            request.origin,
            &[AtomicUsize::new(0), AtomicUsize::new(0)],
            move || f.create(),
        )?;
        if let Some(screen) = change {
            screen.set_enabled(false);
            screen.set_enabled(true);
        }
        Ok(session)
    }
}
fn request() -> Request {
    Request {
        kind: macos_screen::Kind::Window,
        plan: plan(),
        settings: settings(),
        origin: Instant::now() - Duration::from_secs(2),
    }
}
fn setup_controller() -> (Controller<FakePlatform>, FakePlatform, Screen) {
    let platform = FakePlatform::new();
    let screen = screen();
    (
        Controller::new(platform.clone(), screen.clone()),
        platform,
        screen,
    )
}
fn start_controller(c: &mut Controller<FakePlatform>, p: &FakePlatform) -> Id {
    let id = c.request(request()).unwrap();
    assert_eq!(c.progress().owner.unwrap().stage, Stage::Picking);
    let index = p.picks() - 1;
    p.complete(index, Ok(()));
    c.progress();
    wait(|| c.progress().owner.unwrap().session.as_ref().unwrap().source == Progress::Running);
    id
}
fn live_controller(c: &mut Controller<FakePlatform>, p: &FakePlatform) -> Id {
    let id = start_controller(c, p);
    let probe = p.probe(0);
    // Like the Session fixture, require one actually accepted image while
    // retaining the real bounded injector and its transient-drop accounting.
    wait(|| probe.emit([0, 0, 255, 255], Color::Srgb));
    wait(|| c.progress().owner.unwrap().stage == Stage::Session(Progress::Running));
    id
}
fn finish_controller(c: &mut Controller<FakePlatform>) {
    wait(|| c.progress().owner.is_none());
}

#[test]
fn idle_controller_never_presents_picker_or_creates_session() {
    let (mut c, p, _) = setup_controller();
    for _ in 0..10 {
        let v = c.progress();
        assert!(v.owner.is_none() && v.queued.is_none() && v.last.is_none());
    }
    assert_eq!(p.picks(), 0);
    assert!(p.0.borrow().probes.is_empty());
}
#[test]
fn explicit_request_picks_then_starts_only_after_matching_selection() {
    let (mut c, p, screen) = setup_controller();
    let id = c.request(request()).unwrap();
    assert_eq!(p.picks(), 0);
    assert_eq!(c.view().owner.unwrap().stage, Stage::Queued);
    for _ in 0..4 {
        assert_eq!(c.progress().owner.unwrap().stage, Stage::Picking);
    }
    assert_eq!(p.picks(), 1);
    assert!(p.0.borrow().probes.is_empty());
    p.complete(0, Ok(()));
    c.progress();
    wait(|| c.progress().owner.unwrap().session.as_ref().unwrap().source == Progress::Running);
    assert!(!screen.state().active);
    assert_eq!(p.factory(0).creates(), 0);
    assert!(p.probe(0).emit([0, 0, 255, 255], Color::Srgb));
    wait(|| c.progress().owner.unwrap().stage == Stage::Session(Progress::Running));
    assert!(screen.state().active);
    assert!(c.cancel(id));
    finish_controller(&mut c);
    assert!(!screen.state().active);
    let last = c.view().last.unwrap();
    assert_eq!(last.id, id);
    assert_eq!(last.stage, Stage::Ended(Ok(())));
    ok(last.session.as_ref().unwrap());
}
#[test]
fn cancel_queued_request_is_terminal_without_any_sdk_call() {
    let (mut c, p, _) = setup_controller();
    let id = c.request(request()).unwrap();
    assert!(c.cancel(id));
    assert!(!c.cancel(id));
    assert!(c.progress().owner.is_none());
    assert_eq!(p.picks(), 0);
    assert_eq!(
        c.view().last.unwrap().stage,
        Stage::Ended(Err(Error::Cancelled))
    );
}
#[test]
fn pending_cancel_closes_exact_gate_and_late_selection_cannot_start_capture() {
    let (mut c, p, _) = setup_controller();
    let id = c.request(request()).unwrap();
    c.progress();
    let gate = p.0.borrow().gates[0].clone();
    assert!(gate.claim(99, false));
    assert!(c.cancel(id));
    finish_controller(&mut c);
    assert!(!gate.complete(Ok(())));
    assert!(p.0.borrow().probes.is_empty());
    assert_eq!(p.0.borrow().registry.0.lock().unwrap().active, None);
}
#[test]
fn obsolete_picker_result_cannot_complete_a_replacement_request() {
    let (mut c, p, _) = setup_controller();
    let a = c.request(request()).unwrap();
    c.progress();
    let old = p.0.borrow().gates[0].clone();
    assert!(old.claim(99, false));
    let b = c
        .request(Request {
            kind: macos_screen::Kind::Display,
            ..request()
        })
        .unwrap();
    assert_ne!(a, b);
    c.progress();
    assert_eq!(p.picks(), 2);
    assert!(!old.complete(Ok(())));
    assert!(!c.cancel(a));
    assert_eq!(c.view().owner.unwrap().id, b);
    assert!(p.0.borrow().probes.is_empty());
    p.complete(1, Ok(()));
    c.progress();
    assert!(c.handle(b).is_some());
    assert!(c.cancel(b));
    finish_controller(&mut c);
}
#[test]
fn replacement_waits_for_actual_selection_retirement_and_both_component_ends() {
    let (mut c, p, _) = setup_controller();
    let a = live_controller(&mut c, &p);
    let old = c.handle(a).unwrap();
    let probe = p.probe(0);
    probe.hold_retire.store(true, Ordering::Release);
    let b = c.request(request()).unwrap();
    wait(|| {
        c.progress()
            .owner
            .unwrap()
            .session
            .as_ref()
            .unwrap()
            .source_worker_joined
    });
    wait(|| {
        matches!(
            c.progress()
                .owner
                .unwrap()
                .session
                .as_ref()
                .unwrap()
                .encoder,
            Progress::Ended(_)
        )
    });
    assert_eq!(p.picks(), 1);
    assert_eq!(c.view().queued, Some(b));
    assert_eq!(
        c.view().owner.unwrap().stage,
        Stage::Session(Progress::Closing)
    );
    assert!(p.0.borrow().registry.0.lock().unwrap().active.is_some());
    probe.retire();
    wait(|| c.progress().owner.unwrap().id == b);
    assert_eq!(p.picks(), 2);
    ok(&old.progress());
    assert!(!c.cancel(a));
    old.stop();
    assert_eq!(c.view().owner.unwrap().id, b);
    c.cancel(b);
    finish_controller(&mut c);
}
#[test]
fn blocked_codec_destruction_prevents_new_picker_without_blocking_main_progress() {
    let (mut c, p, _) = setup_controller();
    let a = live_controller(&mut c, &p);
    let block = p.factory(0).block_drop();
    let b = c.request(request()).unwrap();
    let before = Instant::now();
    c.progress();
    assert!(before.elapsed() < Duration::from_secs(1));
    wait(|| block.entered());
    wait(|| {
        matches!(
            c.progress().owner.unwrap().session.as_ref().unwrap().source,
            Progress::Ended(_)
        )
    });
    assert_eq!(c.view().owner.unwrap().id, a);
    assert_eq!(p.picks(), 1);
    block.open();
    wait(|| c.progress().owner.unwrap().id == b);
    assert_eq!(p.picks(), 2);
    c.cancel(b);
    finish_controller(&mut c);
}
#[test]
fn native_retained_owner_blocks_replacement_instead_of_dropping_the_lease() {
    let (mut c, p, _) = setup_controller();
    live_controller(&mut c, &p);
    p.probe(0).stop_error.store(true, Ordering::Release);
    let b = c.request(request()).unwrap();
    wait(|| {
        c.progress().owner.unwrap().stage == Stage::Session(Progress::Retained(Error::Platform))
    });
    for _ in 0..5 {
        c.progress();
    }
    assert_eq!(p.picks(), 1);
    assert_eq!(c.view().queued, Some(b));
    assert!(p.0.borrow().registry.0.lock().unwrap().active.is_some());
    c.cancel(b);
    assert!(c.view().queued.is_none());
}
#[test]
fn only_latest_queued_replacement_can_be_presented() {
    let (mut c, p, _) = setup_controller();
    live_controller(&mut c, &p);
    let probe = p.probe(0);
    probe.hold_retire.store(true, Ordering::Release);
    let b = c.request(request()).unwrap();
    let d = c
        .request(Request {
            kind: macos_screen::Kind::Display,
            ..request()
        })
        .unwrap();
    assert!(!c.cancel(b));
    wait(|| {
        c.progress()
            .owner
            .unwrap()
            .session
            .as_ref()
            .unwrap()
            .source_worker_joined
    });
    probe.retire();
    wait(|| c.progress().owner.unwrap().id == d);
    assert_eq!(p.picks(), 2);
    assert_eq!(p.0.borrow().kinds[1], macos_screen::Kind::Display);
    c.cancel(d);
    finish_controller(&mut c);
}
#[test]
fn consent_change_closes_pending_pick_and_requires_a_new_explicit_request() {
    let (mut c, p, screen) = setup_controller();
    let id = c.request(request()).unwrap();
    c.progress();
    screen.set_enabled(false);
    screen.set_enabled(true);
    finish_controller(&mut c);
    assert_eq!(c.view().last.unwrap().id, id);
    assert_eq!(
        c.view().last.unwrap().stage,
        Stage::Ended(Err(Error::State))
    );
    p.complete(0, Ok(()));
    for _ in 0..5 {
        c.progress();
    }
    assert_eq!(p.picks(), 1);
    assert!(p.0.borrow().probes.is_empty());
}
#[test]
fn consent_change_during_take_or_prepare_does_not_start_sdk() {
    for prepare in [false, true] {
        let (mut c, p, screen) = setup_controller();
        c.request(request()).unwrap();
        c.progress();
        if prepare {
            p.0.borrow_mut().change_on_prepare = Some(screen.clone());
        } else {
            p.0.borrow_mut().change_on_take = Some(screen.clone());
        }
        p.complete(0, Ok(()));
        c.progress();
        finish_controller(&mut c);
        assert_eq!(p.picks(), 1);
        assert!(
            p.0.borrow()
                .probes
                .iter()
                .all(|probe| probe.starts.load(Ordering::Acquire) == 0)
        );
    }
}
#[test]
fn picker_cancel_failure_and_wrong_kind_do_not_prepare_a_source() {
    for error in [Error::Cancelled, Error::Platform] {
        let (mut c, p, _) = setup_controller();
        c.request(request()).unwrap();
        c.progress();
        p.complete(0, Err(error));
        finish_controller(&mut c);
        assert_eq!(c.view().last.unwrap().stage, Stage::Ended(Err(error)));
        assert!(p.0.borrow().probes.is_empty());
    }
    let (mut c, p, _) = setup_controller();
    p.0.borrow_mut().wrong_kind = true;
    c.request(request()).unwrap();
    c.progress();
    p.complete(0, Ok(()));
    finish_controller(&mut c);
    assert_eq!(
        c.view().last.unwrap().stage,
        Stage::Ended(Err(Error::Changed))
    );
    assert!(p.0.borrow().probes.is_empty());
}
#[test]
fn present_and_prepare_errors_do_not_automatically_retry_or_keep_the_picker_lease() {
    for prepare in [false, true] {
        let (mut c, p, _) = setup_controller();
        if prepare {
            p.0.borrow_mut().prepare_error = Some(Error::Limit);
        } else {
            p.0.borrow_mut().present_error = Some(Error::Unavailable);
        }
        let id = c.request(request()).unwrap();
        c.progress();
        if prepare {
            p.complete(0, Ok(()));
        }
        finish_controller(&mut c);
        let count = p.picks();
        for _ in 0..4 {
            c.progress();
        }
        assert_eq!(p.picks(), count);
        assert_eq!(c.view().last.unwrap().id, id);
        assert_eq!(p.0.borrow().registry.0.lock().unwrap().active, None);
    }
}
#[test]
fn async_session_error_is_retained_in_report_and_never_auto_reopens_picker() {
    let (mut c, p, _) = setup_controller();
    let id = live_controller(&mut c, &p);
    p.factory(0).fail_encode();
    finish_controller(&mut c);
    let last = c.view().last.unwrap();
    assert_eq!(last.id, id);
    assert!(matches!(last.stage, Stage::Ended(Err(Error::Codec(_)))));
    assert!(matches!(
        last.session.unwrap().encoder,
        Progress::Ended(Err(Error::Codec(_)))
    ));
    for _ in 0..4 {
        c.progress();
    }
    assert_eq!(p.picks(), 1);
}
#[test]
fn controller_drop_never_activates_queued_replacement_and_preserves_real_handle_join() {
    let (mut c, p, screen) = setup_controller();
    let id = live_controller(&mut c, &p);
    let old = c.handle(id).unwrap();
    let block = p.factory(0).block_drop();
    c.request(request()).unwrap();
    drop(c);
    wait(|| block.entered());
    assert_eq!(p.picks(), 1);
    assert_eq!(old.progress().progress(), Progress::Closing);
    assert!(!screen.state().active);
    block.open();
    ok(&handle_ended(&old));
    assert_eq!(p.0.borrow().registry.0.lock().unwrap().active, None);
}
#[test]
fn ids_from_other_controllers_and_invalid_requests_cannot_change_current_intent() {
    let (mut a, _, _) = setup_controller();
    let other = a.request(request()).unwrap();
    let (mut c, p, screen) = setup_controller();
    let current = c.request(request()).unwrap();
    assert_ne!(other, current);
    assert!(!c.cancel(other));
    for request in [
        Request {
            origin: Instant::now() + Duration::from_secs(1),
            ..request()
        },
        Request {
            settings: Settings {
                width: 18,
                ..settings()
            },
            ..request()
        },
        Request {
            plan: Plan { fps: 0, ..plan() },
            ..request()
        },
    ] {
        assert!(c.request(request).is_err());
    }
    assert_eq!(c.view().owner.unwrap().id, current);
    assert_eq!(p.picks(), 0);
    screen.set_enabled(false);
    assert!(matches!(c.request(request()), Err(Error::State)));
    c.progress();
    assert!(c.view().owner.is_none());
}
