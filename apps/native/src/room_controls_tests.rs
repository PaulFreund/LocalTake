//! Real production Slint controls under pointer/keyboard input, with a software
//! window only. No OS window, room, network, capture or playback owner is opened.
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize,
    platform::{
        Key, Platform, PointerEventButton, WindowAdapter, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

slint::slint! {
    import { QualityChoice, RoomActions } from "ui/room-actions.slint";
    export component RoomHarness inherits Window {
        preferred-width: 300px;
        preferred-height: 320px;
        out property <length> actual-width: root.width;
        out property <length> controls-height: controls.height;
        out property <length> quality-y: quality.y + quality.height / 2;
        in property <bool> can-prepare: true;
        in property <bool> can-stop;
        in property <bool> connected: true;
        in property <bool> busy;
        in property <bool> is-host: true;
        in property <int> quality-index: 1;
        callback action(int);
        VerticalLayout {
            alignment: start;
            spacing: 24px;
            controls := RoomActions {
                can-prepare: root.can-prepare;
                can-stop: root.can-stop;
                connected: root.connected;
                busy: root.busy;
                prepare => { root.action(0); }
                stop => { root.action(1); }
                disconnect => { root.action(2); }
                reconnect => { root.action(3); }
            }
            quality := QualityChoice {
                connected: root.connected;
                is-host: root.is-host;
                quality-index: root.quality-index;
                choose-quality(index) => { root.action(10 + index); }
            }
        }
    }
}

struct Software(Rc<MinimalSoftwareWindow>);
impl Platform for Software {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}
fn headless(test: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        slint::platform::set_platform(Box::new(Software(MinimalSoftwareWindow::new(
            RepaintBufferType::NewBuffer,
        ))))
        .unwrap();
        test();
    })
    .join()
    .unwrap();
}
struct Fixture {
    app: RoomHarness,
    events: Rc<RefCell<Vec<i32>>>,
}
impl Fixture {
    fn new() -> Self {
        let app = RoomHarness::new().unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let copy = events.clone();
        app.on_action(move |id| copy.borrow_mut().push(id));
        // This adapter has no native window or event loop.
        app.show().unwrap();
        Self { app, events }
    }
    fn resize(&self, width: f32) {
        assert!(self.events.borrow().is_empty());
        self.app.window().set_size(LogicalSize::new(width, 320.));
        slint::platform::update_timers_and_animations();
        assert_eq!(self.app.get_actual_width(), width);
        assert!(
            self.events.borrow().is_empty(),
            "resize dispatched an action"
        );
    }
    fn key(&self, key: Key) {
        let text = key.into();
        self.app
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text });
        self.app
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    }
    fn tap(&self, x: f32, y: f32) -> Vec<i32> {
        assert!(self.events.borrow().is_empty());
        let position = LogicalPosition::new(x, y);
        for event in [
            WindowEvent::PointerMoved { position },
            WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            },
            WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            },
        ] {
            self.app.window().dispatch_event(event);
        }
        let events = std::mem::take(&mut *self.events.borrow_mut());
        assert!(events.len() <= 1, "one tap dispatched duplicate actions");
        events
    }
    /// Room actions only: the quality choice below is exercised separately.
    fn scan(&self, width: f32) -> BTreeMap<i32, (f32, f32)> {
        let mut positions = BTreeMap::new();
        // Exercise actual hit testing rather than assuming rows from the code.
        let height = self.app.get_controls_height() as usize;
        for y in (4..height).step_by(8) {
            for x in (12..width as usize).step_by(16) {
                for id in self.tap(x as f32, y as f32) {
                    assert!(id < 10, "scan unexpectedly selected a quality");
                    positions.entry(id).or_insert((x as f32, y as f32));
                }
            }
        }
        positions
    }
}

#[test]
fn record_and_leave_are_individually_reachable_across_the_available_width() {
    headless(|| {
        let f = Fixture::new();
        for width in [256., 300., 326., 390., 479., 640., 860.] {
            f.resize(width);
            let buttons = f.scan(width);
            assert_eq!(buttons.keys().copied().collect::<Vec<_>>(), [0, 2]);
            let (record_x, y) = buttons[&0];
            assert_eq!(buttons[&2].1, y, "room actions share one row");
            assert!(record_x < buttons[&2].0);
            assert!(f.app.get_controls_height() >= 44.);
            assert_eq!(f.tap(16., y), [0], "record at {width}px");
            assert_eq!(f.tap(width - 16., y), [2], "leave at {width}px");
        }
    });
}

#[test]
fn record_control_follows_the_shared_take_and_connection_state() {
    headless(|| {
        let f = Fixture::new();
        let y = f.app.get_controls_height() / 2.;
        for width in [300., 640.] {
            f.resize(width);
            f.app.set_can_prepare(false);
            f.app.set_can_stop(true);
            assert_eq!(f.tap(16., y), [1], "active take offers its stop");
            f.app.set_can_stop(false);
            assert!(f.tap(16., y).is_empty(), "nothing to start or stop");
            f.app.set_can_prepare(true);
            assert_eq!(f.tap(16., y), [0]);
        }
        // A connection attempt can be aborted; a closed one can reconnect.
        f.resize(300.);
        f.app.set_connected(false);
        f.app.set_busy(true);
        assert_eq!(f.tap(284., y), [2]);
        f.app.set_busy(false);
        assert_eq!(f.tap(284., y), [3]);
        assert_eq!(f.scan(300.).keys().copied().collect::<Vec<_>>(), [0, 3]);
    });
}

#[test]
fn host_quality_choice_is_a_user_action_and_stays_gated_after_reflow() {
    headless(|| {
        let f = Fixture::new();
        for width in [300., 640., 326.] {
            f.resize(width);
            f.app.set_quality_index(0);
            f.app.set_quality_index(1);
            assert!(f.tap(width / 2., f.app.get_quality_y()).is_empty());
            f.key(Key::DownArrow);
            f.key(Key::Return);
            let events = std::mem::take(&mut *f.events.borrow_mut());
            assert_eq!(events, [12]);
            f.key(Key::Escape);
        }
        f.app.set_is_host(false);
        f.resize(300.);
        assert!(f.tap(150., f.app.get_quality_y()).is_empty());
        f.key(Key::DownArrow);
        f.key(Key::Return);
        assert!(f.events.borrow().is_empty());
    });
}
#[test]
fn failed_local_recorder_keeps_the_shared_host_stop_enabled_with_the_current_take_id() {
    headless(|| {
        use localtake_native_core::{Peer, RecorderTake, Snapshot, recording::Phase};
        let app = super::StudioWindow::new().unwrap();
        let own = uuid::Uuid::new_v4();
        let shared = uuid::Uuid::new_v4();
        let local = uuid::Uuid::new_v4();
        let mut state = Snapshot {
            session_open: true,
            connected: true,
            participant_id: Some(own),
            participants: vec![Peer {
                id: own,
                name: "Synthetic host".into(),
                role: "host".into(),
                connected: true,
                connection_id: Some(uuid::Uuid::new_v4()),
                reconnecting: None,
                ready: false,
                archive_ready: false,
                recording: None,
            }],
            room_take: Some(RecorderTake {
                id: shared,
                created_at: "synthetic current take".into(),
                command_id: uuid::Uuid::new_v4(),
                phase: "recording".into(),
                participants: vec![own],
                ready: vec![own],
                excluded: Default::default(),
                start_at: Some(1000.),
                stop_at: None,
                markers: Vec::new(),
            }),
            ..Snapshot::default()
        };
        state.recorder.phase = Phase::Finished;
        state.recorder.recording_id = Some(local);
        state.recorder.reason = "Synthetic failed capture".into();
        state.recorder.source_ready = true;
        state.archive.available = true;
        state.clock.synchronized = true;
        super::render(&app, state.clone());
        assert!(
            app.get_can_stop(),
            "host lost shared Stop after local failure"
        );
        assert_eq!(app.get_recording_id().as_str(), shared.to_string());
        assert!(!app.get_can_prepare());
        state.room_take.as_mut().unwrap().phase = "done".into();
        super::render(&app, state.clone());
        assert!(!app.get_can_stop());
        assert!(app.get_recording_id().is_empty());
        state.room_take.as_mut().unwrap().phase = "recording".into();
        state.participants[0].role = "guest".into();
        super::render(&app, state.clone());
        assert!(!app.get_can_stop());
        state.participants[0].role = "host".into();
        state.connected = false;
        super::render(&app, state);
        assert!(!app.get_can_stop());
    });
}

#[test]
fn camera_loss_is_visible_in_the_short_recording_status() {
    headless(|| {
        use localtake_native_core::{
            Snapshot,
            originals::SourceState,
            recording::{Phase, TakeStatus},
        };
        use std::time::{Duration, Instant};
        let app = super::StudioWindow::new().unwrap();
        let mut state = Snapshot {
            session_open: true,
            connected: true,
            ..Default::default()
        };
        state.recorder.phase = Phase::Recording;
        state.recorder.camera_gap_since = Some(Instant::now() - Duration::from_secs(3));
        super::render(&app, state.clone());
        assert!(
            app.get_status_short()
                .as_str()
                .starts_with("Kamera fehlt seit ")
        );
        assert_eq!(app.get_status_tone(), 2);

        state.recorder.phase = Phase::Finished;
        state.recorder.camera_gap_since = None;
        state.recorder.status = Some(TakeStatus {
            recording_id: uuid::Uuid::new_v4(),
            state: SourceState::Partial,
            sources: Vec::new(),
        });
        super::render(&app, state);
        assert_eq!(app.get_status_short(), "Aufnahme als Teilbestand gesichert");
        assert_eq!(app.get_status_tone(), 2);
    });
}

/// Paul, 25.11.: past rooms can be taken off "Zuletzt verwendet". Only a
/// marker is written; the saved room identity is never touched.
#[test]
fn hidden_rooms_leave_the_list_only_and_return_when_used_again() {
    let dir = std::env::temp_dir().join(format!("localtake-hidden-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(super::HIDDEN_DIR.set(dir.clone()).is_ok());
    let key = format!("{}-{}", "a".repeat(64), "b".repeat(36));
    assert!(super::valid_room_key(&key));
    assert!(!super::room_hidden(&key));
    // Invalid keys never become file names.
    assert!(!super::hide_room("../rooms/x"));
    assert!(super::hide_room(&key));
    assert!(super::room_hidden(&key));
    assert!(dir.join(format!("{key}.hidden")).exists());
    // A fresh cache (next start) reads the marker back.
    *super::HIDDEN.lock().unwrap() = None;
    assert!(super::room_hidden(&key));
    super::unhide_room(&key);
    assert!(!super::room_hidden(&key));
    assert!(!dir.join(format!("{key}.hidden")).exists());
    let _ = std::fs::remove_dir_all(&dir);
}
