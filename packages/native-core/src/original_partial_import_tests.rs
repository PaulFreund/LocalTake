use super::*;
use crate::original_tests::{audio, epoch, fixture};
use std::{sync::atomic::Ordering, time::SystemTime};

fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    fn walk(root: &Path, at: &Path, out: &mut Vec<(PathBuf, Vec<u8>, SystemTime)>) {
        for e in fs::read_dir(at).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else if p.extension().is_none_or(|s| s != "lock") {
                out.push((
                    p.strip_prefix(root).unwrap().into(),
                    fs::read(&p).unwrap(),
                    fs::metadata(p).unwrap().modified().unwrap(),
                ));
            }
        }
    }
    let mut out = vec![];
    walk(root, root, &mut out);
    out.sort();
    out
}
struct F {
    source: tempfile::TempDir,
    target: tempfile::TempDir,
    a: Archive,
    b: Archive,
    r: Recording,
    t: Track,
    segments: Vec<Segment>,
}
impl F {
    fn new() -> Self {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let a = Archive::open(source.path()).unwrap();
        let b = Archive::open(target.path()).unwrap();
        let (r, t) = fixture();
        let segments = (0..2)
            .map(|i| audio(&a, &r, &t, i, i as u64 * 480, &[0.25, -0.5].repeat(480)).unwrap())
            .collect();
        Self {
            source,
            target,
            a,
            b,
            r,
            t,
            segments,
        }
    }
    fn base(&self, root: &Path) -> PathBuf {
        root.join("local")
            .join(self.r.recording_id.to_string())
            .join(self.r.participant_id.to_string())
    }
    fn media(&self, root: &Path, i: usize) -> PathBuf {
        epoch(root, &self.r, &self.t).join(&self.segments[i].file_name)
    }
    fn run(
        &self,
        cancel: &AtomicBool,
        progress: impl FnMut(OriginalImportStage),
    ) -> Result<PartialOriginalImport> {
        self.b.import_partial_originals(
            &self.a,
            self.r.recording_id,
            self.r.participant_id,
            cancel,
            progress,
        )
    }
}
fn flip(p: &Path) {
    let mut b = fs::read(p).unwrap();
    *b.last_mut().unwrap() ^= 1;
    fs::write(p, b).unwrap();
}

#[test]
fn partial_import_preserves_corrupt_and_unknown_source_evidence_and_reopens_only_confirmed_subset()
{
    let f = F::new();
    flip(&f.media(f.source.path(), 1));
    let orphan = epoch(f.source.path(), &f.r, &f.t).join("orphan.wav");
    fs::write(orphan, b"unconfirmed").unwrap();
    fs::write(
        f.base(f.source.path()).join("private-note.txt"),
        b"unknown retained",
    )
    .unwrap();
    let before = snapshot(f.source.path());
    let first = f.run(&AtomicBool::new(false), |_| {}).unwrap();
    let i = &first.originals;
    assert_eq!(
        (i.recording_id, i.participant_id),
        (f.r.recording_id, f.r.participant_id)
    );
    assert!(
        !i.source_complete
            && !i.destination_complete
            && !i.network_delivery_verified
            && !i.retirement_allowed
    );
    assert!(i.original_file_hashes_verified);
    assert_eq!(i.media_files, 1);
    assert_eq!(i.original_files, i.media_files + i.metadata_files);
    assert_eq!(i.copied_files, i.original_files);
    assert!(!first.completion_copied && !first.uncommitted_copied);
    assert_eq!(first.source_uncommitted.len(), 2);
    assert_eq!(snapshot(f.source.path()), before);
    assert!(!f.media(f.target.path(), 1).exists());
    assert!(!f.base(f.target.path()).join("completion.json").exists());
    assert!(!f.base(f.target.path()).join("private-note.txt").exists());
    let receipt: serde_json::Value =
        serde_json::from_slice(&fs::read(&i.receipt).unwrap()).unwrap();
    assert_eq!(receipt["scope"], "participant-originals-partial");
    assert_eq!(receipt["sourceComplete"], false);
    assert_eq!(receipt["destinationComplete"], false);
    assert_eq!(receipt["confirmedSegments"], 1);
    assert_eq!(receipt["sourceUncommitted"].as_array().unwrap().len(), 2);
    let target_before = snapshot(f.target.path());
    drop(f.b);
    let b = Archive::open(f.target.path()).unwrap();
    let report = b.scan(f.r.recording_id, f.r.participant_id).unwrap();
    assert!(!report.complete && !report.coverage_verified);
    assert_eq!(report.segments.len(), 1);
    let again = b
        .import_partial_originals(
            &f.a,
            f.r.recording_id,
            f.r.participant_id,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert_eq!(
        (again.originals.copied_files, again.originals.reused_files),
        (0, i.original_files)
    );
    assert_eq!(again.originals.receipt_sha256, i.receipt_sha256);
    assert_eq!(snapshot(f.target.path()), target_before);
    assert_eq!(snapshot(f.source.path()), before);
}

#[test]
fn partial_import_omits_valid_completion_and_full_import_can_later_complete_the_same_target() {
    let f = F::new();
    let c = crate::original_completion_tests::completion(&f.r, &f.t, &f.segments, 20.);
    assert!(f.a.finish(&f.r, &c).unwrap().complete);
    let orphan = epoch(f.source.path(), &f.r, &f.t).join("orphan.wav");
    fs::write(&orphan, b"retained").unwrap();
    let before = snapshot(f.source.path());
    assert_eq!(
        f.b.import_originals(
            &f.a,
            f.r.recording_id,
            f.r.participant_id,
            &AtomicBool::new(false),
            |_| {}
        )
        .err(),
        Some(OriginalError::Incomplete)
    );
    let partial = f.run(&AtomicBool::new(false), |_| {}).unwrap();
    assert!(!partial.originals.destination_complete);
    assert!(!f.base(f.target.path()).join("completion.json").exists());
    assert_eq!(snapshot(f.source.path()), before);
    let target = snapshot(f.target.path());
    // Only this private fixture's unconfirmed orphan is removed to simulate a
    // later valid full source. Product import never performs such a removal.
    fs::remove_file(orphan).unwrap();
    assert!(
        f.a.scan(f.r.recording_id, f.r.participant_id)
            .unwrap()
            .complete
    );
    let complete =
        f.b.import_originals(
            &f.a,
            f.r.recording_id,
            f.r.participant_id,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert!(complete.source_complete && complete.destination_complete);
    assert_eq!(complete.copied_files, 1);
    assert!(partial.originals.receipt.is_file());
    let after = snapshot(f.target.path());
    for old in target {
        assert!(after.contains(&old));
    }
}

#[test]
fn partial_import_rejects_complete_empty_and_malformed_known_sources_before_destination_copies() {
    for mode in 0..5 {
        let f = F::new();
        match mode {
            0 => {
                let c = crate::original_completion_tests::completion(&f.r, &f.t, &f.segments, 20.);
                f.a.finish(&f.r, &c).unwrap();
            }
            1 => {
                for i in 0..2 {
                    flip(&f.media(f.source.path(), i));
                }
            }
            2 => {
                fs::write(
                    f.base(f.source.path())
                        .join("clocks")
                        .join(format!("{}.json", f.t.clock.id)),
                    b"{}",
                )
                .unwrap();
            }
            3 => {
                fs::write(
                    epoch(f.source.path(), &f.r, &f.t)
                        .parent()
                        .unwrap()
                        .join("track.json"),
                    b"{}",
                )
                .unwrap();
            }
            _ => {
                fs::write(f.base(f.source.path()).join("completion.json"), b"").unwrap();
            }
        }
        let before = snapshot(f.source.path());
        assert!(f.run(&AtomicBool::new(false), |_| {}).is_err());
        assert!(!f.target.path().join("local").exists());
        assert_eq!(snapshot(f.source.path()), before);
    }
}

#[test]
fn partial_import_cancellation_keeps_leases_and_verified_prefix_until_return_then_reuses_it() {
    use OriginalImportStage as S;
    for stage in [
        S::SourceVerified,
        S::FileSynced,
        S::FilePublished,
        S::RecheckingSource,
        S::DestinationVerified,
        S::ReceiptSynced,
    ] {
        let f = F::new();
        let before = snapshot(f.source.path());
        let cancel = AtomicBool::new(false);
        let mut reached = false;
        let result = f.run(&cancel, |s| {
            if s == stage {
                reached = true;
                assert_eq!(
                    f.a.recording_lease(f.r.recording_id, f.r.participant_id, true)
                        .err(),
                    Some(OriginalError::Busy)
                );
                assert_eq!(
                    f.b.recording_lease(f.r.recording_id, f.r.participant_id, true)
                        .err(),
                    Some(OriginalError::Busy)
                );
                cancel.store(true, Ordering::Release);
            }
        });
        assert!(reached);
        assert_eq!(result.err(), Some(OriginalError::Cancelled));
        let prefix = snapshot(f.target.path());
        assert!(
            prefix
                .iter()
                .all(|(p, _, _)| !p.to_string_lossy().contains("partial-imports"))
        );
        let result = f.run(&AtomicBool::new(false), |_| {}).unwrap();
        assert!(!result.originals.destination_complete);
        let after = snapshot(f.target.path());
        for old in prefix {
            assert!(after.contains(&old));
        }
        assert_eq!(snapshot(f.source.path()), before);
    }
    let f = F::new();
    let cancel = AtomicBool::new(false);
    let result = f
        .run(&cancel, |s| {
            if s == S::ReceiptPublished {
                cancel.store(true, Ordering::Release)
            }
        })
        .unwrap();
    assert!(cancel.load(Ordering::Acquire) && result.originals.receipt.is_file());
    assert!(!result.originals.destination_complete);
}

#[test]
fn partial_import_final_recheck_rejects_changed_source_target_or_completion_without_a_receipt() {
    for mode in 0..3 {
        let f = F::new();
        let mut changed = false;
        let result = f.run(&AtomicBool::new(false), |s| {
            if s == OriginalImportStage::ReceiptSynced && !changed {
                changed = true;
                match mode {
                    0 => flip(&f.media(f.source.path(), 0)),
                    1 => flip(&f.media(f.target.path(), 0)),
                    _ => {
                        fs::write(
                            f.base(f.target.path()).join("completion.json"),
                            b"foreign completion",
                        )
                        .unwrap();
                    }
                }
            }
        });
        assert!(changed && result.is_err());
        assert!(
            snapshot(f.target.path())
                .iter()
                .all(|(p, _, _)| !p.to_string_lossy().contains("partial-imports"))
        );
    }
}

#[test]
fn partial_import_preserves_preexisting_completion_media_and_receipt_conflicts_and_rejects_aliases()
{
    for completion in [false, true] {
        let f = F::new();
        let path = if completion {
            f.base(f.target.path()).join("completion.json")
        } else {
            f.media(f.target.path(), 0)
        };
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"foreign target").unwrap();
        let before = snapshot(f.target.path());
        assert!(f.run(&AtomicBool::new(false), |_| {}).is_err());
        assert_eq!(snapshot(f.target.path()), before);
    }
    let f = F::new();
    let first = f.run(&AtomicBool::new(false), |_| {}).unwrap();
    fs::write(&first.originals.receipt, b"invalid old receipt").unwrap();
    let before = snapshot(f.target.path());
    assert!(f.run(&AtomicBool::new(false), |_| {}).is_err());
    assert_eq!(snapshot(f.target.path()), before);
    let cancel = AtomicBool::new(false);
    assert!(
        f.a.import_partial_originals(&f.a, f.r.recording_id, f.r.participant_id, &cancel, |_| {})
            .is_err()
    );
    let nested = Archive::open(f.source.path().join("nested")).unwrap();
    assert!(
        nested
            .import_partial_originals(&f.a, f.r.recording_id, f.r.participant_id, &cancel, |_| {})
            .is_err()
    );
    assert!(
        f.b.import_partial_originals(&f.a, Uuid::nil(), f.r.participant_id, &cancel, |_| {})
            .is_err()
    );
}

#[test]
fn partial_import_adds_later_confirmed_segments_with_a_new_receipt_and_preserves_prior_evidence() {
    let f = F::new();
    let first = f.run(&AtomicBool::new(false), |_| {}).unwrap();
    let before = snapshot(f.target.path());
    audio(&f.a, &f.r, &f.t, 2, 960, &[0.5, -0.25].repeat(480)).unwrap();
    let second = f.run(&AtomicBool::new(false), |_| {}).unwrap();
    assert_ne!(
        first.originals.manifest_sha256,
        second.originals.manifest_sha256
    );
    assert_eq!(second.originals.copied_files, 2);
    assert_eq!(second.originals.media_files, 3);
    assert!(!second.originals.destination_complete);
    let after = snapshot(f.target.path());
    for old in before {
        assert!(after.contains(&old));
    }
    assert_eq!(
        fs::read_dir(f.base(f.target.path()).join("metadata/partial-imports"))
            .unwrap()
            .count(),
        2
    );
}
