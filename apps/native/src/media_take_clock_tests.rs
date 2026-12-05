use super::*;
use localtake_native_core::originals::{ClockObservation, MeasuredClock};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn directory(root: &Path, recording: &Recording) -> PathBuf {
    root.join("local")
        .join(recording.recording_id.to_string())
        .join(recording.participant_id.to_string())
}
fn events(root: &Path, recording: &Recording) -> Vec<ClockObservation> {
    let dir = directory(root, recording).join("events");
    if !dir.exists() {
        return vec![];
    }
    let mut found: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter_map(|p| serde_json::from_slice::<ClockObservation>(&fs::read(p).unwrap()).ok())
        .collect();
    found.sort_by(|a, b| {
        a.local_ms
            .total_cmp(&b.local_ms)
            .then(a.track_id.cmp(&b.track_id))
    });
    found
}
fn recording(plan: &PreparedTake, track: &Track) -> Recording {
    Recording {
        format_version: 1,
        recording_id: plan.recording_id(),
        participant_id: plan.participant_id(),
        participant_name: "Clock owner fixture".into(),
        created_at: plan.created_at().into(),
        app_version: "test".into(),
        track_ids: vec![track.track_id],
        track_windows: Vec::new(),
        room_id: Some(plan.room_id()),
        session_name: None,
        session_started_at: None,
        purpose: Some("recording".into()),
    }
}
fn sample(clock: &SessionClock, plan: &PreparedTake, at: f64) -> MeasuredClock {
    plan.measured_clock(clock, at).unwrap()
}

#[tokio::test]
async fn cancelled_resume_preparation_keeps_the_predecessor_unfinished() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (_, plan, _) = prepared_plan();
    let settings = audio::Settings {
        sample_rate: 48_000,
        channels: 2,
    };
    let first = settings.track(&plan, "Earlier microphone".into()).unwrap();
    let original = recording(&plan, &first);
    archive.prepare(&original, &first).unwrap();
    let mut writer = archive.audio(&original, &first, 0, 0).unwrap();
    writer.samples(&[0.25, 0.5].repeat(4800)).unwrap();
    let segment = writer.finish(|_| {}).unwrap();
    let base = directory(root.path(), &original);
    let manifest = fs::read(base.join("recording.json")).unwrap();
    for _ in 0..=localtake_native_core::originals::MAX_RECORDING_TRACKS {
        let candidate = settings
            .track(&plan, "Replacement microphone".into())
            .unwrap();
        let requested = recording(&plan, &candidate);
        let candidate_id = candidate.track_id;
        let candidate_dir = base.join("tracks").join(candidate_id.to_string());
        let (mut owner, ready) =
            Finalizer::spawn_capture(archive.clone(), requested, vec![candidate], true).unwrap();
        assert_eq!(
            ready.await.unwrap().unwrap().track_ids,
            vec![first.track_id, candidate_id]
        );
        assert_eq!(fs::read(base.join("recording.json")).unwrap(), manifest);
        owner.request(End {
            sources: vec![],
            timing: None,
            track_windows: vec![],
            issues: vec![],
        });
        let report = owner.join().await.unwrap();
        assert_eq!(report.segments.as_slice(), std::slice::from_ref(&segment));
        assert_eq!(report.recording, original);
        assert!(!candidate_dir.exists());
        assert!(!base.join("completion.json").exists());
    }
    let fresh = settings.track(&plan, "Retried microphone".into()).unwrap();
    let (mut owner, ready) = Finalizer::spawn_capture(
        archive.clone(),
        recording(&plan, &fresh),
        vec![fresh.clone()],
        true,
    )
    .unwrap();
    let appended = ready.await.unwrap().unwrap();
    owner.start_resume().await.unwrap();
    let mut writer = archive.audio(&appended, &fresh, 0, 0).unwrap();
    writer.samples(&[0.5, 0.25].repeat(4800)).unwrap();
    let saved = writer.finish(|_| {}).unwrap();
    owner.request(End {
        sources: vec![SourceStatus {
            track_id: fresh.track_id,
            label: fresh.label,
            kind: fresh.kind,
            state: SourceState::Saved,
            saved_seconds: 0.1,
            captured_seconds: 0.1,
            bytes: saved.byte_length,
            segments: 1,
            error: None,
            warning: None,
        }],
        timing: None,
        track_windows: vec![],
        issues: vec![],
    });
    let report = owner.join().await.unwrap();
    assert_eq!(
        report.recording.track_ids,
        vec![first.track_id, fresh.track_id]
    );
    assert_eq!(report.segments.len(), 2);
    assert!(report.segments.contains(&segment));
    assert!(report.segments.contains(&saved));
    assert!(!report.complete);
}

#[tokio::test(flavor = "current_thread")]
async fn periodic_clock_take_persists_each_track_and_rejects_replayed_plan_and_closed_take() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, plan, wire) = prepared_plan();
    let other = clock
        .prepare_take(plan.room_id(), plan.participant_id(), wire.clone())
        .unwrap();
    let mut take = Take::prepare(
        archive.clone(),
        plan.clone(),
        "Synthetic clock audio".into(),
        specs(),
    )
    .await
    .unwrap();
    let (start, stop) = start_plan(&clock, &plan, wire);
    let at = start.local_start_ms() + 500.;
    assert!(!take.observe_clock(sample(&clock, &plan, at)));
    take.start(start.clone()).unwrap();
    assert!(
        !take.observe_clock(sample(&clock, &other, at)),
        "same IDs/clock with another token are not this take"
    );
    assert!(!take.observe_clock(sample(&clock, &plan, start.local_start_ms() - 1.)));
    assert!(take.observe_clock(sample(&clock, &plan, at)));
    for (input, track) in take.inputs().into_iter().zip(&take.tracks) {
        let Input::Audio(input) = input else {
            unreachable!()
        };
        feed(
            input,
            &start,
            audio::Settings {
                sample_rate: track.sample_rate.unwrap(),
                channels: track.channels.unwrap(),
            },
            3,
        )
        .await
        .unwrap();
    }
    let report = take.close(Some(stop.clone())).await.unwrap();
    assert!(report.complete, "{:?}", report.issues);
    assert!(!take.observe_clock(sample(&clock, &plan, at + 1.)));
    let observed = events(root.path(), &take.recording);
    assert_eq!(observed.len(), 2);
    for event in &observed {
        let track = take
            .tracks
            .iter()
            .find(|t| t.track_id == event.track_id)
            .unwrap();
        assert_eq!(event.track_id, track.track_id);
        assert_eq!(event.epoch_id, track.epoch_id);
        assert_eq!(event.anchor_clock_id, track.clock.id);
        assert_eq!(event.local_ms, at);
        assert_eq!(event.recording_id, plan.recording_id());
    }
    let again = archive
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    assert!(again.complete);
    assert_eq!(again.segments.len(), report.segments.len());
    assert!(again.segments.iter().all(|s| {
        take.tracks
            .iter()
            .any(|t| t.track_id == s.track_id && s.clock_mapping_id == t.clock.id)
    }));
}

#[tokio::test(flavor = "current_thread")]
async fn periodic_clock_finalizer_coalesces_and_joins_last_accepted_metadata_before_completion() {
    use std::{
        future::Future,
        task::{Context, Poll, Waker},
    };
    struct Unblock(Arc<(Mutex<bool>, Condvar)>);
    impl Drop for Unblock {
        fn drop(&mut self) {
            *self.0.0.lock().unwrap() = true;
            self.0.1.notify_one();
        }
    }
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, plan, _) = prepared_plan();
    let track = audio::Settings {
        sample_rate: 48000,
        channels: 1,
    }
    .track(&plan, "Synthetic".into())
    .unwrap();
    let recording = recording(&plan, &track);
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let _unblock_on_failure = Unblock(gate.clone());
    let release = gate.clone();
    let stages = Arc::new(Mutex::new(Vec::new()));
    let seen = stages.clone();
    let (blocked, waiting) = std::sync::mpsc::sync_channel(1);
    let mut first = true;
    let (mut owner, prepared) = Finalizer::spawn_test(
        archive.clone(),
        recording.clone(),
        vec![track],
        move |stage| {
            seen.lock().unwrap().push(stage);
            if stage == FinalizerStage::BeforeClock && first {
                first = false;
                blocked.send(()).unwrap();
                let mut ready = release.0.lock().unwrap();
                while !*ready {
                    ready = release.1.wait(ready).unwrap();
                }
            }
        },
    )
    .unwrap();
    prepared.await.unwrap().unwrap();
    assert!(owner.observe_clock(&plan, sample(&clock, &plan, 1000.)));
    waiting.recv_timeout(Duration::from_secs(3)).unwrap();
    for at in 1001..1101 {
        assert!(owner.observe_clock(&plan, sample(&clock, &plan, f64::from(at))));
    }
    owner.request(End {
        sources: vec![],
        timing: None,
        track_windows: vec![],
        issues: vec!["Synthetic metadata-only fixture".into()],
    });
    assert!(!owner.observe_clock(&plan, sample(&clock, &plan, 1101.)));
    owner.request(End {
        sources: vec![],
        timing: None,
        track_windows: vec![],
        issues: vec!["must not replace the accepted end".into()],
    });
    assert!(
        !directory(root.path(), &recording)
            .join("completion.json")
            .exists()
    );
    let mut joined = Box::pin(owner.join());
    assert!(matches!(
        joined
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop())),
        Poll::Pending
    ));
    assert_eq!(
        archive
            .finish(
                &recording,
                &Completion {
                    format_version: 1,
                    recording_id: recording.recording_id,
                    participant_id: recording.participant_id,
                    finished_at: "2026-11-16T00:00:00Z".into(),
                    sources: vec![],
                    issues: vec![],
                    timing: None
                }
            )
            .err(),
        Some(OriginalError::Busy)
    );
    *gate.0.lock().unwrap() = true;
    gate.1.notify_one();
    let report = joined.await.unwrap();
    assert!(!report.complete);
    assert!(
        report
            .issues
            .iter()
            .any(|s| s.contains("Synthetic metadata-only"))
    );
    assert!(!report.issues.iter().any(|s| s.contains("must not replace")));
    assert_eq!(
        events(root.path(), &recording)
            .iter()
            .map(|e| e.local_ms)
            .collect::<Vec<_>>(),
        vec![1000., 1100.]
    );
    assert_eq!(
        *stages.lock().unwrap(),
        vec![
            FinalizerStage::BeforeClock,
            FinalizerStage::AfterClock,
            FinalizerStage::BeforeClock,
            FinalizerStage::AfterClock,
            FinalizerStage::BeforeFinish,
            FinalizerStage::BeforeReturn
        ]
    );
    assert!(!owner.observe_clock(&plan, sample(&clock, &plan, 1102.)));
}

#[tokio::test(flavor = "current_thread")]
async fn periodic_clock_finalizer_reports_storage_conflict_and_preserves_every_existing_byte() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (mut clock, plan, _) = prepared_plan();
    let track = audio::Settings {
        sample_rate: 48000,
        channels: 1,
    }
    .track(&plan, "Synthetic".into())
    .unwrap();
    let recording = recording(&plan, &track);
    let (mut owner, prepared) =
        Finalizer::spawn(archive.clone(), recording.clone(), vec![track.clone()]).unwrap();
    prepared.await.unwrap().unwrap();
    let at = 1000.;
    let wire = clock.probe(at).unwrap();
    assert!(clock.accept(
        wire,
        at + 500.1,
        at + 500.1,
        at + 0.2,
        "synthetic-multi-tests"
    ));
    let measured = sample(&clock, &plan, at + 1.);
    let (mapping, _) = measured.for_track(&plan, &track).unwrap();
    assert_ne!(mapping.id, track.clock.id);
    let base = directory(root.path(), &recording);
    let conflict = base.join("clocks").join(format!("{}.json", mapping.id));
    fs::write(&conflict, b"{\"preserve-conflicting-proof\":true}").unwrap();
    let paths = [
        base.join("recording.json"),
        base.join("clocks").join(format!("{}.json", track.clock.id)),
        base.join("tracks")
            .join(track.track_id.to_string())
            .join(track.epoch_id.to_string())
            .join("epoch.json"),
        conflict,
    ];
    let original: Vec<_> = paths
        .iter()
        .map(|p| {
            (
                p,
                fs::read(p).unwrap(),
                fs::metadata(p).unwrap().modified().unwrap(),
            )
        })
        .collect();
    assert!(owner.observe_clock(&plan, measured));
    owner.request(End {
        sources: vec![],
        timing: None,
        track_windows: vec![],
        issues: vec![],
    });
    let report = owner.join().await.unwrap();
    assert!(!report.complete);
    assert_eq!(
        report
            .issues
            .iter()
            .filter(|s| s.contains("Periodische Zeitabbildung nicht gespeichert"))
            .count(),
        1
    );
    assert!(events(root.path(), &recording).is_empty());
    for (p, bytes, modified) in original {
        assert_eq!(fs::read(p).unwrap(), bytes);
        assert_eq!(fs::metadata(p).unwrap().modified().unwrap(), modified);
    }
}
