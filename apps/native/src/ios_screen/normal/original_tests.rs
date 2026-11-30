//! Normal actor/recorder identity barrier for the actual common original owner.
//! Owned synthetic callbacks/pixels/consumer; no Apple SDK or original storage.
use super::*;
use crate::{
    ios_close::ScreenClose,
    source_choices::{self, Consent},
};
use localtake_native_core::{Command, live::Screen};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Instant,
};
#[path = "original_fixture.rs"]
mod fixture;
use fixture::*;

fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !ready() {
        assert!(Instant::now() < deadline, "new original Main deadline");
        std::thread::sleep(Duration::from_millis(1));
    }
}
async fn poll_until(
    main: &mut Service<super::lifecycle_fixture::FakeCapture>,
    mut ready: impl FnMut() -> bool,
) {
    tokio::time::timeout(WAIT, async {
        loop {
            main.poll();
            if ready() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
}
fn setup() -> (
    Service<super::lifecycle_fixture::FakeCapture>,
    Selection,
    Consent,
    Lease,
) {
    let selection: Selection = Default::default();
    let main = Service::new(selection.clone(), Lifecycle::default()).unwrap();
    let (_, mut consent) = source_choices::freeze(selection.clone()).unwrap();
    consent.bind_screen(Screen::default());
    consent.bind_ios_screen_scope(Instant::now());
    let room = selection.lock().unwrap().ios_screen_room().unwrap();
    (main, selection, consent, room)
}

#[test]
fn original_room_binding_is_inert_current_one_use_and_preflight_does_not_create_a_worker() {
    let (mut main, selection, consent, room) = setup();
    let scope = room.original();
    assert_eq!(scope.origin(), room.origin());
    assert_eq!(scope.phase(), Phase::Starting);
    assert!(scope.available());
    assert!(main.original.is_none() && main.original_opening.is_none());
    let other = Lease::new(Screen::default(), Instant::now(), Lifecycle::default());
    assert!(!other.original().is(&scope));
    assert!(
        selection
            .lock()
            .unwrap()
            .authorize_ios_original(&other)
            .is_err()
    );
    assert!(
        main.prepare_original(Plan {
            width: 3,
            height: 4
        })
        .is_err()
    );
    assert!(scope.available());
    let granted = main.prepare_original(PLAN).unwrap();
    assert!(main.prepare_original(PLAN).is_err());
    let control = Arc::new(Control::default());
    control.preflight.store(true, Ordering::SeqCst);
    let probe = Arc::new(Probe::default());
    let gate = Arc::new(AtomicBool::new(false));
    let sdk = Arc::new(AtomicBool::new(false));
    let result = control.open(
        &granted.original(),
        probe.clone(),
        sdk.clone(),
        gate.clone(),
        None,
        Arc::new(|| {}),
    );
    assert_eq!(
        main.original_started(granted, result),
        Err(Error::Unavailable)
    );
    assert_eq!(scope.phase(), Phase::Ended(Err(Error::Unavailable)));
    assert!(!scope.available());
    assert_eq!(control.opens.load(Ordering::SeqCst), 1);
    assert_eq!(control.drops.load(Ordering::SeqCst), 1);
    assert_eq!(probe.created.load(Ordering::SeqCst), 0);
    assert!(!gate.load(Ordering::SeqCst) && !sdk.load(Ordering::SeqCst));
    assert!(
        selection
            .lock()
            .unwrap()
            .authorize_ios_screen(&room)
            .is_err()
    );
    assert!(main.prepare_original(PLAN).is_err());
    assert!(main.poll());
    drop(consent);
    assert!(!selection.lock().unwrap().locked());
    other.request_close();
    assert!(other.original().ended());
}

#[tokio::test(flavor = "current_thread")]
async fn normal_actor_keeps_identity_after_sdk_ack_admitted_copy_and_port_finish_until_original_destructor_join()
 {
    for fail_finish in [false, true] {
        let mut room = Room::new().await;
        let control = Arc::new(Control::default());
        control.auto_start.store(true, Ordering::SeqCst);
        let probe = Arc::new(Probe::default());
        probe.hold_drop.store(true, Ordering::SeqCst);
        probe.fail_finish.store(fail_finish, Ordering::SeqCst);
        let scope = room.open(&control, probe.clone());
        assert!(room.main.prepare_original(PLAN).is_err());
        assert!(
            room.main
                .prepare(
                    super::lifecycle_fixture::PLAN,
                    super::lifecycle_fixture::settings()
                )
                .is_err()
        );
        let live = room.lease();
        assert!(
            room.selection
                .lock()
                .unwrap()
                .authorize_ios_screen(&live)
                .is_err()
        );
        let copy_gate = Arc::new(Gate::default());
        let copied = control.held_frame(copy_gate.clone());
        room.until(|_| copy_gate.entered.load(Ordering::SeqCst))
            .await;
        room.commands.send(Command::Shutdown).await.unwrap();
        room.until(|_| control.stop_pending()).await;
        control.stop_ack();
        assert!(!room.main.poll());
        assert_eq!(control.drops.load(Ordering::SeqCst), 0);
        room.held();
        assert_eq!(scope.phase(), Phase::Closing);
        assert!(!room.actor.as_ref().unwrap().is_finished());
        copy_gate.open();
        assert!(!copied.join().unwrap());
        probe.start.open();
        room.until(|_| {
            probe.drop_gate.entered.load(Ordering::SeqCst)
                && control.drops.load(Ordering::SeqCst) == 1
        })
        .await;
        assert_eq!(probe.frames.load(Ordering::SeqCst), 1);
        assert_eq!(*probe.finished.lock().unwrap(), Some(Ok(())));
        assert_eq!(control.drops.load(Ordering::SeqCst), 1);
        assert!(!room.sdk_gate.load(Ordering::SeqCst));
        assert!(room.gate.load(Ordering::SeqCst));
        assert!(!scope.ended());
        assert!(room.lease().ended());
        assert!(room.selection.lock().unwrap().locked());
        assert!(source_choices::freeze(room.selection.clone()).is_none());
        assert!(!room.main.poll() && !room.actor.as_ref().unwrap().is_finished());
        room.held();
        probe.drop_gate.open();
        room.until(|r| scope.ended() && r.actor.as_ref().unwrap().is_finished())
            .await;
        tokio::time::timeout(WAIT, room.actor.take().unwrap())
            .await
            .unwrap()
            .unwrap();
        let expected = if fail_finish {
            Err(Error::Format)
        } else {
            Ok(())
        };
        assert_eq!(scope.phase(), Phase::Ended(expected));
        assert_eq!(room.main.result, expected);
        probe.joined(1);
        assert!(!room.gate.load(Ordering::SeqCst));
        assert!(!room.selection.lock().unwrap().locked());
        room.free();
        room.stop_server().await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn abandoned_normal_consent_revokes_without_main_callout_under_choices_and_waiter_needs_actual_original_join()
 {
    let (mut main, selection, consent, room) = setup();
    let control = Arc::new(Control::default());
    control.auto_start.store(true, Ordering::SeqCst);
    let probe = Arc::new(Probe::default());
    probe.hold_drop.store(true, Ordering::SeqCst);
    let gate = Arc::new(AtomicBool::new(false));
    let sdk = Arc::new(AtomicBool::new(false));
    let granted = main.prepare_original(PLAN).unwrap();
    let scope = granted.original();
    let same_thread_calls = Arc::new(AtomicUsize::new(0));
    let observed = same_thread_calls.clone();
    let chosen = selection.clone();
    let main_thread = std::thread::current().id();
    let wake = Arc::new(move || {
        if std::thread::current().id() == main_thread {
            assert!(
                chosen.try_lock().is_ok(),
                "Main callback under Choices mutex"
            );
            observed.fetch_add(1, Ordering::SeqCst);
        }
    });
    let opened = control.open(&scope, probe.clone(), sdk.clone(), gate.clone(), None, wake);
    main.original_started(granted, opened).unwrap();
    assert!(control.frame());
    probe.start.open();
    poll_until(&mut main, || probe.frames.load(Ordering::SeqCst) == 1).await;
    let before = same_thread_calls.load(Ordering::SeqCst);
    {
        let _locked = selection.lock().unwrap();
        scope.request_close();
    }
    assert_eq!(same_thread_calls.load(Ordering::SeqCst), before);
    drop(consent);
    assert!(selection.lock().unwrap().locked());
    assert!(source_choices::freeze(selection.clone()).is_none());
    let closing = scope.clone();
    let waiter = tokio::spawn(async move { closing.close().await });
    main.poll();
    control.stop_ack();
    poll_until(&mut main, || probe.drop_gate.entered.load(Ordering::SeqCst)).await;
    assert_eq!(control.drops.load(Ordering::SeqCst), 1);
    assert!(!waiter.is_finished());
    assert!(!scope.ended());
    assert!(room.ended());
    assert!(gate.load(Ordering::SeqCst));
    assert!(selection.lock().unwrap().clear().is_err());
    probe.drop_gate.open();
    poll_until(&mut main, || scope.ended()).await;
    assert_eq!(
        tokio::time::timeout(WAIT, waiter).await.unwrap().unwrap(),
        Ok(())
    );
    probe.joined(1);
    assert!(!gate.load(Ordering::SeqCst) && !sdk.load(Ordering::SeqCst));
    assert!(!selection.lock().unwrap().locked());
    let (_, mut next) = source_choices::freeze(selection.clone()).unwrap();
    let next_screen = Screen::default();
    next.bind_screen(next_screen.clone());
    next.bind_ios_screen_scope(Instant::now());
    let fresh = selection.lock().unwrap().ios_screen_room().unwrap();
    assert!(!fresh.original().is(&scope));
    assert!(fresh.original().available());
    scope.request_close();
    control.cb().stopped(Err(Error::Platform));
    assert!(
        !control
            .cb()
            .sample(0, true, || panic!("old original error copied"))
    );
    main.poll();
    assert!(fresh.original().available());
    assert_eq!(fresh.original().phase(), Phase::Starting);
    assert!(!next_screen.state().enabled && !next_screen.state().active);
    drop(next);
    assert!(!selection.lock().unwrap().locked());
}

#[tokio::test(flavor = "current_thread")]
async fn original_pending_start_lifecycle_close_holds_normal_identity_until_late_ack_then_confirmed_fresh_scope_only()
 {
    let mut room = Room::new().await;
    let control = Arc::new(Control::default());
    let probe = Arc::new(Probe::default());
    let old = room.open(&control, probe.clone());
    probe.start.open();
    room.until(|_| probe.created.load(Ordering::SeqCst) == 1)
        .await;
    assert_eq!(old.phase(), Phase::Starting);
    room.lifecycle.suspend();
    room.lifecycle.resume();
    room.until(|r| old.phase() == Phase::Closing && r.state.borrow().lifecycle.reopen_required)
        .await;
    room.until(|_| probe.drops.load(Ordering::SeqCst) == 1)
        .await;
    assert!(!control.stop_pending());
    assert_eq!(control.drops.load(Ordering::SeqCst), 0);
    assert!(room.gate.load(Ordering::SeqCst) && room.sdk_gate.load(Ordering::SeqCst));
    assert!(room.selection.lock().unwrap().locked());
    room.held();
    assert!(
        !control
            .cb()
            .sample(0, false, || panic!("interrupted pending start copied"))
    );
    control.start_ack();
    room.until(|_| control.stop_pending()).await;
    control.stop_ack();
    room.until(|r| {
        old.ended()
            && !r.state.borrow().busy
            && !r.state.borrow().session_open
            && !r.state.borrow().connected
    })
    .await;
    assert_eq!(old.phase(), Phase::Ended(Err(Error::Interrupted)));
    probe.joined(0);
    room.free();
    assert!(!room.selection.lock().unwrap().locked());
    for generation in [None, Some(0), Some(2)] {
        room.state.borrow_and_update();
        let command = Command::Resume {
            key: room.key.clone(),
        };
        room.commands
            .send(match generation {
                None => command,
                Some(generation) => Command::ConfirmLifecycle {
                    generation,
                    command: Box::new(command),
                },
            })
            .await
            .unwrap();
        tokio::time::timeout(WAIT, room.state.changed())
            .await
            .unwrap()
            .unwrap();
        assert!(room.state.borrow().error.contains("Systemunterbrechung"));
        assert_eq!(room.count.load(Ordering::SeqCst), 1);
        room.free();
    }
    room.commands
        .send(Command::ConfirmLifecycle {
            generation: 1,
            command: Box::new(Command::Resume {
                key: room.key.clone(),
            }),
        })
        .await
        .unwrap();
    room.until(|r| {
        r.state.borrow().connected && !r.state.borrow().busy && r.count.load(Ordering::SeqCst) == 2
    })
    .await;
    assert_eq!(room.state.borrow().active.as_ref().unwrap().key, room.key);
    assert_eq!(room.state.borrow().participant_id, Some(room.participant));
    room.held();
    let fresh = room.lease().original();
    assert!(!fresh.is(&old));
    assert_eq!(fresh.phase(), Phase::Starting);
    assert!(fresh.available());
    assert!(room.main.original.is_none() && room.main.original_opening.is_none());
    let (_, origin, screen) = room.observed.borrow().clone().unwrap();
    assert_eq!(fresh.origin(), origin);
    assert!(!screen.state().enabled && !screen.state().active);
    old.request_close();
    control.cb().stopped(Err(Error::Platform));
    assert!(
        !control
            .cb()
            .sample(0, true, || panic!("old original callback rearmed"))
    );
    room.main.poll();
    assert!(fresh.available());
    assert_eq!(control.opens.load(Ordering::SeqCst), 1);
    let next = Arc::new(Control::default());
    next.auto_start.store(true, Ordering::SeqCst);
    let next_probe = Arc::new(Probe::default());
    let current = room.open(&next, next_probe.clone());
    assert!(current.is(&fresh));
    assert!(next.frame());
    next_probe.start.open();
    room.until(|_| next_probe.frames.load(Ordering::SeqCst) == 1)
        .await;
    room.finish(&next, &current, &next_probe, 1).await;
}

#[derive(Clone)]
struct Clock(Rc<Cell<Duration>>);
struct Software(Clock);
impl slint::platform::Platform for Software {
    fn create_window_adapter(
        &self,
    ) -> std::result::Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        Ok(
            slint::platform::software_renderer::MinimalSoftwareWindow::new(
                slint::platform::software_renderer::RepaintBufferType::NewBuffer,
            ),
        )
    }
    fn duration_since_start(&self) -> Duration {
        self.0.0.get()
    }
}
struct NoPicker;
impl crate::ios_documents::Presenter for NoPicker {
    fn present(
        &self,
        _: &slint::Window,
        _: &std::path::Path,
        _: crate::ios_documents::Completion,
    ) -> std::result::Result<(), ()> {
        panic!("no picker opens");
    }
    fn cancel(&self) {
        panic!("no picker active");
    }
}
#[test]
fn original_app_close_reentered_inside_sdk_start_closes_before_attachment_and_never_touches_late_video()
 {
    std::thread::spawn(|| {
        let clock = Clock(Rc::new(Cell::new(Duration::ZERO)));
        slint::platform::set_platform(Box::new(Software(clock.clone()))).unwrap();
        let app = crate::StudioWindow::new().unwrap();
        let selection: Selection = Default::default();
        let lifecycle = Lifecycle::default();
        let screen = bind_with::<super::lifecycle_fixture::FakeCapture>(
            &app,
            selection.clone(),
            lifecycle.clone(),
        )
        .unwrap();
        assert!(!screen.timer.running());
        let (_, mut consent) = source_choices::freeze(selection.clone()).unwrap();
        consent.bind_screen(Screen::default());
        consent.bind_ios_screen_scope(Instant::now());
        let scope = selection
            .lock()
            .unwrap()
            .ios_screen_room()
            .unwrap()
            .original();
        let (commands, _) = tokio::sync::mpsc::channel(8);
        let picker = crate::bind(&app, commands);
        let documents = crate::ios_documents::bind_with(&app, picker, lifecycle, Rc::new(NoPicker));
        let session = Rc::new(RefCell::new(
            crate::session_close::SessionClose::without_session(),
        ));
        let close = crate::ios_close::bind_with_screen(&app, session, documents, screen.clone());
        let control = Arc::new(Control::default());
        let probe = Arc::new(Probe::default());
        probe.hold_drop.store(true, Ordering::SeqCst);
        let gate = Arc::new(AtomicBool::new(false));
        let sdk = Arc::new(AtomicBool::new(false));
        let closing = close.clone();
        let selected = selection.clone();
        let current = scope.clone();
        screen
            .start_original_with(PLAN, |scope, _| {
                control.open(
                    scope,
                    probe.clone(),
                    sdk.clone(),
                    gate.clone(),
                    Some(Box::new(move || {
                        assert!(selected.try_lock().is_ok());
                        closing.request_close();
                        assert_eq!(current.phase(), Phase::Closing);
                        assert!(!current.ended());
                    })),
                    Arc::new(|| {}),
                )
            })
            .unwrap();
        assert!(app.get_application_closing());
        assert_eq!(control.touched_after_hook.load(Ordering::SeqCst), 0);
        assert!(app.get_error().is_empty());
        probe.start.open();
        screen.poll();
        assert!(control.stop_pending());
        control.stop_ack();
        let deadline = Instant::now() + WAIT;
        let held = Cell::new(false);
        close
            .finish_with(|| {
                assert!(Instant::now() < deadline, "new original app close timeout");
                if probe.drop_gate.entered.load(Ordering::SeqCst) {
                    assert!(!scope.ended());
                    assert!(gate.load(Ordering::SeqCst));
                    assert_eq!(control.drops.load(Ordering::SeqCst), 1);
                    held.set(true);
                    probe.drop_gate.open();
                }
                clock.0.set(clock.0.get() + Duration::from_millis(25));
                slint::platform::update_timers_and_animations();
            })
            .unwrap();
        assert!(held.get());
        assert_eq!(scope.phase(), Phase::Ended(Ok(())));
        probe.joined(0);
        assert!(!gate.load(Ordering::SeqCst) && !sdk.load(Ordering::SeqCst));
        assert!(!screen.timer.running());
        assert!(screen.result().is_ok());
        drop(consent);
        assert!(!selection.lock().unwrap().locked());
        assert_eq!(
            screen.start_original_with(PLAN, |_, _| panic!("closed Main reopened")),
            Err(Error::Busy)
        );
        until(|| scope.ended());
    })
    .join()
    .unwrap();
}
