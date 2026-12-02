use super::*;
use std::time::Duration;
#[test]
fn idle_observer_cannot_admit_old_source_frames_after_fast_pause_resume() {
    let camera = Camera::default();
    camera.set_enabled(true);
    let s = settings(320, 180);
    let bytes = vec![128; s.frame_bytes().unwrap()];
    let m = mailbox(s, camera.clone());
    let old_revision = camera.capture_revision().unwrap();
    let observer = Input { mailbox: m.clone() }.views_at_revision(old_revision, None);
    observer.frame(s, Color::Unknown, 1, &bytes);
    assert!(m.queue.lock().unwrap().latest.is_some());
    camera.set_enabled(false);
    camera.set_enabled(true);
    m.queue.lock().unwrap().latest = None;
    observer.frame(s, Color::Unknown, 100_000, &bytes);
    assert!(m.queue.lock().unwrap().latest.is_none());
    Input { mailbox: m.clone() }.frame(s, 200_000, &bytes);
    assert_eq!(
        m.queue.lock().unwrap().latest.as_ref().unwrap().revision,
        camera.capture_revision().unwrap()
    );
}
#[test]
fn panicking_live_worker_retires_current_output_without_clobbering_newer_consent() {
    for stale in [false, true] {
        let camera = Camera::default();
        camera.set_enabled(true);
        let m = mailbox(settings(320, 180), camera.clone());
        m.queue.lock().unwrap().revision = camera.capture_revision();
        if stale {
            camera.set_enabled(false);
            camera.set_enabled(true);
        }
        let owner = m.clone();
        assert!(
            std::thread::spawn(move || {
                let _retire = Retire(owner);
                panic!("synthetic encoder panic");
            })
            .join()
            .is_err()
        );
        assert!(m.queue.lock().unwrap().closed);
        assert_eq!(camera.state().error.is_empty(), stale);
    }
}
pub(crate) fn held_worker(camera: Camera) -> (Worker, Arc<(Mutex<bool>, Condvar)>) {
    let m = mailbox(settings(320, 180), camera);
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let held = gate.clone();
    let owner = m.clone();
    let thread = std::thread::spawn(move || {
        let _retire = Retire(owner);
        let mut done = held.0.lock().unwrap();
        while !*done {
            done = held.1.wait(done).unwrap();
        }
    });
    (
        Worker {
            mailbox: m,
            thread: Some(thread),
            joining: None,
            joined: Arc::new((Mutex::new(None), Condvar::new())),
        },
        gate,
    )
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
fn mailbox(input: Settings, camera: Camera) -> Arc<Mailbox> {
    Arc::new(Mailbox {
        queue: Mutex::new(Queue {
            closed: false,
            reset: false,
            revision: None,
            failed_revision: None,
            anchor: 0,
            next_us: 0,
            latest: None,
            stop: None,
            held: None,
        }),
        wake: Condvar::new(),
        steps: steps(input, false).unwrap(),
        level: std::sync::atomic::AtomicUsize::new(0),
        input,
        camera: (*camera).clone(),
        screen_origin: None,
        label: "Live-Kamera",
        packets: Mutex::new(Vec::new()),
    })
}
#[test]
fn screen_hold_is_small_on_room_clock_and_cannot_reuse_paused_revision() {
    let screen = Screen::default();
    let camera = Camera::default();
    screen.set_enabled(true);
    let settings = settings(1280, 720);
    let mut m = Arc::try_unwrap(mailbox(settings, camera.clone()))
        .ok()
        .unwrap();
    m.camera = (*screen).clone();
    m.screen_origin = Some(Instant::now() - Duration::from_millis(650));
    m.label = "Live-Screen";
    let m = Arc::new(m);
    let input = Input { mailbox: m.clone() };
    let old = screen.capture_revision().unwrap();
    input.frame_at_revision(
        settings,
        1,
        &vec![128; settings.frame_bytes().unwrap()],
        Some(old),
    );
    assert!(matches!(m.next(), Some(None)));
    let first = m.next().unwrap().unwrap();
    assert_eq!(first.bytes.len(), 345600);
    assert!(first.at_us >= 650000 && first.at_us < 1000000);
    m.queue.lock().unwrap().held.as_mut().unwrap().at_us = 1;
    let held = m.next().unwrap().unwrap();
    assert!(held.at_us >= first.at_us && held.bytes == first.bytes);
    assert!(!camera.state().allowed);
    screen.set_enabled(false);
    screen.set_enabled(true);
    assert!(matches!(m.next(), Some(None)));
    input.frame_at_revision(
        settings,
        2,
        &vec![128; settings.frame_bytes().unwrap()],
        Some(old),
    );
    assert!(m.queue.lock().unwrap().latest.is_none());
    assert!(m.queue.lock().unwrap().held.is_none());
    input.close();
    assert!(m.next().is_none());
}
#[test]
fn profile_and_nv12_subsampling_bound_pixels_preserve_uv_pairs_and_leave_originals_untouched() {
    let input = settings(1280, 720);
    let output = profile(input).unwrap();
    assert_eq!(
        (output.width, output.height, output.rate_num, output.bitrate),
        (640, 360, 30, 750_000)
    );
    let mut bytes = vec![0; input.frame_bytes().unwrap()];
    for y in 0..720 {
        for x in 0..1280 {
            bytes[y * 1280 + x] = ((x + 3 * y) % 251) as u8;
        }
    }
    for y in 0..360 {
        for x in 0..640 {
            let n = 1280 * 720 + y * 1280 + x * 2;
            bytes[n] = (x % 251) as u8;
            bytes[n + 1] = (y % 251) as u8;
        }
    }
    let saved = bytes.clone();
    let small = resize(input, output, &bytes).unwrap();
    assert_eq!(small.len(), 345600);
    for y in 0..360 {
        for x in 0..640 {
            assert_eq!(small[y * 640 + x], saved[y * 2 * 1280 + x * 2]);
        }
    }
    for y in 0..180 {
        for x in 0..320 {
            let n = 640 * 360 + y * 640 + x * 2;
            assert_eq!(small[n], (x * 2 % 251) as u8);
            assert_eq!(small[n + 1], (y * 2 % 251) as u8);
        }
    }
    assert_eq!(bytes, saved);
    assert!(resize(input, output, &bytes[..bytes.len() - 1]).is_none());
    for (w, h, ow, oh) in [
        (320, 180, 320, 180),
        (640, 480, 480, 360),
        (400, 800, 180, 360),
        (3840, 2160, 640, 360),
    ] {
        let p = profile(settings(w, h)).unwrap();
        assert_eq!((p.width, p.height), (ow, oh));
        assert!(p.frame_bytes().unwrap() <= 345600);
    }
    assert!(profile(settings(31, 32)).is_err());
}
#[test]
fn thirty_fps_latest_only_and_pause_busy_close_never_queue_original_sized_images() {
    let camera = Camera::default();
    camera.set_enabled(true);
    let settings = settings(1280, 720);
    let bytes = vec![128; settings.frame_bytes().unwrap()];
    let m = mailbox(settings, camera.clone());
    let input = Input { mailbox: m.clone() };
    let mut admitted = vec![];
    // A 60 fps source is thinned to 30 on the grid.
    for index in 0..60u64 {
        input.frame(settings, index * 1_000_000 / 60, &bytes);
        let q = m.queue.lock().unwrap();
        let frame = q.latest.as_ref().unwrap();
        assert_eq!(frame.bytes.len(), 345600);
        if admitted.last() != Some(&frame.at_us) {
            admitted.push(frame.at_us);
        }
    }
    assert_eq!(admitted.len(), 30);
    assert_eq!(admitted[0], 0);
    assert_eq!(*admitted.last().unwrap(), 966666);
    {
        let _busy = m.queue.lock().unwrap();
        input.frame(settings, 1_000_000, &bytes);
    }
    camera.set_enabled(false);
    input.frame(settings, 1_033_333, &bytes);
    assert!(m.queue.lock().unwrap().latest.is_none());
    camera.set_enabled(true);
    input.frame(settings, 1_066_666, &bytes);
    assert_eq!(
        m.queue.lock().unwrap().latest.as_ref().unwrap().at_us,
        1_066_666
    );
    input.close();
    input.frame(settings, 1_133_333, &bytes);
    assert!(m.queue.lock().unwrap().latest.is_none());
}
#[tokio::test(flavor = "current_thread")]
async fn cancelled_close_retires_publication_before_a_held_real_thread_join() {
    let camera = Camera::default();
    camera.set_enabled(true);
    let mut source = camera
        .source(&[
            1, 66, 0xe0, 31, 0xff, 0xe1, 0, 4, 0x67, 66, 0xe0, 31, 1, 0, 2, 0x68, 1,
        ])
        .unwrap();
    source.frame(1, true, &[0, 0, 0, 2, 0x65, 1]);
    assert!(camera.state().active);
    let m = mailbox(settings(320, 180), camera.clone());
    m.queue.lock().unwrap().stop = Some(source.stopper());
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let held = gate.clone();
    let thread = std::thread::spawn(move || {
        let _source = source;
        let mut done = held.0.lock().unwrap();
        while !*done {
            done = held.1.wait(done).unwrap();
        }
    });
    let mut worker = Worker {
        mailbox: m,
        thread: Some(thread),
        joining: None,
        joined: Arc::new((Mutex::new(None), Condvar::new())),
    };
    let waiting = tokio::time::timeout(Duration::from_millis(10), worker.close())
        .await
        .is_err();
    let inactive = !camera.state().active;
    let unjoined = worker.joined.0.lock().unwrap().is_none();
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    worker.close().await;
    assert!(waiting);
    assert!(inactive);
    assert!(unjoined);
    assert_eq!(*worker.joined.0.lock().unwrap(), Some(true));
}
#[test]
fn a_jittery_thirty_fps_camera_keeps_every_picture_on_the_grid() {
    let camera = Camera::default();
    camera.set_enabled(true);
    let settings = settings(320, 180);
    let bytes = vec![128; settings.frame_bytes().unwrap()];
    let m = mailbox(settings, camera.clone());
    let input = Input { mailbox: m.clone() };
    let mut admitted = 0;
    let mut last = None;
    for index in 0..90u64 {
        // Up to 5 ms early or late around each 33.3 ms slot.
        let jitter = [0i64, -5_000, 4_000, -3_000, 5_000][index as usize % 5];
        let at = (index * 1_000_000 / 30) as i64 + 10_000 + jitter;
        input.frame(settings, at as u64, &bytes);
        let at_us = m.queue.lock().unwrap().latest.as_ref().map(|f| f.at_us);
        if at_us != last {
            admitted += 1;
            last = at_us;
        }
    }
    assert_eq!(admitted, 90);
}