//! Actual Windows Slint/common-owner proof with a synthetic permission backend.
//! No Apple SDK, microphone, playback, capture, network or actual system prompt.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
use frontend::{
    devices::{Device, Inventory, Kind},
    ios_audio::{Backend, NotStarted, Permission, Snapshot},
};
use localtake_native_core::Lifecycle;
use slint::{ComponentHandle, Model};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
type Reply = Arc<dyn Fn(bool) + Send + Sync>;
#[derive(Clone)]
struct Synthetic {
    state: Rc<RefCell<Snapshot>>,
    reads: Rc<Cell<usize>>,
    queries: Rc<Cell<usize>>,
    calls: Rc<Cell<usize>>,
    fail: Rc<Cell<bool>>,
    replies: Arc<Mutex<Vec<Reply>>>,
}
impl Synthetic {
    fn reply(&self, index: usize, value: bool) {
        let reply = self.replies.lock().unwrap()[index].clone();
        std::thread::spawn(move || reply(value)).join().unwrap();
    }
    fn permission(&self, value: Permission) {
        self.state.borrow_mut().permission = value;
    }
}
impl Backend for Synthetic {
    type KeepAlive = usize;
    fn snapshot(&self) -> Snapshot {
        self.reads.set(self.reads.get() + 1);
        *self.state.borrow()
    }
    fn request(
        &self,
        reply: impl Fn(bool) + Send + Sync + 'static,
    ) -> std::result::Result<usize, NotStarted> {
        self.calls.set(self.calls.get() + 1);
        if self.fail.replace(false) {
            return Err(NotStarted("synthetic request not dispatched"));
        }
        let mut replies = self.replies.lock().unwrap();
        let index = replies.len();
        replies.push(Arc::new(reply));
        Ok(index)
    }
    fn inventory(&self) -> Inventory {
        self.queries.set(self.queries.get() + 1);
        let mut list = Inventory::default();
        for kind in [Kind::Input, Kind::Output] {
            list.push(Device {
                id: format!("synthetic-private-{}", kind.label()),
                label: "Synthetic ÄΩ headset".into(),
                kind,
                is_default: false,
                audio_format: None,
                issue: Some("Passive synthetic route only.".into()),
            })
            .unwrap();
        }
        list.issues
            .push("Synthetic route; no session activation or source.".into());
        list.finish();
        list
    }
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let parent = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("provide own proof parent")?,
    );
    let root = tempfile::Builder::new()
        .prefix("ios-audio-ui-")
        .tempdir_in(parent)?
        .keep();
    let backend = Synthetic {
        state: Rc::new(RefCell::new(Snapshot {
            permission: Permission::Undetermined,
            bundle: true,
            purpose: true,
        })),
        reads: Rc::new(Cell::new(0)),
        queries: Rc::new(Cell::new(0)),
        calls: Rc::new(Cell::new(0)),
        fail: Rc::new(Cell::new(false)),
        replies: Arc::new(Mutex::new(Vec::new())),
    };
    let app = frontend::StudioWindow::new()?;
    let devices = frontend::device_ui::bind(&app);
    let lifecycle = Lifecycle::default();
    let ui =
        frontend::ios_audio::bind_with(&app, devices.clone(), lifecycle.clone(), backend.clone());
    assert_eq!(backend.reads.get(), 0);
    assert_eq!(backend.queries.get(), 0);
    assert_eq!(backend.calls.get(), 0);
    let weak = app.as_weak();
    let timer = slint::Timer::default();
    let started = Instant::now();
    let own_root = root.clone();
    let proof_devices = devices.clone();
    let mut replacement = None;
    let mut phase = 0;
    let mut unchanged_reads = 0;
    timer.start(slint::TimerMode::Repeated,Duration::from_millis(25),move||{
        assert!(started.elapsed()<Duration::from_secs(40),"permission proof phase {phase}");
        let Some(app)=weak.upgrade()else{return;};
        assert_eq!(app.get_source_count(),0);
        assert!(!app.get_microphone_selection_supported()&&!app.get_camera_selection_supported()&&!app.get_output_choice_supported());
        match phase {
            0=>{
                assert!(app.get_devices_supported()&&app.get_microphone_permission_required());
                app.invoke_query_devices();assert_eq!(backend.queries.get(),1);
                assert_eq!(app.get_microphone_labels().row_count(),1);
                assert!(app.get_device_rows().iter().all(|r|!r.contains("synthetic-private-")));
                assert!(!app.get_devices_busy()&&!app.get_microphone_permission_granted());
                for flag in 0..10{
                    app.set_busy(flag==0);app.set_connected(flag==1);app.set_source_choice_locked(flag==2);app.set_devices_busy(flag==3);app.set_export_running(flag==4);app.set_folder_picker_open(flag==5);app.set_document_export_active(flag==6);app.set_camera_permission_pending(flag==7);app.set_microphone_permission_pending(flag==8);
                    if flag==9{lifecycle.suspend();}
                    app.invoke_request_microphone_permission();app.invoke_query_devices();
                    assert_eq!(backend.calls.get(),0);assert_eq!(backend.queries.get(),1);
                }
                lifecycle.resume();app.set_busy(false);app.set_connected(false);app.set_source_choice_locked(false);app.set_devices_busy(false);app.set_export_running(false);app.set_folder_picker_open(false);app.set_document_export_active(false);app.set_camera_permission_pending(false);app.set_microphone_permission_pending(false);
                app.invoke_request_microphone_permission();assert_eq!(backend.calls.get(),1);assert!(app.get_microphone_permission_pending());
                app.invoke_request_microphone_permission();app.invoke_query_devices();assert_eq!(backend.calls.get(),1);assert_eq!(backend.queries.get(),1);
                backend.permission(Permission::Denied);backend.reply(0,true);phase=1;
            }
            1 if !app.get_microphone_permission_pending()=>{
                assert!(!app.get_microphone_permission_granted());assert!(app.get_microphone_permission_status().contains("abgelehnt"));assert_eq!(backend.queries.get(),1);
                unchanged_reads=backend.reads.get();backend.reply(0,true);phase=2;
            }
            2=>{
                assert_eq!(backend.reads.get(),unchanged_reads);
                backend.permission(Permission::Undetermined);app.invoke_refresh_microphone_permission();
                app.invoke_request_microphone_permission();assert_eq!(backend.calls.get(),2);assert!(app.get_microphone_permission_pending());
                backend.reply(0,true);assert!(app.get_microphone_permission_pending());
                backend.permission(Permission::Granted);backend.reply(1,false);phase=3;
            }
            3 if !app.get_microphone_permission_pending()=>{
                assert!(app.get_microphone_permission_granted());assert_eq!(backend.queries.get(),1);assert!(!app.get_microphone_permission_request_visible());
                backend.permission(Permission::Undetermined);app.invoke_refresh_microphone_permission();backend.fail.set(true);app.invoke_request_microphone_permission();
                assert_eq!(backend.calls.get(),3);assert!(!app.get_microphone_permission_pending());assert!(app.get_source_error().contains("not dispatched"));
                app.invoke_request_microphone_permission();assert_eq!(backend.calls.get(),4);assert!(app.get_microphone_permission_pending());
                ui.shutdown();
                let next=frontend::ios_audio::bind_with(&app,proof_devices.clone(),lifecycle.clone(),backend.clone());
                // Model a fresh UI while the old OS-owned question still exists.
                app.set_microphone_permission_pending(false);app.invoke_request_microphone_permission();
                assert_eq!(backend.calls.get(),4);assert!(app.get_microphone_permission_pending());
                unchanged_reads=backend.reads.get();backend.reply(2,true);assert_eq!(backend.reads.get(),unchanged_reads);
                app.invoke_refresh_microphone_permission();assert!(!app.get_microphone_permission_pending());
                app.invoke_request_microphone_permission();assert_eq!(backend.calls.get(),5);assert!(app.get_microphone_permission_pending());
                backend.reply(0,true);assert!(app.get_microphone_permission_pending());
                next.shutdown();unchanged_reads=backend.reads.get();backend.reply(3,false);
                replacement=Some(next);phase=4;
            }
            4=>{
                assert!(replacement.is_some());
                assert_eq!(backend.reads.get(),unchanged_reads);assert_eq!(backend.queries.get(),1);assert_eq!(backend.replies.lock().unwrap().len(),4);
                app.invoke_request_microphone_permission();app.invoke_query_devices();app.invoke_refresh_microphone_permission();
                assert_eq!(backend.calls.get(),5);assert_eq!(backend.reads.get(),unchanged_reads);
                let proof=serde_json::json!({"platformExecuted":"Windows","appleSdkOrSystemPrompt":false,"realSlintCallbacks":true,"noStartupNativeReadsOrRequests":true,"explicitPassiveInventory":true,"admissionGuards":10,"privateUidNotDisplayed":true,"captureOrPlaybackEnabled":false,"callbacksFromJoinedRustThreads":true,"callbackBooleanIgnoredForAuthorization":true,"freshPermissionReRead":true,"noAutomaticRouteQueryAfterReply":true,"duplicateAndOldCallbacksRejected":true,"notStartedReleasesOnlyOwnSlot":true,"retiredUiKeepsProcessQuestionUntilActualReply":true,"lateCallbacksDoNotReadBackend":true,"sourceCount":app.get_source_count(),"syntheticBackendCalls":backend.calls.get(),"syntheticDispatchedQuestions":4,"inventoryCalls":backend.queries.get(),"root":own_root,"captureOrNetwork":false});
                std::fs::write(own_root.join("result.json"),serde_json::to_vec_pretty(&proof).unwrap()).unwrap();println!("{proof}");
                slint::quit_event_loop().unwrap();phase=5;
            }
            _=>{}
        }
    });
    app.run()?;
    timer.stop();
    devices.shutdown();
    devices.join();
    println!("Actual DeviceUi shutdown/join completed; no permission or capture worker detached.");
    Ok(())
}
