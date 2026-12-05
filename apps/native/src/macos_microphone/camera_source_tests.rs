use super::*;
use crate::{
    StudioWindow, device_ui,
    devices::{Device, Inventory, Kind},
    macos_camera,
    media_recorder::Spec,
    source_choices, video_source,
};
use slint::platform::{
    Platform, WindowAdapter,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};
struct Software;
impl Platform for Software {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}
fn headless(run: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        slint::platform::set_platform(Box::new(Software)).unwrap();
        run();
    })
    .join()
    .unwrap();
}
struct Fake {
    camera: Cell<Authorization>,
    asks: Cell<usize>,
}
impl Backend for Rc<Fake> {
    type KeepAlive = ();
    fn snapshot(&self, media: Media) -> Snapshot {
        Snapshot {
            media,
            authorization: if media == Media::Camera {
                self.camera.get()
            } else {
                Authorization::Denied
            },
            ..candidate()
        }
    }
    fn request(
        &self,
        _: Media,
        _: impl Fn(bool) + Send + Sync + 'static,
    ) -> Result<(), NotStarted> {
        self.asks.set(self.asks.get() + 1);
        Err(NotStarted("not dispatched"))
    }
}
struct Fixture {
    app: StudioWindow,
    owner: Rc<ui::PermissionUi<Rc<Fake>>>,
    fake: Rc<Fake>,
    devices: Rc<device_ui::DeviceUi>,
    selection: source_choices::Selection,
    calls: Arc<AtomicUsize>,
    life: localtake_native_core::Lifecycle,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.owner.shutdown();
        self.devices.join();
    }
}
fn setup() -> Fixture {
    let app = StudioWindow::new().unwrap();
    let selection: source_choices::Selection = Default::default();
    let devices = device_ui::bind_with_selection(&app, selection.clone());
    let fake = Rc::new(Fake {
        camera: Cell::new(Authorization::Authorized),
        asks: Cell::new(0),
    });
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let builder: macos_camera::Builder = Arc::new(move |id, a| {
        assert!(matches!(id.as_str(), "private-mac-camera" | "private-backup-camera"));
        let (b, c, d) = (a.clone(), count.clone(), count.clone());
        macos_camera::Routes {
            original: Arc::new(move |_, _, _| {
                a.check()?;
                c.fetch_add(1, Ordering::AcqRel);
                Err(video_source::Error::Unavailable)
            }),
            live: Arc::new(move |_| {
                b.check()?;
                d.fetch_add(1, Ordering::AcqRel);
                Err(video_source::Error::Unavailable)
            }),
        }
    });
    let life = localtake_native_core::Lifecycle::default();
    let sources = ui::Sources::new(
        devices.clone(),
        selection.clone(),
        life.clone(),
        Arc::new(|_, _, _, _| Err(crate::audio_source::Error::Unavailable)),
    )
    .with_cameras(builder);
    let owner = ui::bind_sources(&app, fake.clone(), sources);
    Fixture {
        app,
        owner,
        fake,
        devices,
        selection,
        calls,
        life,
    }
}
fn list(healthy: bool) -> Inventory {
    Inventory {
        devices: vec![Device {
            id: "private-mac-camera".into(),
            label: "Private camera name".into(),
            kind: Kind::Camera,
            is_default: false,
            audio_format: None,
            issue: (!healthy).then(|| "Unavailable metadata".into()),
        }],
        issues: vec![],
    }
}
fn live(spec: &Spec) -> video_source::LiveFactory {
    let Spec::MacCamera {
        live_source: Some(route),
        ..
    } = spec
    else {
        panic!("Mac original provenance lost")
    };
    route.clone()
}
#[test]
fn camera_ui_uses_its_own_permission_and_selection_does_not_open_or_request_anything() {
    headless(|| {
        let h = setup();
        h.devices.present(&h.app, list(true));
        assert!(h.app.get_camera_selection_supported());
        assert!(!h.app.get_microphone_selection_supported());
        h.app.invoke_authorize_camera(0);
        assert_eq!(h.app.get_source_error(), "");
        assert_eq!(h.app.get_source_count(), 1);
        // 01.12.: the lobby field shows the chosen camera, not "Kamera wählen".
        assert_eq!((h.app.get_camera_source(), h.app.get_camera_choice()), (0, 0));
        assert_eq!(h.calls.load(Ordering::Acquire), 0);
        assert_eq!(h.fake.asks.get(), 0);
        let (specs, room) = source_choices::freeze(h.selection.clone()).unwrap();
        // The chosen Mac camera is live in the room (Paul, 25.11.).
        assert!(h.selection.lock().unwrap().live_requested());
        live(&specs[0])(Instant::now()).err().unwrap();
        assert_eq!(h.calls.load(Ordering::Acquire), 1);
        h.fake.camera.set(Authorization::Denied);
        h.app.invoke_refresh_camera_permission();
        assert!(!h.app.get_camera_selection_supported());
        assert!(!h.selection.lock().unwrap().has_camera());
        live(&specs[0])(Instant::now()).err().unwrap();
        assert_eq!(h.calls.load(Ordering::Acquire), 1);
        drop(room);
        assert_eq!(h.fake.asks.get(), 0);
    });
}
#[test]
fn new_inventory_revokes_old_copies_and_replacement_keeps_the_live_choice() {
    headless(|| {
        let h = setup();
        h.devices.present(&h.app, list(true));
        h.app.invoke_authorize_camera(0);
        let (specs, room) = source_choices::freeze(h.selection.clone()).unwrap();
        h.devices.present(&h.app, list(true));
        assert!(!h.app.get_live_can_request());
        assert!(h.selection.lock().unwrap().rows()[0].contains("erneut auswählen"));
        live(&specs[0])(Instant::now()).err().unwrap();
        assert_eq!(h.calls.load(Ordering::Acquire), 0);
        drop(room);
        h.app.invoke_replace_camera(0, 0);
        assert_eq!(h.app.get_source_error(), "");
        assert!(h.app.get_live_can_request());
        assert!(h.selection.lock().unwrap().live_requested());
        let (fresh, fresh_room) = source_choices::freeze(h.selection.clone()).unwrap();
        live(&fresh[0])(Instant::now()).err().unwrap();
        assert_eq!(h.calls.load(Ordering::Acquire), 1);
        live(&specs[0])(Instant::now()).err().unwrap();
        assert_eq!(h.calls.load(Ordering::Acquire), 1);
        drop(fresh_room);
    });
}
#[test]
fn invalid_metadata_and_sleep_wake_cannot_authorize_or_restore_a_camera() {
    headless(|| {
        let h = setup();
        h.devices.present(&h.app, list(false));
        h.app.invoke_authorize_camera(0);
        assert_eq!(h.selection.lock().unwrap().len(), 0);
        h.devices.present(&h.app, list(true));
        h.app.invoke_authorize_camera(0);
        h.life.suspend();
        h.life.resume();
        h.app.invoke_refresh_camera_permission();
        assert!(!h.app.get_live_can_request());
        assert!(source_choices::freeze(h.selection.clone()).is_none());
        assert_eq!(h.calls.load(Ordering::Acquire), 0);
        assert_eq!(h.fake.asks.get(), 0);
    });
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn recording_controls_preserve_camera_mute_and_revoke_both_choices_on_permission_loss() {
    headless(|| {
        let h = setup();
        let mut inventory = list(true);
        inventory.devices.push(Device {
            id: "private-backup-camera".into(),
            label: "Backup camera".into(),
            kind: Kind::Camera,
            is_default: false,
            audio_format: None,
            issue: None,
        });
        h.devices.present(&h.app, inventory);
        h.app.invoke_authorize_camera(0);
        let (original, mut room) = source_choices::freeze(h.selection.clone()).unwrap();
        let camera = localtake_native_core::live::Camera::default();
        room.bind_live(camera.clone());
        h.selection.lock().unwrap().toggle_original_mute(Kind::Camera).unwrap();
        h.app.set_source_choice_locked(true);
        h.app.set_recording_phase(2);
        h.app.invoke_replace_camera(0, 1);
        let changes = room.source_updates();
        let replacement = changes.borrow().clone();
        assert_eq!(h.app.get_source_error(), "");
        assert_eq!(h.app.get_camera_choice(), 1);
        assert_eq!(original[0].label(), replacement[0].label());
        assert!(h.selection.lock().unwrap().original_muted(Kind::Camera));
        assert!(camera.state().enabled);
        assert_eq!(live(&original[0])(Instant::now()).err(), Some(video_source::Error::Unavailable));
        assert_eq!(live(&replacement[0])(Instant::now()).err(), Some(video_source::Error::Unavailable));
        assert_eq!(h.calls.load(Ordering::Acquire), 1);

        h.app.invoke_remove_source(0);
        assert!(changes.borrow().is_empty());
        assert!(!camera.state().enabled);
        h.fake.camera.set(Authorization::Denied);
        h.app.invoke_refresh_camera_permission();
        assert!(live(&original[0])(Instant::now()).is_err());
        assert!(live(&replacement[0])(Instant::now()).is_err());
        assert_eq!(h.calls.load(Ordering::Acquire), 1);
        assert_eq!(h.fake.asks.get(), 0);
    });
}
