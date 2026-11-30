//! Real Slint callbacks, actor and the shared file owner; private synthetic
//! copies only. No native picker, sensor or network connection.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
use localtake_native_core::{Command, ExportKind, Snapshot, Store, originals::*};
use slint::{ComponentHandle, Model};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

fn copy(source: &Path, target: &Path, partial: bool) {
    let m = std::fs::symlink_metadata(source).unwrap();
    assert!(!m.file_type().is_symlink());
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        assert_eq!(m.file_attributes() & 0x400, 0);
    }
    if m.is_dir() {
        std::fs::create_dir(target).unwrap();
        for e in std::fs::read_dir(source).unwrap() {
            let e = e.unwrap();
            copy(&e.path(), &target.join(e.file_name()), partial);
        }
    } else if m.is_file()
        && source.extension().is_none_or(|s| s != "lock")
        && !(partial && source.file_name().is_some_and(|s| s == "completion.json"))
    {
        std::fs::copy(source, target).unwrap();
    }
}
fn files(root: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    fn walk(root: &Path, at: &Path, out: &mut Vec<(PathBuf, Vec<u8>, SystemTime)>) {
        for e in std::fs::read_dir(at).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else if p.extension().is_none_or(|s| s != "lock") {
                out.push((
                    p.strip_prefix(root).unwrap().to_owned(),
                    std::fs::read(&p).unwrap(),
                    std::fs::metadata(p).unwrap().modified().unwrap(),
                ));
            }
        }
    }
    let mut out = vec![];
    walk(root, root, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}
fn snapshot(window: &slint::Window, path: &Path) {
    let pixels = window.take_snapshot().unwrap();
    image::save_buffer(
        path,
        pixels.as_bytes(),
        pixels.width(),
        pixels.height(),
        image::ColorType::Rgba8,
    )
    .unwrap();
}
fn start_import(window: &frontend::StudioWindow, partial: bool) {
    if partial {
        window.invoke_import_partial_originals();
    } else {
        window.invoke_import_originals();
    }
}
struct Owner {
    sender: tokio::sync::mpsc::Sender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.sender.blocking_send(Command::Shutdown);
        if let Some(t) = self.thread.take() {
            t.join().expect("actual original import actor join");
        }
    }
}

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let parent = PathBuf::from(args.next().ok_or("provide proof parent")?);
    let fixture = PathBuf::from(args.next().ok_or("provide synthetic source")?);
    let partial_mode = match args.next() {
        None => false,
        Some(s) if s == "--partial" => true,
        _ => return Err("expected --partial or no mode".into()),
    };
    let alternative_fixture = if partial_mode {
        PathBuf::from(args.next().ok_or("provide complete alternative source")?)
    } else {
        fixture.clone()
    };
    let kind = if partial_mode {
        ExportKind::PartialOriginalsImport
    } else {
        ExportKind::OriginalsImport
    };
    let root = tempfile::Builder::new()
        .prefix("original-import-ui-")
        .tempdir_in(parent)?
        .keep();
    let source = root.join("source");
    copy(&fixture, &source, false);
    let partial = root.join("partial-source");
    copy(&alternative_fixture, &partial, !partial_mode);
    let target = root.join("destination");
    let partial_target = root.join("partial-destination");
    std::fs::create_dir(&target)?;
    std::fs::create_dir(&partial_target)?;
    let conflict = root.join("conflict-destination");
    let a = Archive::open(&source)?;
    let entries = a.catalog()?;
    assert_eq!(entries.len(), 1);
    let r = entries[0].recording.clone().unwrap();
    let original = a.scan(r.recording_id, r.participant_id)?;
    assert_eq!(original.complete, !partial_mode);
    drop(a);
    let before = files(&source);
    let partial_before = files(&partial);
    let profile = root.join("profile");
    let locks = root.join("locks");
    let store = Arc::new(Store::open(&profile, &locks)?);
    let (sender, commands) = tokio::sync::mpsc::channel(16);
    let (state, mut latest) = tokio::sync::watch::channel(Snapshot::default());
    let thread = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(localtake_native_core::run(store, commands, state))
    });
    let owner = Owner {
        sender: sender.clone(),
        thread: Some(thread),
    };
    let app = frontend::StudioWindow::new()?;
    let picker = frontend::bind(&app, sender);
    app.invoke_choose_archive(source.to_string_lossy().as_ref().into());
    let weak = app.as_weak();
    let timer = slint::Timer::default();
    let started = Instant::now();
    let output = root.clone();
    let source_copy = source.clone();
    let mut phase = 0;
    let mut saved_files = None;
    let mut changed_files = None;
    let mut receipt = None;
    let mut busy_observed = false;
    let mut scroll_ticks = 0;
    timer.start(slint::TimerMode::Repeated,Duration::from_millis(40),move||{
        assert!(started.elapsed()<Duration::from_secs(90),"original import UI deadline phase {phase}");let Some(app)=weak.upgrade()else{return};
        if phase==7 { snapshot(app.window(),&output.join("import-wide.png"));app.window().set_size(slint::LogicalSize::new(420.,3200.));phase=8;return; }
        if phase==8 { snapshot(app.window(),&output.join("import-narrow.png"));app.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled{position:slint::LogicalPosition::new(20.,100.),delta_x:0.,delta_y:-2600.});phase=9;return; }
        if phase==9 { scroll_ticks+=1;if scroll_ticks<10{return;}snapshot(app.window(),&output.join("import-narrow-details.png"));app.window().set_size(slint::LogicalSize::new(860.,900.));start_import(&app,partial_mode);phase=2;return; }
        if !latest.has_changed().unwrap_or(false){return;}let s=latest.borrow_and_update().clone();frontend::render(&app,s.clone());assert!(!s.session_open&&!s.connected);
        eprintln!("original import UI phase {phase}: available={}, busy={}, running={}, result={}, error={}",s.archive.available,s.busy,s.export.running,!s.export.output_directory.is_empty(),s.export.error);
        if s.export.running{busy_observed=true;assert!(app.get_busy()&&app.get_source_choice_locked()&&!app.get_export_enabled());}
        match phase{
            0 if s.archive.available&&!s.busy=>{
                assert_eq!(app.get_export_originals().row_count(),1);assert_eq!(app.get_export_selected_index(),0);app.set_export_destination(target.to_string_lossy().as_ref().into());
                start_import(&app,partial_mode);assert!(!app.get_busy());app.set_export_selected_index(1);start_import(&app,partial_mode);assert!(app.get_busy());
                start_import(&app,partial_mode);app.invoke_export_audio();app.invoke_refresh_archive();phase=1;
            }
            1|2|4 if !s.export.running&&!s.export.output_directory.is_empty()=>{
                assert_eq!(s.export.kind,kind);assert_eq!((s.export.recording_id,s.export.participant_id),(Some(r.recording_id),Some(r.participant_id)));
                assert!(s.export.error.is_empty()&&s.error.is_empty()&&!app.get_busy());let a=Archive::open(&target).unwrap();let copied=a.scan(r.recording_id,r.participant_id).unwrap();assert_eq!(copied.complete,!partial_mode);if partial_mode{assert!(!copied.coverage_verified);}drop(a);
                let directory=PathBuf::from(&s.export.output_directory);let receipts=std::fs::read_dir(directory.join(if partial_mode{"metadata/partial-imports"}else{"metadata/imports"})).unwrap().map(|e|e.unwrap().path()).collect::<Vec<_>>();assert_eq!(receipts.len(),1);
                let checked:serde_json::Value=serde_json::from_slice(&std::fs::read(&receipts[0]).unwrap()).unwrap();assert_eq!(checked["recordingId"],r.recording_id.to_string());assert_eq!(checked["participantId"],r.participant_id.to_string());assert_eq!(checked["retirementAllowed"],false);assert_eq!(checked["networkDeliveryVerified"],false);
                let detail=app.get_export_detail();for text in[if partial_mode{"Bestätigter Ausschnitt"}else{"Vollständige Rohoriginale"}, if partial_mode{"Quelle und Ziel bleiben Teilbestände"}else{"Quelle und Ziel in dieser Prüfung vollständig bestätigt"}, "Die Quelle bleibt erhalten", "Keine Netzwerkquittung",&r.recording_id.to_string(),&r.participant_id.to_string(),checked["manifestSha256"].as_str().unwrap()]{assert!(detail.contains(text),"{detail}");}
                if partial_mode{assert!(app.get_export_status().contains("Teilübernahme"));assert!(!detail.contains("vollständig bestätigt"));assert!(detail.contains("Kein Aufnahmeabschluss übernommen"));for key in["sourceComplete","destinationComplete","completionCopied","uncommittedCopied"]{assert_eq!(checked[key],false);}for key in["sourceIssues","sourceUncommitted","sourceWarnings","destinationIssues","destinationUncommitted","destinationWarnings"]{for note in checked[key].as_array().unwrap(){assert!(detail.contains(note.as_str().unwrap()));}}}
                assert_eq!(directory,std::fs::canonicalize(target.join("local").join(r.recording_id.to_string()).join(r.participant_id.to_string())).unwrap());
                match phase{
                    1=>{receipt=Some(checked);saved_files=Some(files(&target));app.window().set_size(slint::LogicalSize::new(1100.,2600.));phase=7;}
                    2=>{assert_eq!(files(&target),*saved_files.as_ref().unwrap());assert_eq!(checked,*receipt.as_ref().unwrap());copy(&target,&conflict,false);let segment=&original.segments[0];let file=conflict.join("local").join(r.recording_id.to_string()).join(r.participant_id.to_string()).join("tracks").join(segment.track_id.to_string()).join(segment.epoch_id.to_string()).join(&segment.file_name);let mut bad=std::fs::read(&file).unwrap();let last=bad.len()-1;bad[last]^=1;std::fs::write(file,bad).unwrap();changed_files=Some(files(&conflict));app.set_export_destination(conflict.to_string_lossy().as_ref().into());start_import(&app,partial_mode);phase=3;}
                    _=>{assert_eq!(files(&target),*saved_files.as_ref().unwrap());assert_eq!(files(&source_copy),before);app.invoke_choose_archive(partial.to_string_lossy().as_ref().into());phase=5;}
                }
            }
            3 if !s.export.running&&!s.export.error.is_empty()=>{
                assert!(s.export.error.contains("Importkonflikt")&&s.export.detail.is_empty()&&s.export.output_directory.is_empty());assert!(app.get_export_detail().is_empty()&&app.get_export_output_directory().is_empty());assert_eq!(files(&conflict),*changed_files.as_ref().unwrap());
                app.set_export_destination(target.to_string_lossy().as_ref().into());start_import(&app,partial_mode);phase=4;
            }
            5 if s.archive.available&&!s.busy&&PathBuf::from(&s.archive.directory)==partial=>{
                assert_eq!(app.get_export_selected_index(),0);assert!(s.export.detail.is_empty());app.set_export_selected_index(1);app.set_export_destination(partial_target.to_string_lossy().as_ref().into());start_import(&app,partial_mode);phase=6;
            }
            6 if !s.export.running&&!s.export.error.is_empty()=>{
                assert!(s.export.error.contains(if partial_mode{"Teilübernahme braucht"}else{"Teilbestände bleiben erhalten"}));assert!(s.export.detail.is_empty()&&s.export.output_directory.is_empty());assert!(!partial_target.join("local").exists());assert_eq!(files(&partial),partial_before);
                let result=serde_json::json!({"passed":true,"partialMode":partial_mode,"rejectedAlternativePreserved":true,"rejectedSource":partial,"rejectedDestination":partial_target,"root":output,"sourceDirectory":source_copy,"destination":target,"conflictDirectory":conflict,"partialSource":partial,"partialDestination":partial_target,"receipt":receipt,
                    "fullIdentityAndScopeRendered":true,"repeatPreservedBytesAndMtime":true,"sourceBytesAndMtimePreserved":true,"targetConflictPreserved":true,"previousResultCleared":true,"recoveredAfterConflict":true,"partialRejectedAndPreserved":!partial_mode,"fullRejectedAndPreserved":partial_mode,"busyObserved":busy_observed,"synchronousUiBusyGuards":true,"defaultSelectionBlank":true,"sourceChangeClearedSelection":true});
                std::fs::write(output.join("result.json"),serde_json::to_vec_pretty(&result).unwrap()).unwrap();slint::quit_event_loop().unwrap();
            }
            _=>{}
        }
    });
    app.run()?;
    timer.stop();
    picker.shutdown();
    drop(owner);
    drop(app);
    for directory in [
        &source,
        &root.join("destination"),
        &root.join("partial-source"),
        &root.join("partial-destination"),
    ] {
        let _owner = Archive::open(directory)?;
    }
    let _profile = Store::open(&profile, &locks)?;
    let path = root.join("result.json");
    let mut result: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    result["actualActorJoined"] = true.into();
    result["allArchiveAndProfileOwnersReleased"] = true.into();
    std::fs::write(path, serde_json::to_vec_pretty(&result)?)?;
    println!("{result}");
    Ok(())
}
