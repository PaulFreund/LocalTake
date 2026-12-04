use super::{
    Command, OriginalRow, SessionRow, Snapshot, StudioWindow, folder_picker::FolderPicker, submit,
};
use localtake_native_core::ExportKind;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{path::PathBuf, rc::Rc};
use tokio::sync::mpsc;
use uuid::Uuid;

fn export_destination_allowed(app: &StudioWindow) -> bool {
    if !app.get_private_storage_only() {
        return true;
    }
    let selected = app.get_private_export_directory();
    if !selected.is_empty() && app.get_export_destination() == selected {
        true
    } else {
        app.set_error("Zuerst den App-Exportordner ausdrücklich wählen.".into());
        false
    }
}

pub(crate) fn bind(app: &StudioWindow, sender: mpsc::Sender<Command>, picker: Rc<FolderPicker>) {
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_repair_originals(move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        if owner.closing()
            || !app.get_export_enabled()
            || app.get_busy()
            || app.get_folder_picker_open()
        {
            return;
        }
        let ids = app
            .get_export_selected_index()
            .checked_sub(1)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| app.get_export_originals().row_data(i))
            .and_then(|r| {
                Uuid::parse_str(r.recording_key.as_str())
                    .ok()
                    .zip(Uuid::parse_str(r.participant_key.as_str()).ok())
            });
        let Some((recording_id, participant_id)) = ids else {
            app.set_error("Einen Originalbestand für die Wiederherstellung auswählen.".into());
            return;
        };
        if submit(
            &weak,
            &tx,
            Command::RepairOriginals {
                recording_id,
                participant_id,
            },
            true,
        ) {
            app.set_repair_detail("".into());
            app.set_repair_error("".into());
            app.set_repair_status("Wiederherstellung wird gestartet …".into());
        }
    });
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_cancel_original_repair(move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        if owner.closing() || !app.get_repair_running() || app.get_repair_cancelling() {
            return;
        }
        if submit(&weak, &tx, Command::CancelExport, false) {
            app.set_repair_cancelling(true);
        }
    });
    let (weak, owner) = (app.as_weak(), picker.clone());
    app.on_browse_export(move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        if owner.closing()
            || !app.get_export_enabled()
            || app.get_busy()
            || app.get_folder_picker_open()
        {
            return;
        }
        app.set_folder_picker_open(true);
        app.set_error("".into());
        let selected = owner.select(
            app.window(),
            &app.get_export_destination(),
            "Zielordner für Übernahme, Export oder Web-Abgleich auswählen",
        );
        app.set_folder_picker_open(false);
        if owner.closing() {
            return;
        }
        match selected {
            Ok(Some(path)) => app.set_export_destination(path.to_string_lossy().as_ref().into()),
            Ok(None) => {}
            Err(error) => app.set_error(error.into()),
        }
    });
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_export_audio(move || {
        start(&weak, &tx, &owner, ExportKind::Audio);
    });
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_export_video(move || {
        start(&weak, &tx, &owner, ExportKind::Video);
    });
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_export_recording(move || {
        start(&weak, &tx, &owner, ExportKind::Recording);
    });
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_export_session(move || {
        start(&weak, &tx, &owner, ExportKind::Session);
    });
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_export_web_archive(move || {
        start(&weak, &tx, &owner, ExportKind::WebArchive);
    });
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_import_originals(move || {
        start(&weak, &tx, &owner, ExportKind::OriginalsImport);
    });
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_import_partial_originals(move || {
        start(&weak, &tx, &owner, ExportKind::PartialOriginalsImport);
    });
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_check_web_originals(move || start_web_original_check(&weak, &tx, &owner));
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_cancel_web_original_check(move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        if owner.closing() || !app.get_web_original_running() || app.get_web_original_cancelling() {
            return;
        }
        if submit(&weak, &tx, Command::CancelExport, false) {
            app.set_web_original_cancelling(true);
        }
    });
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_cancel_export(move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        if owner.closing() || !app.get_export_running() || app.get_export_cancelling() {
            return;
        }
        if submit(&weak, &tx, Command::CancelExport, false) {
            app.set_export_cancelling(true);
        }
    });
    let weak = app.as_weak();
    app.on_refresh_archive(move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        if picker.closing()
            || app.get_source_choice_locked()
            || app.get_busy()
            || app.get_folder_picker_open()
            || !app.get_archive_available()
        {
            return;
        }
        submit(&weak, &sender, Command::RefreshArchive, true);
    });
}

fn start_web_original_check(
    weak: &slint::Weak<StudioWindow>,
    tx: &mpsc::Sender<Command>,
    owner: &FolderPicker,
) {
    let Some(app) = weak.upgrade() else {
        return;
    };
    if owner.closing()
        || !app.get_export_enabled()
        || app.get_busy()
        || app.get_folder_picker_open()
    {
        return;
    }
    let row = app
        .get_export_selected_index()
        .checked_sub(1)
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|i| app.get_export_originals().row_data(i));
    let Some(row) = row else {
        app.set_error("Einen Originalbestand für den Web-Abgleich auswählen.".into());
        return;
    };
    let Some((recording_id, participant_id)) = Uuid::parse_str(row.recording_key.as_str())
        .ok()
        .zip(Uuid::parse_str(row.participant_key.as_str()).ok())
    else {
        return;
    };
    let Some((room, take)) = row.web_path.split_once('/') else {
        app.set_error(
            "Für den Originalabgleich einen Bestand mit gültigem angezeigten Web-Pfad auswählen."
                .into(),
        );
        return;
    };
    let destination = PathBuf::from(app.get_export_destination().as_str());
    if !export_destination_allowed(&app) {
        return;
    }
    if !destination.is_absolute() {
        app.set_error("Einen vorhandenen absoluten Zielordner für den Web-Abgleich wählen.".into());
        return;
    }
    if submit(
        weak,
        tx,
        Command::CheckWebArchiveOriginals {
            recording_id,
            participant_id,
            destination,
            path: [room.into(), take.into()],
        },
        true,
    ) {
        app.set_web_original_detail("".into());
        app.set_web_original_error("".into());
        app.set_web_original_status("Originalabgleich wird gestartet …".into());
    }
}

fn start(
    weak: &slint::Weak<StudioWindow>,
    tx: &mpsc::Sender<Command>,
    owner: &FolderPicker,
    kind: ExportKind,
) {
    let Some(app) = weak.upgrade() else {
        return;
    };
    if owner.closing()
        || !app.get_export_enabled()
        || app.get_busy()
        || app.get_folder_picker_open()
    {
        return;
    }
    let ids = if kind == ExportKind::Session {
        app.get_export_session_selected_index()
            .checked_sub(1)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| app.get_export_sessions().row_data(i))
            .and_then(|row| Uuid::parse_str(row.recording_key.as_str()).ok())
            .map(|recording| (recording, None))
    } else {
        app.get_export_selected_index()
            .checked_sub(1)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| app.get_export_originals().row_data(i))
            .and_then(|row| {
                Uuid::parse_str(row.recording_key.as_str())
                    .ok()
                    .zip(Uuid::parse_str(row.participant_key.as_str()).ok())
            })
            .map(|(recording, participant)| (recording, Some(participant)))
    };
    let Some((recording_id, participant_id)) = ids else {
        app.set_error(
            if kind == ExportKind::Session {
                "Eine Sitzung für den Export auswählen."
            } else {
                "Einen Aufnahmebestand auswählen."
            }
            .into(),
        );
        return;
    };
    let destination = PathBuf::from(app.get_export_destination().as_str());
    if !export_destination_allowed(&app) {
        return;
    }
    if kind == ExportKind::WebArchive
        && app
            .get_export_selected_index()
            .checked_sub(1)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| app.get_export_originals().row_data(i))
            .is_none_or(|r| r.web_path.is_empty())
    {
        app.set_error("Für das Webarchiv einen Bestand mit gültigem Aufnahmedatum wählen und die Liste gegebenenfalls aktualisieren.".into());
        return;
    }
    if !destination.is_absolute() {
        app.set_error(
            "Einen vorhandenen absoluten Zielordner außerhalb der Originalablage wählen.".into(),
        );
        return;
    }
    submit(
        weak,
        tx,
        match participant_id {
            Some(participant_id) => Command::Export {
                kind,
                recording_id,
                participant_id,
                destination,
            },
            None => Command::ExportSession {
                recording_id,
                destination,
            },
        },
        true,
    );
}

pub(crate) fn render(app: &StudioWindow, state: &Snapshot) {
    // Row indices are presentation only. Preserve the exact selected IDs across
    // reordering, and clear selection when that identity or archive disappears.
    // ComboBox row zero is the fixed placeholder, never a recording identity.
    let previous = app
        .get_export_selected_index()
        .checked_sub(1)
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|i| app.get_export_originals().row_data(i));
    let previous_session = app
        .get_export_session_selected_index()
        .checked_sub(1)
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|i| app.get_export_sessions().row_data(i));
    let sessions: Vec<_> = state
        .archive
        .sessions
        .iter()
        .filter_map(|entry| {
            let roster = entry.manifest.as_ref()?;
            Some(SessionRow {
                recording_key: entry.recording_id.to_string().into(),
                label: format!(
                    "{} · {} · {} erwartet · {}",
                    roster.room_name.as_deref().unwrap_or("Sitzung"),
                    roster.started_at,
                    roster.participants.len(),
                    entry.recording_id
                )
                .into(),
                markers: session_markers(&state.archive.entries, entry.recording_id).into(),
            })
        })
        .collect();
    let session_selected = previous_session
        .filter(|_| app.get_archive_directory().as_str() == state.archive.directory)
        .and_then(|old| {
            sessions
                .iter()
                .position(|row| row.recording_key == old.recording_key)
        })
        .and_then(|i| i32::try_from(i + 1).ok())
        .unwrap_or(0);
    let rows: Vec<_> = state
        .archive
        .entries
        .iter()
        .filter_map(|e| {
            let r = e.recording.as_ref()?;
            Some(OriginalRow {
                recording_key: e.recording_id.to_string().into(),
                participant_key: e.participant_id.to_string().into(),
                web_path: localtake_native_core::originals::web_archive_path(r)
                    .map(|p| p.join("/"))
                    .unwrap_or_default()
                    .into(),
                label: format!(
                    "{} · {} · {}/{}",
                    r.participant_name,
                    r.created_at,
                    &e.recording_id.to_string()[..8],
                    &e.participant_id.to_string()[..8]
                )
                .into(),
            })
        })
        .collect();
    let selected = previous
        .filter(|_| app.get_archive_directory().as_str() == state.archive.directory)
        .and_then(|old| {
            rows.iter().position(|r| {
                r.recording_key == old.recording_key && r.participant_key == old.participant_key
            })
        })
        .and_then(|i| i32::try_from(i + 1).ok())
        .unwrap_or(0);
    app.set_export_enabled(
        state.archive.available
            && (!rows.is_empty() || !sessions.is_empty())
            && !state.session_open
            && !state.connected
            && !state.busy
            && !state.export.running
            && !state.web_archive_check.running
            && !state.web_original_check.running
            && !state.original_repair.running,
    );
    let labels: Vec<_> = std::iter::once("Bestand auswählen …".into())
        .chain(rows.iter().map(|r| r.label.clone()))
        .collect();
    // Avoid resetting the ComboBox/model on unrelated room or export updates.
    if app.get_export_originals().iter().collect::<Vec<_>>() != rows {
        app.set_export_originals(ModelRc::new(VecModel::from(rows)));
        app.set_export_labels(ModelRc::new(VecModel::from(labels)));
    }
    app.set_export_selected_index(selected);
    let repair = &state.original_repair;
    app.set_repair_running(repair.running);
    app.set_repair_cancelling(repair.cancelling);
    app.set_repair_status(repair.status.as_str().into());
    app.set_repair_detail(repair.detail.as_str().into());
    app.set_repair_error(repair.error.as_str().into());
    if app.get_export_sessions().iter().collect::<Vec<_>>() != sessions {
        let labels: Vec<_> = std::iter::once("Sitzung auswählen …".into())
            .chain(sessions.iter().map(|r| r.label.clone()))
            .collect();
        app.set_export_sessions(ModelRc::new(VecModel::from(sessions)));
        app.set_export_session_labels(ModelRc::new(VecModel::from(labels)));
    }
    app.set_export_session_selected_index(session_selected);
    let e = &state.export;
    app.set_export_running(e.running);
    app.set_export_cancelling(e.cancelling);
    app.set_export_status(e.status.as_str().into());
    app.set_export_detail(e.detail.as_str().into());
    app.set_export_error(e.error.as_str().into());
    app.set_export_output_directory(e.output_directory.as_str().into());
    let original = &state.web_original_check;
    app.set_web_original_running(original.running);
    app.set_web_original_cancelling(original.cancelling);
    app.set_web_original_status(original.status.as_str().into());
    app.set_web_original_error(original.error.as_str().into());
    app.set_web_original_detail(original.result.as_ref().map(|r|format!(
        "Letzter abgeglichener Ordner: {}\n{}/metadata/{}\nAufnahme {} · Teilnehmer {}\n{} Originaldateien / {} Bytes: {} Medien, {} Metadaten. {} unbestätigte Reste nicht übernommen.\nQuellvollständigkeit: {}\nWeb-Inventarfingerprint: {}\nNativer Quellfingerprint: {}\nKatalog-SHA256: {}\nKeine bestätigte Abdeckung der Web-Medien, Zustellung oder Originalfreigabe. Keine Originalübernahme oder Löschung.",
        original.directory,r.archive.path.join("/"),r.archive.catalog_file,r.archive.recording_id,r.archive.participant_id,
        r.original_files,r.original_bytes,r.original_media_files,r.original_metadata_files,r.source_uncommitted_files,
        if r.source_complete{"vollständig bestätigt"}else{"Teilbestand"},r.archive.declared_inventory_fingerprint,r.source_fingerprint,r.archive.catalog_sha256
    )).unwrap_or_default().into());
}

/// All markers of one session from its participant recordings: each
/// recording participant stores the same markers, so deduplicate by id.
fn session_markers(
    entries: &[localtake_native_core::originals::OriginalEntry],
    recording: uuid::Uuid,
) -> String {
    let mut seen = std::collections::HashSet::new();
    let markers: Vec<_> = entries
        .iter()
        .filter(|e| e.recording_id == recording)
        .flat_map(|e| e.markers.iter())
        .filter(|m| seen.insert(m.id))
        .cloned()
        .collect();
    super::markers_ui::summary(&markers)
}
