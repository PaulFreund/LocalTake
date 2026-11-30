use super::*;
use crate::original_completion_tests::one_second;
use crate::original_tests::{audio, fixture, video_fixture};
use std::{sync::atomic::Ordering, time::SystemTime};

fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    fn walk(root: &Path, at: &Path, out: &mut Vec<(PathBuf, Vec<u8>, SystemTime)>) {
        for e in fs::read_dir(at).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else if p.extension().is_none_or(|e| e != "lock") {
                out.push((
                    p.strip_prefix(root).unwrap().into(),
                    fs::read(&p).unwrap(),
                    fs::metadata(&p).unwrap().modified().unwrap(),
                ));
            }
        }
    }
    let mut out = vec![];
    walk(root, root, &mut out);
    out.sort();
    out
}
struct Fixture {
    source: tempfile::TempDir,
    target: tempfile::TempDir,
    a: Archive,
    b: Archive,
    r: Recording,
}
impl Fixture {
    fn new() -> Self {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let a = Archive::open(source.path()).unwrap();
        let b = Archive::open(target.path()).unwrap();
        let (r, _, _, c) = one_second(&a);
        assert!(a.finish(&r, &c).unwrap().complete);
        Self {
            source,
            target,
            a,
            b,
            r,
        }
    }
    fn run(
        &self,
        cancel: &AtomicBool,
        progress: impl FnMut(OriginalImportStage),
    ) -> Result<OriginalImport> {
        self.b.import_originals(
            &self.a,
            self.r.recording_id,
            self.r.participant_id,
            cancel,
            progress,
        )
    }
    fn media(&self, root: &Path) -> PathBuf {
        let s = &self
            .a
            .scan(self.r.recording_id, self.r.participant_id)
            .unwrap()
            .segments[0];
        root.join("local")
            .join(self.r.recording_id.to_string())
            .join(self.r.participant_id.to_string())
            .join("tracks")
            .join(s.track_id.to_string())
            .join(s.epoch_id.to_string())
            .join(&s.file_name)
    }
    fn base(&self, root: &Path) -> PathBuf {
        root.join("local")
            .join(self.r.recording_id.to_string())
            .join(self.r.participant_id.to_string())
    }
}
fn flip(path: &Path) {
    let mut b = fs::read(path).unwrap();
    *b.last_mut().unwrap() ^= 1;
    fs::write(path, b).unwrap();
}

#[test]
fn complete_original_import_reopens_preserves_ids_bytes_and_times_and_reuses_its_receipt() {
    let f = Fixture::new();
    let source_before = snapshot(f.source.path());
    let first = f.run(&AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(
        (first.recording_id, first.participant_id),
        (f.r.recording_id, f.r.participant_id)
    );
    assert!(
        first.source_complete && first.destination_complete && first.original_file_hashes_verified
    );
    assert!(!first.network_delivery_verified && !first.retirement_allowed);
    assert_eq!(first.copied_files, first.original_files);
    assert_eq!(first.reused_files, 0);
    assert_eq!(
        first.original_files,
        first.media_files + first.metadata_files
    );
    assert_eq!(first.media_files, 1);
    assert_eq!(snapshot(f.source.path()), source_before);
    assert!(!f.base(f.target.path()).join("metadata/received").exists());
    assert!(!f.base(f.source.path()).join("metadata/transfers").exists());
    let target_before = snapshot(f.target.path());
    let result = f.b.scan(f.r.recording_id, f.r.participant_id).unwrap();
    assert!(result.complete && result.coverage_verified);
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        serde_json::to_value(f.a.scan(f.r.recording_id, f.r.participant_id).unwrap()).unwrap()
    );
    drop(f.b);
    let b = Archive::open(f.target.path()).unwrap();
    let again = b
        .import_originals(
            &f.a,
            f.r.recording_id,
            f.r.participant_id,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert_eq!(again.receipt, first.receipt);
    assert_eq!(again.receipt_sha256, first.receipt_sha256);
    assert_eq!(
        (again.copied_files, again.reused_files),
        (0, first.original_files)
    );
    assert_eq!(snapshot(f.target.path()), target_before);
    assert_eq!(snapshot(f.source.path()), source_before);
}

#[test]
fn complete_mixed_original_import_retains_separate_media_and_metadata_without_a_session_claim() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let a = Archive::open(source.path()).unwrap();
    let b = Archive::open(target.path()).unwrap();
    let (mut r, mut t) = fixture();
    let (_, mut v, config) = video_fixture();
    t.sample_rate = Some(1000);
    v.frame_rate = Some(1.0);
    r.track_ids.push(v.track_id);
    let s = audio(&a, &r, &t, 0, 0, &[0.25, -0.5].repeat(1000)).unwrap();
    let mut writer = a.avc(&r, &v, 0, 0, &config).unwrap();
    writer
        .packet(0, 1_000_000, true, vec![0, 0, 0, 2, 0x65, 0x80].into())
        .unwrap();
    let video = writer.finish(|_| {}).unwrap();
    let mut completion = crate::original_completion_tests::completion(&r, &t, &[s], 1000.0);
    completion.sources.push(SourceStatus {
        track_id: v.track_id,
        label: v.label.clone(),
        kind: v.kind,
        state: SourceState::Saved,
        saved_seconds: 1.0,
        captured_seconds: 1.0,
        bytes: video.byte_length,
        segments: 1,
        error: None,
        warning: None,
    });
    assert!(a.finish(&r, &completion).unwrap().complete);
    let source_before = snapshot(source.path());
    let imported = b
        .import_originals(
            &a,
            r.recording_id,
            r.participant_id,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert_eq!(imported.media_files, 2);
    assert_eq!(
        b.scan(r.recording_id, r.participant_id)
            .unwrap()
            .segments
            .len(),
        2
    );
    assert!(b.sessions().unwrap().is_empty());
    assert_eq!(snapshot(source.path()), source_before);
}

#[test]
fn incomplete_corrupt_and_invalid_auxiliary_sources_never_start_a_destination_import() {
    for mode in 0..4 {
        let f = Fixture::new();
        match mode {
            0 => {
                fs::remove_file(f.base(f.source.path()).join("completion.json")).unwrap();
            }
            1 => {
                flip(&f.media(f.source.path()));
            }
            2 => {
                fs::create_dir(f.base(f.source.path()).join("events")).unwrap();
                fs::write(
                    f.base(f.source.path())
                        .join("events")
                        .join(format!("{}.json", Uuid::new_v4())),
                    b"{}",
                )
                .unwrap();
            }
            _ => {
                fs::write(
                    f.media(f.source.path()).with_file_name("orphan.wav"),
                    b"retained",
                )
                .unwrap();
            }
        }
        let before = snapshot(f.source.path());
        assert_eq!(
            f.run(&AtomicBool::new(false), |_| {}).err(),
            Some(OriginalError::Incomplete)
        );
        assert!(!f.target.path().join("local").exists());
        assert_eq!(snapshot(f.source.path()), before);
    }
}

#[test]
fn existing_destination_conflicts_are_preserved_before_other_originals_are_copied() {
    let f = Fixture::new();
    let media = f.media(f.target.path());
    fs::create_dir_all(media.parent().unwrap()).unwrap();
    fs::copy(f.media(f.source.path()), &media).unwrap();
    flip(&media);
    let before = snapshot(f.target.path());
    assert!(f.run(&AtomicBool::new(false), |_| {}).is_err());
    assert_eq!(snapshot(f.target.path()), before);
    assert!(!f.base(f.target.path()).join("recording.json").exists());
}

#[test]
fn cancelled_imports_keep_their_verified_prefix_and_actual_leases_until_return_then_resume() {
    use OriginalImportStage as S;
    for stage in [
        S::SourceVerified,
        S::FileSynced,
        S::FilePublished,
        S::RecheckingSource,
        S::DestinationVerified,
        S::ReceiptSynced,
    ] {
        let f = Fixture::new();
        let cancel = AtomicBool::new(false);
        let mut reached = false;
        let source_before = snapshot(f.source.path());
        let result = f.run(&cancel, |s| {
            if s == stage {
                reached = true;
                assert_eq!(
                    f.a.recording_lease(f.r.recording_id, f.r.participant_id, true)
                        .err()
                        .map(|e| e),
                    Some(OriginalError::Busy)
                );
                assert_eq!(
                    f.b.recording_lease(f.r.recording_id, f.r.participant_id, true)
                        .err()
                        .map(|e| e),
                    Some(OriginalError::Busy)
                );
                cancel.store(true, Ordering::Release);
            }
        });
        assert!(reached);
        assert_eq!(result.err(), Some(OriginalError::Cancelled));
        assert!(
            snapshot(f.target.path())
                .iter()
                .all(|(p, _, _)| !p.to_string_lossy().contains("imports"))
        );
        let prefix = snapshot(f.target.path());
        drop(
            f.a.recording_lease(f.r.recording_id, f.r.participant_id, true)
                .unwrap(),
        );
        drop(
            f.b.recording_lease(f.r.recording_id, f.r.participant_id, true)
                .unwrap(),
        );
        let completed = f.run(&AtomicBool::new(false), |_| {}).unwrap();
        let after = snapshot(f.target.path());
        for file in prefix {
            assert!(
                after.contains(&file),
                "verified prefix must retain bytes and mtime"
            );
        }
        assert!(completed.destination_complete);
        assert_eq!(snapshot(f.source.path()), source_before);
    }
    let f = Fixture::new();
    let cancel = AtomicBool::new(false);
    let completed = f
        .run(&cancel, |s| {
            if s == S::ReceiptPublished {
                cancel.store(true, Ordering::Release);
            }
        })
        .unwrap();
    assert!(completed.receipt.is_file() && cancel.load(Ordering::Acquire));
}

#[test]
fn final_import_checks_reject_changed_sources_outputs_and_existing_receipts_without_replacement() {
    for source in [true, false] {
        let f = Fixture::new();
        let mut changed = false;
        let result = f.run(&AtomicBool::new(false), |s| {
            if s == OriginalImportStage::ReceiptSynced && !changed {
                changed = true;
                flip(&f.media(if source {
                    f.source.path()
                } else {
                    f.target.path()
                }));
            }
        });
        assert!(changed && result.is_err());
        assert!(
            snapshot(f.target.path())
                .iter()
                .all(|(p, _, _)| !p.to_string_lossy().contains("imports"))
        );
    }
    let f = Fixture::new();
    let first = f.run(&AtomicBool::new(false), |_| {}).unwrap();
    fs::write(&first.receipt, b"unconfirmed receipt bytes").unwrap();
    let before = snapshot(f.target.path());
    assert!(f.run(&AtomicBool::new(false), |_| {}).is_err());
    assert_eq!(snapshot(f.target.path()), before);
}

#[test]
fn original_import_rejects_aliases_nested_roots_missing_identity_and_nil_ids() {
    let f = Fixture::new();
    let cancel = AtomicBool::new(false);
    assert_eq!(
        f.a.import_originals(&f.a, f.r.recording_id, f.r.participant_id, &cancel, |_| {})
            .err(),
        Some(OriginalError::Invalid)
    );
    let nested = Archive::open(f.source.path().join("nested")).unwrap();
    assert_eq!(
        nested
            .import_originals(&f.a, f.r.recording_id, f.r.participant_id, &cancel, |_| {})
            .err(),
        Some(OriginalError::Invalid)
    );
    assert_eq!(
        f.a.import_originals(
            &nested,
            f.r.recording_id,
            f.r.participant_id,
            &cancel,
            |_| {}
        )
        .err(),
        Some(OriginalError::Invalid)
    );
    assert!(
        f.b.import_originals(&f.a, Uuid::new_v4(), f.r.participant_id, &cancel, |_| {})
            .is_err()
    );
    assert_eq!(
        f.b.import_originals(&f.a, Uuid::nil(), f.r.participant_id, &cancel, |_| {})
            .err(),
        Some(OriginalError::Invalid)
    );
    assert!(!f.target.path().join("local").exists());
}
