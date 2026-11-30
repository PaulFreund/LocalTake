use super::{Command, Snapshot, StudioWindow, WebArchiveRow, folder_picker::FolderPicker, submit};
use localtake_native_core::originals::WebCatalogKind;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::rc::Rc;
use tokio::sync::mpsc;
use uuid::Uuid;

pub(crate) fn bind(app: &StudioWindow, sender: mpsc::Sender<Command>, picker: Rc<FolderPicker>) {
    let (weak, tx, owner) = (app.as_weak(), sender.clone(), picker.clone());
    app.on_check_web_archive(move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        if owner.closing()
            || !app.get_web_check_enabled()
            || app.get_busy()
            || app.get_folder_picker_open()
        {
            return;
        }
        let row = app
            .get_web_check_selected_index()
            .checked_sub(1)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| app.get_web_check_rows().row_data(i));
        let Some(row) = row else {
            app.set_error("Einen Web-Archivbeleg für die Dateiprüfung auswählen.".into());
            return;
        };
        let Ok(recording_id) = Uuid::parse_str(row.recording_key.as_str()) else {
            return;
        };
        let Ok(participant_id) = Uuid::parse_str(row.participant_key.as_str()) else {
            return;
        };
        submit(
            &weak,
            &tx,
            Command::CheckWebArchive {
                path: [row.room_key.to_string(), row.take_key.to_string()],
                catalog_file: row.catalog_key.to_string(),
                recording_id,
                participant_id,
            },
            true,
        );
    });
    let weak = app.as_weak();
    app.on_cancel_web_check(move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        if picker.closing() || !app.get_web_check_running() || app.get_web_check_cancelling() {
            return;
        }
        if submit(&weak, &sender, Command::CancelExport, false) {
            app.set_web_check_cancelling(true);
        }
    });
}
pub(crate) fn render(app: &StudioWindow, state: &Snapshot) {
    let previous = app
        .get_web_check_selected_index()
        .checked_sub(1)
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|i| app.get_web_check_rows().row_data(i));
    let rows: Vec<_> = state
        .archive
        .web_archives
        .entries
        .iter()
        .filter(|e| e.kind == WebCatalogKind::Archive && e.issue.is_none())
        .filter_map(|e| {
            let r = e.recording.as_ref()?;
            Some(WebArchiveRow {
                recording_key: r.recording_id.to_string().into(),
                participant_key: e.participant_id.to_string().into(),
                room_key: e.path[0].as_str().into(),
                take_key: e.path[1].as_str().into(),
                catalog_key: e.catalog_file.as_str().into(),
                label: format!(
                    "{} · {} · {}/{}",
                    r.participant_name, r.created_at, r.recording_id, e.participant_id
                )
                .into(),
            })
        })
        .collect();
    let selected = previous
        .filter(|_| app.get_archive_directory().as_str() == state.archive.directory)
        .and_then(|old| {
            rows.iter().position(|row| {
                row.recording_key == old.recording_key
                    && row.participant_key == old.participant_key
                    && row.room_key == old.room_key
                    && row.take_key == old.take_key
                    && row.catalog_key == old.catalog_key
            })
        })
        .and_then(|i| i32::try_from(i + 1).ok())
        .unwrap_or(0);
    app.set_web_check_enabled(
        state.archive.available
            && !rows.is_empty()
            && !state.session_open
            && !state.connected
            && !state.busy
            && !state.export.running
            && !state.web_archive_check.running
            && !state.web_original_check.running
            && !state.original_repair.running,
    );
    if app.get_web_check_rows().iter().collect::<Vec<_>>() != rows {
        let labels = std::iter::once("Web-Archivbeleg auswählen …".into())
            .chain(rows.iter().map(|r| r.label.clone()))
            .collect::<Vec<_>>();
        app.set_web_check_rows(ModelRc::new(VecModel::from(rows)));
        app.set_web_check_labels(ModelRc::new(VecModel::from(labels)));
    }
    app.set_web_check_selected_index(selected);
    let check = &state.web_archive_check;
    app.set_web_check_running(check.running);
    app.set_web_check_cancelling(check.cancelling);
    app.set_web_check_status(check.status.as_str().into());
    app.set_web_check_error(check.error.as_str().into());
    app.set_web_check_detail(check.result.as_ref().map(|r|format!(
        "Letzte Prüfung: {} Mediendatei(en) / {} Bytes und {} kopierte Metadatendatei(en) / {} Bytes stimmen mit dem Beleg überein.\nAufnahme: {}\nTeilnehmer: {}\n{}/{}/metadata/{}\nInventarfingerprint: {}. Vollständigkeit laut Beleg: {}. Medienabdeckung, Originalquellen und Zustellung nicht bestätigt. Keine Originalfreigabe; Dateien bleiben erhalten.",r.media_files,r.media_bytes,r.metadata_files,r.metadata_bytes,r.recording_id,r.participant_id,r.path[0],r.path[1],r.catalog_file,if r.inventory_fingerprint_verified{"bestätigt"}else{"nicht bestätigt"},if r.declared_complete{"vollständig"}else{"Teilbestand"})).unwrap_or_default().into());
}
