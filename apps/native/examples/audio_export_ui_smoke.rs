//! Real compiled Slint callbacks -> real session actor -> owned file worker.
//! Only private synthetic files; no network, physical device or media adapter.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
use localtake_native_core::{Command, Snapshot, Store, originals::*};
use slint::{ComponentHandle, Model};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

fn source(archive: &Archive, value: f32) -> Recording {
    let track_id = Uuid::new_v4();
    let r = Recording {
        format_version: 1,
        recording_id: Uuid::new_v4(),
        participant_id: Uuid::new_v4(),
        participant_name: "Synthetic UI ÄΩ 😀".into(),
        created_at: "2026-11-04T00:00:00.000Z".into(),
        app_version: "ui-export-probe".into(),
        track_ids: vec![track_id],
        room_id: None,
        session_name: Some("Isolated audio export".into()),
        session_started_at: None,
        purpose: Some("recording".into()),
    };
    let t = Track {
        format_version: 1,
        track_id,
        epoch_id: Uuid::new_v4(),
        label: "Synthetic F32".into(),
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
            epoch: "synthetic-ui-clock".into(),
            local_ms: 0.,
            offset_ms: 0.,
            drift: 1.,
            uncertainty_ms: 0.1,
            samples: 8,
        },
        settings: BTreeMap::new(),
    };
    for i in 0..2 {
        let mut writer = archive.audio(&r, &t, i, u64::from(i) * 48000).unwrap();
        writer
            .samples(&[value, -0., f32::MIN_POSITIVE, -value].repeat(24000))
            .unwrap();
        writer.finish(|_| {}).unwrap();
    }
    r
}
struct Session {
    sender: tokio::sync::mpsc::Sender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
}
fn source_snapshot(path: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    for item in std::fs::read_dir(path).unwrap() {
        let item = item.unwrap().path();
        if item.is_dir() {
            source_snapshot(&item, out);
        } else if item.extension().is_none_or(|s| s != "lock") {
            out.push((item.clone(), std::fs::read(item).unwrap()));
        }
    }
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
    let parent = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("provide local proof parent directory")?,
    );
    let root = tempfile::Builder::new()
        .prefix("audio-export-ui-")
        .tempdir_in(&parent)?
        .keep();
    let originals = root.join("originals");
    let target = root.join("export");
    std::fs::create_dir(&target)?;
    let archive = Archive::open(&originals)?;
    let a = source(&archive, 0.125);
    let b = source(&archive, 0.75);
    let broken = originals
        .join("local")
        .join(Uuid::new_v4().to_string())
        .join(Uuid::new_v4().to_string());
    std::fs::create_dir_all(&broken)?;
    std::fs::write(broken.join("recording.json"), b"{synthetic-broken")?;
    drop(archive);
    let mut source_before = Vec::new();
    source_snapshot(&originals, &mut source_before);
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
    let mut verified: Option<(PathBuf, Vec<u8>, std::time::SystemTime)> = None;
    let mut conflict: Option<(PathBuf, Vec<u8>, PathBuf, Vec<u8>)> = None;
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(40), move || {
        assert!(started.elapsed() < Duration::from_secs(45), "export UI runtime deadline, phase {phase}");
        let Some(app) = weak.upgrade() else { return; };
        if phase == 10 {
            assert_eq!(app.get_export_selected_index(), 0, "no implicit identity selection after UI events");
            let index = app.get_export_originals().iter().position(|r| r.recording_key == b.recording_id.to_string()).unwrap();
            app.set_export_selected_index(index as i32 + 1);
            app.set_export_destination(target.to_string_lossy().as_ref().into());
            app.invoke_export_audio();
            phase = 1;
            return;
        }
        if !latest.has_changed().unwrap_or(false) { return; }
        let state = latest.borrow_and_update().clone();
        frontend::render(&app, state.clone());
        assert!(!state.session_open && !state.connected);
        match phase {
            0 if state.archive.available && !state.busy => {
                assert_eq!(state.archive.entries.len(), 3);
                assert_eq!(app.get_export_originals().row_count(), 2);
                assert_eq!(app.get_export_selected_index(), 0);
                phase = 10;
            }
            1 | 2 if !state.export.running && !state.export.output_directory.is_empty() => {
                assert!(state.export.error.is_empty());
                assert_eq!(state.export.recording_id, Some(b.recording_id));
                assert_eq!(state.export.participant_id, Some(b.participant_id));
                assert!(app.get_export_status().contains("bestätigt"));
                assert!(app.get_export_detail().contains("Teilbestand"));
                assert!(!app.get_busy());
                let directory = PathBuf::from(&state.export.output_directory);
                let marker = std::fs::read(directory.join("audio-timeline.json")).unwrap();
                let timeline: AudioTimeline = serde_json::from_slice(&marker).unwrap();
                assert_eq!(timeline.recording.recording_id, b.recording_id);
                assert_eq!(timeline.outputs.len(), 1);
                assert_eq!(timeline.outputs[0].sample_count, 96000);
                let file = directory.join(&timeline.outputs[0].file);
                let wav = std::fs::read(&file).unwrap();
                let expected: Vec<u8> = [0.75f32, -0., f32::MIN_POSITIVE, -0.75].repeat(48000).iter().flat_map(|v| v.to_le_bytes()).collect();
                assert_eq!(&wav[56..], expected);
                if phase == 1 {
                    verified = Some((directory, marker, std::fs::metadata(file).unwrap().modified().unwrap()));
                    app.invoke_export_audio();
                    phase = 2;
                } else {
                    let (before, bytes, modified) = verified.take().unwrap();
                    assert_eq!(directory, before);
                    assert_eq!(marker, bytes);
                    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), modified);
                    // A changed derived output must reach the real UI as a
                    // conflict, without overwriting it or retiring originals.
                    let mut changed = wav;
                    changed[60] ^= 1;
                    std::fs::write(&file, &changed).unwrap();
                    conflict = Some((file, changed, directory.join("audio-timeline.json"), marker));
                    app.invoke_export_audio();
                    phase = 3;
                }
            }
            3 if !state.export.running && !state.export.error.is_empty() => {
                assert!(app.get_export_error().contains("Exportkonflikt"));
                assert!(!app.get_export_status().contains("bestätigt:"));
                assert!(app.get_export_output_directory().is_empty());
                assert!(broken.join("recording.json").is_file());
                let (file, bytes, marker, marker_bytes) = conflict.take().unwrap();
                assert_eq!(std::fs::read(file).unwrap(), bytes);
                assert_eq!(std::fs::read(marker).unwrap(), marker_bytes);
                for (file, bytes) in &source_before { assert_eq!(&std::fs::read(file).unwrap(), bytes); }
                let proof = serde_json::json!({"passed":true,"selectedRecording":b.recording_id,"otherRecording":a.recording_id,"directory":output,"sourceDirectory":originals,"exportDirectory":verified_directory(&target),"frames":96000,"channels":2,"rate":48000,"exactF32Payload":true,"repeatPreservedMtime":true,"conflictRendered":true,"conflictPreserved":true,"sourcePreserved":true,"selectionBlankAfterUiEvents":true,"brokenMetadataPreserved":true,"physicalDevicesOpened":false,"networkOpened":false});
                std::fs::write(output.join("result.json"), serde_json::to_vec_pretty(&proof).unwrap()).unwrap();
                println!("{proof}");
                slint::quit_event_loop().unwrap();
                phase = 4;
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
    println!("Owned session/export worker joined; archive/profile leases released.");
    Ok(())
}
fn verified_directory(target: &Path) -> PathBuf {
    std::fs::read_dir(target)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.is_dir())
        .unwrap()
}
