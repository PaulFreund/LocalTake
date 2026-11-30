//! Real common capture owner, bounded frames, live driver/codec and core Screen
//! feed with owned synthetic media. No ReplayKit/VideoToolbox/room actor/RTP.
use super::*;
use crate::{
    ios_screen::{
        self, Backend, Callbacks,
        frames::{
            self, Chroma, Key, Meta, Orientation, Tag, Time,
            pixels::{Info, Pixel},
        },
        live::Output,
    },
    video_encoder::{
        self, Packet,
        macos::ios_screen::fixture::{Factory as TestFactory, Gate},
    },
};
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
const PLAN: Plan = Plan {
    width: 16,
    height: 32,
};
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 32,
        rate_num: 10,
        rate_den: 1,
        bitrate: 750_000,
    }
}
fn wait(mut ready: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < until, "new room fixture deadline");
        std::thread::sleep(Duration::from_millis(1));
    }
}
#[derive(Default)]
struct Control {
    start: Mutex<Option<Callbacks>>,
    stop: Mutex<Option<Callbacks>>,
    pool: Mutex<Option<Arc<frames::Pool>>>,
    auto_start: AtomicBool,
    sdk_drops: AtomicUsize,
    opens: AtomicUsize,
}
struct FakeBackend(Arc<Control>);
impl Backend for FakeBackend {
    fn start(&mut self, c: Callbacks) -> Result<()> {
        *self.0.start.lock().unwrap() = Some(c.clone());
        if self.0.auto_start.load(Ordering::SeqCst) {
            c.started(Ok(()));
        }
        Ok(())
    }
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self, c: Callbacks) {
        *self.0.stop.lock().unwrap() = Some(c);
    }
}
impl Drop for FakeBackend {
    fn drop(&mut self) {
        self.0.sdk_drops.fetch_add(1, Ordering::SeqCst);
    }
}
struct FakeCapture(ios_screen::Owner<FakeBackend>);
impl Capture for FakeCapture {
    fn request_close(&self) {
        self.0.shared.close(None);
    }
    fn phase(&mut self) -> Phase {
        self.0.poll()
    }
}
impl Control {
    fn open(
        self: &Arc<Self>,
        consent: Consent,
        plan: Plan,
        fps: u32,
    ) -> Result<(FakeCapture, Frames)> {
        self.opens.fetch_add(1, Ordering::SeqCst);
        let capture = ios_screen::Owner::start(
            consent,
            Arc::new(AtomicBool::new(false)),
            FakeBackend(self.clone()),
            Arc::new(|| {}),
        )?;
        let pool = frames::Pool::live(plan, fps)?;
        *self.pool.lock().unwrap() = Some(pool.clone());
        let frames = Frames::bind(pool, capture.shared.clone());
        Ok((FakeCapture(capture), frames))
    }
    fn acknowledge_start(&self) {
        self.start.lock().unwrap().as_ref().unwrap().started(Ok(()));
    }
    fn acknowledge_stop(&self, result: Result<()>) {
        self.stop.lock().unwrap().as_ref().unwrap().stopped(result);
    }
    fn frame(&self, value: i64, at: Instant) -> bool {
        let callback = self.start.lock().unwrap().clone().unwrap();
        let pool = self.pool.lock().unwrap().clone().unwrap();
        let mut copied = false;
        let accepted = callback.sample(0, false, || {
            copied = pool.submit(meta(value, at), &Pixels::new(), || callback.0.active())?;
            Ok(())
        });
        accepted && copied
    }
}
struct Pixels(Vec<u8>);
impl Pixels {
    fn new() -> Self {
        let mut b = vec![128; PLAN.width * PLAN.height * 3 / 2];
        b[..PLAN.width * PLAN.height].fill(64);
        Self(b)
    }
}
// SAFETY: one owned immutable packed allocation, exact active plane extents.
unsafe impl Pixel for Pixels {
    fn info(&self) -> Info {
        Info {
            format: frames::VIDEO,
            width: PLAN.width,
            height: PLAN.height,
            planes: 2,
            y_width: PLAN.width,
            y_height: PLAN.height,
            uv_width: PLAN.width / 2,
            uv_height: PLAN.height / 2,
            y_stride: PLAN.width,
            uv_stride: PLAN.width,
            bytes: self.0.len(),
        }
    }
    fn lock(&self) -> Result<()> {
        Ok(())
    }
    fn unlock(&self) -> Result<()> {
        Ok(())
    }
    unsafe fn plane(&self, i: usize) -> *const u8 {
        if i == 0 {
            self.0.as_ptr()
        } else {
            unsafe { self.0.as_ptr().add(PLAN.width * PLAN.height) }
        }
    }
    fn tag(&self, _: Key) -> Tag {
        Tag::Bt709
    }
    fn chroma(&self) -> Chroma {
        Chroma::Center
    }
}
fn meta(value: i64, at: Instant) -> Meta {
    Meta {
        pts: Time {
            value: 8_000_000_000_000 + value,
            scale: 1_000_000,
            flags: 1,
            epoch: 0,
        },
        duration: Time::default(),
        received: at,
        orientation: Orientation::Exif(1),
    }
}
fn room() -> Lease {
    let screen = Screen::default();
    screen.set_enabled(true);
    Lease::new(
        screen,
        Instant::now() - Duration::from_secs(2),
        Lifecycle::default(),
    )
}
fn start(
    lease: &Lease,
    control: &Arc<Control>,
    factory: TestFactory,
    occupied: Arc<AtomicBool>,
) -> Owner<FakeCapture> {
    let c = control.clone();
    Owner::start(
        lease,
        PLAN,
        settings(),
        occupied,
        move |consent, plan, fps| c.open(consent, plan, fps),
        factory,
    )
    .unwrap()
}
fn drain(owner: &mut Owner<FakeCapture>, control: &Control) {
    owner.request_close();
    owner.poll();
    if control.stop.lock().unwrap().is_some() {
        control.acknowledge_stop(Ok(()));
    }
    wait(|| matches!(owner.poll(), Phase::Ended(_)));
}
fn description() -> Vec<u8> {
    video_encoder::macos::screen::session_fixture::Factory::new(settings()).avcc()
}
fn output<'a>(
    description: &'a [u8],
    origin: Instant,
    epoch: u64,
    at: u64,
    key: bool,
) -> Output<'a> {
    Output {
        presentation_origin: origin,
        epoch,
        description,
        source: meta(at as i64, Instant::now()),
        source_sequence: at / 100_000 + 1,
        packet: Packet {
            timestamp_us: at,
            duration_us: 100_000,
            key,
            bytes: vec![0, 0, 0, 2, if key { 0x65 } else { 0x41 }, 0x80],
        },
    }
}

#[test]
fn inert_room_lease_does_not_enable_or_open_and_preflight_has_no_sdk_effect() {
    let screen = Screen::default();
    let lease = Lease::new(screen.clone(), Instant::now(), Lifecycle::default());
    assert!(!screen.state().enabled);
    assert!(!screen.state().allowed);
    assert_eq!(lease.stats().attempted_frames, 0);
    let control = Arc::new(Control::default());
    let c = control.clone();
    assert!(
        Owner::start(
            &lease,
            PLAN,
            settings(),
            Arc::new(AtomicBool::new(false)),
            move |a, b, c1| c.open(a, b, c1),
            TestFactory::default()
        )
        .is_err()
    );
    assert_eq!(control.opens.load(Ordering::SeqCst), 0);
    let lease = room();
    let mut s = settings();
    s.width = 1920;
    s.height = 1080;
    let c = control.clone();
    assert!(
        Owner::start(
            &lease,
            PLAN,
            s,
            Arc::new(AtomicBool::new(false)),
            move |a, b, c1| c.open(a, b, c1),
            TestFactory::default()
        )
        .is_err()
    );
    assert_eq!(control.opens.load(Ordering::SeqCst), 0);
    lease.request_close();
    assert_eq!(lease.progress(), Phase::Ended(Ok(())));
}
#[test]
fn actual_core_feed_keeps_native_pts_and_room_presentation_distinct_and_handles_epochs() {
    let lease = room();
    let avcc = description();
    let revision = lease.0.screen.capture_revision().unwrap();
    let mut sink = transport::Sink::new(lease.clone(), revision);
    sink.push(output(&avcc, lease.origin(), 1, 2_000_000, true))
        .unwrap();
    assert!(lease.0.screen.state().active);
    sink.push(output(&avcc, lease.origin(), 1, 2_100_000, false))
        .unwrap();
    sink.push(output(&avcc, lease.origin(), 2, 4_000_000, true))
        .unwrap();
    let stats = lease.stats();
    assert_eq!(stats.epochs, 2);
    assert_eq!(stats.attempted_frames, 3);
    assert_eq!(stats.last_presentation_us, Some(4_000_000));
    assert_eq!(stats.last_native_meta.unwrap().pts.value, 8_000_004_000_000);
    assert_ne!(
        stats.last_native_meta.unwrap().pts.value as u64,
        stats.last_presentation_us.unwrap()
    );
    lease.request_close();
    assert!(!lease.0.screen.state().active);
    assert!(
        sink.push(output(&avcc, lease.origin(), 2, 4_100_000, false))
            .is_err()
    );
    assert_eq!(lease.stats().attempted_frames, 3);
}
#[test]
fn malformed_origin_epoch_config_key_time_or_sequence_fail_before_reusing_the_feed() {
    for mode in 0..10 {
        let lease = room();
        let avcc = description();
        let mut sink =
            transport::Sink::new(lease.clone(), lease.0.screen.capture_revision().unwrap());
        sink.push(output(&avcc, lease.origin(), 1, 2_000_000, true))
            .unwrap();
        let mut bad = output(&avcc, lease.origin(), 1, 2_100_000, false);
        let mut changed = avcc.clone();
        changed[3] ^= 1;
        match mode {
            0 => bad.presentation_origin += Duration::from_nanos(1),
            1 => bad.epoch = 0,
            2 => bad.epoch = 3,
            3 => {
                bad.epoch = 2;
                bad.packet.key = false;
            }
            4 => bad.description = &changed,
            5 => bad.packet.timestamp_us = 2_050_000,
            6 => bad.source_sequence = 0,
            7 => bad.packet.duration_us = 0,
            8 => bad.packet.bytes = vec![0; 1024 * 1024 + 1],
            9 => bad.packet.timestamp_us = 2_000_000,
            _ => unreachable!(),
        }
        assert!(sink.push(bad).is_err(), "mode{mode}");
        assert!(!lease.0.screen.state().active);
        assert_eq!(lease.stats().attempted_frames, 1);
        assert!(
            sink.push(output(&avcc, lease.origin(), 2, 3_000_000, true))
                .is_err()
        );
    }
}
#[test]
fn core_rejects_actual_bad_avcc_picture_and_unsupported_config_without_a_global_failure_call() {
    for mode in 0..2 {
        let lease = room();
        let mut avcc = description();
        if mode == 1 {
            avcc[3] = 40;
        }
        let mut sink =
            transport::Sink::new(lease.clone(), lease.0.screen.capture_revision().unwrap());
        let mut next = output(&avcc, lease.origin(), 1, 2_000_000, true);
        if mode == 0 {
            next.packet.bytes = vec![0, 0, 0, 2, 0x41, 0x80];
        }
        assert!(sink.push(next).is_err());
        assert!(!lease.0.screen.state().active);
        assert!(!lease.0.screen.state().error.is_empty());
    }
}
#[test]
fn close_and_stale_sink_drop_cannot_erase_a_later_core_publisher() {
    let lease = room();
    let avcc = description();
    let revision = lease.0.screen.capture_revision().unwrap();
    let mut sink = transport::Sink::new(lease.clone(), revision);
    sink.push(output(&avcc, lease.origin(), 1, 2_000_000, true))
        .unwrap();
    let mut later = lease.0.screen.source_at_revision(revision, &avcc).unwrap();
    later.frame_at_revision(revision, 2_100_000, true, &[0, 0, 0, 2, 0x65, 0x80]);
    assert!(lease.0.screen.state().active);
    lease.request_close();
    drop(sink);
    assert!(lease.0.screen.state().active);
    later.stopper().close();
    assert!(!lease.0.screen.state().active);
}
#[test]
fn actual_owner_binds_core_feed_to_the_given_room_origin_and_reports_only_joint_completion() {
    let lease = room();
    let control = Arc::new(Control::default());
    control.auto_start.store(true, Ordering::SeqCst);
    let factory = TestFactory::default();
    let occupied = Arc::new(AtomicBool::new(false));
    let mut owner = start(&lease, &control, factory.clone(), occupied.clone());
    assert!(control.frame(0, Instant::now()));
    wait(|| {
        owner.poll();
        lease.0.screen.state().active
    });
    let stats = lease.stats();
    assert!(stats.last_presentation_us.unwrap() >= 2_000_000);
    assert_eq!(stats.last_native_meta.unwrap().pts.value, 8_000_000_000_000);
    owner.request_close();
    assert!(!lease.0.screen.state().active);
    owner.poll();
    assert!(occupied.load(Ordering::SeqCst));
    assert_eq!(control.sdk_drops.load(Ordering::SeqCst), 0);
    assert!(!matches!(lease.progress(), Phase::Ended(_)));
    control.acknowledge_stop(Ok(()));
    wait(|| matches!(owner.poll(), Phase::Ended(_)));
    assert!(!occupied.load(Ordering::SeqCst));
    assert_eq!(control.sdk_drops.load(Ordering::SeqCst), 1);
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    assert!(matches!(lease.progress(), Phase::Ended(_)));
}
#[test]
fn sdk_stop_ack_and_main_poll_do_not_release_lease_or_permit_during_a_held_encoder_destructor() {
    let lease = room();
    let control = Arc::new(Control::default());
    control.auto_start.store(true, Ordering::SeqCst);
    let factory = TestFactory::default();
    let encode = Arc::new(Gate::default());
    let destructor = Arc::new(Gate::default());
    factory.0.lock().unwrap().block_encode = Some(encode.clone());
    factory.0.lock().unwrap().block_drop = Some(destructor.clone());
    let occupied = Arc::new(AtomicBool::new(false));
    let mut owner = start(&lease, &control, factory.clone(), occupied.clone());
    assert!(control.frame(0, Instant::now()));
    wait(|| encode.entered());
    owner.request_close();
    owner.poll();
    control.acknowledge_stop(Ok(()));
    assert_eq!(owner.poll(), Phase::Closing);
    assert_eq!(control.sdk_drops.load(Ordering::SeqCst), 1);
    assert!(occupied.load(Ordering::SeqCst));
    encode.open();
    wait(|| destructor.entered());
    assert_eq!(owner.poll(), Phase::Closing);
    assert_eq!(lease.stats().attempted_frames, 0);
    assert_eq!(factory.0.lock().unwrap().drops, 0);
    assert!(occupied.load(Ordering::SeqCst));
    destructor.open();
    wait(|| matches!(owner.poll(), Phase::Ended(_)));
    assert!(!occupied.load(Ordering::SeqCst));
    assert_eq!(factory.0.lock().unwrap().drops, 1);
}
#[test]
fn encoder_join_alone_keeps_the_sdk_owner_and_joint_permit_until_stop_ack() {
    let lease = room();
    let control = Arc::new(Control::default());
    control.auto_start.store(true, Ordering::SeqCst);
    let occupied = Arc::new(AtomicBool::new(false));
    let mut owner = start(&lease, &control, TestFactory::default(), occupied.clone());
    owner.request_close();
    wait(|| {
        owner.poll();
        owner.worker_result.is_some()
    });
    assert_eq!(control.sdk_drops.load(Ordering::SeqCst), 0);
    assert!(occupied.load(Ordering::SeqCst));
    assert_eq!(lease.progress(), Phase::Closing);
    control.acknowledge_stop(Ok(()));
    wait(|| matches!(owner.poll(), Phase::Ended(_)));
    assert_eq!(control.sdk_drops.load(Ordering::SeqCst), 1);
    assert!(!occupied.load(Ordering::SeqCst));
}
#[test]
fn cancellation_during_sdk_start_waits_for_late_ack_and_never_creates_an_encoder() {
    let lease = room();
    let control = Arc::new(Control::default());
    let factory = TestFactory::default();
    let occupied = Arc::new(AtomicBool::new(false));
    let mut owner = start(&lease, &control, factory.clone(), occupied.clone());
    owner.request_close();
    wait(|| {
        owner.poll();
        owner.worker_result.is_some()
    });
    assert!(control.stop.lock().unwrap().is_none());
    assert_eq!(factory.0.lock().unwrap().creates, 0);
    assert!(occupied.load(Ordering::SeqCst));
    control.acknowledge_start();
    owner.poll();
    assert!(control.stop.lock().unwrap().is_some());
    assert!(!matches!(lease.progress(), Phase::Ended(_)));
    control.acknowledge_stop(Ok(()));
    wait(|| matches!(owner.poll(), Phase::Ended(_)));
    assert!(!occupied.load(Ordering::SeqCst));
}
#[test]
fn brief_live_pause_or_lifecycle_change_cannot_rearm_a_bound_attempt() {
    for lifecycle in [false, true] {
        let lease = room();
        let control = Arc::new(Control::default());
        control.auto_start.store(true, Ordering::SeqCst);
        let mut owner = start(
            &lease,
            &control,
            TestFactory::default(),
            Arc::new(AtomicBool::new(false)),
        );
        if lifecycle {
            lease.0.lifecycle.suspend();
            lease.0.lifecycle.resume();
        } else {
            lease.0.screen.set_enabled(false);
            lease.0.screen.set_enabled(true);
        }
        assert_eq!(owner.poll(), Phase::Closing);
        assert!(!control.frame(0, Instant::now()));
        drain(&mut owner, &control);
        assert!(!lease.0.screen.state().active);
        assert_eq!(lease.stats().attempted_frames, 0);
    }
}
#[test]
fn another_attempt_is_blocked_until_both_owners_retire_then_needs_a_new_lease() {
    let lease = room();
    let control = Arc::new(Control::default());
    control.auto_start.store(true, Ordering::SeqCst);
    let occupied = Arc::new(AtomicBool::new(false));
    let mut owner = start(&lease, &control, TestFactory::default(), occupied.clone());
    let other = room();
    let c = control.clone();
    assert!(
        Owner::start(
            &other,
            PLAN,
            settings(),
            occupied.clone(),
            move |a, b, fps| c.open(a, b, fps),
            TestFactory::default()
        )
        .is_err()
    );
    assert_eq!(control.opens.load(Ordering::SeqCst), 1);
    drain(&mut owner, &control);
    let c = control.clone();
    assert!(
        Owner::start(
            &lease,
            PLAN,
            settings(),
            occupied.clone(),
            move |a, b, fps| c.open(a, b, fps),
            TestFactory::default()
        )
        .is_err()
    );
    let control2 = Arc::new(Control::default());
    control2.auto_start.store(true, Ordering::SeqCst);
    let mut next = start(&other, &control2, TestFactory::default(), occupied.clone());
    drain(&mut next, &control2);
    assert!(!occupied.load(Ordering::SeqCst));
}
#[test]
fn failed_sdk_stop_stays_retained_even_after_the_actual_live_worker_join() {
    let lease = room();
    let control = Arc::new(Control::default());
    control.auto_start.store(true, Ordering::SeqCst);
    let occupied = Arc::new(AtomicBool::new(false));
    let mut owner = start(&lease, &control, TestFactory::default(), occupied.clone());
    owner.request_close();
    owner.poll();
    control.acknowledge_stop(Err(Error::Platform));
    wait(|| {
        owner.poll();
        owner.worker_result.is_some()
    });
    assert_eq!(lease.progress(), Phase::Retained(Error::Platform));
    assert_eq!(control.sdk_drops.load(Ordering::SeqCst), 0);
    drop(owner);
    assert!(matches!(lease.progress(), Phase::Retained(_)));
    assert!(occupied.load(Ordering::SeqCst));
    assert_eq!(control.sdk_drops.load(Ordering::SeqCst), 0);
}
#[test]
fn exceptional_main_owner_drop_retains_unacknowledged_sdk_without_publishing_ended() {
    let lease = room();
    let control = Arc::new(Control::default());
    control.auto_start.store(true, Ordering::SeqCst);
    let occupied = Arc::new(AtomicBool::new(false));
    let mut owner = start(&lease, &control, TestFactory::default(), occupied.clone());
    owner.request_close();
    wait(|| {
        owner.poll();
        owner.worker_result.is_some()
    });
    drop(owner);
    assert_eq!(lease.progress(), Phase::Retained(Error::State));
    assert!(occupied.load(Ordering::SeqCst));
    assert_eq!(control.sdk_drops.load(Ordering::SeqCst), 0);
}
#[test]
fn worker_error_and_repeated_join_preserve_the_real_result_until_sdk_retirement() {
    let lease = room();
    let control = Arc::new(Control::default());
    control.auto_start.store(true, Ordering::SeqCst);
    let factory = TestFactory::default();
    factory.0.lock().unwrap().fail = true;
    let mut owner = start(&lease, &control, factory, Arc::new(AtomicBool::new(false)));
    assert!(control.frame(0, Instant::now()));
    wait(|| owner.worker.as_mut().unwrap().poll_join().is_some());
    let first = owner.worker.as_mut().unwrap().poll_join().unwrap();
    assert!(first.is_err());
    assert_eq!(owner.worker.as_mut().unwrap().close(), first);
    assert_eq!(owner.worker.as_mut().unwrap().close(), first);
    owner.poll();
    assert!(!matches!(lease.progress(), Phase::Ended(_)));
    control.acknowledge_stop(Ok(()));
    wait(|| matches!(owner.poll(), Phase::Ended(_)));
    assert!(matches!(lease.progress(), Phase::Ended(Err(_))));
}

#[test]
fn stale_output_after_final_close_cannot_change_the_published_completion_result() {
    let lease = room();
    let avcc = description();
    let mut sink = transport::Sink::new(lease.clone(), lease.0.screen.capture_revision().unwrap());
    sink.push(output(&avcc, lease.origin(), 1, 2_000_000, true))
        .unwrap();
    lease.request_close();
    assert_eq!(lease.progress(), Phase::Ended(Ok(())));
    assert!(
        sink.push(output(&avcc, lease.origin(), 1, 2_100_000, false))
            .is_err()
    );
    assert_eq!(lease.progress(), Phase::Ended(Ok(())));
    assert_eq!(lease.0.lock().fault, None);
    assert!(!lease.0.screen.state().active);
}
