use super::*;
use localtake_native_core::live_audio::Audio;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

fn spec(factory: Option<audio_source::LiveFactory>) -> Spec {
    Spec::Audio {
        #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
        device_id: None,
        source: Arc::new(|_| panic!("idle cannot open a recording source")),
        live_source: factory,
        label: "Synthetic consented microphone".into(),
    }
}
fn format() -> audio_source::Format {
    audio_source::Format::parse(&[3, 0, 1, 0, 128, 187, 0, 0, 0, 238, 2, 0, 4, 0, 32, 0, 0, 0])
        .unwrap()
}

#[test]
fn live_microphone_keeps_its_choice_when_original_mute_is_bound_again() {
    let make_spec = || {
        let mut selected = spec(Some(Arc::new(|_| Err(audio_source::Error::Unavailable))));
        if let Spec::Audio { device_id, .. } = &mut selected {
            *device_id = Some("synthetic microphone".into());
        }
        selected
    };
    let mute = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let selected = make_spec();
    let owner = IdleAudio::new(&[selected.clone().with_original_mute(mute.clone())]);
    assert!(owner.matches_selection(&[selected.with_original_mute(mute.clone())]));
    assert!(!owner.matches_selection(&[make_spec().with_original_mute(mute)]));
}
#[tokio::test(flavor = "current_thread")]
async fn paused_input_closes_after_the_original_reservation_retires() {
    let factory: audio_source::LiveFactory = Arc::new(|origin| {
        audio_source::Source::spawn_live(origin, move |control| {
            control.prepared(format())?;
            if let Some(audio_source::CaptureStart::Live(observer)) = control.wait_capture() {
                control.running()?;
                let settings = format().settings();
                let mut sample = 0u64;
                let origin = Instant::now();
                while control.wait_until(origin + Duration::from_millis(sample / 48)) {
                    observer.samples(settings, sample, &[0.1; 960]);
                    sample += 960;
                }
            }
            Ok(())
        })
    });
    let specs = [spec(Some(factory))];
    let audio = Audio::default();
    audio.set_enabled(true);
    let origin = Instant::now();
    let mut idle = IdleAudio::new(&specs);
    idle.reconcile(origin, &audio, || true).await;
    running(&mut idle, &audio).await;
    tokio::time::timeout(Duration::from_secs(3), async {
        while !audio.state().active {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let (_, plan, _, _) = crate::media_take::tests::plans();
    let (_, mut original) = idle.reserve_original(&specs, &plan, &audio).unwrap();
    audio.set_enabled(false);
    idle.reconcile(origin, &audio, || false).await;
    assert!(idle.source.is_some(), "original still owns the input");
    assert!(!audio.state().active);
    original.close().await.unwrap();
    drop(original);

    idle.reconcile(origin, &audio, || true).await;
    let still_open = idle.source.is_some();
    idle.close().await;
    assert!(!still_open, "room kept the paused input after the original ended");
}

async fn running(idle: &mut IdleAudio, audio: &Audio) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while idle
            .source
            .as_ref()
            .is_none_or(|(_, s)| *s.borrow() != audio_source::State::Running)
        {
            let open = idle.changed().await;
            idle.advance(audio, open).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn capture_waits_for_worker_readiness_and_pending_generation_cannot_start_after_withdrawal() {
    for reason in 0..3 {
        let starts = Arc::new(AtomicUsize::new(0));
        let calls = starts.clone();
        let factory: audio_source::LiveFactory = Arc::new(move |origin| {
            let calls = calls.clone();
            audio_source::Source::spawn_live(origin, move |control| {
                control.prepared(format())?;
                if control.wait_capture().is_some() {
                    calls.fetch_add(1, Ordering::AcqRel);
                    control.running()?;
                    control.wait_until(Instant::now() + Duration::from_secs(3600));
                }
                Ok(())
            })
        });
        let audio = Audio::default();
        audio.set_enabled(true);
        let origin = Instant::now();
        let mut idle = IdleAudio::new(&[spec(Some(factory))]);
        idle.reconcile(origin, &audio, || true).await;
        let open = tokio::time::timeout(Duration::from_secs(3), idle.changed())
            .await
            .unwrap();
        idle.advance(&audio, open).await;
        assert!(idle.worker.is_some() && idle.preparing.is_some());
        assert_eq!(starts.load(Ordering::Acquire), 0);
        assert!(matches!(
            *idle.source.as_ref().unwrap().1.borrow(),
            audio_source::State::Prepared(_)
        ));
        if reason != 2 {
            audio.set_enabled(false);
            if reason == 1 {
                audio.set_enabled(true);
            }
            idle.advance(&audio, true).await;
        }
        idle.reconcile(origin, &audio, || false).await;
        assert!(idle.source.is_none() && idle.worker.is_none() && idle.preparing.is_none());
        assert_eq!(starts.load(Ordering::Acquire), 0);
        assert_eq!(audio.diagnostics().opus_offered.events, 0);
        audio.set_enabled(true);
        idle.reconcile(origin, &audio, || true).await;
        running(&mut idle, &audio).await;
        assert_eq!(starts.load(Ordering::Acquire), 1);
        idle.close().await;
        assert!(idle.preparing.is_none());
    }
}

#[tokio::test(flavor = "current_thread")]
async fn idle_audio_consent_errors_and_first_microphone_have_no_automatic_open_or_retry_loop() {
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let factory: audio_source::LiveFactory = Arc::new(move |_| {
        calls.fetch_add(1, Ordering::AcqRel);
        Err(audio_source::Error::Unavailable)
    });
    let second: audio_source::LiveFactory =
        Arc::new(|_| panic!("only first microphone may be live"));
    let mut idle = IdleAudio::new(&[spec(Some(factory)), spec(Some(second.clone()))]);
    let audio = Audio::default();
    let origin = Instant::now();
    idle.reconcile(origin, &audio, || true).await;
    assert_eq!(count.load(Ordering::Acquire), 0);
    audio.set_enabled(true);
    idle.reconcile(origin, &audio, || true).await;
    assert!(!audio.state().error.is_empty());
    for _ in 0..4 {
        idle.reconcile(origin, &audio, || true).await;
    }
    assert_eq!(count.load(Ordering::Acquire), 1);
    audio.set_enabled(false);
    audio.set_enabled(true);
    idle.reconcile(origin, &audio, || true).await;
    assert_eq!(count.load(Ordering::Acquire), 2);
    idle.reconcile(origin, &audio, || false).await;
    assert!(idle.attempted.is_none());
    // Only the chosen live microphone (the spec with a live factory) is
    // ever opened, also when it is not the first; without one, nothing.
    let mut unsupported = IdleAudio::new(&[spec(None), spec(None)]);
    unsupported.reconcile(origin, &audio, || true).await;
    assert!(unsupported.source.is_none() && unsupported.selection.is_none());
    let opened = Arc::new(AtomicUsize::new(0));
    let o = opened.clone();
    let chosen: audio_source::LiveFactory = Arc::new(move |_| {
        o.fetch_add(1, Ordering::AcqRel);
        Err(audio_source::Error::Unavailable)
    });
    let mut second_live = IdleAudio::new(&[spec(None), spec(Some(chosen))]);
    audio.set_enabled(false);
    audio.set_enabled(true);
    second_live.reconcile(origin, &audio, || true).await;
    assert_eq!(opened.load(Ordering::Acquire), 1);
    let _ = second;
}

#[tokio::test(flavor = "current_thread")]
async fn idle_audio_cancelled_join_blocks_replacement_and_prepare_until_actual_source_return() {
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let starts = Arc::new(AtomicUsize::new(0));
    let stops = Arc::new(AtomicUsize::new(0));
    let (g, a, b) = (gate.clone(), starts.clone(), stops.clone());
    let factory: audio_source::LiveFactory = Arc::new(move |origin| {
        let (g, a, b) = (g.clone(), a.clone(), b.clone());
        audio_source::Source::spawn_live(origin, move |control| {
            a.fetch_add(1, Ordering::AcqRel);
            control.prepared(format())?;
            if control.wait_capture().is_some() {
                control.running()?;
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
    let audio = Audio::default();
    audio.set_enabled(true);
    let origin = Instant::now();
    let mut idle = IdleAudio::new(&[spec(Some(factory))]);
    idle.reconcile(origin, &audio, || true).await;
    running(&mut idle, &audio).await;
    audio.set_enabled(false);
    let paused = tokio::time::timeout(
        Duration::from_millis(15),
        idle.reconcile(origin, &audio, || true),
    )
    .await
    .is_err();
    audio.set_enabled(true);
    let resumed = tokio::time::timeout(
        Duration::from_millis(15),
        idle.reconcile(origin, &audio, || true),
    )
    .await
    .is_err();
    let preparing = tokio::time::timeout(
        Duration::from_millis(15),
        idle.reconcile(origin, &audio, || false),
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
    idle.reconcile(origin, &audio, || false).await;
    assert!(paused && resumed && preparing);
    assert_eq!(before, (1, 0, true, true));
    assert_eq!(stops.load(Ordering::Acquire), 1);
    assert!(idle.source.is_none() && idle.worker.is_none());
    idle.reconcile(origin, &audio, || true).await;
    running(&mut idle, &audio).await;
    assert_eq!(starts.load(Ordering::Acquire), 2);
    idle.close().await;
    assert_eq!(stops.load(Ordering::Acquire), 2);
    idle.close().await;
}

#[tokio::test(flavor = "current_thread")]
async fn idle_audio_provider_failure_joins_encoder_and_retains_error_until_explicit_retry() {
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let factory: audio_source::LiveFactory = Arc::new(move |origin| {
        calls.fetch_add(1, Ordering::AcqRel);
        audio_source::Source::spawn_live(origin, move |control| {
            control.prepared(format())?;
            if control.wait_capture().is_some() {
                control.running()?;
                return Err(audio_source::Error::Timestamp);
            }
            Ok(())
        })
    });
    let audio = Audio::default();
    audio.set_enabled(true);
    let origin = Instant::now();
    let mut idle = IdleAudio::new(&[spec(Some(factory))]);
    idle.reconcile(origin, &audio, || true).await;
    tokio::time::timeout(Duration::from_secs(3), async {
        while idle.source.is_some() {
            let open = idle.changed().await;
            idle.advance(&audio, open).await;
        }
    })
    .await
    .unwrap();
    assert!(idle.worker.is_none());
    assert!(!audio.state().active && !audio.state().error.is_empty());
    idle.reconcile(origin, &audio, || true).await;
    assert_eq!(count.load(Ordering::Acquire), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn idle_audio_withdrawal_or_shutdown_during_join_cannot_reopen_from_stale_eligibility() {
    for reason in 0..3 {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let count = Arc::new(AtomicUsize::new(0));
        let (stopped, mut observation) = watch::channel(false);
        let (g, c) = (gate.clone(), count.clone());
        let factory: audio_source::LiveFactory = Arc::new(move |origin| {
            let (g, c, stopped) = (g.clone(), c.clone(), stopped.clone());
            audio_source::Source::spawn_live(origin, move |control| {
                c.fetch_add(1, Ordering::AcqRel);
                control.prepared(format())?;
                if control.wait_capture().is_some() {
                    control.running()?;
                    control.wait_until(Instant::now() + Duration::from_secs(3600));
                }
                stopped.send_replace(true);
                let mut release = g.0.lock().unwrap();
                while !*release {
                    release = g.1.wait(release).unwrap();
                }
                Ok(())
            })
        });
        let audio = Audio::default();
        let (shutdown, closing) = watch::channel(false);
        let (sender, commands) = tokio::sync::mpsc::channel::<()>(1);
        let mut sender = Some(sender);
        audio.set_enabled(true);
        let origin = Instant::now();
        let mut idle = IdleAudio::new(&[spec(Some(factory))]);
        idle.reconcile(origin, &audio, || true).await;
        running(&mut idle, &audio).await;
        audio.set_enabled(false);
        audio.set_enabled(true);
        let outcome = tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(
                idle.reconcile(origin, &audio, || !*closing.borrow()
                    && !commands.is_closed()),
                async {
                    observation.wait_for(|stopped| *stopped).await.unwrap();
                    match reason {
                        0 => audio.set_enabled(false),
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

#[tokio::test(flavor = "current_thread")]
async fn cancelled_close_retains_unconfirmed_release_and_reconfiguration_cannot_clear_it() {
    for error in [
        audio_source::Error::Release("synthetic dispose", -99),
        audio_source::Error::Thread,
    ] {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let calls = Arc::new(AtomicUsize::new(0));
        let (g, c) = (gate.clone(), calls.clone());
        let factory: audio_source::LiveFactory = Arc::new(move |origin| {
            c.fetch_add(1, Ordering::AcqRel);
            let g = g.clone();
            audio_source::Source::spawn_live(origin, move |control| {
                control.prepared(format())?;
                control.wait_until(Instant::now() + Duration::from_secs(60));
                let mut release = g.0.lock().unwrap();
                while !*release {
                    release = g.1.wait(release).unwrap();
                }
                Err(error)
            })
        });
        let specs = vec![spec(Some(factory))];
        let audio = Audio::default();
        audio.set_enabled(true);
        let mut idle = IdleAudio::new(&specs);
        idle.reconcile(Instant::now(), &audio, || true).await;
        let blocked = tokio::time::timeout(Duration::from_millis(20), idle.close())
            .await
            .is_err();
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        idle.close().await;
        assert!(blocked);
        assert_eq!(idle.reuse_error(), Some(error));
        idle.reconfigure(&specs);
        for _ in 0..2 {
            audio.set_enabled(false);
            audio.set_enabled(true);
            idle.reconcile(Instant::now(), &audio, || true).await;
        }
        assert_eq!(calls.load(Ordering::Acquire), 1);
        assert!(audio.state().error.contains(&error.to_string()));
        assert!(idle.source.is_none());
    }
}

#[tokio::test(flavor = "current_thread")]
async fn confirmed_capture_errors_allow_explicit_retry_after_the_actual_join() {
    for error in [
        audio_source::Error::Timestamp,
        audio_source::Error::Platform("synthetic stop", -98),
    ] {
        let count = Arc::new(AtomicUsize::new(0));
        let calls = count.clone();
        let factory: audio_source::LiveFactory = Arc::new(move |origin| {
            calls.fetch_add(1, Ordering::AcqRel);
            audio_source::Source::spawn_live(origin, move |control| {
                control.prepared(format())?;
                control.wait_until(Instant::now() + Duration::from_secs(60));
                Err(error)
            })
        });
        let audio = Audio::default();
        audio.set_enabled(true);
        let mut idle = IdleAudio::new(&[spec(Some(factory))]);
        for expected in 1..=2 {
            idle.reconcile(Instant::now(), &audio, || true).await;
            idle.reconcile(Instant::now(), &audio, || false).await;
            assert_eq!(count.load(Ordering::Acquire), expected);
            assert_eq!(idle.reuse_error(), None);
            audio.set_enabled(false);
            audio.set_enabled(true);
        }
    }
}
