//! Actual Slint callback -> room actor -> shared owned Web publication worker.
//! Private synthetic copies only, no sensors, native picker or network.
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
            let e = e.unwrap();
            copy(&e.path(), &target.join(e.file_name()));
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
                walk(root, &p, out)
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
struct Owner {
    sender: tokio::sync::mpsc::Sender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.sender.blocking_send(Command::Shutdown);
        if let Some(t) = self.thread.take() {
            t.join().expect("actual Web publication actor join");
        }
    }
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let parent = PathBuf::from(args.next().ok_or("provide proof parent")?);
    let fixture = PathBuf::from(args.next().ok_or("provide private synthetic originals")?);
    let root = tempfile::Builder::new()
        .prefix("web-publish-ui-")
        .tempdir_in(parent)?
        .keep();
    let source = root.join("source");
    copy(&fixture, &source);
    let target = root.join("web-output");
    std::fs::create_dir(&target)?;
    let conflict = root.join("changed-web-output");
    let a = Archive::open(&source)?;
    let entries = a.catalog()?;
    assert_eq!(entries.len(), 1);
    let r = entries[0].recording.clone().unwrap();
    let expected_path = web_archive_path(&r)?;
    let complete = a.scan(r.recording_id, r.participant_id)?.complete;
    drop(a);
    let before = files(&source);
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
            .block_on(localtake_native_core::run(store, commands, state));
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
    let result_source = source.clone();
    let mut phase = 0;
    let mut saved = None;
    let mut saved_files = None;
    let mut changed_files = None;
    let mut busy_observed = false;
    timer.start(slint::TimerMode::Repeated,Duration::from_millis(40),move||{
        assert!(started.elapsed()<Duration::from_secs(90),"Web publication UI deadline phase {phase}");let Some(app)=weak.upgrade()else{return};
        if !latest.has_changed().unwrap_or(false){return;}let s=latest.borrow_and_update().clone();frontend::render(&app,s.clone());assert!(!s.session_open&&!s.connected);
        if s.export.running{busy_observed=true;assert!(app.get_busy()&&!app.get_export_enabled()&&app.get_source_choice_locked());}
        match phase{
            0 if s.archive.available&&!s.busy=>{
                assert_eq!(app.get_export_originals().row_count(),1);assert_eq!(app.get_export_selected_index(),0);
                app.set_export_destination(target.to_string_lossy().as_ref().into());app.invoke_export_web_archive();assert!(!app.get_busy());
                let row=app.get_export_originals().row_data(0).unwrap();assert_eq!(row.recording_key.as_str(),r.recording_id.to_string());assert_eq!(row.participant_key.as_str(),r.participant_id.to_string());assert_eq!(row.web_path.as_str(),expected_path.join("/"));
                app.set_export_selected_index(1);app.invoke_export_web_archive();assert!(app.get_busy());app.invoke_export_audio();app.invoke_export_web_archive();app.invoke_refresh_archive();phase=1;
            }
            1|2|4 if !s.export.running&&!s.export.output_directory.is_empty()=>{
                assert_eq!(s.export.kind,ExportKind::WebArchive);assert_eq!((s.export.recording_id,s.export.participant_id),(Some(r.recording_id),Some(r.participant_id)));assert!(s.export.error.is_empty()&&s.error.is_empty()&&!app.get_busy());
                let a=Archive::open(&target).unwrap();let check=a.check_web_archive_files(&expected_path,&format!("{}.archive.json",r.participant_id),&std::sync::atomic::AtomicBool::new(false),|_|{}).unwrap();
                assert!(check.inventory_fingerprint_verified&&check.listed_file_hashes_verified);assert!(!check.coverage_verified&&!check.originals_verified&&!check.delivery_verified&&!check.retirement_allowed);assert_eq!(check.declared_complete,complete);
                let detail=app.get_export_detail();for text in["Sitzungszugehörigkeit nicht bestätigt","Inventarfingerprint und gelistete Ausgabedateien geprüft","Keine bestätigte Medienabdeckung, Zustellung oder Originalfreigabe",&r.recording_id.to_string(),&r.participant_id.to_string(),&check.catalog_sha256,&check.declared_inventory_fingerprint]{assert!(detail.contains(text),"{detail}");}
                assert!(detail.contains(if complete{"vollständig bestätigt"}else{"Teilbestand"}));
                assert_eq!(PathBuf::from(s.export.output_directory),std::fs::canonicalize(target.join(&expected_path[0]).join(&expected_path[1])).unwrap());drop(a);
                match phase{
                    1=>{saved=Some(serde_json::to_value(&check).unwrap());saved_files=Some(files(&target));app.invoke_export_web_archive();phase=2;}
                    2=>{
                        assert_eq!(files(&target),*saved_files.as_ref().unwrap());assert_eq!(serde_json::to_value(&check).unwrap(),*saved.as_ref().unwrap());
                        copy(&target,&conflict);let c:serde_json::Value=serde_json::from_slice(&std::fs::read(conflict.join(&expected_path[0]).join(&expected_path[1]).join("metadata").join(&check.catalog_file)).unwrap()).unwrap();let file=conflict.join(&expected_path[0]).join(&expected_path[1]).join("metadata").join(c["metadataFiles"][1]["file"].as_str().unwrap());let mut bytes=std::fs::read(&file).unwrap();bytes[0]^=1;std::fs::write(file,bytes).unwrap();changed_files=Some(files(&conflict));
                        app.set_export_destination(conflict.to_string_lossy().as_ref().into());app.invoke_export_web_archive();phase=3;
                    }
                    _=>{
                        assert_eq!(serde_json::to_value(&check).unwrap(),*saved.as_ref().unwrap());assert_eq!(files(&target),*saved_files.as_ref().unwrap());assert_eq!(files(&result_source),before);
                        let result=serde_json::json!({"passed":true,"sourceDirectory":result_source,"destination":target,"conflictDirectory":conflict,"check":check,"sourceComplete":complete,"fullIdentityAndScopeRendered":true,"repeatPreservedBytesAndMtime":true,"sourceBytesAndMtimePreserved":true,"changedMetadataPreserved":true,"previousResultCleared":true,"recoveredAfterConflict":true,"busyObserved":busy_observed,"synchronousUiBusyGuards":true,"defaultSelectionBlank":true});
                        std::fs::write(output.join("result.json"),serde_json::to_vec_pretty(&result).unwrap()).unwrap();println!("{result}");slint::quit_event_loop().unwrap();
                    }
                }
            }
            3 if !s.export.running&&!s.export.error.is_empty()=>{
                assert!(s.export.error.contains("Exportkonflikt")&&s.export.detail.is_empty()&&s.export.output_directory.is_empty());assert!(app.get_export_detail().is_empty()&&app.get_export_output_directory().is_empty());assert_eq!(files(&conflict),*changed_files.as_ref().unwrap());assert_eq!(files(&result_source),before);
                app.set_export_destination(target.to_string_lossy().as_ref().into());app.invoke_export_web_archive();phase=4;
            }
            _=>{}
        }
    });
    app.run()?;
    timer.stop();
    picker.shutdown();
    drop(owner);
    drop(app);
    let _archive = Archive::open(&source)?;
    let _profile = Store::open(&profile, &locks)?;
    println!("Owned Web publication actor joined; source/profile owners released.");
    Ok(())
}
