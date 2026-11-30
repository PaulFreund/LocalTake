use super::*;
use crate::{
    ExportKind,
    originals::{Archive, web_archive_path},
};
#[tokio::test]
async fn web_original_ui_actor_binds_full_ids_preview_path_and_clears_failure_refresh_root() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("source");
    let target = d.path().join("web");
    fs::create_dir(&target).unwrap();
    let a = Archive::open(&root).unwrap();
    let r = offline_export_source(&a, ExportKind::WebArchive, 1);
    let path = web_archive_path(&r).unwrap();
    a.export_web_archive(
        r.recording_id,
        r.participant_id,
        &target,
        &path,
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    drop(a);
    let mut client = Client::start(&d.path().join("profile"), &d.path().join("locks"));
    client.wait(|s| !s.status.is_empty()).await;
    client
        .send(Command::Archive {
            directory: Some(root.clone()),
        })
        .await;
    client.wait(|s| s.archive.available && !s.busy).await;
    let command = |rid, pid, path, destination| Command::CheckWebArchiveOriginals {
        recording_id: rid,
        participant_id: pid,
        path,
        destination,
    };
    for (rid, pid, selected, dir) in [
        (
            Uuid::new_v4(),
            r.participant_id,
            path.clone(),
            target.clone(),
        ),
        (r.recording_id, Uuid::new_v4(), path.clone(), target.clone()),
        (
            r.recording_id,
            r.participant_id,
            ["Other".into(), path[1].clone()],
            target.clone(),
        ),
        (
            r.recording_id,
            r.participant_id,
            path.clone(),
            std::path::PathBuf::from("relative"),
        ),
    ] {
        client.send(command(rid, pid, selected, dir)).await;
        client
            .wait(|s| s.error.contains("Für den Originalabgleich"))
            .await;
        assert!(client.state.borrow().web_original_check.result.is_none());
    }
    client
        .send(command(
            r.recording_id,
            r.participant_id,
            path.clone(),
            target.clone(),
        ))
        .await;
    let s = client
        .wait(|s| !s.web_original_check.running && s.web_original_check.result.is_some())
        .await;
    let result = s.web_original_check.result.unwrap();
    assert_eq!(
        (result.archive.recording_id, result.archive.participant_id),
        (r.recording_id, r.participant_id)
    );
    assert!(
        result.original_file_hashes_verified
            && result.source_inventory_matches
            && !result.retirement_allowed
    );
    let marker = target
        .join(&path[0])
        .join(&path[1])
        .join("metadata")
        .join(&result.archive.catalog_file);
    let original = fs::read(&marker).unwrap();
    let mut c: serde_json::Value = serde_json::from_slice(&original).unwrap();
    c["originals"].as_array_mut().unwrap().pop();
    let changed = serde_json::to_vec(&c).unwrap();
    fs::write(&marker, &changed).unwrap();
    {
        let web = Archive::open(&target).unwrap();
        web.check_web_archive_files(
            &path,
            &result.archive.catalog_file,
            &std::sync::atomic::AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    }
    client
        .send(command(
            r.recording_id,
            r.participant_id,
            path.clone(),
            target.clone(),
        ))
        .await;
    let failed = client
        .wait(|s| !s.web_original_check.running && !s.web_original_check.error.is_empty())
        .await;
    assert!(failed.web_original_check.result.is_none());
    assert_eq!(fs::read(&marker).unwrap(), changed);
    client.send(Command::RefreshArchive).await;
    client
        .wait(|s| !s.busy && s.web_original_check.status.is_empty())
        .await;
    fs::write(&marker, original).unwrap();
    client
        .send(command(
            r.recording_id,
            r.participant_id,
            path,
            target.clone(),
        ))
        .await;
    client.wait(|s| s.web_original_check.result.is_some()).await;
    client.send(Command::Archive { directory: None }).await;
    client
        .wait(|s| {
            !s.busy
                && !s.archive.available
                && s.web_original_check.result.is_none()
                && s.web_original_check.status.is_empty()
        })
        .await;
    client.stop().await;
    assert!(Archive::open(root).is_ok());
    assert!(Archive::open(target).is_ok());
}
