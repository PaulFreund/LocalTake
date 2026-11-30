//! Actual Windows Slint callbacks with synthetic active-input metadata only.
//! No Apple SDK, native session, microphone, output, Core room or network.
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
    time::Duration,
};

#[derive(Clone)]
struct Synthetic {
    granted: Rc<Cell<bool>>,
    reads: Rc<Cell<usize>>,
    passive: Rc<Cell<usize>>,
    active: Rc<Cell<usize>>,
    mode: Rc<Cell<u8>>,
    hook: Rc<RefCell<Option<Box<dyn Fn()>>>>,
}
impl Backend for Synthetic {
    type KeepAlive = ();
    fn snapshot(&self) -> Snapshot {
        self.reads.set(self.reads.get() + 1);
        Snapshot {
            bundle: true,
            purpose: true,
            permission: if self.granted.get() {
                Permission::Granted
            } else {
                Permission::Denied
            },
        }
    }
    fn request(&self, _: impl Fn(bool) + Send + Sync + 'static) -> Result<(), NotStarted> {
        panic!("no system permission request");
    }
    fn inventory(&self) -> Inventory {
        self.passive.set(self.passive.get() + 1);
        Inventory::failure("Synthetic passive metadata; no session activation.")
    }
    fn active_inputs(&self, lifecycle: Lifecycle) -> Inventory {
        self.active.set(self.active.get() + 1);
        let hook = self.hook.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }
        match self.mode.get() {
            1 => return Inventory::failure("Synthetic session cleanup failed; no ports."),
            2 => {
                lifecycle.suspend();
                lifecycle.resume();
            }
            3 => self.granted.set(false),
            4 => return Inventory::failure("Synthetic empty active input list."),
            _ => {}
        }
        let mut list = Inventory::default();
        for n in 0..2 {
            list.push(Device {
                id: format!("synthetic-private-active-{n}"),
                label: format!("Synthetic microphone {n}"),
                kind: Kind::Input,
                is_default: false,
                audio_format: None,
                issue: Some("Synthetic input metadata; no format or capture.".into()),
            })
            .unwrap();
        }
        list.issues
            .push("Synthetic short session transaction completed and released.".into());
        list.finish();
        list
    }
}
fn flags(app: &frontend::StudioWindow, flag: Option<usize>) {
    app.set_busy(flag == Some(0));
    app.set_connected(flag == Some(1));
    app.set_source_choice_locked(flag == Some(2));
    app.set_devices_busy(flag == Some(3));
    app.set_export_running(flag == Some(4));
    app.set_folder_picker_open(flag == Some(5));
    app.set_document_export_active(flag == Some(6));
    app.set_camera_permission_pending(flag == Some(7));
    app.set_microphone_permission_pending(flag == Some(8));
    app.set_screen_handover_pending(flag == Some(10));
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let parent = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("provide own proof parent")?,
    );
    let root = tempfile::Builder::new()
        .prefix("ios-inputs-ui-")
        .tempdir_in(parent)?
        .keep();
    let backend = Synthetic {
        granted: Rc::new(Cell::new(false)),
        reads: Rc::new(Cell::new(0)),
        passive: Rc::new(Cell::new(0)),
        active: Rc::new(Cell::new(0)),
        mode: Rc::new(Cell::new(0)),
        hook: Rc::new(RefCell::new(None)),
    };
    let app = frontend::StudioWindow::new()?;
    let devices = frontend::device_ui::bind(&app);
    let lifecycle = Lifecycle::default();
    let ui =
        frontend::ios_audio::bind_with(&app, devices.clone(), lifecycle.clone(), backend.clone());
    assert_eq!(backend.reads.get(), 0);
    assert_eq!(backend.active.get(), 0);
    assert_eq!(backend.passive.get(), 0);
    let weak = app.as_weak();
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::SingleShot, Duration::from_millis(25), move || {
        let app = weak.upgrade().unwrap();
        assert!(app.get_active_input_query_supported());
        app.invoke_query_devices(); assert_eq!(backend.passive.get(), 1); assert_eq!(backend.active.get(), 0);
        app.invoke_query_active_inputs(); assert_eq!(backend.active.get(), 0);
        assert!(app.get_source_error().contains("Zuerst"));
        backend.granted.set(true); app.invoke_refresh_microphone_permission();
        for flag in 0..11 {
            flags(&app, Some(flag));
            if flag == 9 { lifecycle.suspend(); }
            app.invoke_query_active_inputs(); assert_eq!(backend.active.get(), 0, "guard {flag}");
            lifecycle.resume(); flags(&app, None);
        }
        app.invoke_query_active_inputs(); assert_eq!(backend.active.get(), 1);
        assert_eq!(app.get_microphone_labels().row_count(), 2);
        assert!(app.get_device_rows().iter().all(|r| !r.contains("synthetic-private-active-")));
        assert!(!app.get_devices_busy() && !app.get_microphone_selection_supported());
        backend.mode.set(4); app.invoke_query_active_inputs(); assert_eq!(backend.active.get(), 2);
        assert_eq!(app.get_microphone_labels().row_count(), 0);
        backend.mode.set(1); app.invoke_query_active_inputs(); assert_eq!(backend.active.get(), 3);
        assert_eq!(app.get_microphone_labels().row_count(), 0);
        assert!(app.get_device_rows().iter().any(|r| r.contains("cleanup failed")));
        backend.mode.set(3); app.invoke_query_active_inputs(); assert_eq!(backend.active.get(), 4);
        assert_eq!(app.get_microphone_labels().row_count(), 0);
        assert!(!app.get_microphone_permission_granted());
        backend.granted.set(true); app.invoke_refresh_microphone_permission();
        backend.mode.set(2); app.invoke_query_active_inputs(); assert_eq!(backend.active.get(), 5);
        assert_eq!(app.get_microphone_labels().row_count(), 0);
        assert!(app.get_device_rows().iter().any(|r| r.contains("unterbrochen")));
        backend.mode.set(0);
        let nested = app.as_weak();
        *backend.hook.borrow_mut() = Some(Box::new(move || nested.upgrade().unwrap().invoke_query_active_inputs()));
        app.invoke_query_active_inputs(); assert_eq!(backend.active.get(), 6);
        assert_eq!(app.get_microphone_labels().row_count(), 2);
        let closing = Rc::downgrade(&ui);
        *backend.hook.borrow_mut() = Some(Box::new(move || closing.upgrade().unwrap().shutdown()));
        app.invoke_query_active_inputs(); assert_eq!(backend.active.get(), 7);
        assert_eq!(app.get_microphone_labels().row_count(), 0);
        let reads = backend.reads.get();
        app.invoke_query_active_inputs(); app.invoke_query_devices(); app.invoke_refresh_microphone_permission();
        assert_eq!(backend.active.get(), 7); assert_eq!(backend.reads.get(), reads);
        assert_eq!(app.get_source_count(), 0);
        let proof = serde_json::json!({"platformExecuted":"Windows","realSlintCallbacks":true,"appleSdkOrNativeSession":false,"noStartupQueryOrActivation":true,"explicitActiveInputQuery":true,"admissionGuards":11,"passiveQueries":backend.passive.get(),"activeQueries":backend.active.get(),"privateUidNotDisplayed":true,"noFormatOrDefaultClaim":true,"emptyAndFailedQueriesClearOldPorts":true,"permissionLostDuringQueryDiscarded":true,"shortSuspendResumeDiscardsResult":true,"reentrantQueryRejected":true,"shutdownDuringQueryDiscardsResult":true,"sourceCount":app.get_source_count(),"captureOrNetwork":false,"root":root});
        std::fs::write(root.join("result.json"), serde_json::to_vec_pretty(&proof).unwrap()).unwrap();
        println!("{proof}"); slint::quit_event_loop().unwrap();
    });
    app.run()?;
    timer.stop();
    devices.shutdown();
    devices.join();
    println!(
        "Actual DeviceUi shutdown/join completed; no active session or source worker detached."
    );
    Ok(())
}
