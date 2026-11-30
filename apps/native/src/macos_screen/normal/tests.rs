//! Normal StudioWindow callbacks, real Slint timers and the existing fake picker.
//! A software window is constructed but never shown; no OS dialog or sensor runs.
#[path = "preview_tests.rs"]
mod preview_tests;
#[path = "standalone_preview_tests.rs"]
mod standalone_preview_tests;
#[path = "uhd_tests.rs"]
mod uhd_tests;
use super::*;
use crate::macos_screen::pump::Pump;
use crate::{StudioWindow, macos_screen::normal, source_choices};
use slint::platform::{
    Platform as SlintPlatform, WindowAdapter,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};
use std::cell::Cell;
#[derive(Clone)]
struct UiClock(Rc<Cell<Duration>>);
impl UiClock {
    fn step(&self) {
        self.0.set(self.0.get() + Duration::from_millis(50));
        slint::platform::update_timers_and_animations();
        thread::sleep(Duration::from_millis(2));
    }
    #[track_caller]
    fn until(&self, mut f: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !f() {
            assert!(Instant::now() < end, "normal screen UI deadline");
            self.step();
        }
    }
}
struct Software(UiClock);
impl SlintPlatform for Software {
    fn create_window_adapter(
        &self,
    ) -> std::result::Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
    fn duration_since_start(&self) -> Duration {
        self.0.0.get()
    }
}
fn headless_ui(test: impl FnOnce(UiClock) + Send + 'static) {
    thread::spawn(move || {
        let clock = UiClock(Rc::new(Cell::new(Duration::ZERO)));
        slint::platform::set_platform(Box::new(Software(clock.clone()))).unwrap();
        test(clock);
    })
    .join()
    .unwrap();
}
struct Fixture {
    app: StudioWindow,
    ui: Rc<normal::Ui<FakePlatform>>,
    selection: source_choices::Selection,
    platform: FakePlatform,
    screen: Screen,
    lifecycle: localtake_native_core::Lifecycle,
    scope: Option<source_choices::Consent>,
    updates: tokio::sync::watch::Receiver<()>,
    factories: Rc<Cell<usize>>,
    observers: Rc<RefCell<Vec<crate::macos_screen::pump::Observer>>>,
    session: Rc<RefCell<crate::session_close::SessionClose>>,
    clock: UiClock,
}
impl Fixture {
    fn new(clock: UiClock) -> Self {
        let app = StudioWindow::new().unwrap();
        let selection: source_choices::Selection = Default::default();
        let platform = FakePlatform::new();
        let lifecycle = localtake_native_core::Lifecycle::default();
        let session = Rc::new(RefCell::new(
            crate::session_close::SessionClose::without_session(),
        ));
        let factories = Rc::new(Cell::new(0));
        let count = factories.clone();
        let observers = Rc::new(RefCell::new(Vec::new()));
        let observing = observers.clone();
        let p = platform.clone();
        let (ui, updates) = normal::bind_with(
            &app,
            session.clone(),
            selection.clone(),
            lifecycle.clone(),
            platform.retirement(),
            move |origin, screen| {
                count.set(count.get() + 1);
                let (pump, lease) = Pump::for_room(Controller::new(p.clone(), screen), origin);
                observing.borrow_mut().push(pump.observe());
                (pump, lease)
            },
        );
        Self {
            app,
            ui,
            selection,
            platform,
            screen: Screen::default(),
            lifecycle,
            scope: None,
            updates,
            factories,
            observers,
            session,
            clock,
        }
    }
    fn open(&mut self) {
        self.app.invoke_reserve_macos_screen(true);
        let (_, mut scope) = source_choices::freeze(self.selection.clone()).unwrap();
        self.screen = Screen::default();
        scope.bind_screen(self.screen.clone());
        scope.bind_macos_scope(Instant::now());
        self.scope = Some(scope);
        self.app.invoke_refresh_macos_screen();
        assert!(self.app.get_macos_screen_room_ready());
    }
    fn pick_original(&self) {
        self.app.invoke_choose_macos_screen(true, true);
        self.clock.until(|| self.platform.picks() > 0);
        self.platform.complete(self.platform.picks() - 1, Ok(()));
        self.clock.until(|| {
            !self.app.get_macos_screen_picking() && !self.app.get_screen_handover_pending()
        });
    }
    fn channel(&self) -> crate::macos_screen::room::Channel {
        self.selection
            .lock()
            .unwrap()
            .macos_screen_channel()
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.scope.take();
        self.ui.request_close();
        if !thread::panicking() {
            self.clock.until(|| self.ui.closed_for_test());
            self.ui.finish_with(|| self.clock.step()).unwrap();
        }
    }
}
#[test]
fn source_models_keep_identity_during_unchanged_picker_service_ticks() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.open();
        h.app.invoke_choose_macos_screen(true, true);
        h.clock.until(|| h.platform.picks() > 0);
        let camera = h.app.get_source_is_camera();
        let labels = h.app.get_selected_sources();
        let ticks = h.observers.borrow()[0].snapshot().ticks;
        for _ in 0..20 {
            h.clock.step();
        }
        assert!(h.observers.borrow()[0].snapshot().ticks > ticks);
        assert!(
            camera == h.app.get_source_is_camera(),
            "unchanged source types replaced their UI model"
        );
        assert!(
            labels == h.app.get_selected_sources(),
            "unchanged source labels replaced their UI model"
        );
        h.platform.complete(0, Ok(()));
        h.clock.until(|| h.channel().ready());
        let selected = h.app.get_selected_sources();
        for _ in 0..20 {
            h.clock.step();
        }
        assert!(
            selected == h.app.get_selected_sources(),
            "ready original kept replacing its source rows"
        );
    });
}
#[test]
fn source_models_update_when_the_reserved_source_changes() {
    use slint::Model;
    headless_ui(|clock| {
        let h = Fixture::new(clock);
        let empty = h.app.get_selected_sources();
        assert_eq!(empty.row_count(), 0);
        h.app.invoke_reserve_macos_screen(true);
        let reserved = h.app.get_selected_sources();
        assert_eq!(reserved.row_count(), 1);
        assert!(reserved != empty);
        assert_eq!(h.app.get_source_is_camera().row_data(0), Some(false));
        h.app.invoke_reserve_macos_screen(false);
        assert_eq!(h.app.get_selected_sources().row_count(), 0);
        assert_eq!(h.app.get_source_is_camera().row_count(), 0);
        assert!(reserved != h.app.get_selected_sources());
    });
}
#[test]
fn reserve_and_room_watch_are_inert_without_idle_timer() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        assert!(h.app.get_macos_screen_controls());
        assert_eq!(h.factories.get(), 0);
        assert_eq!(h.platform.picks(), 0);
        h.app.invoke_reserve_macos_screen(true);
        assert!(h.updates.has_changed().unwrap());
        h.updates.borrow_and_update();
        assert_eq!(h.app.get_source_count(), 1);
        assert_eq!(h.factories.get(), 0);
        assert!(!h.app.get_macos_screen_room_ready());
        h.app.invoke_choose_macos_screen(true, false);
        assert_eq!(h.platform.picks(), 0);
        assert!(!h.app.get_macos_screen_error().is_empty());
        h.open();
        assert!(h.updates.has_changed().unwrap());
        assert_eq!(h.factories.get(), 1);
        assert_eq!(h.platform.picks(), 0);
        assert!(!h.screen.state().enabled);
        // StudioWindow's widgets may schedule their own animation/cursor
        // timers. Observe this actual capture service, not the global UI list.
        let observer = h.observers.borrow()[0].clone();
        assert!(!observer.snapshot().servicing);
        for _ in 0..5 {
            h.clock.step();
        }
        let idle = observer.snapshot();
        assert_eq!(idle.ticks, 0);
        assert!(!idle.servicing);
        assert_eq!(h.platform.picks(), 0);
    });
}
#[test]
fn original_callback_preserves_typed_channel_and_retires_old_copies() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.open();
        h.pick_original();
        let first = h.channel();
        assert!(first.ready());
        assert!(!h.screen.state().enabled);
        assert!(
            h.selection
                .lock()
                .unwrap()
                .specs()
                .iter()
                .any(|s| matches!(s, crate::media_recorder::Spec::MacScreen { .. }))
        );
        h.app.invoke_choose_macos_screen(true, false);
        assert!(h.app.get_macos_screen_error().contains("Vorherige"));
        assert_eq!(h.platform.picks(), 1);
        h.app.invoke_cancel_macos_screen();
        h.clock.until(|| first.closed());
        assert!(!first.ready());
        h.app.invoke_choose_macos_screen(true, false);
        h.clock.until(|| h.platform.picks() == 2);
        let second = h.channel();
        assert_ne!(first.revision(), second.revision());
        assert!(second.ready());
        assert!(!first.ready());
        h.app.invoke_cancel_macos_screen();
        h.clock.until(|| second.closed());
    });
}
#[test]
fn live_grant_is_room_local_and_pause_keeps_original_consent() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.open();
        h.app.invoke_choose_macos_screen(false, false);
        assert!(
            h.app
                .get_macos_screen_error()
                .contains("Liveversand zuerst")
        );
        assert_eq!(h.platform.picks(), 0);
        h.app.invoke_grant_macos_screen_live(true);
        assert!(h.screen.state().enabled);
        assert_eq!(h.platform.picks(), 0);
        h.pick_original();
        let channel = h.channel();
        h.app.invoke_grant_macos_screen_live(false);
        assert!(!h.screen.state().enabled);
        assert!(channel.ready());
        assert!(!channel.closed());
        h.app.invoke_cancel_macos_screen();
        h.clock.until(|| channel.closed());
    });
}
#[test]
fn busy_state_does_not_replace_or_present_even_at_2160p() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.open();
        h.app.set_quality_index(2);
        h.app.set_busy(true);
        h.app.invoke_choose_macos_screen(true, false);
        assert_eq!(h.app.get_quality_index(), 2);
        assert_eq!(h.platform.picks(), 0);
        assert!(h.selection.lock().unwrap().macos_screen_channel().is_none());
        h.app.set_busy(false);
        h.app.set_macos_screen_take_active(true);
        h.app.invoke_choose_macos_screen(true, false);
        assert_eq!(h.platform.picks(), 0);
        h.app.set_macos_screen_take_active(false);
        h.app.set_quality_index(0);
        h.pick_original();
        let old = h.channel();
        assert!(old.ready());
        assert_eq!(h.platform.picks(), 1);
    });
}
#[test]
fn interruption_cannot_rebind_same_scope_or_restore_previous_grant() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.open();
        h.app.invoke_grant_macos_screen_live(true);
        assert!(h.screen.state().enabled);
        h.lifecycle.suspend();
        h.lifecycle.resume();
        h.app.invoke_refresh_macos_screen();
        h.clock.until(|| !h.app.get_macos_screen_room_ready());
        h.clock.step();
        h.app.invoke_refresh_macos_screen();
        assert_eq!(h.factories.get(), 1);
        h.app.invoke_choose_macos_screen(true, false);
        assert_eq!(h.platform.picks(), 0);
        assert!(!h.app.get_macos_screen_room_ready());
    });
}
#[test]
fn new_room_waits_old_picker_retirement_and_needs_new_live_grant() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.open();
        h.app.invoke_grant_macos_screen_live(true);
        h.app.invoke_choose_macos_screen(false, false);
        h.clock.until(|| h.platform.picks() == 1);
        h.scope.take();
        h.app.invoke_refresh_macos_screen();
        assert!(!h.app.get_macos_screen_room_ready());
        // A fresh Scope can arrive before the old Main service has released its picker.
        let (_, mut scope) = source_choices::freeze(h.selection.clone()).unwrap();
        h.screen = Screen::default();
        scope.bind_screen(h.screen.clone());
        scope.bind_macos_scope(Instant::now());
        h.scope = Some(scope);
        h.app.invoke_refresh_macos_screen();
        assert_eq!(h.factories.get(), 1);
        h.clock.until(|| h.factories.get() == 2);
        assert!(h.app.get_macos_screen_room_ready());
        assert!(!h.screen.state().enabled);
        assert!(!h.app.get_macos_screen_live());
        assert_eq!(h.platform.picks(), 1);
    });
}
#[test]
fn app_close_waits_actual_worker_join_and_selection_retirement() {
    headless_ui(|clock| {
        let app = StudioWindow::new().unwrap();
        let selection: source_choices::Selection = Default::default();
        let platform = FakePlatform::new();
        let proof = platform.retirement();
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let retire = selection.clone();
        let session = Rc::new(RefCell::new(crate::session_close::SessionClose::new(
            stop,
            move || retire.lock().unwrap().clear(),
        )));
        let (release, wait) = std::sync::mpsc::channel();
        session.borrow_mut().attach(thread::spawn(move || {
            let _ = stopped.blocking_recv();
            wait.recv().unwrap();
            Ok(())
        }));
        let p = platform.clone();
        let (ui, _) = normal::bind_with(
            &app,
            session.clone(),
            selection,
            Default::default(),
            proof.clone(),
            move |origin, screen| Pump::for_room(Controller::new(p.clone(), screen), origin),
        );
        ui.request_close();
        assert!(app.get_application_closing());
        clock.step();
        assert!(!ui.closed_for_test());
        assert!(!session.borrow().evidence().worker_joined);
        release.send(()).unwrap();
        clock.until(|| ui.closed_for_test());
        assert!(proof.retired() && proof.workers_joined());
        let e = session.borrow().evidence();
        assert!(e.attached && e.worker_joined && e.selections_retired);
        ui.finish_with(|| clock.step()).unwrap();
    });
}
#[test]
fn finished_constructor_worker_still_needs_actual_join_before_app_close() {
    headless_ui(|clock| {
        let h = Fixture::new(clock);
        let proof = h.platform.retirement();
        let worker = crate::macos_screen::retirement::joins::Thread::spawn(
            thread::Builder::new(),
            Some(&proof),
            || Ok(()),
        )
        .unwrap();
        h.clock.until(|| worker.is_finished());
        h.ui.request_close();
        h.clock.step();
        assert!(proof.retired());
        assert!(!proof.workers_joined());
        assert!(!h.ui.closed_for_test());
        worker.join().unwrap().unwrap();
        h.clock.until(|| h.ui.closed_for_test());
    });
}
