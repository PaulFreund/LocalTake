use super::*;
use crate::{device_ui, media_recorder, screen_frame, source_choices};
use serde_json::{Value, json};
use std::{fs, io::Write, path::PathBuf, sync::atomic::AtomicUsize};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::*,
};
#[path = "../windows-screen-source/own_window.rs"]
mod target;
type Frozen = (Vec<media_recorder::Spec>, source_choices::Consent);
fn save(root: &std::path::Path, name: &str, v: &Value) {
    let mut f = fs::File::create_new(root.join(name)).unwrap();
    f.write_all((serde_json::to_string_pretty(v).unwrap() + "\n").as_bytes())
        .unwrap();
    f.sync_all().unwrap();
}
fn completion(c: input::Completion) -> Value {
    assert!(c.actual_thread_joined && c.session_closed && c.pool_closed && c.handlers_removed);
    assert_eq!(c.frame_leases, c.frames_closed);
    assert_eq!(c.frame_close_errors, 0);
    json!({"actualThreadJoined":c.actual_thread_joined,"frameLeases":c.frame_leases,"framesClosed":c.frames_closed,"closeErrors":c.frame_close_errors,"sessionClosed":c.session_closed,"poolClosed":c.pool_closed,"handlersRemoved":c.handlers_removed})
}
fn known(ui: &ScreenUi) -> Screen {
    Screen::guarded_sdr(ui.selected.borrow().as_ref().unwrap().clone()).unwrap()
}
fn post_close(app: &StudioWindow) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let owner = app.window().window_handle();
    let raw = owner.window_handle().unwrap();
    let RawWindowHandle::Win32(raw) = raw.as_raw() else {
        panic!("Win32")
    };
    let hwnd = HWND(raw.hwnd.get() as *mut _);
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    assert_eq!(pid, std::process::id());
    unsafe {
        PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
    }
}
fn state(ui: &ScreenUi) -> Value {
    let e = ui.evidence();
    json!({"generation":e.generation,"ready":e.recording_ready,"reserved":e.recording_selected,"pending":e.handover_pending,"committed":e.handovers_committed,"cancelled":e.handovers_cancelled,"previewStarts":e.capture_starts,"previewJoins":e.capture_joins,"framesPresented":e.frames_presented,"queueShutdown":e.queue_shutdown,"selectionPresent":e.selection_present,"previewActive":e.preview_active,"sessionJoined":e.session.worker_joined,"selectionsRetired":e.session.selections_retired})
}

#[test]
#[ignore = "Explicit own-PID UI preview handover/normal Consent/Recorder test, fresh root, no physical sensors or room transport."]
fn guarded_fp16_selection_handover_and_original() {
    let root = PathBuf::from(
        std::env::var_os("LOCALTAKE_SCREEN_COLOR_ROOT").expect("fresh handover root"),
    );
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize("work").unwrap()
    );
    let name = root.file_name().unwrap().to_str().unwrap();
    assert!(
        name.starts_with("screen-color-runtime-")
            && name.len() == "screen-color-runtime-".len() + 32
    );
    fs::create_dir(&root).unwrap();
    let closing = match std::env::var("LOCALTAKE_SCREEN_COLOR_CASE")
        .unwrap()
        .as_str()
    {
        "handover" => false,
        "closing" => true,
        _ => panic!("explicit case"),
    };
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()
        .unwrap();
    let app = StudioWindow::new().unwrap();
    let (commands, mut inputs) = tokio::sync::mpsc::channel(16);
    let folder = crate::bind(&app, commands);
    let selection: Selection = Default::default();
    let shared = Arc::new(media_recorder::session_close_probe::Shared::default());
    let worker_started = Rc::new(Cell::new(false));
    let started = worker_started.clone();
    let retire = selection.clone();
    let finished = shared.clone();
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let stopped = Rc::new(RefCell::new(Some(stopped)));
    let barrier = Rc::new(RefCell::new(SessionClose::new(stop, move || {
        if started.get() {
            assert!(finished.runtime_dropped.load(Ordering::Acquire));
        }
        retire.lock().unwrap().clear()
    })));
    let ui = bind_with_sources(&app, barrier.clone(), selection.clone());
    let devices = device_ui::bind_with_selection(&app, selection.clone());
    let closed = ui.clone();
    let closing_devices = devices.clone();
    let closing_folder = folder.clone();
    let close_count = Arc::new(AtomicUsize::new(0));
    let counter = close_count.clone();
    app.window().on_close_requested(move || {
        counter.fetch_add(1, Ordering::AcqRel);
        closing_devices.shutdown();
        closing_folder.shutdown();
        closed.request_close();
        slint::CloseRequestResponse::KeepWindowShown
    });
    app.show().unwrap();
    let mut target =
        target::OwnWindow::create(format!("LocalTake own handover {}", uuid::Uuid::new_v4()));
    let mut other = target::OwnWindow::create(format!(
        "LocalTake own wrong generation {}",
        uuid::Uuid::new_v4()
    ));
    assert_eq!(target.pid, std::process::id());
    assert_eq!(other.pid, std::process::id());
    *ui.queue.borrow_mut() = Some(input::UiQueue::new().unwrap());
    ui.evidence.borrow_mut().queue_created = true;
    *ui.selected.borrow_mut() =
        Some(input::Selected::for_own_test_window(HWND(target.hwnd as *mut _)).unwrap());
    ui.render();
    assert!(!app.get_screen_recording_ready());
    app.invoke_authorize_screen();
    assert_eq!(selection.lock().unwrap().len(), 0);
    assert_eq!(ui.evidence().capture_starts, 0);
    let wrong = Screen::guarded_sdr(
        input::Selected::for_own_test_window(HWND(other.hwnd as *mut _)).unwrap(),
    )
    .unwrap();
    assert!(ui.admit_recording(ui.generation.get(), wrong).is_err());
    assert!(!app.get_screen_recording_ready());
    assert!(
        Screen::new(
            ui.selected.borrow().as_ref().unwrap().clone(),
            screen_frame::Color::Unconfirmed
        )
        .is_err()
    );
    if closing {
        let rx = stopped.borrow_mut().take().unwrap();
        barrier.borrow_mut().attach(std::thread::spawn(move || {
            rx.blocking_recv().unwrap();
            Ok(())
        }));
    }
    let held: Rc<RefCell<Option<Frozen>>> = Rc::new(RefCell::new(None));
    struct Release(Rc<RefCell<Option<Frozen>>>);
    impl Drop for Release {
        fn drop(&mut self) {
            self.0.borrow_mut().take();
        }
    }
    let _release = Release(held.clone());
    if !closing {
        let selected = ui.selected.borrow().as_ref().unwrap().clone();
        let mut capture =
            input::Capture::start_format(&selected, input::Format::SdrScRgb16).unwrap();
        let frame = capture.next(Duration::from_secs(4)).unwrap();
        assert_eq!((frame.width, frame.height), (640, 360));
        let (mut pixels, mut max_error) = (0u64, 0u8);
        for (left, top, right, bottom, expected) in [
            (80, 80, 300, 160, [0u8, 0, 255]),
            (340, 20, 620, 160, [0, 255, 0]),
            (20, 200, 300, 340, [255, 0, 0]),
            (340, 200, 620, 340, [127, 127, 127]),
        ] {
            for y in top..bottom {
                for x in left..right {
                    let at = (y * 640 + x) * 4;
                    assert_eq!(frame.bytes[at + 3], 255);
                    for c in 0..3 {
                        max_error = max_error.max(frame.bytes[at + c].abs_diff(expected[c]));
                    }
                    pixels += 1;
                }
            }
        }
        assert!(max_error <= 1, "FP16 SDR deviation {max_error}");
        let native_end = capture.join().unwrap();
        assert_eq!(native_end.end, Ok(()));
        save(
            &root,
            "fp16-capture.json",
            &json!({"linearScRgb16NativeFormatChecked":true,"pixelsCompared":pixels,"maxChannelError":max_error,"tolerance":1,"timestampPreserved":frame.at_hns,"capture":completion(native_end),"rawFrameSaved":false}),
        );
    }
    app.invoke_start_screen_preview();
    let timer = slint::Timer::default();
    let weak = app.as_weak();
    let owner = ui.clone();
    let chosen = selection.clone();
    let gate = barrier.clone();
    let recv = stopped.clone();
    let freeze = held.clone();
    let worker = shared.clone();
    let began_worker = worker_started.clone();
    let out = root.clone();
    let phase = Rc::new(Cell::new(0u8));
    let step = phase.clone();
    let reports = Rc::new(RefCell::new(Vec::<Value>::new()));
    let completions = reports.clone();
    let began = Instant::now();
    timer.start(slint::TimerMode::Repeated,Duration::from_millis(20),move||{
        assert!(began.elapsed()<Duration::from_secs(25),"Handover fixture timed out");let app=weak.upgrade().unwrap();let e=owner.evidence();
        if completions.borrow().len()<(e.capture_joins as usize){assert_eq!(completions.borrow().len()+1,e.capture_joins as usize);completions.borrow_mut().push(completion(e.last_completion.unwrap()));}
        match step.get(){
            0 if e.frames_presented>=1=>{
                // Unconfirmed color cannot stop an already running preview.
                app.invoke_authorize_screen();assert!(owner.preview.borrow().is_some());assert!(!owner.evidence().handover_pending);assert_eq!(chosen.lock().unwrap().len(),0);
                let selected=owner.selected.borrow().as_ref().unwrap().clone();owner.accept_selection(selected);assert!(owner.admitted.borrow().as_ref().unwrap().source.uses_guarded_sdr());app.invoke_authorize_screen();
                assert!(owner.evidence().handover_pending);assert_eq!(chosen.lock().unwrap().len(),0);assert_eq!(owner.evidence().capture_joins,0);
                crate::render(&app,localtake_native_core::Snapshot::default());assert!(app.get_screen_handover_pending());
                app.invoke_create_room("http://127.0.0.1:9".into(),"synthetic".into(),"blocked handover".into());assert!(matches!(inputs.try_recv(),Err(tokio::sync::mpsc::error::TryRecvError::Empty)));
                app.invoke_revoke_sources();assert_eq!(chosen.lock().unwrap().len(),0);
                save(&out,"pending-before-join.json",&state(&owner));
                if closing{
                    // Enter the normal close callback synchronously. Posting
                    // WM_CLOSE cannot guarantee ordering against already due
                    // timer callbacks. The other modes verify native WM_CLOSE.
                    app.window().dispatch_event(slint::platform::WindowEvent::CloseRequested);step.set(9);
                }else{app.invoke_revoke_screen_recording();assert!(!owner.evidence().handover_pending&&owner.evidence().recording_ready);assert_eq!(chosen.lock().unwrap().len(),0);step.set(1);}
            }
            1 if !e.preview_active=>{
                assert_eq!(e.capture_joins,1);assert_eq!(e.handovers_committed,0);assert_eq!(e.handovers_cancelled,1);
                assert!(owner.admit_recording(e.generation-1,known(&owner)).is_err());assert!(owner.evidence().recording_ready);
                app.invoke_start_screen_preview();assert_eq!(owner.evidence().capture_starts,2);step.set(2);
            }
            2 if e.frames_presented>=2=>{
                owner.admit_recording(owner.generation.get(),known(&owner)).unwrap();app.invoke_authorize_screen();assert!(owner.evidence().handover_pending);
                let snapshot=source_choices::freeze(chosen.clone()).unwrap();assert!(snapshot.0.is_empty());*freeze.borrow_mut()=Some(snapshot);app.set_source_choice_locked(true);step.set(3);
            }
            3 if !e.preview_active&&!e.handover_pending=>{
                assert_eq!(e.capture_joins,2);assert_eq!(e.handovers_committed,0);assert_eq!(e.handovers_cancelled,2);assert_eq!(chosen.lock().unwrap().len(),0);assert!(freeze.borrow().as_ref().unwrap().0.is_empty());
                let generation=e.generation;app.invoke_choose_screen();app.invoke_clear_screen();app.invoke_revoke_screen_recording();assert_eq!(owner.generation.get(),generation);assert_eq!(owner.evidence().picks_started,0);assert!(owner.selected.borrow().is_some());
                save(&out,"room-race-rejected.json",&state(&owner));freeze.borrow_mut().take();app.set_source_choice_locked(false);app.invoke_start_screen_preview();step.set(4);
            }
            4 if e.frames_presented>=3=>{owner.admit_recording(owner.generation.get(),known(&owner)).unwrap();app.invoke_authorize_screen();assert!(owner.evidence().handover_pending);step.set(5);}
            5 if e.recording_selected&&!e.handover_pending=>{
                assert_eq!(e.capture_joins,3);assert_eq!(e.handovers_committed,1);assert_eq!(chosen.lock().unwrap().len(),1);assert_eq!(app.get_source_count(),1);
                use slint::Model;assert_eq!(app.get_selected_sources().row_data(0).unwrap().as_str(),"Bildschirm · Freigegebene Auswahl");assert_eq!(app.get_source_is_camera().row_data(0),Some(false));
                app.invoke_start_screen_preview();assert_eq!(owner.evidence().capture_starts,3);
                app.invoke_remove_source(0);assert_eq!(chosen.lock().unwrap().len(),0);assert!(!app.get_screen_recording_selected());
                app.invoke_authorize_screen();assert!(app.get_screen_recording_selected());assert_eq!(owner.evidence().handovers_committed,2);assert_eq!(owner.evidence().capture_starts,3);
                let snapshot=source_choices::freeze(chosen.clone()).unwrap();assert!(matches!(&snapshot.0[..],[media_recorder::Spec::Screen{label,..}]if label=="Bildschirm 1"));*freeze.borrow_mut()=Some(snapshot);app.set_source_choice_locked(true);
                let generation=owner.generation.get();app.invoke_choose_screen();app.invoke_clear_screen();app.invoke_revoke_screen_recording();assert_eq!(owner.generation.get(),generation);assert!(owner.recording_selected());assert_eq!(owner.evidence().picks_started,0);assert!(matches!(&freeze.borrow().as_ref().unwrap().0[..],[media_recorder::Spec::Screen{..}]));
                save(&out,"consent-after-join.json",&state(&owner));freeze.borrow_mut().take();app.set_source_choice_locked(false);
                let rx=recv.borrow_mut().take().unwrap();let thread=media_recorder::session_close_probe::spawn(chosen.clone(),rx,out.clone(),false,worker.clone());began_worker.set(true);gate.borrow_mut().attach(thread);step.set(6);
            }
            6 if worker.ready.load(Ordering::Acquire)&&worker.close_at.lock().unwrap().is_some_and(|at|Instant::now()>=at)=>{assert!(chosen.lock().unwrap().locked());post_close(&app);step.set(9);}
            _=>{}
        }
    });
    app.run().unwrap();
    timer.stop();
    ui.finish_session().unwrap();
    devices.join();
    let e = ui.evidence();
    if reports.borrow().len() < (e.capture_joins as usize) {
        assert_eq!(reports.borrow().len() + 1, e.capture_joins as usize);
        reports
            .borrow_mut()
            .push(completion(e.last_completion.unwrap()));
    }
    assert!(e.queue_shutdown && e.session.worker_joined && e.session.selections_retired);
    assert!(
        !e.selection_present && !e.handover_pending && !e.recording_ready && !e.recording_selected
    );
    assert_eq!(selection.lock().unwrap().len(), 0);
    assert!(close_count.load(Ordering::Acquire) >= 1);
    assert_eq!(e.capture_starts, if closing { 1 } else { 3 });
    assert_eq!(e.capture_joins, e.capture_starts);
    assert_eq!(e.handovers_committed, if closing { 0 } else { 2 });
    assert_eq!(e.handovers_cancelled, if closing { 1 } else { 2 });
    let recorder = shared.result.lock().unwrap().take();
    if closing {
        assert!(recorder.is_none());
    } else {
        let r = recorder.as_ref().unwrap();
        assert_eq!(r["archive"]["complete"], false);
        assert_eq!(r["source"]["actualThreadJoined"], true);
        assert_eq!(r["archive"]["segments"], 2);
    }
    target.close();
    other.close();
    save(
        &root,
        "result.json",
        &json!({"ownPid":std::process::id(),"case":if closing{"closing"}else{"handover"},"normalScreenBindingAndSourceChoices":true,"normalDeviceUiSourceRows":true,"unknownColorCallbackRejected":true,"wrongSelectionAdmissionRejected":true,"staleGenerationRejected":!closing,"cancelBeforeJoinRejectedCommit":true,"roomFreezeRaceRejectedCommit":!closing,"immutableScreenConsentVerified":!closing,"deviceUiRemoveNotifiesScreen":!closing,"recordingChoiceDoesNotOpenCapture":true,"normalColorAdapterPresent":true,"knownOwnSdrAdmissionInjectedOnlyInTest":false,"normalProductUiRecordingEnabled":true,"roomTransport":false,"evidence":state(&ui),"previewCompletions":reports.borrow().clone(),"recorder":recorder,"targetThreadsJoined":true,"actualNativeCloseCallback":!closing,"synchronousSlintCloseRequested":closing,"normalWindowCloseCallback":true,"normalFullCoreActorReplacedByFixtureWorker":true,"noRealDesktopOrSensor":true}),
    );
}
