use super::*;
use crate::original_completion_tests::completion;
use crate::original_tests::{audio, epoch, fixture};
use std::sync::atomic::{AtomicBool, Ordering};

fn export(archive: &Archive, r: &Recording, dest: &Path) -> Result<AudioExport> {
    archive.export_audio(
        r.recording_id,
        r.participant_id,
        dest,
        &AtomicBool::new(false),
        |_| {},
    )
}
fn wav(export: &AudioExport, index: usize) -> Vec<u8> {
    fs::read(export.directory.join(&export.timeline.outputs[index].file)).unwrap()
}
#[test]
fn audio_export_concatenates_verified_f32_bits_and_preserves_source_coverage_and_clocks() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let archive = Archive::open(source.path()).unwrap();
    let (r, mut t) = fixture();
    t.sample_rate = Some(1000);
    let a = [0., -0., 0.125, -0.5].repeat(500);
    let b = [1.25, -1.5, f32::MIN_POSITIVE, 0.75].repeat(500);
    let first = audio(&archive, &r, &t, 0, 0, &a).unwrap();
    let second = audio(&archive, &r, &t, 1, 1000, &b).unwrap();
    assert!(
        archive
            .finish(
                &r,
                &completion(&r, &t, &[first.clone(), second.clone()], 2000.)
            )
            .unwrap()
            .complete
    );
    let result = export(&archive, &r, dest.path()).unwrap();
    assert_eq!(result.timeline.scope, "audio");
    assert!(result.timeline.source_complete && result.timeline.coverage_verified);
    assert_eq!(result.timeline.tracks[0].clock, t.clock);
    assert!(result.timeline.omitted_tracks.is_empty());
    let out = &result.timeline.outputs[0];
    assert_eq!(result.timeline.outputs.len(), 1);
    assert_eq!(out.sample_count, 2000);
    assert_eq!(out.media_start_us, 0);
    assert_eq!(out.duration_us, 2_000_000);
    let data = wav(&result, 0);
    assert_eq!(&data[..56], &wav_header(1000, 2, 2000).unwrap());
    let expected = a
        .iter()
        .chain(&b)
        .flat_map(|v| v.to_le_bytes())
        .collect::<Vec<_>>();
    assert_eq!(&data[56..], expected);
    assert_eq!(out.sha256, format!("{:x}", Sha256::digest(&data)));
    for s in [first, second] {
        verify(
            &epoch(source.path(), &r, &t).join(s.file_name),
            s.byte_length,
            &s.sha256,
        )
        .unwrap();
    }
}
#[test]
fn audio_export_gaps_and_missing_sequences_split_without_silence_or_clock_repair() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let archive = Archive::open(source.path()).unwrap();
    let (r, mut t) = fixture();
    t.sample_rate = Some(1000);
    for (seq, start, value) in [(0, 0, 0.1), (1, 20, 0.2), (3, 30, 0.3)] {
        audio(&archive, &r, &t, seq, start, &[value; 20]).unwrap();
    }
    let result = export(&archive, &r, dest.path()).unwrap();
    assert_eq!(result.timeline.outputs.len(), 3);
    assert!(!result.timeline.source_complete);
    assert!(!result.timeline.issues.is_empty());
    assert_eq!(
        result
            .timeline
            .outputs
            .iter()
            .map(|o| o.sample_start)
            .collect::<Vec<_>>(),
        vec![0, 20, 30]
    );
    for i in 0..3 {
        assert_eq!(wav(&result, i).len(), 56 + 80);
        assert_eq!(result.timeline.outputs[i].sample_count, 10);
        let value = [0.1f32, 0.2, 0.3][i];
        assert_eq!(&wav(&result, i)[56..], value.to_le_bytes().repeat(20));
    }
}
#[test]
fn audio_export_epochs_formats_and_omitted_video_remain_explicit() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let archive = Archive::open(source.path()).unwrap();
    let (mut r, t) = fixture();
    let mut video = t.clone();
    video.track_id = Uuid::new_v4();
    video.kind = Kind::Video;
    video.codec = Codec::Avc;
    video.sample_rate = None;
    video.channels = None;
    video.width = Some(16);
    video.height = Some(16);
    video.frame_rate = Some(30.);
    video.bitrate = Some(100000.);
    r.track_ids.push(video.track_id);
    archive.prepare(&r, &video).unwrap();
    audio(&archive, &r, &t, 0, 0, &[0.1; 40]).unwrap();
    let mut next = t.clone();
    next.epoch_id = Uuid::new_v4();
    next.clock.id = Uuid::new_v4();
    next.sample_rate = Some(44100);
    next.channels = Some(1);
    next.local_start_ms = 500.;
    audio(&archive, &r, &next, 0, 0, &[0.2; 20]).unwrap();
    let result = export(&archive, &r, dest.path()).unwrap();
    assert_eq!(result.timeline.outputs.len(), 2);
    assert_eq!(result.timeline.omitted_tracks, vec![video.track_id]);
    assert!(!result.timeline.source_complete);
    assert!(
        result
            .timeline
            .outputs
            .iter()
            .any(|o| o.epoch_id == next.epoch_id && o.local_start_ms == 500.)
    );
    assert!(
        result
            .timeline
            .tracks
            .iter()
            .any(|t| t.epoch_id == next.epoch_id
                && t.sample_rate == Some(44100)
                && t.channels == Some(1))
    );
}
#[test]
fn audio_export_riff_boundary_uses_integer_sample_geometry_without_a_giant_allocation() {
    let source = tempfile::tempdir().unwrap();
    let archive = Archive::open(source.path()).unwrap();
    let (r, mut t) = fixture();
    let original = audio(&archive, &r, &t, 0, 0, &[0.1; 20]).unwrap();
    for channels in [1, 2, 32] {
        t.channels = Some(channels);
        let frames = (MAX_SEGMENT_BYTES - 56) / (u64::from(channels) * 4);
        let mut report = archive.scan(r.recording_id, r.participant_id).unwrap();
        report.tracks = vec![t.clone()];
        report.segments = (0..17)
            .map(|i| {
                let mut s = original.clone();
                s.sequence = i;
                s.sample_start = Some(u64::from(i) * frames);
                s.sample_count = Some(frames);
                s
            })
            .collect();
        let groups = plan::groups(&report).unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].parts.len(), 16);
        assert_eq!(groups[1].parts.len(), 1);
        for g in groups {
            let h = wav_header(48000, channels, g.frames.try_into().unwrap()).unwrap();
            assert_eq!(
                u64::from(u32::from_le_bytes(h[4..8].try_into().unwrap())),
                48 + g.frames * u64::from(channels) * 4
            );
        }
    }
}
#[test]
fn audio_export_rejects_overlaps_and_hash_valid_but_wrong_wav_headers() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let archive = Archive::open(source.path()).unwrap();
    let (r, t) = fixture();
    let s = audio(&archive, &r, &t, 0, 0, &[0.1; 40]).unwrap();
    audio(&archive, &r, &t, 1, 10, &[0.2; 40]).unwrap();
    assert_eq!(
        export(&archive, &r, dest.path()).unwrap_err(),
        Error::Conflict
    );
    // Separate fixtures present a valid cryptographic receipt for a
    // semantically invalid LocalTake WAV.
    for offset in [0, 4, 20, 22, 24, 32, 44, 52] {
        let dir = tempfile::tempdir().unwrap();
        let a = Archive::open(dir.path()).unwrap();
        let (r, t) = fixture();
        let mut receipt = audio(&a, &r, &t, 0, 0, &[0.1; 40]).unwrap();
        let base = epoch(dir.path(), &r, &t);
        let path = base.join(&receipt.file_name);
        let mut bytes = fs::read(&path).unwrap();
        bytes[offset] ^= 1;
        fs::write(&path, &bytes).unwrap();
        receipt.sha256 = format!("{:x}", Sha256::digest(bytes));
        fs::write(
            base.join(receipt.receipt_name()),
            serde_json::to_vec(&receipt).unwrap(),
        )
        .unwrap();
        assert_eq!(
            a.scan(r.recording_id, r.participant_id)
                .unwrap()
                .segments
                .len(),
            1
        );
        assert_eq!(
            export(&a, &r, dest.path()).unwrap_err(),
            Error::Invalid,
            "offset {offset}"
        );
    }
    verify(
        &epoch(source.path(), &r, &t).join(s.file_name),
        s.byte_length,
        &s.sha256,
    )
    .unwrap();
}
#[test]
fn audio_export_rechecks_copy_integrity_and_snapshot_before_publishing_the_timeline() {
    for mutate_media in [true, false] {
        let source = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let archive = Archive::open(source.path()).unwrap();
        let (r, t) = fixture();
        let segment = audio(&archive, &r, &t, 0, 0, &[0.1; 40]).unwrap();
        let result = archive.export_audio(
            r.recording_id,
            r.participant_id,
            dest.path(),
            &AtomicBool::new(false),
            |stage| {
                if mutate_media && stage == AudioExportStage::SourceVerified {
                    let path = epoch(source.path(), &r, &t).join(&segment.file_name);
                    let mut data = fs::read(&path).unwrap();
                    data[56] ^= 1;
                    fs::write(path, data).unwrap();
                }
                if !mutate_media && stage == AudioExportStage::OutputPublished {
                    let mut changed = r.clone();
                    changed.participant_name = "Changed in test".into();
                    fs::write(
                        archive
                            .participant(r.recording_id, r.participant_id, false)
                            .unwrap()
                            .join("recording.json"),
                        serde_json::to_vec(&changed).unwrap(),
                    )
                    .unwrap();
                }
            },
        );
        assert_eq!(
            result.unwrap_err(),
            if mutate_media {
                Error::Checksum
            } else {
                Error::Conflict
            }
        );
        for entry in fs::read_dir(dest.path()).unwrap() {
            assert!(!entry.unwrap().path().join("audio-timeline.json").exists());
        }
    }
}
#[test]
fn audio_export_cancelled_stages_can_retry_and_final_commit_wins_a_late_cancel() {
    for stage in [
        AudioExportStage::SourceVerified,
        AudioExportStage::OutputSynced,
        AudioExportStage::OutputPublished,
        AudioExportStage::TimelineSynced,
        AudioExportStage::TimelinePublished,
    ] {
        let source = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let archive = Archive::open(source.path()).unwrap();
        let (r, t) = fixture();
        audio(&archive, &r, &t, 0, 0, &[0.1; 40]).unwrap();
        let cancel = AtomicBool::new(false);
        let first = archive.export_audio(
            r.recording_id,
            r.participant_id,
            dest.path(),
            &cancel,
            |s| {
                if s == stage {
                    cancel.store(true, Ordering::Release);
                }
            },
        );
        if stage == AudioExportStage::TimelinePublished {
            assert!(first.is_ok());
        } else {
            assert_eq!(first.unwrap_err(), Error::Cancelled);
            for entry in fs::read_dir(dest.path()).unwrap() {
                assert!(!entry.unwrap().path().join("audio-timeline.json").exists());
            }
        }
        let retry = export(&archive, &r, dest.path()).unwrap();
        assert_eq!(retry.timeline.outputs.len(), 1);
        assert!(retry.directory.join("audio-timeline.json").exists());
    }
}
#[test]
fn audio_export_repeats_without_replacing_files_and_preserves_changed_outputs_and_marker() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let archive = Archive::open(source.path()).unwrap();
    let (r, t) = fixture();
    audio(&archive, &r, &t, 0, 0, &[0.1; 40]).unwrap();
    let first = export(&archive, &r, dest.path()).unwrap();
    let path = first.directory.join(&first.timeline.outputs[0].file);
    let original = fs::read(&path).unwrap();
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    let second = export(&archive, &r, dest.path()).unwrap();
    assert_eq!(first.timeline, second.timeline);
    assert_eq!(modified, fs::metadata(&path).unwrap().modified().unwrap());
    let mut damaged = original.clone();
    damaged[56] ^= 1;
    fs::write(&path, &damaged).unwrap();
    assert_eq!(
        export(&archive, &r, dest.path()).unwrap_err(),
        Error::Conflict
    );
    assert_eq!(fs::read(&path).unwrap(), damaged);
    fs::write(&path, original).unwrap();
    let marker = first.directory.join("audio-timeline.json");
    let changed = b"foreign derived marker";
    fs::write(&marker, changed).unwrap();
    assert_eq!(
        export(&archive, &r, dest.path()).unwrap_err(),
        Error::Conflict
    );
    assert_eq!(fs::read(marker).unwrap(), changed);
}
#[test]
fn audio_export_respects_source_and_destination_leases_and_rejects_original_destination() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let archive = Archive::open(source.path()).unwrap();
    let (r, t) = fixture();
    audio(&archive, &r, &t, 0, 0, &[0.1; 40]).unwrap();
    let capture = archive.capture_lease(&r).unwrap();
    assert_eq!(export(&archive, &r, dest.path()).unwrap_err(), Error::Busy);
    drop(capture);
    assert_eq!(
        export(&archive, &r, source.path()).unwrap_err(),
        Error::Invalid
    );
    let first = export(&archive, &r, dest.path()).unwrap();
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .open(first.directory.join("export.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    assert_eq!(export(&archive, &r, dest.path()).unwrap_err(), Error::Busy);
    drop(lock);
    assert!(export(&archive, &r, dest.path()).is_ok());
}
#[test]
fn audio_export_metadata_budget_is_explicit_and_checked_without_collecting_a_json_copy() {
    assert_eq!(
        output::encode(&"x".repeat(output::METADATA as usize), std::io::sink()).unwrap_err(),
        Error::Limit
    );
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let archive = Archive::open(source.path()).unwrap();
    let (r, t) = fixture();
    archive.prepare(&r, &t).unwrap();
    assert_eq!(export(&archive, &r, dest.path()).unwrap_err(), Error::Empty);
    assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 0);
}
