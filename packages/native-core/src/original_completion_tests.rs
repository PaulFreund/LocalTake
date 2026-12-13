use crate::{
    original_tests::{audio, epoch, fixture},
    originals::*,
};
use std::{fs, sync::atomic::AtomicBool};

pub(crate) fn completion(r: &Recording, t: &Track, segments: &[Segment], stop: f64) -> Completion {
    let duration = segments.iter().map(|s| s.media_duration_us).sum::<u64>() as f64 / 1e6;
    Completion {
        format_version: 1,
        recording_id: r.recording_id,
        participant_id: r.participant_id,
        finished_at: "2026-11-03T02:00:00.000Z".into(),
        sources: vec![SourceStatus {
            track_id: t.track_id,
            label: t.label.clone(),
            kind: t.kind,
            state: SourceState::Saved,
            saved_seconds: duration,
            captured_seconds: duration,
            bytes: segments.iter().map(|s| s.byte_length).sum(),
            segments: segments.len() as u32,
            error: None,
            warning: None,
        }],
        issues: Vec::new(),
        timing: Some(CaptureWindow {
            start_ms: 0.0,
            stop_ms: stop,
        }),
    }
}
pub(crate) fn one_second(archive: &Archive) -> (Recording, Track, Segment, Completion) {
    let (r, mut t) = fixture();
    t.sample_rate = Some(1000);
    let segment = audio(archive, &r, &t, 0, 0, &[0.25, 0.5].repeat(1000)).unwrap();
    let c = completion(&r, &t, std::slice::from_ref(&segment), 1000.0);
    (r, t, segment, c)
}
#[test]
fn a_complete_stop_is_immutable_reopens_and_blocks_new_writers() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (r, t, _, c) = one_second(&archive);
    assert!(
        !archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .complete
    );
    let report = archive.finish(&r, &c).unwrap();
    assert!(report.complete, "{:?}", report.issues);
    assert!(report.coverage_verified);
    assert!(archive.finish(&r, &c).unwrap().complete);
    assert_eq!(
        archive.audio(&r, &t, 1, 1000).err(),
        Some(OriginalError::Conflict)
    );
    let mut changed = c.clone();
    changed.finished_at = "2026-11-03T02:00:01.000Z".into();
    assert_eq!(
        archive.finish(&r, &changed).err(),
        Some(OriginalError::Conflict)
    );
    drop(archive);
    let archive = Archive::open(dir.path()).unwrap();
    assert!(
        archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .complete
    );
}
#[test]
fn stop_cannot_overtake_an_active_writer_or_create_its_completion_early() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (r, t, first, mut c) = one_second(&archive);
    let mut writer = archive.audio(&r, &t, 1, 1000).unwrap();
    writer.samples(&[0.25, 0.5].repeat(1000)).unwrap();
    assert_eq!(archive.finish(&r, &c).err(), Some(OriginalError::Busy));
    assert!(
        !epoch(dir.path(), &r, &t)
            .ancestors()
            .nth(3)
            .unwrap()
            .join("completion.json")
            .exists()
    );
    let second = writer.finish(|_| {}).unwrap();
    c = completion(&r, &t, &[first, second], 2000.0);
    assert!(archive.finish(&r, &c).unwrap().complete);
}
#[test]
fn capture_owner_blocks_finalization_between_writers_and_cannot_reopen_a_completed_take() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (r, _, _, completion) = one_second(&archive);
    let capture = archive.capture_lease(&r).unwrap();
    assert_eq!(
        archive.finish(&r, &completion).err(),
        Some(OriginalError::Busy)
    );
    assert!(
        !archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .complete
    );
    drop(capture);
    assert!(archive.finish(&r, &completion).unwrap().complete);
    assert_eq!(
        archive.capture_lease(&r).err(),
        Some(OriginalError::Conflict)
    );
}

#[test]
fn resuming_an_unfinished_recording_keeps_the_old_segments_and_requires_an_exclusive_lease() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (previous, old, original, mut finish) = one_second(&archive);
    let media = epoch(dir.path(), &previous, &old).join(&original.file_name);
    let original_bytes = fs::read(&media).unwrap();
    let mut pending_segment = archive.audio(&previous, &old, 1, 1000).unwrap();
    pending_segment.samples(&[0.5, 0.25].repeat(1000)).unwrap();
    let interrupted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pending_segment.finish(|stage| {
            if stage == CommitStage::MediaSynced {
                panic!("synthetic finalized predecessor segment");
            }
        })
    }));
    assert!(interrupted.is_err());
    let mut new = old.clone();
    new.track_id = uuid::Uuid::new_v4();
    new.epoch_id = uuid::Uuid::new_v4();
    new.clock.id = uuid::Uuid::new_v4();
    new.clock.offset_ms = 3990.;
    let request = Recording {
        track_ids: vec![new.track_id],
        ..previous.clone()
    };
    let tracks = std::slice::from_ref(&new);

    let handle = archive.capture_lease(&previous).unwrap();
    assert_eq!(
        archive.resume_capture(&request, tracks),
        Err(OriginalError::Busy)
    );
    drop(handle);
    let wrong_room = Recording {
        room_id: Some(uuid::Uuid::new_v4()),
        ..request.clone()
    };
    assert_eq!(
        archive.resume_capture(&wrong_room, tracks),
        Err(OriginalError::Conflict)
    );

    drop(archive);
    let archive = Archive::open(dir.path()).unwrap();
    let pending = archive.prepare_resume_capture(&request, tracks).unwrap();
    let during_prepare = archive
        .scan(previous.recording_id, previous.participant_id)
        .unwrap();
    assert_eq!(during_prepare.recording, previous);
    assert_eq!(during_prepare.segments, vec![original.clone()]);
    assert_eq!(
        archive.audio(&previous, &old, 1, 1000).err(),
        Some(OriginalError::Busy)
    );
    let (continued, lease) = pending.start().unwrap();
    assert_eq!(continued.track_ids, vec![old.track_id, new.track_id]);
    assert_eq!(
        archive.audio(&previous, &old, 1, 1000).err(),
        Some(OriginalError::Conflict)
    );
    assert_eq!(
        archive.append_capture_track(&previous, &new),
        Err(OriginalError::Conflict)
    );
    assert_eq!(
        archive.resume_capture(&request, tracks),
        Err(OriginalError::Busy)
    );
    let appended = audio(&archive, &continued, &new, 0, 0, &[0.5, 0.25].repeat(1000)).unwrap();
    let mut added = new.clone();
    added.track_id = uuid::Uuid::new_v4();
    added.epoch_id = uuid::Uuid::new_v4();
    let expanded = archive.append_capture_track(&continued, &added).unwrap();
    let next = audio(&archive, &continued, &new, 1, 1000, &[0.25, 0.5].repeat(1000)).unwrap();
    let third = audio(&archive, &expanded, &added, 0, 1000, &[0.5, 0.25].repeat(1000)).unwrap();
    drop(lease);
    drop(archive);
    let archive = Archive::open(dir.path()).unwrap();
    assert_eq!(
        archive.audio(&expanded, &old, 1, 1000).err(),
        Some(OriginalError::Conflict)
    );
    let recovered = archive
        .recover_checked(
            expanded.recording_id,
            expanded.participant_id,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert_eq!(recovered.recovery.repaired, 1);
    let repaired = recovered
        .report
        .segments
        .into_iter()
        .find(|segment| segment.track_id == old.track_id && segment.sequence == 1)
        .unwrap();
    finish.timing = None;
    finish.sources = completion(
        &expanded,
        &old,
        &[original.clone(), repaired.clone()],
        2000.,
    )
    .sources;
    finish.sources[0].state = SourceState::Partial;
    finish.sources.extend(
        completion(&expanded, &new, &[appended.clone(), next.clone()], 2000.).sources,
    );
    finish.sources.extend(
        completion(&expanded, &added, std::slice::from_ref(&third), 2000.).sources,
    );
    let result = archive.finish(&expanded, &finish).unwrap();
    assert!(!result.complete);
    assert!(!result.coverage_verified);
    assert!(result.segments.contains(&original));
    assert!(result.segments.contains(&repaired));
    assert!(result.segments.contains(&appended));
    assert!(result.segments.contains(&next));
    assert!(result.segments.contains(&third));
    assert_eq!(result.segments.len(), 5);
    assert_eq!(fs::read(media).unwrap(), original_bytes);
    assert_eq!(
        archive.resume_capture(&request, tracks),
        Err(OriginalError::Conflict)
    );
}
#[test]
fn finishing_an_intentionally_removed_source_seals_only_the_expected_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (r, t, segment, mut c) = one_second(&archive);
    c.timing.as_mut().unwrap().stop_ms = 3000.0;
    let window = TrackWindow {
        track_id: t.track_id,
        start_ms: 0.0,
        stop_ms: 1000.0,
    };
    let media = epoch(dir.path(), &r, &t).join(&segment.file_name);
    let bytes = fs::read(&media).unwrap();
    let capture = archive.capture_lease(&r).unwrap();
    assert_eq!(
        archive.finish_with_track_windows(&r, &c, &[window]).err(),
        Some(OriginalError::Busy)
    );
    drop(capture);
    let report = archive
        .finish_with_track_windows(&r, &c, &[window])
        .unwrap();
    assert!(
        report.complete && report.coverage_verified,
        "{:?}",
        report.issues
    );
    assert_eq!(report.recording.track_windows, vec![window]);
    assert_eq!(report.segments, vec![segment]);
    assert_eq!(fs::read(media).unwrap(), bytes);
    assert!(
        archive
            .finish_with_track_windows(&r, &c, &[window])
            .unwrap()
            .complete
    );
    let changed = TrackWindow {
        stop_ms: 1100.0,
        ..window
    };
    assert_eq!(
        archive.finish_with_track_windows(&r, &c, &[changed]).err(),
        Some(OriginalError::Conflict)
    );
    assert_eq!(archive.finish(&r, &c).err(), Some(OriginalError::Conflict));
}

#[test]
fn appending_a_track_preserves_older_writer_bindings_and_seals_the_expanded_take() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (initial, first, before, _) = one_second(&archive);
    let lease = archive.capture_lease(&initial).unwrap();
    let mut second = first.clone();
    second.track_id = uuid::Uuid::new_v4();
    second.epoch_id = uuid::Uuid::new_v4();
    let mut old_writer = archive.audio(&initial, &first, 1, 1000).unwrap();
    old_writer.samples(&[0.25, 0.5].repeat(1000)).unwrap();
    let expanded = archive.append_capture_track(&initial, &second).unwrap();
    assert_eq!(
        archive.append_capture_track(&initial, &second),
        Ok(expanded.clone())
    );
    let mut competing = second.clone();
    competing.track_id = uuid::Uuid::new_v4();
    assert_eq!(
        archive.append_capture_track(&initial, &competing),
        Err(OriginalError::Conflict)
    );
    let middle = old_writer.finish(|_| {}).unwrap();
    let after = audio(
        &archive, &initial, &first, 2, 2000, &[0.25, 0.5].repeat(1000),
    ).unwrap();
    let late = audio(
        &archive, &expanded, &second, 0, 1000, &[0.25, 0.5].repeat(2000),
    ).unwrap();
    let mut end = completion(&expanded, &first, &[before, middle, after], 3000.);
    end.sources.extend(completion(&expanded, &second, &[late], 3000.).sources);
    let windows = [TrackWindow {
        track_id: second.track_id,
        start_ms: 1000.,
        stop_ms: 3000.,
    }];
    assert_eq!(
        archive.finish_with_track_windows(&expanded, &end, &windows).err(),
        Some(OriginalError::Busy)
    );
    drop(lease);
    let report = archive.finish_with_track_windows(&expanded, &end, &windows).unwrap();
    assert!(report.complete && report.coverage_verified, "{:?}", report.issues);
    assert_eq!(report.recording.track_ids.len(), 2);
    assert_eq!(report.segments.len(), 4);
    assert_eq!(
        archive.append_capture_track(&expanded, &competing),
        Err(OriginalError::Conflict)
    );
}

#[test]
fn short_track_window_requires_positive_media_overlap() {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../protocol/fixtures/recording-lifecycle-v1.json"
    ))
    .unwrap();
    assert_eq!(vectors["version"], 1);
    for example in vectors["coverage"].as_array().unwrap() {
        let first_sample = example["firstSampleMs"].as_u64().unwrap();
        let complete = example["complete"].as_bool().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let archive = Archive::open(dir.path()).unwrap();
        let (r, mut track) = fixture();
        track.sample_rate = Some(1000);
        let segment = audio(
            &archive,
            &r,
            &track,
            0,
            first_sample,
            &[0.25, 0.5].repeat(example["mediaDurationMs"].as_u64().unwrap() as usize),
        )
        .unwrap();
        let end = completion(&r, &track, &[segment], 300.);
        let window = TrackWindow {
            track_id: track.track_id,
            start_ms: example["startMs"].as_f64().unwrap(),
            stop_ms: example["stopMs"].as_f64().unwrap(),
        };
        let report = archive
            .finish_with_track_windows(&r, &end, &[window])
            .unwrap();
        assert_eq!(
            report.complete, complete,
            "first sample {first_sample}: {:?}",
            report.issues
        );
        assert_eq!(
            archive
                .scan(r.recording_id, r.participant_id)
                .unwrap()
                .complete,
            complete
        );
    }
}

#[test]
fn wrong_source_counts_bytes_duration_kind_or_error_keep_a_stop_partial() {
    for case in 0..7 {
        let dir = tempfile::tempdir().unwrap();
        let archive = Archive::open(dir.path()).unwrap();
        let (r, _t, _, mut c) = one_second(&archive);
        match case {
            0 => c.sources[0].segments += 1,
            1 => c.sources[0].bytes += 1,
            2 => c.sources[0].saved_seconds += 0.1,
            3 => c.sources[0].kind = Kind::Video,
            4 => c.sources[0].error = Some("synthetic source failure".into()),
            5 => c.sources.clear(),
            _ => c.sources[0].captured_seconds = 0.0,
        }
        let report = archive.finish(&r, &c).unwrap();
        assert!(!report.complete, "case {case}");
        assert!(!report.issues.is_empty());
    }
}
#[test]
fn unknown_or_nonfinite_completion_data_is_rejected_before_publication() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (r, _t, _, mut c) = one_second(&archive);
    c.participant_id = uuid::Uuid::new_v4();
    assert_eq!(archive.finish(&r, &c).err(), Some(OriginalError::Invalid));
    c.participant_id = r.participant_id;
    c.sources.push(c.sources[0].clone());
    assert_eq!(archive.finish(&r, &c).err(), Some(OriginalError::Invalid));
    c.sources.pop();
    c.timing.as_mut().unwrap().stop_ms = f64::NAN;
    assert_eq!(archive.finish(&r, &c).err(), Some(OriginalError::Invalid));
}
#[test]
fn old_completion_without_a_time_window_stays_unverified_and_warning_alone_does_not_fail() {
    for timing in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let archive = Archive::open(dir.path()).unwrap();
        let (r, _t, _, mut c) = one_second(&archive);
        c.sources[0].warning = Some("synthetic timing note".into());
        if !timing {
            c.timing = None;
        }
        let report = archive.finish(&r, &c).unwrap();
        assert_eq!(report.complete, timing);
        assert_eq!(report.coverage_verified, timing);
        if timing {
            assert_eq!(report.warnings.len(), 1);
        }
    }
}
#[test]
fn a_changed_web_track_is_verified_against_its_own_intended_window() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (mut r, mut t) = fixture();
    r.track_windows.push(TrackWindow {
        track_id: t.track_id,
        start_ms: 1000.0,
        stop_ms: 2000.0,
    });
    t.local_start_ms = 1000.0;
    t.sample_rate = Some(1000);
    let segment = audio(&archive, &r, &t, 0, 0, &[0.25, 0.5].repeat(1000)).unwrap();
    let early = completion(&r, &t, std::slice::from_ref(&segment), 1500.0);
    assert_eq!(
        archive.finish(&r, &early).err(),
        Some(OriginalError::Invalid)
    );
    let completed = completion(&r, &t, &[segment], 3000.0);
    let untimed = Completion {
        timing: None,
        ..completed.clone()
    };
    assert_eq!(
        archive.finish(&r, &untimed).err(),
        Some(OriginalError::Invalid)
    );
    let report = archive.finish(&r, &completed).unwrap();
    assert!(
        report.complete && report.coverage_verified,
        "{:?}", report.issues
    );
}
#[test]
fn epoch_overlap_cannot_disguise_missing_recording_time() {
    for offset in [0.0, 1000.0, 1500.0] {
        let dir = tempfile::tempdir().unwrap();
        let archive = Archive::open(dir.path()).unwrap();
        let (r, mut t, first, _) = one_second(&archive);
        t.epoch_id = uuid::Uuid::new_v4();
        t.clock.id = uuid::Uuid::new_v4();
        t.local_start_ms = offset;
        let second = audio(&archive, &r, &t, 0, 0, &[0.25, 0.5].repeat(1000)).unwrap();
        let c = completion(&r, &t, &[first, second], 2000.0);
        let report = archive.finish(&r, &c).unwrap();
        assert_eq!(
            report.complete,
            offset == 1000.0,
            "offset {offset}: {:?}",
            report.issues
        );
    }
}
#[test]
fn a_valid_stop_is_invalidated_by_later_media_or_auxiliary_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (r, t, segment, c) = one_second(&archive);
    assert!(archive.finish(&r, &c).unwrap().complete);
    let base = epoch(dir.path(), &r, &t)
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf();
    let aux = base
        .join("clocks")
        .join(format!("{}.json", uuid::Uuid::new_v4()));
    fs::write(&aux, b"{}").unwrap();
    assert!(
        !archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .complete
    );
    fs::remove_file(aux).unwrap();
    let path = epoch(dir.path(), &r, &t).join(&segment.file_name);
    let mut changed = fs::read(&path).unwrap();
    changed[56] ^= 1;
    fs::write(&path, &changed).unwrap();
    assert!(
        !archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .complete
    );
    assert_eq!(fs::read(path).unwrap(), changed);
}
#[test]
fn different_clock_epochs_cannot_certify_one_continuous_recording_window() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let (r, mut t, first, _) = one_second(&archive);
    t.epoch_id = uuid::Uuid::new_v4();
    t.clock.id = uuid::Uuid::new_v4();
    t.clock.epoch = "different-clock-origin".into();
    t.local_start_ms = 1000.0;
    let second = audio(&archive, &r, &t, 0, 0, &[0.25, 0.5].repeat(1000)).unwrap();
    let c = completion(&r, &t, &[first, second], 2000.0);
    let report = archive.finish(&r, &c).unwrap();
    assert!(!report.complete);
    assert!(report.issues.iter().any(|s| s.contains("Zeitbasenwechsel")));
}
