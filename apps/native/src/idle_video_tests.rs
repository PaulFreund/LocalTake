use super::*;
use localtake_native_core::live::Camera;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;
fn spec(factory: Option<video_source::LiveFactory>) -> Spec {
    Spec::Video {
        #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
        device_id: None,
        source: Arc::new(|_, _, _| panic!("idle cannot open a recording source")),
        live_source: factory,
        settings: |_| video_source::live_settings(),
        label: "Synthetic consented camera".into(),
    }
}
async fn running(idle: &mut IdleVideo, camera: &Camera) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while idle
            .source
            .as_ref()
            .is_none_or(|(_, s)| *s.borrow() != video_source::State::Running)
        {
            let open = idle.changed().await;
            idle.advance(camera, open).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn idle_camera_consent_errors_and_first_camera_have_no_automatic_open_or_retry_loop() {
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let factory: video_source::LiveFactory = Arc::new(move |_| {
        calls.fetch_add(1, Ordering::AcqRel);
        Err(video_source::Error::Unavailable)
    });
    let second: video_source::LiveFactory = Arc::new(|_| panic!("only first camera may be live"));
    let mut idle = IdleVideo::new(&[spec(Some(factory)), spec(Some(second.clone()))], None);
    let camera = Camera::default();
    let origin = Instant::now();
    idle.reconcile(origin, &camera, || true).await;
    assert_eq!(count.load(Ordering::Acquire), 0);
    camera.set_enabled(true);
    idle.reconcile(origin, &camera, || true).await;
    assert!(!camera.state().error.is_empty());
    for _ in 0..4 {
        idle.reconcile(origin, &camera, || true).await;
    }
    assert_eq!(count.load(Ordering::Acquire), 1);
    camera.set_enabled(false);
    camera.set_enabled(true);
    idle.reconcile(origin, &camera, || true).await;
    assert_eq!(count.load(Ordering::Acquire), 2);
    idle.reconcile(origin, &camera, || false).await;
    assert!(idle.attempted.is_none());
    // Only the chosen live camera (the spec with a live factory) is ever
    // opened, also when it is not the first; without one, nothing opens.
    let mut unsupported = IdleVideo::new(&[spec(None), spec(None)], None);
    unsupported.reconcile(origin, &camera, || true).await;
    assert!(unsupported.source.is_none() && unsupported.factory.is_none());
    let opened = Arc::new(AtomicUsize::new(0));
    let o = opened.clone();
    let chosen: video_source::LiveFactory = Arc::new(move |_| {
        o.fetch_add(1, Ordering::AcqRel);
        Err(video_source::Error::Unavailable)
    });
    let mut second_live = IdleVideo::new(&[spec(None), spec(Some(chosen))], None);
    camera.set_enabled(false);
    camera.set_enabled(true);
    second_live.reconcile(origin, &camera, || true).await;
    assert_eq!(opened.load(Ordering::Acquire), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn idle_camera_cancelled_join_blocks_replacement_and_prepare_until_actual_source_return() {
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let starts = Arc::new(AtomicUsize::new(0));
    let stops = Arc::new(AtomicUsize::new(0));
    let (g, a, b) = (gate.clone(), starts.clone(), stops.clone());
    let factory: video_source::LiveFactory = Arc::new(move |origin| {
        let (g, a, b) = (g.clone(), a.clone(), b.clone());
        video_source::Source::spawn_live(origin, video_source::live_settings(), move |control| {
            a.fetch_add(1, Ordering::AcqRel);
            control.prepared();
            if control.wait_capture().is_some() {
                control.wait_until(Instant::now() + Duration::from_secs(3600));
            }
            let mut release = g.0.lock().unwrap();
            while !*release {
                release = g.1.wait(release).unwrap();
            }
            b.fetch_add(1, Ordering::AcqRel);
            Ok(())
        })
    });
    let camera = Camera::default();
    camera.set_enabled(true);
    let origin = Instant::now();
    let mut idle = IdleVideo::new(&[spec(Some(factory))], None);
    idle.reconcile(origin, &camera, || true).await;
    running(&mut idle, &camera).await;
    camera.set_enabled(false);
    let paused = tokio::time::timeout(
        Duration::from_millis(15),
        idle.reconcile(origin, &camera, || true),
    )
    .await
    .is_err();
    camera.set_enabled(true);
    let resumed = tokio::time::timeout(
        Duration::from_millis(15),
        idle.reconcile(origin, &camera, || true),
    )
    .await
    .is_err();
    let preparing = tokio::time::timeout(
        Duration::from_millis(15),
        idle.reconcile(origin, &camera, || false),
    )
    .await
    .is_err();
    let before = (
        starts.load(Ordering::Acquire),
        stops.load(Ordering::Acquire),
        idle.source.is_some(),
        idle.worker.is_some(),
    );
    // Release before assertions so a failure cannot strand the joining Drop.
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    idle.reconcile(origin, &camera, || false).await;
    assert!(paused && resumed && preparing);
    assert_eq!(before, (1, 0, true, true));
    assert_eq!(stops.load(Ordering::Acquire), 1);
    assert!(idle.source.is_none() && idle.worker.is_none());
    idle.reconcile(origin, &camera, || true).await;
    running(&mut idle, &camera).await;
    assert_eq!(starts.load(Ordering::Acquire), 2);
    idle.close().await;
    assert_eq!(stops.load(Ordering::Acquire), 2);
    idle.close().await;
}

#[tokio::test(flavor = "current_thread")]
async fn idle_camera_provider_failure_reopens_a_bounded_number_of_times_then_retains_error() {
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let factory: video_source::LiveFactory = Arc::new(move |origin| {
        calls.fetch_add(1, Ordering::AcqRel);
        video_source::Source::spawn_live(origin, video_source::live_settings(), move |control| {
            control.prepared();
            if control.wait_capture().is_some() {
                return Err(video_source::Error::Timestamp);
            }
            Ok(())
        })
    });
    let camera = Camera::default();
    camera.set_enabled(true);
    let origin = Instant::now();
    let mut idle = IdleVideo::new(&[spec(Some(factory))], None);
    // Paul, 02.12.: an ended capture is reopened like "Kamera aus/an", at most
    // three times a minute; afterwards the failure stays until an explicit retry.
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            idle.reconcile(origin, &camera, || true).await;
            if idle.source.is_none() {
                break;
            }
            while idle.source.is_some() {
                let open = idle.changed().await;
                idle.advance(&camera, open).await;
            }
        }
    })
    .await
    .unwrap();
    assert!(idle.worker.is_none());
    assert!(!camera.state().active && !camera.state().error.is_empty());
    assert_eq!(count.load(Ordering::Acquire), 4);
    idle.reconcile(origin, &camera, || true).await;
    assert_eq!(count.load(Ordering::Acquire), 4);
}

#[tokio::test(flavor = "current_thread")]
async fn idle_camera_withdrawal_or_shutdown_during_join_cannot_reopen_from_stale_eligibility() {
    for reason in 0..3 {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let count = Arc::new(AtomicUsize::new(0));
        let (stopped, mut observation) = watch::channel(false);
        let (g, c) = (gate.clone(), count.clone());
        let factory: video_source::LiveFactory = Arc::new(move |origin| {
            let (g, c, stopped) = (g.clone(), c.clone(), stopped.clone());
            video_source::Source::spawn_live(
                origin,
                video_source::live_settings(),
                move |control| {
                    c.fetch_add(1, Ordering::AcqRel);
                    control.prepared();
                    if control.wait_capture().is_some() {
                        control.wait_until(Instant::now() + Duration::from_secs(3600));
                    }
                    stopped.send_replace(true);
                    let mut release = g.0.lock().unwrap();
                    while !*release {
                        release = g.1.wait(release).unwrap();
                    }
                    Ok(())
                },
            )
        });
        let camera = Camera::default();
        let (shutdown, closing) = watch::channel(false);
        let (sender, commands) = tokio::sync::mpsc::channel::<()>(1);
        let mut sender = Some(sender);
        camera.set_enabled(true);
        let origin = Instant::now();
        let mut idle = IdleVideo::new(&[spec(Some(factory))], None);
        idle.reconcile(origin, &camera, || true).await;
        running(&mut idle, &camera).await;
        camera.set_enabled(false);
        camera.set_enabled(true);
        let outcome = tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(
                idle.reconcile(origin, &camera, || !*closing.borrow()
                    && !commands.is_closed()),
                async {
                    observation.wait_for(|stopped| *stopped).await.unwrap();
                    match reason {
                        0 => camera.set_enabled(false),
                        1 => {
                            shutdown.send_replace(true);
                        }
                        _ => {
                            sender.take();
                        }
                    }
                    *gate.0.lock().unwrap() = true;
                    gate.1.notify_all();
                }
            );
        })
        .await;
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        let reopened = idle.source.is_some();
        let attempted = idle.attempted;
        idle.close().await;
        assert!(outcome.is_ok());
        assert!(!reopened);
        assert!(attempted.is_none());
        assert_eq!(count.load(Ordering::Acquire), 1);
    }
}

fn local_factory(count: Arc<AtomicUsize>) -> video_source::LiveFactory {
    Arc::new(move |origin| {
        count.fetch_add(1, Ordering::AcqRel);
        video_source::Source::spawn_live(origin, video_source::live_settings(), move |control| {
            control.prepared();
            if let Some(video_source::CaptureStart::Live(at)) = control.wait_capture() {
                let mut timeline = video_source::Timeline::live(at, control.settings)?;
                timeline.push(
                    &control,
                    at,
                    vec![128; control.settings.frame_bytes().unwrap()],
                )?;
                control.wait_until(Instant::now() + Duration::from_secs(3600));
            }
            Ok(())
        })
    })
}
#[tokio::test(flavor = "current_thread")]
async fn local_preview_without_live_has_no_encoder_capability_or_original_and_closes_on_pause() {
    let count = Arc::new(AtomicUsize::new(0));
    let hub = preview::Hub::new();
    let camera = Camera::default();
    let origin = Instant::now();
    let mut idle = IdleVideo::new(
        &[spec(Some(local_factory(count.clone())))],
        Some(hub.clone()),
    );
    idle.reconcile(origin, &camera, || true).await;
    assert_eq!(count.load(Ordering::Acquire), 0);
    hub.set_idle_allowed(true);
    idle.reconcile(origin, &camera, || true).await;
    running(&mut idle, &camera).await;
    tokio::time::timeout(Duration::from_secs(2), async {
        while hub.snapshot().frame.is_none() {
            hub.changed().await;
        }
    })
    .await
    .unwrap();
    assert!(idle.worker.is_none());
    assert_eq!(camera.state(), Default::default());
    hub.set_enabled(false);
    idle.reconcile(origin, &camera, || true).await;
    assert!(idle.source.is_none());
    assert!(hub.snapshot().frame.is_none());
    hub.set_enabled(true);
    idle.reconcile(origin, &camera, || true).await;
    running(&mut idle, &camera).await;
    assert_eq!(count.load(Ordering::Acquire), 2);
    assert!(idle.worker.is_none());
    hub.shutdown();
    idle.reconcile(origin, &camera, || true).await;
    assert!(idle.source.is_none());
}
#[tokio::test(flavor = "current_thread")]
async fn local_preview_and_live_share_one_source_and_live_failure_preserves_local_view() {
    let count = Arc::new(AtomicUsize::new(0));
    let hub = preview::Hub::new();
    hub.set_idle_allowed(true);
    let camera = Camera::default();
    camera.set_enabled(true);
    let origin = Instant::now();
    let mut idle = IdleVideo::new(
        &[spec(Some(local_factory(count.clone())))],
        Some(hub.clone()),
    );
    idle.reconcile(origin, &camera, || true).await;
    running(&mut idle, &camera).await;
    tokio::time::timeout(Duration::from_secs(2), async {
        while hub.snapshot().frame.is_none() {
            hub.changed().await;
        }
    })
    .await
    .unwrap();
    assert!(idle.worker.is_some());
    assert_eq!(count.load(Ordering::Acquire), 1);
    // Live encodes its first picture at once; let that publication settle
    // so the failure below hits the publishing encoder, not its setup.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !camera.state().active && camera.state().error.is_empty() {
        assert!(Instant::now() < deadline, "live publication deadline");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let revision = camera.capture_revision().unwrap();
    camera.failed(revision, "synthetic encoder failure");
    idle.reconcile(origin, &camera, || true).await;
    assert!(idle.source.is_some());
    assert!(idle.worker.is_none());
    assert_eq!(count.load(Ordering::Acquire), 1);
    assert!(hub.snapshot().frame.is_some());
    assert!(!camera.state().error.is_empty());
    for _ in 0..3 {
        idle.reconcile(origin, &camera, || true).await;
    }
    assert_eq!(count.load(Ordering::Acquire), 1);
    camera.set_enabled(false);
    idle.reconcile(origin, &camera, || true).await;
    running(&mut idle, &camera).await;
    assert!(idle.worker.is_none());
    assert_eq!(count.load(Ordering::Acquire), 2);
    hub.set_idle_allowed(false);
    idle.reconcile(origin, &camera, || true).await;
    assert!(idle.source.is_none());
}
#[tokio::test(flavor = "current_thread")]
async fn local_preview_source_failure_is_visible_without_live_or_automatic_reopen() {
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    let factory: video_source::LiveFactory = Arc::new(move |_| {
        c.fetch_add(1, Ordering::AcqRel);
        Err(video_source::Error::Unavailable)
    });
    let hub = preview::Hub::new();
    let camera = Camera::default();
    let origin = Instant::now();
    hub.set_idle_allowed(true);
    let mut idle = IdleVideo::new(&[spec(Some(factory))], Some(hub.clone()));
    for _ in 0..3 {
        idle.reconcile(origin, &camera, || true).await;
    }
    assert_eq!(count.load(Ordering::Acquire), 1);
    assert!(!hub.snapshot().error.is_empty());
    assert_eq!(camera.state(), Default::default());
    hub.set_enabled(false);
    hub.set_enabled(true);
    idle.reconcile(origin, &camera, || true).await;
    assert_eq!(count.load(Ordering::Acquire), 2);
    assert!(idle.source.is_none());
}
#[tokio::test(flavor = "current_thread")]
async fn local_preview_withdrawal_shutdown_or_channel_close_during_actual_join_cannot_reopen() {
    for reason in 0..4 {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let count = Arc::new(AtomicUsize::new(0));
        let (stopped, mut observation) = watch::channel(false);
        let (g, c) = (gate.clone(), count.clone());
        let factory: video_source::LiveFactory = Arc::new(move |origin| {
            let (g, c, stopped) = (g.clone(), c.clone(), stopped.clone());
            video_source::Source::spawn_live(
                origin,
                video_source::live_settings(),
                move |control| {
                    c.fetch_add(1, Ordering::AcqRel);
                    control.prepared();
                    if control.wait_capture().is_some() {
                        control.wait_until(Instant::now() + Duration::from_secs(3600));
                    }
                    stopped.send_replace(true);
                    let mut release = g.0.lock().unwrap();
                    while !*release {
                        release = g.1.wait(release).unwrap();
                    }
                    Ok(())
                },
            )
        });
        let hub = preview::Hub::new();
        hub.set_idle_allowed(true);
        let camera = Camera::default();
        let origin = Instant::now();
        let mut idle = IdleVideo::new(&[spec(Some(factory))], Some(hub.clone()));
        idle.reconcile(origin, &camera, || true).await;
        running(&mut idle, &camera).await;
        hub.set_enabled(false);
        hub.set_enabled(true);
        let (shutdown, closing) = watch::channel(false);
        let (sender, commands) = tokio::sync::mpsc::channel::<()>(1);
        let mut sender = Some(sender);
        let result = tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(
                idle.reconcile(origin, &camera, || !*closing.borrow()
                    && !commands.is_closed()),
                async {
                    observation.wait_for(|s| *s).await.unwrap();
                    match reason {
                        0 => hub.set_idle_allowed(false),
                        1 => hub.set_enabled(false),
                        2 => {
                            shutdown.send_replace(true);
                        }
                        _ => {
                            sender.take();
                        }
                    }
                    *gate.0.lock().unwrap() = true;
                    gate.1.notify_all();
                }
            );
        })
        .await;
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        let reopened = idle.source.is_some();
        idle.close().await;
        assert!(result.is_ok());
        assert!(!reopened);
        assert_eq!(count.load(Ordering::Acquire), 1);
        assert!(idle.attempted.is_none());
    }
}
