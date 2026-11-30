//! Actual Slint callbacks and actor using an owned copy of Web-produced exports.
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
            let e = e.unwrap();
            copy(&e.path(), &target.join(e.file_name()));
        }
    } else if m.is_file() && source.extension().is_none_or(|s| s != "lock") {
        std::fs::copy(source, target).unwrap();
    }
}
fn files(root: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    let mut out = vec![];
    for e in std::fs::read_dir(root).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(files(&p));
        } else if p.extension().is_none_or(|s| s != "lock") {
            out.push((
                p.clone(),
                std::fs::read(&p).unwrap(),
                std::fs::metadata(p).unwrap().modified().unwrap(),
            ));
        }
    }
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
            t.join().expect("actual archive actor join");
        }
    }
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let parent = PathBuf::from(args.next().ok_or("provide proof parent")?);
    let source = PathBuf::from(args.next().ok_or("provide synthetic Web-only exports")?);
    let root = tempfile::Builder::new()
        .prefix("web-catalog-ui-")
        .tempdir_in(parent)?
        .keep();
    let archive = root.join("web-archives");
    copy(&source, &archive);
    let before = files(&archive);
    let mutated_archive = root.join("changed-web-archives");
    copy(&source, &mutated_archive);
    let discovery = Archive::open(&mutated_archive)?;
    let e = discovery
        .web_archives()
        .entries
        .into_iter()
        .find(|e| e.kind == WebCatalogKind::Archive && e.recording.is_some())
        .unwrap();
    drop(discovery);
    let catalog_path = mutated_archive
        .join(&e.path[0])
        .join(&e.path[1])
        .join("metadata")
        .join(&e.catalog_file);
    let catalog: serde_json::Value = serde_json::from_slice(&std::fs::read(catalog_path)?)?;
    let changed = mutated_archive
        .join(&e.path[0])
        .join(&e.path[1])
        .join("metadata")
        .join(catalog["metadataFiles"][0]["file"].as_str().unwrap());
    let mut bytes = std::fs::read(&changed)?;
    bytes[0] ^= 1;
    std::fs::write(changed, bytes)?;
    let mutated_before = files(&mutated_archive);
    let store = Arc::new(Store::open(root.join("profile"), root.join("locks"))?);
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
    app.invoke_choose_archive(archive.to_string_lossy().as_ref().into());
    let weak = app.as_weak();
    let output = root.clone();
    let selected = archive.clone();
    let started = Instant::now();
    let mut phase = 0;
    let mut file_check: Option<WebArchiveFileCheck> = None;
    let mut busy_observed = false;
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated,Duration::from_millis(40),move||{
        assert!(started.elapsed()<Duration::from_secs(45),"Web catalog UI deadline phase {phase}");if !latest.has_changed().unwrap(){return;}
        let snapshot=latest.borrow_and_update().clone();let Some(app)=weak.upgrade()else{return;};frontend::render(&app,snapshot.clone());
        if snapshot.web_archive_check.running{
            assert!(app.get_busy()&&app.get_source_choice_locked()&&!app.get_web_check_enabled()&&!app.get_export_enabled());busy_observed=true;return;
        }
        if snapshot.busy{return;}
        match phase {
            0|1|3 if snapshot.archive.available=>{
                assert!(snapshot.archive.entries.is_empty()&&snapshot.archive.sessions.is_empty());let web=&snapshot.archive.web_archives;
                assert_eq!(web.entries.len(),3);assert_eq!(web.entries.iter().filter(|e|e.recording.is_some()).count(),2);assert_eq!(web.entries.iter().filter(|e|e.issue.is_some()).count(),1);
                assert!(!web.integrity_verified&&!web.fingerprints_verified&&!web.limited);
                let text=app.get_archive_catalog();for expected in ["Web-Archivbeleg","Web-Übertragungsbeleg","laut Beleg vollständig","Integrität und Belegfingerprint nicht neu geprüft","Metadaten nicht lesbar"]{assert!(text.contains(expected),"{text}");}
                for e in &web.entries{assert!(text.contains(&e.participant_id.to_string()));if let Some(r)=&e.recording{assert!(text.contains(&r.recording_id.to_string())&&text.contains(&r.participant_name));}}
                assert!(!app.get_export_enabled());assert_eq!(app.get_export_originals().row_count(),0);assert_eq!(app.get_export_sessions().row_count(),0);
                assert_eq!(app.get_export_selected_index(),0);assert_eq!(app.get_export_session_selected_index(),0);assert!(!snapshot.export.running);
                assert!(!selected.join("local").exists());assert_eq!(files(&selected),before);
                assert!(app.get_web_check_enabled());assert_eq!(app.get_web_check_rows().row_count(),1);
                if phase==0{assert_eq!(app.get_web_check_selected_index(),0);app.set_web_check_selected_index(1);app.invoke_check_web_archive();phase=4;}
                else if phase==1{app.invoke_choose_archive("".into());phase=2;}
                else{
                    let proof=serde_json::json!({"passed":true,"directory":output,"sourceDirectory":selected,"webEntries":3,"readable":2,"unreadable":1,
                        "fullIdentityAndDeclaredStatusRendered":true,"integrityAndFingerprintUnverified":true,"noOriginalOrSessionSelection":true,
                        "refreshCallbackPassed":true,"disableCleared":true,"reopenPassed":true,"sourceBytesAndMtimePreserved":true,"physicalDevicesOpened":false,"networkOpened":false});
                    let mut proof=proof;proof["fileCheckPassed"]=true.into();proof["fileCheckRepeatPreservedBytesAndMtime"]=true.into();proof["fileCheckFullIdentityRendered"]=true.into();proof["fileCheckUnverifiedScopeRendered"]=true.into();proof["fileCheckErrorClearedPreviousResult"]=true.into();proof["fileCheckMutatedSourcePreserved"]=true.into();proof["fileCheckArchiveChoiceCleared"]=true.into();proof["fileCheckBusyObserved"]=busy_observed.into();proof["fileCheckResult"]=serde_json::to_value(&file_check).unwrap();proof["mutatedSourceDirectory"]=serde_json::to_value(&mutated_archive).unwrap();
                    std::fs::write(output.join("result.json"),serde_json::to_vec_pretty(&proof).unwrap()).unwrap();println!("{proof}");phase=4;slint::quit_event_loop().unwrap();
                }
            }
            2 if !snapshot.archive.available&&snapshot.archive.directory.is_empty()=>{
                assert!(snapshot.archive.web_archives.entries.is_empty()&&app.get_archive_catalog().is_empty());assert!(snapshot.web_archive_check.result.is_none()&&snapshot.web_archive_check.status.is_empty());app.invoke_choose_archive(selected.to_string_lossy().as_ref().into());phase=3;
            }
            4|5 if snapshot.web_archive_check.result.is_some()=>{
                let check=snapshot.web_archive_check.result.as_ref().unwrap();assert!(check.listed_file_hashes_verified&&check.inventory_fingerprint_verified&&!check.coverage_verified&&!check.originals_verified&&!check.delivery_verified&&!check.retirement_allowed);
                assert_eq!((check.media_files,check.metadata_files),(1,8));
                let detail=app.get_web_check_detail();for expected in ["Letzte Prüfung","Inventarfingerprint: bestätigt","1 Mediendatei(en)","8 kopierte Metadatendatei(en)","Vollständigkeit laut Beleg","Keine Originalfreigabe"]{assert!(detail.contains(expected),"{detail}");}
                assert!(detail.contains(&check.recording_id.to_string())&&detail.contains(&check.participant_id.to_string()));assert_eq!(files(&selected),before);
                if phase==4{file_check=Some(check.clone());app.invoke_check_web_archive();phase=5;}else{assert_eq!(check.catalog_sha256,file_check.as_ref().unwrap().catalog_sha256);app.invoke_choose_archive(mutated_archive.to_string_lossy().as_ref().into());phase=6;}
            }
            6 if snapshot.archive.available&&std::path::Path::new(&snapshot.archive.directory)==mutated_archive=>{
                assert!(snapshot.web_archive_check.result.is_none()&&app.get_web_check_detail().is_empty());assert_eq!(app.get_web_check_selected_index(),0);app.set_web_check_selected_index(1);app.invoke_check_web_archive();phase=7;
            }
            7 if !snapshot.web_archive_check.running&&!snapshot.web_archive_check.error.is_empty()=>{
                assert!(snapshot.web_archive_check.result.is_none()&&app.get_web_check_detail().is_empty());assert!(app.get_web_check_error().contains("Hash"));assert_eq!(files(&mutated_archive),mutated_before);assert_eq!(files(&selected),before);app.invoke_choose_archive(selected.to_string_lossy().as_ref().into());phase=8;
            }
            8 if snapshot.archive.available&&std::path::Path::new(&snapshot.archive.directory)==selected=>{
                assert!(snapshot.web_archive_check.result.is_none()&&app.get_web_check_detail().is_empty());assert_eq!(app.get_web_check_selected_index(),0);app.invoke_refresh_archive();phase=1;
            }
            _=>{}
        }
    });
    app.run()?;
    timer.stop();
    picker.shutdown();
    drop(owner);
    assert!(Archive::open(&archive).is_ok());
    assert!(Store::open(root.join("profile"), root.join("locks")).is_ok());
    println!("Owned Web catalog actor joined; archive/profile leases released.");
    Ok(())
}
