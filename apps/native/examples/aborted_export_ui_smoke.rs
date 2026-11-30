//! Actual Slint recording-export callbacks for a bounded private copy of a
//! captured synthetic interrupted archive. No device, room, network or picker.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;

use localtake_native_core::{Command, ExportKind, Snapshot, Store, originals::*};
use slint::{ComponentHandle, Model};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    io::Write,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
struct FileState {
    bytes: Vec<u8>,
    modified: SystemTime,
    readonly: bool,
}
fn inventory(root: &Path) -> BTreeMap<PathBuf, FileState> {
    fn walk(
        root: &Path,
        dir: &Path,
        out: &mut BTreeMap<PathBuf, FileState>,
        nodes: &mut usize,
        total: &mut u64,
    ) {
        *nodes += 1;
        assert!(*nodes <= 160, "bounded synthetic tree");
        let meta = std::fs::symlink_metadata(dir).unwrap();
        assert!(meta.is_dir() && !meta.file_type().is_symlink());
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            assert!(!meta.file_type().is_symlink());
            if meta.is_dir() {
                walk(root, &path, out, nodes, total);
            } else {
                *nodes += 1;
                assert!(*nodes <= 160 && meta.is_file() && meta.len() <= 262144 && out.len() < 100);
                *total += meta.len();
                assert!(*total <= 2097152);
                // Windows denies reads across the actor's byte-range lock.
                // Length zero proves the entire payload of its empty lockfile;
                // metadata is still compared, and Node reads it after join.
                let bytes = if meta.len() == 0 {
                    Vec::new()
                } else {
                    std::fs::read(&path).unwrap()
                };
                assert_eq!(bytes.len() as u64, meta.len());
                out.insert(
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    FileState {
                        bytes,
                        modified: meta.modified().unwrap(),
                        readonly: meta.permissions().readonly(),
                    },
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out, &mut 0, &mut 0);
    out
}
struct Session {
    sender: tokio::sync::mpsc::Sender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Session {
    fn close(&mut self) {
        if let Some(thread) = self.thread.take() {
            self.sender
                .blocking_send(Command::Shutdown)
                .expect("shutdown admitted");
            thread.join().expect("actual offline controller join");
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}
fn catalog(entries: &[OriginalEntry], recording: Uuid, participant: Uuid, sibling: Uuid) {
    assert_eq!(entries.len(), 2);
    let old = entries
        .iter()
        .find(|e| e.recording_id == recording && e.participant_id == participant)
        .unwrap();
    assert_eq!(old.completion, CompletionMetadata::Missing);
    assert!(old.issue.is_none() && old.recording.is_some());
    let saved = entries
        .iter()
        .find(|e| e.recording_id == sibling && e.participant_id == participant)
        .unwrap();
    assert_eq!(saved.completion, CompletionMetadata::SourcesSaved);
    assert!(saved.issue.is_none() && saved.recording.is_some());
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    // Assertions in a native event callback may otherwise leave a failed GUI
    // alive until the outer watchdog. This fixture never reports a panic as a
    // successful join; its parent retains the attempt and process exit status.
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        original_hook(info);
        std::process::exit(101);
    }));
    // Preparation validates hashes and copies only the pinned synthetic files.
    let config_path = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("provide private proof config")?,
    );
    assert!(std::fs::metadata(&config_path)?.len() <= 16384);
    let config: serde_json::Value = serde_json::from_slice(&std::fs::read(config_path)?)?;
    assert_eq!(config["syntheticOnly"], true);
    let root = PathBuf::from(config["root"].as_str().ok_or("root")?).canonicalize()?;
    assert_eq!(
        root.parent(),
        Some(
            std::env::current_dir()?
                .join("work")
                .canonicalize()?
                .as_path()
        )
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("aborted-export-ui-")
    );
    let recording = Uuid::parse_str(config["recordingId"].as_str().ok_or("recording")?)?;
    let participant = Uuid::parse_str(config["participantId"].as_str().ok_or("participant")?)?;
    let sibling = Uuid::parse_str(config["siblingRecordingId"].as_str().ok_or("sibling")?)?;
    let expected_marker =
        std::fs::read(config["expectedManifestPath"].as_str().ok_or("manifest")?)?;
    let expected: RecordingExportManifest = serde_json::from_slice(&expected_marker)?;
    assert_eq!(expected.report.recording.recording_id, recording);
    assert_eq!(expected.report.recording.participant_id, participant);
    assert_eq!(expected.report.segments.len(), 1);
    assert_eq!(expected.report.uncommitted.len(), 1);
    assert!(!expected.source_complete && !expected.report.complete && expected.metadata_verified);
    let originals = root.join("source");
    let target = root.join("destination");
    let restored = config["restoredDestination"].as_bool().unwrap_or(false);
    let pending_manifest = config["pendingManifest"].as_bool().unwrap_or(false);
    assert!(!pending_manifest || restored);
    let retained_orphan = if restored {
        let name = config["retainedOrphan"]["file"]
            .as_str()
            .ok_or("orphan name")?;
        let suffix = name
            .strip_prefix(".pending-media-export-")
            .ok_or("orphan prefix")?;
        assert!(suffix.len() == 6 && suffix.bytes().all(|c| c.is_ascii_alphanumeric()));
        assert_eq!(config["retainedOrphan"]["bytes"], 4498);
        assert_eq!(expected_marker.len(), 4498);
        Some(name.to_owned())
    } else {
        None
    };
    // Exact files only: normal package plus this one explicitly captured orphan.
    // The parent checks every pinned hash and the two distinct Windows file IDs.
    let mut expected_files = BTreeSet::from([
        PathBuf::from("export.lock"),
        PathBuf::from("recording-export.json"),
    ]);
    assert_eq!(expected.media.len(), 1);
    assert_eq!(expected.metadata.len(), 5);
    assert!(expected.audio_timeline.is_none());
    for media in &expected.media {
        expected_files.insert(PathBuf::from(&media.file));
    }
    for metadata in &expected.metadata {
        expected_files.insert(PathBuf::from(&metadata.output.file));
    }
    let timeline_path = PathBuf::from(
        &expected
            .video_timeline
            .as_ref()
            .ok_or("video timeline")?
            .file,
    );
    expected_files.insert(
        timeline_path
            .parent()
            .ok_or("video parent")?
            .join("export.lock"),
    );
    expected_files.insert(timeline_path);
    assert_eq!(expected_files.len(), 10);
    if let Some(name) = &retained_orphan {
        assert!(expected_files.insert(PathBuf::from(name)));
    }
    let target_before = if restored {
        let directory = target.join(format!("recording-{}", expected.fingerprint));
        let package = inventory(&directory);
        let mut initial_files = expected_files.clone();
        if pending_manifest {
            assert!(initial_files.remove(&PathBuf::from("recording-export.json")));
            assert!(!directory.join("recording-export.json").exists());
        }
        assert_eq!(
            package.keys().cloned().collect::<BTreeSet<_>>(),
            initial_files
        );
        if !pending_manifest {
            assert_eq!(
                package[&PathBuf::from("recording-export.json")].bytes,
                expected_marker
            );
        }
        assert_eq!(
            package[&PathBuf::from(retained_orphan.as_ref().unwrap())].bytes,
            expected_marker
        );
        let full = inventory(&target);
        assert_eq!(full.len(), if pending_manifest { 10 } else { 11 });
        assert_eq!(
            full.values().map(|f| f.bytes.len()).sum::<usize>(),
            if pending_manifest { 208874 } else { 213372 }
        );
        assert_eq!(
            full.keys().cloned().collect::<BTreeSet<_>>(),
            initial_files
                .iter()
                .map(|p| PathBuf::from(format!("recording-{}", expected.fingerprint)).join(p))
                .collect()
        );
        Some(full)
    } else {
        assert!(target.is_dir() && std::fs::read_dir(&target)?.next().is_none());
        None
    };
    let before = inventory(&originals);
    assert_eq!(before.len(), 25);
    assert_eq!(
        before.values().map(|f| f.bytes.len()).sum::<usize>(),
        782696
    );
    let archive = Archive::open(&originals)?;
    catalog(&archive.catalog()?, recording, participant, sibling);
    let report = archive.scan(recording, participant)?;
    assert_eq!(
        serde_json::to_value(report)?,
        serde_json::to_value(&expected.report)?
    );
    drop(archive);
    assert!(
        inventory(&originals) == before,
        "pre-controller source inventory unchanged"
    );

    let store = Arc::new(Store::open(root.join("profile"), root.join("locks"))?);
    assert!(matches!(
        Store::open(root.join("profile"), root.join("locks")),
        Err(localtake_native_core::Error::ProfileInUse)
    ));
    let (sender, commands) = tokio::sync::mpsc::channel(16);
    let (state, mut latest) = tokio::sync::watch::channel(Snapshot::default());
    let thread = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(localtake_native_core::run(store, commands, state));
    });
    let mut session = Session {
        sender: sender.clone(),
        thread: Some(thread),
    };
    let app = frontend::StudioWindow::new()?;
    let picker = frontend::bind(&app, sender);
    app.invoke_choose_archive(originals.to_string_lossy().as_ref().into());
    let weak = app.as_weak();
    let timer = slint::Timer::default();
    let started = Instant::now();
    let completed = Rc::new(RefCell::new(None));
    let result = completed.clone();
    let source = originals.clone();
    let proof_root = root.clone();
    let mut phase = 0;
    let mut first: Option<(PathBuf, BTreeMap<PathBuf, FileState>)> = None;
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(40), move || {
        assert!(started.elapsed() < Duration::from_secs(45), "interrupted export UI deadline, phase {phase}");
        let app = weak.upgrade().expect("proof window retained");
        if phase == 20 {
            let ack_path = proof_root.join("continue-ui-export.json");
            if !ack_path.exists() { return; }
            let metadata = std::fs::symlink_metadata(&ack_path).unwrap();
            assert!(metadata.is_file() && !metadata.file_type().is_symlink() && metadata.len() <= 4096);
            let ack: serde_json::Value = serde_json::from_slice(&std::fs::read(ack_path).unwrap()).unwrap();
            assert_eq!(ack["phase"], "first-ui-export-checked");
            assert_eq!(ack["recordingId"], recording.to_string());
            assert_eq!(ack["participantId"], participant.to_string());
            assert_eq!(ack["fingerprint"], expected.fingerprint);
            app.invoke_export_recording();
            phase = 2;
            return;
        }
        if phase == 10 {
            assert_eq!(app.get_export_selected_index(), 0, "placeholder survives UI events");
            let index = app.get_export_originals().iter().position(|row| {
                row.recording_key == recording.to_string() && row.participant_key == participant.to_string()
            }).expect("exact selected identity in real UI model");
            app.set_export_selected_index(index as i32 + 1);
            app.set_export_destination(target.to_string_lossy().as_ref().into());
            app.invoke_export_recording();
            phase = 1;
            return;
        }
        if !latest.has_changed().unwrap_or(false) { return; }
        let state = latest.borrow_and_update().clone();
        frontend::render(&app, state.clone());
        assert!(!state.session_open && !state.connected);
        assert!(state.error.is_empty() && state.archive.error.is_empty());
        if state.archive.available {
            catalog(&state.archive.entries, recording, participant, sibling);
            assert!(matches!(Archive::open(&source), Err(OriginalError::Busy)), "actor retains archive lease");
        }
        let export = &state.export;
        match phase {
            0 if state.archive.available && !state.busy => {
                assert!(app.get_export_enabled());
                assert_eq!(app.get_export_originals().row_count(), 2);
                assert_eq!(app.get_export_selected_index(), 0);
                phase = 10;
            }
            1 | 2 if !export.running && !export.output_directory.is_empty() => {
                assert_eq!(export.kind, ExportKind::Recording);
                assert_eq!(export.recording_id, Some(recording));
                assert_eq!(export.participant_id, Some(participant));
                assert!(export.error.is_empty() && !app.get_busy() && !app.get_export_running());
                let selected = app.get_export_originals().row_data((app.get_export_selected_index() - 1) as usize).unwrap();
                assert_eq!(selected.recording_key, recording.to_string());
                assert_eq!(selected.participant_key, participant.to_string());
                assert_eq!(app.get_export_status().as_str(), export.status);
                assert!(export.status.contains("Aufnahmeexport bestätigt: 1 Mediendatei(en)"));
                assert_eq!(app.get_export_detail().as_str(), export.detail);
                let issues = expected.report.issues.len() + expected.report.warnings.len() + expected.report.uncommitted.len();
                for text in ["Ein Teilnehmerbestand", "Sitzungszugehörigkeit nicht bestätigt", "als Teilbestand ausgewiesen", "5 bekannte Originalmetadatendatei(en)", "davon 0 ungültig", "Unfertige Medien und beliebige Zusatzdateien sind nicht enthalten", "Keine Originalfreigabe", "Originale bleiben erhalten", &format!("{issues} Hinweise oder ungesicherte Reste")] {
                    assert!(export.detail.contains(text), "missing {text}: {}", export.detail);
                }
                let directory = PathBuf::from(&export.output_directory);
                assert_eq!(directory.parent(), Some(target.as_path()));
                assert_eq!(directory.file_name().unwrap(), format!("recording-{}", expected.fingerprint).as_str());
                let marker = std::fs::read(directory.join("recording-export.json")).unwrap();
                assert_eq!(marker, expected_marker, "same manifest as independent prior CLI case");
                let manifest: RecordingExportManifest = serde_json::from_slice(&marker).unwrap();
                assert!(!manifest.source_complete && !manifest.uncommitted_copied && !manifest.retirement_allowed && !manifest.session_membership_verified);
                assert!(manifest.metadata_verified && manifest.media.len() == 1 && manifest.metadata.len() == 5 && manifest.audio_timeline.is_none());
                for m in &manifest.metadata {
                    assert!(m.valid && m.issue.is_none());
                    assert_eq!(std::fs::read(directory.join(&m.output.file)).unwrap(), before[&PathBuf::from(format!("local/{recording}/{participant}/{}", m.path))].bytes);
                }
                let timeline: VideoTimeline = serde_json::from_slice(&std::fs::read(directory.join(&manifest.video_timeline.as_ref().unwrap().file)).unwrap()).unwrap();
                assert_eq!(timeline.uncommitted, expected.report.uncommitted);
                assert!(!timeline.source_complete && !timeline.coverage_verified);
                assert_eq!(timeline.outputs.len(), 1);
                assert_eq!(timeline.outputs[0].frame_count, 20);
                assert_eq!(timeline.outputs[0].duration_us, 2000000);
                assert!(inventory(&source) == before, "entire archive unchanged, including sibling and pending tail");
                let package = inventory(&directory);
                assert_eq!(package.keys().cloned().collect::<BTreeSet<_>>(), expected_files);
                assert_eq!(package.len(), if restored { 11 } else { 10 });
                assert_eq!(package.values().map(|f| f.bytes.len()).sum::<usize>(), if restored { 213372 } else { 208874 });
                if let Some(initial) = &target_before {
                    let current = inventory(&target);
                    for (path, file) in initial {
                        assert!(current.get(path) == Some(file), "every initial restored file retains bytes, readonly flag and mtime after each callback");
                    }
                    assert_eq!(current.len(), initial.len() + usize::from(pending_manifest));
                    assert_eq!(package[&PathBuf::from(retained_orphan.as_ref().unwrap())].bytes, expected_marker);
                }
                if phase == 1 {
                    first = Some((directory.clone(), package));
                    if pending_manifest {
                        let first_result = serde_json::json!({
                            "phase": "first-ui-export", "recordingId": recording, "participantId": participant,
                            "directory": directory, "fingerprint": manifest.fingerprint,
                            "finalManifestAbsentInitially": true, "initialDestinationFilesPreserved": true,
                            "destinationFiles": 11, "destinationBytes": 213372,
                            "partialAndUnsecuredRemainderRendered": true, "exportResultPublishedAfterOwnedFileJoin": true
                        });
                        let mut file = std::fs::OpenOptions::new().create_new(true).write(true).open(proof_root.join("first-ui-export.json")).unwrap();
                        serde_json::to_writer_pretty(&mut file, &first_result).unwrap();
                        file.sync_all().unwrap();
                        drop(file);
                        println!("First recording export awaiting independent file identity check.");
                        std::io::stdout().flush().unwrap();
                        phase = 20;
                    } else {
                        app.invoke_export_recording();
                        phase = 2;
                    }
                } else {
                    assert!(first.take().unwrap() == (directory.clone(), package), "repeat preserves every package byte and mtime");
                    *result.borrow_mut() = Some(serde_json::json!({
                        "uiCallbacks": 2, "exactSelectionPreserved": true, "placeholderSurvivedUiEvents": true,
                        "recordingId": recording, "participantId": participant, "siblingRecordingId": sibling,
                        "sourceCompletion": "Missing", "siblingCompletion": "SourcesSaved", "sourceFiles": 25, "sourceBytes": 782696,
                        "sourceBytesReadonlyAndMtimesUnchanged": true, "pendingAndUncommittedTailRetained": true,
                        "directory": directory, "fingerprint": manifest.fingerprint, "uiStatus": export.status, "uiDetail": export.detail,
                        "partialAndUnsecuredRemainderRendered": true, "mediaFiles": 1, "metadataFiles": 5, "videoFrames": 20,
                        "wholePackageBytesAndMtimesIdenticalOnRepeat": true, "manifestBytesEqualPriorCli": true,
                        "restoredDestination": restored, "retainedOrphan": retained_orphan,
                        "restoredDestinationUnchangedAfterEachCallback": target_before.is_some() && !pending_manifest,
                        "initialDestinationFilesPreservedAfterEachCallback": target_before.is_some(),
                        "pendingManifest": pending_manifest, "finalManifestAbsentInitially": pending_manifest,
                        "parentObservedFirstExportBeforeRepeat": pending_manifest,
                        "exactPackageFileAllowlistChecked": true,
                        "destinationFiles": if restored { 11 } else { 10 },
                        "destinationBytes": if restored { 213372 } else { 208874 },
                        "profileAndArchiveLeasesRetainedWhileActorAlive": true,
                        "exportResultsPublishedAfterOwnedFileJoin": true,
                        "physicalDevicesOpened": false, "roomOpened": false, "networkOpened": false, "actualPickerOpened": false
                    }));
                    phase = 3;
                    slint::quit_event_loop().unwrap();
                }
            }
            _ => {}
        }
    });
    app.run()?;
    timer.stop();
    picker.shutdown();
    session.close();
    let mut proof = completed
        .borrow_mut()
        .take()
        .ok_or("UI closed before two confirmed results")?;
    // Success is published only after actual actor join and lease reacquisition.
    let archive = Archive::open(&originals)?;
    catalog(&archive.catalog()?, recording, participant, sibling);
    drop(archive);
    drop(Store::open(root.join("profile"), root.join("locks"))?);
    proof["actualActorJoinCompleted"] = true.into();
    proof["archiveAndProfileLeasesReacquiredAfterJoin"] = true.into();
    let file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(root.join("result.json"))?;
    serde_json::to_writer_pretty(file, &proof)?;
    println!("{proof}");
    println!("Interrupted recording export worker joined; archive/profile leases released.");
    Ok(())
}
