//! Same real Core Scope/lease fixture; the one existing Main Pump owns every
//! live/original transition. All SDK/images remain synthetic, no new poller.
use super::*;
use crate::macos_screen::{
    controller::{Controller, Id},
    pump::Pump,
    room::Lease,
    session::Handle,
};
use std::cell::Cell;

type Main = Pump<FakePlatform>;
fn setup(room: &Room, live: bool) -> (Main, FakePlatform, Lease) {
    let (origin, screen) = room.choices.lock().unwrap().macos_screen_scope().unwrap();
    let p = FakePlatform::new();
    let (main, lease) = Pump::for_room(Controller::new(p.clone(), screen), origin);
    let mut choices = room.choices.lock().unwrap();
    choices.bind_macos_room(&lease).unwrap();
    choices.choose_macos_screen_live(live).unwrap();
    (main, p, lease)
}
fn accepted(room: &Room, channel: &Channel) {
    let mut choices = room.choices.lock().unwrap();
    choices
        .select_macos_screen(channel.clone(), profile)
        .unwrap();
    choices.macos_screen_codec(Factory::new(settings()));
}
fn live(main: &Main, p: &FakePlatform, clock: &pump::Clock, plans: &Plans) -> (Id, Handle) {
    let id = main.request(plans.request()).unwrap();
    clock.step(Duration::ZERO);
    let index = p.picks() - 1;
    p.complete(index, Ok(()));
    clock.until(|| {
        main.handle(id)
            .unwrap()
            .is_some_and(|h| h.progress().source == Progress::Running)
    });
    let handle = main.handle(id).unwrap().unwrap();
    clock.until(|| p.probe(index).emit([10, 20, 30, 255], Color::Srgb));
    clock.until(|| handle.progress().progress() == Progress::Running);
    (id, handle)
}
pub(super) fn until_without_main(mut condition: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < end, "native async fixture deadline");
        thread::sleep(Duration::from_millis(2));
    }
}
fn bound(channel: &Channel) {
    until_without_main(|| channel.bound_for_test());
}
pub(super) struct HeldSdk {
    probe: Arc<Probe>,
    opened: Cell<bool>,
}
impl HeldSdk {
    pub(super) fn new(probe: Arc<Probe>) -> Self {
        probe.hold_retire.store(true, Ordering::Release);
        Self {
            probe,
            opened: Cell::new(false),
        }
    }
    pub(super) fn open(&self) {
        if !self.opened.replace(true) {
            self.probe.hold_retire.store(false, Ordering::Release);
            self.probe.retire();
        }
    }
}
impl Drop for HeldSdk {
    fn drop(&mut self) {
        self.open();
    }
}
fn finish(room: Room, main: Main, lease: Lease, clock: &pump::Clock) {
    room.disconnect();
    clock.until(|| !room.leased());
    assert!(lease.closed());
    room.finish(clock);
    pump::end(main, clock);
}
fn original(
    room: &Room,
    main: &Main,
    p: &FakePlatform,
    clock: &pump::Clock,
    plans: &Plans,
) -> (Id, Channel) {
    let (id, channel) = main
        .request_original(plans.request(), OriginalConsent::granted(7, true).unwrap())
        .unwrap();
    accepted(room, &channel);
    clock.step(Duration::ZERO);
    let index = p.picks() - 1;
    p.complete(index, Ok(()));
    room.prepare(&plans.plan);
    room.phase(Phase::Prepared, clock);
    (id, channel)
}

#[test]
fn idle_room_native_lease_closes_without_main_ticks_and_blocks_late_requests() {
    pump::headless(|clock| {
        let plans = Plans::new();
        let room = Room::new(&plans.plan);
        let (main, p, lease) = setup(&room, false);
        assert!(!lease.closed());
        room.disconnect();
        until_without_main(|| !room.leased());
        assert!(lease.closed());
        assert!(!main.observe().snapshot().ended);
        assert_eq!(main.observe().snapshot().ticks, 0);
        assert!(main.request(plans.request()).is_err());
        assert!(
            main.request_original(plans.request(), OriginalConsent::granted(7, true).unwrap())
                .is_err()
        );
        assert_eq!(p.picks(), 0);
        assert!(!room.path(&plans.plan).exists());
        room.finish(clock);
        pump::end(main, clock);
    });
}
#[test]
fn live_only_scope_disconnect_holds_identity_through_actual_sdk_and_source_join() {
    pump::headless(|clock| {
        let plans = Plans::new();
        let room = Room::new(&plans.plan);
        let (main, p, lease) = setup(&room, true);
        let (_, handle) = live(&main, &p, clock, &plans);
        let gate = HeldSdk::new(p.probe(0));
        room.disconnect();
        clock.until(|| p.probe(0).stops.load(Ordering::Acquire) > 0);
        assert!(room.leased());
        assert!(!lease.closed());
        assert!(!room.path(&plans.plan).exists());
        assert!(main.request(plans.request()).is_err());
        gate.open();
        clock.until(|| !room.leased());
        assert!(lease.closed());
        assert!(handle.progress().source_worker_joined);
        assert!(matches!(handle.progress().progress(), Progress::Ended(_)));
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
        room.finish(clock);
        pump::end(main, clock);
    });
}
#[test]
fn one_scope_live_original_live_original_cycle_uses_fresh_picks_and_keeps_first_completion() {
    pump::headless(|clock| {
        let mut plans = Plans::new();
        let room = Room::new(&plans.plan);
        let (main, p, lease) = setup(&room, true);
        let (from, old) = live(&main, &p, clock, &plans);
        let (id, channel) = main
            .handoff_original(
                from,
                plans.request(),
                OriginalConsent::granted(7, true).unwrap(),
            )
            .unwrap();
        accepted(&room, &channel);
        room.prepare(&plans.plan);
        bound(&channel);
        assert_eq!(p.picks(), 1);
        assert!(!channel.closed());
        clock.until(|| p.picks() == 2);
        assert!(old.progress().source_worker_joined);
        assert!(matches!(old.progress().progress(), Progress::Ended(_)));
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
        p.complete(1, Ok(()));
        room.phase(Phase::Prepared, clock);
        let first = plans.plan.clone();
        let stop = start(&room, &mut plans, &p, 1, clock);
        room.stop_after_capture(stop, &plans.clock);
        room.phase(Phase::Finished, clock);
        assert_eq!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        clock.until(|| channel.closed());
        assert_eq!(channel.predecessor(), Some(Ok(())));
        let before = fs::read(room.path(&first)).unwrap();
        let live_id = main.resume_live(id, plans.request()).unwrap();
        clock.step(Duration::ZERO);
        clock.until(|| p.picks() == 3);
        p.complete(2, Ok(()));
        clock.until(|| {
            main.handle(live_id)
                .unwrap()
                .is_some_and(|h| h.progress().source == Progress::Running)
        });
        clock.until(|| p.probe(2).emit([40, 20, 30, 255], Color::Srgb));
        let old = main.handle(live_id).unwrap().unwrap();
        next(&mut plans);
        let (_, fresh) = main
            .handoff_original(
                live_id,
                plans.request(),
                OriginalConsent::granted(8, true).unwrap(),
            )
            .unwrap();
        accepted(&room, &fresh);
        room.prepare(&plans.plan);
        clock.until(|| p.picks() == 4);
        assert!(old.progress().source_worker_joined);
        assert_eq!(p.probe(2).disposed.load(Ordering::Acquire), 1);
        p.complete(3, Ok(()));
        room.phase(Phase::Prepared, clock);
        let stop = start(&room, &mut plans, &p, 3, clock);
        room.stop_after_capture(stop, &plans.clock);
        room.phase(Phase::Finished, clock);
        assert_eq!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        assert_eq!(fs::read(room.path(&first)).unwrap(), before);
        assert_eq!(room.completion(&plans.plan).sources.len(), 1);
        assert!(room.leased());
        finish(room, main, lease, clock);
    });
}
#[test]
fn cancelled_original_handoff_waits_for_old_live_destructor_before_channel_or_identity_release() {
    pump::headless(|clock| {
        let plans = Plans::new();
        let room = Room::new(&plans.plan);
        let (main, p, lease) = setup(&room, true);
        let (from, old) = live(&main, &p, clock, &plans);
        let block = p.factory(0).block_drop();
        let (id, channel) = main
            .handoff_original(
                from,
                plans.request(),
                OriginalConsent::granted(7, true).unwrap(),
            )
            .unwrap();
        accepted(&room, &channel);
        room.prepare(&plans.plan);
        bound(&channel);
        assert!(main.cancel(id).unwrap());
        room.disconnect();
        clock.until(|| block.entered());
        clock.until(|| old.progress().source_worker_joined);
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
        assert_eq!(p.picks(), 1);
        assert!(!channel.closed());
        assert!(!lease.closed());
        assert!(room.leased());
        block.open();
        clock.until(|| !room.leased());
        assert!(channel.closed());
        assert!(lease.closed());
        assert_ne!(
            room.completion(&plans.plan).sources[0].state,
            SourceState::Saved
        );
        room.finish(clock);
        pump::end(main, clock);
    });
}
#[test]
fn return_live_rejects_running_original_then_waits_for_saved_original_live_destructor() {
    pump::headless(|clock| {
        let mut plans = Plans::new();
        let room = Room::new(&plans.plan);
        let (main, p, lease) = setup(&room, true);
        let live_codec = Factory::new(settings());
        let block = live_codec.block_drop();
        let (id, channel) = main
            .request_original(plans.request(), OriginalConsent::granted(7, true).unwrap())
            .unwrap();
        accepted(&room, &channel);
        room.prepare(&plans.plan);
        bound(&channel);
        channel.live_factory(live_codec);
        clock.step(Duration::ZERO);
        p.complete(0, Ok(()));
        room.phase(Phase::Prepared, clock);
        let stop = start(&room, &mut plans, &p, 0, clock);
        assert!(main.resume_live(id, plans.request()).is_err());
        assert_eq!(p.probe(0).stops.load(Ordering::Acquire), 0);
        clock.until(|| channel.live_progress() == Some(Progress::Running));
        room.stop_after_capture(stop, &plans.clock);
        room.phase(Phase::Finished, clock);
        clock.until(|| block.entered());
        assert_eq!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        let before = fs::read(room.path(&plans.plan)).unwrap();
        let live_id = main.resume_live(id, plans.request()).unwrap();
        for _ in 0..5 {
            clock.step(Duration::from_millis(250));
        }
        assert_eq!(p.picks(), 1);
        assert!(!channel.closed());
        assert!(room.leased());
        block.open();
        clock.until(|| p.picks() == 2);
        assert!(channel.closed());
        p.complete(1, Ok(()));
        clock.until(|| {
            main.handle(live_id)
                .unwrap()
                .is_some_and(|h| h.progress().source == Progress::Running)
        });
        assert_eq!(fs::read(room.path(&plans.plan)).unwrap(), before);
        finish(room, main, lease, clock);
    });
}
#[test]
fn revoking_queued_return_live_never_opens_another_picker_or_changes_saved_original() {
    pump::headless(|clock| {
        let mut plans = Plans::new();
        let room = Room::new(&plans.plan);
        let (main, p, lease) = setup(&room, true);
        let (id, channel) = original(&room, &main, &p, clock, &plans);
        let stop = start(&room, &mut plans, &p, 0, clock);
        room.stop_after_capture(stop, &plans.clock);
        room.phase(Phase::Finished, clock);
        clock.until(|| channel.closed());
        let before = fs::read(room.path(&plans.plan)).unwrap();
        main.resume_live(id, plans.request()).unwrap();
        room.choices
            .lock()
            .unwrap()
            .choose_macos_screen_live(false)
            .unwrap();
        clock.until(|| main.observe().snapshot().view.owner.is_none());
        assert_eq!(p.picks(), 1);
        assert_eq!(fs::read(room.path(&plans.plan)).unwrap(), before);
        assert_eq!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        finish(room, main, lease, clock);
    });
}
#[test]
fn stale_handoff_origin_profile_and_rebinding_cannot_stop_or_replace_current_live() {
    pump::headless(|clock| {
        let plans = Plans::new();
        let room = Room::new(&plans.plan);
        let (main, p, lease) = setup(&room, true);
        let (from, handle) = live(&main, &p, clock, &plans);
        let (foreign, _, _) = pump::setup_pump();
        let alien = foreign.request(plans.request()).unwrap();
        assert!(foreign.cancel(alien).unwrap());
        assert!(
            main.handoff_original(
                alien,
                plans.request(),
                OriginalConsent::granted(7, true).unwrap()
            )
            .is_err()
        );
        pump::end(foreign, clock);
        let mut wrong = plans.request();
        wrong.origin = Instant::now();
        assert!(
            main.handoff_original(from, wrong, OriginalConsent::granted(7, true).unwrap())
                .is_err()
        );
        let mut wrong = plans.request();
        wrong.plan.width += 1;
        assert!(
            main.handoff_original(from, wrong, OriginalConsent::granted(7, true).unwrap())
                .is_err()
        );
        let q = FakePlatform::new();
        let (other, other_lease) =
            Pump::for_room(Controller::new(q, room.screen.clone()), plans.plan.origin());
        assert!(
            room.choices
                .lock()
                .unwrap()
                .bind_macos_room(&other_lease)
                .is_err()
        );
        pump::end(other, clock);
        assert_eq!(p.picks(), 1);
        assert_eq!(p.probe(0).stops.load(Ordering::Acquire), 0);
        assert_eq!(handle.progress().progress(), Progress::Running);
        let (_, channel) = main
            .handoff_original(
                from,
                plans.request(),
                OriginalConsent::granted(7, true).unwrap(),
            )
            .unwrap();
        accepted(&room, &channel);
        assert!(
            main.handoff_original(
                from,
                plans.request(),
                OriginalConsent::granted(8, true).unwrap()
            )
            .is_err()
        );
        assert!(!main.cancel(from).unwrap());
        finish(room, main, lease, clock);
    });
}
#[test]
fn old_live_codec_error_remains_on_predecessor_and_room_lease_while_original_saves() {
    pump::headless(|clock| {
        let mut plans = Plans::new();
        let room = Room::new(&plans.plan);
        let (main, p, lease) = setup(&room, true);
        let (from, old) = live(&main, &p, clock, &plans);
        p.factory(0).fail_encode();
        until_without_main(|| p.probe(0).emit([40, 20, 30, 255], Color::Srgb));
        // Raw admission can precede the codec call; handoff discards queued
        // live images. Wait for the fault-driven close; Main must later enqueue
        // the actual OS join, whose error remains asserted after handoff.
        until_without_main(|| {
            matches!(
                old.progress().encoder,
                Progress::Closing | Progress::Ended(Err(_))
            )
        });
        // No Main progress between the asynchronous codec fault and explicit
        // handoff; the same old Session must report its actual final outcome.
        let (_, channel) = main
            .handoff_original(
                from,
                plans.request(),
                OriginalConsent::granted(7, true).unwrap(),
            )
            .unwrap();
        accepted(&room, &channel);
        room.prepare(&plans.plan);
        clock.until(|| p.picks() == 2);
        assert!(old.progress().source_worker_joined);
        assert!(matches!(channel.predecessor(), Some(Err(_))));
        p.complete(1, Ok(()));
        room.phase(Phase::Prepared, clock);
        let stop = start(&room, &mut plans, &p, 1, clock);
        room.stop_after_capture(stop, &plans.clock);
        room.phase(Phase::Finished, clock);
        assert_eq!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        assert!(matches!(channel.predecessor(), Some(Err(_))));
        assert!(lease.error().is_some());
        finish(room, main, lease, clock);
    });
}
#[test]
fn disconnect_during_live_original_handoff_does_not_present_original_before_old_retirement() {
    pump::headless(|clock| {
        let plans = Plans::new();
        let room = Room::new(&plans.plan);
        let (main, p, lease) = setup(&room, true);
        let (from, _) = live(&main, &p, clock, &plans);
        let gate = HeldSdk::new(p.probe(0));
        let (_, channel) = main
            .handoff_original(
                from,
                plans.request(),
                OriginalConsent::granted(7, true).unwrap(),
            )
            .unwrap();
        accepted(&room, &channel);
        room.prepare(&plans.plan);
        bound(&channel);
        room.disconnect();
        clock.until(|| p.probe(0).stops.load(Ordering::Acquire) > 0);
        assert_eq!(p.picks(), 1);
        assert!(room.leased());
        assert!(!channel.closed());
        assert!(!lease.closed());
        gate.open();
        clock.until(|| !room.leased());
        assert!(channel.closed());
        assert_eq!(p.picks(), 1);
        room.finish(clock);
        pump::end(main, clock);
    });
}
#[test]
fn reentrant_room_close_on_queued_request_prevents_picker_and_retains_main_acknowledgement() {
    pump::headless(|clock| {
        let plans = Plans::new();
        let room = Room::new(&plans.plan);
        let (main, p, lease) = setup(&room, false);
        let close = lease.clone();
        let subscription = main.subscribe(move |state| {
            if state
                .view
                .owner
                .as_ref()
                .is_some_and(|o| o.stage == Stage::Queued)
            {
                close.request_close();
            }
        });
        let (_, channel) = main
            .request_original(plans.request(), OriginalConsent::granted(7, true).unwrap())
            .unwrap();
        accepted(&room, &channel);
        assert!(!lease.closed());
        assert!(!channel.closed());
        room.disconnect();
        clock.until(|| !room.leased());
        assert_eq!(p.picks(), 0);
        assert!(lease.closed());
        assert!(channel.closed());
        drop(subscription);
        room.finish(clock);
        pump::end(main, clock);
    });
}
#[test]
fn original_permission_does_not_grant_live_and_explicit_later_live_grant_can_resume() {
    pump::headless(|clock| {
        let mut plans = Plans::new();
        let room = Room::new(&plans.plan);
        let (main, p, lease) = setup(&room, false);
        assert!(main.request(plans.request()).is_err());
        let (id, channel) = original(&room, &main, &p, clock, &plans);
        let stop = start(&room, &mut plans, &p, 0, clock);
        room.stop_after_capture(stop, &plans.clock);
        room.phase(Phase::Finished, clock);
        clock.until(|| channel.closed());
        assert!(!room.screen.state().enabled);
        assert!(main.resume_live(id, plans.request()).is_err());
        assert_eq!(p.picks(), 1);
        room.choices
            .lock()
            .unwrap()
            .choose_macos_screen_live(true)
            .unwrap();
        let id = main.resume_live(id, plans.request()).unwrap();
        clock.until(|| p.picks() == 2);
        p.complete(1, Ok(()));
        clock.until(|| {
            main.handle(id)
                .unwrap()
                .is_some_and(|h| h.progress().source == Progress::Running)
        });
        assert_eq!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        finish(room, main, lease, clock);
    });
}
