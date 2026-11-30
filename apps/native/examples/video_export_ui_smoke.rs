//! Real Slint -> session -> owned video/recording export, with a private AVC
//! fixture made by native-originals-smoke. No capture, network or OS media sink.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
use localtake_native_core::{Command, ExportKind, Snapshot, Store, originals::*};
use slint::{ComponentHandle, Model};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};
use uuid::Uuid;

fn copy_fixture(source: &Path, target: &Path) {
    assert!(source.is_dir());
    std::fs::create_dir(target).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        assert!(!kind.is_symlink(), "private fixture contains a symlink");
        if kind.is_dir() {
            copy_fixture(&entry.path(), &target.join(entry.file_name()));
        } else if kind.is_file() && entry.path().extension().is_none_or(|s| s != "lock") {
            std::fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
        }
    }
}
fn snapshot(path: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    for entry in std::fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            snapshot(&path, out);
        } else if path.extension().is_none_or(|s| s != "lock") {
            out.push((path.clone(), std::fs::read(path).unwrap()));
        }
    }
}
fn audio_only(archive: &Archive, name: String) -> Recording {
    let track_id = Uuid::new_v4();
    let r = Recording {
        format_version: 1,
        recording_id: Uuid::new_v4(),
        participant_id: Uuid::new_v4(),
        participant_name: name,
        created_at: "2026-11-04T00:00:00.000Z".into(),
        app_version: "video-ui-probe".into(),
        track_ids: vec![track_id],
        room_id: None,
        session_name: None,
        session_started_at: None,
        purpose: Some("recording".into()),
    };
    let t = Track {
        format_version: 1,
        track_id,
        epoch_id: Uuid::new_v4(),
        label: "Synthetic UI F32".into(),
        kind: Kind::Audio,
        codec: Codec::PcmF32,
        width: None,
        height: None,
        frame_rate: None,
        bitrate: None,
        sample_rate: Some(48000),
        channels: Some(2),
        local_start_ms: 0.,
        clock: Clock {
            id: Uuid::new_v4(),
            epoch: "synthetic-ui".into(),
            local_ms: 0.,
            offset_ms: 0.,
            drift: 1.,
            uncertainty_ms: 0.1,
            samples: 8,
        },
        settings: BTreeMap::new(),
    };
    let mut writer = archive.audio(&r, &t, 0, 0).unwrap();
    writer.samples(&[0.625, -0.625].repeat(480)).unwrap();
    writer.finish(|_| {}).unwrap();
    r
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
fn select(app: &frontend::StudioWindow, recording: &Recording) {
    let index = app
        .get_export_originals()
        .iter()
        .position(|row| {
            row.recording_key == recording.recording_id.to_string()
                && row.participant_key == recording.participant_id.to_string()
        })
        .unwrap();
    app.set_export_selected_index(index as i32 + 1);
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let parent = PathBuf::from(args.next().ok_or("provide local proof parent")?);
    let fixture = PathBuf::from(
        args.next()
            .ok_or("provide private synthetic video archive")?,
    );
    let root = tempfile::Builder::new()
        .prefix("video-export-ui-")
        .tempdir_in(parent)?
        .keep();
    let originals = root.join("originals");
    copy_fixture(&fixture, &originals);
    let target = root.join("export");
    let conflicts = root.join("conflict");
    std::fs::create_dir(&target)?;
    std::fs::create_dir(&conflicts)?;
    let archive = Archive::open(&originals)?;
    let entries = archive.catalog()?;
    assert_eq!(entries.len(), 1);
    let video = entries[0].recording.clone().unwrap();
    let other = audio_only(&archive, video.participant_name.clone());
    drop(archive);
    let mut source_before = Vec::new();
    snapshot(&originals, &mut source_before);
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
    let session = Session {
        sender: sender.clone(),
        thread: Some(thread),
    };
    let app = frontend::StudioWindow::new()?;
    let picker = frontend::bind(&app, sender);
    app.invoke_choose_archive(originals.to_string_lossy().as_ref().into());
    let weak = app.as_weak();
    let timer = slint::Timer::default();
    let started = Instant::now();
    let output = root.clone();
    let mut phase = 0;
    let mut verified: Option<(PathBuf, Vec<u8>, Vec<(PathBuf, Vec<u8>, SystemTime)>)> = None;
    let mut conflict: Option<(PathBuf, Vec<u8>, PathBuf, Vec<u8>)> = None;
    let mut success_directory = PathBuf::new();
    let mut recording_directory = PathBuf::new();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(40), move || {
        assert!(started.elapsed() < Duration::from_secs(45), "video UI deadline, phase {phase}");
        let Some(app) = weak.upgrade() else { return; };
        if phase == 10 {
            assert_eq!(app.get_export_selected_index(), 0, "no implicit identity after UI events");
            select(&app, &video);
            app.set_export_destination(target.to_string_lossy().as_ref().into());
            app.invoke_export_video();
            phase = 1;
            return;
        }
        if !latest.has_changed().unwrap_or(false) { return; }
        let state = latest.borrow_and_update().clone();
        frontend::render(&app, state.clone());
        assert!(!state.session_open && !state.connected);
        let export = &state.export;
        match phase {
            0 if state.archive.available && !state.busy => {
                assert_eq!(app.get_export_originals().row_count(), 2);
                assert_eq!(app.get_export_selected_index(), 0);
                phase = 10;
            }
            1..=3 if !export.running && !export.output_directory.is_empty() => {
                assert_eq!(export.kind, ExportKind::Video);
                assert_eq!(export.recording_id, Some(video.recording_id));
                assert_eq!(export.participant_id, Some(video.participant_id));
                assert!(export.error.is_empty() && !app.get_busy());
                assert!(app.get_export_status().contains("Videoexport bestätigt") && app.get_export_status().contains("MP4"));
                assert!(app.get_export_detail().contains("Teilbestand") && app.get_export_detail().contains("1 Audiospur(en) ausgelassen"));
                let directory = PathBuf::from(&export.output_directory);
                let marker = std::fs::read(directory.join("video-timeline.json")).unwrap();
                let timeline: VideoTimeline = serde_json::from_slice(&marker).unwrap();
                assert_eq!(timeline.recording.recording_id, video.recording_id);
                assert_eq!(timeline.outputs.len(), 2);
                assert_eq!((timeline.outputs[0].frame_count, timeline.outputs[1].frame_count), (80, 40));
                assert_eq!(timeline.outputs[1].media_start_us, 4250010);
                let files: Vec<_> = timeline.outputs.iter().map(|o| { let file = directory.join(&o.file); let bytes = std::fs::read(&file).unwrap(); let modified = std::fs::metadata(&file).unwrap().modified().unwrap(); (file, bytes, modified) }).collect();
                if phase == 1 {
                    success_directory = directory.clone();
                    verified = Some((directory, marker, files));
                    app.invoke_export_video();
                    phase = 2;
                } else if phase == 2 {
                    assert_eq!(verified.take().unwrap(), (directory, marker, files));
                    app.set_export_destination(conflicts.to_string_lossy().as_ref().into());
                    app.invoke_export_video();
                    phase = 3;
                } else {
                    let (file, mut bytes, _) = files.into_iter().next().unwrap();
                    let end = bytes.len() - 1;
                    bytes[end] ^= 1;
                    std::fs::write(&file, &bytes).unwrap();
                    conflict = Some((file, bytes, directory.join("video-timeline.json"), marker));
                    app.invoke_export_video();
                    phase = 4;
                }
            }
            4 if !export.running && !export.error.is_empty() => {
                assert!(app.get_export_error().contains("Exportkonflikt"));
                assert!(app.get_export_status().contains("Videoexport nicht bestätigt"));
                assert!(app.get_export_output_directory().is_empty());
                let (file, bytes, marker, marker_bytes) = conflict.take().unwrap();
                assert_eq!(std::fs::read(file).unwrap(), bytes);
                assert_eq!(std::fs::read(marker).unwrap(), marker_bytes);
                select(&app, &other);
                app.set_export_destination(target.to_string_lossy().as_ref().into());
                app.invoke_export_video();
                phase = 5;
            }
            5 if !export.running && export.recording_id == Some(other.recording_id) && !export.error.is_empty() => {
                assert!(app.get_export_error().contains("keine exportierbaren Video-/Bildschirmsegmente"));
                assert!(app.get_export_output_directory().is_empty() && app.get_export_detail().is_empty());
                app.invoke_export_audio();
                phase = 6;
            }
            6 if !export.running && !export.output_directory.is_empty() => {
                assert_eq!(export.kind, ExportKind::Audio);
                assert_eq!(export.recording_id, Some(other.recording_id));
                assert!(export.error.is_empty() && app.get_export_status().contains("Audioexport bestätigt"));
                assert!(app.get_export_detail().contains("0 Video-/Bildschirmspur(en) ausgelassen"));
                let directory = PathBuf::from(&export.output_directory);
                let timeline: AudioTimeline = serde_json::from_slice(&std::fs::read(directory.join("audio-timeline.json")).unwrap()).unwrap();
                let wav = std::fs::read(directory.join(&timeline.outputs[0].file)).unwrap();
                let expected: Vec<u8> = [0.625f32, -0.625].repeat(480).iter().flat_map(|v| v.to_le_bytes()).collect();
                assert_eq!(&wav[56..], expected);
                for (file, bytes) in &source_before { assert_eq!(&std::fs::read(file).unwrap(), bytes); }
                // Extend only this owned synthetic fixture, after verifying all
                // earlier source bytes. Do not mutate the supplied archive.
                let base = originals.join("local").join(video.recording_id.to_string()).join(video.participant_id.to_string());
                let events = base.join("events");
                std::fs::create_dir_all(&events).unwrap();
                for bytes in [br#"{"type":"mute","localMs":12}"#.as_slice(), b"{broken", b""] {
                    std::fs::write(events.join(format!("{}.json", Uuid::new_v4())), bytes).unwrap();
                }
                std::fs::write(base.join("completion.json"), b"").unwrap();
                source_before.clear();
                snapshot(&originals, &mut source_before);
                select(&app, &video);
                app.invoke_export_recording();
                phase = 7;
            }
            7..=9 if !export.running && !export.output_directory.is_empty() => {
                assert_eq!(export.kind, ExportKind::Recording);
                assert_eq!(export.recording_id, Some(video.recording_id));
                assert_eq!(export.participant_id, Some(video.participant_id));
                assert!(export.error.is_empty() && !app.get_busy());
                assert!(app.get_export_status().contains("Aufnahmeexport bestätigt: 3 Mediendatei(en)"));
                let detail = app.get_export_detail();
                for text in ["Ein Teilnehmerbestand", "Sitzungszugehörigkeit nicht bestätigt", "Teilbestand", "15 bekannte Originalmetadatendatei(en)", "davon 3 ungültig", "Keine Originalfreigabe", "Originale bleiben erhalten"] { assert!(detail.contains(text), "{detail}"); }
                assert!(!detail.contains("Zusatzdaten sind nicht exportiert") && !detail.contains("Audiospur(en) ausgelassen"));
                let directory = PathBuf::from(&export.output_directory);
                let marker_path = directory.join("recording-export.json");
                let marker = std::fs::read(&marker_path).unwrap();
                let manifest: RecordingExportManifest = serde_json::from_slice(&marker).unwrap();
                assert_eq!(manifest.report.recording.recording_id, video.recording_id);
                assert_eq!(manifest.report.recording.participant_id, video.participant_id);
                assert!(!manifest.source_complete && !manifest.metadata_verified && !manifest.session_membership_verified && !manifest.retirement_allowed);
                assert_eq!(manifest.media.len(), 3);
                assert_eq!(manifest.metadata.iter().filter(|m| !m.valid).count(), 3);
                let base = originals.join("local").join(video.recording_id.to_string()).join(video.participant_id.to_string());
                for m in &manifest.metadata { assert_eq!(std::fs::read(directory.join(&m.output.file)).unwrap(), std::fs::read(base.join(&m.path)).unwrap()); }
                let paths = manifest.media.iter().chain(manifest.metadata.iter().map(|m| &m.output)).chain(manifest.audio_timeline.iter()).chain(manifest.video_timeline.iter()).map(|f| directory.join(&f.file)).chain(std::iter::once(marker_path.clone()));
                let files: Vec<_> = paths.map(|file| { let bytes = std::fs::read(&file).unwrap(); let modified = std::fs::metadata(&file).unwrap().modified().unwrap(); (file, bytes, modified) }).collect();
                if phase == 7 {
                    recording_directory = directory.clone();
                    verified = Some((directory, marker, files));
                    app.invoke_export_recording();
                    phase = 8;
                } else if phase == 8 {
                    assert_eq!(verified.take().unwrap(), (directory, marker, files));
                    app.set_export_destination(conflicts.to_string_lossy().as_ref().into());
                    app.invoke_export_recording();
                    phase = 9;
                } else {
                    let evidence = manifest.metadata.iter().find(|m| !m.valid && m.output.bytes == 0).unwrap();
                    let path = directory.join(&evidence.output.file);
                    let changed = b"changed private empty evidence".to_vec();
                    std::fs::write(&path, &changed).unwrap();
                    conflict = Some((path, changed, marker_path, marker));
                    app.invoke_export_recording();
                    phase = 11;
                }
            }
            11 if !export.running && !export.error.is_empty() => {
                assert_eq!(export.kind, ExportKind::Recording);
                assert!(app.get_export_status().contains("Aufnahmeexport nicht bestätigt") && app.get_export_error().contains("Exportkonflikt"));
                assert!(app.get_export_output_directory().is_empty() && app.get_export_detail().is_empty());
                let (file, bytes, marker, marker_bytes) = conflict.take().unwrap();
                assert_eq!(std::fs::read(file).unwrap(), bytes);
                assert_eq!(std::fs::read(marker).unwrap(), marker_bytes);
                for (file, bytes) in &source_before { assert_eq!(&std::fs::read(file).unwrap(), bytes); }
                let proof = serde_json::json!({"passed":true,"directory":output,"sourceDirectory":originals,"exportDirectory":success_directory,"recordingExportDirectory":recording_directory,"selectedRecording":video.recording_id,"selectedParticipant":video.participant_id,"otherRecording":other.recording_id,"selectionBlankAfterUiEvents":true,"videoOutputs":2,"videoFrames":120,"separateGapStartUs":4250010,"partialAndOmissionRendered":true,"repeatPreservedBytesAndMtime":true,"conflictRenderedAndPreserved":true,"emptyVideoScopeRendered":true,"audioAfterVideoExact":true,"recordingMediaFiles":3,"recordingMetadataFiles":15,"invalidMetadataFiles":3,"recordingScopeAndInvalidMetadataRendered":true,"recordingRawMetadataExact":true,"recordingRepeatPreservedBytesAndMtime":true,"recordingMetadataConflictRenderedAndPreserved":true,"sourcePreserved":true,"physicalDevicesOpened":false,"networkOpened":false});
                std::fs::write(output.join("result.json"), serde_json::to_vec_pretty(&proof).unwrap()).unwrap();
                println!("{proof}");
                phase = 12;
                slint::quit_event_loop().unwrap();
            }
            _ => {}
        }
    });
    app.run()?;
    timer.stop();
    picker.shutdown();
    drop(session);
    assert!(Archive::open(root.join("originals")).is_ok());
    assert!(Store::open(root.join("profile"), root.join("locks")).is_ok());
    println!("Owned video/audio/recording export worker joined; archive/profile leases released.");
    Ok(())
}
