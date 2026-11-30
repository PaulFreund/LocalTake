use crate::frontend::{self, StudioWindow};
use localtake_native_core::{Command, Snapshot, originals::*};
use slint::Model;
use uuid::Uuid;
pub fn callbacks(app: &StudioWindow, receiver: &mut tokio::sync::mpsc::Receiver<Command>) {
    let recording_id = Uuid::new_v4();
    let participant_id = Uuid::new_v4();
    let recording = Recording {
        format_version: 1,
        recording_id,
        participant_id,
        participant_name: "Gleicher Name ÄΩ 😀".into(),
        created_at: "2026-11-04T00:00:00Z".into(),
        app_version: "synthetic-ui".into(),
        track_ids: vec![Uuid::new_v4()],
        room_id: None,
        session_name: None,
        session_started_at: None,
        purpose: None,
    };
    let first = WebArchiveEntry {
        path: [
            "Raum ÄΩ".into(),
            format!(
                "Aufnahme-2026-11-04_08-00-00-{}",
                &recording_id.to_string()[..12]
            ),
        ],
        catalog_file: format!("{participant_id}.archive.json"),
        participant_id,
        kind: WebCatalogKind::Archive,
        recording: Some(recording.clone()),
        declared_complete: Some(true),
        declared_coverage_verified: Some(true),
        declared_fingerprint: Some("a".repeat(64)),
        destination_id: None,
        declared_media_files: 1,
        declared_media_bytes: 100,
        declared_metadata_files: 8,
        issue: None,
    };
    let mut transfer = first.clone();
    transfer.kind = WebCatalogKind::Transfer;
    transfer.catalog_file = format!("{participant_id}.transfer.json");
    let mut broken = first.clone();
    broken.recording = None;
    broken.issue = Some("synthetic invalid metadata".into());
    let mut state = Snapshot::default();
    state.archive.available = true;
    state.archive.directory = std::env::temp_dir()
        .join("synthetic-web-check-ui")
        .to_string_lossy()
        .into();
    state.archive.web_archives.entries = vec![first.clone(), transfer, broken];
    frontend::render(app, state.clone());
    assert_eq!(app.get_web_check_rows().row_count(), 1);
    assert_eq!(app.get_web_check_selected_index(), 0);
    assert!(app.get_web_check_enabled() && !app.get_export_enabled());
    app.invoke_check_web_archive();
    assert!(app.get_error().contains("auswählen"));
    assert!(receiver.try_recv().is_err());
    app.set_web_check_selected_index(1);
    app.invoke_check_web_archive();
    match receiver.try_recv().unwrap() {
        Command::CheckWebArchive {
            path,
            catalog_file,
            recording_id: r,
            participant_id: p,
        } => {
            assert_eq!(path, first.path);
            assert_eq!(catalog_file, first.catalog_file);
            assert_eq!((r, p), (recording_id, participant_id));
        }
        _ => panic!("exact web check command"),
    }
    frontend::render(app, state.clone());
    let mut other = first.clone();
    other.path[0] = "Anderer Raum".into();
    state.archive.web_archives.entries.insert(0, other);
    frontend::render(app, state.clone());
    assert_eq!(app.get_web_check_selected_index(), 2);
    state.archive.web_archives.entries.remove(1);
    frontend::render(app, state.clone());
    assert_eq!(app.get_web_check_selected_index(), 0);
    app.set_web_check_selected_index(1);
    state.archive.directory.push('x');
    frontend::render(app, state.clone());
    assert_eq!(app.get_web_check_selected_index(), 0);
    for mode in 0..5 {
        let mut blocked = state.clone();
        match mode {
            0 => blocked.busy = true,
            1 => blocked.connected = true,
            2 => blocked.session_open = true,
            3 => blocked.export.running = true,
            _ => blocked.web_archive_check.running = true,
        };
        frontend::render(app, blocked);
        app.invoke_check_web_archive();
        assert!(receiver.try_recv().is_err());
        assert!(!app.get_web_check_enabled());
    }
    frontend::render(app, state.clone());
    app.set_web_check_selected_index(1);
    app.set_folder_picker_open(true);
    app.invoke_check_web_archive();
    assert!(receiver.try_recv().is_err());
    app.set_folder_picker_open(false);
    state.web_archive_check.running = true;
    frontend::render(app, state.clone());
    app.invoke_cancel_web_check();
    assert!(matches!(receiver.try_recv(), Ok(Command::CancelExport)));
    assert!(app.get_web_check_cancelling());
    app.invoke_cancel_web_check();
    assert!(receiver.try_recv().is_err());
    state.web_archive_check.running = false;
    state.web_archive_check.result = Some(WebArchiveFileCheck {
        path: first.path,
        catalog_file: first.catalog_file,
        catalog_sha256: "b".repeat(64),
        recording_id,
        participant_id,
        declared_inventory_fingerprint: "a".repeat(64),
        fingerprint_profile: None,
        declared_complete: true,
        media_files: 1,
        media_bytes: 100,
        metadata_files: 8,
        metadata_bytes: 200,
        listed_file_hashes_verified: true,
        inventory_fingerprint_verified: true,
        coverage_verified: false,
        originals_verified: false,
        delivery_verified: false,
        retirement_allowed: false,
    });
    frontend::render(app, state.clone());
    let detail = app.get_web_check_detail();
    for expected in [
        "Letzte Prüfung",
        "Inventarfingerprint: bestätigt",
        "1 Mediendatei(en)",
        "8 kopierte Metadatendatei(en)",
        "Vollständigkeit laut Beleg",
        "Keine Originalfreigabe",
    ] {
        assert!(detail.contains(expected), "{detail}");
    }
    assert!(
        detail.contains(&recording_id.to_string()) && detail.contains(&participant_id.to_string())
    );
    state.web_archive_check.result = None;
    state.web_archive_check.error = "synthetic checksum conflict".into();
    frontend::render(app, state);
    assert!(app.get_web_check_detail().is_empty() && !app.get_web_check_error().is_empty());
    frontend::render(app, Snapshot::default());
    assert_eq!(app.get_web_check_rows().row_count(), 0);
    assert_eq!(app.get_web_check_selected_index(), 0);
    assert!(app.get_web_check_detail().is_empty());
    println!(
        "Native Web archive check UI callbacks: exact full identity/path, placeholder, archive-only filtering, reorder/removal/root, busy/room/picker/export guards, shared cancel, last-check scope and stale-result clearing passed."
    );
}
