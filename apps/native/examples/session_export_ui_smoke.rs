//! Actual compiled Slint -> actor -> existing file owner. Private synthetic
//! archives only; no device, network, pointer automation or OS media endpoint.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
use localtake_native_core::{Command, ExportKind, RoomState, Snapshot, Store, originals::*};
use slint::{ComponentHandle, Model};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};
use uuid::Uuid;

fn copy_fixture(source: &Path, target: &Path) {
    std::fs::create_dir(target).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        assert!(!kind.is_symlink());
        if kind.is_dir() {
            copy_fixture(&entry.path(), &target.join(entry.file_name()));
        } else if kind.is_file() && entry.path().extension().is_none_or(|s| s != "lock") {
            std::fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
        }
    }
}
type Files = Vec<(PathBuf, Vec<u8>, SystemTime)>;
fn files(root: &Path) -> Files {
    let mut out = vec![];
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else if path.extension().is_none_or(|s| s != "lock") {
            out.push((
                path.clone(),
                std::fs::read(&path).unwrap(),
                std::fs::metadata(path).unwrap().modified().unwrap(),
            ));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}
fn select(app: &frontend::StudioWindow, id: Uuid) {
    let index = app
        .get_export_sessions()
        .iter()
        .position(|row| row.recording_key == id.to_string())
        .unwrap();
    app.set_export_session_selected_index(index as i32 + 1);
}
struct Session {
    sender: tokio::sync::mpsc::Sender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.sender.blocking_send(Command::Shutdown);
        if let Some(thread) = self.thread.take() {
            thread.join().expect("actual session/export join");
        }
    }
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let parent = PathBuf::from(args.next().ok_or("provide proof parent")?);
    let fixture = PathBuf::from(args.next().ok_or("provide synthetic session archive")?);
    let root = tempfile::Builder::new()
        .prefix("session-export-ui-")
        .tempdir_in(parent)?
        .keep();
    let originals = root.join("originals");
    copy_fixture(&fixture, &originals);
    let target = root.join("export");
    let conflicts = root.join("conflict");
    std::fs::create_dir(&target)?;
    std::fs::create_dir(&conflicts)?;
    let archive = Archive::open(&originals)?;
    let first = archive
        .sessions()?
        .into_iter()
        .find_map(|e| e.manifest)
        .ok_or("roster missing")?;
    assert_eq!(first.participants.len(), 4);
    let second_id = Uuid::new_v4();
    let second_host = Uuid::new_v4();
    let second_guest = Uuid::new_v4();
    let peers = [second_host, second_guest].map(|id| serde_json::json!({"id":id,"name":"Gleicher Gastname","role":if id==second_host {"host"} else {"guest"},"connected":true,"ready":false,"archiveReady":false}));
    let second: RoomState = serde_json::from_value(serde_json::json!({
        "roomId": Uuid::new_v4(), "name": first.room_name, "archiveDestinationId":second_host,
        "peers":peers,
        "take":{"id":second_id,"createdAt":"2026-11-04T00:00:00.000Z","commandId":Uuid::new_v4(),"phase":"preparing","participants":[second_host,second_guest],"ready":[]}
    }))?;
    archive.remember_session(&second, second_host, |_| {})?;
    drop(archive);
    let before = files(&originals);
    let store = Arc::new(Store::open(root.join("profile"), root.join("locks"))?);
    let (sender, commands) = tokio::sync::mpsc::channel(16);
    let (state, mut latest) = tokio::sync::watch::channel(Snapshot::default());
    let thread = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(localtake_native_core::run(store, commands, state))
    });
    let owner = Session {
        sender: sender.clone(),
        thread: Some(thread),
    };
    let app = frontend::StudioWindow::new()?;
    let picker = frontend::bind(&app, sender);
    app.invoke_choose_archive(originals.to_string_lossy().as_ref().into());
    let weak = app.as_weak();
    let timer = slint::Timer::default();
    let start = Instant::now();
    let output = root.clone();
    let mut phase = 0;
    let mut verified: Option<(PathBuf, Files)> = None;
    let mut conflict: Option<(PathBuf, Vec<u8>, PathBuf, Vec<u8>)> = None;
    let mut success = PathBuf::new();
    timer.start(slint::TimerMode::Repeated,Duration::from_millis(40),move || {
        assert!(start.elapsed() < Duration::from_secs(45),"session UI deadline, phase {phase}");
        if !latest.has_changed().unwrap() { return; }
        let snapshot = latest.borrow_and_update().clone();
        let Some(app) = weak.upgrade() else { return; };
        frontend::render(&app,snapshot.clone()); let export = &snapshot.export;
        match phase {
            0 if snapshot.archive.available && !snapshot.busy => {
                assert_eq!(app.get_export_session_selected_index(),0); assert_eq!(app.get_export_selected_index(),0);
                assert_eq!(app.get_export_sessions().row_count(),2);
                select(&app,first.recording_id); app.set_export_destination(target.to_string_lossy().as_ref().into());
                app.invoke_export_session(); assert!(app.get_busy()); phase = 1;
            }
            1..=3 if !export.running && !export.output_directory.is_empty() => {
                assert_eq!(export.kind,ExportKind::Session); assert_eq!(export.recording_id,Some(first.recording_id));
                assert!(export.participant_id.is_none() && export.error.is_empty() && !app.get_busy());
                assert!(app.get_export_status().contains("Sitzungsexport bestätigt: 4 Mediendatei(en)"));
                let detail = app.get_export_detail();
                for text in ["4 erwartet: 1 fehlend, 1 ohne Medien, 2 partiell, 0 vollständig", "Zusätzliche Teilnehmer, nicht exportiert: 1", "davon 3 ungültig", "Keine gemeinsame Schnitt-Timeline oder Originalfreigabe", "Originale bleiben erhalten"] {
                    assert!(detail.contains(text),"{detail}");
                }
                assert!(!detail.contains("Ein Teilnehmerbestand"));
                let directory = PathBuf::from(&export.output_directory);
                let m: SessionExportManifest = serde_json::from_slice(&std::fs::read(directory.join("session-export.json")).unwrap()).unwrap();
                assert_eq!(m.recording_id,first.recording_id); assert!(!m.source_complete && !m.retirement_allowed);
                assert_eq!(m.format_version,2);let e=m.clock_evidence.as_ref().unwrap();
                assert!(detail.contains(&format!("Clock-Schätzungen: {} zugeordnete / {} nicht zugeordnete Segmente, {} getrennte Zeitbasen.",e.mapped_segments,e.unmapped_segments,e.domains.len())));
                assert!(detail.contains("Messfrische und Eingangslatenz ungeprüft"));
                for p in &m.participants { assert!(detail.contains(&p.id.to_string())); }
                for id in &m.additional_participants { assert!(detail.contains(&id.to_string())); }
                assert_eq!(files(&originals),before);
                if phase == 1 {
                    success = directory.clone(); verified = Some((directory.clone(),files(&directory)));
                    app.invoke_export_session(); phase = 2;
                } else if phase == 2 {
                    assert_eq!(verified.take().unwrap(),(directory.clone(),files(&directory)));
                    app.set_export_destination(conflicts.to_string_lossy().as_ref().into()); app.invoke_export_session(); phase = 3;
                } else {
                    let path = directory.join("session.json"); let marker = directory.join("session-export.json");
                    let changed = b"changed private roster copy".to_vec();
                    let marker_bytes = std::fs::read(&marker).unwrap(); std::fs::write(&path,&changed).unwrap();
                    conflict = Some((path,changed,marker,marker_bytes)); app.invoke_export_session(); phase = 4;
                }
            }
            4 if !export.running && !export.error.is_empty() => {
                assert_eq!(export.kind,ExportKind::Session);
                assert!(app.get_export_status().contains("Sitzungsexport nicht bestätigt") && app.get_export_error().contains("Exportkonflikt"));
                assert!(app.get_export_output_directory().is_empty() && app.get_export_detail().is_empty());
                let (path,changed,marker,bytes) = conflict.take().unwrap();
                assert_eq!(std::fs::read(path).unwrap(),changed); assert_eq!(std::fs::read(marker).unwrap(),bytes);
                assert_eq!(files(&originals),before);
                select(&app,second_id); app.set_export_destination(target.to_string_lossy().as_ref().into());
                app.invoke_export_session(); phase = 5;
            }
            5 if !export.running && !export.output_directory.is_empty() => {
                assert_eq!(export.recording_id,Some(second_id)); assert!(export.participant_id.is_none() && export.error.is_empty());
                assert!(app.get_export_status().contains("Sitzungsexport bestätigt: 0 Mediendatei(en)"));
                let detail = app.get_export_detail(); assert!(detail.contains("2 erwartet: 2 fehlend") && detail.contains("Teilbestand"));
                assert!(detail.contains("Clock-Schätzungen: 0 zugeordnete / 0 nicht zugeordnete Segmente, 0 getrennte Zeitbasen."));
                let directory = PathBuf::from(&export.output_directory);
                let m: SessionExportManifest = serde_json::from_slice(&std::fs::read(directory.join("session-export.json")).unwrap()).unwrap();
                assert!(m.participants.iter().all(|p| p.status == SessionExportStatus::Missing && p.package.is_none()));
                assert_eq!(files(&originals),before);
                let proof = serde_json::json!({"passed":true,"directory":output,"sourceDirectory":originals,"exportDirectory":success,
                    "rosterOnlyDirectory":directory,"selectedRecording":first.recording_id,"rosterOnlyRecording":second_id,
                    "explicitSessionSelection":true,"sameSessionNamesDistinctIds":true,"noParticipantId":true,
                    "missingEmptyPartialAndAdditionalRendered":true,"fullIdsRendered":true,"invalidMetadataRendered":true,
                    "repeatPreservedBytesAndMtime":true,"rosterConflictRenderedAndPreserved":true,"previousSuccessCleared":true,
                    "rosterOnlyExportRendered":true,"sourcePreserved":true,"physicalDevicesOpened":false,"networkOpened":false});
                let mut proof=proof;proof["clockEvidenceRendered"]=true.into();
                std::fs::write(output.join("result.json"),serde_json::to_vec_pretty(&proof).unwrap()).unwrap();
                println!("{proof}"); phase = 6; slint::quit_event_loop().unwrap();
            }
            _ => {}
        }
    });
    app.run()?;
    timer.stop();
    picker.shutdown();
    drop(owner);
    assert!(Archive::open(root.join("originals")).is_ok());
    assert!(Store::open(root.join("profile"), root.join("locks")).is_ok());
    println!("Owned session export worker joined; archive/profile leases released.");
    Ok(())
}
