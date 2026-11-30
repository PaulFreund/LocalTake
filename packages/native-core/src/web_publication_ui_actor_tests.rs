use super::*;
use crate::{
    ExportKind,
    originals::{Archive, web_archive_path},
};

#[tokio::test]
async fn web_publication_ui_actor_binds_full_source_identity_and_clears_failed_result() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("source");
    let destination = d.path().join("destination");
    fs::create_dir(&destination).unwrap();
    let archive = Archive::open(&root).unwrap();
    let r = offline_export_source(&archive, ExportKind::WebArchive, 1);
    drop(archive);
    let mut client = Client::start(&d.path().join("profile"), &d.path().join("locks"));
    client.wait(|s| !s.status.is_empty()).await;
    client
        .send(Command::Archive {
            directory: Some(root.clone()),
        })
        .await;
    client.wait(|s| s.archive.available && !s.busy).await;
    client
        .send(Command::Export {
            kind: ExportKind::WebArchive,
            recording_id: r.recording_id,
            participant_id: Uuid::new_v4(),
            destination: destination.clone(),
        })
        .await;
    client
        .wait(|s| s.error.contains("Zum Webarchivexport"))
        .await;
    assert_eq!(fs::read_dir(&destination).unwrap().count(), 0);
    client
        .send(offline_export_command(
            ExportKind::WebArchive,
            &r,
            destination.clone(),
        ))
        .await;
    let s = client
        .wait(|s| !s.export.running && !s.export.output_directory.is_empty())
        .await;
    assert_eq!(s.export.kind, ExportKind::WebArchive);
    assert_eq!(
        (s.export.recording_id, s.export.participant_id),
        (Some(r.recording_id), Some(r.participant_id))
    );
    let output = std::path::PathBuf::from(&s.export.output_directory);
    let marker = output
        .join("metadata")
        .join(format!("{}.archive.json", r.participant_id));
    let original = fs::read(&marker).unwrap();
    let c: serde_json::Value = serde_json::from_slice(&original).unwrap();
    assert_eq!(c["path"], serde_json::json!(web_archive_path(&r).unwrap()));
    assert!(!s.archive.web_archives.integrity_verified);
    let file = output.join(c["files"][0]["name"].as_str().unwrap());
    let mut bytes = fs::read(&file).unwrap();
    bytes[56] ^= 1;
    fs::write(&file, &bytes).unwrap();
    client
        .send(offline_export_command(
            ExportKind::WebArchive,
            &r,
            destination.clone(),
        ))
        .await;
    let failed = client
        .wait(|s| !s.export.running && !s.export.error.is_empty())
        .await;
    assert!(
        failed.export.error.contains("Exportkonflikt")
            && failed.export.detail.is_empty()
            && failed.export.output_directory.is_empty()
    );
    assert_eq!(fs::read(&file).unwrap(), bytes);
    assert_eq!(fs::read(marker).unwrap(), original);
    client.stop().await;
    assert!(Archive::open(root).is_ok());
    assert!(Archive::open(destination).is_ok());
}
