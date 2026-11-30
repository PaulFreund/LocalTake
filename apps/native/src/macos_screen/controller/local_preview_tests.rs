use super::*;

pub(super) fn prepare(
    p: &mut FakePlatform,
    selection: Chosen,
    request: Request,
) -> Result<Source<Captured>> {
    p.main();
    let mut env = p.0.borrow_mut();
    if let Some(error) = env.prepare_error {
        return Err(error);
    }
    let probe = Probe::planned(request.origin, request.plan);
    env.probes.push(probe.clone());
    let change = env.change_on_prepare.take();
    drop(env);
    let source = Source::prepare_observed(
        move || {
            Ok(Captured {
                fake: Fake(probe, Rc::new(())),
                _selection: selection,
            })
        },
        request.plan,
        request.settings,
        request.origin,
        &AtomicUsize::new(0),
        &p.retirement(),
    )?;
    p.0.borrow_mut().preview_controls.push(source.control());
    if let Some(screen) = change {
        screen.set_enabled(false);
        screen.set_enabled(true);
    }
    Ok(source)
}
fn local() -> Request {
    Request::local_preview(
        macos_screen::Kind::Window,
        Instant::now() - Duration::from_secs(2),
    )
}
fn setup_local() -> (Controller<FakePlatform>, FakePlatform, Screen) {
    let p = FakePlatform::new();
    let screen = Screen::default();
    (Controller::new(p.clone(), screen.clone()), p, screen)
}
fn start_local(c: &mut Controller<FakePlatform>, p: &FakePlatform, r: Request) -> Id {
    let id = c.request_preview(r).unwrap();
    assert_eq!(c.progress().owner.unwrap().stage, Stage::Picking);
    p.complete(p.picks() - 1, Ok(()));
    c.progress();
    wait(|| {
        c.progress()
            .owner
            .as_ref()
            .is_some_and(|o| o.id == id && o.stage == Stage::Session(Progress::Running))
    });
    id
}
#[test]
fn local_preview_uses_only_capture_without_live_consent_encoder_or_original() {
    let (mut c, p, screen) = setup_local();
    let id = start_local(&mut c, &p, local());
    assert!(!screen.state().enabled && !screen.state().active);
    assert!(p.0.borrow().factories.is_empty());
    assert!(c.handle(id).is_none());
    assert!(c.view().owner.unwrap().session.is_none());
    let preview = c.preview(id).unwrap();
    assert!(preview.take().is_none());
    assert!(preview.set_enabled(true));
    let probe = p.probe(0);
    wait(|| probe.emit([17, 39, 111, 255], Color::Srgb));
    let mut image = None;
    wait(|| {
        image = preview.take();
        image.is_some()
    });
    let image = image.unwrap();
    assert_eq!((image.width, image.height), (320, 180));
    assert_eq!(image.rgb.len(), 320 * 180 * 3);
    assert!(image.rgb.chunks_exact(3).all(|p| p == [111, 39, 17]));
    assert_eq!(probe.starts.load(Ordering::Acquire), 1);
    let control = p.0.borrow().preview_controls[0].clone();
    assert!(c.cancel(id));
    assert!(preview.closed());
    assert!(!preview.set_enabled(true));
    finish_controller(&mut c);
    assert!(control.worker_joined());
    assert_eq!(probe.disposed.load(Ordering::Acquire), 1);
    assert!(!screen.state().active);
}
#[test]
fn local_replacement_waits_for_actual_capture_retirement_and_seals_old_port() {
    let (mut c, p, _) = setup_local();
    let r = local();
    let old = start_local(&mut c, &p, r);
    let probe = p.probe(0);
    let previous = c.preview(old).unwrap();
    previous.set_enabled(true);
    probe.hold_stop.store(true, Ordering::Release);
    let id = c
        .request_preview(Request {
            kind: macos_screen::Kind::Display,
            ..r
        })
        .unwrap();
    for _ in 0..10 {
        assert_eq!(c.progress().owner.unwrap().id, old);
    }
    assert_eq!(p.picks(), 1);
    assert_eq!(probe.disposed.load(Ordering::Acquire), 0);
    assert!(previous.closed());
    assert!(!previous.set_enabled(true));
    probe.hold_stop.store(false, Ordering::Release);
    probe.shared.lock().stopped(Ok(()));
    wait(|| {
        c.progress();
        p.picks() == 2
    });
    assert_eq!(probe.disposed.load(Ordering::Acquire), 1);
    p.complete(1, Ok(()));
    c.progress();
    wait(|| {
        c.progress()
            .owner
            .as_ref()
            .is_some_and(|o| o.id == id && o.stage == Stage::Session(Progress::Running))
    });
    assert!(!previous.same_source(&c.preview(id).unwrap()));
    assert!(p.0.borrow().factories.is_empty());
    assert!(c.cancel(id));
    finish_controller(&mut c);
}
#[test]
fn explicit_original_handoff_from_local_preview_requires_its_join_and_own_consent() {
    let (mut c, p, screen) = setup_local();
    let r = local();
    let old = start_local(&mut c, &p, r);
    let probe = p.probe(0);
    probe.hold_stop.store(true, Ordering::Release);
    let original = Request {
        origin: r.origin,
        ..request()
    };
    let consent = macos_screen::stream::original::OriginalConsent::granted(41, true).unwrap();
    let (id, channel) = c.handoff_original(old, original, consent).unwrap();
    for _ in 0..10 {
        c.progress();
    }
    assert_eq!(p.picks(), 1);
    assert_eq!(channel.predecessor(), None);
    probe.hold_stop.store(false, Ordering::Release);
    probe.shared.lock().stopped(Ok(()));
    wait(|| {
        c.progress();
        p.picks() == 2
    });
    p.complete(1, Ok(()));
    c.progress();
    assert!(channel.ready());
    assert_eq!(channel.predecessor(), Some(Ok(())));
    assert!(!screen.state().enabled);
    assert_eq!(p.0.borrow().probes.len(), 1);
    assert!(p.0.borrow().factories.is_empty());
    assert!(c.cancel(id));
    finish_controller(&mut c);
    assert!(channel.closed());
}
#[test]
fn local_preview_does_not_grant_live_and_survives_independent_live_permission_changes() {
    let (mut c, p, screen) = setup_local();
    let r = local();
    let id = start_local(&mut c, &p, r);
    assert_eq!(
        c.request(Request {
            origin: r.origin,
            ..request()
        }),
        Err(Error::State)
    );
    screen.set_enabled(true);
    c.progress();
    screen.set_enabled(false);
    c.progress();
    assert_eq!(c.view().owner.unwrap().id, id);
    assert_eq!(p.probe(0).stops.load(Ordering::Acquire), 0);
    assert_eq!(p.picks(), 1);
    assert!(p.0.borrow().factories.is_empty());
    assert!(c.cancel(id));
    finish_controller(&mut c);
}
#[test]
fn local_picker_cancel_wrong_kind_and_prepare_failure_never_create_a_codec() {
    for fault in 0..3 {
        let (mut c, p, screen) = setup_local();
        let id = c.request_preview(local()).unwrap();
        c.progress();
        if fault == 0 {
            p.complete(0, Err(Error::Cancelled));
        } else {
            if fault == 1 {
                p.0.borrow_mut().wrong_kind = true;
            } else {
                p.0.borrow_mut().prepare_error = Some(Error::Platform);
            }
            p.complete(0, Ok(()));
        }
        finish_controller(&mut c);
        assert_eq!(c.view().last.unwrap().id, id);
        assert!(p.0.borrow().probes.is_empty());
        assert!(p.0.borrow().factories.is_empty());
        assert!(!screen.state().enabled);
        assert!(c.preview(id).is_none());
    }
}
#[test]
fn local_profile_and_future_origin_are_rejected_before_any_picker_or_source() {
    let (mut c, p, _) = setup_local();
    let mut large = local();
    large.plan.width = 640;
    large.settings.width = 640;
    assert_eq!(c.request_preview(large), Err(Error::Format));
    let mut fast = local();
    fast.plan.fps = 30;
    fast.settings.rate_num = 30;
    assert_eq!(c.request_preview(fast), Err(Error::Format));
    let future = Request::local_preview(
        macos_screen::Kind::Window,
        Instant::now() + Duration::from_secs(60),
    );
    assert_eq!(c.request_preview(future), Err(Error::Time));
    assert!(c.progress().owner.is_none());
    assert_eq!(p.picks(), 0);
    assert!(p.0.borrow().probes.is_empty());
}
#[test]
fn preview_choice_retires_existing_live_encoder_and_never_publishes_its_own_frames() {
    let (mut c, p, screen) = setup_controller();
    let old = live_controller(&mut c, &p);
    assert!(screen.state().enabled && screen.state().active);
    let origin = p.probe(0).origin;
    let id = c
        .request_preview(Request::local_preview(macos_screen::Kind::Window, origin))
        .unwrap();
    wait(|| {
        c.progress();
        p.picks() == 2
    });
    assert!(!screen.state().active);
    assert!(screen.state().enabled);
    p.complete(1, Ok(()));
    c.progress();
    wait(|| {
        c.progress()
            .owner
            .as_ref()
            .is_some_and(|o| o.id == id && o.stage == Stage::Session(Progress::Running))
    });
    assert!(c.handle(old).is_none());
    assert!(c.handle(id).is_none());
    let port = c.preview(id).unwrap();
    port.set_enabled(true);
    wait(|| p.probe(1).emit([4, 7, 19, 255], Color::Srgb));
    wait(|| port.take().is_some());
    assert_eq!(p.0.borrow().factories.len(), 1);
    assert!(!screen.state().active);
    assert!(c.cancel(id));
    finish_controller(&mut c);
}
#[test]
fn local_preview_keeps_color_and_alpha_rejection_without_leaking_pixels() {
    for (pixel, color, error) in [
        ([1, 2, 3, 255], Color::Unknown, Error::Color),
        ([1, 2, 3, 254], Color::Srgb, Error::Alpha),
    ] {
        let (mut c, p, _) = setup_local();
        let id = start_local(&mut c, &p, local());
        let port = c.preview(id).unwrap();
        port.set_enabled(true);
        wait(|| p.probe(0).emit(pixel, color));
        finish_controller(&mut c);
        assert_eq!(c.view().last.unwrap().stage, Stage::Ended(Err(error)));
        assert!(port.closed());
        assert!(port.take().is_none());
        assert!(p.0.borrow().factories.is_empty());
    }
}
