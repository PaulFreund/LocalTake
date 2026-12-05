use super::super::{audio_worker, media_take::tests::plans};
use super::*;
use localtake_native_core::originals::{Archive, OriginalError};
use std::{
    sync::{
        Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
#[derive(Default)]
struct ReplacementCounts {
    opens: std::sync::atomic::AtomicUsize,
    stops: std::sync::atomic::AtomicUsize,
}
fn replacement_specs(
    label: &str,
    counts: Arc<ReplacementCounts>,
    gate: Arc<(Mutex<bool>, Condvar)>,
) -> Arc<Vec<Spec>> {
    let video_counts = counts.clone();
    let video_gate = gate.clone();
    Arc::new(vec![
        Spec::Video {
            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
            device_id: None,
            source: Arc::new(|_, _, _| Err(video_source::Error::Unavailable)),
            live_source: Some(Arc::new(move |origin| {
                let counts = video_counts.clone();
                let gate = video_gate.clone();
                video_source::Source::spawn_live(
                    origin,
                    video_source::live_settings(),
                    move |control| {
                        counts.opens.fetch_add(1, Ordering::SeqCst);
                        control.prepared();
                        control.wait_until(Instant::now() + Duration::from_secs(60));
                        counts.stops.fetch_add(1, Ordering::SeqCst);
                        let mut released = gate.0.lock().unwrap();
                        while !*released {
                            released = gate.1.wait(released).unwrap();
                        }
                        Ok(())
                    },
                )
            })),
            settings: quality_settings,
            label: label.into(),
        },
        Spec::Audio {
            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
            device_id: None,
            source: Arc::new(|_| Err(audio_source::Error::Unavailable)),
            live_source: Some(Arc::new(move |origin| {
                let counts = counts.clone();
                let gate = gate.clone();
                audio_source::Source::spawn_live(origin, move |control| {
                    counts.opens.fetch_add(1, Ordering::SeqCst);
                    control.prepared(format())?;
                    control.wait_until(Instant::now() + Duration::from_secs(60));
                    counts.stops.fetch_add(1, Ordering::SeqCst);
                    let mut released = gate.0.lock().unwrap();
                    while !*released {
                        released = gate.1.wait(released).unwrap();
                    }
                    Ok(())
                })
            })),
            label: label.into(),
        },
    ])
}
async fn replacement_opened(counts: &ReplacementCounts) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while counts.opens.load(Ordering::SeqCst) < 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test(flavor = "current_thread")]
async fn changing_only_the_camera_keeps_the_room_microphone_open() {
    let gate = Arc::new((Mutex::new(true), Condvar::new()));
    let mic_calls = Arc::new(ReplacementCounts::default());
    let mic = replacement_specs("Mic", mic_calls.clone(), gate.clone())[1].clone();
    let camera = |name| replacement_specs(name, Arc::default(), gate.clone())[0].clone();
    let before = Arc::new(vec![camera("A"), mic.clone()]);
    let after = Arc::new(vec![camera("B"), mic]);
    let (choices, rx) = watch::channel(before.clone());
    let mut plan = SourcePlan::new((*before).clone(), Some(rx)).unwrap();
    let (state, _) = watch::channel(RecorderSnapshot::default());
    let audio = localtake_native_core::live_audio::Audio::default();
    audio.set_enabled(true);
    let origin = Instant::now();
    let mut owner = IdleAudio::new(&before);
    let mut video = IdleVideo::new(&before, None);
    let mut screen = IdleScreen::new(&before);
    owner.reconcile(origin, &audio, || true).await;
    tokio::time::timeout(Duration::from_secs(3), async {
        while mic_calls.opens.load(Ordering::Acquire) == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    choices.send_replace(after.clone());
    assert!(!plan.current());
    assert!(plan.current_audio());
    owner.reconcile(origin, &audio, || plan.current_audio()).await;
    assert!(
        plan.reconcile_idle(&mut owner, &mut video, &mut screen, None, &state, || true)
            .await
    );
    owner.reconcile(origin, &audio, || plan.current_audio()).await;
    let stops = mic_calls.stops.load(Ordering::Acquire);
    let opens = mic_calls.opens.load(Ordering::Acquire);
    owner.close().await;
    assert!(Arc::ptr_eq(&plan.applied, &after));
    assert_eq!((opens, stops), (1, 0));
    assert_eq!(mic_calls.stops.load(Ordering::Acquire), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn source_replacement_signals_both_owners_and_rereads_latest_after_cancelled_actual_joins() {
    let a = Arc::new(ReplacementCounts::default());
    let b = Arc::new(ReplacementCounts::default());
    let c = Arc::new(ReplacementCounts::default());
    let held = Arc::new((Mutex::new(false), Condvar::new()));
    let first = replacement_specs("A", a.clone(), held.clone());
    let second = replacement_specs("B", b.clone(), Arc::new((Mutex::new(true), Condvar::new())));
    let last = replacement_specs("C", c.clone(), Arc::new((Mutex::new(true), Condvar::new())));
    let (updates, receiver) = watch::channel(first.clone());
    let mut plan = SourcePlan::new((*first).clone(), Some(receiver)).unwrap();
    let old_id = uuid::Uuid::new_v4();
    let old_token = uuid::Uuid::new_v4();
    let (availability, old_status) = watch::channel(RecorderSnapshot {
        phase: Phase::Finished,
        source_ready: false,
        recording_id: Some(old_id),
        token: Some(old_token),
        reason: "Synthetic previous source failure".into(),
        status: Some(TakeStatus {
            recording_id: old_id,
            state: SourceState::Partial,
            sources: vec![],
        }),
    });
    let audio = localtake_native_core::live_audio::Audio::default();
    audio.set_enabled(true);
    let camera = localtake_native_core::live::Camera::default();
    let preview = preview::Hub::new();
    preview.set_idle_allowed(true);
    let mut idle_audio = IdleAudio::new(&first);
    let mut idle_video = IdleVideo::new(&first, Some(preview.clone()));
    let mut idle_screen = IdleScreen::new(&first);
    let origin = Instant::now();
    tokio::join!(
        idle_audio.reconcile(origin, &audio, || true),
        idle_video.reconcile(origin, &camera, || true)
    );
    replacement_opened(&a).await;
    updates.send_replace(second);
    let blocked = tokio::time::timeout(
        Duration::from_millis(60),
        plan.reconcile_idle(
            &mut idle_audio,
            &mut idle_video,
            &mut idle_screen,
            Some(preview.clone()),
            &availability,
            || true,
        ),
    )
    .await
    .is_err();
    let signalled = a.stops.load(Ordering::SeqCst);
    let premature = b.opens.load(Ordering::SeqCst);
    let premature_ready = old_status.borrow().source_ready;
    updates.send_replace(last.clone());
    *held.0.lock().unwrap() = true;
    held.1.notify_all();
    let applied = plan
        .reconcile_idle(
            &mut idle_audio,
            &mut idle_video,
            &mut idle_screen,
            Some(preview),
            &availability,
            || true,
        )
        .await;
    assert!(blocked && applied);
    assert!(!premature_ready);
    let restored = old_status.borrow().clone();
    assert!(restored.source_ready);
    assert_eq!(restored.recording_id, Some(old_id));
    assert_eq!(restored.token, Some(old_token));
    assert_eq!(restored.reason, "Synthetic previous source failure");
    assert_eq!(restored.status.unwrap().state, SourceState::Partial);
    assert_eq!(signalled, 2);
    assert_eq!(premature, 0);
    assert!(Arc::ptr_eq(&plan.applied, &last));
    tokio::join!(
        idle_audio.reconcile(origin, &audio, || plan.current()),
        idle_video.reconcile(origin, &camera, || plan.current())
    );
    replacement_opened(&c).await;
    idle_audio.request_close();
    idle_video.request_close();
    tokio::join!(idle_audio.close(), idle_video.close());
    assert_eq!(b.opens.load(Ordering::SeqCst), 0);
    assert_eq!(c.stops.load(Ordering::SeqCst), 2);
}
#[tokio::test(flavor = "current_thread")]
async fn source_replacement_shutdown_or_command_close_during_actual_join_never_opens_new_sources() {
    for close_channel in [false, true] {
        let a = Arc::new(ReplacementCounts::default());
        let b = Arc::new(ReplacementCounts::default());
        let held = Arc::new((Mutex::new(false), Condvar::new()));
        let first = replacement_specs("A", a.clone(), held.clone());
        let second =
            replacement_specs("B", b.clone(), Arc::new((Mutex::new(true), Condvar::new())));
        let (updates, receiver) = watch::channel(first.clone());
        let mut plan = SourcePlan::new((*first).clone(), Some(receiver)).unwrap();
        let (availability, status) = watch::channel(RecorderSnapshot::default());
        let audio = localtake_native_core::live_audio::Audio::default();
        audio.set_enabled(true);
        let camera = localtake_native_core::live::Camera::default();
        let preview = preview::Hub::new();
        preview.set_idle_allowed(true);
        let mut idle_audio = IdleAudio::new(&first);
        let mut idle_video = IdleVideo::new(&first, Some(preview.clone()));
        let mut idle_screen = IdleScreen::new(&first);
        let origin = Instant::now();
        tokio::join!(
            idle_audio.reconcile(origin, &audio, || true),
            idle_video.reconcile(origin, &camera, || true)
        );
        replacement_opened(&a).await;
        let (shutdown, stopping) = watch::channel(false);
        let (commands, channel) = tokio::sync::mpsc::channel::<()>(1);
        updates.send_replace(second);
        let blocked = tokio::time::timeout(
            Duration::from_millis(60),
            plan.reconcile_idle(
                &mut idle_audio,
                &mut idle_video,
                &mut idle_screen,
                Some(preview.clone()),
                &availability,
                || !*stopping.borrow() && !channel.is_closed(),
            ),
        )
        .await
        .is_err();
        if close_channel {
            drop(commands);
        } else {
            shutdown.send_replace(true);
        }
        *held.0.lock().unwrap() = true;
        held.1.notify_all();
        let applied = plan
            .reconcile_idle(
                &mut idle_audio,
                &mut idle_video,
                &mut idle_screen,
                Some(preview),
                &availability,
                || !*stopping.borrow() && !channel.is_closed(),
            )
            .await;
        assert!(blocked && !applied);
        assert!(!status.borrow().source_ready);
        assert_eq!(a.stops.load(Ordering::SeqCst), 2);
        assert_eq!(b.opens.load(Ordering::SeqCst), 0);
    }
}
#[tokio::test(flavor = "current_thread")]
async fn source_replacement_pins_preparation_keeps_final_closed_channel_intent_and_bounds_layout_changes()
 {
    let counts = Arc::new(ReplacementCounts::default());
    let gate = Arc::new((Mutex::new(true), Condvar::new()));
    let first = replacement_specs("A", counts.clone(), gate.clone());
    let second = replacement_specs("B", counts.clone(), gate.clone());
    let last = replacement_specs("C", counts, gate);
    let (updates, receiver) = watch::channel(first.clone());
    let mut plan = SourcePlan::new((*first).clone(), Some(receiver)).unwrap();
    updates.send_replace(second.clone());
    let prepared = plan.pin().unwrap();
    updates.send_replace(last.clone());
    drop(updates);
    while plan.changes.is_some() {
        plan.changed().await;
    }
    assert!(Arc::ptr_eq(&prepared, &second));
    assert!(Arc::ptr_eq(&plan.pin().unwrap(), &last));
    assert!(
        tokio::time::timeout(Duration::from_millis(10), plan.changed())
            .await
            .is_err()
    );
    // Windows rooms restage a complete new layout between takes (screen share
    // started/ended); other platforms keep their joined, lease-bound layout.
    plan.desired = Arc::new(vec![last[1].clone()]);
    assert_eq!(plan.pin().is_some(), cfg!(windows));
    plan.desired = Arc::new(Vec::new());
    assert_eq!(plan.pin().is_some(), cfg!(windows));
    let invalid = Arc::new(vec![first[1].clone(), first[0].clone()]);
    let (_, rx) = watch::channel(invalid);
    assert!(SourcePlan::new((*first).clone(), Some(rx)).is_none());
}
fn format() -> audio_source::Format {
    audio_source::Format::parse(&[3, 0, 1, 0, 128, 187, 0, 0, 0, 238, 2, 0, 4, 0, 32, 0, 0, 0])
        .unwrap()
}
async fn held_take(
    archive: Arc<Archive>,
    plan: PreparedTake,
    gate: Arc<(Mutex<bool>, Condvar)>,
    second: Arc<AtomicBool>,
) -> Take {
    let specs = (0..2)
        .map(|index| {
            let gate = gate.clone();
            let second = second.clone();
            Spec::Audio {
                #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                device_id: None,
                label: format!("Synthetic {index}"),
                live_source: None,
                source: Arc::new(move |plan| {
                    let gate = gate.clone();
                    let second = second.clone();
                    audio_source::Source::spawn(plan, move |control| {
                        control.prepared(format())?;
                        assert!(!control.wait_until(Instant::now() + Duration::from_secs(3600)));
                        if index == 0 {
                            let mut released = gate.0.lock().unwrap();
                            while !*released {
                                released = gate.1.wait(released).unwrap();
                            }
                        } else {
                            second.store(true, Ordering::Release);
                        }
                        Ok(())
                    })
                }),
            }
        })
        .collect::<Vec<_>>();
    let mut take = Take::default();
    take.begin(plan.clone(), Quality::P720, &specs, None).unwrap();
    while !take
        .slots
        .iter()
        .all(|s| s.provider.as_ref().unwrap().prepared())
    {
        tokio::time::timeout(Duration::from_secs(3), changed(&mut take.slots))
            .await
            .unwrap();
    }
    let writer = media_take::Take::prepare(
        archive,
        plan,
        "Synthetic joined sources".into(),
        specs
            .iter()
            .map(|s| media_take::TrackSpec::Audio {
                label: s.label().into(),
                settings: audio_worker::Settings {
                    sample_rate: 48000,
                    channels: 1,
                },
            })
            .collect(),
    )
    .await
    .unwrap();
    take.attach(writer, &Default::default(), &Default::default())
        .unwrap();
    assert!(take.prepared());
    take
}
async fn stopped(second: &AtomicBool) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while !second.load(Ordering::Acquire) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test(flavor = "current_thread")]
async fn live_join_retains_room_cleanup_after_original_completion_without_blocking_its_files() {
    for audio in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let (_, plan, _, _) = plans();
        let path = root
            .path()
            .join("local")
            .join(plan.recording_id().to_string())
            .join(plan.participant_id().to_string())
            .join("completion.json");
        let sources = Arc::new((Mutex::new(true), Condvar::new()));
        let second = Arc::new(AtomicBool::new(false));
        let mut take = held_take(archive.clone(), plan, sources, second.clone()).await;
        let gate = if audio {
            let (live, gate) = live_audio::tests::held_worker(Default::default());
            take.live_audio = Some(live);
            gate
        } else {
            let (live, gate) = live_camera::tests::held_worker(Default::default());
            take.live = Some(live);
            gate
        };
        let (updates, snapshots) = watch::channel(RecorderSnapshot::default());
        let waiting = tokio::time::timeout(
            Duration::from_secs(2),
            take.finish(&updates, None, "Synthetic live hold".into(), false),
        )
        .await
        .is_err();
        // Release the artificial hold before asserting, including on failure: a
        // panicking test must not deadlock in the intentionally joining owner Drop.
        let source_stopped = second.load(Ordering::Acquire);
        let original_completed = path.exists();
        let phase = snapshots.borrow().phase;
        let archive_busy = matches!(Archive::open(root.path()), Err(OriginalError::Busy));
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        take.finish(&updates, None, "".into(), false).await;
        assert!(waiting);
        assert!(source_stopped);
        assert!(
            original_completed,
            "independent original files must finish before the held live join"
        );
        assert_eq!(phase, Phase::Finalizing);
        assert!(archive_busy);
        assert_eq!(snapshots.borrow().phase, Phase::Finished);
    }
}
#[tokio::test(flavor = "current_thread")]
async fn cancelled_finish_signals_all_sources_before_a_held_join_and_keeps_completion_unpublished()
{
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (_, plan, start, stop) = plans();
    let path = root
        .path()
        .join("local")
        .join(plan.recording_id().to_string())
        .join(plan.participant_id().to_string())
        .join("completion.json");
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let second = Arc::new(AtomicBool::new(false));
    let mut take = held_take(archive.clone(), plan, gate.clone(), second.clone()).await;
    take.worker.as_mut().unwrap().start(start.clone()).unwrap();
    for (slot, input) in take
        .slots
        .iter()
        .zip(take.worker.as_ref().unwrap().inputs())
    {
        slot.provider
            .as_ref()
            .unwrap()
            .start(start.clone(), input)
            .unwrap();
    }
    let (updates, state) = watch::channel(RecorderSnapshot::default());
    assert!(
        tokio::time::timeout(
            Duration::from_millis(10),
            take.finish(
                &updates,
                Some(stop.clone()),
                "Synthetic cancel".into(),
                false
            )
        )
        .await
        .is_err()
    );
    stopped(&second).await;
    assert_eq!(state.borrow().phase, Phase::Finalizing);
    assert!(!path.exists());
    assert!(matches!(
        Archive::open(root.path()),
        Err(OriginalError::Busy)
    ));
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    take.finish(&updates, None, "Synthetic cancel".into(), false)
        .await;
    assert_eq!(state.borrow().phase, Phase::Finished);
    assert!(path.exists());
    let completion: localtake_native_core::originals::Completion =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    // JSON decimal parsing may differ by the last binary floating-point bit.
    // Preserve the first stop window within a few ULPs, without granting any
    // meaningful capture-time tolerance to a cancelled/repeated finish.
    let expected = stop.local_stop_ms();
    assert!(
        (completion.timing.unwrap().stop_ms - expected).abs()
            <= expected.abs().max(1.) * f64::EPSILON * 4.
    );
    drop(take);
    drop(archive);
    assert!(Archive::open(root.path()).is_ok());
}
#[tokio::test(flavor = "current_thread")]
async fn drop_joins_every_source_before_shared_writer_completion() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (_, plan, _, _) = plans();
    let path = root
        .path()
        .join("local")
        .join(plan.recording_id().to_string())
        .join(plan.participant_id().to_string())
        .join("completion.json");
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let second = Arc::new(AtomicBool::new(false));
    let take = held_take(archive.clone(), plan, gate.clone(), second.clone()).await;
    let ended = Arc::new(AtomicBool::new(false));
    let flag = ended.clone();
    let thread = std::thread::spawn(move || {
        drop(take);
        flag.store(true, Ordering::Release);
    });
    stopped(&second).await;
    assert!(!ended.load(Ordering::Acquire));
    assert!(!path.exists());
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    tokio::task::spawn_blocking(move || thread.join().unwrap())
        .await
        .unwrap();
    assert!(ended.load(Ordering::Acquire));
    assert!(path.exists());
}

#[cfg(windows)]
#[tokio::test(flavor = "current_thread")]
async fn shared_stop_signals_the_remaining_source_while_an_explicit_removal_is_joining() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (_, plan, start, stop) = plans();
    let completion = root
        .path()
        .join("local")
        .join(plan.recording_id().to_string())
        .join(plan.participant_id().to_string())
        .join("completion.json");
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let remaining_stopped = Arc::new(AtomicBool::new(false));
    let mut take = held_take(
        archive.clone(),
        plan.clone(),
        gate.clone(),
        remaining_stopped.clone(),
    )
    .await;
    take.start(start).unwrap();
    take.recording = true;
    let retained = [take.slots[1].spec.clone()];
    let removed = take.remove_absent_devices(&retained);
    let (updates, state) = watch::channel(RecorderSnapshot::default());

    let pending = tokio::time::timeout(
        Duration::from_millis(20),
        take.finish(&updates, Some(stop), String::new(), true),
    )
    .await
    .is_err();
    let healthy_signaled = tokio::time::timeout(Duration::from_secs(2), async {
        while !remaining_stopped.load(Ordering::Acquire) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .is_ok();
    let unpublished = !completion.exists();
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    take.finish(&updates, None, String::new(), true).await;

    assert!(removed && pending && healthy_signaled && unpublished);
    assert_eq!(state.borrow().phase, Phase::Finished);
    let report = archive
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    assert_eq!(report.recording.track_windows.len(), 1);
    assert_eq!(
        report.recording.track_windows[0].track_id,
        report.recording.track_ids[0]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn room_without_archive_starts_only_consented_live_and_joins_replacement_and_disconnect() {
    use localtake_native_core::{Command, Credentials, Endpoint, SavedRoom, Snapshot, Store};
    use tokio::sync::mpsc;
    let root = tempfile::tempdir().unwrap();
    let profile = root.path().join("profile");
    let locks = root.path().join("locks");
    let store = Arc::new(Store::open(&profile, &locks).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let room = SavedRoom {
        version: 1,
        endpoint: Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap(),
        name: "Synthetic live without originals".into(),
        credentials: Credentials {
            room_id: uuid::Uuid::new_v4(),
            participant_id: uuid::Uuid::new_v4(),
            token: "synthetic-only".into(),
            invite_token: None,
        },
    };
    let room_file = profile.join("rooms").join(format!("{}.json", room.key()));
    // Synthetic fixture only; production publication remains inside the core.
    std::io::Write::write_all(
        &mut std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&room_file)
            .unwrap(),
        &serde_json::to_vec(&room).unwrap(),
    )
    .unwrap();
    let old_room = std::fs::read(&room_file).unwrap();
    let (events, mut event) = mpsc::unbounded_channel();
    let first_gate = Arc::new((Mutex::new(false), Condvar::new()));
    let next_gate = Arc::new((Mutex::new(false), Condvar::new()));
    struct ReleaseOnDrop([Arc<(Mutex<bool>, Condvar)>; 2]);
    impl Drop for ReleaseOnDrop {
        fn drop(&mut self) {
            for gate in &self.0 {
                *gate.0.lock().unwrap() = true;
                gate.1.notify_all();
            }
        }
    }
    let _release_on_failure = ReleaseOnDrop([first_gate.clone(), next_gate.clone()]);
    let specs = |name: &'static str, gate: Arc<(Mutex<bool>, Condvar)>| {
        let events = events.clone();
        Arc::new(vec![Spec::Audio {
            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
            device_id: None,
            source: Arc::new(|_| panic!("no original source without an archive")),
            live_source: Some(Arc::new(move |origin| {
                let events = events.clone();
                let gate = gate.clone();
                audio_source::Source::spawn_live(origin, move |control| {
                    events.send((name, "opened")).unwrap();
                    control.prepared(format())?;
                    if control.wait_capture().is_some() {
                        control.running()?;
                        events.send((name, "started")).unwrap();
                        control.wait_until(Instant::now() + Duration::from_secs(60));
                    }
                    events.send((name, "stopping")).unwrap();
                    let mut released = gate.0.lock().unwrap();
                    while !*released {
                        released = gate.1.wait(released).unwrap();
                    }
                    events.send((name, "closed")).unwrap();
                    Ok(())
                })
            })),
            label: name.into(),
        }])
    };
    let first = specs("A", first_gate.clone());
    let second = specs("B", next_gate.clone());
    let (choices, chosen) = watch::channel(first.clone());
    let (created, mut creation) = mpsc::unbounded_channel();
    let factory: recording::Factory = Arc::new(move |scope| {
        assert!(scope.archive.is_none());
        let specs = (*first).clone();
        let chosen = chosen.clone();
        created.send(scope.audio.clone()).unwrap();
        Recorder::spawn(scope, move |scope, io| async move {
            run_with_sources(scope, io, specs, None, Some(chosen)).await;
        })
    });
    let (sender, commands) = mpsc::channel(4);
    let (updates, mut state) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(localtake_native_core::run_with_recorder(
        store.clone(),
        commands,
        updates,
        factory,
    ));
    sender
        .send(Command::Resume { key: room.key() })
        .await
        .unwrap();
    let audio = tokio::time::timeout(Duration::from_secs(3), creation.recv())
        .await
        .unwrap()
        .unwrap();
    let socket = tokio::time::timeout(Duration::from_secs(3), listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0;
    assert!(!state.borrow().archive.available);
    assert!(event.try_recv().is_err());
    audio.set_enabled(true);
    for expected in [("A", "opened"), ("A", "started")] {
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(3), event.recv())
                .await
                .unwrap(),
            Some(expected)
        );
    }
    audio.set_enabled(false);
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(3), event.recv())
            .await
            .unwrap(),
        Some(("A", "stopping"))
    );
    choices.send_replace(second);
    audio.set_enabled(true); // New consent while the old OS owner is held.
    assert!(
        tokio::time::timeout(Duration::from_millis(20), event.recv())
            .await
            .is_err()
    );
    let lease_probe = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(locks.join(format!(
            "{}-{}.lock",
            room.key(),
            room.credentials.participant_id
        )))
        .unwrap();
    assert!(matches!(
        lease_probe.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));
    *first_gate.0.lock().unwrap() = true;
    first_gate.1.notify_all();
    for expected in [("A", "closed"), ("B", "opened"), ("B", "started")] {
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(3), event.recv())
                .await
                .unwrap(),
            Some(expected)
        );
    }
    sender.send(Command::Disconnect).await.unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(3), event.recv())
            .await
            .unwrap(),
        Some(("B", "stopping"))
    );
    assert!(state.borrow().busy && state.borrow().session_open);
    assert!(matches!(
        lease_probe.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));
    assert!(!root.path().join("archive").exists());
    *next_gate.0.lock().unwrap() = true;
    next_gate.1.notify_all();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let done = {
                let s = state.borrow_and_update();
                !s.session_open && !s.busy
            };
            if done {
                break;
            }
            state.changed().await.unwrap();
        }
    })
    .await
    .unwrap();
    assert_eq!(event.recv().await, Some(("B", "closed")));
    assert!(event.try_recv().is_err());
    lease_probe.try_lock().unwrap();
    lease_probe.unlock().unwrap();
    assert_eq!(std::fs::read(room_file).unwrap(), old_room);
    assert!(!root.path().join("archive").exists());
    sender.send(Command::Shutdown).await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), actor)
        .await
        .unwrap()
        .unwrap();
    drop((socket, store));
    assert!(Store::open(&profile, &locks).is_ok());
}

mod handoff {
    use super::*;
    use localtake_native_core::{Command, Credentials, Endpoint, SavedRoom, Snapshot, Store};
    use std::sync::atomic::AtomicUsize;
    use tokio::sync::mpsc;

    const LIVE: usize = 0;
    const ORIGINAL: usize = 1;
    struct Probe {
        occupied: Arc<AtomicBool>,
        calls: [AtomicUsize; 2],
        trace: Mutex<Vec<(usize, &'static str)>>,
        gates: [Arc<(Mutex<bool>, Condvar)>; 2],
        errors: [Option<audio_source::Error>; 2],
    }
    struct Lease {
        slot: Arc<AtomicBool>,
        quarantine: bool,
    }
    impl Drop for Lease {
        fn drop(&mut self) {
            if !self.quarantine {
                self.slot.store(false, Ordering::Release);
            }
        }
    }
    impl Probe {
        fn acquire(self: &Arc<Self>, role: usize) -> audio_source::Result<Lease> {
            self.calls[role].fetch_add(1, Ordering::AcqRel);
            self.occupied
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .map_err(|_| audio_source::Error::Unavailable)?;
            Ok(Lease {
                slot: self.occupied.clone(),
                quarantine: false,
            })
        }
        fn event(&self, role: usize, event: &'static str) {
            self.trace.lock().unwrap().push((role, event));
        }
        fn release(&self, role: usize) {
            *self.gates[role].0.lock().unwrap() = true;
            self.gates[role].1.notify_all();
        }
        fn run(
            self: Arc<Self>,
            role: usize,
            mut lease: Lease,
            control: audio_source::Control,
        ) -> audio_source::Result<()> {
            self.event(role, "opened");
            control.prepared(format())?;
            if control.wait_capture().is_some() {
                control.running()?;
                self.event(role, "started");
                control.wait_until(Instant::now() + Duration::from_secs(60));
            }
            self.event(role, "stopping");
            let mut released = self.gates[role].0.lock().unwrap();
            while !*released {
                released = self.gates[role].1.wait(released).unwrap();
            }
            drop(released);
            let result = self.errors[role].map_or(Ok(()), Err);
            lease.quarantine = self.errors[role].is_some_and(audio_source::Error::blocks_reuse);
            self.event(role, "returned");
            result
        }
        fn specs(self: &Arc<Self>, label: &str) -> Arc<Vec<Spec>> {
            let (a, b) = (self.clone(), self.clone());
            Arc::new(vec![Spec::Audio {
                #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                device_id: None,
                source: Arc::new(move |plan| {
                    let lease = a.acquire(ORIGINAL)?;
                    let a = a.clone();
                    audio_source::Source::spawn(plan, move |c| a.run(ORIGINAL, lease, c))
                }),
                live_source: Some(Arc::new(move |origin| {
                    let lease = b.acquire(LIVE)?;
                    let b = b.clone();
                    audio_source::Source::spawn_live(origin, move |c| b.run(LIVE, lease, c))
                })),
                label: label.into(),
            }])
        }
        async fn events(&self, role: usize, event: &'static str, count: usize) {
            tokio::time::timeout(Duration::from_secs(4), async {
                while self
                    .trace
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|e| **e == (role, event))
                    .count()
                    < count
                {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            })
            .await
            .unwrap();
        }
    }
    struct Fixture {
        root: tempfile::TempDir,
        probe: Arc<Probe>,
        audio: localtake_native_core::live_audio::Audio,
        input: mpsc::Sender<recording::Input>,
        stop: watch::Sender<bool>,
        state: watch::Receiver<RecorderSnapshot>,
        choices: watch::Sender<Arc<Vec<Spec>>>,
        core: mpsc::Sender<Command>,
        actor: Option<tokio::task::JoinHandle<()>>,
        _socket: tokio::net::TcpStream,
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            self.probe.release(LIVE);
            self.probe.release(ORIGINAL);
            self.stop.send_replace(true);
            let _ = self.core.try_send(Command::Shutdown);
        }
    }
    impl Fixture {
        async fn new(
            plan: PreparedTake,
            errors: [Option<audio_source::Error>; 2],
            held: [bool; 2],
        ) -> Self {
            let root = tempfile::tempdir().unwrap();
            let profile = root.path().join("profile");
            let locks = root.path().join("locks");
            let store = Arc::new(Store::open(&profile, &locks).unwrap());
            let archive = Arc::new(Archive::open(root.path().join("archive")).unwrap());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let room = SavedRoom {
                version: 1,
                endpoint: Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap()))
                    .unwrap(),
                name: "Synthetic audio handoff".into(),
                credentials: Credentials {
                    room_id: plan.room_id(),
                    participant_id: plan.participant_id(),
                    token: "synthetic-only".into(),
                    invite_token: None,
                },
            };
            let file = profile.join("rooms").join(format!("{}.json", room.key()));
            std::io::Write::write_all(
                &mut std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(file)
                    .unwrap(),
                &serde_json::to_vec(&room).unwrap(),
            )
            .unwrap();
            let probe = Arc::new(Probe {
                occupied: Arc::new(AtomicBool::new(false)),
                calls: [0.into(), 0.into()],
                trace: Mutex::new(vec![]),
                gates: held.map(|h| Arc::new((Mutex::new(!h), Condvar::new()))),
                errors,
            });
            let specs = probe.specs("A");
            let (created, mut creation) = mpsc::unbounded_channel();
            let factory: recording::Factory = Arc::new(move |mut scope| {
                // Core owns real synthetic profile/room leases. Only this
                // fixture pins a test clock/archive and supplies its own Io.
                scope.origin = plan.origin();
                scope.archive = Some(archive.clone());
                let (input, commands) = mpsc::channel(4);
                let (stop, shutdown) = watch::channel(false);
                let (updates, state) = watch::channel(RecorderSnapshot::default());
                let (choices, changes) = watch::channel(specs.clone());
                created
                    .send((scope.audio.clone(), input, stop, state, choices))
                    .unwrap();
                let specs = (*specs).clone();
                Recorder::spawn(scope, move |scope, core_io| async move {
                    let _keep_core_io = core_io;
                    run_with_sources(
                        scope,
                        recording::Io {
                            commands,
                            shutdown,
                            updates,
                        },
                        specs,
                        None,
                        Some(changes),
                    )
                    .await;
                })
            });
            let (core, commands) = mpsc::channel(4);
            let (updates, _state) = watch::channel(Snapshot::default());
            let actor = tokio::spawn(localtake_native_core::run_with_recorder(
                store, commands, updates, factory,
            ));
            core.send(Command::Resume { key: room.key() })
                .await
                .unwrap();
            let (audio, input, stop, state, choices) =
                tokio::time::timeout(Duration::from_secs(4), creation.recv())
                    .await
                    .unwrap()
                    .unwrap();
            let socket = tokio::time::timeout(Duration::from_secs(4), listener.accept())
                .await
                .unwrap()
                .unwrap()
                .0;
            let f = Self {
                root,
                probe,
                audio,
                input,
                stop,
                state,
                choices,
                core,
                actor: Some(actor),
                _socket: socket,
            };
            f.audio.set_enabled(true);
            f.probe.events(LIVE, "started", 1).await;
            f
        }
        async fn phase(&mut self, phase: Phase) {
            tokio::time::timeout(
                Duration::from_secs(4),
                self.state.wait_for(|s| s.phase == phase),
            )
            .await
            .unwrap()
            .unwrap();
        }
        async fn prepare(&self, plan: PreparedTake) {
            self.input
                .send(recording::Input::Prepare {
                    plan,
                    quality: Quality::P720,
                })
                .await
                .unwrap();
        }
        async fn rejected(&mut self, id: uuid::Uuid) {
            tokio::time::timeout(
                Duration::from_secs(4),
                self.state
                    .wait_for(|s| s.phase == Phase::Finished && s.recording_id == Some(id)),
            )
            .await
            .unwrap()
            .unwrap();
        }
        async fn finish(mut self) {
            self.stop.send_replace(true);
            self.core.send(Command::Shutdown).await.unwrap();
            tokio::time::timeout(Duration::from_secs(4), self.actor.take().unwrap())
                .await
                .unwrap()
                .unwrap();
        }
    }

    fn next_plan(
        clock: &mut localtake_native_core::SessionClock,
        old: &PreparedTake,
    ) -> PreparedTake {
        let wire = serde_json::from_value(serde_json::json!({"id":uuid::Uuid::new_v4(),"commandId":uuid::Uuid::new_v4(),"createdAt":"2026-11-09T00:00:00Z","phase":"preparing","participants":[old.participant_id()],"ready":[]})).unwrap();
        clock
            .prepare_take(old.room_id(), old.participant_id(), wire)
            .unwrap()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn actual_room_handoff_waits_for_live_join_then_original_join_before_reopening_live() {
        let (_, plan, _, _) = plans();
        let mut f = Fixture::new(plan.clone(), [None, None], [true, true]).await;
        f.prepare(plan).await;
        f.probe.events(LIVE, "stopping", 1).await;
        assert_eq!(f.probe.calls[ORIGINAL].load(Ordering::Acquire), 0);
        f.probe.release(LIVE);
        f.phase(Phase::Prepared).await;
        assert_eq!(f.probe.calls[LIVE].load(Ordering::Acquire), 1);
        assert_eq!(f.probe.calls[ORIGINAL].load(Ordering::Acquire), 1);
        f.input
            .send(recording::Input::Interrupt("Synthetic test stop".into()))
            .await
            .unwrap();
        f.probe.events(ORIGINAL, "stopping", 1).await;
        assert_eq!(f.probe.calls[LIVE].load(Ordering::Acquire), 1);
        f.probe.release(ORIGINAL);
        f.phase(Phase::Finished).await;
        f.probe.events(LIVE, "started", 2).await;
        {
            let t = f.probe.trace.lock().unwrap();
            let first = t.iter().position(|e| *e == (LIVE, "returned")).unwrap();
            let original = t.iter().position(|e| *e == (ORIGINAL, "opened")).unwrap();
            let closed = t.iter().position(|e| *e == (ORIGINAL, "returned")).unwrap();
            let last = t.iter().rposition(|e| *e == (LIVE, "opened")).unwrap();
            assert!(first < original && closed < last);
        }
        f.finish().await;
    }

    #[tokio::test(flavor = "current_thread")]
    async fn failed_live_disposal_rejects_prepare_without_opening_original_or_writing_take() {
        let error = audio_source::Error::Release("synthetic AudioQueue dispose", -91);
        let (mut clock, plan, _, _) = plans();
        let next = next_plan(&mut clock, &plan);
        let mut f = Fixture::new(plan.clone(), [Some(error), None], [true, false]).await;
        f.prepare(plan.clone()).await;
        f.probe.events(LIVE, "stopping", 1).await;
        f.audio.set_enabled(false);
        f.audio.set_enabled(true);
        f.choices.send_replace(f.probe.specs("B"));
        f.probe.release(LIVE);
        f.phase(Phase::Finished).await;
        assert!(!f.state.borrow().source_ready);
        assert!(f.state.borrow().reason.contains(&error.to_string()));
        assert_eq!(
            f.state.borrow().status.as_ref().unwrap().state,
            SourceState::Failed
        );
        assert_eq!(f.probe.calls[ORIGINAL].load(Ordering::Acquire), 0);
        assert!(f.probe.occupied.load(Ordering::Acquire));
        assert!(
            !f.root
                .path()
                .join("archive")
                .join("local")
                .join(plan.recording_id().to_string())
                .exists()
        );
        f.prepare(plan).await;
        f.prepare(next.clone()).await;
        f.rejected(next.recording_id()).await;
        assert_eq!(f.probe.calls[LIVE].load(Ordering::Acquire), 1);
        assert_eq!(f.probe.calls[ORIGINAL].load(Ordering::Acquire), 0);
        f.finish().await;
    }

    #[tokio::test(flavor = "current_thread")]
    async fn failed_original_disposal_stays_blocked_across_replacement_resume_and_repeated_prepare()
    {
        let error = audio_source::Error::Release("synthetic AudioQueue dispose", -92);
        let (mut clock, plan, _, _) = plans();
        let next = next_plan(&mut clock, &plan);
        let mut f = Fixture::new(plan.clone(), [None, Some(error)], [false, true]).await;
        f.prepare(plan.clone()).await;
        f.phase(Phase::Prepared).await;
        f.input
            .send(recording::Input::Interrupt(
                "Synthetic retained reason".into(),
            ))
            .await
            .unwrap();
        f.probe.events(ORIGINAL, "stopping", 1).await;
        f.probe.release(ORIGINAL);
        f.phase(Phase::Finished).await;
        let status = f.state.borrow().status.clone();
        assert!(!f.state.borrow().source_ready);
        assert!(
            f.state
                .borrow()
                .reason
                .contains("Synthetic retained reason")
        );
        assert!(f.state.borrow().reason.contains(&error.to_string()));
        let path = f
            .root
            .path()
            .join("archive")
            .join("local")
            .join(plan.recording_id().to_string())
            .join(plan.participant_id().to_string())
            .join("completion.json");
        let before = std::fs::read(&path).unwrap();
        f.choices.send_replace(f.probe.specs("B"));
        f.audio.set_enabled(false);
        f.audio.set_enabled(true);
        f.prepare(plan).await;
        f.prepare(next.clone()).await;
        f.rejected(next.recording_id()).await;
        assert_eq!(f.probe.calls[LIVE].load(Ordering::Acquire), 1);
        assert_eq!(f.probe.calls[ORIGINAL].load(Ordering::Acquire), 1);
        assert!(f.probe.occupied.load(Ordering::Acquire));
        assert!(!f.state.borrow().source_ready);
        assert_eq!(
            f.state.borrow().status.as_ref().unwrap().state,
            status.unwrap().state
        );
        assert_eq!(std::fs::read(path).unwrap(), before);
        f.finish().await;
    }

    #[tokio::test(flavor = "current_thread")]
    async fn shutdown_during_failed_live_release_does_not_enter_original_factory() {
        let error = audio_source::Error::Release("synthetic AudioQueue dispose", -93);
        let (_, plan, _, _) = plans();
        let f = Fixture::new(plan.clone(), [Some(error), None], [true, false]).await;
        f.prepare(plan).await;
        f.probe.events(LIVE, "stopping", 1).await;
        f.stop.send_replace(true);
        f.probe.release(LIVE);
        let p = f.probe.clone();
        f.finish().await;
        assert_eq!(p.calls[ORIGINAL].load(Ordering::Acquire), 0);
        assert_eq!(p.calls[LIVE].load(Ordering::Acquire), 1);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn original_release_error_survives_an_earlier_retirement_reason() {
        let error = audio_source::Error::Release("synthetic AudioQueue dispose", -94);
        let (_, plan, _, _) = plans();
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let gate = Arc::new((Mutex::new(true), Condvar::new()));
        let done = Arc::new(AtomicBool::new(false));
        let mut take = held_take(archive, plan, gate, done).await;
        if let Some(Provider::Audio(s, _)) = &mut take.slots[0].provider {
            s.close().await.unwrap();
        }
        let (source, state) =
            audio_source::Source::spawn(take.plan.as_ref().unwrap().clone(), move |control| {
                control.prepared(format())?;
                control.wait_until(Instant::now() + Duration::from_secs(60));
                Err(error)
            })
            .unwrap();
        take.slots[0].provider = Some(Provider::Audio(source, state));
        take.retire(0, "Synthetic earlier clock error".into());
        let (updates, state) = watch::channel(RecorderSnapshot::default());
        take.finish(&updates, None, String::new(), false).await;
        assert_eq!(take.audio_release_error, Some(error));
        assert!(
            state
                .borrow()
                .reason
                .contains("Synthetic earlier clock error")
        );
        assert!(state.borrow().reason.contains(&error.to_string()));
        let (_, next, _, _) = plans();
        let specs = [Spec::Audio {
            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
            device_id: None,
            source: Arc::new(|_| panic!("blocked source factory")),
            live_source: None,
            label: "blocked".into(),
        }];
        assert!(take.begin(next, Quality::P720, &specs, None).is_err());
        assert!(take.plan.is_none());
    }
}
