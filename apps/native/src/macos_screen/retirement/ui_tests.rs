//! Existing headless Slint/Controller fixtures; no normal component or SDK.
use super::*;
fn lease(p: &FakePlatform) -> Pending<()> {
    p.0.borrow()
        .registry
        .begin(
            Availability {
                major: 14,
                framework: true,
                classes: true,
                protocol: true,
                selectors: true,
                main_thread: true,
            },
            macos_screen::Kind::Window,
            99,
            false,
        )
        .unwrap()
}
#[test]
fn owner_outside_controller_blocks_adapter_after_pump_end() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let pending = lease(&p);
        let ui = adapter(pump.clone(), screen);
        ui.request_close().unwrap();
        clock.until(|| pump.observe().snapshot().ended);
        let close = ui.close_status().unwrap();
        assert!(close.screen_drained && close.room.worker_joined && close.external_retired);
        assert!(!close.picker_retired && !close.ready);
        drop(pending);
        assert!(ui.close_status().unwrap().ready);
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn queued_filter_proof_survives_closed_request_until_delivery_body_finishes() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let pending = lease(&p);
        let delivery = pending.gate.delivery(99, false).unwrap();
        let ui = adapter(pump.clone(), screen);
        ui.request_close().unwrap();
        drop(pending);
        clock.until(|| pump.observe().snapshot().ended);
        assert!(!ui.close_status().unwrap().ready);
        delivery.run(|| assert!(!ui.close_status().unwrap().picker_retired));
        assert!(ui.close_status().unwrap().ready);
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn discarded_queued_filter_proof_stays_open_without_a_false_quit_permission() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let pending = lease(&p);
        let delivery = pending.gate.delivery(99, false).unwrap();
        let ui = adapter(pump.clone(), screen);
        ui.request_close().unwrap();
        drop(pending);
        drop(delivery);
        clock.until(|| pump.observe().snapshot().ended);
        assert!(!ui.close_status().unwrap().picker_retired);
        assert!(!ui.close_status().unwrap().ready);
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn failed_preparation_with_retained_selection_cannot_be_hidden_by_last_error() {
    headless(|clock| {
        struct Rollback {
            inner: FakePlatform,
            held: Rc<RefCell<Option<Chosen>>>,
        }
        impl Platform for Rollback {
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
                self.inner.take(pending)
            }
            fn close(&mut self, pending: &mut Pick) {
                self.inner.close(pending)
            }
            fn kind(&self, selection: &Chosen) -> macos_screen::Kind {
                self.inner.kind(selection)
            }
            fn prepare(
                &mut self,
                selection: Chosen,
                _screen: Screen,
                _request: Request,
            ) -> Result<Session<Captured>> {
                *self.held.borrow_mut() = Some(selection);
                Err(Error::Platform)
            }
        }
        let p = FakePlatform::new();
        let held = Rc::new(RefCell::new(None));
        let screen = screen();
        let pump = Pump::new(Controller::new(
            Rollback {
                inner: p.clone(),
                held: held.clone(),
            },
            screen.clone(),
        ));
        let ui = Adapter::new(
            pump.clone(),
            screen,
            request(),
            Rc::new(RefCell::new(SessionClose::without_session())),
            || true,
        );
        ui.choose().unwrap();
        clock.step(Duration::ZERO);
        p.complete(0, Ok(()));
        clock.until(|| ui.model().phase == Phase::Ended);
        assert!(held.borrow().is_some());
        assert!(p.0.borrow().probes.is_empty());
        assert!(!ui.model().error.is_empty());
        ui.request_close().unwrap();
        clock.until(|| pump.observe().snapshot().ended);
        assert!(!ui.close_status().unwrap().ready);
        held.borrow_mut().take();
        assert!(ui.close_status().unwrap().ready);
        drop(ui);
        drop(pump);
    });
}
#[test]
fn global_seal_prevents_a_second_controller_from_presenting_another_picker() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let ui = adapter(pump.clone(), screen.clone());
        ui.request_close().unwrap();
        clock.until(|| ui.close_status().unwrap().ready);
        let mut late = Controller::new(p.clone(), screen);
        late.request(request()).unwrap();
        let view = late.progress();
        assert!(view.owner.is_none());
        assert_eq!(view.last.unwrap().stage, Stage::Ended(Err(Error::State)));
        assert_eq!(p.picks(), 0);
        drop(late);
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn busy_room_borrow_does_not_seal_picker_admission() {
    headless(|clock| {
        let (pump, p, screen) = setup_pump();
        let room = Rc::new(RefCell::new(SessionClose::without_session()));
        let ui = Adapter::new(pump.clone(), screen, request(), room.clone(), || true);
        let borrow = room.borrow_mut();
        assert!(matches!(ui.request_close(), Err(Error::Busy)));
        let pending = lease(&p);
        drop(pending);
        drop(borrow);
        ui.request_close().unwrap();
        clock.until(|| ui.close_status().unwrap().ready);
        drop(ui);
        end(pump, clock);
    });
}
