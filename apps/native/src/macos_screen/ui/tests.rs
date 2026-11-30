//! Child of the existing headless Slint timer tests. No StudioWindow is created.
#[path = "../retirement/joins/ui_tests.rs"]
mod joins;
#[path = "../retirement/ui_tests.rs"]
mod retirement;
use super::*;
use crate::macos_screen::ui::{Adapter, Phase};
use crate::session_close::SessionClose;

fn adapter(pump: Pump<FakePlatform>, screen: Screen) -> Rc<Adapter<FakePlatform>> {
    Adapter::new(
        pump,
        screen,
        request(),
        Rc::new(RefCell::new(SessionClose::without_session())),
        || true,
    )
}
fn live_ui(ui: &Rc<Adapter<FakePlatform>>, p: &FakePlatform, clock: &Clock) {
    ui.choose().unwrap();
    clock.step(Duration::ZERO);
    p.complete(0, Ok(()));
    clock.until(|| ui.model().capture_running);
    assert!(p.probe(0).emit([0, 0, 255, 255], Color::Srgb));
    clock.until(|| ui.model().encoded_output);
}
#[test]
fn idle_model_preserves_explicit_profile_without_starting_anything() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let ui = adapter(pump.clone(), screen);
        let m = ui.model();
        assert_eq!(m.phase, Phase::Idle);
        assert!(m.profile.settings == settings());
        assert_eq!(m.profile.kind, macos_screen::Kind::Window);
        assert!(
            !m.recording_ready && !m.preview_running && !m.capture_running && !m.encoded_output
        );
        assert_eq!(p.picks(), 0);
        assert!(slint::platform::duration_until_next_timer_update().is_none());
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn profile_validation_uses_existing_request_contract_and_rejects_active_change() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let ui = adapter(pump.clone(), screen);
        assert!(
            ui.configure(Request {
                settings: Settings {
                    width: 18,
                    ..settings()
                },
                ..request()
            })
            .is_err()
        );
        assert!(ui.model().profile.settings == settings());
        let configured = Request {
            kind: macos_screen::Kind::Display,
            settings: Settings {
                bitrate: 750_000,
                ..settings()
            },
            ..request()
        };
        ui.configure(configured).unwrap();
        ui.choose().unwrap();
        clock.step(Duration::ZERO);
        assert_eq!(p.0.borrow().kinds[0], macos_screen::Kind::Display);
        assert!(matches!(ui.configure(request()), Err(Error::Busy)));
        assert_eq!(ui.model().profile.settings.bitrate, 750_000);
        ui.cancel().unwrap();
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn commands_and_model_separate_picker_capture_and_encoded_output() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let ui = adapter(pump.clone(), screen);
        let commands = ui.commands();
        (commands.choose)().unwrap();
        assert_eq!(ui.model().phase, Phase::Queued);
        assert_eq!(p.picks(), 0);
        clock.step(Duration::ZERO);
        assert_eq!(ui.model().phase, Phase::Picking);
        p.complete(0, Ok(()));
        clock.until(|| ui.model().capture_running);
        assert_eq!(ui.model().phase, Phase::Capture);
        assert!(!ui.model().encoded_output);
        assert!(p.probe(0).emit([0, 0, 255, 255], Color::Srgb));
        clock.until(|| ui.model().phase == Phase::Encoded);
        let model = ui.model();
        assert!(!model.recording_ready && !model.preview_running);
        assert!(model.status.contains("Empfang nicht bestätigt"));
        (commands.cancel)().unwrap();
        clock.until(|| ui.model().phase == Phase::Ended);
        assert!(!ui.model().selected);
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn no_ui_command_implicitly_changes_core_live_consent() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        screen.set_enabled(false);
        let ui = adapter(pump.clone(), screen.clone());
        assert!(!ui.model().enabled && !ui.model().can_choose);
        assert!(matches!(ui.choose(), Err(Error::State)));
        assert_eq!(p.picks(), 0);
        assert!(!screen.state().enabled);
        screen.set_enabled(true);
        ui.core_changed();
        assert!(ui.model().enabled && ui.model().allowed && ui.model().can_choose);
        ui.choose().unwrap();
        ui.cancel().unwrap();
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn source_and_encoder_errors_survive_the_ui_projection() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let ui = adapter(pump.clone(), screen);
        live_ui(&ui, &p, clock);
        p.factory(0).fail_finish();
        p.probe(0).shared.fail(Error::Platform);
        clock.until(|| ui.model().phase == Phase::Ended);
        let error = ui.model().error;
        assert!(error.contains("Quelle:"));
        assert!(error.contains("Encoder:"));
        assert!(!ui.model().recording_ready);
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn retained_is_reported_as_unfinished_even_with_other_barriers_complete() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let ui = adapter(pump.clone(), screen);
        live_ui(&ui, &p, clock);
        p.probe(0).stop_error.store(true, Ordering::Release);
        ui.request_close().unwrap();
        clock.until(|| ui.model().phase == Phase::Retained);
        let close = ui.close_status().unwrap();
        assert!(
            close.requested
                && close.external_retired
                && close.room.worker_joined
                && close.room.selections_retired
        );
        assert!(!close.screen_drained && !close.ready);
        assert!(ui.model().closing);
        drop(ui);
        drop(pump);
    });
}
#[test]
fn weak_commands_do_not_keep_adapter_or_capture_owner_alive() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let observer = pump.observe();
        let weak = pump.owner_for_test();
        let ui = adapter(pump, screen);
        let commands = ui.commands();
        live_ui(&ui, &p, clock);
        drop(ui);
        assert!(matches!((commands.choose)(), Err(Error::State)));
        assert!(matches!((commands.cancel)(), Err(Error::State)));
        assert!(matches!((commands.close)(), Err(Error::State)));
        clock.until(|| observer.snapshot().ended);
        assert!(!weak());
        assert_eq!(p.picks(), 1);
    });
}
#[test]
fn removing_obsolete_subscription_preserves_current_listener() {
    headless(|clock| {
        let (pump, _, _) = setup_pump();
        let first = Rc::new(Cell::new(0));
        let second = Rc::new(Cell::new(0));
        let a = first.clone();
        let b = second.clone();
        let old = pump.subscribe(move |_| a.set(a.get() + 1));
        let current = pump.subscribe(move |_| b.set(b.get() + 1));
        drop(old);
        let id = pump.request(request()).unwrap();
        assert_eq!(first.get(), 0);
        assert_eq!(second.get(), 1);
        pump.cancel(id).unwrap();
        clock.step(Duration::ZERO);
        assert!(second.get() >= 3);
        drop(current);
        end(pump, clock);
    });
}
#[test]
fn listener_reentrant_request_keeps_the_new_wake_after_idle_tick() {
    headless(|clock| {
        let (pump, p, _) = setup_pump();
        let holder = Rc::new(RefCell::new(Some(pump.clone())));
        let weak = Rc::downgrade(&holder);
        let once = Rc::new(Cell::new(false));
        let gate = once.clone();
        let subscription = pump.subscribe(move |state| {
            if state.view.owner.is_none()
                && state.ticks > 0
                && !state.closing
                && !gate.replace(true)
            {
                weak.upgrade()
                    .unwrap()
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .request(request())
                    .unwrap();
            }
        });
        let id = pump.request(request()).unwrap();
        pump.cancel(id).unwrap();
        clock.step(Duration::ZERO);
        assert!(once.get());
        assert!(slint::platform::duration_until_next_timer_update().is_some());
        clock.step(Duration::ZERO);
        assert_eq!(p.picks(), 1);
        drop(subscription);
        holder.borrow_mut().take();
        end(pump, clock);
    });
}
#[test]
fn room_join_and_external_retirement_are_required_after_screen_drain() {
    headless(|clock| {
        let (pump, _, screen) = setup_pump();
        let (stop, _stopped) = tokio::sync::oneshot::channel();
        let session = Rc::new(RefCell::new(SessionClose::new(stop, || Ok(()))));
        let clear = Rc::new(Cell::new(false));
        let fact = clear.clone();
        let ui = Adapter::new(
            pump.clone(),
            screen,
            request(),
            session.clone(),
            move || fact.get(),
        );
        ui.request_close().unwrap();
        clock.until(|| pump.observe().snapshot().ended);
        assert!(!ui.close_status().unwrap().ready);
        let (tx, rx) = std::sync::mpsc::channel();
        session.borrow_mut().attach(thread::spawn(move || {
            rx.recv().unwrap();
            Ok(())
        }));
        assert!(!session.borrow_mut().poll());
        assert!(!ui.close_status().unwrap().ready);
        tx.send(()).unwrap();
        clock.until(|| session.borrow_mut().poll());
        assert!(!ui.close_status().unwrap().ready);
        clear.set(true);
        let close = ui.close_status().unwrap();
        assert!(
            close.screen_drained
                && close.room.worker_joined
                && close.room.selections_retired
                && close.ready
        );
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn pending_selection_retirement_does_not_let_room_completion_end_screen() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let ui = adapter(pump.clone(), screen);
        live_ui(&ui, &p, clock);
        let probe = p.probe(0);
        probe.hold_retire.store(true, Ordering::Release);
        ui.request_close().unwrap();
        clock.until(|| {
            pump.observe()
                .snapshot()
                .view
                .owner
                .as_ref()
                .is_some_and(|o| o.session.as_ref().unwrap().source_worker_joined)
        });
        assert!(!ui.close_status().unwrap().ready);
        probe.retire();
        clock.until(|| ui.close_status().unwrap().ready);
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn no_close_permission_before_explicit_close_request() {
    headless(|clock| {
        let (pump, _, screen) = setup_pump();
        let ui = adapter(pump.clone(), screen);
        let close = ui.close_status().unwrap();
        assert!(!close.requested && !close.ready);
        ui.request_close().unwrap();
        assert!(!ui.close_status().unwrap().ready);
        clock.until(|| ui.close_status().unwrap().ready);
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn room_borrow_contention_returns_busy_without_implicit_shutdown() {
    headless(|clock| {
        let (pump, _, screen) = setup_pump();
        let session = Rc::new(RefCell::new(SessionClose::without_session()));
        let ui = Adapter::new(pump.clone(), screen, request(), session.clone(), || true);
        let borrow = session.borrow_mut();
        assert!(matches!(ui.request_close(), Err(Error::Busy)));
        assert!(matches!(ui.close_status(), Err(Error::Busy)));
        assert!(!pump.observe().snapshot().closing);
        drop(borrow);
        ui.request_close().unwrap();
        clock.until(|| ui.close_status().unwrap().ready);
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn blocked_codec_drop_does_not_get_labeled_ended_or_recording_ready() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let ui = adapter(pump.clone(), screen);
        live_ui(&ui, &p, clock);
        let block = p.factory(0).block_drop();
        ui.request_close().unwrap();
        clock.until(|| block.entered());
        let model = ui.model();
        assert_eq!(model.phase, Phase::Closing);
        assert!(!model.recording_ready && !model.preview_running);
        assert!(!ui.close_status().unwrap().ready);
        block.open();
        clock.until(|| ui.close_status().unwrap().ready);
        assert_eq!(ui.model().phase, Phase::Ended);
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn shutdown_from_listener_is_safe_after_controller_borrows_are_released() {
    headless(|clock| {
        let (pump, p, _) = setup_pump();
        let holder = Rc::new(RefCell::new(Some(pump.clone())));
        let weak = Rc::downgrade(&holder);
        let done = Rc::new(Cell::new(false));
        let gate = done.clone();
        let subscription = pump.subscribe(move |state| {
            if state.view.owner.is_some() && !gate.replace(true) {
                weak.upgrade()
                    .unwrap()
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .shutdown();
            }
        });
        pump.request(request()).unwrap();
        clock.until(|| pump.observe().snapshot().ended);
        assert_eq!(p.picks(), 0);
        drop(subscription);
        holder.borrow_mut().take();
        end(pump, clock);
    });
}
#[test]
fn callback_projection_requires_no_studio_window_and_does_not_start_on_bind_setup() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let ui = adapter(pump.clone(), screen);
        let _commands = ui.commands();
        ui.core_changed();
        assert_eq!(p.picks(), 0);
        assert!(!ui.model().recording_ready);
        assert!(!ui.model().preview_running);
        assert!(slint::platform::duration_until_next_timer_update().is_none());
        drop(ui);
        end(pump, clock);
    });
}
