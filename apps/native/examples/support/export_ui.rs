use crate::frontend::{self, StudioWindow};
use localtake_native_core::{
    Command, ExportKind, Snapshot,
    originals::{OriginalEntry, Recording, SessionEntry, SessionManifest, SessionParticipant},
};
use slint::Model;

pub fn callbacks(app: &StudioWindow, receiver: &mut tokio::sync::mpsc::Receiver<Command>) {
    let entry = || {
        let recording_id = uuid::Uuid::new_v4();
        let participant_id = uuid::Uuid::new_v4();
        OriginalEntry {
            recording_id,
            participant_id,
            issue: None,
            completion: localtake_native_core::originals::CompletionMetadata::Unchecked,
            markers: Vec::new(),
            recording: Some(Recording {
                format_version: 1,
                recording_id,
                participant_id,
                participant_name: "Gleicher Name ÄΩ 😀".into(),
                created_at: "2026-11-04T00:00:00.000Z".into(),
                app_version: "synthetic-ui".into(),
                track_ids: vec![uuid::Uuid::new_v4()],
                room_id: None,
                session_name: None,
                session_started_at: None,
                purpose: Some("recording".into()),
            }),
        }
    };
    let a = entry();
    let b = entry();
    let mut state = Snapshot::default();
    state.archive.available = true;
    state.archive.directory = std::env::temp_dir()
        .join("synthetic-ui-originals")
        .to_string_lossy()
        .into_owned();
    state.archive.entries = vec![
        a.clone(),
        b.clone(),
        OriginalEntry {
            recording_id: uuid::Uuid::new_v4(),
            participant_id: uuid::Uuid::new_v4(),
            recording: None,
            issue: Some("synthetic broken metadata".into()),
            completion: localtake_native_core::originals::CompletionMetadata::Unchecked,
            markers: Vec::new(),
        },
    ];
    state.archive.sessions = vec![
        SessionEntry {
            recording_id: a.recording_id,
            issue: None,
            manifest: Some(SessionManifest {
                format_version: 1,
                recording_id: a.recording_id,
                room_id: Some(uuid::Uuid::new_v4()),
                started_at: "2026-11-04T00:00:00Z".into(),
                room_name: Some("Gleicher Sitzungsname".into()),
                duration_ms: None,
                participants: vec![
                    SessionParticipant {
                        id: a.participant_id,
                        name: "Host".into(),
                        role: "host".into(),
                        state: None,
                        bytes: None,
                    },
                    SessionParticipant {
                        id: b.participant_id,
                        name: "Gast ohne passende Originale".into(),
                        role: "guest".into(),
                        state: None,
                        bytes: None,
                    },
                ],
            }),
        },
        SessionEntry {
            recording_id: uuid::Uuid::new_v4(),
            manifest: None,
            issue: Some("synthetic damaged roster".into()),
        },
    ];
    let mut second = state.archive.sessions[0].clone();
    second.recording_id = b.recording_id;
    second.manifest.as_mut().unwrap().recording_id = b.recording_id;
    state.archive.sessions.insert(1, second);
    frontend::render(app, state.clone());
    assert!(
        app.get_archive_catalog()
            .contains("2 erwartet, 1 ohne lesbare Aufnahmemetadaten")
            && app
                .get_archive_catalog()
                .contains("synthetic damaged roster")
    );
    assert!(app.get_export_enabled());
    assert_eq!(app.get_export_originals().row_count(), 2);
    assert_eq!(app.get_export_selected_index(), 0);
    assert_eq!(app.get_export_sessions().row_count(), 2);
    assert_eq!(app.get_export_session_selected_index(), 0);
    app.invoke_export_audio();
    app.invoke_export_video();
    app.invoke_export_recording();
    app.invoke_export_session();
    app.invoke_export_web_archive();
    app.invoke_import_originals();
    app.invoke_import_partial_originals();
    assert!(receiver.try_recv().is_err());
    app.set_export_selected_index(1);
    app.set_export_session_selected_index(1);
    state.archive.entries.reverse();
    state.archive.sessions.reverse();
    frontend::render(app, state.clone());
    assert_eq!(app.get_export_selected_index(), 2);
    assert_eq!(app.get_export_session_selected_index(), 2);
    let target = std::env::temp_dir().join("synthetic-ui-export");
    app.set_export_destination(target.to_string_lossy().as_ref().into());
    app.invoke_export_audio();
    assert!(
        matches!(receiver.try_recv().unwrap(), Command::Export {kind: ExportKind::Audio, recording_id, participant_id, destination} if recording_id == a.recording_id && participant_id == a.participant_id && destination == target)
    );
    assert!(app.get_busy());
    app.invoke_export_audio();
    app.invoke_export_video();
    app.invoke_export_recording();
    app.invoke_export_session();
    app.invoke_export_web_archive();
    app.invoke_import_originals();
    app.invoke_import_partial_originals();
    assert!(receiver.try_recv().is_err());
    frontend::render(app, state.clone());
    app.set_folder_picker_open(true);
    app.invoke_export_audio();
    app.invoke_export_video();
    app.invoke_export_recording();
    app.invoke_export_session();
    app.invoke_export_web_archive();
    app.invoke_import_originals();
    app.invoke_import_partial_originals();
    assert!(receiver.try_recv().is_err());
    app.set_folder_picker_open(false);
    app.set_export_destination("relative-folder".into());
    app.invoke_export_audio();
    app.invoke_export_video();
    app.invoke_export_recording();
    app.invoke_export_session();
    app.invoke_export_web_archive();
    app.invoke_import_originals();
    app.invoke_import_partial_originals();
    assert!(receiver.try_recv().is_err());
    assert!(app.get_error().contains("absoluten"));
    app.set_export_destination(target.to_string_lossy().as_ref().into());
    state.session_open = true;
    frontend::render(app, state.clone());
    assert!(!app.get_export_enabled());
    app.invoke_export_audio();
    app.invoke_export_video();
    app.invoke_export_recording();
    app.invoke_export_session();
    app.invoke_export_web_archive();
    app.invoke_import_originals();
    app.invoke_import_partial_originals();
    app.invoke_browse_export();
    app.invoke_refresh_archive();
    assert!(receiver.try_recv().is_err());
    state.session_open = false;
    state.export.running = true;
    state.export.kind = ExportKind::Video;
    frontend::render(app, state.clone());
    assert!(app.get_busy() && app.get_source_choice_locked() && !app.get_export_enabled());
    app.invoke_cancel_export();
    assert!(matches!(
        receiver.try_recv().unwrap(),
        Command::CancelExport
    ));
    assert!(app.get_export_cancelling());
    app.invoke_cancel_export();
    assert!(receiver.try_recv().is_err());
    state.export.running = false;
    frontend::render(app, state.clone());
    app.invoke_export_video();
    assert!(
        matches!(receiver.try_recv().unwrap(), Command::Export {kind: ExportKind::Video, recording_id, participant_id, destination} if recording_id == a.recording_id && participant_id == a.participant_id && destination == target)
    );
    assert!(app.get_busy());
    frontend::render(app, state.clone());
    app.invoke_export_recording();
    assert!(
        matches!(receiver.try_recv().unwrap(), Command::Export {kind: ExportKind::Recording, recording_id, participant_id, destination} if recording_id == a.recording_id && participant_id == a.participant_id && destination == target)
    );
    assert!(app.get_busy());
    frontend::render(app, state.clone());
    app.invoke_export_session();
    assert!(
        matches!(receiver.try_recv().unwrap(), Command::ExportSession { recording_id, destination } if recording_id == a.recording_id && destination == target)
    );
    assert!(app.get_busy());
    frontend::render(app, state.clone());
    app.invoke_refresh_archive();
    assert!(matches!(
        receiver.try_recv().unwrap(),
        Command::RefreshArchive
    ));
    frontend::render(app, state.clone());
    app.invoke_export_web_archive();
    assert!(
        matches!(receiver.try_recv().unwrap(), Command::Export {kind:ExportKind::WebArchive,recording_id,participant_id,destination} if recording_id==a.recording_id && participant_id==a.participant_id && destination==target)
    );
    assert!(app.get_busy());
    frontend::render(app, state.clone());
    app.invoke_import_originals();
    app.invoke_import_partial_originals();
    assert!(
        matches!(receiver.try_recv().unwrap(), Command::Export {kind:ExportKind::OriginalsImport,recording_id,participant_id,destination}
        if recording_id==a.recording_id && participant_id==a.participant_id && destination==target)
    );
    assert!(app.get_busy());
    app.invoke_export_web_archive();
    app.invoke_import_originals();
    app.invoke_import_partial_originals();
    app.invoke_refresh_archive();
    assert!(receiver.try_recv().is_err());
    state.export.kind = ExportKind::OriginalsImport;
    state.export.running = true;
    frontend::render(app, state.clone());
    app.invoke_cancel_export();
    assert!(matches!(
        receiver.try_recv().unwrap(),
        Command::CancelExport
    ));
    assert!(app.get_export_cancelling());
    app.invoke_cancel_export();
    assert!(receiver.try_recv().is_err());
    state.export.running = false;
    frontend::render(app, state.clone());
    app.invoke_import_partial_originals();
    assert!(
        matches!(receiver.try_recv().unwrap(),Command::Export{kind:ExportKind::PartialOriginalsImport,recording_id,participant_id,destination}
        if recording_id==a.recording_id && participant_id==a.participant_id && destination==target)
    );
    assert!(app.get_busy());
    app.invoke_import_originals();
    app.invoke_import_partial_originals();
    app.invoke_export_web_archive();
    assert!(receiver.try_recv().is_err());
    state.export.kind = ExportKind::PartialOriginalsImport;
    state.export.running = true;
    frontend::render(app, state.clone());
    app.invoke_cancel_export();
    assert!(matches!(
        receiver.try_recv().unwrap(),
        Command::CancelExport
    ));
    app.invoke_cancel_export();
    assert!(receiver.try_recv().is_err());
    state.export.running = false;
    frontend::render(app, state.clone());
    let chosen = app.get_export_originals().row_data(1).unwrap();
    assert_eq!(
        chosen.web_path.as_str(),
        format!(
            "Native-Archiv/Aufnahme-2026-11-04_00-00-00-{}",
            &a.recording_id.to_string()[..12]
        )
    );
    state.export.kind = ExportKind::WebArchive;
    state.export.running = true;
    frontend::render(app, state.clone());
    app.invoke_cancel_export();
    assert!(matches!(
        receiver.try_recv().unwrap(),
        Command::CancelExport
    ));
    app.invoke_cancel_export();
    assert!(receiver.try_recv().is_err());
    state.export.running = false;
    frontend::render(app, state.clone());
    frontend::render(app, state.clone());
    for guard in 0..6 {
        state.session_open = guard == 2;
        state.export.running = guard == 3;
        state.web_archive_check.running = guard == 4;
        state.web_original_check.running = guard == 5;
        frontend::render(app, state.clone());
        app.set_export_selected_index(if guard == 0 { 0 } else { 2 });
        app.set_folder_picker_open(guard == 1);
        app.invoke_check_web_originals();
        assert!(receiver.try_recv().is_err(), "original guard {guard}");
    }
    state.session_open = false;
    state.export.running = false;
    state.web_archive_check.running = false;
    state.web_original_check.running = false;
    app.set_folder_picker_open(false);
    frontend::render(app, state.clone());
    app.set_export_selected_index(2);
    app.set_export_destination("relative".into());
    app.invoke_check_web_originals();
    assert!(receiver.try_recv().is_err());
    app.set_export_destination(target.to_string_lossy().as_ref().into());
    app.invoke_check_web_originals();
    assert!(
        matches!(receiver.try_recv().unwrap(),Command::CheckWebArchiveOriginals{recording_id,participant_id,destination,path}
        if recording_id==a.recording_id&&participant_id==a.participant_id&&destination==target&&path==localtake_native_core::originals::web_archive_path(a.recording.as_ref().unwrap()).unwrap())
    );
    assert!(app.get_busy() && app.get_web_original_detail().is_empty());
    app.invoke_check_web_originals();
    app.invoke_export_audio();
    app.invoke_export_web_archive();
    app.invoke_refresh_archive();
    assert!(receiver.try_recv().is_err());
    state.web_original_check.running = true;
    frontend::render(app, state.clone());
    assert!(app.get_source_choice_locked() && !app.get_export_enabled());
    app.invoke_cancel_web_original_check();
    assert!(matches!(
        receiver.try_recv().unwrap(),
        Command::CancelExport
    ));
    assert!(app.get_web_original_cancelling());
    app.invoke_cancel_web_original_check();
    assert!(receiver.try_recv().is_err());
    state.web_original_check = Default::default();
    frontend::render(app, state.clone());
    state
        .archive
        .entries
        .retain(|e| e.recording_id != a.recording_id);
    frontend::render(app, state.clone());
    assert_eq!(app.get_export_selected_index(), 0);
    assert_eq!(app.get_export_session_selected_index(), 2);
    state
        .archive
        .sessions
        .retain(|e| e.recording_id != a.recording_id);
    frontend::render(app, state.clone());
    assert_eq!(app.get_export_session_selected_index(), 0);
    app.set_export_selected_index(1);
    app.set_export_session_selected_index(1);
    state.archive.directory.push_str("-different-root");
    frontend::render(app, state.clone());
    assert_eq!(app.get_export_selected_index(), 0);
    assert_eq!(app.get_export_session_selected_index(), 0);
    state.archive.entries.clear();
    frontend::render(app, state.clone());
    assert!(app.get_export_enabled());
    assert_eq!(app.get_export_originals().row_count(), 0);
    assert_eq!(app.get_export_sessions().row_count(), 1);
    app.set_export_session_selected_index(1);
    app.invoke_export_session();
    assert!(
        matches!(receiver.try_recv().unwrap(), Command::ExportSession { recording_id, destination } if recording_id == b.recording_id && destination == target)
    );
    use localtake_native_core::originals::CompletionMetadata;
    for (completion, label) in [
        (
            CompletionMetadata::Unchecked,
            "Abschlussbeleg noch nicht zugeordnet",
        ),
        (CompletionMetadata::Missing, "Abschlussbeleg fehlt"),
        (
            CompletionMetadata::Unreadable,
            "Abschlussbeleg nicht lesbar oder ungültig",
        ),
        (
            CompletionMetadata::Partial,
            "Abschlussbeleg: Teilbestand oder offener Abschluss",
        ),
        (
            CompletionMetadata::SourcesSaved,
            "Quellen als gespeichert gemeldet · Medien nicht neu geprüft",
        ),
    ] {
        let mut catalog = Snapshot::default();
        let mut original = a.clone();
        original.completion = completion;
        catalog.archive.entries.push(original);
        frontend::render(app, catalog);
        assert!(app.get_archive_catalog().contains(label));
        assert!(
            app.get_archive_catalog()
                .contains(&a.recording_id.to_string())
        );
    }
    frontend::render(app, Snapshot::default());
    println!(
        "Native audio/video/recording/session/Web archive export UI callbacks: exact IDs and kind, independent roster selection without media, reorder, removed identity/root, placeholder, missing selection, relative destination, busy/picker/session guards, shared cancel, Web original comparison and refresh passed."
    );
}
