//! Real Slint1.18.1 timers on a synthetic clock/platform, with no windows.
//! Parent controller fixtures still use real Source/codec workers and joins.
#[path = "../ui/tests.rs"]
mod ui;
use super::*;
use crate::macos_screen::pump::{Observer, Pump};
use std::{cell::Cell, sync::mpsc};

#[derive(Clone)]
pub(super) struct Clock {
    now: Rc<Cell<Duration>>,
    windows: Rc<Cell<usize>>,
}
impl Clock {
    pub(super) fn step(&self, by: Duration) {
        self.now.set(self.now.get() + by);
        slint::platform::update_timers_and_animations();
    }
    #[track_caller]
    pub(super) fn until(&self, mut condition: impl FnMut() -> bool) {
        let caller = std::panic::Location::caller();
        let end = Instant::now() + Duration::from_secs(5);
        while !condition() {
            assert!(
                Instant::now() < end,
                "headless Slint service deadline at {caller}; synthetic elapsed={:?}",
                self.now.get()
            );
            self.step(Duration::from_millis(50));
            thread::sleep(Duration::from_millis(2));
        }
    }
}
struct Headless(Clock);
impl slint::platform::Platform for Headless {
    fn create_window_adapter(
        &self,
    ) -> std::result::Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        self.0.windows.set(self.0.windows.get() + 1);
        Err(slint::PlatformError::Unsupported)
    }
    fn duration_since_start(&self) -> Duration {
        self.0.now.get()
    }
}
pub(super) fn headless(test: impl FnOnce(&Clock) + Send + 'static) {
    // Isolate synthetic Main lifetimes while Cargo runs other tests in parallel.
    // Core/SDK/source/codec workers inside each case retain their concurrency.
    static MAIN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _main = MAIN.lock().unwrap_or_else(|poison| poison.into_inner());
    let name = thread::current()
        .name()
        .unwrap_or("synthetic Main")
        .to_owned();
    thread::Builder::new()
        .name(name)
        .spawn(move || {
            let clock = Clock {
                now: Rc::new(Cell::new(Duration::ZERO)),
                windows: Rc::new(Cell::new(0)),
            };
            slint::platform::set_platform(Box::new(Headless(clock.clone()))).unwrap();
            test(&clock);
            assert_eq!(clock.windows.get(), 0);
        })
        .unwrap()
        .join()
        .unwrap();
}
pub(super) fn setup_pump() -> (Pump<FakePlatform>, FakePlatform, Screen) {
    let (c, p, screen) = setup_controller();
    (Pump::new(c), p, screen)
}
fn started(pump: &Pump<FakePlatform>, platform: &FakePlatform, clock: &Clock) -> Id {
    let id = pump.request(request()).unwrap();
    assert_eq!(platform.picks(), 0);
    clock.step(Duration::ZERO);
    assert_eq!(platform.picks(), 1);
    platform.complete(0, Ok(()));
    let observer = pump.observe();
    clock.until(|| {
        observer
            .snapshot()
            .view
            .owner
            .as_ref()
            .and_then(|o| o.session.as_ref())
            .is_some_and(|s| s.source == Progress::Running)
    });
    id
}
fn live_pump(pump: &Pump<FakePlatform>, platform: &FakePlatform, clock: &Clock) -> Id {
    let id = started(pump, platform, clock);
    assert!(platform.probe(0).emit([0, 0, 255, 255], Color::Srgb));
    let observer = pump.observe();
    clock.until(|| {
        observer
            .snapshot()
            .view
            .owner
            .as_ref()
            .is_some_and(|o| o.stage == Stage::Session(Progress::Running))
    });
    id
}
pub(super) fn end(pump: Pump<FakePlatform>, clock: &Clock) -> Observer {
    let observer = pump.shutdown();
    drop(pump);
    clock.until(|| observer.snapshot().ended);
    assert!(observer.snapshot().dropped);
    observer
}

#[test]
fn construction_and_idle_have_no_timer_or_implicit_picker() {
    headless(|clock| {
        let (pump, p, _) = setup_pump();
        let observer = pump.observe();
        assert!(slint::platform::duration_until_next_timer_update().is_none());
        clock.step(Duration::from_secs(10));
        assert_eq!(observer.snapshot().ticks, 0);
        assert_eq!(p.picks(), 0);
        assert!(!observer.snapshot().servicing);
        let weak = pump.owner_for_test();
        drop(pump);
        assert!(weak());
        clock.until(|| observer.snapshot().ended);
        assert!(!weak());
        assert!(slint::platform::duration_until_next_timer_update().is_none());
    });
}
#[test]
fn request_is_deferred_to_real_slint_timer_and_idle_timer_stops_after_cancel() {
    headless(|clock| {
        let (pump, p, _) = setup_pump();
        let id = pump.request(request()).unwrap();
        let observer = pump.observe();
        assert_eq!(p.picks(), 0);
        assert_eq!(observer.snapshot().view.owner.unwrap().stage, Stage::Queued);
        clock.step(Duration::ZERO);
        assert_eq!(p.picks(), 1);
        assert_eq!(
            observer.snapshot().view.owner.unwrap().stage,
            Stage::Picking
        );
        assert_eq!(
            slint::platform::duration_until_next_timer_update(),
            Some(Duration::from_millis(50))
        );
        assert!(pump.cancel(id).unwrap());
        clock.until(|| observer.snapshot().view.owner.is_none());
        let ticks = observer.snapshot().ticks;
        clock.step(Duration::from_secs(10));
        assert_eq!(observer.snapshot().ticks, ticks);
        assert!(slint::platform::duration_until_next_timer_update().is_none());
        end(pump, clock);
    });
}
#[test]
fn timer_services_selection_capture_codec_and_actual_combined_stop() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let id = live_pump(&pump, &p, clock);
        let handle = pump.handle(id).unwrap().unwrap();
        let observer = pump.observe();
        assert!(screen.state().active);
        assert!(
            observer
                .snapshot()
                .view
                .owner
                .unwrap()
                .session
                .unwrap()
                .stats
                .packets
                >= 1
        );
        pump.cancel(id).unwrap();
        clock.until(|| observer.snapshot().view.owner.is_none());
        ok(&handle.progress());
        assert!(!screen.state().active);
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
        end(pump, clock);
    });
}
#[test]
fn last_front_drop_keeps_main_service_until_selection_release_and_codec_join() {
    headless(|clock| {
        let (pump, p, _) = setup_pump();
        let id = live_pump(&pump, &p, clock);
        let observer = pump.observe();
        let weak = pump.owner_for_test();
        let handle = pump.handle(id).unwrap().unwrap();
        let probe = p.probe(0);
        probe.hold_retire.store(true, Ordering::Release);
        let block = p.factory(0).block_drop();
        drop(pump);
        clock.until(|| block.entered());
        clock.until(|| {
            observer
                .snapshot()
                .view
                .owner
                .as_ref()
                .unwrap()
                .session
                .as_ref()
                .unwrap()
                .source_worker_joined
        });
        assert!(weak());
        assert!(!observer.snapshot().ended);
        assert_eq!(
            observer.snapshot().view.owner.unwrap().stage,
            Stage::Session(Progress::Closing)
        );
        probe.retire();
        clock.until(|| {
            matches!(
                observer
                    .snapshot()
                    .view
                    .owner
                    .as_ref()
                    .unwrap()
                    .session
                    .as_ref()
                    .unwrap()
                    .source,
                Progress::Ended(_)
            )
        });
        assert!(!observer.snapshot().ended);
        block.open();
        clock.until(|| observer.snapshot().ended);
        assert!(!weak());
        ok(&handle.progress());
        assert!(slint::platform::duration_until_next_timer_update().is_none());
    });
}
#[test]
fn frontend_clone_and_observer_do_not_create_owner_reference_cycle() {
    headless(|clock| {
        fn send_sync<T: Send + Sync>() {}
        send_sync::<Observer>();
        let (pump, p, _) = setup_pump();
        let clone = pump.clone();
        let observer = pump.observe();
        let weak = pump.owner_for_test();
        pump.request(request()).unwrap();
        drop(pump);
        clock.step(Duration::ZERO);
        assert_eq!(p.picks(), 1);
        assert!(!observer.snapshot().closing);
        drop(clone);
        clock.until(|| observer.snapshot().ended);
        assert!(!weak());
        assert!(observer.snapshot().dropped);
        let other = observer.clone();
        assert!(other.snapshot().ended);
    });
}
#[test]
fn shutdown_discards_queued_replacement_and_rejects_future_requests() {
    headless(|clock| {
        let (pump, p, _) = setup_pump();
        live_pump(&pump, &p, clock);
        let b = pump.request(request()).unwrap();
        let observer = pump.shutdown();
        assert!(observer.snapshot().closing);
        assert!(matches!(pump.request(request()), Err(Error::State)));
        assert!(matches!(pump.cancel(b), Err(Error::State)));
        clock.until(|| observer.snapshot().ended);
        assert_eq!(p.picks(), 1);
        assert!(observer.snapshot().view.owner.is_none());
        drop(pump);
        assert!(observer.snapshot().dropped);
    });
}
#[test]
fn reentrant_borrow_returns_busy_and_shutdown_signal_closes_admission() {
    headless(|clock| {
        let (pump, p, _) = setup_pump();
        let id = pump.request(request()).unwrap();
        let observer = pump.observe();
        pump.borrowed_for_test(|| {
            assert!(matches!(pump.request(request()), Err(Error::Busy)));
            assert!(matches!(pump.cancel(id), Err(Error::Busy)));
            pump.shutdown();
            clock.step(Duration::ZERO);
            assert_eq!(p.picks(), 0);
            assert!(!observer.snapshot().ended);
        });
        clock.until(|| observer.snapshot().ended);
        assert_eq!(p.picks(), 0);
        drop(pump);
    });
}
#[test]
fn closing_service_uses_quarter_second_timer_and_never_busy_spins() {
    headless(|clock| {
        let (pump, p, _) = setup_pump();
        started(&pump, &p, clock);
        let probe = p.probe(0);
        probe.hold_stop.store(true, Ordering::Release);
        let observer = pump.shutdown();
        clock.step(Duration::ZERO);
        assert_eq!(
            slint::platform::duration_until_next_timer_update(),
            Some(Duration::from_millis(250))
        );
        let ticks = observer.snapshot().ticks;
        clock.step(Duration::from_millis(200));
        assert_eq!(observer.snapshot().ticks, ticks);
        clock.step(Duration::from_millis(50));
        assert_eq!(observer.snapshot().ticks, ticks + 1);
        probe.shared.lock().stopped(Ok(()));
        probe.hold_stop.store(false, Ordering::Release);
        clock.until(|| observer.snapshot().ended);
        drop(pump);
    });
}
#[test]
fn async_encoder_error_stops_capture_then_disarms_without_auto_restart() {
    headless(|clock| {
        let (pump, p, _) = setup_pump();
        live_pump(&pump, &p, clock);
        let observer = pump.observe();
        p.factory(0).fail_encode();
        clock.until(|| observer.snapshot().view.owner.is_none());
        assert!(matches!(
            observer.snapshot().view.last.unwrap().stage,
            Stage::Ended(Err(Error::Codec(_)))
        ));
        assert_eq!(p.picks(), 1);
        assert!(!observer.snapshot().servicing);
        assert!(slint::platform::duration_until_next_timer_update().is_none());
        end(pump, clock);
    });
}
#[test]
fn consent_change_stops_pending_picker_and_does_not_restart_timer_from_idle() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        pump.request(request()).unwrap();
        clock.step(Duration::ZERO);
        screen.set_enabled(false);
        screen.set_enabled(true);
        let observer = pump.observe();
        clock.until(|| observer.snapshot().view.owner.is_none());
        assert_eq!(p.picks(), 1);
        assert!(p.0.borrow().probes.is_empty());
        let ticks = observer.snapshot().ticks;
        clock.step(Duration::from_secs(1));
        assert_eq!(observer.snapshot().ticks, ticks);
        end(pump, clock);
    });
}
#[test]
fn already_queued_controller_is_serviced_after_transfer_into_pump() {
    headless(|clock| {
        let (mut controller, p, _) = setup_controller();
        let id = controller.request(request()).unwrap();
        let pump = Pump::new(controller);
        assert_eq!(p.picks(), 0);
        clock.step(Duration::ZERO);
        assert_eq!(p.picks(), 1);
        pump.cancel(id).unwrap();
        end(pump, clock);
    });
}
#[test]
fn unserved_context_teardown_preserves_incomplete_shutdown_in_observer() {
    let (tx, rx) = mpsc::channel();
    headless(move |clock| {
        let (pump, p, _) = setup_pump();
        live_pump(&pump, &p, clock);
        p.probe(0).stop_error.store(true, Ordering::Release);
        let observer = pump.shutdown();
        drop(pump);
        clock.until(|| {
            observer
                .snapshot()
                .view
                .owner
                .as_ref()
                .is_some_and(|o| o.stage == Stage::Session(Progress::Retained(Error::Platform)))
        });
        assert!(!observer.snapshot().ended);
        tx.send(observer).unwrap();
        // Thread-local Slint teardown drops the queued strong callback. No
        // running SDK/real display exists; the mock retained result stays open.
    });
    let observer = rx.recv().unwrap();
    let state = observer.snapshot();
    assert!(state.dropped);
    assert!(!state.ended);
    assert!(!state.servicing);
}
#[test]
fn shutdown_signal_during_picker_take_prevents_preparation_and_sdk_start() {
    headless(|clock| {
        struct ClosingPlatform {
            inner: FakePlatform,
            signal: Rc<RefCell<Option<crate::macos_screen::controller::Shutdown>>>,
        }
        impl Platform for ClosingPlatform {
            type Pending = Pick;
            type Selection = Chosen;
            type Capture = Captured;
            fn retirement(&self) -> macos_screen::Retirement {
                self.inner.retirement()
            }
            fn present(&mut self, kind: macos_screen::Kind) -> Result<Pick> {
                self.inner.present(kind)
            }
            fn take(&mut self, pending: &mut Pick) -> Result<Option<Chosen>> {
                let result = self.inner.take(pending);
                self.signal.borrow().as_ref().unwrap().close();
                result
            }
            fn close(&mut self, pending: &mut Pick) {
                self.inner.close(pending);
            }
            fn kind(&self, selection: &Chosen) -> macos_screen::Kind {
                self.inner.kind(selection)
            }
            fn prepare(
                &mut self,
                selection: Chosen,
                screen: Screen,
                request: Request,
            ) -> Result<Session<Captured>> {
                self.inner.prepare(selection, screen, request)
            }
        }
        let p = FakePlatform::new();
        let signal = Rc::new(RefCell::new(None));
        let mut controller = Controller::new(
            ClosingPlatform {
                inner: p.clone(),
                signal: signal.clone(),
            },
            screen(),
        );
        *signal.borrow_mut() = Some(controller.shutdown_signal());
        let id = controller.request(request()).unwrap();
        controller.progress();
        p.complete(0, Ok(()));
        controller.progress(); // take itself closes admission reentrantly
        assert!(matches!(controller.request(request()), Err(Error::State)));
        assert!(!controller.progress().owner.is_some());
        assert!(p.0.borrow().probes.is_empty());
        assert_eq!(controller.view().last.unwrap().id, id);
        let pump = Pump::new(controller);
        let observer = pump.shutdown();
        drop(pump);
        clock.until(|| observer.snapshot().ended);
    });
}
