//! Same main picker/SDK fixtures, real Slint service and asynchronous recorder.
#[path = "actor_tests.rs"]
mod actor_tests;
use super::*;
use crate::{
    macos_screen::{room::Channel, stream::original::OriginalConsent},
    media_recorder::macos_screen_tests::{Finished, Fixture},
};
use localtake_native_core::{
    PreparedTake, Quality, RecorderTake, SessionClock, StartedTake, StoppedTake,
    originals::SourceState,
};

pub(super) fn prepare(
    platform: &mut FakePlatform,
    selection: Chosen,
    request: Request,
    binding: &crate::macos_screen::room::Binding,
    consent: OriginalConsent,
) -> Result<Source<Captured>> {
    platform.main();
    if let Some(error) = platform.0.borrow().prepare_error {
        return Err(error);
    }
    let shared = Shared::timed_at(91, request.plan, request.origin);
    shared.lock().registered = true;
    let probe = Arc::new(Probe {
        shared,
        main: thread::current().id(),
        origin: request.origin,
        starts: AtomicUsize::new(0),
        stops: AtomicUsize::new(0),
        disposed: AtomicUsize::new(0),
        hold_start: AtomicBool::new(false),
        hold_stop: AtomicBool::new(false),
        stop_error: AtomicBool::new(false),
        hold_retire: AtomicBool::new(false),
    });
    platform.0.borrow_mut().probes.push(probe.clone());
    Source::prepare_original_observed(
        move || {
            Ok(Captured {
                fake: Fake(probe, Rc::new(())),
                _selection: selection,
            })
        },
        request.plan,
        request.settings,
        binding.plan.clone(),
        consent,
        binding.input.clone(),
        &AtomicUsize::new(0),
        &platform.retirement(),
    )
}
struct Plans {
    clock: SessionClock,
    take: RecorderTake,
    plan: PreparedTake,
}
impl Plans {
    fn new() -> Self {
        let mut clock = SessionClock::new();
        clock.welcome("synthetic-screen-room");
        for _ in 0..3 {
            thread::sleep(Duration::from_millis(2));
            // Synthetic zero-RTT room-clock facts use exact integer ms so
            // later JSON completion roundtrips preserve strict equality.
            let now = clock.now_ms().floor();
            let probe = clock.probe(now).unwrap();
            assert!(clock.accept(probe, now + 100., now + 100., now, "synthetic-screen-room"));
        }
        let participant = uuid::Uuid::new_v4();
        let take = RecorderTake {
            id: uuid::Uuid::new_v4(),
            command_id: uuid::Uuid::new_v4(),
            created_at: "2026-11-09T21:00:00.000Z".into(),
            phase: "preparing".into(),
            participants: vec![participant],
            ready: vec![],
            excluded: Default::default(),
            start_at: None,
            stop_at: None,
            markers: Vec::new(),
        };
        let plan = clock
            .prepare_take(uuid::Uuid::new_v4(), participant, take.clone())
            .unwrap();
        Self { clock, take, plan }
    }
    fn window(&mut self, span: f64) -> (StartedTake, StoppedTake) {
        self.take.phase = "recording".into();
        self.take.ready = self.take.participants.clone();
        // Same exact wire grid as the synthetic clock observations. Real
        // source acquisition/presentation timestamps retain their precision.
        self.take.start_at = Some((self.clock.now_ms() + 100. + 80.).ceil());
        let start = self.plan.start(&self.take, &self.clock).unwrap();
        let stop = start
            .stop(self.take.id, start.server_start_ms() + span, &self.clock)
            .unwrap();
        (start, stop)
    }
    fn request(&self) -> Request {
        Request {
            origin: self.plan.origin(),
            ..request()
        }
    }
}
fn profile(_: Quality) -> Settings {
    settings()
}
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}
fn prepare_room(
    channel: Channel,
    plan: PreparedTake,
    codec: Factory,
    screen: Screen,
    mixed: bool,
) -> Fixture {
    thread::spawn(move || {
        if mixed {
            runtime().block_on(Fixture::new_with_camera(
                channel, plan, profile, codec, screen, true,
            ))
        } else {
            runtime().block_on(Fixture::new(channel, plan, profile, codec, screen))
        }
    })
    .join()
    .unwrap()
}
fn complete(
    fixture: Fixture,
    stop: Option<StoppedTake>,
    clock: &SessionClock,
) -> thread::JoinHandle<Finished> {
    // The successful room fixture chooses its stop after asynchronous source,
    // live-codec and publication work. A deadline from before that work can
    // precede frames already presented on a slower host.
    let stop = stop.map(|planned| {
        let start = planned.started();
        let mapping = start.prepared().clock();
        // Keep an existing future deadline, otherwise stop after the work
        // just completed. Adding a second future span would also demand
        // camera samples that this multitrack fixture never acquired.
        let local = planned.local_stop_ms().max(clock.now_ms());
        let server =
            mapping.local_ms + mapping.offset_ms + (local - mapping.local_ms) * mapping.drift;
        start
            .stop(start.prepared().recording_id(), server, clock)
            .unwrap()
    });
    thread::spawn(move || runtime().block_on(fixture.finish(stop)))
}
fn saved(finished: &Finished) {
    assert!(finished.report.complete, "{:?}", finished.report.issues);
    assert_eq!(
        finished.snapshot.status.as_ref().unwrap().state,
        SourceState::Saved
    );
    assert!(!finished.completion.sources.is_empty());
    assert_eq!(
        finished.completion.sources[0].kind,
        localtake_native_core::originals::Kind::Screen
    );
    assert_eq!(finished.completion.sources[0].state, SourceState::Saved);
    assert!(finished.completion.timing.is_some());
    assert!(finished.completion.sources[0].warning.is_none());
    assert!(finished.report.segments.len() > 0);
    assert!(
        finished
            .completion
            .sources
            .iter()
            .all(|s| s.state == SourceState::Saved)
    );
}
fn fixture(
    pump: &crate::macos_screen::pump::Pump<FakePlatform>,
    p: &FakePlatform,
    clock: &pump::Clock,
    plans: &Plans,
    live: bool,
) -> (Fixture, Channel, Factory, Factory) {
    let (_id, channel) = pump
        .request_original(plans.request(), OriginalConsent::granted(7, true).unwrap())
        .unwrap();
    clock.step(Duration::ZERO);
    assert_eq!(p.picks(), 1);
    p.complete(0, Ok(()));
    clock.until(|| {
        pump.observe()
            .snapshot()
            .view
            .owner
            .as_ref()
            .is_some_and(|o| o.stage == Stage::Session(Progress::Starting))
    });
    assert!(p.0.borrow().probes.is_empty());
    let original = Factory::new(settings());
    let live_factory = Factory::new(settings());
    let screen = Screen::default();
    screen.set_enabled(live);
    let f = prepare_room(
        channel.clone(),
        plans.plan.clone(),
        original.clone(),
        screen,
        false,
    );
    assert!(!f.prepared());
    if live {
        channel.live_factory(live_factory.clone());
    }
    clock.until(|| f.prepared());
    assert_eq!(p.probe(0).starts.load(Ordering::Acquire), 0);
    assert_eq!(original.creates(), 1);
    assert_eq!(live_factory.creates(), 0);
    (f, channel, original, live_factory)
}
fn begin(
    f: &mut Fixture,
    plans: &mut Plans,
    pump: &crate::macos_screen::pump::Pump<FakePlatform>,
    p: &FakePlatform,
    clock: &pump::Clock,
    span: f64,
) -> StoppedTake {
    let (start, stop) = plans.window(span);
    let start_ms = start.local_start_ms();
    thread::scope(|scope| scope.spawn(|| f.start(start)).join().unwrap()).unwrap();
    clock.until(|| {
        pump.observe()
            .snapshot()
            .view
            .owner
            .as_ref()
            .is_some_and(|o| o.stage == Stage::Session(Progress::Running))
    });
    clock.until(|| f.camera_running());
    clock.until(|| plans.plan.origin().elapsed().as_secs_f64() * 1000. >= start_ms);
    f.camera_sample();
    assert!(p.probe(0).emit([10, 20, 30, 255], Color::Srgb));
    thread::sleep(Duration::from_millis(35));
    assert!(p.probe(0).emit([40, 20, 30, 255], Color::Srgb));
    f.camera_sample();
    stop
}
fn await_finish(rx: thread::JoinHandle<Finished>, clock: &pump::Clock) -> Finished {
    clock.until(|| rx.is_finished());
    rx.join().unwrap()
}

#[test]
fn original_room_route_keeps_picker_and_capture_on_main_and_closes_real_multitrack_writers() {
    pump::headless(|clock| {
        let (pump, p, _screen) = pump::setup_pump();
        let mut plans = Plans::new();
        let (mut f, channel, original, live) = fixture(&pump, &p, clock, &plans, false);
        assert!(channel.validate(&plans.plan, settings()).is_err());
        assert!(
            channel
                .open(
                    plans.plan.clone(),
                    settings(),
                    f.input(),
                    Default::default()
                )
                .is_err()
        );
        assert!(pump.request(plans.request()).is_err());
        assert!(
            pump.request_original(plans.request(), OriginalConsent::granted(8, true).unwrap())
                .is_err()
        );
        let stop = begin(&mut f, &mut plans, &pump, &p, clock, 240.);
        let rx = complete(f, Some(stop), &plans.clock);
        let finished = await_finish(rx, clock);
        saved(&finished);
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        assert_eq!(channel.live_progress(), None);
        assert_eq!(original.drops(), 1);
        assert_eq!(live.creates(), 0);
        assert_eq!(p.probe(0).starts.load(Ordering::Acquire), 1);
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
        pump::end(pump, clock);
    });
}
#[test]
fn slow_room_delivery_chooses_an_authentic_stop_after_the_last_acquisition() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let (mut f, channel, _, _) = fixture(&pump, &p, clock, &plans, false);
        let stop = begin(&mut f, &mut plans, &pump, &p, clock, 180.);
        let old_stop = stop.local_stop_ms();
        let start = stop.started().local_start_ms();
        thread::sleep(Duration::from_millis(220));
        assert!(plans.clock.now_ms() > old_stop);
        assert!(p.probe(0).emit([200, 20, 30, 255], Color::Srgb));
        let finished = await_finish(complete(f, Some(stop), &plans.clock), clock);
        saved(&finished);
        let timing = finished.completion.timing.as_ref().unwrap();
        assert_eq!(timing.start_ms, start);
        assert!(timing.stop_ms > old_stop);
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        assert!(channel.source_ended() && channel.closed());
        pump::end(pump, clock);
    });
}
#[test]
fn room_live_and_original_share_one_pick_capture_and_independent_actual_codecs() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let (mut f, channel, original, live) = fixture(&pump, &p, clock, &plans, true);
        let stop = begin(&mut f, &mut plans, &pump, &p, clock, 300.);
        clock.until(|| channel.live_progress() == Some(Progress::Running));
        let rx = complete(f, Some(stop), &plans.clock);
        saved(&await_finish(rx, clock));
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        assert_eq!(channel.live_progress(), Some(Progress::Ended(Ok(()))));
        assert_eq!(original.drops(), 1);
        assert!(live.creates() > 0);
        assert_eq!(live.drops(), live.creates());
        assert_eq!(p.picks(), 1);
        assert_eq!(p.probe(0).starts.load(Ordering::Acquire), 1);
        pump::end(pump, clock);
    });
}
#[test]
fn live_codec_failure_closes_only_live_and_original_room_take_still_saves() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let (mut f, channel, _, live) = fixture(&pump, &p, clock, &plans, true);
        let stop = begin(&mut f, &mut plans, &pump, &p, clock, 350.);
        clock.until(|| channel.live_progress() == Some(Progress::Running));
        live.fail_encode();
        thread::sleep(Duration::from_millis(35));
        assert!(p.probe(0).emit([60, 20, 30, 255], Color::Srgb));
        clock.until(|| matches!(channel.live_progress(), Some(Progress::Ended(Err(_)))));
        assert_eq!(p.probe(0).stops.load(Ordering::Acquire), 0);
        let rx = complete(f, Some(stop), &plans.clock);
        saved(&await_finish(rx, clock));
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        assert!(matches!(
            pump.observe().snapshot().view.last.unwrap().stage,
            Stage::Ended(Err(_))
        ));
        pump::end(pump, clock);
    });
}
#[test]
fn pending_source_sdk_retirement_prevents_archive_completion_and_room_finish() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let (mut f, _, _, _) = fixture(&pump, &p, clock, &plans, false);
        let stop = begin(&mut f, &mut plans, &pump, &p, clock, 220.);
        let path = f.completion_path();
        let probe = p.probe(0);
        probe.hold_retire.store(true, Ordering::Release);
        let rx = complete(f, Some(stop), &plans.clock);
        clock.until(|| probe.stops.load(Ordering::Acquire) > 0);
        for _ in 0..10 {
            clock.step(Duration::from_millis(50));
            thread::sleep(Duration::from_millis(2));
        }
        assert!(!rx.is_finished());
        assert!(!path.exists());
        assert!(pump.observe().snapshot().view.owner.is_some());
        probe.hold_retire.store(false, Ordering::Release);
        probe.retire();
        saved(&await_finish(rx, clock));
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        pump::end(pump, clock);
    });
}
#[test]
fn actual_live_destructor_blocks_main_shutdown_but_not_saved_original_take() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let (mut f, channel, _, live) = fixture(&pump, &p, clock, &plans, true);
        let block = live.block_drop();
        let stop = begin(&mut f, &mut plans, &pump, &p, clock, 250.);
        clock.until(|| channel.live_progress() == Some(Progress::Running));
        let rx = complete(f, Some(stop), &plans.clock);
        saved(&await_finish(rx, clock));
        clock.until(|| block.entered());
        let proof = pump.retirement();
        proof.close();
        assert_eq!(
            pump.observe().snapshot().view.owner.unwrap().stage,
            Stage::Session(Progress::Closing)
        );
        assert!(!pump.retirement().workers_joined());
        let observer = pump.shutdown();
        drop(pump);
        for _ in 0..5 {
            clock.step(Duration::from_millis(250));
        }
        assert!(!observer.snapshot().ended);
        block.open();
        clock.until(|| observer.snapshot().ended);
        assert!(p.retirement().workers_joined());
    });
}
#[test]
fn picker_failure_releases_pending_writer_binding_and_cannot_claim_saved() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let plans = Plans::new();
        let (_, channel) = pump
            .request_original(plans.request(), OriginalConsent::granted(7, true).unwrap())
            .unwrap();
        let original = Factory::new(settings());
        let f = prepare_room(
            channel,
            plans.plan,
            original.clone(),
            Default::default(),
            false,
        );
        assert!(!f.prepared());
        clock.step(Duration::ZERO);
        p.complete(0, Err(Error::Cancelled));
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        let rx = complete(f, None, &plans.clock);
        let finished = await_finish(rx, clock);
        assert!(!finished.report.complete);
        assert_ne!(finished.snapshot.status.unwrap().state, SourceState::Saved);
        assert!(p.0.borrow().probes.is_empty());
        assert_eq!(original.drops(), 1);
        pump::end(pump, clock);
    });
}
#[test]
fn original_permission_is_independent_of_live_consent_and_wrong_origin_or_profile_is_rejected() {
    pump::headless(|clock| {
        let (pump, p, screen) = pump::setup_pump();
        screen.set_enabled(false);
        let plans = Plans::new();
        assert!(OriginalConsent::granted(0, true).is_err());
        assert!(OriginalConsent::granted(7, false).is_err());
        let (id, channel) = pump
            .request_original(plans.request(), OriginalConsent::granted(7, true).unwrap())
            .unwrap();
        assert!(channel.validate(&plans.plan, settings()).is_ok());
        let mut wrong = settings();
        wrong.bitrate += 1;
        assert_eq!(channel.validate(&plans.plan, wrong), Err(Error::Format));
        assert_eq!(
            channel.validate(&Plans::new().plan, settings()),
            Err(Error::Time)
        );
        assert!(pump.cancel(id).unwrap());
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        assert_eq!(p.picks(), 0);
        assert!(channel.validate(&plans.plan, settings()).is_err());
        pump::end(pump, clock);
    });
}

#[test]
fn same_take_screen_and_camera_keep_distinct_tracks_and_one_shared_completion() {
    same_take_screen_and_camera(Duration::ZERO);
}
#[test]
fn late_room_camera_delivery_keeps_all_nine_frames_and_the_authentic_stop() {
    same_take_screen_and_camera(Duration::from_millis(150));
}
fn room_timing_trace(origin: Instant, phase: &str, index: u64) {
    eprintln!(
        "mixed room fixture timing: phase={phase} index={index} now_us={}",
        origin.elapsed().as_micros()
    );
}
fn room_wait_until(origin: Instant, at: Duration) {
    // These short synthetic deadlines describe the media chronology. A
    // coalesced sleep can overshoot them into the late-stop rejection case.
    // Yield to the real source/codec workers until the unchanged deadline;
    // neither the acquisition clock nor the authentic stop is adjusted.
    while origin.elapsed() < at {
        thread::yield_now();
    }
}
fn same_take_screen_and_camera(delivery_delay: Duration) {
    pump::headless(move |clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let (_, channel) = pump
            .request_original(plans.request(), OriginalConsent::granted(7, true).unwrap())
            .unwrap();
        let original = Factory::new(settings());
        room_timing_trace(plans.plan.origin(), "prepare-enter", 0);
        let mut f = prepare_room(
            channel,
            plans.plan.clone(),
            original.clone(),
            Default::default(),
            true,
        );
        room_timing_trace(plans.plan.origin(), "prepare-return", 0);
        clock.step(Duration::ZERO);
        p.complete(0, Ok(()));
        clock.until(|| f.prepared());
        room_timing_trace(plans.plan.origin(), "prepared-observed", 0);
        let (start, stop) = plans.window(300.);
        thread::scope(|scope| scope.spawn(|| f.start(start.clone())).join().unwrap()).unwrap();
        room_timing_trace(plans.plan.origin(), "start-return", 0);
        clock.until(|| p.probe(0).shared.lock().progress() == Progress::Running);
        clock.until(|| f.camera_running());
        room_timing_trace(plans.plan.origin(), "sources-running", 0);
        let camera_codec = f.camera_codec().unwrap();
        // This identity/coverage fixture provides the whole declared 300ms
        // window. A pair of camera frames cannot substantiate a longer stop
        // chosen after unrelated main/worker delays.
        let first_ns = (start.local_start_ms() * 1_000_000.).round() as u64;
        // Exercise late fixture delivery without inventing a later capture or
        // stop. Overdue timestamps must not turn into a producer burst.
        room_timing_trace(plans.plan.origin(), "delivery-delay-enter", 0);
        room_wait_until(Instant::now(), delivery_delay);
        thread::scope(|scope| {
            let screen = p.probe(0);
            let origin = plans.plan.origin();
            // Screen acquisition has its own producer. Waiting for camera
            // writer acknowledgements cannot defer an already due image
            // until the screen worker has presented a later held interval.
            let screen = scope.spawn(move || {
                for (index, pixel, at, enter, returned) in [
                    (0, 10, first_ns, "first-screen-enter", "first-screen-return"),
                    (
                        8,
                        40,
                        first_ns + 8 * 1_000_000_000 / 30,
                        "last-screen-enter",
                        "last-screen-return",
                    ),
                ] {
                    room_wait_until(origin, Duration::from_nanos(at));
                    room_timing_trace(origin, enter, index);
                    assert!(screen.emit_at([pixel, 20, 30, 255], Color::Srgb, at, Instant::now()));
                    room_timing_trace(origin, returned, index);
                }
            });
            for i in 0..9 {
                let at = Duration::from_nanos(first_ns + i * 1_000_000_000 / 30);
                room_wait_until(plans.plan.origin(), at);
                room_timing_trace(plans.plan.origin(), "camera-sample-enter", i);
                f.camera_sample();
                room_timing_trace(plans.plan.origin(), "camera-sample-return", i);
                // Retain one ordered lookahead picture and real pool/loss
                // admission. Only the existing codec trace acknowledges the
                // preceding picture; no UI timer is serviced by this wait.
                camera_codec.wait_for_frames(i as usize);
                room_timing_trace(plans.plan.origin(), "camera-writer-observed", i);
            }
            screen.join().unwrap();
        });
        // Deliberately deliver the already authentic scheduled stop late.
        // Changing it to wall-clock-now would demand unacquired camera media.
        room_timing_trace(plans.plan.origin(), "late-stop-delay-enter", 0);
        room_wait_until(Instant::now(), Duration::from_millis(350));
        room_timing_trace(plans.plan.origin(), "finish-enter", 0);
        let expected_start = stop.started().local_start_ms();
        let expected_stop = stop.local_stop_ms();
        let result = await_finish(
            thread::spawn(move || runtime().block_on(f.finish(Some(stop)))),
            clock,
        );
        saved(&result);
        assert_eq!(
            result.completion.timing.as_ref().unwrap().start_ms,
            expected_start
        );
        assert_eq!(
            result.completion.timing.as_ref().unwrap().stop_ms,
            expected_stop
        );
        assert_eq!(result.completion.sources.len(), 2);
        assert_eq!(result.report.tracks.len(), 2);
        assert_ne!(
            result.report.tracks[0].track_id,
            result.report.tracks[1].track_id
        );
        assert_eq!(
            result.report.tracks[1].kind,
            localtake_native_core::originals::Kind::Video
        );
        assert_eq!(result.report.tracks[0].clock, result.report.tracks[1].clock);
        let camera_track = result.report.tracks[1].track_id;
        assert_eq!(
            result
                .report
                .segments
                .iter()
                .filter(|segment| segment.track_id == camera_track)
                .map(|segment| segment.frame_count.unwrap())
                .sum::<u32>(),
            9
        );
        let trace = camera_codec.trace.lock().unwrap();
        assert_eq!(trace.pixels, (40..49).collect::<Vec<u8>>());
        assert_eq!(trace.finished, 1);
        assert_eq!(trace.dropped, 1);
        drop(trace);
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        pump::end(pump, clock);
    });
}

#[test]
fn live_consent_revocation_is_serviced_without_another_image_and_preserves_original() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let (mut f, channel, _, _) = fixture(&pump, &p, clock, &plans, true);
        let stop = begin(&mut f, &mut plans, &pump, &p, clock, 320.);
        clock.until(|| channel.live_progress() == Some(Progress::Running));
        f.live_screen().set_enabled(false);
        clock.until(|| matches!(channel.live_progress(), Some(Progress::Ended(_))));
        assert_eq!(p.probe(0).stops.load(Ordering::Acquire), 0);
        assert_eq!(channel.control_for_test().progress(), Progress::Running);
        saved(&await_finish(complete(f, Some(stop), &plans.clock), clock));
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        pump::end(pump, clock);
    });
}

struct JoinBlock {
    released: Arc<(Mutex<bool>, Condvar)>,
}
impl JoinBlock {
    fn open(&self) {
        *self.released.0.lock().unwrap() = true;
        self.released.1.notify_all();
    }
}
impl Drop for JoinBlock {
    fn drop(&mut self) {
        self.open();
    }
}
#[test]
fn source_worker_exit_block_stays_unjoined_and_blocks_room_completion_after_sdk_release() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let (mut f, channel, _, _) = fixture(&pump, &p, clock, &plans, false);
        let control = channel.control_for_test();
        let entered = Arc::new(AtomicBool::new(false));
        let mark = entered.clone();
        let block = JoinBlock {
            released: Arc::new((Mutex::new(false), Condvar::new())),
        };
        let gate = block.released.clone();
        control.set_exit_hook(Arc::new(move || {
            mark.store(true, Ordering::Release);
            let mut released = gate.0.lock().unwrap();
            while !*released {
                released = gate.1.wait(released).unwrap();
            }
        }));
        let stop = begin(&mut f, &mut plans, &pump, &p, clock, 240.);
        let path = f.completion_path();
        let rx = complete(f, Some(stop), &plans.clock);
        clock.until(|| entered.load(Ordering::Acquire));
        clock.until(|| p.probe(0).disposed.load(Ordering::Acquire) == 1);
        assert!(!control.worker_joined());
        assert_eq!(control.progress(), Progress::Closing);
        assert!(!rx.is_finished());
        assert!(!path.exists());
        block.open();
        saved(&await_finish(rx, clock));
        assert!(control.worker_joined());
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        pump::end(pump, clock);
    });
}

#[test]
fn terminal_join_after_channel_publication_keeps_main_until_next_publication() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let (mut f, channel, _, _) = fixture(&pump, &p, clock, &plans, false);
        let control = channel.control_for_test();
        let entered = Arc::new(AtomicBool::new(false));
        let mark = entered.clone();
        let block = JoinBlock {
            released: Arc::new((Mutex::new(false), Condvar::new())),
        };
        let gate = block.released.clone();
        control.set_publish_hook(Arc::new(move || {
            mark.store(true, Ordering::Release);
            let mut released = gate.0.lock().unwrap();
            while !*released {
                released = gate.1.wait(released).unwrap();
            }
        }));
        let stop = begin(&mut f, &mut plans, &pump, &p, clock, 240.);
        let rx = complete(f, Some(stop), &plans.clock);
        clock.until(|| entered.load(Ordering::Acquire));
        assert!(!control.worker_joined());
        let gate = block.released.clone();
        let joined = control.clone();
        channel.after_publish_for_test(move || {
            // The actual joiner publishes after Main's channel snapshot.
            *gate.0.lock().unwrap() = true;
            gate.1.notify_all();
            wait(|| joined.worker_joined());
        });
        clock.step(Duration::from_millis(250));
        assert!(control.worker_joined());
        assert!(pump.observe().snapshot().view.owner.is_some());
        assert!(!channel.source_ended());
        assert!(!channel.closed());
        saved(&await_finish(rx, clock));
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        assert!(channel.source_ended() && channel.closed());
        pump::end(pump, clock);
    });
}

#[test]
fn authentic_foreign_start_is_rejected_and_original_stop_is_not_duplicated_by_take() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let (mut f, _, _, _) = fixture(&pump, &p, clock, &plans, false);
        let (foreign, _) = Plans::new().window(200.);
        assert!(f.start(foreign).is_err());
        assert!(f.prepared());
        assert_eq!(p.probe(0).starts.load(Ordering::Acquire), 0);
        let stop = begin(&mut f, &mut plans, &pump, &p, clock, 240.);
        saved(&await_finish(complete(f, Some(stop), &plans.clock), clock));
        assert_eq!(p.probe(0).stops.load(Ordering::Acquire), 1);
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        pump::end(pump, clock);
    });
}

#[test]
fn main_constructor_failure_ends_pending_room_source_and_preserves_failed_take() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let plans = Plans::new();
        let (_, channel) = pump
            .request_original(plans.request(), OriginalConsent::granted(7, true).unwrap())
            .unwrap();
        let f = prepare_room(
            channel,
            plans.plan,
            Factory::new(settings()),
            Default::default(),
            false,
        );
        p.0.borrow_mut().prepare_error = Some(Error::Platform);
        clock.step(Duration::ZERO);
        p.complete(0, Ok(()));
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        let result = await_finish(complete(f, None, &plans.clock), clock);
        assert!(!result.report.complete);
        assert!(result.report.segments.is_empty());
        assert!(p.0.borrow().probes.is_empty());
        pump::end(pump, clock);
    });
}

#[test]
fn room_layout_drop_cancels_an_armed_pick_without_a_writer_or_sdk_source() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let plans = Plans::new();
        let (_, channel) = pump
            .request_original(plans.request(), OriginalConsent::granted(7, true).unwrap())
            .unwrap();
        clock.step(Duration::ZERO);
        p.complete(0, Ok(()));
        clock.until(|| {
            pump.observe()
                .snapshot()
                .view
                .owner
                .as_ref()
                .is_some_and(|o| o.stage == Stage::Session(Progress::Starting))
        });
        thread::spawn(move || crate::media_recorder::macos_screen_tests::release_layout(channel))
            .join()
            .unwrap();
        clock.until(|| pump.observe().snapshot().view.owner.is_none());
        assert_eq!(p.picks(), 1);
        assert!(p.0.borrow().probes.is_empty());
        pump::end(pump, clock);
    });
}
