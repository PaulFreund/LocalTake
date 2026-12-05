use crate::originals::*;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub(crate) fn fixture() -> (Recording, Track) {
    let track_id = Uuid::new_v4();
    let recording = Recording {
        format_version: 1,
        recording_id: Uuid::new_v4(),
        participant_id: Uuid::new_v4(),
        participant_name: "Synthetic".into(),
        created_at: "2026-11-03T00:00:00.000Z".into(),
        app_version: "native-test".into(),
        track_ids: vec![track_id],
        track_windows: Vec::new(),
        room_id: Some(Uuid::new_v4()),
        session_name: Some("Native original test".into()),
        session_started_at: Some("2026-11-03T00:00:00.000Z".into()),
        purpose: Some("recording".into()),
    };
    let track = Track {
        format_version: 1,
        track_id,
        epoch_id: Uuid::new_v4(),
        label: "Synthetic audio".into(),
        kind: Kind::Audio,
        codec: Codec::PcmF32,
        width: None,
        height: None,
        frame_rate: None,
        bitrate: None,
        sample_rate: Some(48000),
        channels: Some(2),
        local_start_ms: 0.0,
        clock: Clock {
            id: Uuid::new_v4(),
            epoch: "synthetic-clock".into(),
            local_ms: 0.0,
            offset_ms: 0.0,
            drift: 1.0,
            uncertainty_ms: 0.1,
            samples: 8,
        },
        settings: BTreeMap::new(),
    };
    (recording, track)
}
pub(crate) fn epoch(root: &Path, r: &Recording, t: &Track) -> PathBuf {
    root.join("local")
        .join(r.recording_id.to_string())
        .join(r.participant_id.to_string())
        .join("tracks")
        .join(t.track_id.to_string())
        .join(t.epoch_id.to_string())
}
pub(crate) fn audio(
    archive: &Archive,
    r: &Recording,
    t: &Track,
    sequence: u32,
    start: u64,
    data: &[f32],
) -> Result<Segment> {
    let mut writer = archive.audio(r, t, sequence, start)?;
    writer.samples(data)?;
    writer.finish(|_| {})
}

#[test]
fn reader_accepts_web_padding_and_longer_segments_without_weakening_native_writer_caps() {
    let (r, t) = fixture();
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(dir.path()).unwrap();
    let mut segment = audio(&archive, &r, &t, 0, 0, &[0.125; 480]).unwrap();
    segment.file_name = "000000_000000000000us.wav".into();
    segment.sample_count = Some(5 * 48000);
    segment.media_duration_us = 5_000_000;
    assert!(segment.validate(&r, &t).is_ok());
    segment.file_name = "000001_000000000000us.wav".into();
    assert_eq!(segment.validate(&r, &t), Err(OriginalError::Invalid));
    let mut writer = archive.audio(&r, &t, 1, 0).unwrap();
    assert!(writer.samples(&vec![0.125; 5 * 48000 * 2]).is_err());
}
pub(crate) fn video_fixture() -> (Recording, Track, Vec<u8>) {
    let (r, mut t) = fixture();
    t.kind = Kind::Video;
    t.codec = Codec::Avc;
    t.width = Some(320);
    t.height = Some(180);
    t.sample_rate = None;
    t.channels = None;
    // Container unit data, not a claim of decoded video. Actual browser-made
    // H.264 is decoded independently by native-originals-smoke.mjs.
    (
        r,
        t,
        vec![
            1, 0x42, 0xe0, 0x1f, 0xff, 0xe1, 0, 4, 0x67, 0x42, 0xe0, 0x1f, 1, 0, 2, 0x68, 0x80,
        ],
    )
}
#[test]
fn float_wav_commit_reopens_exact_samples_and_returns_only_after_all_stages() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    let data = [0.0, -0.0, 0.25, -0.5, 0.75, -1.0, 1.0, 0.125];
    let mut writer = archive.audio(&r, &t, 0, 0).unwrap();
    writer.samples(&data[..4]).unwrap();
    writer.samples(&data[4..]).unwrap();
    let mut stages = Vec::new();
    let receipt = writer.finish(|s| stages.push(s)).unwrap();
    assert_eq!(
        stages,
        vec![
            CommitStage::MediaSynced,
            CommitStage::MediaPublished,
            CommitStage::ReceiptPublished
        ]
    );
    let bytes = fs::read(epoch(dir.path(), &r, &t).join(&receipt.file_name)).unwrap();
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize,
        bytes.len() - 8
    );
    assert_eq!(u16::from_le_bytes(bytes[20..22].try_into().unwrap()), 3);
    assert_eq!(&bytes[36..40], b"fact");
    assert_eq!(u32::from_le_bytes(bytes[44..48].try_into().unwrap()), 4);
    assert_eq!(
        bytes[56..],
        data.iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>()
    );
    drop(archive);
    let reopened = Archive::open(dir.path()).unwrap();
    let report = reopened.scan(r.recording_id, r.participant_id).unwrap();
    assert_eq!(report.segments, vec![receipt]);
    assert!(report.uncommitted.is_empty());
    assert!(!report.complete);
}
#[test]
fn retry_is_idempotent_and_repairs_only_a_missing_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    let receipt = audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).unwrap();
    assert_eq!(
        audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).unwrap(),
        receipt
    );
    let path = epoch(dir.path(), &r, &t);
    let before = fs::read(path.join(&receipt.file_name)).unwrap();
    fs::remove_file(path.join(receipt.file_name.replace(".wav", ".segment.json"))).unwrap();
    assert_eq!(
        audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).unwrap(),
        receipt
    );
    assert_eq!(fs::read(path.join(&receipt.file_name)).unwrap(), before);
    let report = archive.scan(r.recording_id, r.participant_id).unwrap();
    assert_eq!(report.segments.len(), 1);
    assert!(report.uncommitted.is_empty());
    assert!(fs::read_dir(path).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".uncommitted-")
    }));
}
#[test]
fn failed_publication_retains_media_and_never_counts_it_as_committed() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    let mut writer = archive.audio(&r, &t, 0, 0).unwrap();
    writer.samples(&[0.25, 0.5]).unwrap();
    let killed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        writer.finish(|stage| {
            if stage == CommitStage::MediaPublished {
                panic!("synthetic interrupted receipt")
            }
        })
    }));
    assert!(killed.is_err());
    let report = archive.scan(r.recording_id, r.participant_id).unwrap();
    assert!(report.segments.is_empty());
    assert_eq!(report.uncommitted.len(), 1);
    audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).unwrap();
    assert_eq!(
        archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .segments
            .len(),
        1
    );
}
#[test]
fn abandoned_writer_and_invalid_input_leave_recoverable_uncommitted_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    let mut writer = archive.audio(&r, &t, 0, 0).unwrap();
    writer.samples(&[0.25, 0.5]).unwrap();
    drop(writer);
    let mut writer = archive.audio(&r, &t, 0, 0).unwrap();
    assert_eq!(
        writer.samples(&[f32::NAN, 0.5]),
        Err(OriginalError::Invalid)
    );
    assert_eq!(writer.finish(|_| {}).err(), Some(OriginalError::Empty));
    let report = archive.scan(r.recording_id, r.participant_id).unwrap();
    assert!(report.segments.is_empty());
    assert_eq!(report.uncommitted.len(), 2);
    assert_eq!(
        archive
            .recover(r.recording_id, r.participant_id)
            .unwrap()
            .repaired,
        0
    );
    assert_eq!(
        archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .uncommitted
            .len(),
        2
    );
}
#[test]
fn recovery_uses_finalized_disk_candidates_without_resupplying_source_samples() {
    for boundary in [
        CommitStage::MediaSynced,
        CommitStage::MediaPublished,
        CommitStage::ReceiptPublished,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (r, t) = fixture();
        let archive = Archive::open(dir.path()).unwrap();
        let mut writer = archive.audio(&r, &t, 0, 0).unwrap();
        writer.samples(&[0.25, 0.5]).unwrap();
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| writer.finish(|stage| {
                if stage == boundary {
                    panic!("synthetic process boundary");
                }
            })))
            .is_err()
        );
        drop(archive);
        let archive = Archive::open(dir.path()).unwrap();
        let recovery = archive.recover(r.recording_id, r.participant_id).unwrap();
        assert!(recovery.issues.is_empty(), "{:?}", recovery.issues);
        assert_eq!(
            recovery.repaired,
            usize::from(boundary != CommitStage::ReceiptPublished)
        );
        let report = archive.scan(r.recording_id, r.participant_id).unwrap();
        assert_eq!(report.segments.len(), 1);
        assert!(report.uncommitted.is_empty());
        assert!(!report.complete);
        assert_eq!(
            archive
                .recover(r.recording_id, r.participant_id)
                .unwrap()
                .repaired,
            0
        );
        let bytes =
            fs::read(epoch(dir.path(), &r, &t).join(&report.segments[0].file_name)).unwrap();
        assert_eq!(
            &bytes[56..],
            &[0.25f32.to_le_bytes(), 0.5f32.to_le_bytes()].concat()
        );
    }
}
#[test]
fn changed_pcm_payload_before_finalization_is_not_certified_or_recoverable() {
    use std::io::{Seek, SeekFrom, Write};
    let dir = tempfile::tempdir().unwrap();
    let (r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    let mut writer = archive.audio(&r, &t, 0, 0).unwrap();
    writer.samples(&[0.25, 0.5]).unwrap();
    let path = fs::read_dir(epoch(dir.path(), &r, &t))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "wav"))
        .unwrap();
    let mut changed = fs::OpenOptions::new().write(true).open(&path).unwrap();
    changed.seek(SeekFrom::Start(56)).unwrap();
    changed.write_all(&[1]).unwrap();
    changed.sync_all().unwrap();
    drop(changed);
    assert_eq!(writer.finish(|_| {}).err(), Some(OriginalError::Checksum));
    assert_eq!(
        archive
            .recover(r.recording_id, r.participant_id)
            .unwrap()
            .repaired,
        0
    );
    let report = archive.scan(r.recording_id, r.participant_id).unwrap();
    assert!(report.segments.is_empty());
    assert_eq!(report.uncommitted.len(), 1);
    assert!(path.exists());
}
#[test]
fn corrupted_original_is_retained_and_a_retry_cannot_replace_it() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    let receipt = audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).unwrap();
    let path = epoch(dir.path(), &r, &t).join(&receipt.file_name);
    let mut bytes = fs::read(&path).unwrap();
    bytes[57] ^= 1;
    fs::write(&path, &bytes).unwrap();
    assert_eq!(
        audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).err(),
        Some(OriginalError::Conflict)
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let report = archive.scan(r.recording_id, r.participant_id).unwrap();
    assert!(report.segments.is_empty());
    assert!(!report.uncommitted.is_empty());
}
#[test]
fn corruption_between_publication_and_receipt_cannot_produce_a_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    let path = epoch(dir.path(), &r, &t).join("000000_0000000000us.wav");
    let mut writer = archive.audio(&r, &t, 0, 0).unwrap();
    writer.samples(&[0.25, 0.5]).unwrap();
    let result = writer.finish(|stage| {
        if stage == CommitStage::MediaPublished {
            fs::write(&path, b"changed").unwrap();
        }
    });
    assert_eq!(result.err(), Some(OriginalError::Checksum));
    assert!(
        archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .segments
            .is_empty()
    );
}
#[test]
fn a_real_receipt_write_failure_retains_the_published_original_for_retry() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    archive.prepare(&r, &t).unwrap();
    let receipt_path = epoch(dir.path(), &r, &t).join("000000_0000000000us.segment.json");
    fs::create_dir(&receipt_path).unwrap();
    assert_eq!(
        audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).err(),
        Some(OriginalError::Storage)
    );
    let report = archive.scan(r.recording_id, r.participant_id).unwrap();
    assert!(report.segments.is_empty());
    assert_eq!(report.uncommitted.len(), 1);
    fs::remove_dir(receipt_path).unwrap();
    audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).unwrap();
    assert_eq!(
        archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .segments
            .len(),
        1
    );
}
#[test]
fn catalog_retains_an_unreadable_take_without_blocking_another_original() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).unwrap();
    let (other, track) = fixture();
    audio(&archive, &other, &track, 0, 0, &[0.25, 0.5]).unwrap();
    let path = dir
        .path()
        .join("local")
        .join(r.recording_id.to_string())
        .join(r.participant_id.to_string())
        .join("recording.json");
    fs::write(&path, b"{broken").unwrap();
    let catalog = archive.catalog().unwrap();
    assert_eq!(catalog.len(), 2);
    assert!(
        catalog
            .iter()
            .find(|e| e.recording_id == r.recording_id)
            .unwrap()
            .issue
            .is_some()
    );
    assert_eq!(
        archive
            .scan(other.recording_id, other.participant_id)
            .unwrap()
            .segments
            .len(),
        1
    );
    assert_eq!(fs::read(path).unwrap(), b"{broken");
}
#[test]
fn sequence_conflicts_and_wrong_metadata_never_replace_originals() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).unwrap();
    assert_eq!(
        audio(&archive, &r, &t, 0, 48, &[0.25, 0.5]).err(),
        Some(OriginalError::Conflict)
    );
    let mut wrong = r.clone();
    wrong.participant_name = "Changed".into();
    assert_eq!(archive.prepare(&wrong, &t), Err(OriginalError::Conflict));
    assert_eq!(
        archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .segments
            .len(),
        1
    );
}
#[test]
fn epoch_changes_preserve_the_track_header_and_keep_distinct_sample_clocks() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).unwrap();
    let mut changed = t.clone();
    changed.epoch_id = Uuid::new_v4();
    changed.clock.id = Uuid::new_v4();
    changed.label = "New device".into();
    changed.sample_rate = Some(44100);
    let receipt = audio(&archive, &r, &changed, 0, 0, &[0.25, 0.5]).unwrap();
    assert_eq!(receipt.media_duration_us, 23);
    let report = archive.scan(r.recording_id, r.participant_id).unwrap();
    assert_eq!(report.tracks.len(), 2);
    assert_eq!(report.segments.len(), 2);
}
#[test]
fn writers_are_exclusive_per_epoch_and_archive_without_blocking_other_sources() {
    let dir = tempfile::tempdir().unwrap();
    let (mut r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    assert_eq!(Archive::open(dir.path()).err(), Some(OriginalError::Busy));
    let mut other = t.clone();
    other.track_id = Uuid::new_v4();
    other.epoch_id = Uuid::new_v4();
    other.clock.id = Uuid::new_v4();
    r.track_ids.push(other.track_id);
    let writer = archive.audio(&r, &t, 0, 0).unwrap();
    assert_eq!(archive.audio(&r, &t, 1, 0).err(), Some(OriginalError::Busy));
    audio(&archive, &r, &other, 0, 0, &[0.25, 0.5]).unwrap();
    drop(writer);
    audio(&archive, &r, &t, 0, 0, &[0.25, 0.5]).unwrap();
    assert_eq!(
        archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .segments
            .len(),
        2
    );
}
#[test]
fn parallel_track_preparation_can_share_identical_immutable_recording_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let (mut r, t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    let mut other = t.clone();
    other.track_id = Uuid::new_v4();
    other.epoch_id = Uuid::new_v4();
    other.clock.id = Uuid::new_v4();
    r.track_ids.push(other.track_id);
    std::thread::scope(|scope| {
        for track in [&t, &other] {
            let a = &archive;
            let recording = &r;
            scope.spawn(move || audio(a, recording, track, 0, 0, &[0.25, 0.5]).unwrap());
        }
    });
    assert_eq!(
        archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .segments
            .len(),
        2
    );
}
#[test]
fn wav_duration_and_numeric_metadata_limits_fail_before_a_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let (mut r, mut t) = fixture();
    let archive = Archive::open(dir.path()).unwrap();
    r.track_ids.push(t.track_id);
    assert_eq!(archive.prepare(&r, &t), Err(OriginalError::Invalid));
    r.track_ids.pop();
    t.clock.uncertainty_ms = f64::NAN;
    assert_eq!(archive.prepare(&r, &t), Err(OriginalError::Invalid));
    t.clock.uncertainty_ms = 0.0;
    let mut writer = archive.audio(&r, &t, 0, 0).unwrap();
    assert_eq!(
        writer.samples(&vec![0.0; 48000 * 2 * 4 + 2]),
        Err(OriginalError::Limit)
    );
    assert_eq!(writer.finish(|_| {}).err(), Some(OriginalError::Empty));
}
#[test]
fn avc_container_preserves_microsecond_vfr_timing_and_encoded_payloads() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t, config) = video_fixture();
    let archive = Archive::open(dir.path()).unwrap();
    let mut writer = archive.avc(&r, &t, 0, 0, &config).unwrap();
    let samples = [
        (0, 33333, true, vec![0, 0, 0, 2, 0x65, 0x80]),
        (33333, 50001, false, vec![0, 0, 0, 2, 0x41, 0x80]),
        (83334, 16667, false, vec![0, 0, 0, 2, 0x41, 0x81]),
    ];
    for (time, duration, key, bytes) in &samples {
        writer
            .packet(*time, *duration, *key, bytes.clone().into())
            .unwrap();
    }
    let segment = writer.finish(|_| {}).unwrap();
    assert_eq!(segment.media_duration_us, 100001);
    assert_eq!(segment.frame_count, Some(3));
    let file = fs::File::open(epoch(dir.path(), &r, &t).join(&segment.file_name)).unwrap();
    let size = file.metadata().unwrap().len();
    let mut reader = mp4::Mp4Reader::read_header(file, size).unwrap();
    assert_eq!(reader.tracks()[&1].timescale(), 1_000_000);
    assert_eq!(reader.tracks()[&1].duration().as_micros(), 100001);
    for (index, (time, duration, key, bytes)) in samples.iter().enumerate() {
        let sample = reader.read_sample(1, index as u32 + 1).unwrap().unwrap();
        assert_eq!(sample.start_time, *time);
        assert_eq!(sample.duration, *duration);
        assert_eq!(sample.is_sync, *key);
        assert_eq!(sample.bytes.as_ref(), bytes);
    }
}
#[test]
fn avc_requires_an_idr_start_and_does_not_seal_after_nonmonotonic_time() {
    let dir = tempfile::tempdir().unwrap();
    let (r, t, config) = video_fixture();
    let archive = Archive::open(dir.path()).unwrap();
    assert!(archive.avc(&r, &t, 0, 0, &[1, 2, 3]).is_err());
    let mut writer = archive.avc(&r, &t, 0, 0, &config).unwrap();
    assert_eq!(
        writer.packet(0, 33333, false, vec![0, 0, 0, 2, 0x41, 0x80].into()),
        Err(OriginalError::Invalid)
    );
    assert_eq!(writer.finish(|_| {}).err(), Some(OriginalError::Empty));
    let mut writer = archive.avc(&r, &t, 0, 0, &config).unwrap();
    writer
        .packet(0, 33333, true, vec![0, 0, 0, 2, 0x65, 0x80].into())
        .unwrap();
    assert_eq!(
        writer.packet(0, 33333, false, vec![0, 0, 0, 2, 0x41, 0x80].into()),
        Err(OriginalError::Invalid)
    );
    assert_eq!(writer.finish(|_| {}).err(), Some(OriginalError::Empty));
    assert!(
        archive
            .scan(r.recording_id, r.participant_id)
            .unwrap()
            .segments
            .is_empty()
    );
}
