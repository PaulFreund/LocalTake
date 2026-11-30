//! Real Slint callbacks; synthetic permission, inventory and source owner.
//! No Apple SDK, audio session, microphone, output, Core room or network.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
use frontend::{
    devices::{Device, Inventory, Kind},
    ios_audio::{
        self, Backend, NotStarted, Permission, Snapshot,
        selection::{self, Owner},
    },
    source_choices::Selection,
};
use localtake_native_core::Lifecycle;
use slint::{ComponentHandle, Model};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Default)]
struct PermissionSource {
    granted: Rc<Cell<bool>>,
    reads: Rc<Cell<usize>>,
    active: Rc<Cell<usize>>,
    passive: Rc<Cell<usize>>,
    mode: Rc<Cell<u8>>,
    hook: Rc<RefCell<Option<Box<dyn Fn()>>>>,
}
fn inputs() -> Inventory {
    Inventory {
        devices: (0..2)
            .map(|n| Device {
                id: format!("synthetic-private-input-{n}"),
                label: format!("Synthetic input {n}"),
                kind: Kind::Input,
                is_default: false,
                audio_format: None,
                issue: None,
            })
            .collect(),
        issues: vec![],
    }
}
impl Backend for PermissionSource {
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
        panic!("no permission dialog");
    }
    fn inventory(&self) -> Inventory {
        self.passive.set(self.passive.get() + 1);
        inputs()
    }
    fn active_inputs(&self, life: Lifecycle) -> Inventory {
        self.active.set(self.active.get() + 1);
        if let Some(hook) = self.hook.borrow_mut().take() {
            hook();
        }
        match self.mode.get() {
            1 => return Inventory::failure("synthetic probe rollback failed"),
            2 => {
                life.suspend();
                life.resume();
            }
            3 => self.granted.set(false),
            _ => {}
        }
        inputs()
    }
}
#[derive(Default)]
struct SyntheticOwner {
    selection: Selection,
    calls: RefCell<Vec<String>>,
    pending: Cell<bool>,
    hook: RefCell<Option<Box<dyn Fn()>>>,
}
impl Owner for SyntheticOwner {
    fn choose(&self, selection: &Selection, uid: String, label: String) -> Result<(), String> {
        assert!(selection.try_lock().is_ok());
        assert!(!self.pending.get());
        self.calls.borrow_mut().push(format!("choose:{uid}"));
        selection.lock().unwrap().add(Kind::Input, uid, label)?;
        let hook = self.hook.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }
        Ok(())
    }
    fn revoke(&self) {
        assert!(self.selection.try_lock().is_ok());
        self.calls.borrow_mut().push("revoke".into());
    }
    fn retire(&self) -> Result<(), String> {
        assert!(self.selection.try_lock().is_ok());
        self.calls.borrow_mut().push("retire".into());
        if self.pending.get() {
            Err("synthetic original owner pending".into())
        } else {
            Ok(())
        }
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
        .prefix("ios-choice-ui-")
        .tempdir_in(parent)?
        .keep();
    let app = frontend::StudioWindow::new()?;
    let owner = Rc::new(SyntheticOwner::default());
    let devices = frontend::device_ui::bind_with_selection(&app, owner.selection.clone());
    let backend = PermissionSource::default();
    let life = Lifecycle::default();
    let sources = selection::Choices::new(owner.selection.clone(), owner.clone(), life.clone());
    let ui = ios_audio::bind_sources_with(
        &app,
        devices.clone(),
        life.clone(),
        backend.clone(),
        sources.clone(),
    );
    assert_eq!(backend.reads.get(), 0);
    assert!(owner.calls.borrow().is_empty());
    let weak = app.as_weak();
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::SingleShot,Duration::from_millis(25),move || {
        let app=weak.upgrade().unwrap();
        app.invoke_authorize_microphone(0);assert_eq!(app.get_source_count(),0);
        backend.granted.set(true);app.invoke_refresh_microphone_permission();
        app.invoke_query_devices();assert_eq!(backend.passive.get(),1);
        assert_eq!(app.get_microphone_labels().row_count(),2);
        assert!(!app.get_microphone_selection_supported());
        app.invoke_authorize_microphone(0);assert_eq!(app.get_source_count(),0);
        app.invoke_query_active_inputs();assert_eq!(backend.active.get(),1);
        assert!(app.get_microphone_selection_supported());
        for flag in 0..11 {
            flags(&app,Some(flag));if flag==9 { life.suspend(); }
            let calls=owner.calls.borrow().len();
            app.invoke_authorize_microphone(1);assert_eq!(owner.calls.borrow().len(),calls,"choose guard {flag}");
            life.resume();flags(&app,None);
        }
        // The short suspend above requires a new active query, even after resume.
        app.invoke_authorize_microphone(1);assert_eq!(app.get_source_count(),0);
        app.invoke_query_active_inputs();app.invoke_authorize_microphone(1);
        assert_eq!(app.get_source_count(),1);
        assert!(owner.calls.borrow().last().unwrap().ends_with("private-input-1"));
        assert!(app.get_selected_sources().iter().all(|s| !s.contains("private-input")));
        app.invoke_replace_microphone(0,0);assert_eq!(app.get_source_count(),1);
        assert!(owner.calls.borrow().last().unwrap().ends_with("private-input-0"));
        app.invoke_remove_source(0);assert_eq!(app.get_source_count(),0);
        app.invoke_authorize_microphone(0);assert_eq!(app.get_source_count(),1);
        owner.pending.set(true);let before=owner.calls.borrow().iter().filter(|c|c.starts_with("choose:")).count();
        app.invoke_replace_microphone(0,1);assert_eq!(app.get_source_count(),0);
        assert!(app.get_source_error().contains("pending"));
        app.invoke_authorize_microphone(1);
        assert_eq!(owner.calls.borrow().iter().filter(|c|c.starts_with("choose:")).count(),before);
        app.invoke_query_active_inputs();assert!(!app.get_microphone_selection_supported());
        assert_eq!(app.get_microphone_labels().row_count(),0);
        owner.pending.set(false);app.invoke_query_active_inputs();app.invoke_authorize_microphone(1);
        assert_eq!(app.get_source_count(),1);
        backend.granted.set(false);let retired=owner.calls.borrow().iter().filter(|s|*s=="retire").count();
        app.invoke_refresh_microphone_permission();assert_eq!(app.get_source_count(),0);
        assert_eq!(owner.calls.borrow().iter().filter(|s|*s=="retire").count(),retired,"permission loss is Rust-only cancellation");
        assert!(!app.get_microphone_selection_supported());
        backend.granted.set(true);app.invoke_refresh_microphone_permission();
        app.invoke_authorize_microphone(1);assert_eq!(app.get_source_count(),0);
        app.invoke_query_active_inputs();
        let nested=app.as_weak();*owner.hook.borrow_mut()=Some(Box::new(move || nested.upgrade().unwrap().invoke_authorize_microphone(0)));
        app.invoke_authorize_microphone(1);assert_eq!(app.get_source_count(),1);
        app.invoke_revoke_sources();assert_eq!(app.get_source_count(),0);
        assert!(!app.get_microphone_selection_supported());
        app.invoke_query_active_inputs();let permission=backend.granted.clone();
        *owner.hook.borrow_mut()=Some(Box::new(move || permission.set(false)));
        app.invoke_authorize_microphone(0);assert_eq!(app.get_source_count(),0);
        assert!(!app.get_microphone_selection_supported());
        backend.granted.set(true);app.invoke_refresh_microphone_permission();
        for mode in [1,2,3] {
            backend.mode.set(mode);app.invoke_query_active_inputs();
            assert!(!app.get_microphone_selection_supported());
            assert_eq!(app.get_microphone_labels().row_count(),0);
            backend.granted.set(true);app.invoke_refresh_microphone_permission();
        }
        backend.mode.set(0);app.invoke_query_active_inputs();
        let closing=Rc::downgrade(&ui);*backend.hook.borrow_mut()=Some(Box::new(move || closing.upgrade().unwrap().shutdown()));
        app.invoke_query_active_inputs();assert_eq!(app.get_microphone_labels().row_count(),0);
        let reads=backend.reads.get();let active=backend.active.get();
        app.invoke_authorize_microphone(0);app.invoke_query_active_inputs();app.invoke_query_devices();
        app.invoke_refresh_microphone_permission();assert_eq!(backend.reads.get(),reads);assert_eq!(backend.active.get(),active);
        assert_eq!(app.get_source_count(),0);
        let proof=serde_json::json!({"platformExecuted":"Windows","realSlintCallbacks":true,"syntheticSourceOwner":true,"noStartupReadOrOwnerCall":true,"passiveListCannotSelect":true,"elevenIdleGuards":true,"exactActiveUidOrder":true,"privateUidNotDisplayed":true,"replaceAndRemoveRetireOutsideMutex":true,"pendingOwnerPreventsInstall":true,"permissionLossRevokesWithoutNativeTeardown":true,"freshProbeAfterResumeOrPermissionRecovery":true,"reentrantChooseRejected":true,"permissionLostDuringChooseDiscarded":true,"failedInterruptedOrRevokedQueryDiscarded":true,"shutdownDuringQueryAndNoFurtherReads":true,"activeQueries":active,"sourceCount":app.get_source_count(),"appleSdkOrCaptureOrNetwork":false,"root":root});
        std::fs::write(root.join("result.json"),serde_json::to_vec_pretty(&proof).unwrap()).unwrap();
        println!("{proof}");slint::quit_event_loop().unwrap();
    });
    app.run()?;
    timer.stop();
    devices.shutdown();
    devices.join();
    println!("Actual DeviceUi shutdown/join completed; no capture or detached worker.");
    Ok(())
}
