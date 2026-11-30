//! Actual normal StudioWindow callbacks, Slint timer, Choice watch and SDK/room
//! threads. Software window is never shown; fake Activity/SDK edges only.
#[path = "replacement_tests.rs"]
mod replacement_tests;
#[path = "live_tests.rs"]
mod live_tests;
#[path = "live_recovery_tests.rs"]
mod live_recovery_tests;
#[path = "idle_live_tests.rs"]
mod idle_live_tests;
#[path = "live_only_tests.rs"]
mod live_only_tests;
#[path = "picker_lifecycle_tests.rs"]
mod picker_lifecycle_tests;
#[path = "consent_control_tests.rs"]
mod consent_control_tests;
use super::super::{
    android_screen_frame::{authority::Lease, owner::ui_fixture::Probe},
    media_recorder, source_choices,
};
use super::*;
use slint::platform::{
    Platform as SlintPlatform, WindowAdapter,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};
#[derive(Clone)]
struct Clock(Rc<Cell<Duration>>);
impl Clock {
    fn step(&self) {
        self.0.set(self.0.get() + Duration::from_millis(50));
        slint::platform::update_timers_and_animations();
        std::thread::sleep(Duration::from_millis(2));
    }
    fn until(&self, mut f: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !f() {
            assert!(Instant::now() < end, "Android normal UI deadline");
            self.step();
        }
    }
}
struct Software(Clock);
impl SlintPlatform for Software {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
    fn duration_since_start(&self) -> Duration {
        self.0.0.get()
    }
}
fn ui_test(test: impl FnOnce(Clock) + Send + 'static) {
    std::thread::spawn(move || {
        let clock = Clock(Rc::new(Cell::new(Duration::ZERO)));
        slint::platform::set_platform(Box::new(Software(clock.clone()))).unwrap();
        test(clock);
    })
    .join()
    .unwrap();
}
#[derive(Clone)]
struct Activity {
    probe: Probe,
    phase: Rc<Cell<i32>>,
    requests: Rc<Cell<usize>>,
    cancels: Rc<Cell<usize>>,
    token: Rc<Cell<i64>>,
    claims: Rc<Cell<usize>>,
    refuse_next: Rc<Cell<bool>>,
    shutdown_on_request: Rc<RefCell<Option<tokio::sync::watch::Sender<bool>>>>,
}
impl Activity {
    fn new() -> Self {
        Self {
            probe: Default::default(),
            phase: Rc::new(Cell::new(0)),
            requests: Rc::new(Cell::new(0)),
            cancels: Rc::new(Cell::new(0)),
            token: Rc::new(Cell::new(0)),
            claims: Rc::new(Cell::new(0)),
            refuse_next: Rc::new(Cell::new(false)),
            shutdown_on_request: Rc::new(RefCell::new(None)),
        }
    }
}
impl Platform for Activity {
    fn available(&self) -> bool {
        true
    }
    fn request(&self) -> Result<i64, capture::Error> {
        assert_eq!(self.phase.get(), 0);
        if self.refuse_next.replace(false) { return Err(capture::Error::Native); }
        self.requests.set(self.requests.get() + 1);
        self.token.set(self.token.get() + 1);
        self.phase.set(1);
        if let Some(shutdown) = self.shutdown_on_request.borrow_mut().take() { shutdown.send_replace(true); }
        Ok(self.token.get())
    }
    fn status(&self, token: i64) -> Option<i32> {
        assert_eq!(token, self.token.get());
        Some(self.phase.get())
    }
    fn cancel(&self, token: i64) {
        assert_eq!(token, self.token.get());
        self.cancels.set(self.cancels.get() + 1); /* Java onDestroy is deliberately held by the test. */
    }
    fn claim(&self, token: i64) -> Result<Owner, Error> {
        assert_eq!(token, self.token.get());
        assert_eq!(self.phase.get(), 2);
        self.claims.set(self.claims.get() + 1);
        Ok(self.probe.owner())
    }
}
struct Fixture {
    app: StudioWindow,
    ui: Rc<ScreenUi<Activity>>,
    selection: Selection,
    activity: Activity,
    clock: Clock,
    lifecycle: Lifecycle,
}
impl Fixture {
    fn new(clock: Clock) -> Self {
        let app = StudioWindow::new().unwrap();
        let activity = Activity::new();
        let selection: Selection = Default::default();
        let lifecycle = Lifecycle::default();
        let ui = bind_with(
            &app,
            Rc::new(RefCell::new(SessionClose::without_session())),
            selection.clone(),
            lifecycle.clone(),
            activity.clone(),
        );
        Self {
            app,
            ui,
            selection,
            activity,
            clock,
            lifecycle,
        }
    }
    fn pick(&self) {
        self.app.invoke_choose_screen();
        assert_eq!(self.activity.requests.get(), 1);
        self.activity.phase.set(2);
        self.clock.until(|| {
            self.ui.poll();
            self.app.get_screen_selected()
        });
    }
    fn accept(&self) {
        self.app.set_android_screen_sdr_accepted(true);
        self.app.set_android_screen_timing_accepted(true);
        self.app.invoke_authorize_screen();
        self.clock.until(|| {
            self.ui.poll();
            self.app.get_screen_recording_selected()
        });
    }
    fn lease(&self) -> Lease {
        self.ui.lease.borrow().clone().unwrap()
    }
    fn close(&self) {
        self.ui.retire("fixture close");
        self.activity.probe.hold_pause(false);
        self.activity.probe.hold_close(false);
        self.activity.phase.set(0);
        self.clock.until(|| {
            self.ui.poll();
            self.ui.native_empty() && self.ui.request.get() == 0
        });
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.activity.probe.hold_pause(false);
        self.activity.probe.hold_close(false);
        self.activity.phase.set(0);
    }
}

#[test]
fn preview_does_not_authorize_original_and_each_contract_needs_explicit_confirmation() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        assert_eq!(f.activity.requests.get(), 0);
        assert_eq!(f.selection.lock().unwrap().len(), 0);
        f.pick();
        f.app.invoke_start_screen_preview();
        f.clock.until(|| f.activity.probe.count("start") == 1);
        f.app.invoke_authorize_screen();
        assert!(f.ui.lease.borrow().is_none());
        f.app.set_android_screen_sdr_accepted(true);
        f.app.invoke_authorize_screen();
        assert!(f.ui.lease.borrow().is_none());
        f.app.set_android_screen_timing_accepted(true);
        f.activity.probe.hold_pause(true);
        f.app.invoke_authorize_screen();
        f.clock.until(|| f.activity.probe.count("pause") == 1);
        assert!(f.app.get_screen_handover_pending());
        assert_eq!(f.selection.lock().unwrap().len(), 0);
        f.activity.probe.hold_pause(false);
        f.clock.until(|| {
            f.ui.poll();
            f.app.get_screen_recording_selected()
        });
        assert_eq!(f.selection.lock().unwrap().len(), 1);
        assert_eq!(f.activity.probe.count("qualified"), 0);
        assert!(!f.app.get_screen_running());
        f.close();
        assert!(!f.app.get_android_screen_sdr_accepted());
        assert!(!f.app.get_android_screen_timing_accepted());
    });
}
#[test]
fn room_uses_only_exact_origin_and_grant_then_waits_for_service_after_native_join() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        f.pick();
        f.accept();
        let lease = f.lease();
        let (specs, scope) = source_choices::freeze(f.selection.clone()).unwrap();
        assert!(specs.is_empty());
        let origin = Instant::now();
        scope.bind_android_scope(origin);
        assert_eq!(lease.origin(), Some(origin));
        f.clock.until(|| {
            f.ui.poll();
            !f.selection.lock().unwrap().specs().is_empty()
        });
        let sources = f.selection.lock().unwrap().specs();
        let media_recorder::Spec::AndroidScreen { source, .. } = &sources[0] else {
            panic!("normal Android source")
        };
        assert_eq!(source.origin(), origin);
        assert_eq!(source.revision(), lease.revision());
        assert_eq!(f.activity.probe.count("qualified"), 0);
        let closing = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(scope.close_android_sources());
            scope
        });
        f.clock.until(|| {
            f.ui.poll();
            source.completion().is_some()
        });
        assert!(!lease.released());
        assert!(!closing.is_finished());
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 1);
        f.activity.phase.set(0);
        f.clock.until(|| {
            f.ui.poll();
            closing.is_finished()
        });
        drop(closing.join().unwrap());
        f.ui.poll();
        assert!(lease.released());
        assert_eq!(f.selection.lock().unwrap().len(), 0);
        assert!(source.completion().unwrap().actual_producer_thread_joined);
        f.close();
    });
}
#[test]
fn close_during_room_rendezvous_keeps_main_active_until_sdk_and_service_both_acknowledge() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        f.pick();
        f.accept();
        let lease = f.lease();
        let (_, scope) = source_choices::freeze(f.selection.clone()).unwrap();
        scope.bind_android_scope(Instant::now());
        f.activity.probe.hold_close(true);
        f.ui.poll();
        f.ui.request_close();
        f.clock.until(|| f.activity.probe.count("drop") == 1);
        f.activity.phase.set(0);
        for _ in 0..5 {
            f.ui.poll();
            f.clock.step();
        }
        assert!(!lease.released());
        assert_ne!(f.ui.request.get(), 0);
        assert!(f.app.get_screen_handover_pending());
        f.activity.probe.hold_close(false);
        f.clock.until(|| {
            f.ui.poll();
            lease.released()
        });
        drop(scope);
        f.ui.poll();
        f.close();
    });
}
#[test]
fn interruption_retires_one_take_permission_and_cannot_rearm_on_resume() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        f.pick();
        f.accept();
        let lease = f.lease();
        f.lifecycle.suspend();
        f.ui.poll();
        assert!(lease.closing());
        f.lifecycle.resume();
        f.activity.phase.set(0);
        f.clock.until(|| {
            f.ui.poll();
            lease.released()
        });
        f.app.invoke_authorize_screen();
        assert!(!f.app.get_screen_recording_selected());
        assert_eq!(f.activity.probe.count("qualified"), 0);
        assert_eq!(f.activity.claims.get(), 1);
        f.close();
    });
}
#[test]
fn exceptional_event_loop_exit_delegates_java_authority_without_claiming_release() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        f.pick();
        f.accept();
        let lease = f.lease();
        let (_, scope) = source_choices::freeze(f.selection.clone()).unwrap();
        scope.bind_android_scope(Instant::now());
        f.clock.until(|| {
            f.ui.poll();
            !f.selection.lock().unwrap().specs().is_empty()
        });
        let closing = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(scope.close_android_sources());
            scope
        });
        f.ui.finish_session().unwrap();
        let scope = closing.join().unwrap();
        assert!(lease.settled());
        assert!(!lease.released());
        drop(scope);
        assert!(f.selection.lock().unwrap().clear().is_ok());
    });
}
#[test]
fn cancelled_initial_source_wait_still_retires_the_unpublished_grant_and_service() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        f.pick();
        f.accept();
        let lease = f.lease();
        let (specs, scope) = source_choices::freeze(f.selection.clone()).unwrap();
        scope.bind_android_scope(Instant::now());
        let (_commands, inputs) = tokio::sync::mpsc::channel(4);
        let (shutdown, stopped) = tokio::sync::watch::channel(false);
        let (updates, _) = tokio::sync::watch::channel(Default::default());
        let waiting = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async {
                let mut io = localtake_native_core::recording::Io {
                    commands: inputs,
                    shutdown: stopped,
                    updates,
                };
                assert!(
                    scope
                        .initial_android_sources(specs, &mut io)
                        .await
                        .is_none()
                );
                scope.close_android_sources().await;
            });
            scope
        });
        f.activity.probe.hold_close(true);
        shutdown.send_replace(true);
        let end = Instant::now() + Duration::from_secs(5);
        while !lease.closing() {
            assert!(Instant::now() < end);
            std::thread::yield_now();
        }
        f.clock.until(|| {
            f.ui.poll();
            f.activity.probe.count("drop") == 1
        });
        assert!(f.ui.construction.borrow().is_none());
        assert_eq!(f.activity.probe.count("qualified"), 0);
        assert!(!waiting.is_finished());
        f.activity.probe.hold_close(false);
        f.clock.until(|| {
            f.ui.poll();
            f.ui.native_empty()
        });
        assert!(!waiting.is_finished());
        f.activity.phase.set(0);
        f.clock.until(|| {
            f.ui.poll();
            waiting.is_finished()
        });
        drop(waiting.join().unwrap());
        f.ui.poll();
        assert!(lease.released());
        f.close();
    });
}
#[test]
fn new_pick_after_full_retirement_needs_fresh_contracts_and_revision() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        f.pick();
        f.accept();
        let first = f.lease();
        f.close();
        assert!(first.released());
        assert!(f.ui.lease.borrow().is_none());
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 2);
        f.activity.phase.set(2);
        f.clock.until(|| {
            f.ui.poll();
            f.app.get_screen_recording_ready()
        });
        f.app.invoke_authorize_screen();
        assert!(f.ui.lease.borrow().is_none());
        assert!(!f.app.get_android_screen_sdr_accepted());
        assert!(!f.app.get_android_screen_timing_accepted());
        f.accept();
        let second = f.lease();
        assert!(!first.is(&second));
        assert_eq!(second.revision(), first.revision() + 1);
        assert!(source_choices::freeze(f.selection.clone()).is_some());
        assert!(source_choices::freeze(f.selection.clone()).is_none());
        f.close();
    });
}
