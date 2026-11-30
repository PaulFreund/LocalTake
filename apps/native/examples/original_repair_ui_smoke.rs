//! Real Slint repair/export callbacks -> normal offline session -> owned worker.
//! Only fresh controller-owned synthetic roots; no device/media adapters.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
use localtake_native_core::{Command, Snapshot, Store, originals::Archive};
use serde_json::{Value, json};
use slint::{ComponentHandle, Model};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

fn files(root: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    fn visit(base: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, (Vec<u8>, SystemTime)>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let m = fs::symlink_metadata(&p).unwrap();
            assert!(!m.file_type().is_symlink());
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                assert_eq!(m.file_attributes() & 0x400, 0);
            }
            if m.is_dir() {
                visit(base, &p, out);
            } else if p.extension().is_none_or(|s| s != "lock") {
                assert!(m.len() < 16 * 1024 * 1024);
                out.insert(
                    p.strip_prefix(base).unwrap().to_owned(),
                    (fs::read(&p).unwrap(), m.modified().unwrap()),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}
fn write_json(path: &Path, value: &Value) {
    use std::io::Write;
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .unwrap();
    serde_json::to_writer_pretty(&mut f, value).unwrap();
    f.write_all(b"\n").unwrap();
    f.sync_all().unwrap();
}
struct Owner {
    sender: tokio::sync::mpsc::Sender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.sender.blocking_send(Command::Shutdown);
        if let Some(thread) = self.thread.take() {
            thread.join().expect("actual repair actor join");
        }
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().ok_or("own case root")?).canonicalize()?;
    let mode = args
        .next()
        .ok_or("first or reopen")?
        .into_string()
        .map_err(|_| "mode")?;
    if !["first", "reopen"].contains(&mode.as_str()) {
        return Err("mode".into());
    }
    let work = std::env::current_dir()?.join("work").canonicalize()?;
    if root.parent() != Some(work.as_path())
        || !root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("native-segment-crash-case-")
        || !root.join("capture-exit.json").is_file()
        || root.join(format!("ui-{mode}-proof.json")).exists()
    {
        return Err("requires fresh own stopped synthetic root".into());
    }
    let fixture: Value = serde_json::from_slice(&fs::read(root.join("fixture.json"))?)?;
    let config: Value = serde_json::from_slice(&fs::read(root.join("config.json"))?)?;
    let expected = if config["stage"] != "unfinalized" && config["negative"] == "none" {
        2
    } else {
        1
    };
    let repaired =
        usize::from(mode == "first" && expected == 2 && config["stage"] != "receiptPublished");
    let recording = fixture["recording"]["recordingId"]
        .as_str()
        .ok_or("recording")?
        .to_owned();
    let participant = fixture["recording"]["participantId"]
        .as_str()
        .ok_or("participant")?
        .to_owned();
    let source = root.join("source");
    let export = root.join("export");
    let profile = root.join("profile");
    let locks = root.join("locks");
    if mode == "first" && profile.exists() {
        return Err("new first profile required".into());
    }
    if mode == "reopen" && !profile.join("archive-choice.json").is_file() {
        return Err("remembered archive required".into());
    }
    let store = Arc::new(Store::open(&profile, &locks)?);
    let (sender, commands) = tokio::sync::mpsc::channel(16);
    let (state, mut latest) = tokio::sync::watch::channel(Snapshot::default());
    let actor = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(localtake_native_core::run(store, commands, state));
    });
    let owner = Owner {
        sender: sender.clone(),
        thread: Some(actor),
    };
    let app = frontend::StudioWindow::new()?;
    let picker = frontend::bind(&app, sender);
    if mode == "first" {
        app.invoke_choose_archive(source.to_string_lossy().as_ref().into());
    }
    let weak = app.as_weak();
    let timer = slint::Timer::default();
    let started = Instant::now();
    let case_root = root.clone();
    let mode_in = mode.clone();
    let mut phase = 0;
    let mut first = None;
    let mut source_after = None;
    let mut export_after = None;
    let mut busy_observed = false;
    timer.start(slint::TimerMode::Repeated,Duration::from_millis(10),move|| {
        assert!(started.elapsed()<Duration::from_secs(60),"repair UI deadline phase {phase}");
        let Some(app)=weak.upgrade()else{return;};
        if !latest.has_changed().unwrap_or(false){return;}
        let s=latest.borrow_and_update().clone();frontend::render(&app,s.clone());
        assert!(!s.session_open&&!s.connected);
        if s.original_repair.running {
            busy_observed=true;assert!(app.get_busy()&&app.get_source_choice_locked());
            assert!(!app.get_export_enabled()&&!app.get_web_check_enabled());assert!(app.get_repair_detail().is_empty());
        }
        match phase {
            0 if s.archive.available&&!s.busy => {
                assert_eq!(app.get_export_originals().row_count(),1);assert_eq!(app.get_export_selected_index(),0);
                app.invoke_repair_originals();assert!(!app.get_busy());assert!(app.get_error().contains("auswählen"));
                let row=app.get_export_originals().row_data(0).unwrap();assert_eq!(row.recording_key.as_str(),recording);assert_eq!(row.participant_key.as_str(),participant);
                app.set_export_selected_index(1);app.set_export_destination("".into());
                app.invoke_repair_originals();assert!(app.get_busy());
                app.invoke_repair_originals();app.invoke_refresh_archive();app.invoke_export_recording();phase=1;
            }
            1|2 if !s.original_repair.running&&s.original_repair.result.is_some() => {
                let r=s.original_repair.result.as_ref().unwrap();
                assert!(s.error.is_empty()&&s.original_repair.error.is_empty()&&!app.get_busy());
                assert_eq!(r.recording_id.to_string(),recording);assert_eq!(r.participant_id.to_string(),participant);
                assert_eq!(r.verified_segments,expected);assert_eq!(r.repaired_segments,if phase==1 {repaired}else{0});
                assert!(!r.source_complete&&!r.coverage_verified);assert!(app.get_repair_status().contains("Teilbestand"));
                assert!(app.get_repair_detail().contains(&recording)&&app.get_repair_detail().contains(&participant));
                assert!(app.get_repair_detail().contains("Kein neuer Aufnahmeabschluss"));
                if config["negative"]!="none" {assert!(r.repair_issues>0&&r.uncommitted_files>0);}
                if config["stage"]=="unfinalized" {assert!(r.uncommitted_files>0&&r.repair_issues==0);}
                if phase==1 {
                    first=Some(serde_json::to_value(r).unwrap());source_after=Some(files(&source));
                    app.invoke_repair_originals();assert!(app.get_busy()&&app.get_repair_detail().is_empty());phase=2;
                }else {
                    assert_eq!(files(&source),*source_after.as_ref().unwrap());
                    app.set_export_destination(export.to_string_lossy().as_ref().into());app.invoke_export_recording();assert!(app.get_busy());phase=3;
                }
            }
            3|4 if !s.export.running&&!s.export.output_directory.is_empty() => {
                assert!(s.error.is_empty()&&s.export.error.is_empty()&&!app.get_busy());assert!(s.original_repair.result.is_none());assert!(app.get_repair_detail().is_empty());
                let marker=PathBuf::from(&s.export.output_directory).join("recording-export.json");
                let m:Value=serde_json::from_slice(&fs::read(marker).unwrap()).unwrap();
                assert_eq!(m["sourceComplete"],false);assert_eq!(m["retirementAllowed"],false);assert_eq!(m["uncommittedCopied"],false);assert_eq!(m["media"].as_array().unwrap().len(),1);
                assert_eq!(files(&source),*source_after.as_ref().unwrap());
                if phase==3 {export_after=Some(files(&export));app.invoke_export_recording();assert!(app.get_busy());phase=4;}
                else {
                    assert_eq!(files(&export),*export_after.as_ref().unwrap());
                    write_json(&case_root.join(format!("ui-{mode_in}-proof.json")),&json!({
                        "passed":true,"pid":std::process::id(),"mode":mode_in,
                        "repair":first,"exportDirectory":s.export.output_directory,
                        "realSlintCallbacksAndNormalSession":true,"normalCoreWorkerAndExclusiveLease":true,
                        "archiveChoiceRestoredWithoutReselection":mode_in=="reopen",
                        "defaultSelectionBlank":true,"noExportTargetNeededForRepair":true,
                        "synchronousUiBusyGuards":true,"runningBusyObserved":busy_observed,
                        "repeatRepairSourceBytesAndTimesPreserved":true,
                        "normalExportAndRepeatBytesAndTimesPreserved":true,
                        "oldRepairResultClearedOnNewWork":true,"mediaOrRtcAdaptersUsed":false,
                        "externalMouseOrPickerAcceptanceClaimed":false
                    }));
                    slint::quit_event_loop().unwrap();phase=5;
                }
            }
            _=>{}
        }
    });
    app.run()?;
    timer.stop();
    picker.shutdown();
    drop(owner);
    drop(app);
    let reopened = Archive::open(root.join("source"))?;
    let report = reopened.scan(
        fixture["recording"]["recordingId"]
            .as_str()
            .unwrap()
            .parse()?,
        fixture["recording"]["participantId"]
            .as_str()
            .unwrap()
            .parse()?,
    )?;
    drop(reopened);
    let reopened = Store::open(&profile, &locks)?;
    drop(reopened);
    write_json(
        &root.join(format!("ui-{mode}-returned.json")),
        &json!({"pid":std::process::id(),"actorJoined":true,"archiveReopened":true,"profileReopened":true,"report":report}),
    );
    println!(
        "{}",
        json!({"root":root,"mode":mode,"passed":true,"actualActorJoin":true})
    );
    Ok(())
}
