//! Portable production close owner in a real Windows Slint event loop.
//! Held real session threads and synthetic document presenter; no Apple claim.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
use frontend::{
    ios_documents::{Completion, Outcome, Presenter},
    session_close::SessionClose,
};
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

struct Picker {
    pending: RefCell<Option<Completion>>,
    last: RefCell<Option<Completion>>,
    synchronous: bool,
    cancels: Cell<u32>,
}
impl Picker {
    fn finish(&self) {
        let done = self.pending.borrow_mut().take().unwrap();
        done(Outcome::Cancelled);
    }
}
impl Presenter for Picker {
    fn present(&self, _: &slint::Window, _: &Path, done: Completion) -> Result<(), ()> {
        assert!(self.pending.borrow().is_none());
        *self.last.borrow_mut() = Some(done.clone());
        *self.pending.borrow_mut() = Some(done);
        Ok(())
    }
    fn cancel(&self) {
        self.cancels.set(self.cancels.get() + 1);
        if self.synchronous {
            self.finish();
        }
    }
}
fn blocked(
    app: &frontend::StudioWindow,
    receiver: &mut tokio::sync::mpsc::Receiver<localtake_native_core::Command>,
) {
    assert!(app.get_application_closing() && app.get_busy());
    frontend::render(app, localtake_native_core::Snapshot::default());
    assert!(app.get_application_closing() && app.get_busy());
    assert!(app.get_status().contains("beendet"));
    app.invoke_disconnect_room();
    app.invoke_reconnect_room();
    app.invoke_prepare_recording();
    assert!(matches!(
        receiver.try_recv(),
        Err(tokio::sync::mpsc::error::TryRecvError::Empty)
    ));
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let parent = PathBuf::from(args.next().ok_or("own proof parent required")?);
    let mode = args
        .next()
        .ok_or("scenario required")?
        .into_string()
        .map_err(|_| "scenario encoding")?;
    assert!(
        [
            "worker-first",
            "picker-first",
            "sync-cancel",
            "retirement-held",
            "worker-error",
            "early-close",
            "unexpected-exit",
            "reentrant-close"
        ]
        .contains(&mode.as_str())
    );
    let root = tempfile::Builder::new()
        .prefix("ios-close-ui-")
        .tempdir_in(parent)?
        .keep();
    println!(
        "{}",
        serde_json::json!({"proofStarted":true,"root":root,"scenario":mode})
    );
    let exports = root.join("exports");
    fs::create_dir(&exports)?;
    let exports = fs::canonicalize(exports)?;
    let output = exports.join("completed");
    fs::create_dir(&output)?;
    let source = output.join("synthetic-export.wav");
    let bytes = b"owned synthetic completed export, no captured samples";
    fs::write(&source, bytes)?;
    let app = frontend::StudioWindow::new()?;
    let (commands, receiver) = tokio::sync::mpsc::channel(16);
    let mut receiver = receiver;
    let folder = frontend::bind(&app, commands);
    let picker = Rc::new(Picker {
        pending: RefCell::default(),
        last: RefCell::default(),
        synchronous: mode == "sync-cancel",
        cancels: Cell::new(0),
    });
    let documents = frontend::ios_documents::bind_with(
        &app,
        folder.clone(),
        localtake_native_core::Lifecycle::default(),
        picker.clone(),
    );
    app.set_private_export_directory(exports.to_string_lossy().as_ref().into());
    app.set_export_output_directory(output.to_string_lossy().as_ref().into());
    app.invoke_refresh_export_documents();
    app.set_document_file_index(1);
    app.invoke_save_export_document();
    assert!(app.get_document_export_active());
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let main = std::thread::current().id();
    let retirement_allowed = Rc::new(Cell::new(mode != "retirement-held"));
    let retired = Rc::new(Cell::new(0u32));
    let reenter = Rc::new(RefCell::new(std::rc::Weak::<frontend::ios_close::Ui>::new()));
    let reentries = Rc::new(Cell::new(0u32));
    let (nested, nested_count, reentrant) = (
        reenter.clone(),
        reentries.clone(),
        mode == "reentrant-close",
    );
    let (allowed, count) = (retirement_allowed.clone(), retired.clone());
    let session = Rc::new(RefCell::new(SessionClose::new(stop, move || {
        assert_eq!(std::thread::current().id(), main);
        if !allowed.get() {
            return Err("Synthetic main-thread retirement held".into());
        }
        if reentrant {
            nested_count.set(nested_count.get() + 1);
            nested.borrow().upgrade().unwrap().request_close();
        }
        count.set(count.get() + 1);
        Ok(())
    })));
    let ui = frontend::ios_close::bind(&app, session.clone(), documents.clone());
    *reenter.borrow_mut() = Rc::downgrade(&ui);
    let stop_seen = Arc::new(AtomicBool::new(false));
    let exited = Arc::new(AtomicBool::new(false));
    let (ack, main_cleanup) = mpsc::channel();
    // Dropping the sender on a proof failure still releases its own held worker.
    let ack = Rc::new(RefCell::new(Some(ack)));
    let (stopped_flag, exited_flag, failed) =
        (stop_seen.clone(), exited.clone(), mode == "worker-error");
    let worker = std::thread::spawn(move || {
        let _ = stopped.blocking_recv();
        stopped_flag.store(true, Ordering::Release);
        let _ = main_cleanup.recv();
        exited_flag.store(true, Ordering::Release);
        if failed {
            Err(std::io::Error::other("synthetic joined session failure"))
        } else {
            Ok(())
        }
    });
    let worker = Rc::new(RefCell::new(Some(worker)));
    if mode != "early-close" {
        session
            .borrow_mut()
            .attach(worker.borrow_mut().take().unwrap());
    }
    let observed_wait = Rc::new(Cell::new(false));
    let observed_retirement_wait = Rc::new(Cell::new(false));
    let timer = slint::Timer::default();
    let (
        owner,
        doc,
        presented,
        close,
        worker_slot,
        stopped_flag,
        ack_slot,
        allowed,
        waited,
        retirement_waited,
    ) = (
        ui.clone(),
        documents.clone(),
        picker.clone(),
        session.clone(),
        worker.clone(),
        stop_seen.clone(),
        ack.clone(),
        retirement_allowed.clone(),
        observed_wait.clone(),
        observed_retirement_wait.clone(),
    );
    let weak = app.as_weak();
    let scenario = mode.clone();
    let started = Instant::now();
    let mut phase = 0;
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(10),
        move || {
            assert!(
                started.elapsed() < Duration::from_secs(15),
                "close scenario deadline: {scenario}/{phase}"
            );
            let app = weak.upgrade().unwrap();
            if phase == 0 {
                if scenario == "unexpected-exit" {
                    slint::quit_event_loop().unwrap();
                    phase = 99;
                    return;
                }
                folder.shutdown();
                owner.request_close();
                owner.request_close();
                blocked(&app, &mut receiver);
                assert_eq!(presented.cancels.get(), 1);
                if scenario == "early-close" {
                    assert!(
                        !close.borrow().evidence().attached
                            && !close.borrow().evidence().worker_joined
                    );
                    close
                        .borrow_mut()
                        .attach(worker_slot.borrow_mut().take().unwrap());
                }
                phase = 1;
                return;
            }
            if phase == 1 && stopped_flag.load(Ordering::Acquire) {
                blocked(&app, &mut receiver);
                if scenario == "picker-first"
                    || scenario == "early-close"
                    || scenario == "sync-cancel"
                {
                    if presented.pending.borrow().is_some() {
                        presented.finish();
                    }
                    assert!(doc.closed());
                    assert!(!close.borrow().evidence().worker_joined);
                    waited.set(true);
                    ack_slot.borrow_mut().take().unwrap().send(()).unwrap();
                    phase = 3;
                } else {
                    ack_slot.borrow_mut().take().unwrap().send(()).unwrap();
                    phase = 2;
                }
                return;
            }
            if phase == 2 && close.borrow().evidence().worker_joined {
                assert!(app.get_document_export_active() && !doc.closed());
                waited.set(true);
                if scenario == "retirement-held" {
                    assert!(!close.borrow().evidence().selections_retired);
                    assert!(close.borrow().evidence().retirement_error.is_some());
                    retirement_waited.set(true);
                }
                presented.finish();
                // A duplicated old completion must not change close ownership.
                (presented.last.borrow().as_ref().unwrap())(Outcome::Copied);
                blocked(&app, &mut receiver);
                if scenario == "retirement-held" {
                    allowed.set(true);
                }
                phase = 3;
            }
        },
    );
    app.run()?;
    timer.stop();
    let mut pump_passes = 0u32;
    let result = ui.finish_with(|| {
        assert_eq!(std::thread::current().id(), main);
        pump_passes += 1;
        assert!(pump_passes < 10000);
        if picker.pending.borrow().is_some() {
            picker.finish();
        }
        if pump_passes > 1
            && let Some(ack) = ack.borrow_mut().take()
        {
            let _ = ack.send(());
        }
        retirement_allowed.set(true);
        std::thread::sleep(Duration::from_millis(1));
    });
    let evidence = session.borrow().evidence();
    assert!(
        evidence.worker_joined
            && evidence.selections_retired
            && evidence.close_requested
            && evidence.stop_sent
    );
    assert!(exited.load(Ordering::Acquire));
    assert!(documents.closed());
    assert_eq!(retired.get(), 1);
    assert_eq!(reentries.get(), u32::from(mode == "reentrant-close"));
    assert_eq!(picker.cancels.get(), 1);
    assert!(!app.get_document_export_active());
    if mode == "worker-error" {
        assert_eq!(result, Err("synthetic joined session failure".into()));
    } else {
        result?;
    }
    if mode == "unexpected-exit" {
        assert!(pump_passes > 1);
    } else {
        assert_eq!(pump_passes, 0);
        assert!(observed_wait.get());
    }
    assert_eq!(fs::read(&source)?, bytes);
    let proof = serde_json::json!({"platformExecuted":"Windows","root":root,"scenario":mode,"realSlintEventLoop":true,"actualSessionWorkerJoined":evidence.worker_joined,"selectionRetiredOnMain":retired.get(),"stopNotJoin":observed_wait.get(),"pickerCompleted":documents.closed(),"cancelCount":picker.cancels.get(),"retirementHeld":observed_retirement_wait.get(),"staleSnapshotAndCommandsBlocked":mode!="unexpected-exit","mainPumpPasses":pump_passes,"workerErrorRetained":mode=="worker-error","reentrantCloseCalls":reentries.get(),"originalExportBytesPreserved":true,"nativeUIKitOrCFRunLoop":false,"captureOrNetwork":false});
    fs::write(root.join("result.json"), serde_json::to_vec_pretty(&proof)?)?;
    println!("{proof}");
    Ok(())
}
