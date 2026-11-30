//! Normal choices/recorder/actor/app barrier with synthetic SDK/VT media.
//! Real common owners, core Screen queue, session identity lock and Slint UI.
use super::*;
use crate::{
    ios_close::ScreenClose,
    source_choices::{self, Consent},
    video_encoder::macos::ios_screen::fixture::{Factory, Gate},
};
use localtake_native_core::{live::Screen, recording};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
#[path = "fixture.rs"]
mod fixture;
use fixture::*;
fn until(mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < end, "new normal iOS barrier deadline");
        std::thread::sleep(Duration::from_millis(1));
    }
}
async fn async_until(mut f: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !f() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
}
struct Setup {
    service: Service<FakeCapture>,
    selection: Selection,
    consent: Option<Consent>,
    lifecycle: Lifecycle,
    screen: Screen,
    lease: Lease,
}
impl Setup {
    fn new() -> Self {
        let selection: Selection = Default::default();
        let lifecycle = Lifecycle::default();
        let service = Service::new(selection.clone(), lifecycle.clone()).unwrap();
        let (_, mut consent) = source_choices::freeze(selection.clone()).unwrap();
        let screen = Screen::default();
        consent.bind_screen(screen.clone());
        consent.bind_ios_screen_scope(Instant::now() - Duration::from_secs(2));
        let lease = selection.lock().unwrap().ios_screen_room().unwrap();
        Self {
            service,
            selection,
            consent: Some(consent),
            lifecycle,
            screen,
            lease,
        }
    }
    fn start(&mut self, control: &Arc<Control>, factory: Factory) {
        let lease = self.service.prepare(PLAN, settings()).unwrap();
        let c = control.clone();
        let result = Owner::start(
            &lease,
            PLAN,
            settings(),
            Arc::new(AtomicBool::new(false)),
            move |a, b, c1| c.open(a, b, c1),
            factory,
        );
        self.service.started(lease, result).unwrap();
    }
    fn close(&mut self, control: &Control) {
        self.service.request_close();
        self.service.poll();
        if control.stop_pending() {
            control.stop_ack();
        }
        until(|| self.service.poll());
    }
}
#[test]
fn installing_main_and_binding_a_room_are_inert_and_do_not_enable_normal_screen_ui() {
    let mut s = Setup::new();
    assert!(!s.screen.state().enabled && !s.screen.state().active);
    assert!(s.service.active.is_none());
    assert_eq!(s.lease.progress(), Phase::Starting);
    assert!(!s.selection.lock().unwrap().screen_live_available());
    assert!(
        s.selection
            .lock()
            .unwrap()
            .choose_screen_live(true)
            .is_err()
    );
    assert!(source_choices::freeze(s.selection.clone()).is_none());
    let origin = s.lease.origin();
    s.consent
        .as_mut()
        .unwrap()
        .bind_ios_screen_scope(Instant::now());
    assert_eq!(
        s.selection
            .lock()
            .unwrap()
            .ios_screen_room()
            .unwrap()
            .origin(),
        origin
    );
    s.service.request_close();
    assert!(s.service.poll());
    drop(s.consent.take());
    assert!(!s.selection.lock().unwrap().locked());
}
#[test]
fn impossible_profile_is_rejected_before_screen_enable_or_sdk_open_and_opener_error_is_terminal() {
    let mut s = Setup::new();
    for (w, h, fps) in [(18, 32, 10), (1920, 1080, 10), (16, 32, 30)] {
        let mut v = settings();
        v.width = w;
        v.height = h;
        v.rate_num = fps;
        assert!(s.service.prepare(PLAN, v).is_err());
        assert!(!s.screen.state().enabled);
    }
    let lease = s.service.prepare(PLAN, settings()).unwrap();
    assert_eq!(
        s.service.started(lease, Err(Error::Unavailable)),
        Err(Error::Unavailable)
    );
    assert!(s.lease.ended() && !s.screen.state().enabled);
    assert!(s.service.prepare(PLAN, settings()).is_err());
    drop(s.consent.take());
    assert!(!s.selection.lock().unwrap().locked());
}
#[test]
fn abandoned_consent_keeps_choices_locked_until_sdk_and_real_worker_join_then_main_retires_it() {
    let mut s = Setup::new();
    let control = Arc::new(Control::default());
    control.auto_start.store(true, Ordering::SeqCst);
    let factory = Factory::default();
    let gate = Arc::new(Gate::default());
    factory.0.lock().unwrap().block_drop = Some(gate.clone());
    s.start(&control, factory.clone());
    assert!(control.frame());
    until(|| s.lease.stats().attempted_frames > 0);
    drop(s.consent.take());
    assert!(s.selection.lock().unwrap().locked());
    assert!(source_choices::freeze(s.selection.clone()).is_none());
    s.service.poll();
    control.stop_ack();
    until(|| {
        s.service.poll();
        gate.entered()
    });
    assert_eq!(control.drops.load(Ordering::SeqCst), 1);
    assert!(!s.lease.ended());
    assert!(!s.service.poll());
    assert!(s.selection.lock().unwrap().clear().is_err());
    gate.open();
    until(|| s.service.poll());
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    assert!(s.lease.ended());
    assert!(!s.selection.lock().unwrap().locked());
    assert!(s.selection.lock().unwrap().clear().is_ok());
    let (_, mut next) = source_choices::freeze(s.selection.clone()).unwrap();
    let later = Screen::default();
    next.bind_screen(later.clone());
    next.bind_ios_screen_scope(Instant::now());
    let next_lease = s.selection.lock().unwrap().ios_screen_room().unwrap();
    assert!(!next_lease.is(&s.lease));
    s.selection
        .lock()
        .unwrap()
        .authorize_ios_screen(&next_lease)
        .unwrap();
    s.service.poll(); // old completion must not disable this fresh room
    assert!(later.state().enabled);
    drop(next);
}
#[test]
fn normal_pause_and_brief_lifecycle_change_close_once_and_never_rearm_the_old_room() {
    for interrupt in [false, true] {
        let mut s = Setup::new();
        let control = Arc::new(Control::default());
        control.auto_start.store(true, Ordering::SeqCst);
        s.start(&control, Factory::default());
        if interrupt {
            s.lifecycle.suspend();
            s.lifecycle.resume();
        } else {
            s.selection.lock().unwrap().toggle_screen_live().unwrap();
        }
        s.close(&control);
        assert_eq!(control.opens.load(Ordering::SeqCst), 1);
        assert!(s.service.prepare(PLAN, settings()).is_err());
        assert!(!s.screen.state().enabled);
        drop(s.consent.take());
        assert!(!s.selection.lock().unwrap().locked());
    }
}

#[tokio::test(flavor = "current_thread")]
async fn normal_recorder_and_actor_hold_identity_until_sdk_retirement_and_actual_encoder_destructor_return()
 {
    use localtake_native_core::{Command, Snapshot, Store};
    use localtake_server::{
        coordinator::{Config, Coordinator},
        http::router,
    };
    use tokio::{
        net::TcpListener,
        sync::{mpsc, oneshot, watch},
    };
    let root = tempfile::tempdir().unwrap();
    let base = root.path();
    let store = Arc::new(Store::open(base.join("profiles/default"), base.join("locks")).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let coordinator = Coordinator::new(Config::new("j".repeat(64), endpoint.clone())).unwrap();
    let (server_stop, stopped) = oneshot::channel();
    let server = tokio::spawn(async move {
        axum::serve(listener, router(coordinator))
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
            .unwrap();
    });
    let selection: Selection = Default::default();
    let lifecycle = Lifecycle::default();
    let mut main = Service::<FakeCapture>::new(selection.clone(), lifecycle.clone()).unwrap();
    let normal = crate::media_recorder::factory(selection.clone(), None);
    let (scope_sender, mut scopes) = watch::channel(None::<(Instant, Screen)>);
    let observed: recording::Factory = Arc::new(move |scope| {
        let pin = (scope.origin, scope.screen.clone());
        let recorder = normal(scope);
        scope_sender.send_replace(Some(pin));
        recorder
    });
    let (commands, receiver) = mpsc::channel(16);
    let (updates, state) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(localtake_native_core::run_with_lifecycle(
        store.clone(),
        receiver,
        updates,
        observed,
        None,
        lifecycle,
    ));
    commands
        .send(Command::Create {
            server: endpoint,
            name: "Synthetic iOS screen owner".into(),
            room_name: "Own loopback".into(),
        })
        .await
        .unwrap();
    async_until(|| state.borrow().connected && !state.borrow().busy && scopes.borrow().is_some())
        .await;
    let connected = state.borrow().clone();
    let key = connected.active.unwrap().key;
    let participant = connected.participant_id.unwrap();
    let room_path = base
        .join("profiles/default/rooms")
        .join(format!("{key}.json"));
    let bytes = std::fs::read(&room_path).unwrap();
    let lock = std::fs::File::options()
        .read(true)
        .write(true)
        .open(base.join("locks").join(format!("{key}-{participant}.lock")))
        .unwrap();
    assert!(matches!(
        lock.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));
    let (origin, screen) = scopes.borrow_and_update().clone().unwrap();
    let lease = selection.lock().unwrap().ios_screen_room().unwrap();
    assert_eq!(lease.origin(), origin);
    assert!(!screen.state().enabled);
    let c = Arc::new(Control::default());
    c.auto_start.store(true, Ordering::SeqCst);
    let factory = Factory::default();
    let gate = Arc::new(Gate::default());
    factory.0.lock().unwrap().block_drop = Some(gate.clone());
    let granted = main.prepare(PLAN, settings()).unwrap();
    let captured = c.clone();
    let opened = Owner::start(
        &granted,
        PLAN,
        settings(),
        Arc::new(AtomicBool::new(false)),
        move |a, b, fps| captured.open(a, b, fps),
        factory.clone(),
    );
    main.started(granted, opened).unwrap();
    assert!(c.frame());
    async_until(|| lease.stats().attempted_frames > 0).await;
    assert!(screen.state().active);
    commands.send(Command::Shutdown).await.unwrap();
    async_until(|| {
        main.poll();
        c.stop_pending()
    })
    .await;
    c.stop_ack();
    async_until(|| {
        main.poll();
        gate.entered()
    })
    .await;
    assert_eq!(c.drops.load(Ordering::SeqCst), 1);
    assert!(!main.poll() && !lease.ended() && !actor.is_finished());
    assert!(selection.lock().unwrap().locked());
    assert!(matches!(
        lock.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));
    assert_eq!(std::fs::read(&room_path).unwrap(), bytes);
    gate.open();
    async_until(|| main.poll()).await;
    tokio::time::timeout(Duration::from_secs(5), actor)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    assert!(lease.ended());
    assert!(!selection.lock().unwrap().locked());
    assert!(!screen.state().active);
    lock.try_lock().unwrap();
    lock.unlock().unwrap();
    assert_eq!(std::fs::read(&room_path).unwrap(), bytes);
    server_stop.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    assert!(!base.join("profiles/default/local").exists()); // no original store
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
        panic!("no picker opens")
    }
    fn cancel(&self) {
        panic!("no picker is active")
    }
}
#[test]
fn app_close_reentered_during_pending_open_keeps_pumping_main_until_both_owners_retire() {
    std::thread::spawn(|| {
        let clock = Clock(Rc::new(Cell::new(Duration::ZERO)));
        slint::platform::set_platform(Box::new(Software(clock.clone()))).unwrap();
        let app = crate::StudioWindow::new().unwrap();
        let selection: Selection = Default::default();
        let lifecycle = Lifecycle::default();
        let screen = bind_with::<FakeCapture>(&app, selection.clone(), lifecycle.clone()).unwrap();
        assert!(!screen.timer.running());
        let (_, mut consent) = source_choices::freeze(selection.clone()).unwrap();
        consent.bind_screen(Screen::default());
        consent.bind_ios_screen_scope(Instant::now());
        let lease = selection.lock().unwrap().ios_screen_room().unwrap();
        let (commands, _) = tokio::sync::mpsc::channel(8);
        let picker = crate::bind(&app, commands);
        let documents = crate::ios_documents::bind_with(&app, picker, lifecycle, Rc::new(NoPicker));
        let session = Rc::new(RefCell::new(
            crate::session_close::SessionClose::without_session(),
        ));
        let close = crate::ios_close::bind_with_screen(&app, session, documents, screen.clone());
        let c = Arc::new(Control::default());
        let captured = c.clone();
        let closing = close.clone();
        let window = app.as_weak();
        screen
            .start_with(PLAN, settings(), |lease, plan, settings| {
                Owner::start(
                    lease,
                    plan,
                    settings,
                    Arc::new(AtomicBool::new(false)),
                    move |a, b, fps| {
                        let opened = captured.open(a, b, fps)?;
                        closing.request_close(); // no RefCell/Choices borrow across SDK open
                        assert!(window.upgrade().unwrap().get_application_closing());
                        assert!(!lease.ended());
                        Ok(opened)
                    },
                    Factory::default(),
                )
            })
            .unwrap();
        assert!(!c.stop_pending());
        assert!(app.get_error().is_empty());
        assert!(!screen.poll_closed());
        c.start_ack();
        screen.poll();
        assert!(c.stop_pending());
        c.stop_ack();
        close
            .finish_with(|| {
                clock.0.set(clock.0.get() + Duration::from_millis(25));
                slint::platform::update_timers_and_animations();
            })
            .unwrap();
        assert!(lease.ended());
        assert_eq!(c.drops.load(Ordering::SeqCst), 1);
        assert!(!screen.timer.running());
        assert!(screen.result().is_ok());
        drop(consent);
        assert!(!selection.lock().unwrap().locked());
        assert_eq!(
            screen.start_with(PLAN, settings(), |_, _, _| panic!(
                "closed service cannot open"
            )),
            Err(Error::Busy)
        );
    })
    .join()
    .unwrap();
}
