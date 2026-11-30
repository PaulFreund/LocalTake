use super::*;
use std::sync::atomic::AtomicUsize;

fn format() -> audio_source::Format {
    audio_source::Format::parse(&[3, 0, 1, 0, 128, 187, 0, 0, 0, 238, 2, 0, 4, 0, 32, 0, 0, 0])
        .unwrap()
}
// Synthetic devices only: a gray frame and a constant -6 dBFS signal.
fn camera(alive: Arc<AtomicUsize>, opened: Arc<AtomicUsize>) -> video_source::LiveFactory {
    Arc::new(move |origin| {
        let alive = alive.clone();
        alive.fetch_add(1, Ordering::AcqRel);
        opened.fetch_add(1, Ordering::AcqRel);
        video_source::Source::spawn_live(origin, video_source::live_settings(), move |control| {
            control.prepared();
            if let Some(video_source::CaptureStart::Live(at)) = control.wait_capture() {
                let mut timeline = video_source::Timeline::live(at, control.settings)?;
                timeline.push(&control, at, vec![128; control.settings.frame_bytes().unwrap()])?;
                control.wait_until(Instant::now() + Duration::from_secs(3600));
            }
            alive.fetch_sub(1, Ordering::AcqRel);
            Ok(())
        })
    })
}
fn microphone(alive: Arc<AtomicUsize>, opened: Arc<AtomicUsize>) -> audio_source::LiveFactory {
    Arc::new(move |origin| {
        let alive = alive.clone();
        alive.fetch_add(1, Ordering::AcqRel);
        opened.fetch_add(1, Ordering::AcqRel);
        audio_source::Source::spawn_live(origin, move |control| {
            control.prepared(format())?;
            if let Some(audio_source::CaptureStart::Live(observer)) = control.wait_capture() {
                control.running()?;
                let mut at = 0;
                loop {
                    observer.samples(format().settings(), at, &[0.5; 96]);
                    at += 48;
                    if !control.wait_until(Instant::now() + Duration::from_millis(10)) {
                        break;
                    }
                }
            }
            alive.fetch_sub(1, Ordering::AcqRel);
            Ok(())
        })
    })
}

fn until(what: &str, check: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn lobby_check_shows_picture_and_level_then_releases_both_devices_before_room_entry() {
    let (alive, opened) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let hub = preview::Hub::new();
    let (peak, live) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
    let (sender, receiver) = mpsc::unbounded_channel();
    let worker = {
        let (hub, peak, live) = (hub.clone(), peak.clone(), live.clone());
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(run(receiver, hub, slint::Weak::default(), peak, live));
        })
    };
    let want = |generation| {
        Message::Want(Some(Desired {
            generation,
            camera: vec![(camera(alive.clone(), opened.clone()), "Kamera 1".into())],
            microphone: Some(microphone(alive.clone(), opened.clone())),
        }))
    };
    sender.send(want(1)).ok().unwrap();
    until("picture", || hub.snapshot().frame.is_some());
    until("level", || f32::from_bits(peak.load(Ordering::Acquire)) >= 0.5);
    assert!(live.load(Ordering::Acquire));
    assert_eq!(alive.load(Ordering::Acquire), 2);
    assert_eq!(opened.load(Ordering::Acquire), 2);

    // Device change: a repeated generation keeps the open devices; a new one
    // releases both and reopens each exactly once.
    sender.send(want(1)).ok().unwrap();
    sender.send(want(2)).ok().unwrap();
    until("reopened", || opened.load(Ordering::Acquire) == 4 && alive.load(Ordering::Acquire) == 2);
    until("picture after change", || hub.snapshot().frame.is_some());
    peak.store(0, Ordering::Release);
    until("level after change", || f32::from_bits(peak.load(Ordering::Acquire)) >= 0.5);

    // Room entry: the continuation runs only after both device threads ended.
    let (done, entered) = std::sync::mpsc::channel();
    let seen = alive.clone();
    sender
        .send(Message::Stop(Box::new(move || {
            done.send(seen.load(Ordering::Acquire)).unwrap();
        })))
        .ok()
        .unwrap();
    assert_eq!(entered.recv_timeout(Duration::from_secs(5)).unwrap(), 0);
    assert!(hub.snapshot().frame.is_none());

    // Nothing chosen: nothing is opened.
    sender.send(Message::Want(None)).ok().unwrap();
    sender.send(Message::Shutdown).ok().unwrap();
    worker.join().unwrap();
    assert_eq!(alive.load(Ordering::Acquire), 0);
}

#[test]
fn meter_shows_signal_and_reports_only_a_dead_input_as_silent() {
    // -6 dBFS speech peak: about 90 % at once.
    let (shown, silent) = meter_step(0.5, 0.0, 0, true);
    assert!((shown - 0.9).abs() < 0.01 && silent == 0);
    // Release is gradual, not a jump to zero.
    let (decayed, _) = meter_step(0.0, shown, 0, true);
    assert!(decayed > 0.7 && decayed < shown);
    // A quiet room at -50 dBFS is a signal, never "silent".
    let mut quiet = 0;
    for _ in 0..400 {
        quiet = meter_step(0.003, 0.0, quiet, true).1;
    }
    assert_eq!(quiet, 0);
    // Digital silence for about 5 s marks a muted or dead input.
    let (mut level, mut ticks) = (shown, 0);
    for _ in 0..=SILENT_TICKS {
        (level, ticks) = meter_step(0.0, level, ticks, true);
    }
    assert!(ticks > SILENT_TICKS && level == 0.0);
    // Any signal clears it at once; a closed microphone is never "silent".
    assert_eq!(meter_step(0.2, level, ticks, true).1, 0);
    assert_eq!(meter_step(0.0, 0.0, ticks, false).1, 0);
}