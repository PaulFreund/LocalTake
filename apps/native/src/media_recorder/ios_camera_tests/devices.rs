use super::*;
use crate::{
    devices::Kind,
    media_recorder::device_test_room::{Room, record_pcm},
    source_choices,
};
use std::{ops::Range, time::Instant};

fn select_camera(
    selection: &source_choices::Selection,
    row: Option<usize>,
    id: &str,
    probe: &Arc<Probe>,
) {
    let camera = Camera::selected(id.into(), Lifecycle::default()).unwrap();
    let (live, original) = (probe.clone(), probe.clone());
    selection
        .lock()
        .unwrap()
        .set_ios_original_camera_with(
            row,
            camera,
            id.into(),
            Arc::new(move |camera, room| live.ios_live_factory(camera, room)),
            Arc::new(move |camera, room| original.ios_factory(camera, room)),
        )
        .unwrap();
}

fn invalid_settings(quality: Quality) -> Settings {
    Settings {
        width: 0,
        ..source::settings(quality)
    }
}

fn fixture_specs(
    specs: &[Spec],
    selected_settings: fn(Quality) -> Settings,
    selected_codec: &video_worker::codec::Synthetic,
) -> Vec<Spec> {
    let mut specs = specs.to_vec();
    for spec in &mut specs {
        match spec {
            Spec::IosCamera {
                settings, codec, ..
            } => {
                *settings = selected_settings;
                *codec = Some(selected_codec.clone());
            }
            Spec::Audio {
                device_id,
                source,
                live_source,
                ..
            } => {
                *device_id = None;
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

async fn frames(probe: &Probe, plan: &PreparedTake, from: u64, indices: Range<u64>) {
    for index in indices {
        let at = from + index * 1_000_000 / 30;
        tokio::time::sleep_until((plan.origin() + Duration::from_micros(at)).into()).await;
        probe.sample(plan, at, index);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn scoped_ios_camera_changes_wait_for_real_release_and_verify_originals() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path().join("archive")).unwrap());
    let (plan, start, _) = video_source::macos::original_tests::plans(800);
    let selection: source_choices::Selection = Default::default();
    let occupied = Arc::new(AtomicBool::new(false));
    let old = Arc::new(Probe::for_device("private-ios-old", occupied.clone()));
    let next = Arc::new(Probe::for_device("private-ios-next", occupied.clone()));
    let (old_codec, next_codec, last_codec) =
        (Default::default(), Default::default(), Default::default());
    select_camera(&selection, None, "private-ios-old", &old);
    {
        let mut choices = selection.lock().unwrap();
        choices
            .add(Kind::Input, "synthetic-fixed-mic".into(), "Mic".into())
            .unwrap();
        choices.choose_live(false).unwrap();
        choices.choose_audio(false).unwrap();
    }
    let (initial, consent) = source_choices::freeze(selection.clone()).unwrap();
    let changes = consent.source_updates();
    let initial = fixture_specs(&initial, source::settings, &old_codec);
    let (publish, selections) = watch::channel(Arc::new(initial.clone()));
    let mut room = Room::start(
        root.path(),
        archive.clone(),
        plan.clone(),
        initial.clone(),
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
    until(|| old.running()).await;
    let first = (start.local_start_ms() * 1000.).round() as u64 + 3000;
    frames(&old, &plan, first, 0..5).await;

    select_camera(&selection, Some(0), "private-ios-next", &next);
    publish.send_replace(Arc::new(fixture_specs(
        &changes.borrow(),
        invalid_settings,
        &next_codec,
    )));
    room.wait(|s| s.phase == Phase::Recording && s.reason.contains("Kamera 1:"))
        .await;
    assert_eq!(old.stops.load(Ordering::Acquire), 0);
    frames(&old, &plan, first, 5..8).await;

    old.hold_stop();
    select_camera(&selection, Some(0), "private-ios-next", &next);
    publish.send_replace(Arc::new(fixture_specs(
        &changes.borrow(),
        source::settings,
        &next_codec,
    )));
    until(|| old.stops.load(Ordering::Acquire) == 1).await;
    assert!(occupied.load(Ordering::Acquire));
    assert_eq!(old.drains.load(Ordering::Acquire), 0);
    assert_eq!(next.prepared.load(Ordering::Acquire), 0);
    assert_eq!(next_codec.trace.lock().unwrap().primed, 1);
    let release = Instant::now();
    old.release_stop();
    until(|| next.running()).await;
    assert_eq!(old.drains.load(Ordering::Acquire), 1);
    assert_eq!(old.disposed.load(Ordering::Acquire), 1);
    let next_from = plan.origin().elapsed().as_micros() as u64 + 3000;
    frames(&next, &plan, next_from, 0..8).await;

    selection.lock().unwrap().remove_ios_room_camera(0).unwrap();
    let remaining = fixture_specs(&changes.borrow(), source::settings, &next_codec);
    assert_eq!(remaining.len(), 1);
    assert!(same_fixed_sources(&initial, &remaining));
    publish.send_replace(Arc::new(remaining));
    room.wait(|s| {
        s.status
            .as_ref()
            .is_some_and(|t| t.sources.len() == 3 && t.sources[2].state == SourceState::Saved)
    })
    .await;
    assert!(!occupied.load(Ordering::Acquire));
    select_camera(&selection, None, "private-ios-old", &old);
    publish.send_replace(Arc::new(fixture_specs(
        &changes.borrow(),
        source::settings,
        &last_codec,
    )));
    until(|| old.starts.load(Ordering::Acquire) == 2 && old.running()).await;
    let last = plan.origin().elapsed().as_micros() as u64 + 3000;
    frames(&old, &plan, last, 0..8).await;

    let stop = start.stop_source_at(Instant::now()).unwrap();
    room.commands
        .send(recording::Input::Stop(stop))
        .await
        .unwrap();
    let finished = room.wait(|s| s.phase == Phase::Finished).await;
    assert_eq!(finished.recording_id, Some(plan.recording_id()));
    assert_eq!(
        finished.status.unwrap().state,
        SourceState::Saved,
        "{}",
        finished.reason
    );
    room.close().await;
    let report = archive
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    assert!(
        report.complete && report.coverage_verified,
        "{:?}",
        report.issues
    );
    assert_eq!(report.tracks.len(), 4);
    assert_eq!(report.recording.track_windows.len(), 3);
    let window = |label| {
        let track = report.tracks.iter().find(|t| t.label == label).unwrap();
        assert_eq!(
            track.settings["nativeIosCameraInput"],
            video_worker::macos_camera::MARKER
        );
        assert_eq!(
            track.settings["nativeIosCameraOrientation"],
            "sensor-rotation0-unmirrored-no-display-transform"
        );
        report
            .recording
            .track_windows
            .iter()
            .find(|w| w.track_id == track.track_id)
            .unwrap()
    };
    let (first, second, third) = (
        window("Kamera 1"),
        window("Kamera 1 (2)"),
        window("Kamera 2"),
    );
    assert!(first.stop_ms <= second.start_ms);
    assert!(second.start_ms >= release.duration_since(plan.origin()).as_secs_f64() * 1000.);
    assert!(second.stop_ms <= third.start_ms);
    drop(consent);
}
