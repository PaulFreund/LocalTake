//! Actual compiled Slint callbacks -> actual Core archive/export actor.
//! Windows proof of portable iOS controls; no Apple SDK/device or capture.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
use localtake_native_core::{Command, Snapshot, Store, originals::*};
use slint::{ComponentHandle, Model};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

fn fixture(archive: &Archive) -> Recording {
    let track_id = Uuid::new_v4();
    let recording = Recording {
        format_version: 1,
        recording_id: Uuid::new_v4(),
        participant_id: Uuid::new_v4(),
        participant_name: "Synthetic iOS storage ÄΩ".into(),
        created_at: "2026-11-10T00:00:00.000Z".into(),
        app_version: "ios-storage-ui-proof".into(),
        track_ids: vec![track_id],
        room_id: None,
        session_name: Some("private storage proof".into()),
        session_started_at: None,
        purpose: Some("recording".into()),
    };
    let track = Track {
        format_version: 1,
        track_id,
        epoch_id: Uuid::new_v4(),
        label: "Synthetic stereo".into(),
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
            epoch: "synthetic-private-storage".into(),
            local_ms: 0.,
            offset_ms: 0.,
            drift: 1.,
            uncertainty_ms: 0.1,
            samples: 8,
        },
        settings: BTreeMap::new(),
    };
    let mut writer = archive.audio(&recording, &track, 0, 0).unwrap();
    writer.samples(&[0.25, -0.25].repeat(2400)).unwrap();
    writer.finish(|_| {}).unwrap();
    recording
}
fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(at).unwrap() {
            let p = entry.unwrap().path();
            // Check leases through actual opens/joins; compare original and
            // metadata bytes without reading a live Windows lock file.
            if p.extension().is_some_and(|e| e == "lock") {
                continue;
            }
            let m = fs::symlink_metadata(&p).unwrap();
            assert!(!m.file_type().is_symlink());
            if m.is_dir() {
                walk(root, &p, out);
            } else {
                assert!(m.is_file() && m.len() < 262144 && out.len() < 128);
                out.insert(
                    p.strip_prefix(root).unwrap().to_owned(),
                    fs::read(&p).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}
fn check_wave(bytes: &[u8]) {
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        assert!(at + 8 + len <= bytes.len());
        if &bytes[at..at + 4] == b"data" {
            let expected: Vec<_> = [0.25f32, -0.25]
                .repeat(2400)
                .iter()
                .flat_map(|s| s.to_le_bytes())
                .collect();
            assert_eq!(&bytes[at + 8..at + 8 + len], expected);
            return;
        }
        at += 8 + len + len % 2;
    }
    panic!("no actual WAV data chunk");
}
struct Session {
    sender: tokio::sync::mpsc::Sender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.sender.blocking_send(Command::Shutdown);
        self.thread
            .take()
            .unwrap()
            .join()
            .expect("actual Core/file worker joined");
    }
}
#[derive(Default)]
struct CopyPicker {
    pending: RefCell<Option<(PathBuf, frontend::ios_documents::Completion)>>,
    old: RefCell<Vec<frontend::ios_documents::Completion>>,
    starts: Cell<usize>,
    cancels: Cell<usize>,
    fail: Cell<bool>,
}
impl frontend::ios_documents::Presenter for CopyPicker {
    fn present(
        &self,
        _window: &slint::Window,
        path: &Path,
        done: frontend::ios_documents::Completion,
    ) -> std::result::Result<(), ()> {
        assert!(self.pending.borrow().is_none());
        if self.fail.replace(false) {
            return Err(());
        }
        self.starts.set(self.starts.get() + 1);
        self.old.borrow_mut().push(done.clone());
        *self.pending.borrow_mut() = Some((path.to_owned(), done));
        Ok(())
    }
    fn cancel(&self) {
        self.cancels.set(self.cancels.get() + 1);
    }
}
impl CopyPicker {
    fn finish(&self, outcome: frontend::ios_documents::Outcome) {
        let (_, done) = self.pending.borrow_mut().take().unwrap();
        done(outcome);
    }
}
fn document_copy_proof(
    app: &frontend::StudioWindow,
    ui: &frontend::ios_documents::Ui,
    picker: &CopyPicker,
    lifecycle: &localtake_native_core::Lifecycle,
    root: &Path,
) {
    use frontend::ios_documents::Outcome;
    assert!(app.get_ios_document_copy_supported());
    assert_eq!(picker.starts.get(), 0);
    app.invoke_save_export_document();
    assert_eq!(picker.starts.get(), 0);
    app.invoke_refresh_export_documents();
    let labels = app.get_document_file_labels();
    let wave = (1..labels.row_count())
        .find(|&i| labels.row_data(i).unwrap().ends_with(".wav"))
        .unwrap() as i32;
    app.set_document_file_index(wave);
    for flag in 0..6 {
        app.set_busy(flag == 0);
        app.set_connected(flag == 1);
        app.set_folder_picker_open(flag == 2);
        app.set_document_export_active(flag == 3);
        app.set_export_running(flag == 4);
        if flag == 5 {
            lifecycle.suspend();
        }
        app.invoke_save_export_document();
        assert_eq!(picker.starts.get(), 0);
    }
    lifecycle.resume();
    app.set_busy(false);
    app.set_connected(false);
    app.set_folder_picker_open(false);
    app.set_document_export_active(false);
    app.set_export_running(false);
    let output = app.get_export_output_directory();
    app.set_export_output_directory(root.to_string_lossy().as_ref().into());
    app.invoke_save_export_document();
    assert_eq!(picker.starts.get(), 0);
    app.set_export_output_directory(output);
    app.invoke_save_export_document();
    assert_eq!(picker.starts.get(), 1);
    assert!(app.get_document_export_active());
    let source = picker.pending.borrow().as_ref().unwrap().0.clone();
    let original = fs::read(&source).unwrap();
    check_wave(&original);
    // A deliberately retained picker blocks programmatic work, not just the
    // disabled Slint button. This is the common production submit boundary.
    let destination = app.get_export_destination();
    app.invoke_export_audio();
    app.invoke_use_private_export();
    app.invoke_choose_archive("".into());
    assert!(!app.get_busy());
    assert_eq!(app.get_export_destination(), destination);
    app.invoke_refresh_export_documents();
    app.invoke_save_export_document();
    assert_eq!(picker.starts.get(), 1);
    // Only this synthetic stand-in copies into an owned fresh destination.
    // No UIKit/provider success is inferred from this Windows file comparison.
    let destination = root.join("synthetic-document-copy.wav");
    assert!(!destination.exists());
    fs::copy(&source, &destination).unwrap();
    picker.finish(Outcome::Copied);
    assert!(!app.get_document_export_active());
    assert!(
        app.get_document_export_status()
            .contains("meldet die Kopie")
    );
    assert_eq!(fs::read(destination).unwrap(), original);
    assert_eq!(fs::read(&source).unwrap(), original);
    app.invoke_save_export_document();
    assert_eq!(picker.starts.get(), 2);
    // An old duplicated completion must not release the new active operation.
    (picker.old.borrow()[0])(Outcome::Copied);
    assert!(app.get_document_export_active());
    app.invoke_cancel_export_document();
    app.invoke_cancel_export_document();
    assert_eq!(picker.cancels.get(), 1);
    assert!(app.get_document_export_active());
    picker.finish(Outcome::Copied);
    assert!(!app.get_document_export_active());
    assert!(app.get_document_export_status().contains("Ziel prüfen"));
    app.invoke_save_export_document();
    assert_eq!(picker.starts.get(), 3);
    lifecycle.suspend();
    lifecycle.resume();
    picker.finish(Outcome::Copied);
    assert!(app.get_document_export_status().contains("Unterbrechung"));
    app.invoke_save_export_document();
    picker.finish(Outcome::Cancelled);
    assert!(app.get_document_export_status().contains("abgebrochen"));
    picker.fail.set(true);
    app.invoke_save_export_document();
    assert!(!app.get_document_export_active());
    assert!(app.get_document_export_status().contains("nicht verfügbar"));
    assert_eq!(fs::read(source).unwrap(), original);
    app.invoke_save_export_document();
    assert!(ui.request_close());
    assert!(app.get_document_export_active());
    let count = picker.starts.get();
    app.invoke_save_export_document();
    app.invoke_refresh_export_documents();
    assert_eq!(picker.starts.get(), count);
    picker.finish(Outcome::Copied);
    assert!(!app.get_document_export_active());
    assert!(app.get_document_export_status().contains("Ziel prüfen"));
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let parent = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("provide own proof parent")?,
    );
    let root = tempfile::Builder::new()
        .prefix("ios-storage-ui-")
        .tempdir_in(parent)?
        .keep();
    let documents = root.join("Documents");
    fs::create_dir(&documents)?;
    let folders = frontend::ios_storage_ui::Folders::new(&documents)?;
    let originals = folders.originals();
    // Pre-existing synthetic original; startup must not silently choose it.
    let archive = Archive::open(&originals)?;
    let recording = fixture(&archive);
    drop(archive);
    let original_bytes = files(&originals);
    let profile = root.join("support/profiles/default");
    let locks = root.join("support/locks");
    let store = Arc::new(Store::open(&profile, &locks)?.with_app_private_archive(&originals)?);
    let (sender, receiver) = tokio::sync::mpsc::channel(16);
    let (tx, mut latest) = tokio::sync::watch::channel(Snapshot::default());
    let thread = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(localtake_native_core::run(store, receiver, tx));
    });
    let session = Session {
        sender: sender.clone(),
        thread: Some(thread),
    };
    let app = frontend::StudioWindow::new()?;
    let picker = frontend::bind(&app, sender.clone());
    frontend::ios_storage_ui::bind(&app, sender, folders, picker.clone());
    assert!(app.get_private_storage_only());
    assert!(!app.get_document_export_supported());
    assert!(app.get_export_destination().is_empty());
    let exports = originals.parent().unwrap().join("exports");
    for flag in 0..5 {
        app.set_busy(flag == 0);
        app.set_connected(flag == 1);
        app.set_folder_picker_open(flag == 2);
        app.set_document_export_active(flag == 3);
        app.set_export_running(flag == 4);
        app.invoke_use_private_archive();
        app.invoke_use_private_export();
        assert!(!profile.join("archive-choice.json").exists());
        assert!(!exports.exists());
    }
    app.set_busy(false);
    app.set_connected(false);
    app.set_folder_picker_open(false);
    app.set_document_export_active(false);
    app.set_export_running(false);
    let copy_picker = Rc::new(CopyPicker::default());
    let copy_lifecycle = localtake_native_core::Lifecycle::default();
    let documents_ui = frontend::ios_documents::bind_with(
        &app,
        picker.clone(),
        copy_lifecycle.clone(),
        copy_picker.clone(),
    );
    let weak = app.as_weak();
    let timer = slint::Timer::default();
    let started = Instant::now();
    let (proof_root, source, source_bytes, output, choice_path) = (
        root.clone(),
        originals.clone(),
        original_bytes.clone(),
        exports.clone(),
        profile.join("archive-choice.json"),
    );
    let mut phase = 0;
    let mut first: Option<BTreeMap<PathBuf, Vec<u8>>> = None;
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(25), move || {
        assert!(started.elapsed() < Duration::from_secs(45), "UI proof deadline phase {phase}");
        let Some(app) = weak.upgrade() else { return; };
        if !latest.has_changed().unwrap_or(false) { return; }
        let state = latest.borrow_and_update().clone();
        frontend::render(&app, state.clone());
        assert!(!state.connected && !state.session_open);
        match phase {
            0 if !state.status.is_empty() => {
                assert!(!state.archive.available);
                assert!(!choice_path.exists() && !output.exists());
                app.invoke_use_private_archive(); phase = 1;
            }
            1 if state.archive.available && !state.busy => {
                assert_eq!(app.get_export_originals().row_count(), 1);
                assert_eq!(app.get_export_selected_index(), 0);
                assert_eq!(state.archive.entries[0].recording_id, recording.recording_id);
                app.set_export_selected_index(1);
                let forbidden = proof_root.join("forbidden-export");
                app.set_export_destination(forbidden.to_string_lossy().as_ref().into());
                app.invoke_export_audio();
                assert!(!app.get_busy() && !forbidden.exists());
                assert!(app.get_error().contains("App-Exportordner"));
                app.invoke_use_private_export();
                assert!(output.is_dir() && !app.get_busy());
                assert_eq!(app.get_export_destination(), app.get_private_export_directory());
                app.invoke_export_audio(); phase = 2;
            }
            2 if !state.busy && !state.export.running && !state.export.output_directory.is_empty() => {
                let inventory = files(&output);
                let wave = inventory.iter().find(|(p,_)| p.extension().is_some_and(|e| e == "wav")).unwrap();
                check_wave(wave.1); first = Some(inventory);
                app.invoke_export_audio(); phase = 3;
            }
            3 if !state.busy && !state.export.running && !state.export.output_directory.is_empty() => {
                assert_eq!(files(&output), *first.as_ref().unwrap());
                assert_eq!(files(&source), source_bytes);
                assert_eq!(fs::read(&choice_path).unwrap(), br#"{"version":2,"directory":null,"location":"appPrivate"}"#);
                let previous = app.get_export_destination();
                app.set_export_destination(proof_root.join("other-export").to_string_lossy().as_ref().into());
                app.invoke_export_audio();
                assert!(!app.get_busy() && !proof_root.join("other-export").exists());
                app.set_export_destination(previous.clone());
                document_copy_proof(&app, &documents_ui, &copy_picker, &copy_lifecycle, &proof_root);
                let proof = serde_json::json!({"platformExecuted":"Windows","appleSdkOrDevice":false,"realSlintCallbacks":true,"actualCoreAndFileWorker":true,"noImplicitArchive":true,"busyConnectedPickerDocumentExportGuards":5,"privateExportExplicit":true,"forgedDestinationRejectedBeforeWork":true,"logicalChoiceBytesExact":true,"wavSamples":4800,"wavPayloadExact":true,"repeatedExportByteExact":true,"originalsPreserved":true,"root":proof_root,"captureOrNetwork":false,"documentCopy":{"actualUIKitOrProvider":false,"explicitFileSelection":true,"admissionGuards":6,"staleOutputRejected":true,"coreSubmitBlockedWhilePickerRetained":true,"syntheticCopyBytesExact":true,"duplicateOldCompletionRejected":true,"cancelWaitsForCompletion":true,"generationInterruptionRejectsSuccess":true,"presentationFailureReleasesGate":true,"closeWaitsForCompletion":true,"starts":copy_picker.starts.get(),"cancels":copy_picker.cancels.get()}});
                fs::write(proof_root.join("result.json"), serde_json::to_vec_pretty(&proof).unwrap()).unwrap();
                println!("{proof}");
                slint::quit_event_loop().unwrap(); phase = 4;
            }
            _ => {}
        }
    });
    app.run()?;
    timer.stop();
    picker.shutdown();
    let previous = app.get_export_destination();
    app.invoke_use_private_export();
    app.invoke_use_private_archive();
    assert_eq!(app.get_export_destination(), previous);
    drop(session);
    assert!(Archive::open(&originals).is_ok());
    assert!(Store::open(&profile, &locks).is_ok());
    assert_eq!(files(&originals), original_bytes);
    println!("Actual Core/file-owner joins complete; profile/archive locks released.");
    Ok(())
}
