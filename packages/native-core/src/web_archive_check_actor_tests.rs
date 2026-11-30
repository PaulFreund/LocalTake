use super::*;
use crate::{original_web_archive_check_tests::fixture, originals::Archive};
#[tokio::test]
async fn web_check_actor_binds_identity_preserves_files_and_clears_error_refresh_disable() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("source");
    let a = Archive::open(&root).unwrap();
    let (c, file, path, name) = fixture(&root, b"abc");
    drop(a);
    let r = Uuid::parse_str(c["inventory"]["recording"]["recordingId"].as_str().unwrap()).unwrap();
    let p = Uuid::parse_str(
        c["inventory"]["recording"]["participantId"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let mut client = Client::start(&d.path().join("profile"), &d.path().join("locks"));
    client.wait(|s| !s.status.is_empty()).await;
    client
        .send(Command::Archive {
            directory: Some(root.clone()),
        })
        .await;
    client.wait(|s| s.archive.available && !s.busy).await;
    for (rid, pid, filename) in [
        (Uuid::new_v4(), p, name.clone()),
        (r, Uuid::new_v4(), name.clone()),
        (r, p, name.replace(".archive.", ".transfer.")),
    ] {
        client
            .send(Command::CheckWebArchive {
                path: path.clone(),
                catalog_file: filename,
                recording_id: rid,
                participant_id: pid,
            })
            .await;
    }
    client
        .wait(|s| s.error.contains("Für die Dateiprüfung"))
        .await;
    assert!(client.state.borrow().web_archive_check.result.is_none());
    client
        .send(Command::CheckWebArchive {
            path: path.clone(),
            catalog_file: name.clone(),
            recording_id: r,
            participant_id: p,
        })
        .await;
    let result = client
        .wait(|s| s.web_archive_check.result.is_some() && !s.web_archive_check.running)
        .await;
    let checked = result.web_archive_check.result.unwrap();
    assert_eq!((checked.recording_id, checked.participant_id), (r, p));
    assert!(checked.listed_file_hashes_verified && !checked.retirement_allowed);
    assert!(
        result.archive.entries.is_empty()
            && result.archive.sessions.is_empty()
            && !result.archive.web_archives.integrity_verified
    );
    assert_eq!(
        fs::read(file.parent().unwrap().parent().unwrap().join("missing.wav")).unwrap(),
        b"abc"
    );
    let media = file.parent().unwrap().parent().unwrap().join("missing.wav");
    fs::write(&media, b"abd").unwrap();
    client
        .send(Command::CheckWebArchive {
            path,
            catalog_file: name,
            recording_id: r,
            participant_id: p,
        })
        .await;
    let failed = client
        .wait(|s| !s.web_archive_check.running && !s.web_archive_check.error.is_empty())
        .await;
    assert!(
        failed.web_archive_check.result.is_none()
            && failed.web_archive_check.error.contains("Hash")
    );
    assert_eq!(fs::read(media).unwrap(), b"abd");
    client.send(Command::RefreshArchive).await;
    client
        .wait(|s| !s.busy && s.web_archive_check.status.is_empty())
        .await;
    client.send(Command::Archive { directory: None }).await;
    client.wait(|s| !s.busy && !s.archive.available).await;
    assert!(client.state.borrow().web_archive_check.path.is_none());
    client.stop().await;
    assert!(Archive::open(root.clone()).is_ok());
    assert!(!root.join("local").exists());
}
