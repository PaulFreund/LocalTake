use crate::{original_tests::fixture, originals::*};
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub(crate) fn write_fixture(root: &Path) -> (Recording, serde_json::Value, PathBuf) {
    let (r, t) = fixture();
    let segment = Segment {
        format_version: 1,
        recording_id: r.recording_id,
        participant_id: r.participant_id,
        track_id: t.track_id,
        epoch_id: t.epoch_id,
        sequence: 0,
        file_name: Segment::name(0, 0, Kind::Audio),
        byte_length: 3896,
        sha256: "a".repeat(64),
        media_start_us: 0,
        media_duration_us: 10000,
        sample_start: Some(0),
        sample_count: Some(480),
        frame_count: None,
        first_frame_is_key: None,
        clock_mapping_id: t.clock.id,
    };
    let path = [
        "Web-Raum".to_owned(),
        format!(
            "Aufnahme-2026-11-04_08-00-00-{}",
            &r.recording_id.to_string()[..12]
        ),
    ];
    let parent = root.join(&path[0]).join(&path[1]).join("metadata");
    fs::create_dir_all(&parent).unwrap();
    let file = parent.join(format!("{}.archive.json", r.participant_id));
    let value = serde_json::json!({"formatVersion":1,"type":"archive","path":path,
        "inventory":{"recording":r,"tracks":[t],"segments":[segment],"complete":true,"coverageVerified":true,"issues":[],"warnings":[]},
        "fingerprint":"a".repeat(64),"files":[{"name":"missing.wav","bytes":3896,"chunks":["a".repeat(64)]}],
        "originals":[{"path":"recording.json","bytes":100,"hash":"a".repeat(64)}],
        "metadataFiles":[{"path":"derived/timeline.json","file":format!("{}.timeline.json",r.participant_id),"bytes":100,"hash":"a".repeat(64)}]});
    fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
    (r, value, file)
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

#[test]
fn web_catalog_discovery_reads_archive_and_transfer_declarations_without_media_or_fingerprint_proof()
 {
    let dir = tempfile::tempdir().unwrap();
    let a = Archive::open(dir.path()).unwrap();
    let (r, mut value, file) = write_fixture(dir.path());
    value["type"] = "transfer".into();
    value["destinationId"] = Uuid::new_v4().to_string().into();
    value["files"] = serde_json::json!([]);
    value["originals"] = serde_json::json!([]);
    value["metadataFiles"] = serde_json::json!([]);
    fs::write(
        file.with_file_name(format!("{}.transfer.json", r.participant_id)),
        serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();
    let before = snapshot(dir.path());
    let out = a.web_archives();
    assert_eq!(out.entries.len(), 2);
    assert!(
        out.issues.is_empty()
            && !out.limited
            && !out.integrity_verified
            && !out.fingerprints_verified
    );
    let e = out
        .entries
        .iter()
        .find(|e| e.kind == WebCatalogKind::Archive)
        .unwrap();
    assert_eq!(e.recording.as_ref().unwrap(), &r);
    assert_eq!(e.declared_complete, Some(true));
    assert_eq!(e.declared_coverage_verified, Some(true));
    assert_eq!(
        (
            e.declared_media_files,
            e.declared_media_bytes,
            e.declared_metadata_files
        ),
        (1, 3896, 1)
    );
    assert!(e.issue.is_none());
    assert!(
        out.entries
            .iter()
            .find(|e| e.kind == WebCatalogKind::Transfer)
            .unwrap()
            .destination_id
            .is_some()
    );
    assert!(a.catalog().unwrap().is_empty() && a.sessions().unwrap().is_empty());
    assert!(!dir.path().join("local").exists());
    assert_eq!(snapshot(dir.path()), before);
}

#[test]
fn web_catalog_discovery_identity_path_format_and_nested_identity_failures_remain_visible_and_byte_exact()
 {
    let dir = tempfile::tempdir().unwrap();
    let a = Archive::open(dir.path()).unwrap();
    let (_, value, file) = write_fixture(dir.path());
    for case in 0..6 {
        let mut bad = value.clone();
        match case {
            0 => bad["formatVersion"] = 2.into(),
            1 => bad["path"][0] = "../other".into(),
            2 => bad["inventory"]["recording"]["participantId"] = Uuid::new_v4().to_string().into(),
            3 => bad["type"] = "transfer".into(),
            4 => bad["inventory"]["segments"][0]["recordingId"] = Uuid::new_v4().to_string().into(),
            _ => {
                bad["inventory"]["segments"][0]["clockMappingId"] =
                    Uuid::new_v4().to_string().into()
            }
        }
        let raw = serde_json::to_vec(&bad).unwrap();
        fs::write(&file, &raw).unwrap();
        let out = a.web_archives();
        assert_eq!(out.entries.len(), 1);
        assert!(out.entries[0].recording.is_none() && out.entries[0].issue.is_some());
        assert_eq!(fs::read(&file).unwrap(), raw);
    }
}

#[test]
fn web_catalog_discovery_rejects_bad_file_descriptors_paths_hashes_and_transfer_claims() {
    let dir = tempfile::tempdir().unwrap();
    let a = Archive::open(dir.path()).unwrap();
    let (r, value, file) = write_fixture(dir.path());
    for case in 0..7 {
        let mut bad = value.clone();
        match case {
            0 => bad["files"][0]["name"] = "../escape.wav".into(),
            1 => bad["files"][0]["chunks"] = serde_json::json!([]),
            2 => bad["files"][0]["bytes"] = 0.into(),
            3 => bad["fingerprint"] = "X".repeat(64).into(),
            4 => bad["originals"][0]["path"] = "C:/outside.json".into(),
            5 => bad["metadataFiles"][0]["file"] = "../outside.json".into(),
            _ => bad["files"][0]["chunks"][0] = "bad".into(),
        }
        fs::write(&file, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(a.web_archives().entries[0].issue.is_some());
    }
    fs::remove_file(&file).unwrap();
    let target = file.with_file_name(format!("{}.transfer.json", r.participant_id));
    let mut bad = value;
    bad["type"] = "transfer".into();
    bad["files"] = serde_json::json!([]);
    bad["originals"] = serde_json::json!([]);
    bad["metadataFiles"] = serde_json::json!([]);
    fs::write(&target, serde_json::to_vec(&bad).unwrap()).unwrap();
    assert!(a.web_archives().entries[0].issue.is_some());
    bad["destinationId"] = Uuid::nil().to_string().into();
    fs::write(&target, serde_json::to_vec(&bad).unwrap()).unwrap();
    assert!(a.web_archives().entries[0].issue.is_some());
}

#[test]
fn web_catalog_discovery_malformed_empty_oversized_and_exact_bound_remain_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let a = Archive::open(dir.path()).unwrap();
    let (_, value, file) = write_fixture(dir.path());
    for bytes in [b"".as_slice(), b"{broken", b"[]"] {
        fs::write(&file, bytes).unwrap();
        assert!(a.web_archives().entries[0].issue.is_some());
        assert_eq!(fs::read(&file).unwrap(), bytes);
    }
    let mut raw = serde_json::to_vec(&value).unwrap();
    raw.resize(8 * 1024 * 1024, b' ');
    fs::write(&file, &raw).unwrap();
    assert!(a.web_archives().entries[0].recording.is_some());
    raw.push(b' ');
    fs::write(&file, &raw).unwrap();
    let out = a.web_archives();
    assert!(out.limited && out.entries[0].issue.is_some());
    assert_eq!(fs::read(file).unwrap(), raw);
}

#[test]
fn web_catalog_discovery_total_read_budget_keeps_a_bounded_partial_result() {
    let dir = tempfile::tempdir().unwrap();
    let a = Archive::open(dir.path()).unwrap();
    let (_, value, file) = write_fixture(dir.path());
    fs::remove_file(&file).unwrap();
    for n in 1..=3 {
        let id = Uuid::from_u128(n);
        let mut c = value.clone();
        c["inventory"]["recording"]["participantId"] = id.to_string().into();
        c["inventory"]["segments"][0]["participantId"] = id.to_string().into();
        let mut bytes = serde_json::to_vec(&c).unwrap();
        bytes.resize(8 * 1024 * 1024, b' ');
        fs::write(file.with_file_name(format!("{id}.archive.json")), bytes).unwrap();
    }
    let out = a.web_archives();
    assert!(out.limited && !out.issues.is_empty());
    assert_eq!(out.entries.len(), 3);
    assert_eq!(
        out.entries.iter().filter(|e| e.recording.is_some()).count(),
        2
    );
    assert!(!dir.path().join("local").exists());
}

#[test]
fn web_catalog_discovery_entry_budget_reports_truncation_without_unbounded_snapshot_data() {
    let dir = tempfile::tempdir().unwrap();
    let a = Archive::open(dir.path()).unwrap();
    let (_, _, file) = write_fixture(dir.path());
    fs::remove_file(&file).unwrap();
    for n in 1..=513 {
        fs::write(
            file.with_file_name(format!("{}.archive.json", Uuid::from_u128(n))),
            b"{}",
        )
        .unwrap();
    }
    let out = a.web_archives();
    assert_eq!(out.entries.len(), 512);
    assert!(out.limited && !out.issues.is_empty());
    assert!(out.entries.iter().all(|e| e.issue.is_some()));
}

#[test]
fn web_catalog_discovery_directory_budget_and_errors_do_not_hide_native_originals() {
    let dir = tempfile::tempdir().unwrap();
    let a = Archive::open(dir.path()).unwrap();
    let (r, t) = fixture();
    crate::original_tests::audio(&a, &r, &t, 0, 0, &[0.25; 960]).unwrap();
    let (_, _, file) = write_fixture(dir.path());
    let parent = file.parent().unwrap();
    for n in 0..1025 {
        fs::write(parent.join(format!("unknown{n}")), b"x").unwrap();
    }
    let before = snapshot(dir.path());
    let out = a.web_archives();
    assert!(out.limited && !out.issues.is_empty());
    assert_eq!(a.catalog().unwrap().len(), 1);
    assert_eq!(
        a.scan(r.recording_id, r.participant_id)
            .unwrap()
            .segments
            .len(),
        1
    );
    assert_eq!(snapshot(dir.path()), before);
}

#[test]
fn web_catalog_discovery_zero_partial_unicode_and_unknown_files_have_explicit_scope() {
    let dir = tempfile::tempdir().unwrap();
    let a = Archive::open(dir.path()).unwrap();
    let (mut r, mut value, file) = write_fixture(dir.path());
    r.participant_name = "ÄΩ 😀".into();
    value["inventory"]["recording"] = serde_json::to_value(&r).unwrap();
    value["inventory"]["complete"] = false.into();
    value["files"] = serde_json::json!([]);
    fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
    fs::write(
        file.parent().unwrap().join("unknown.archive.json"),
        b"{broken",
    )
    .unwrap();
    fs::write(file.parent().unwrap().join("participants.json"), b"{broken").unwrap();
    let out = a.web_archives();
    assert_eq!(out.entries.len(), 1);
    assert_eq!(out.entries[0].declared_complete, Some(false));
    assert_eq!(
        out.entries[0].recording.as_ref().unwrap().participant_name,
        r.participant_name
    );
    assert_eq!(out.entries[0].declared_media_files, 0);
    assert!(!out.integrity_verified && !out.fingerprints_verified);
}

#[test]
fn web_catalog_discovery_redirected_room_take_metadata_and_catalog_are_not_followed() {
    fn link(source: &Path, target: &Path, directory: bool) -> std::io::Result<()> {
        #[cfg(unix)]
        {
            let _ = directory;
            std::os::unix::fs::symlink(source, target)
        }
        #[cfg(windows)]
        {
            if directory {
                std::os::windows::fs::symlink_dir(source, target)
            } else {
                std::os::windows::fs::symlink_file(source, target)
            }
        }
    }
    for level in 0..4 {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let a = Archive::open(dir.path()).unwrap();
        let (_, value, source) = write_fixture(other.path());
        let room = other.path().join(value["path"][0].as_str().unwrap());
        let take = room.join(value["path"][1].as_str().unwrap());
        let dest_room = dir.path().join(value["path"][0].as_str().unwrap());
        let dest_take = dest_room.join(value["path"][1].as_str().unwrap());
        let dest_meta = dest_take.join("metadata");
        let result = match level {
            0 => link(&room, &dest_room, true),
            1 => {
                fs::create_dir(&dest_room).unwrap();
                link(&take, &dest_take, true)
            }
            2 => {
                fs::create_dir_all(&dest_take).unwrap();
                link(&take.join("metadata"), &dest_meta, true)
            }
            _ => {
                fs::create_dir_all(&dest_meta).unwrap();
                link(&source, &dest_meta.join(source.file_name().unwrap()), false)
            }
        };
        if result.is_err() {
            eprintln!(
                "symlink capability unavailable; real junction coverage belongs to runtime probe"
            );
            continue;
        }
        let before = snapshot(other.path());
        let out = a.web_archives();
        assert!(out.entries.iter().all(|e| e.recording.is_none()));
        assert!(!out.issues.is_empty() || out.entries.iter().any(|e| e.issue.is_some()));
        assert_eq!(snapshot(other.path()), before);
    }
}

#[test]
fn web_catalog_discovery_refresh_updates_declarations_without_creating_original_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let a = Archive::open(dir.path()).unwrap();
    let (_, mut value, file) = write_fixture(dir.path());
    let first = a.web_archives();
    value["inventory"]["complete"] = false.into();
    fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
    let next = a.web_archives();
    assert_eq!(first.entries[0].declared_complete, Some(true));
    assert_eq!(next.entries[0].declared_complete, Some(false));
    assert!(a.catalog().unwrap().is_empty() && a.sessions().unwrap().is_empty());
    assert!(!dir.path().join("local").exists());
}
