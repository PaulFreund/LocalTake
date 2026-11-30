use crate::{original_web_catalog_tests::write_fixture, originals::*};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use uuid::Uuid;
const CHUNK: usize = 16 * 1024 * 1024;
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn fingerprint(c: &mut serde_json::Value) {
    c["fingerprint"] =
        web_fingerprint_fixture(&serde_json::to_vec(c).unwrap(), &AtomicBool::new(false))
            .unwrap()
            .into();
}
fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut out = vec![];
    for e in fs::read_dir(root).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(snapshot(&p));
        } else if p.extension().is_none_or(|s| s != "lock") {
            out.push((
                p.clone(),
                fs::read(&p).unwrap(),
                fs::metadata(p).unwrap().modified().unwrap(),
            ));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}
pub(crate) fn fixture(
    root: &Path,
    bytes: &[u8],
) -> (serde_json::Value, PathBuf, [String; 2], String) {
    let (r, mut c, file) = write_fixture(root);
    let take = file.parent().unwrap().parent().unwrap();
    fs::write(take.join("missing.wav"), bytes).unwrap();
    c["files"][0]["bytes"] = bytes.len().into();
    c["files"][0]["chunks"] =
        serde_json::json!(bytes.chunks(CHUNK).map(digest).collect::<Vec<_>>());
    let metadata = b"{}";
    fs::write(
        file.parent()
            .unwrap()
            .join(format!("{}.timeline.json", r.participant_id)),
        metadata,
    )
    .unwrap();
    c["metadataFiles"][0]["bytes"] = metadata.len().into();
    c["metadataFiles"][0]["hash"] = digest(metadata).into();
    fingerprint(&mut c);
    fs::write(&file, serde_json::to_vec(&c).unwrap()).unwrap();
    let path = serde_json::from_value(c["path"].clone()).unwrap();
    (c, file, path, format!("{}.archive.json", r.participant_id))
}
#[test]
fn web_archive_check_binds_catalog_bytes_inventory_fingerprint_and_listed_hashes_without_source_promotion()
 {
    let d = tempfile::tempdir().unwrap();
    let a = Archive::open(d.path()).unwrap();
    let (c, file, path, name) = fixture(d.path(), b"abc");
    assert_eq!(
        c["files"][0]["chunks"][0],
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let before = snapshot(d.path());
    let mut stages = vec![];
    let out = a
        .check_web_archive_files(&path, &name, &AtomicBool::new(false), |s| stages.push(s))
        .unwrap();
    assert_eq!(out.catalog_sha256, digest(&fs::read(file).unwrap()));
    assert_eq!(
        out.recording_id.to_string(),
        c["inventory"]["recording"]["recordingId"]
    );
    assert_eq!(
        out.participant_id.to_string(),
        c["inventory"]["recording"]["participantId"]
    );
    assert_eq!(
        (
            out.media_files,
            out.media_bytes,
            out.metadata_files,
            out.metadata_bytes
        ),
        (1, 3, 1, 2)
    );
    assert!(out.listed_file_hashes_verified && out.declared_complete);
    assert!(
        out.inventory_fingerprint_verified
            && !out.coverage_verified
            && !out.originals_verified
            && !out.delivery_verified
            && !out.retirement_allowed
    );
    assert_eq!(
        stages,
        vec![
            WebArchiveCheckStage::CatalogRead,
            WebArchiveCheckStage::InventoryFingerprintVerified,
            WebArchiveCheckStage::MediaFileVerified,
            WebArchiveCheckStage::MetadataFileVerified,
            WebArchiveCheckStage::RecheckingFiles,
            WebArchiveCheckStage::CatalogRechecked
        ]
    );
    let repeated = a
        .check_web_archive_files(&path, &name, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(repeated.catalog_sha256, out.catalog_sha256);
    assert_eq!(snapshot(d.path()), before);
    assert!(a.catalog().unwrap().is_empty() && a.sessions().unwrap().is_empty());
    assert!(!d.path().join("local").exists());
    let discovery = a.web_archives();
    assert!(!discovery.integrity_verified && !discovery.fingerprints_verified);
}
#[test]
fn web_archive_check_rejects_changed_missing_truncated_extended_and_directory_outputs_read_only() {
    for metadata in [false, true] {
        for mode in 0..5 {
            let d = tempfile::tempdir().unwrap();
            let a = Archive::open(d.path()).unwrap();
            let (c, file, path, name) = fixture(d.path(), b"abc");
            let target = if metadata {
                file.parent()
                    .unwrap()
                    .join(c["metadataFiles"][0]["file"].as_str().unwrap())
            } else {
                file.parent().unwrap().parent().unwrap().join("missing.wav")
            };
            let original = fs::read(&target).unwrap();
            match mode {
                0 => {
                    let mut changed = original.clone();
                    changed[0] ^= 1;
                    fs::write(&target, changed).unwrap();
                }
                1 => fs::write(&target, &original[..1]).unwrap(),
                2 => {
                    let mut v = original.clone();
                    v.push(0);
                    fs::write(&target, v).unwrap();
                }
                3 => fs::remove_file(&target).unwrap(),
                _ => {
                    fs::remove_file(&target).unwrap();
                    fs::create_dir(&target).unwrap();
                }
            }
            let before = snapshot(d.path());
            let error = a
                .check_web_archive_files(&path, &name, &AtomicBool::new(false), |_| {})
                .unwrap_err();
            assert_eq!(
                error,
                if mode < 3 {
                    OriginalError::Checksum
                } else {
                    OriginalError::Storage
                }
            );
            assert_eq!(snapshot(d.path()), before);
        }
    }
}
#[test]
fn web_archive_check_streams_exact_web_chunk_boundaries_and_rejects_wrong_order_or_final_chunk() {
    for length in [CHUNK - 1, CHUNK, CHUNK + 3] {
        let d = tempfile::tempdir().unwrap();
        let a = Archive::open(d.path()).unwrap();
        let mut bytes = vec![0x5a; length];
        *bytes.last_mut().unwrap() = 0x71;
        let (mut c, file, path, name) = fixture(d.path(), &bytes);
        let before = snapshot(d.path());
        assert_eq!(
            a.check_web_archive_files(&path, &name, &AtomicBool::new(false), |_| {})
                .unwrap()
                .media_bytes,
            length as u64
        );
        assert_eq!(snapshot(d.path()), before);
        if length > CHUNK {
            c["files"][0]["chunks"].as_array_mut().unwrap().reverse();
        } else {
            c["files"][0]["chunks"][0] = "b".repeat(64).into();
        }
        fs::write(&file, serde_json::to_vec(&c).unwrap()).unwrap();
        let bad = snapshot(d.path());
        assert_eq!(
            a.check_web_archive_files(&path, &name, &AtomicBool::new(false), |_| {})
                .unwrap_err(),
            OriginalError::Checksum
        );
        assert_eq!(snapshot(d.path()), bad);
    }
}
#[test]
fn web_archive_check_cancellation_before_start_and_at_every_progress_boundary_has_no_report_or_writes()
 {
    let d = tempfile::tempdir().unwrap();
    let a = Archive::open(d.path()).unwrap();
    let (_, _, path, name) = fixture(d.path(), b"abc");
    let before = snapshot(d.path());
    assert_eq!(
        a.check_web_archive_files(&path, &name, &AtomicBool::new(true), |_| panic!(
            "cancelled before progress"
        ))
        .unwrap_err(),
        OriginalError::Cancelled
    );
    for stage in [
        WebArchiveCheckStage::CatalogRead,
        WebArchiveCheckStage::InventoryFingerprintVerified,
        WebArchiveCheckStage::MediaFileVerified,
        WebArchiveCheckStage::MetadataFileVerified,
        WebArchiveCheckStage::RecheckingFiles,
        WebArchiveCheckStage::CatalogRechecked,
    ] {
        let cancel = AtomicBool::new(false);
        assert_eq!(
            a.check_web_archive_files(&path, &name, &cancel, |s| {
                if s == stage {
                    cancel.store(true, Ordering::Release);
                }
            })
            .unwrap_err(),
            OriginalError::Cancelled
        );
        assert_eq!(snapshot(d.path()), before);
    }
}
#[test]
fn web_archive_check_rejects_same_semantics_catalog_byte_changes_after_read_or_before_second_pass()
{
    for stage in [
        WebArchiveCheckStage::CatalogRead,
        WebArchiveCheckStage::RecheckingFiles,
    ] {
        let d = tempfile::tempdir().unwrap();
        let a = Archive::open(d.path()).unwrap();
        let (_, file, path, name) = fixture(d.path(), b"abc");
        let mut changed = fs::read(&file).unwrap();
        changed.push(b' ');
        assert_eq!(
            a.check_web_archive_files(&path, &name, &AtomicBool::new(false), |s| {
                if s == stage {
                    fs::write(&file, &changed).unwrap();
                }
            })
            .unwrap_err(),
            OriginalError::Conflict
        );
        assert_eq!(fs::read(&file).unwrap(), changed);
    }
}
#[test]
fn web_archive_check_second_pass_detects_earlier_media_changed_while_metadata_was_checked() {
    let d = tempfile::tempdir().unwrap();
    let a = Archive::open(d.path()).unwrap();
    let (_, file, path, name) = fixture(d.path(), b"abc");
    let target = file.parent().unwrap().parent().unwrap().join("missing.wav");
    assert_eq!(
        a.check_web_archive_files(&path, &name, &AtomicBool::new(false), |s| {
            if s == WebArchiveCheckStage::MetadataFileVerified {
                fs::write(&target, b"abd").unwrap();
            }
        })
        .unwrap_err(),
        OriginalError::Checksum
    );
    assert_eq!(fs::read(target).unwrap(), b"abd");
}
#[test]
fn web_archive_check_rejects_unsafe_selectors_and_transfer_declarations_without_following_descriptors()
 {
    let d = tempfile::tempdir().unwrap();
    let a = Archive::open(d.path()).unwrap();
    let (_, _, path, name) = fixture(d.path(), b"abc");
    let before = snapshot(d.path());
    for room in [
        "",
        ".",
        "..",
        "../Web-Raum",
        "C:other",
        "/root",
        "x\\y",
        "x/y",
        "x\0y",
        "local",
        "temp",
        "localtake",
    ] {
        let p = [room.to_owned(), path[1].clone()];
        assert_eq!(
            a.check_web_archive_files(&p, &name, &AtomicBool::new(false), |_| {})
                .unwrap_err(),
            OriginalError::Invalid
        );
    }
    for file in [
        "../catalog.archive.json".to_owned(),
        name.to_uppercase(),
        format!("{}.archive.json", Uuid::nil()),
    ] {
        assert_eq!(
            a.check_web_archive_files(&path, &file, &AtomicBool::new(false), |_| {})
                .unwrap_err(),
            OriginalError::Invalid
        );
    }
    assert_eq!(
        a.check_web_archive_files(
            &path,
            &name.replace(".archive.", ".transfer."),
            &AtomicBool::new(false),
            |_| {}
        )
        .unwrap_err(),
        OriginalError::Unsupported
    );
    assert_eq!(snapshot(d.path()), before);
}
#[test]
fn web_archive_check_metadata_budget_and_duplicate_targets_fail_before_any_file_hashing() {
    for mode in 0..3 {
        let d = tempfile::tempdir().unwrap();
        let a = Archive::open(d.path()).unwrap();
        let (mut c, file, path, name) = fixture(d.path(), b"abc");
        let m = c["metadataFiles"][0].clone();
        match mode {
            0 => c["metadataFiles"] = serde_json::json!([m.clone(), m]),
            1 => c["metadataFiles"][0]["bytes"] = (8 * 1024 * 1024 + 1).into(),
            _ => {
                let mut items = vec![];
                for i in 0..3 {
                    let mut m = m.clone();
                    m["file"] = format!("metadata-{i}.json").into();
                    m["bytes"] = (8 * 1024 * 1024).into();
                    items.push(m);
                }
                c["metadataFiles"] = items.into();
            }
        }
        fs::write(&file, serde_json::to_vec(&c).unwrap()).unwrap();
        let before = snapshot(d.path());
        assert_eq!(
            a.check_web_archive_files(&path, &name, &AtomicBool::new(false), |_| panic!(
                "budget must fail before file hash/progress"
            ))
            .unwrap_err(),
            if mode == 0 {
                OriginalError::Invalid
            } else {
                OriginalError::Limit
            }
        );
        assert_eq!(snapshot(d.path()), before);
    }
}
#[test]
fn web_archive_check_empty_list_and_partial_declaration_never_imply_coverage_or_original_integrity()
{
    let d = tempfile::tempdir().unwrap();
    let a = Archive::open(d.path()).unwrap();
    let (mut c, file, path, name) = fixture(d.path(), b"abc");
    c["files"] = serde_json::json!([]);
    c["metadataFiles"] = serde_json::json!([]);
    c["inventory"]["complete"] = false.into();
    fingerprint(&mut c);
    fs::write(&file, serde_json::to_vec(&c).unwrap()).unwrap();
    let before = snapshot(d.path());
    let out = a
        .check_web_archive_files(&path, &name, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(
        (
            out.media_files,
            out.media_bytes,
            out.metadata_files,
            out.metadata_bytes
        ),
        (0, 0, 0, 0)
    );
    assert!(out.listed_file_hashes_verified);
    assert!(
        !out.declared_complete
            && !out.coverage_verified
            && !out.originals_verified
            && out.inventory_fingerprint_verified
            && !out.retirement_allowed
    );
    assert_eq!(snapshot(d.path()), before);
}

#[test]
fn web_archive_check_unconfirmed_inventory_never_reaches_files_or_promotes_discovery() {
    for mode in 0..3 {
        let d = tempfile::tempdir().unwrap();
        let a = Archive::open(d.path()).unwrap();
        let (mut c, file, path, name) = fixture(d.path(), b"abc");
        match mode {
            0 => c["fingerprint"] = "b".repeat(64).into(),
            1 => c["inventory"]["recording"]["participantName"] = "changed".into(),
            _ => c["inventory"]["complete"] = false.into(),
        }
        fs::write(file, serde_json::to_vec(&c).unwrap()).unwrap();
        let before = snapshot(d.path());
        let mut stages = vec![];
        assert_eq!(
            a.check_web_archive_files(&path, &name, &AtomicBool::new(false), |s| stages.push(s))
                .unwrap_err(),
            OriginalError::Fingerprint
        );
        assert_eq!(stages, vec![WebArchiveCheckStage::CatalogRead]);
        assert_eq!(snapshot(d.path()), before);
        let discovery = a.web_archives();
        assert!(!discovery.fingerprints_verified && !discovery.integrity_verified);
        assert!(a.catalog().unwrap().is_empty() && a.sessions().unwrap().is_empty());
    }
}

#[test]
fn web_archive_check_explicit_profile_is_reported_and_unknown_null_or_removed_profiles_never_succeed()
 {
    for mode in 0..4 {
        let d = tempfile::tempdir().unwrap();
        let a = Archive::open(d.path()).unwrap();
        let (mut c, file, path, name) = fixture(d.path(), b"abc");
        c["fingerprintProfile"] = "json-canonical-ordinal-v1".into();
        fingerprint(&mut c);
        match mode {
            1 => c["fingerprintProfile"] = "future-profile".into(),
            2 => c["fingerprintProfile"] = serde_json::Value::Null,
            3 => {
                c.as_object_mut().unwrap().remove("fingerprintProfile");
            }
            _ => {}
        }
        fs::write(&file, serde_json::to_vec(&c).unwrap()).unwrap();
        let before = snapshot(d.path());
        let result = a.check_web_archive_files(&path, &name, &AtomicBool::new(false), |_| {});
        if mode == 0 {
            let report = result.unwrap();
            assert!(
                report.inventory_fingerprint_verified
                    && report.listed_file_hashes_verified
                    && !report.retirement_allowed
                    && !report.coverage_verified
            );
            assert_eq!(
                report.fingerprint_profile.as_deref(),
                Some("json-canonical-ordinal-v1")
            );
        } else {
            assert_eq!(
                result.unwrap_err(),
                if mode == 3 {
                    OriginalError::Fingerprint
                } else {
                    OriginalError::Invalid
                }
            );
        }
        let found = a.web_archives();
        assert!(!found.fingerprints_verified && !found.integrity_verified);
        assert_eq!(found.entries[0].issue.is_some(), mode == 1 || mode == 2);
        assert_eq!(snapshot(d.path()), before);
    }
}
