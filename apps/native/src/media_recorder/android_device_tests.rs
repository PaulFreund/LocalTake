use super::{
    device_test_room::{Room, record_pcm},
    *,
};
use crate::{android_camera, devices::Kind, source_choices};
use localtake_native_core::{
    Lifecycle,
    originals::{Archive, Completion},
};
use std::{
    sync::{
        Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
struct Registry {
    occupied: AtomicBool,
    attempts: Mutex<Vec<&'static str>>,
}
struct Owner(Arc<Registry>);
impl Drop for Owner {
    fn drop(&mut self) {
        self.0.occupied.store(false, Ordering::Release);
    }
}
#[derive(Default)]
struct CameraProbe {
    frames: AtomicUsize,
    gate: Option<Arc<JoinGate>>,
    fail_open: bool,
}
#[derive(Default)]
struct JoinGate {
    closing: AtomicBool,
    released: (Mutex<bool>, Condvar),
}
impl JoinGate {
    fn release(&self) {
        *self.released.0.lock().unwrap() = true;
        self.released.1.notify_all();
    }
    fn close(&self) -> video_source::Result<()> {
        self.closing.store(true, Ordering::Release);
        let hold = self.released.0.lock().unwrap();
        let (released, _) = self
            .released
            .1
            .wait_timeout_while(hold, Duration::from_secs(4), |released| !*released)
            .unwrap();
        if *released {
            Ok(())
        } else {
            Err(video_source::Error::Timeout)
        }
    }
}

fn camera(
    id: &'static str,
    registry: &Arc<Registry>,
    probe: &Arc<CameraProbe>,
) -> android_camera::Camera {
    let (registry, probe) = (registry.clone(), probe.clone());
    android_camera::Camera::new(
        id.into(),
        Lifecycle::default(),
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(true)),
        Arc::new(move |_, admission| {
            let (registry, probe) = (registry.clone(), probe.clone());
            android_camera::Routes {
                original: Arc::new(move |plan, settings, input| {
                    registry.attempts.lock().unwrap().push(id);
                    if probe.fail_open {
                        return Err(video_source::Error::Unavailable);
                    }
                    registry
                        .occupied
                        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                        .map_err(|_| video_source::Error::Unavailable)?;
                    let owner = Owner(registry.clone());
                    let (probe, admission) = (probe.clone(), admission.clone());
                    video_source::Source::spawn(plan, settings, input, move |control| {
                        let _owner = owner;
                        let _watch = admission.watch_source(&control);
                        admission.check()?;
                        if !control.prepared() {
                            return Ok(());
                        }
                        let Some(start) = control.wait_start() else {
                            return Ok(());
                        };
                        let mut timeline = video_source::Timeline::new(&start, settings)?;
                        timeline.set_color(video_source::Color::Bt709Limited(
                            video_source::Transfer::Bt709,
                        ));
                        let first = (start.local_start_ms() * 1000.).round() as u64;
                        let bytes = vec![
                            128;
                            settings
                                .frame_bytes()
                                .map_err(|_| video_source::Error::Input)?
                        ];
                        for n in 0..300 {
                            let at = first + n * 1_000_000 / 30;
                            if !control
                                .wait_until(control.plan.origin() + Duration::from_micros(at))
                            {
                                break;
                            }
                            admission.check()?;
                            timeline.push(&control, at, bytes.clone())?;
                            probe.frames.fetch_add(1, Ordering::Release);
                        }
                        timeline.finish(&control)?;
                        if let Some(gate) = &probe.gate {
                            gate.close()?;
                        }
                        Ok(())
                    })
                }),
                live: Arc::new(|_| Err(video_source::Error::Unavailable)),
                portrait: false,
            }
        }),
    )
    .unwrap()
}

fn camera_settings(_: Quality) -> Settings {
    Settings {
        width: 320,
        height: 180,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
fn invalid_settings(quality: Quality) -> Settings {
    Settings {
        width: 0,
        ..camera_settings(quality)
    }
}

fn fixture_specs(specs: &[Spec], camera_format: fn(Quality) -> Settings) -> Vec<Spec> {
    let mut specs = specs.to_vec();
    for spec in &mut specs {
        match spec {
            Spec::Video { settings, .. } => *settings = camera_format,
            Spec::Audio {
                source,
                live_source,
                ..
            } => {
                *live_source = None;
                *source = Arc::new(|plan| {
                    audio_source::Source::spawn(plan, |control| {
                        let format = crate::audio_worker::Settings {
                            sample_rate: 48_000,
                            channels: 1,
                        };
                        record_pcm(control, format, || Ok(()))
                    })
                });
            }
            _ => unreachable!(),
        }
    }
    specs
}

async fn until(mut condition: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn android_camera_handover_preserves_originals_and_reports_unresolved_loss() {
    #[derive(Debug)]
    enum Action {
        Replace,
        Supersede,
        RecoverPrevious,
        Stop,
        StopWhileOpening,
        StopAfterFailure { microphone: bool },
    }
    for action in [
        Action::Replace,
        Action::Supersede,
        Action::RecoverPrevious,
        Action::Stop,
        Action::StopWhileOpening,
        Action::StopAfterFailure { microphone: false },
        Action::StopAfterFailure { microphone: true },
    ] {
        let supersede = matches!(action, Action::Supersede);
        let recover = matches!(action, Action::RecoverPrevious);
        let failed_open = matches!(action, Action::StopAfterFailure { .. });
        let microphone = !matches!(action, Action::StopAfterFailure { microphone: false });
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path().join("archive")).unwrap());
        let (plan, start, _) = video_source::macos::original_tests::plans(800);
        let registry = Arc::new(Registry::default());
        let gate = Arc::new(JoinGate::default());
        let old = Arc::new(CameraProbe {
            gate: Some(gate.clone()),
            ..Default::default()
        });
        let next = Arc::new(CameraProbe {
            fail_open: recover || failed_open,
            ..Default::default()
        });
        let selection: source_choices::Selection = Default::default();
        {
            let mut selected = selection.lock().unwrap();
            selected
                .set_android_camera(
                    None,
                    camera("android-camera:30", &registry, &old),
                    "Old".into(),
                )
                .unwrap();
            if microphone {
                selected
                    .add(Kind::Input, "android-input:41".into(), "Microphone".into())
                    .unwrap();
                selected.choose_audio(false).unwrap();
            }
            selected.choose_live(false).unwrap();
        }
        let (initial, consent) = source_choices::freeze(selection.clone()).unwrap();
        let changes = consent.source_updates();
        let initial = fixture_specs(&initial, camera_settings);
        let (publish, selections) = watch::channel(Arc::new(initial.clone()));
        let mut room = Room::start(
            root.path(),
            archive.clone(),
            plan.clone(),
            initial,
            selections,
        )
        .await;
        room.commands
            .send(recording::Input::Prepare {
                plan: plan.clone(),
                quality: Quality::P720,
            })
            .await
            .unwrap();
        room.wait(|s| s.phase == Phase::Prepared).await;
        room.commands
            .send(recording::Input::Start(start.clone()))
            .await
            .unwrap();
        until(|| old.frames.load(Ordering::Acquire) >= 5).await;

        selection
            .lock()
            .unwrap()
            .set_android_camera(
                Some(0),
                camera("android-camera:31", &registry, &next),
                "Next".into(),
            )
            .unwrap();
        publish.send_replace(Arc::new(fixture_specs(&changes.borrow(), invalid_settings)));
        room.wait(|s| s.phase == Phase::Recording && s.reason.contains("Kamera 1:"))
            .await;
        let before = old.frames.load(Ordering::Acquire);
        until(|| old.frames.load(Ordering::Acquire) > before).await;
        assert!(!gate.closing.load(Ordering::Acquire));

        selection
            .lock()
            .unwrap()
            .set_android_camera(
                Some(0),
                camera("android-camera:31", &registry, &next),
                "Next".into(),
            )
            .unwrap();
        publish.send_replace(Arc::new(fixture_specs(&changes.borrow(), camera_settings)));
        until(|| gate.closing.load(Ordering::Acquire)).await;
        let gap = room.wait(|s| s.previous_camera_id.is_some()).await;
        assert_eq!(gap.previous_camera_id.as_deref(), Some("android-camera:30"));
        assert!(gap.reason.contains("Kamera fehlt seit"));
        assert!(gap.camera_gap_since.is_some());
        assert!(
            !serde_json::to_string(&gap)
                .unwrap()
                .contains("android-camera:30")
        );
        assert!(
            serde_json::to_value(&gap)
                .unwrap()
                .get("cameraGapSince")
                .is_none()
        );
        assert_eq!(*registry.attempts.lock().unwrap(), ["android-camera:30"]);
        if matches!(action, Action::Stop | Action::StopWhileOpening) {
            let expired = matches!(action, Action::StopWhileOpening);
            if expired {
                tokio::time::sleep(Duration::from_millis(330)).await;
            }
            let stop = start.stop_source_at(Instant::now()).unwrap();
            room.commands
                .send(recording::Input::Stop(stop))
                .await
                .unwrap();
            let finishing = room.wait(|s| s.phase == Phase::Finalizing).await;
            assert!(finishing.previous_camera_id.is_none());
            assert!(finishing.camera_gap_since.is_none());
            gate.release();
            let finished = room.wait(|s| s.phase == Phase::Finished).await;
            assert_eq!(
                finished.status.unwrap().state,
                if expired {
                    SourceState::Partial
                } else {
                    SourceState::Saved
                },
                "{}",
                finished.reason
            );
            room.close().await;
            assert_eq!(*registry.attempts.lock().unwrap(), ["android-camera:30"]);
            let report = archive
                .scan(plan.recording_id(), plan.participant_id())
                .unwrap();
            assert!(
                report.complete != expired && report.coverage_verified,
                "{:?}",
                report.issues
            );
            assert_eq!(report.tracks.len(), 2);
            assert_eq!(report.recording.track_windows.len(), 1);
            if expired {
                assert!(
                    report
                        .issues
                        .iter()
                        .any(|issue| issue == "Kamera bis zum Stopp ausgefallen.")
                );
            }
            continue;
        }
        if supersede {
            {
                let mut selected = selection.lock().unwrap();
                selected.remove(0).unwrap();
                selected
                    .set_android_camera(
                        None,
                        camera("android-camera:32", &registry, &next),
                        "Latest".into(),
                    )
                    .unwrap();
            }
            publish.send_replace(Arc::new(fixture_specs(&changes.borrow(), camera_settings)));
            room.wait(|s| s.reason.contains("Kamera 2 wird vorbereitet"))
                .await;
        }
        assert_eq!(*registry.attempts.lock().unwrap(), ["android-camera:30"]);
        let joined = Instant::now();
        gate.release();
        if failed_open {
            let failed = room
                .wait(|s| s.reason.contains("Kamera 1:") && !s.reason.contains("wird vorbereitet"))
                .await;
            let since = failed.camera_gap_since.unwrap();
            assert_eq!(
                failed.previous_camera_id.as_deref(),
                Some("android-camera:30")
            );
            let next_second = since.elapsed().as_secs() + 1;
            room.wait(|s| {
                s.camera_gap_since == Some(since)
                    && s.reason
                        .contains(&format!("Kamera fehlt seit {next_second} s."))
            })
            .await;
            room.commands
                .send(recording::Input::Stop(
                    start.stop_source_at(Instant::now()).unwrap(),
                ))
                .await
                .unwrap();
            let finished = room.wait(|s| s.phase == Phase::Finished).await;
            assert!(finished.camera_gap_since.is_none());
            assert!(
                finished
                    .reason
                    .contains("Kamera bis zum Stopp ausgefallen.")
            );
            assert_eq!(finished.status.unwrap().state, SourceState::Partial);
            room.close().await;
            assert_eq!(
                *registry.attempts.lock().unwrap(),
                ["android-camera:30", "android-camera:31"]
            );
            let report = archive
                .scan(plan.recording_id(), plan.participant_id())
                .unwrap();
            assert!(!report.complete);
            assert_eq!(report.tracks.len(), 1 + usize::from(microphone));
            assert!(
                report
                    .issues
                    .iter()
                    .any(|issue| issue == "Kamera bis zum Stopp ausgefallen.")
            );
            assert!(report.segments.iter().any(|segment| {
                report.tracks.iter().any(|track| {
                    track.track_id == segment.track_id
                        && track.kind == localtake_native_core::originals::Kind::Video
                })
            }));
            continue;
        }
        let next = if recover {
            let gap = room
                .wait(|s| s.reason.contains("Kamera 1:") && !s.reason.contains("wird vorbereitet"))
                .await;
            assert_eq!(gap.previous_camera_id.as_deref(), Some("android-camera:30"));
            assert_eq!(
                *registry.attempts.lock().unwrap(),
                ["android-camera:30", "android-camera:31"]
            );
            let previous = Arc::new(CameraProbe::default());
            selection
                .lock()
                .unwrap()
                .set_android_camera(
                    Some(0),
                    camera("android-camera:30", &registry, &previous),
                    "Old".into(),
                )
                .unwrap();
            publish.send_replace(Arc::new(fixture_specs(&changes.borrow(), camera_settings)));
            previous
        } else {
            next
        };
        until(|| next.frames.load(Ordering::Acquire) >= 8).await;
        room.wait(|s| s.previous_camera_id.is_none()).await;
        let expected = if recover {
            vec![
                "android-camera:30",
                "android-camera:31",
                "android-camera:30",
            ]
        } else if supersede {
            vec!["android-camera:30", "android-camera:32"]
        } else {
            vec!["android-camera:30", "android-camera:31"]
        };
        assert_eq!(*registry.attempts.lock().unwrap(), expected);
        room.commands
            .send(recording::Input::Stop(
                start.stop_source_at(Instant::now()).unwrap(),
            ))
            .await
            .unwrap();
        let finished = room.wait(|s| s.phase == Phase::Finished).await;
        room.close().await;
        let report = archive
            .scan(plan.recording_id(), plan.participant_id())
            .unwrap();
        assert!(
            report.complete && report.coverage_verified,
            "{action:?}: {:?}",
            report.issues
        );
        assert_eq!(finished.status.unwrap().state, SourceState::Saved);
        let completion_path = root
            .path()
            .join("archive/local")
            .join(plan.recording_id().to_string())
            .join(plan.participant_id().to_string())
            .join("completion.json");
        let completion: Completion =
            serde_json::from_slice(&std::fs::read(completion_path).unwrap()).unwrap();
        assert!(completion.sources.iter().any(|source| {
            source.label == "Kamera 1"
                && source
                    .warning
                    .as_deref()
                    .is_some_and(|warning| warning.contains("Kameraspur beim Quellenwechsel"))
        }));
        assert_eq!(report.tracks.len(), 3);
        assert_eq!(report.recording.track_windows.len(), 2);
        let window = |label| {
            let track = report.tracks.iter().find(|t| t.label == label).unwrap();
            report
                .recording
                .track_windows
                .iter()
                .find(|w| w.track_id == track.track_id)
                .unwrap()
        };
        let (old_window, new_window) = (
            window("Kamera 1"),
            window(if supersede {
                "Kamera 2"
            } else {
                "Kamera 1 (2)"
            }),
        );
        assert!(old_window.stop_ms <= new_window.start_ms);
        assert!(new_window.start_ms >= joined.duration_since(plan.origin()).as_secs_f64() * 1000.);
        drop(consent);
    }
}
