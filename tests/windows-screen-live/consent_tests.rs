//! Programmed Slint input events against the production ScreenLiveControls,
//! bridged to the actual normal launch_with UI/actor/recorder/close owners.
//! No Windows SendInput, physical mouse, system picker or real desktop/sensor.
use super::*;
use localtake_native_core::originals::Archive;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows::Win32::Foundation::HWND;
#[path = "../windows-screen-source/own_window.rs"]
mod target;

slint::slint! {
    import { ScreenLiveControls } from "../../apps/native/ui/screen-live.slint";
    export component ConsentInputWindow inherits Window {
        title: "LocalTake own Screen consent input fixture";
        width: 600px; height: 220px;
        in property <bool> can-request;
        in property <bool> requested;
        in property <bool> locked;
        in property <bool> closing;
        in property <bool> busy;
        in property <bool> allowed;
        in property <bool> live-enabled;
        in property <string> status;
        callback choose(bool);
        callback toggle();
        ScreenLiveControls {
            x: 12px; y: 12px; width: 576px;
            can-request: root.can-request; requested: root.requested;
            locked: root.locked; closing: root.closing; busy: root.busy;
            allowed: root.allowed; live-enabled: root.live-enabled;
            status: root.status;
            choose(value) => { root.choose(value); }
            toggle => { root.toggle(); }
        }
    }
}
thread_local! { static SCENARIO:RefCell<Option<Rc<Scenario>>>=const { RefCell::new(None) }; }
struct Scenario {
    root: PathBuf,
    endpoint: String,
    timer: slint::Timer,
    stage: Cell<u32>,
    ticks: Cell<u64>,
    since: Cell<Instant>,
    began: Instant,
    owner: RefCell<Option<Rc<ScreenUi>>>,
    selection: RefCell<Option<Selection>>,
    probe: RefCell<Option<ConsentInputWindow>>,
    target: RefCell<Option<target::OwnWindow>>,
    choose_count: Cell<u32>,
    toggle_count: Cell<u32>,
    stages: RefCell<Vec<Value>>,
    first_id: RefCell<Option<String>>,
    second_id: RefCell<Option<String>>,
    saw_closing_ticks: Cell<u32>,
    failure: RefCell<Option<String>>,
}
fn save(root: &Path, name: &str, value: &Value) {
    super::super::screen_source::fixture::write(
        root,
        name,
        serde_json::to_vec_pretty(value).unwrap().as_slice(),
    );
}
fn click_checkbox(probe: &ConsentInputWindow) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let position = slint::LogicalPosition::new(24., 24.);
    probe
        .window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    probe.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    probe.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
}
fn key(probe: &ConsentInputWindow, text: slint::SharedString) {
    probe
        .window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed { text: text.clone() });
    probe
        .window()
        .dispatch_event(slint::platform::WindowEvent::KeyReleased { text });
}
impl Scenario {
    fn sync(&self, app: &StudioWindow) {
        let b = self.probe.borrow();
        let p = b.as_ref().unwrap();
        p.set_can_request(app.get_screen_live_can_request());
        p.set_requested(app.get_screen_live_requested());
        p.set_locked(app.get_source_choice_locked());
        p.set_closing(app.get_screen_closing());
        p.set_busy(app.get_busy());
        p.set_allowed(app.get_screen_live_allowed());
        p.set_live_enabled(app.get_screen_live_enabled());
        p.set_status(app.get_screen_live_status());
    }
    fn advance(&self, app: &StudioWindow, next: u32) {
        self.stages.borrow_mut().push(json!({"stage":self.stage.get(),"tick":self.ticks.get(),"sourceCount":app.get_source_count(),"requested":app.get_screen_live_requested(),"allowed":app.get_screen_live_allowed(),"enabled":app.get_screen_live_enabled(),"liveStatus":app.get_screen_live_status().as_str(),"recordingStatus":app.get_recording_status().as_str(),"recordingId":app.get_recording_id().as_str(),"busy":app.get_busy(),"closing":app.get_screen_closing(),"chooseEvents":self.choose_count.get(),"toggleEvents":self.toggle_count.get()}));
        self.stage.set(next);
        self.since.set(Instant::now());
    }
    fn tick(&self, app: &StudioWindow) {
        assert!(
            self.began.elapsed() < Duration::from_secs(75),
            "consent UI deadline stage{} error{} source{}",
            self.stage.get(),
            app.get_error(),
            app.get_source_error()
        );
        self.ticks.set(self.ticks.get() + 1);
        self.sync(app);
        let owner = self.owner.borrow().as_ref().unwrap().clone();
        let selection = self.selection.borrow().as_ref().unwrap().clone();
        let probe = self.probe.borrow();
        let probe = probe.as_ref().unwrap();
        match self.stage.get() {
            0 if !app.get_busy() && !app.get_status().is_empty() => {
                assert!(!app.get_screen_live_can_request());
                click_checkbox(probe);
                assert_eq!(self.choose_count.get(), 0);
                assert!(!selection.lock().unwrap().screen_live_requested());
                app.invoke_authorize_screen();
                assert!(app.get_screen_recording_selected());
                assert!(app.get_screen_live_can_request());
                assert!(!app.get_screen_live_requested());
                self.advance(app, 1);
            }
            1 => {
                click_checkbox(probe);
                assert_eq!(self.choose_count.get(), 1);
                assert!(selection.lock().unwrap().screen_live_requested());
                self.advance(app, 2);
            }
            2 => {
                click_checkbox(probe);
                assert_eq!(self.choose_count.get(), 2);
                assert!(!selection.lock().unwrap().screen_live_requested());
                self.advance(app, 3);
            }
            3 => {
                click_checkbox(probe);
                assert_eq!(self.choose_count.get(), 3);
                assert!(selection.lock().unwrap().screen_live_requested());
                app.invoke_choose_archive(
                    self.root.join("original").to_string_lossy().as_ref().into(),
                );
                self.advance(app, 4);
            }
            4 if !app.get_busy() && app.get_archive_available() => {
                app.invoke_create_room(
                    self.endpoint.clone().into(),
                    "Synthetic UI host".into(),
                    "Own Screen consent room".into(),
                );
                self.advance(app, 5);
            }
            5 if app.get_connected()
                && app.get_screen_live_status().as_str() == "Screen live wird gesendet."
                && app.get_can_prepare() =>
            {
                assert!(selection.lock().unwrap().locked());
                assert!(app.get_source_choice_locked());
                assert!(!app.get_live_allowed() && !app.get_audio_allowed());
                click_checkbox(probe);
                assert_eq!(self.choose_count.get(), 3);
                assert!(selection.lock().unwrap().screen_live_requested());
                key(probe, slint::platform::Key::Tab.into());
                key(probe, " ".into());
                assert_eq!(self.toggle_count.get(), 1);
                self.advance(app, 6);
            }
            6 if app.get_screen_live_status().as_str() == "Screen live pausiert." => {
                assert!(!app.get_screen_live_enabled());
                key(probe, " ".into());
                assert_eq!(self.toggle_count.get(), 2);
                self.advance(app, 7);
            }
            7 if app.get_screen_live_status().as_str() == "Screen live wird gesendet." => {
                app.invoke_prepare_recording();
                self.advance(app, 8);
            }
            8 if app
                .get_recording_status()
                .as_str()
                .starts_with("Aufnahme läuft lokal.") =>
            {
                *self.first_id.borrow_mut() = Some(app.get_recording_id().to_string());
                self.advance(app, 9);
            }
            9 if self.since.get().elapsed() > Duration::from_millis(1500) => {
                key(probe, " ".into());
                assert_eq!(self.toggle_count.get(), 3);
                self.advance(app, 10);
            }
            10 if app.get_screen_live_status().as_str() == "Screen live pausiert." => {
                assert!(
                    app.get_recording_status()
                        .as_str()
                        .starts_with("Aufnahme läuft lokal.")
                );
                self.advance(app, 11);
            }
            11 if self.since.get().elapsed() > Duration::from_millis(800) => {
                key(probe, " ".into());
                assert_eq!(self.toggle_count.get(), 4);
                self.advance(app, 12);
            }
            12 if self.since.get().elapsed() > Duration::from_millis(1800)
                && app.get_screen_live_enabled() =>
            {
                app.invoke_stop_recording();
                self.advance(app, 13);
            }
            13 if app.get_can_prepare()
                && app
                    .get_recording_status()
                    .as_str()
                    .starts_with("Aufnahme beendet.") =>
            {
                assert!(
                    app.get_recording_status()
                        .as_str()
                        .contains("Bildschirm 1: vollständig")
                );
                app.invoke_prepare_recording();
                self.advance(app, 14);
            }
            14 if app
                .get_recording_status()
                .as_str()
                .starts_with("Aufnahme läuft lokal.")
                && Some(app.get_recording_id().to_string()) != *self.first_id.borrow() =>
            {
                *self.second_id.borrow_mut() = Some(app.get_recording_id().to_string());
                self.advance(app, 15);
            }
            15 if self.since.get().elapsed() > Duration::from_millis(3500) => {
                assert!(selection.lock().unwrap().locked());
                self.advance(app, 16);
                app.window()
                    .dispatch_event(slint::platform::WindowEvent::CloseRequested);
                assert!(app.get_screen_closing());
            }
            16 => {
                self.saw_closing_ticks.set(self.saw_closing_ticks.get() + 1);
                assert!(app.get_screen_closing());
                click_checkbox(probe);
                key(probe, " ".into());
                assert_eq!(self.choose_count.get(), 3);
                assert_eq!(self.toggle_count.get(), 4);
                if !owner.evidence().session.worker_joined {
                    assert!(!owner.evidence().queue_shutdown);
                }
            }
            _ => {}
        }
    }
}
/// Only the explicit test installs a scenario. All ordinary launches get None.
pub(crate) fn install(app: &StudioWindow, selection: Selection, owner: Rc<ScreenUi>) {
    SCENARIO.with(|slot| {
        let Some(run) = slot.borrow().clone() else {
            return;
        };
        assert!(run.owner.borrow().is_none());
        let target = target::OwnWindow::create(format!(
            "LocalTake own consent source {}",
            uuid::Uuid::new_v4()
        ));
        assert_eq!(target.pid, std::process::id());
        *owner.queue.borrow_mut() = Some(input::UiQueue::new().unwrap());
        owner.evidence.borrow_mut().queue_created = true;
        let selected = input::Selected::for_own_test_window(HWND(target.hwnd as *mut _)).unwrap();
        owner.accept_selection(selected);
        let probe = ConsentInputWindow::new().unwrap();
        let weak = app.as_weak();
        let state = Rc::downgrade(&run);
        probe.on_choose(move |enabled| {
            let run = state.upgrade().unwrap();
            run.choose_count.set(run.choose_count.get() + 1);
            weak.upgrade().unwrap().invoke_choose_screen_live(enabled);
        });
        let weak = app.as_weak();
        let state = Rc::downgrade(&run);
        probe.on_toggle(move || {
            let run = state.upgrade().unwrap();
            run.toggle_count.set(run.toggle_count.get() + 1);
            weak.upgrade().unwrap().invoke_toggle_screen_live();
        });
        probe.show().unwrap();
        *run.probe.borrow_mut() = Some(probe);
        *run.owner.borrow_mut() = Some(owner);
        *run.selection.borrow_mut() = Some(selection);
        *run.target.borrow_mut() = Some(target);
        let weak = app.as_weak();
        let state = Rc::downgrade(&run);
        run.timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(25),
            move || {
                if let (Some(run), Some(app)) = (state.upgrade(), weak.upgrade()) {
                    if let Err(error) =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run.tick(&app)))
                    {
                        let message = error
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| error.downcast_ref::<&str>().map(|s| s.to_string()))
                            .unwrap_or_else(|| "UI assertion failed".into());
                        *run.failure.borrow_mut() = Some(message);
                        run.timer.stop();
                        app.window()
                            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
                    }
                }
            },
        );
    });
}
#[test]
#[ignore = "Explicit programmed production Slint control input with normal launch/actor/Screen originals/close. Own source/local coordinator only."]
fn screen_consent_input_and_active_close_use_actual_normal_session_owner() {
    let root =
        PathBuf::from(std::env::var_os("LOCALTAKE_SCREEN_CONSENT_ROOT").expect("fresh root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize("work").unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("screen-consent-runtime-")
    );
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("original")).unwrap();
    let endpoint = std::env::var("LOCALTAKE_SCREEN_CONSENT_ENDPOINT").unwrap();
    assert!(endpoint.starts_with("http://127.0.0.1:"));
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()
        .unwrap();
    let run = Rc::new(Scenario {
        root: root.clone(),
        endpoint,
        timer: slint::Timer::default(),
        stage: Cell::new(0),
        ticks: Cell::new(0),
        since: Cell::new(Instant::now()),
        began: Instant::now(),
        owner: Default::default(),
        selection: Default::default(),
        probe: Default::default(),
        target: Default::default(),
        choose_count: Cell::new(0),
        toggle_count: Cell::new(0),
        stages: Default::default(),
        first_id: Default::default(),
        second_id: Default::default(),
        saw_closing_ticks: Cell::new(0),
        failure: Default::default(),
    });
    SCENARIO.with(|slot| *slot.borrow_mut() = Some(run.clone()));
    let monitor = crate::system_lifecycle::Monitor::start().unwrap();
    crate::launch_with(
        root.clone(),
        root.join("profiles/default"),
        monitor.signal(),
    )
    .unwrap();
    run.timer.stop();
    drop(monitor);
    if let Some(error) = run.failure.borrow().clone() {
        let e = run.owner.borrow().as_ref().unwrap().evidence();
        save(
            &root,
            "failure-after-owned-close.json",
            &json!({"error":error,"stage":run.stage.get(),"actualWorkerJoined":e.session.worker_joined,"queueShutdown":e.queue_shutdown,"selectionsRetired":e.session.selections_retired}),
        );
        run.probe.borrow_mut().take().unwrap().hide().unwrap();
        run.target.borrow_mut().as_mut().unwrap().close();
        SCENARIO.with(|slot| slot.borrow_mut().take());
        panic!("Programmed UI input failed after orderly owned close: {error}");
    }
    assert_eq!(run.stage.get(), 16);
    assert_eq!(run.choose_count.get(), 3);
    assert_eq!(run.toggle_count.get(), 4);
    let owner = run.owner.borrow_mut().take().unwrap();
    let e = owner.evidence();
    assert!(e.queue_shutdown && e.session.worker_joined && e.session.selections_retired);
    assert!(e.session.worker_error.is_none() && e.session.retirement_error.is_none());
    assert!(!e.selection_present && !e.recording_selected && !e.handover_pending);
    assert_eq!(
        run.selection
            .borrow()
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .len(),
        0
    );
    let store =
        localtake_native_core::Store::open(root.join("profiles/default"), root.join("locks"))
            .unwrap();
    let catalog = store.list().unwrap();
    assert_eq!(catalog.rooms.len(), 1);
    let room = store.load(&catalog.rooms[0].key).unwrap();
    let participant = room.credentials.participant_id;
    drop(store);
    let first = uuid::Uuid::parse_str(run.first_id.borrow().as_ref().unwrap()).unwrap();
    let second = uuid::Uuid::parse_str(run.second_id.borrow().as_ref().unwrap()).unwrap();
    let archive = Archive::open(root.join("original")).unwrap();
    let saved = archive.scan(first, participant).unwrap();
    let partial = archive.scan(second, participant).unwrap();
    assert!(saved.complete && saved.coverage_verified && saved.issues.is_empty());
    assert_eq!(saved.tracks.len(), 1);
    assert_eq!(
        saved.tracks[0].kind,
        localtake_native_core::originals::Kind::Screen
    );
    assert!(!partial.complete && !partial.segments.is_empty());
    drop(archive);
    run.probe.borrow_mut().take().unwrap().hide().unwrap();
    run.target.borrow_mut().as_mut().unwrap().close();
    run.target.borrow_mut().take();
    save(
        &root,
        "proof.json",
        &json!({"scope":"Programmed Slint events in the production ScreenLiveControls component, actual normal Studio callbacks/launch_with/run_with_lifecycle/recorder/Screen/SessionClose/dispatcher","externalMouseOrSendInput":false,"systemPickerRepeated":false,"computerUseUnavailable":"failed to write kernel assets: path not found (os error3), repeated after one reset; no app input issued","checkboxInput":{"disabledBeforeOriginal":true,"onOffOnChanges":run.choose_count.get(),"lockedDuringRoom":true,"disabledDuringClose":true},"pauseInput":{"keyboardSpaceChanges":run.toggle_count.get(),"originalContinues":true},"savedReport":saved,"interruptedReport":partial,"participantId":participant,"stages":*run.stages.borrow(),"timerTicks":run.ticks.get(),"uiTicksAfterClose":run.saw_closing_ticks.get(),"close":{"actualWorkerJoined":e.session.worker_joined,"selectionsRetired":e.session.selections_retired,"queueShutdown":e.queue_shutdown,"retirementAttempts":e.session.retirement_attempts},"privateProfileReopened":true,"ownTargetThreadJoined":true,"noPhysicalSensorDesktopAudioOutputPeerOrScanoutAcceptance":true}),
    );
    SCENARIO.with(|slot| slot.borrow_mut().take());
    drop((owner, run));
}
