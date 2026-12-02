//! Same production queue/driver/native-dispatch branch with a !Send fake codec.
use super::*;
use codec::Test;
struct Release(Test);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.hold_push(false);
        self.0.hold_drop(false);
    }
}
fn settings(width: u32, height: u32) -> Settings {
    Settings {
        width,
        height,
        rate_num: 30,
        rate_den: 1,
        bitrate: 8_000_000,
    }
}
fn close(mut worker: Worker) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(worker.close());
}
#[test]
fn screen_uses_small_sdr_output_room_time_and_periodic_keyframes_for_static_input() {
    let screen = Screen::default();
    screen.set_enabled(true);
    let source = settings(3840, 2160);
    let origin = Instant::now();
    let codec = Test::default();
    let (worker, input) =
        Worker::spawn_screen_test(screen.clone(), source, origin, codec.clone()).unwrap();
    let _release = Release(codec.clone());
    input.frame(
        source,
        9_007_199_254_740_993,
        &vec![128; source.frame_bytes().unwrap()],
    );
    codec.wait(|p| p.key_requests >= 1);
    let p = codec.snapshot();
    assert!(p.screen);
    assert_eq!(p.settings, Some((1280, 720, 15, 1, 2_500_000)));
    assert!(p.frames.len() >= 5);
    assert!(
        p.frames
            .iter()
            .all(|(at, _, bytes)| *at < 10_000_000 && *bytes == 1_382_400)
    );
    assert!(p.frames.windows(2).all(|x| x[0].0 < x[1].0));
    assert!(p.frames.iter().filter(|(_, key, _)| *key).count() >= 2);
    {
        let q = input.mailbox.queue.lock().unwrap();
        assert_eq!(q.held.as_ref().unwrap().bytes.len(), 1_382_400);
        assert!(q.latest.as_ref().is_none_or(|f| f.bytes.len() == 1_382_400));
    }
    assert!(screen.state().active);
    close(worker);
    assert!(!screen.state().active);
    assert_eq!(codec.snapshot().created, codec.snapshot().drops);
}
#[test]
fn live_rate_follows_the_link_estimate_within_bounds_and_splits_camera_and_screen() {
    // No estimate (no peer yet): the profile rates, unchanged.
    assert_eq!(live_bitrate(None, false, false), 750_000);
    assert_eq!(live_bitrate(None, true, true), 2_500_000);
    // One feed alone: estimate minus audio, with headroom.
    assert_eq!(live_bitrate(Some(1_080_000), false, false), 850_000);
    assert_eq!(live_bitrate(Some(2_080_000), true, false), 1_700_000);
    // Both: the screen (text) takes 65 %, the camera 35 %.
    assert_eq!(live_bitrate(Some(2_080_000), true, true), 1_105_000);
    assert_eq!(live_bitrate(Some(2_080_000), false, true), 595_000);
    // Bad links hit the floors, good links the ceilings.
    assert_eq!(live_bitrate(Some(150_000), false, false), 150_000);
    assert_eq!(live_bitrate(Some(150_000), true, true), 300_000);
    assert_eq!(live_bitrate(Some(20_000_000), false, false), 1_200_000);
    assert_eq!(live_bitrate(Some(20_000_000), true, false), 4_000_000);
}
#[test]
fn running_screen_encoder_follows_a_reported_link_estimate() {
    let screen = Screen::default();
    screen.set_enabled(true);
    let source = settings(1280, 720);
    let codec = Test::default();
    let (worker, input) =
        Worker::spawn_screen_test(screen.clone(), source, Instant::now(), codec.clone()).unwrap();
    let _release = Release(codec.clone());
    input.frame(source, 1, &vec![128; source.frame_bytes().unwrap()]);
    codec.wait(|p| p.frames.len() >= 1);
    // Created at the profile rate: no link had reported yet.
    assert_eq!(codec.snapshot().settings.unwrap().4, 2_500_000);
    screen.report_target(uuid::Uuid::new_v4(), 1_000_000);
    // The held picture repeats every 500 ms; within about a second the
    // encoder is asked for its share of 1 Mbit/s.
    codec.wait(|p| !p.bitrates.is_empty());
    let asked = *codec.snapshot().bitrates.last().unwrap();
    assert!(
        [
            live_bitrate(Some(1_000_000), true, false),
            live_bitrate(Some(1_000_000), true, true)
        ]
        .contains(&asked),
        "{asked}"
    );
    close(worker);
    assert_eq!(codec.snapshot().created, codec.snapshot().drops);
}
/// Regression for B33: the synthetic codec accepted a 1080p screen profile
/// the real Windows encoder refused. The real encoder must accept every live
/// profile, and the room must accept the configuration it writes.
#[cfg(windows)]
#[test]
fn real_windows_live_encoders_accept_the_profiles_and_the_room_accepts_their_config() {
    use super::super::video_encoder::windows::Encoder;
    // Every screen step up to 4K, and every camera step up to full HD.
    let screen_steps = steps(settings(3840, 2160), true).unwrap();
    assert_eq!(
        screen_steps.iter().map(|s| (s.output.width, s.output.height)).collect::<Vec<_>>(),
        vec![(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)]
    );
    for step in screen_steps {
        let mut encoder = Encoder::new_screen_live_srgb(step.output).unwrap();
        encoder.prime().unwrap();
        let live = Screen::default();
        live.set_enabled(true);
        assert!(
            live.source(encoder.description()).is_some(),
            "screen config refused at {}x{}",
            step.output.width,
            step.output.height
        );
    }
    let camera_steps = steps(settings(3840, 2160), false).unwrap();
    assert_eq!(
        camera_steps.iter().map(|s| (s.output.width, s.output.height)).collect::<Vec<_>>(),
        vec![(640, 360), (1280, 720), (1920, 1080)]
    );
    for camera_out in camera_steps.iter().map(|s| s.output) {
        let mut encoder = Encoder::new(camera_out).unwrap();
        encoder.prime().unwrap();
        // Live rate changes are accepted by the real encoder as well.
        encoder.set_bitrate(600_000).unwrap();
        let live = localtake_native_core::live::Camera::default();
        live.set_enabled(true);
        assert!(
            live.source(encoder.description()).is_some(),
            "camera config refused at {}x{}",
            camera_out.width,
            camera_out.height
        );
    }
}
#[test]
fn screen_steps_up_toward_the_source_and_drops_at_once() {
    let screen = Screen::default();
    screen.set_enabled(true);
    let source = Settings {
        width: 1920,
        height: 1080,
        rate_num: 30,
        rate_den: 1,
        bitrate: 8_000_000,
    };
    let codec = Test::default();
    let (worker, input) =
        Worker::spawn_screen_test(screen.clone(), source, Instant::now(), codec.clone()).unwrap();
    let _release = Release(codec.clone());
    let bytes = vec![128; source.frame_bytes().unwrap()];
    let link = uuid::Uuid::new_v4();
    let feed = |seconds: u64, bps: u64| {
        let end = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < end {
            screen.report_target(link, bps);
            input.frame(source, 1, &bytes);
            std::thread::sleep(Duration::from_millis(66));
        }
    };
    feed(1, 20_000_000);
    assert_eq!(codec.snapshot().settings.unwrap().0, 1280);
    // A good link for long enough: the next step, the source size.
    feed(8, 20_000_000);
    let p = codec.snapshot();
    assert_eq!((p.settings.unwrap().0, p.settings.unwrap().1), (1920, 1080));
    // The link collapses: back to the base step within about a second.
    feed(3, 600_000);
    let p = codec.snapshot();
    assert_eq!((p.settings.unwrap().0, p.settings.unwrap().1), (1280, 720));
    close(worker);
    assert_eq!(codec.snapshot().created, codec.snapshot().drops);
}
#[test]
fn camera_steps_to_720p_on_a_good_link_and_back_at_once_on_a_bad_one() {
    let camera = localtake_native_core::live::Camera::default();
    camera.set_enabled(true);
    let source = Settings {
        width: 1920,
        height: 1080,
        rate_num: 30,
        rate_den: 1,
        bitrate: 8_000_000,
    };
    let codec = Test::default();
    let (worker, input) = Worker::spawn_owned(
        (*camera).clone(),
        source,
        None,
        "Live-Kamera",
        codec::Factory::Test(codec.clone()),
    )
    .unwrap();
    let _release = Release(codec.clone());
    let bytes = vec![128; source.frame_bytes().unwrap()];
    let link = uuid::Uuid::new_v4();
    let start = Instant::now();
    let mut at = 1u64;
    let mut feed = |seconds: u64, bps: u64| {
        let end = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < end {
            camera.report_target(link, bps);
            at = start.elapsed().as_micros() as u64 + 1;
            input.frame(source, at, &bytes);
            std::thread::sleep(Duration::from_millis(66));
        }
    };
    // Base step first: 640x360.
    feed(1, 10_000_000);
    assert_eq!(codec.snapshot().settings.unwrap().0, 640);
    // A good link for long enough: a new encoder at 1280x720.
    feed(7, 10_000_000);
    let p = codec.snapshot();
    assert_eq!((p.settings.unwrap().0, p.settings.unwrap().1), (1280, 720));
    assert!(p.created >= 2);
    // The link collapses: back to 640x360 within about a second.
    let created = p.created;
    feed(3, 600_000);
    let p = codec.snapshot();
    assert_eq!((p.settings.unwrap().0, p.settings.unwrap().1), (640, 360));
    assert!(p.created > created);
    close(worker);
    assert_eq!(codec.snapshot().created, codec.snapshot().drops);
}
#[test]
fn a_blocked_old_encode_cannot_publish_or_rearm_after_fast_live_pause_resume() {
    let screen = Screen::default();
    screen.set_enabled(true);
    let source = settings(320, 180);
    let origin = Instant::now();
    let codec = Test::default();
    codec.hold_push(true);
    let (worker, input) =
        Worker::spawn_screen_test(screen.clone(), source, origin, codec.clone()).unwrap();
    let _release = Release(codec.clone());
    let bytes = vec![128; source.frame_bytes().unwrap()];
    let old = screen.capture_revision().unwrap();
    // The first picture is encoded at once (no wait for its successor).
    input.frame_at_revision(source, 1, &bytes, Some(old));
    codec.wait(|p| p.pushes >= 1);
    screen.set_enabled(false);
    screen.set_enabled(true);
    let fresh = screen.capture_revision().unwrap();
    assert_ne!(old, fresh);
    assert!(!screen.state().active);
    codec.hold_push(false);
    codec.wait(|p| p.drops == 1);
    assert!(!screen.state().active);
    input.frame_at_revision(source, 3, &bytes, Some(old));
    {
        let q = input.mailbox.queue.lock().unwrap();
        assert!(q.latest.is_none() && q.held.is_none());
    }
    assert_eq!(codec.snapshot().created, 1);
    input.frame_at_revision(source, 4, &bytes, Some(fresh));
    std::thread::sleep(Duration::from_millis(75));
    input.frame_at_revision(source, 5, &bytes, Some(fresh));
    codec.wait(|p| p.created == 2 && p.frames.len() >= 2);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !screen.state().active {
        assert!(Instant::now() < deadline, "fresh packet publication deadline");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(screen.state().active);
    close(worker);
    assert_eq!(codec.snapshot().created, codec.snapshot().drops);
}
#[test]
fn live_pictures_encode_at_once_on_a_seamless_timeline_and_publish_at_capture_time() {
    let screen = Screen::default();
    screen.set_enabled(true);
    let source = settings(320, 180);
    let origin = Instant::now();
    let codec = Test::default();
    let (worker, input) =
        Worker::spawn_screen_test(screen.clone(), source, origin, codec.clone()).unwrap();
    let _release = Release(codec.clone());
    let bytes = vec![128; source.frame_bytes().unwrap()];
    let revision = screen.capture_revision().unwrap();
    // Uneven intervals: the test codec refuses any gap or overlap in its
    // timeline, like the real encoders.
    for (n, pause) in [90u64, 70, 130, 80, 0].into_iter().enumerate() {
        input.frame_at_revision(source, n as u64, &bytes, Some(revision));
        // Encoded before the next picture exists.
        codec.wait(|p| p.frames.len() > n);
        std::thread::sleep(Duration::from_millis(pause));
    }
    // The synthetic codec records a picture just before handing its packet on.
    let deadline = Instant::now() + Duration::from_secs(5);
    while worker.packet_proof().len() < 5 {
        assert!(Instant::now() < deadline, "packet publication deadline");
        std::thread::sleep(Duration::from_millis(1));
    }
    let encoded: Vec<u64> = codec.snapshot().frames.iter().map(|f| f.0).collect();
    let published: Vec<u64> = worker.packet_proof().iter().map(|p| p.0).collect();
    assert_eq!(encoded.len(), 5);
    assert_eq!(published.len(), 5);
    assert_eq!(encoded[0], published[0]);
    assert!(published.windows(2).all(|w| w[1] > w[0]));
    // Capture intervals follow the real pauses (encoder timestamps lag them
    // by one interval estimate instead).
    let gaps: Vec<u64> = published.windows(2).map(|w| w[1] - w[0]).collect();
    for (gap, pause) in gaps.iter().zip([90u64, 70, 130, 80]) {
        assert!(*gap >= pause * 1000, "{gaps:?}");
    }
    assert!(screen.state().active);
    close(worker);
}
