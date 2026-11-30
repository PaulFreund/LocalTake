use super::*;
use crate::original_tests::{audio, fixture, video_fixture};
use std::{fs, sync::atomic::Ordering, time::SystemTime};

struct Fixture {
    a: Archive,
    web: Archive,
    r: Recording,
    path: [String; 2],
    name: String,
    source: tempfile::TempDir,
    destination: tempfile::TempDir,
}
impl Fixture {
    fn new(complete: bool) -> Self {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let a = Archive::open(source.path()).unwrap();
        let r = if complete {
            let (r, _, _, c) = crate::original_completion_tests::one_second(&a);
            a.finish(&r, &c).unwrap();
            r
        } else {
            let (mut r, t) = fixture();
            let (_, v, config) = video_fixture();
            r.track_ids.push(v.track_id);
            audio(&a, &r, &t, 0, 0, &[0.125, -0.0].repeat(480)).unwrap();
            let mut writer = a.avc(&r, &v, 0, 250_000, &config).unwrap();
            writer
                .packet(250_000, 33_333, true, vec![0, 0, 0, 2, 0x65, 0x80].into())
                .unwrap();
            writer.finish(|_| {}).unwrap();
            r
        };
        let path = web_archive_path(&r).unwrap();
        a.export_web_archive(
            r.recording_id,
            r.participant_id,
            destination.path(),
            &path,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let web = Archive::open(destination.path()).unwrap();
        let name = format!("{}.archive.json", r.participant_id);
        Self {
            a,
            web,
            r,
            path,
            name,
            source,
            destination,
        }
    }
    fn run(
        &self,
        cancel: &AtomicBool,
        progress: impl FnMut(WebArchiveOriginalCheckStage),
    ) -> Result<WebArchiveOriginalCheck> {
        self.a.check_web_archive_originals(
            self.r.recording_id,
            self.r.participant_id,
            &self.web,
            &self.path,
            &self.name,
            cancel,
            progress,
        )
    }
    fn marker(&self) -> PathBuf {
        self.destination
            .path()
            .join(&self.path[0])
            .join(&self.path[1])
            .join("metadata")
            .join(&self.name)
    }
    fn catalog(&self) -> serde_json::Value {
        serde_json::from_slice(&fs::read(self.marker()).unwrap()).unwrap()
    }
    fn write_catalog(&self, value: &serde_json::Value) {
        fs::write(self.marker(), serde_json::to_vec(value).unwrap()).unwrap();
    }
    fn raw(&self) -> PathBuf {
        let r = self
            .a
            .scan(self.r.recording_id, self.r.participant_id)
            .unwrap();
        let s = &r.segments[0];
        self.source
            .path()
            .join("local")
            .join(self.r.recording_id.to_string())
            .join(self.r.participant_id.to_string())
            .join("tracks")
            .join(s.track_id.to_string())
            .join(s.epoch_id.to_string())
            .join(&s.file_name)
    }
}
fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>, SystemTime)>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else if p.extension().is_none_or(|s| s != "lock") {
                out.push((
                    p.strip_prefix(root).unwrap().to_owned(),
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
fn flip(path: &Path) {
    let mut b = fs::read(path).unwrap();
    *b.last_mut().unwrap() ^= 1;
    fs::write(path, b).unwrap();
}

#[test]
fn web_originals_check_binds_complete_audio_and_partial_mixed_with_separate_scope() {
    for complete in [true, false] {
        let f = Fixture::new(complete);
        let before = (snapshot(f.source.path()), snapshot(f.destination.path()));
        let c = f.catalog();
        let mut stages = vec![];
        let result = f.run(&AtomicBool::new(false), |s| stages.push(s)).unwrap();
        assert!(result.source_inventory_matches && result.original_file_hashes_verified);
        assert_eq!(result.source_complete, complete);
        assert_eq!(result.original_media_files, if complete { 1 } else { 2 });
        assert_eq!(
            result.original_files,
            c["originals"].as_array().unwrap().len()
        );
        assert_eq!(
            result.original_metadata_files + result.original_media_files,
            result.original_files
        );
        assert_eq!(
            result.original_bytes,
            c["originals"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["bytes"].as_u64().unwrap())
                .sum::<u64>()
        );
        assert!(
            !result.coverage_verified && !result.delivery_verified && !result.retirement_allowed
        );
        assert!(
            result.archive.inventory_fingerprint_verified
                && result.archive.listed_file_hashes_verified
        );
        assert!(
            !result.archive.originals_verified
                && !result.archive.coverage_verified
                && !result.archive.delivery_verified
                && !result.archive.retirement_allowed
        );
        assert_eq!(result.archive.recording_id, f.r.recording_id);
        assert_eq!(result.archive.participant_id, f.r.participant_id);
        assert_eq!(
            stages
                .iter()
                .filter(|s| **s == WebArchiveOriginalCheckStage::OriginalFileVerified)
                .count(),
            result.original_files
        );
        let repeated = f.run(&AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::to_value(repeated).unwrap()
        );
        assert_eq!(
            (snapshot(f.source.path()), snapshot(f.destination.path())),
            before
        );
        assert!(!f.web.web_archives().integrity_verified);
    }
}

#[test]
fn web_originals_check_rejects_descriptor_omission_duplicate_extra_hash_and_inventory_substitution()
{
    for mode in 0..8 {
        let f = Fixture::new(true);
        let mut c = f.catalog();
        match mode {
            0 => {
                c["originals"].as_array_mut().unwrap().remove(0);
            }
            1 => {
                c["originals"].as_array_mut().unwrap().pop();
            }
            2 => {
                let entry = c["originals"][0].clone();
                c["originals"].as_array_mut().unwrap().push(entry);
            }
            3 => {
                let mut entry = c["originals"][0].clone();
                entry["path"] = "events/not-an-original.json".into();
                c["originals"].as_array_mut().unwrap().push(entry);
            }
            4 => {
                c["originals"][0]["bytes"] =
                    (c["originals"][0]["bytes"].as_u64().unwrap() + 1).into();
            }
            5 => {
                c["originals"][0]["hash"] = "0".repeat(64).into();
            }
            6 => {
                c["inventory"]["recording"]["participantName"] = "Other snapshot".into();
                c["fingerprint"] = super::super::fingerprint::candidate(
                    &serde_json::to_vec(&c).unwrap(),
                    &AtomicBool::new(false),
                )
                .unwrap()
                .into();
            }
            _ => {
                c["originals"][0]["path"] = "../../outside/canary".into();
            }
        }
        f.write_catalog(&c);
        let before = (snapshot(f.source.path()), snapshot(f.destination.path()));
        if mode != 7 {
            f.web
                .check_web_archive_files(&f.path, &f.name, &AtomicBool::new(false), |_| {})
                .unwrap();
        }
        assert!(
            f.run(&AtomicBool::new(false), |_| {}).is_err(),
            "mode {mode}"
        );
        assert_eq!(
            (snapshot(f.source.path()), snapshot(f.destination.path())),
            before
        );
    }
}

#[test]
fn web_originals_check_requires_full_ids_and_never_creates_missing_source_namespaces() {
    let f = Fixture::new(true);
    let before = (snapshot(f.source.path()), snapshot(f.destination.path()));
    let mut collision = *f.r.recording_id.as_bytes();
    collision[15] ^= 1;
    let collision = Uuid::from_bytes(collision);
    assert_eq!(
        &collision.to_string()[..12],
        &f.r.recording_id.to_string()[..12]
    );
    for (rid, pid) in [
        (collision, f.r.participant_id),
        (f.r.recording_id, Uuid::new_v4()),
        (Uuid::nil(), f.r.participant_id),
    ] {
        assert_eq!(
            f.a.check_web_archive_originals(
                rid,
                pid,
                &f.web,
                &f.path,
                &f.name,
                &AtomicBool::new(false),
                |_| {}
            )
            .err(),
            Some(OriginalError::Invalid)
        );
    }
    assert!(
        !f.source
            .path()
            .join("local")
            .join(collision.to_string())
            .exists()
    );
    assert_eq!(
        (snapshot(f.source.path()), snapshot(f.destination.path())),
        before
    );
}

#[test]
fn web_originals_check_rejects_changed_missing_and_additional_raw_evidence() {
    for mode in 0..4 {
        let f = Fixture::new(true);
        let base = f
            .source
            .path()
            .join("local")
            .join(f.r.recording_id.to_string())
            .join(f.r.participant_id.to_string());
        match mode {
            0 => flip(&f.raw()),
            1 => {
                let p = base.join("recording.json");
                let mut b = fs::read(&p).unwrap();
                b.push(b' ');
                fs::write(p, b).unwrap();
            }
            2 => {
                fs::remove_file(base.join("completion.json")).unwrap();
            }
            _ => {
                fs::create_dir_all(base.join("events")).unwrap();
                fs::write(
                    base.join("events").join(format!("{}.json", Uuid::new_v4())),
                    b"{}",
                )
                .unwrap();
            }
        }
        let before = (snapshot(f.source.path()), snapshot(f.destination.path()));
        assert!(
            f.run(&AtomicBool::new(false), |_| {}).is_err(),
            "mode {mode}"
        );
        f.web
            .check_web_archive_files(&f.path, &f.name, &AtomicBool::new(false), |_| {})
            .unwrap();
        assert_eq!(
            (snapshot(f.source.path()), snapshot(f.destination.path())),
            before
        );
    }
}

#[test]
fn web_originals_check_cancellation_keeps_files_and_releases_exclusive_source_lease() {
    use WebArchiveOriginalCheckStage as S;
    let f = Fixture::new(true);
    let before = (snapshot(f.source.path()), snapshot(f.destination.path()));
    for boundary in [
        S::ArchiveFiles(WebArchiveCheckStage::CatalogRead),
        S::ArchiveFiles(WebArchiveCheckStage::CatalogRechecked),
        S::SourceVerified,
        S::OriginalFileVerified,
        S::RecheckingOriginals,
        S::RecheckingArchive,
        S::SourceRechecked,
        S::CatalogBound,
    ] {
        let cancel = AtomicBool::new(false);
        assert_eq!(
            f.run(&cancel, |s| {
                if s == boundary {
                    cancel.store(true, Ordering::Release);
                }
            })
            .err(),
            Some(OriginalError::Cancelled),
            "{boundary:?}"
        );
        let lease =
            f.a.recording_lease(f.r.recording_id, f.r.participant_id, true)
                .unwrap();
        drop(lease);
        assert_eq!(
            (snapshot(f.source.path()), snapshot(f.destination.path())),
            before
        );
    }
    f.run(&AtomicBool::new(false), |_| {}).unwrap();
}

#[test]
fn web_originals_check_holds_both_owners_and_rejects_active_native_writer() {
    let f = Fixture::new(true);
    let lease =
        f.a.recording_lease(f.r.recording_id, f.r.participant_id, false)
            .unwrap();
    assert_eq!(
        f.run(&AtomicBool::new(false), |_| {}).err(),
        Some(OriginalError::Busy)
    );
    drop(lease);
    let mut observed = 0;
    f.run(&AtomicBool::new(false), |_| {
        assert_eq!(
            Archive::open(f.source.path()).err(),
            Some(OriginalError::Busy)
        );
        assert_eq!(
            Archive::open(f.destination.path()).err(),
            Some(OriginalError::Busy)
        );
        assert_eq!(
            f.a.recording_lease(f.r.recording_id, f.r.participant_id, false)
                .err(),
            Some(OriginalError::Busy)
        );
        observed += 1;
    })
    .unwrap();
    assert!(observed > 10);
}

#[test]
fn web_originals_check_rechecks_raw_outputs_and_catalog_after_progress_mutations() {
    use WebArchiveOriginalCheckStage as S;
    for mode in 0..4 {
        let f = Fixture::new(true);
        let raw = f.raw();
        let c = f.catalog();
        let meta = f
            .marker()
            .parent()
            .unwrap()
            .join(c["metadataFiles"][0]["file"].as_str().unwrap());
        let mut late = false;
        let mut changed = false;
        let result = f.run(&AtomicBool::new(false), |s| {
            if s == S::RecheckingArchive {
                late = true;
            }
            let mutate = match mode {
                0 => s == S::SourceVerified,
                1 => s == S::OriginalFileVerified,
                2 => late && s == S::ArchiveFiles(WebArchiveCheckStage::CatalogRechecked),
                _ => s == S::SourceRechecked,
            };
            if mutate && !changed {
                changed = true;
                match mode {
                    0 | 2 => flip(&raw),
                    1 => flip(&meta),
                    _ => {
                        let mut b = fs::read(f.marker()).unwrap();
                        b.push(b' ');
                        fs::write(f.marker(), b).unwrap();
                    }
                }
            }
        });
        assert!(changed && result.is_err(), "mode {mode}");
        assert_eq!(
            fs::read(f.marker()).unwrap().last() == Some(&b' '),
            mode == 3
        );
    }
}

#[test]
fn web_originals_check_accepts_supported_legacy_and_rejects_unknown_profile() {
    let f = Fixture::new(true);
    let mut c = f.catalog();
    c.as_object_mut().unwrap().remove("fingerprintProfile");
    c["fingerprint"] = super::super::fingerprint::candidate(
        &serde_json::to_vec(&c).unwrap(),
        &AtomicBool::new(false),
    )
    .unwrap()
    .into();
    f.write_catalog(&c);
    assert!(
        f.run(&AtomicBool::new(false), |_| {})
            .unwrap()
            .archive
            .fingerprint_profile
            .is_none()
    );
    c["fingerprintProfile"] = "future".into();
    f.write_catalog(&c);
    assert_eq!(
        f.run(&AtomicBool::new(false), |_| {}).err(),
        Some(OriginalError::Invalid)
    );
}

#[test]
fn web_originals_check_can_bind_originals_and_web_files_in_one_owned_archive() {
    fn copy(source: &Path, destination: &Path) {
        fs::create_dir(destination).unwrap();
        for e in fs::read_dir(source).unwrap() {
            let p = e.unwrap().path();
            let d = destination.join(p.file_name().unwrap());
            if p.is_dir() {
                copy(&p, &d);
            } else {
                fs::copy(p, d).unwrap();
            }
        }
    }
    let f = Fixture::new(true);
    copy(
        &f.destination.path().join(&f.path[0]),
        &f.source.path().join(&f.path[0]),
    );
    let before = snapshot(f.source.path());
    let result =
        f.a.check_web_archive_originals(
            f.r.recording_id,
            f.r.participant_id,
            &f.a,
            &f.path,
            &f.name,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert!(result.original_file_hashes_verified);
    assert_eq!(snapshot(f.source.path()), before);
}
