use super::*;
use crate::{
    media_recorder::session_close_probe as recorder, screen_frame, screen_source, source_choices,
};
use localtake_native_core::Snapshot;
use serde_json::json;
use std::{fs, io::Write, path::PathBuf, sync::atomic::AtomicUsize};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::*,
};
#[path = "../windows-screen-source/own_window.rs"]
mod target;

fn save(root: &std::path::Path, name: &str, value: &serde_json::Value) {
    let mut f = fs::File::create_new(root.join(name)).unwrap();
    f.write_all((serde_json::to_string_pretty(value).unwrap() + "\n").as_bytes())
        .unwrap();
    f.sync_all().unwrap();
}
fn evidence(ui: &ScreenUi) -> serde_json::Value {
    let e = ui.evidence();
    let s = e.session;
    json!({"closing":e.closing,"queueCreated":e.queue_created,"queueShutdown":e.queue_shutdown,"selectionPresent":e.selection_present,
      "previewActive":e.preview_active,"captureStarts":e.capture_starts,"captureJoins":e.capture_joins,"framesPresented":e.frames_presented,
      "session":{"attached":s.attached,"closeRequested":s.close_requested,"stopSent":s.stop_sent,"workerJoined":s.worker_joined,"selectionsRetired":s.selections_retired,"retirementAttempts":s.retirement_attempts,"workerError":s.worker_error,"retirementError":s.retirement_error},
      "previewCompletion":e.last_completion.map(|c|json!({"actualThreadJoined":c.actual_thread_joined,"frameLeases":c.frame_leases,"framesClosed":c.frames_closed,"closeErrors":c.frame_close_errors,"sessionClosed":c.session_closed,"poolClosed":c.pool_closed,"handlersRemoved":c.handlers_removed}))})
}

#[test]
#[ignore = "Explicit own-PID Screen/Recorder/Slint close fixture; fresh private root, no real sensor/room."]
fn pumps_ui_until_actual_session_sources_and_consent_retire_before_queue_shutdown() {
    let root = PathBuf::from(std::env::var_os("LOCALTAKE_SESSION_CLOSE_ROOT").expect("fresh root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize("work").unwrap()
    );
    let name = root.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("session-close-runtime-") && name.len() == 54);
    fs::create_dir(&root).unwrap();
    let mixed = match std::env::var("LOCALTAKE_SESSION_CLOSE_CASE")
        .unwrap()
        .as_str()
    {
        "mixed" => true,
        "active" => false,
        _ => panic!("explicit case"),
    };
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()
        .unwrap();
    let app = StudioWindow::new().unwrap();
    let (commands, mut inputs) = tokio::sync::mpsc::channel(16);
    let _folder = crate::bind(&app, commands);
    let selection: source_choices::Selection = Default::default();
    let shared = Arc::new(recorder::Shared::default());
    let retiring = selection.clone();
    let retired_proof = shared.clone();
    let retire_count = Rc::new(Cell::new(0u32));
    let retired = retire_count.clone();
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let barrier = Rc::new(RefCell::new(SessionClose::new(stop, move || {
        assert!(retired_proof.runtime_dropped.load(Ordering::Acquire));
        retiring.lock().unwrap().clear()?;
        retired.set(retired.get() + 1);
        retired_proof
            .events
            .lock()
            .unwrap()
            .push("ui-selection-retired");
        Ok(())
    })));
    let ui = bind_with_session(&app, barrier.clone());
    let closing = ui.clone();
    let close_count = Arc::new(AtomicUsize::new(0));
    let closes = close_count.clone();
    app.window().on_close_requested(move || {
        closes.fetch_add(1, Ordering::AcqRel);
        closing.request_close();
        slint::CloseRequestResponse::KeepWindowShown
    });
    app.show().unwrap();
    let queue = input::UiQueue::new().unwrap();
    let mut original = target::OwnWindow::create(format!(
        "LocalTake own session source {}",
        uuid::Uuid::new_v4()
    ));
    let mut preview = target::OwnWindow::create(format!(
        "LocalTake own close preview {}",
        uuid::Uuid::new_v4()
    ));
    assert_eq!(original.pid, std::process::id());
    assert_eq!(preview.pid, std::process::id());
    let selected = input::Selected::for_own_test_window(HWND(original.hwnd as *mut _)).unwrap();
    let screen =
        screen_source::Screen::new(selected, screen_frame::Color::OpaqueSdrSrgb709).unwrap();
    selection.lock().unwrap().set_screen(Some(screen)).unwrap();
    *ui.queue.borrow_mut() = Some(queue);
    ui.evidence.borrow_mut().queue_created = true;
    *ui.selected.borrow_mut() =
        Some(input::Selected::for_own_test_window(HWND(preview.hwnd as *mut _)).unwrap());
    app.invoke_start_screen_preview();
    let worker = recorder::spawn(
        selection.clone(),
        stopped,
        root.clone(),
        mixed,
        shared.clone(),
    );
    barrier.borrow_mut().attach(worker);
    struct Release(Arc<recorder::Shared>);
    impl Drop for Release {
        fn drop(&mut self) {
            self.0.release_audio();
            self.0.release_video();
        }
    }
    let _release = Release(shared.clone());
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let timer = slint::Timer::default();
    let weak = app.as_weak();
    let owner = ui.clone();
    let state = shared.clone();
    let chosen = selection.clone();
    let output = root.clone();
    let ticks = Rc::new(Cell::new(0u64));
    let count = ticks.clone();
    let close_tick = Rc::new(Cell::new(None));
    let closed_at = close_tick.clone();
    let held_ticks = Rc::new(Cell::new(0u32));
    let held = held_ticks.clone();
    let second_ticks = Rc::new(Cell::new(0u32));
    let second = second_ticks.clone();
    let began = Instant::now();
    timer.start(slint::TimerMode::Repeated,Duration::from_millis(20),move||{
        assert!(began.elapsed()<Duration::from_secs(25),"Own UI close fixture timed out");count.set(count.get()+1);
        let app=weak.upgrade().unwrap();
        if closed_at.get().is_none(){
            let ready=state.ready.load(Ordering::Acquire)&&app.get_screen_has_frame()&&state.close_at.lock().unwrap().is_none_or(|at|Instant::now()>=at);
            if ready{
                // Resolve the HWND only inside the resumed Slint event loop.
                let handle=app.window().window_handle();let raw=handle.window_handle().unwrap();
                let RawWindowHandle::Win32(raw)=raw.as_raw()else{panic!("Win32 window")};let hwnd=raw.hwnd.get();
                assert!(chosen.lock().unwrap().locked());let mut pid=0;unsafe{GetWindowThreadProcessId(HWND(hwnd as *mut _),Some(&mut pid));}assert_eq!(pid,std::process::id());
                save(&output,"before-close.json",&json!({"ownPid":pid,"appHwnd":hwnd,"case":if mixed{"mixed"}else{"active"},"evidence":evidence(&owner)}));
                closed_at.set(Some(count.get()));unsafe{PostMessageW(Some(HWND(hwnd as *mut _)),WM_CLOSE,WPARAM(0),LPARAM(0)).unwrap();}
            }
            return;
        }
        if !owner.closing.get(){return;}
        owner.request_close(); // Same outstanding close, no second Stop/worker.
        crate::render(&app,Snapshot::default());assert!(app.get_busy());
        app.invoke_create_room("http://127.0.0.1:9".into(),"synthetic".into(),"must not open".into());
        assert!(matches!(inputs.try_recv(),Err(tokio::sync::mpsc::error::TryRecvError::Empty)));
        if mixed&&state.cancelled_finish.load(Ordering::Acquire)&&state.stopped.load(Ordering::Acquire)==2&&!state.audio_closed.load(Ordering::Acquire){
            assert!(!owner.evidence().queue_shutdown&&!owner.evidence().session.worker_joined);assert!(chosen.lock().unwrap().locked());held.set(held.get()+1);
            if held.get()==3{save(&output,"held-both.json",&evidence(&owner));state.release_audio();}
        }else if mixed&&state.audio_closed.load(Ordering::Acquire)&&!state.video_closed.load(Ordering::Acquire){
            assert!(!owner.evidence().queue_shutdown&&!owner.evidence().session.worker_joined);assert!(chosen.lock().unwrap().locked());second.set(second.get()+1);
            if second.get()==3{save(&output,"held-camera.json",&evidence(&owner));state.release_video();}
        }
    });
    app.run().unwrap();
    timer.stop();
    ui.finish_session().unwrap();
    assert!(close_count.load(Ordering::Acquire) >= 1);
    assert_eq!(retire_count.get(), 1);
    assert_eq!(selection.lock().unwrap().len(), 0);
    let e = ui.evidence();
    assert!(e.queue_shutdown && e.session.worker_joined && e.session.selections_retired);
    assert!(e.session.worker_error.is_none() && e.session.retirement_error.is_none());
    assert!(!e.selection_present && !e.preview_active);
    assert_eq!(e.capture_starts, 1);
    assert_eq!(e.capture_joins, 1);
    let preview_done = e.last_completion.unwrap();
    assert!(
        preview_done.actual_thread_joined
            && preview_done.session_closed
            && preview_done.pool_closed
            && preview_done.handlers_removed
    );
    assert_eq!(preview_done.frame_leases, preview_done.frames_closed);
    assert_eq!(preview_done.frame_close_errors, 0);
    if mixed {
        assert_eq!(held_ticks.get(), 3);
        assert_eq!(second_ticks.get(), 3);
    }
    let result = shared.result.lock().unwrap().take().unwrap();
    let events = shared.events.lock().unwrap().clone();
    let order = |name| events.iter().position(|s| *s == name).unwrap();
    assert!(
        order("recorder-and-consent-dropped") < order("runtime-dropped")
            && order("runtime-dropped") < order("ui-selection-retired")
    );
    original.close();
    preview.close();
    save(
        &root,
        "result.json",
        &json!({"ownPid":std::process::id(),"case":if mixed{"mixed"}else{"active"},"normalScreenUiBinding":true,"normalSessionCloseOwner":true,"actualNativeWmCloseCallback":true,"closeCallbacks":close_count.load(Ordering::Acquire),"timerTicks":ticks.get(),"closeAtTick":close_tick.get(),"uiPumpedWhileBothHeld":held_ticks.get(),"uiPumpedWhileCameraHeld":second_ticks.get(),"retireCount":retire_count.get(),"events":events,"evidence":evidence(&ui),"recorder":result,"targetThreadsJoined":true,"ownPidTestInteropOnly":true,"systemPickerRepeated":false,"normalFullSessionActorReplacedByHeldFixtureWorker":true,"normalUiRecordingEnabled":false,"noRealDesktopSensorOrRoom":true}),
    );
    drop((ui, barrier, app));
}

#[test]
#[ignore = "Explicit normal launch_with UI/session close smoke, fresh private profile, no source or room."]
fn normal_launch_path_joins_session_and_releases_private_profile_on_native_close() {
    let root = PathBuf::from(std::env::var_os("LOCALTAKE_SESSION_CLOSE_ROOT").expect("fresh root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize("work").unwrap()
    );
    let name = root.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("session-close-runtime-") && name.len() == 54);
    fs::create_dir(&root).unwrap();
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()
        .unwrap();
    unsafe extern "system" fn locate(hwnd: HWND, context: LPARAM) -> windows::core::BOOL {
        unsafe {
            let out = &mut *(context.0 as *mut isize);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let mut title = [0u16; 96];
            let count = GetWindowTextW(hwnd, &mut title);
            if pid == std::process::id()
                && IsWindowVisible(hwnd).as_bool()
                && String::from_utf16_lossy(&title[..count.max(0) as usize]) == "LocalTake · Native"
            {
                *out = hwnd.0 as isize;
            }
        }
        true.into()
    }
    let timer = slint::Timer::default();
    let ticks = Rc::new(Cell::new(0u32));
    let count = ticks.clone();
    let posted = Rc::new(Cell::new(None));
    let sent = posted.clone();
    let began = Instant::now();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(20),
        move || {
            assert!(
                began.elapsed() < Duration::from_secs(15),
                "Normal launch close smoke timed out"
            );
            count.set(count.get() + 1);
            if sent.get().is_some() {
                return;
            }
            let mut hwnd = 0isize;
            unsafe {
                let _ = EnumThreadWindows(
                    windows::Win32::System::Threading::GetCurrentThreadId(),
                    Some(locate),
                    LPARAM((&mut hwnd as *mut isize) as isize),
                );
            }
            if hwnd != 0 && count.get() >= 3 {
                let mut pid = 0;
                unsafe {
                    GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid));
                }
                assert_eq!(pid, std::process::id());
                unsafe {
                    PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0))
                        .unwrap();
                }
                sent.set(Some(hwnd));
            }
        },
    );
    let profile = root.join("profiles/default");
    let monitor = crate::system_lifecycle::Monitor::start().unwrap();
    crate::launch_with(root.clone(), profile.clone(), monitor.signal()).unwrap();
    timer.stop();
    drop(monitor);
    assert!(posted.get().is_some());
    let store = localtake_native_core::Store::open(profile, root.join("locks")).unwrap();
    assert!(store.list().unwrap().rooms.is_empty());
    drop(store);
    save(
        &root,
        "result.json",
        &json!({"ownPid":std::process::id(),"nativeClosePostedToOwnHwnd":posted.get(),"timerTicks":ticks.get(),"normalLaunchWithAndCloseCallback":true,"actualNormalSessionWorkerAndCoreActor":true,"normalSystemLifecycleMonitor":true,"launchReturnedSuccessAfterWorkerJoin":true,"privateProfileReopenedAfterAllOwnersRetired":true,"roomOrSourceOpened":false,"normalProductExeStarted":false,"nativeBinTestHarness":true}),
    );
}
