use super::*;
use crate::{ExportKind, originals::Archive};

#[tokio::test]
async fn import_ui_actor_binds_selected_full_identity_and_preserves_failed_destination() {
    let d = tempfile::tempdir().unwrap();
    let source = d.path().join("source");
    let destination = d.path().join("destination");
    fs::create_dir(&destination).unwrap();
    let archive = Archive::open(&source).unwrap();
    let r = offline_export_source(&archive, ExportKind::OriginalsImport, 1);
    drop(archive);
    let mut client = Client::start(&d.path().join("profile"), &d.path().join("locks"));
    client.wait(|s| !s.status.is_empty()).await;
    client
        .send(Command::Archive {
            directory: Some(source.clone()),
        })
        .await;
    client.wait(|s| s.archive.available && !s.busy).await;
    client
        .send(Command::Export {
            kind: ExportKind::OriginalsImport,
            recording_id: r.recording_id,
            participant_id: Uuid::new_v4(),
            destination: destination.clone(),
        })
        .await;
    client
        .wait(|s| s.error.contains("Zum Originalübernahme"))
        .await;
    assert_eq!(fs::read_dir(&destination).unwrap().count(), 0);
    client
        .send(offline_export_command(
            ExportKind::OriginalsImport,
            &r,
            destination.clone(),
        ))
        .await;
    let s = client
        .wait(|s| !s.export.running && !s.export.output_directory.is_empty())
        .await;
    assert_eq!(s.export.kind, ExportKind::OriginalsImport);
    assert_eq!(
        (s.export.recording_id, s.export.participant_id),
        (Some(r.recording_id), Some(r.participant_id))
    );
    assert!(
        s.export.detail.contains(&r.recording_id.to_string())
            && s.export.detail.contains(&r.participant_id.to_string())
    );
    let a = Archive::open(&destination).unwrap();
    let report = a.scan(r.recording_id, r.participant_id).unwrap();
    assert!(report.complete);
    drop(a);
    let segment = &report.segments[0];
    let media = destination
        .join("local")
        .join(r.recording_id.to_string())
        .join(r.participant_id.to_string())
        .join("tracks")
        .join(segment.track_id.to_string())
        .join(segment.epoch_id.to_string())
        .join(&segment.file_name);
    let mut bad = fs::read(&media).unwrap();
    bad[56] ^= 1;
    fs::write(&media, &bad).unwrap();
    client
        .send(offline_export_command(
            ExportKind::OriginalsImport,
            &r,
            destination.clone(),
        ))
        .await;
    let failed = client
        .wait(|s| !s.export.running && !s.export.error.is_empty())
        .await;
    assert!(failed.export.detail.is_empty() && failed.export.output_directory.is_empty());
    assert_eq!(fs::read(&media).unwrap(), bad);
    client.stop().await;
    assert!(Archive::open(source).is_ok());
    assert!(Archive::open(destination).is_ok());
}
