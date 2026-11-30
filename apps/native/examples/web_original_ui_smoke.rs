//! Real Slint callbacks -> actor -> owned original comparison, synthetic copies.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
use localtake_native_core::{Command, Snapshot, Store, originals::*};
use slint::{ComponentHandle, Model};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

fn copy(source: &Path, target: &Path) {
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
            let p = e.unwrap().path();
            copy(&p, &target.join(p.file_name().unwrap()));
        }
    } else if m.is_file() && source.extension().is_none_or(|s| s != "lock") {
        std::fs::copy(source, target).unwrap();
    }
}
fn files(root: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    fn walk(root: &Path, path: &Path, out: &mut Vec<(PathBuf, Vec<u8>, SystemTime)>) {
        for e in std::fs::read_dir(path).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else if p.extension().is_none_or(|s| s != "lock") {
                out.push((
                    p.strip_prefix(root).unwrap().into(),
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
struct Owner {
    sender: tokio::sync::mpsc::Sender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.sender.blocking_send(Command::Shutdown);
        if let Some(t) = self.thread.take() {
            t.join().expect("actual Web original actor join");
        }
    }
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let parent = PathBuf::from(args.next().ok_or("proof parent")?);
    let fixture = PathBuf::from(args.next().ok_or("synthetic source")?);
    let web_fixture = PathBuf::from(args.next().ok_or("synthetic published Web root")?);
    let root = tempfile::Builder::new()
        .prefix("web-original-ui-")
        .tempdir_in(parent)?
        .keep();
    let source = root.join("source");
    let target = root.join("web");
    let conflict = root.join("descriptor-conflict");
    let combined = root.join("combined");
    copy(&fixture, &source);
    copy(&web_fixture, &target);
    let a = Archive::open(&source)?;
    let entries = a.catalog()?;
    assert_eq!(entries.len(), 1);
    let r = entries[0].recording.clone().unwrap();
    let path = web_archive_path(&r)?;
    drop(a);
    let source_before = files(&source);
    let target_before = files(&target);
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
    let result_source = source.clone();
    let result_target = target.clone();
    let result_combined = combined.clone();
    let mut phase = 0;
    let mut saved = None;
    let mut changed = None;
    let mut combined_before = None;
    let mut busy_observed = false;
    timer.start(slint::TimerMode::Repeated,Duration::from_millis(40),move||{
        assert!(started.elapsed()<Duration::from_secs(90),"Web original UI deadline phase {phase}");
        let Some(app)=weak.upgrade()else{return;};if !latest.has_changed().unwrap_or(false){return;}
        let s=latest.borrow_and_update().clone();frontend::render(&app,s.clone());assert!(!s.session_open&&!s.connected);
        if s.web_original_check.running{busy_observed=true;assert!(app.get_busy()&&app.get_source_choice_locked()&&!app.get_export_enabled()&&!app.get_web_check_enabled());assert!(app.get_web_original_detail().is_empty());}
        match phase{
            0 if s.archive.available&&!s.busy=>{
                assert_eq!(app.get_export_originals().row_count(),1);assert_eq!(app.get_export_selected_index(),0);
                app.set_export_destination(target.to_string_lossy().as_ref().into());app.invoke_check_web_originals();assert!(!app.get_busy());
                let row=app.get_export_originals().row_data(0).unwrap();assert_eq!(row.recording_key.as_str(),r.recording_id.to_string());assert_eq!(row.participant_key.as_str(),r.participant_id.to_string());assert_eq!(row.web_path.as_str(),path.join("/"));
                app.set_export_selected_index(1);app.invoke_check_web_originals();assert!(app.get_busy());app.invoke_check_web_originals();app.invoke_export_web_archive();app.invoke_refresh_archive();phase=1;
            }
            1|2|4 if !s.web_original_check.running&&s.web_original_check.result.is_some()=>{
                let check=s.web_original_check.result.as_ref().unwrap();assert!(s.error.is_empty()&&s.web_original_check.error.is_empty()&&!app.get_busy());
                assert!(check.source_inventory_matches&&check.original_file_hashes_verified);assert!(!check.coverage_verified&&!check.delivery_verified&&!check.retirement_allowed&&!check.archive.originals_verified);
                assert_eq!((check.archive.recording_id,check.archive.participant_id),(r.recording_id,r.participant_id));assert_eq!(check.archive.path,path);
                let detail=app.get_web_original_detail();let texts:[&str;7]=[&r.recording_id.to_string(),&r.participant_id.to_string(),&check.source_fingerprint,&check.archive.declared_inventory_fingerprint,&check.archive.catalog_sha256,"Keine Originalübernahme oder Löschung","Keine bestätigte Abdeckung der Web-Medien, Zustellung oder Originalfreigabe"];for text in texts{assert!(detail.contains(text),"{detail}");}
                assert!(detail.contains(if check.source_complete{"vollständig bestätigt"}else{"Teilbestand"}));assert_eq!(files(&source),source_before);assert_eq!(files(&target),target_before);
                match phase{
                    1=>{saved=Some(serde_json::to_value(check).unwrap());app.invoke_check_web_originals();assert!(app.get_busy()&&app.get_web_original_detail().is_empty());phase=2;}
                    2=>{
                        assert_eq!(serde_json::to_value(check).unwrap(),*saved.as_ref().unwrap());copy(&target,&conflict);
                        let marker=conflict.join(&path[0]).join(&path[1]).join("metadata").join(&check.archive.catalog_file);let mut c:serde_json::Value=serde_json::from_slice(&std::fs::read(&marker).unwrap()).unwrap();c["originals"].as_array_mut().unwrap().pop();std::fs::write(marker,serde_json::to_vec(&c).unwrap()).unwrap();
                        {let web=Archive::open(&conflict).unwrap();web.check_web_archive_files(&path,&check.archive.catalog_file,&std::sync::atomic::AtomicBool::new(false),|_|{}).unwrap();}
                        changed=Some(files(&conflict));app.set_export_destination(conflict.to_string_lossy().as_ref().into());app.invoke_check_web_originals();phase=3;
                    }
                    _=>{
                        assert_eq!(serde_json::to_value(check).unwrap(),*saved.as_ref().unwrap());copy(&source,&combined);copy(&target.join(&path[0]),&combined.join(&path[0]));combined_before=Some(files(&combined));
                        app.invoke_choose_archive(combined.to_string_lossy().as_ref().into());phase=5;
                    }
                }
            }
            3 if !s.web_original_check.running&&!s.web_original_check.error.is_empty()=>{
                assert!(s.web_original_check.result.is_none()&&app.get_web_original_detail().is_empty());assert!(s.web_original_check.error.contains("stimmen nicht überein"));assert_eq!(files(&conflict),*changed.as_ref().unwrap());assert_eq!(files(&source),source_before);
                app.set_export_destination(target.to_string_lossy().as_ref().into());app.invoke_check_web_originals();phase=4;
            }
            5 if !s.busy&&s.archive.available&&std::fs::canonicalize(&s.archive.directory).unwrap()==std::fs::canonicalize(&combined).unwrap()=>{
                assert!(s.web_original_check.result.is_none()&&s.web_original_check.status.is_empty()&&app.get_web_original_detail().is_empty());assert_eq!(app.get_export_selected_index(),0);
                app.set_export_selected_index(1);app.set_export_destination(combined.to_string_lossy().as_ref().into());app.invoke_check_web_originals();assert!(app.get_busy());phase=6;
            }
            6 if !s.web_original_check.running&&s.web_original_check.result.is_some()=>{
                let check=s.web_original_check.result.as_ref().unwrap();assert_eq!(serde_json::to_value(check).unwrap(),*saved.as_ref().unwrap());assert_eq!(files(&combined),*combined_before.as_ref().unwrap());assert_eq!(files(&source),source_before);assert_eq!(files(&target),target_before);assert_eq!(files(&conflict),*changed.as_ref().unwrap());
                let result=serde_json::json!({"passed":true,"sourceDirectory":source,"destination":target,"conflictDirectory":conflict,"combinedDirectory":combined,"check":saved.as_ref().unwrap(),"combinedCheck":check,"fullIdentityPathAndScopeRendered":true,"repeatPreservedBytesAndMtime":true,"sourceAndWebBytesAndMtimePreserved":true,"descriptorConflictPreserved":true,"previousResultCleared":true,"recoveredAfterConflict":true,"rootChangeClearedResultAndSelection":true,"combinedBytesAndMtimePreserved":true,"defaultSelectionBlank":true,"synchronousUiBusyGuards":true,"busyObserved":busy_observed});
                std::fs::write(root.join("result.json"),serde_json::to_vec_pretty(&result).unwrap()).unwrap();println!("{result}");slint::quit_event_loop().unwrap();
            }
            _=>{}
        }
    });
    app.run()?;
    timer.stop();
    picker.shutdown();
    drop(owner);
    drop(app);
    let _source = Archive::open(&result_source)?;
    let _web = Archive::open(&result_target)?;
    let _combined = Archive::open(&result_combined)?;
    let _profile = Store::open(profile, locks)?;
    println!("Owned Web original actor joined; source/Web/profile owners released.");
    Ok(())
}
