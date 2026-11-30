//! Same compiled StudioWindow and production ScreenUi bindings, private own
//! synthetic target; actual OS picker only, no CreateForWindow shortcut.
#[cfg(windows)]
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
#[cfg(windows)]
#[path = "../../../tests/windows-screen-picker/own_window.rs"]
mod own_window;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use slint::ComponentHandle;
    use std::{
        cell::{Cell, RefCell},
        path::PathBuf,
        rc::Rc,
        time::{Duration, Instant},
    };
    let root = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Explicit fixture root required")?,
    )
    .canonicalize()?;
    assert_eq!(
        root.parent(),
        Some(std::path::Path::new("work").canonicalize()?.as_path())
    );
    let name = root.file_name().unwrap().to_str().unwrap();
    let id = name
        .strip_prefix("screen-picker-runtime-")
        .expect("Own UUID runtime prefix");
    let id = uuid::Uuid::parse_str(id)?;
    assert!(!root.join("started.json").exists() && !root.join("final.json").exists());
    fn save(path: &std::path::Path, value: &serde_json::Value) {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap();
        f.write_all((serde_json::to_string_pretty(value).unwrap() + "\n").as_bytes())
            .unwrap();
        f.sync_all().unwrap();
    }
    let title = format!("LocalTake synthetic picker {id}");
    let target = Rc::new(RefCell::new(own_window::OwnWindow::create(title.clone())));
    let app = frontend::StudioWindow::new()?;
    let ui = frontend::screen_ui::bind(&app);
    let closing = ui.clone();
    app.window().on_close_requested(move || {
        closing.request_close();
        slint::CloseRequestResponse::KeepWindowShown
    });
    let report = |app: &frontend::StudioWindow, ui: &frontend::screen_ui::ScreenUi| {
        let e = ui.evidence();
        serde_json::json!({"picking":e.picking,"closing":e.closing,"queueCreated":e.queue_created,"queueShutdown":e.queue_shutdown,"selectionPresent":e.selection_present,"previewActive":e.preview_active,"picksStarted":e.picks_started,"picksCompleted":e.picks_completed,"picksCancelled":e.picks_cancelled,"captureStarts":e.capture_starts,"captureJoins":e.capture_joins,"framesPresented":e.frames_presented,"lastCompletion":e.last_completion.map(|c|serde_json::json!({"end":format!("{:?}",c.end),"actualThreadJoined":c.actual_thread_joined,"leases":c.frame_leases,"closed":c.frames_closed,"closeErrors":c.frame_close_errors,"sessionClosed":c.session_closed,"poolClosed":c.pool_closed,"handlersRemoved":c.handlers_removed})),"uiHasFrame":app.get_screen_has_frame(),"uiStatus":app.get_screen_status().to_string()})
    };
    app.show()?;
    save(
        &root.join("started.json"),
        &serde_json::json!({"atUtc":chrono::Utc::now().to_rfc3339(),"ownPid":std::process::id(),"targetPid":target.borrow().pid,"targetHwnd":target.borrow().hwnd,"targetTitle":title,"actualSystemPickerRequired":true,"noInteropSelectorCompiledInThisExample":true,"normalScreenUiBinding":true}),
    );
    let timer = slint::Timer::default();
    let weak = app.as_weak();
    let owner = ui.clone();
    let target_for_timer = target.clone();
    let output = root.clone();
    let seq = Rc::new(Cell::new(0u32));
    let next = seq.clone();
    let begun = Instant::now();
    timer.start(slint::TimerMode::Repeated,Duration::from_millis(100),move||{
  let Some(app)=weak.upgrade()else{return;};
  let index=next.get()+1;let command=output.join(format!("command-{index}.json"));
  if command.exists(){let bytes=std::fs::read(&command).unwrap();assert!(bytes.len()<512&&index<=40);let v:serde_json::Value=serde_json::from_slice(&bytes).unwrap();assert_eq!(v["sequence"],index);let action=v["command"].as_str().unwrap();match action{
   "choose"=>app.invoke_choose_screen(),"cancel"=>app.invoke_cancel_screen_picker(),"start"=>app.invoke_start_screen_preview(),"stop"=>app.invoke_stop_screen_preview(),"clear"=>app.invoke_clear_screen(),
   "destroy-target"=>target_for_timer.borrow_mut().close(),
   "close"=>owner.request_close(),
   "save-preview"=>{assert!(app.get_screen_has_frame());let rgb=app.get_screen_image().to_rgb8().unwrap();assert_eq!((rgb.width(),rgb.height()),(480,270));let file=format!("preview-{index}.rgb");let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(output.join(&file)).unwrap();use std::io::Write;f.write_all(rgb.as_bytes()).unwrap();save(&output.join(format!("preview-{index}.json")),&serde_json::json!({"width":rgb.width(),"height":rgb.height(),"bytes":rgb.as_bytes().len(),"file":file}));},
   _=>panic!("Unknown own-fixture command"),
  };next.set(index);save(&output.join(format!("command-{index}-receipt.json")),&serde_json::json!({"sequence":index,"command":action,"state":report(&app,&owner)}));}
  let state=serde_json::json!({"sequence":next.get(),"elapsedSeconds":begun.elapsed().as_secs(),"state":report(&app,&owner)});let partial=output.join("state.partial");std::fs::write(&partial,serde_json::to_vec_pretty(&state).unwrap()).unwrap();std::fs::rename(partial,output.join("state.json")).unwrap();
  if begun.elapsed()>Duration::from_secs(1800){owner.request_close();}
 });
    let run = app.run();
    timer.stop();
    target.borrow_mut().close();
    let state = report(&app, &ui);
    save(
        &root.join("final.json"),
        &serde_json::json!({"atUtc":chrono::Utc::now().to_rfc3339(),"normalUiLoopReturned":run.is_ok(),"targetWindowThreadJoined":true,"commandsProcessed":seq.get(),"state":state,"noRecorderLiveOrRoomRun":true,"noRealDesktopOrSensorCaptured":true}),
    );
    run?;
    Ok(())
}
#[cfg(not(windows))]
fn main() {
    panic!("Windows-only actual picker fixture");
}
