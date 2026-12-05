use super::*;
use crate::{
    StudioWindow,
    audio_source::{self, macos_input},
    devices::{AudioFormat, Device, Inventory, Kind, Sample},
    media_recorder::Spec,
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
fn headless(test: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        slint::platform::set_platform(Box::new(Software)).unwrap();
        test();
    })
    .join()
    .unwrap();
}
struct Fake {
    authorization: Cell<Authorization>,
    asks: Cell<usize>,
}
impl Backend for Rc<Fake> {
    type KeepAlive = ();
    fn snapshot(&self, media: Media) -> Snapshot {
        let mut s = candidate();
        s.media = media;
        s.authorization = self.authorization.get();
        s
    }
    fn request(
        &self,
        _media: Media,
        _reply: impl Fn(bool) + Send + Sync + 'static,
    ) -> Result<(), NotStarted> {
        self.asks.set(self.asks.get() + 1);
        Err(NotStarted("not dispatched"))
    }
}
fn list(format: bool) -> Inventory {
    Inventory {
        devices: vec![Device {
            id: "private-mac-input".into(),
            label: "Private name".into(),
            kind: Kind::Input,
            is_default: true,
            audio_format: format.then_some(AudioFormat {
                sample_rate: 48000,
                channels: 1,
                container_bits: 32,
                valid_bits: 32,
                sample: Sample::Float,
            }),
            issue: None,
        }],
        issues: vec![],
    }
}
fn setup() -> (
    StudioWindow,
    Rc<ui::PermissionUi<Rc<Fake>>>,
    Rc<Fake>,
    Rc<crate::device_ui::DeviceUi>,
    crate::source_choices::Selection,
    Arc<AtomicUsize>,
    localtake_native_core::Lifecycle,
) {
    let app = StudioWindow::new().unwrap();
    let selection: crate::source_choices::Selection = Default::default();
    let devices = crate::device_ui::bind_with_selection(&app, selection.clone());
    let fake = Rc::new(Fake {
        authorization: Cell::new(Authorization::Authorized),
        asks: Cell::new(0),
    });
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let life = localtake_native_core::Lifecycle::default();
    let builder: macos_input::Builder = Arc::new(move |id, settings, _, admission| {
        admission.check()?;
        assert_eq!(id, "private-mac-input");
        assert_eq!(settings.channels, 1);
        count.fetch_add(1, Ordering::AcqRel);
        Err(audio_source::Error::Unavailable)
    });
    let owner = ui::bind_sources(
        &app,
        fake.clone(),
        ui::Sources::new(devices.clone(), selection.clone(), life.clone(), builder),
    );
    (app, owner, fake, devices, selection, calls, life)
}
fn live(spec: Spec) -> audio_source::LiveFactory {
    let Spec::Audio {
        live_source: Some(live),
        ..
    } = spec
    else {
        panic!()
    };
    live
}
#[test]
fn normal_ui_selects_inertly_and_both_routes_only_become_available_at_freeze() {
    headless(|| {
        let (app, owner, fake, devices, selection, calls, _) = setup();
        assert_eq!(app.get_source_count(), 0);
        assert_eq!(calls.load(Ordering::Acquire), 0);
        assert_eq!(fake.asks.get(), 0);
        devices.present(&app, list(true));
        app.invoke_authorize_microphone(0);
        assert_eq!(app.get_source_error(), "");
        assert_eq!(app.get_source_count(), 1);
        assert_eq!(calls.load(Ordering::Acquire), 0);
        assert_eq!(
            live(selection.lock().unwrap().specs().remove(0))(Instant::now()).err(),
            Some(audio_source::Error::State)
        );
        let (specs, room) = crate::source_choices::freeze(selection.clone()).unwrap();
        assert_eq!(
            live(specs[0].clone())(Instant::now()).err(),
            Some(audio_source::Error::Unavailable)
        );
        assert_eq!(calls.load(Ordering::Acquire), 1);
        owner.shutdown();
        assert_eq!(
            live(specs[0].clone())(Instant::now()).err(),
            Some(audio_source::Error::State)
        );
        drop(room);
        assert_eq!(fake.asks.get(), 0);
        devices.join();
    });
}
#[test]
fn denied_or_unverified_metadata_never_creates_a_microphone_choice() {
    headless(|| {
        let (app, owner, fake, devices, selection, calls, _) = setup();
        devices.present(&app, list(false));
        app.invoke_authorize_microphone(0);
        assert_eq!(selection.lock().unwrap().len(), 0);
        devices.present(&app, list(true));
        fake.authorization.set(Authorization::Denied);
        app.invoke_authorize_microphone(0);
        assert_eq!(selection.lock().unwrap().len(), 0);
        assert!(!app.get_microphone_selection_supported());
        assert_eq!(calls.load(Ordering::Acquire), 0);
        assert_eq!(fake.asks.get(), 0);
        owner.shutdown();
        devices.join();
    });
}
#[test]
fn list_replacement_and_permission_loss_permanently_cancel_old_room_factories() {
    headless(|| {
        let (app, owner, fake, devices, selection, calls, _) = setup();
        devices.present(&app, list(true));
        app.invoke_authorize_microphone(0);
        let (specs, room) = crate::source_choices::freeze(selection.clone()).unwrap();
        let old = live(specs[0].clone());
        devices.present(&app, list(true));
        assert_eq!(old(Instant::now()).err(), Some(audio_source::Error::State));
        drop(room);
        app.invoke_replace_microphone(0, 0);
        let (specs, room) = crate::source_choices::freeze(selection.clone()).unwrap();
        let later = live(specs[0].clone());
        fake.authorization.set(Authorization::Denied);
        app.invoke_refresh_microphone_permission();
        fake.authorization.set(Authorization::Authorized);
        app.invoke_refresh_microphone_permission();
        assert_eq!(
            later(Instant::now()).err(),
            Some(audio_source::Error::State)
        );
        assert_eq!(calls.load(Ordering::Acquire), 0);
        drop(room);
        owner.shutdown();
        devices.join();
    });
}
#[test]
fn preparation_blocks_device_edits_and_short_sleep_cannot_revive_a_choice() {
    headless(|| {
        let (app, owner, _, devices, selection, calls, life) = setup();
        devices.present(&app, list(true));
        app.invoke_authorize_microphone(0);
        let (specs, room) = crate::source_choices::freeze(selection.clone()).unwrap();
        app.set_source_choice_locked(true);
        app.set_recording_phase(1);
        app.invoke_replace_microphone(0, 0);
        assert_eq!(app.get_source_count(), 1);
        assert!(!room.source_updates().has_changed().unwrap());
        life.suspend();
        life.resume();
        assert_eq!(
            live(specs[0].clone())(Instant::now()).err(),
            Some(audio_source::Error::State)
        );
        assert_eq!(calls.load(Ordering::Acquire), 0);
        drop(room);
        assert!(crate::source_choices::freeze(selection).is_none());
        owner.shutdown();
        devices.join();
    });
}

#[test]
fn reselecting_a_microphone_keeps_live_audio_and_has_no_generic_bypass() {
    headless(|| {
        let (app, owner, _, devices, selection, calls, _) = setup();
        devices.present(&app, list(true));
        app.invoke_authorize_microphone(0);
        selection.lock().unwrap().choose_audio(true).unwrap();
        app.invoke_replace_microphone(0, 0);
        // Regression (Paul, 25.11.: no sound from PRIDE): a reselected Mac
        // microphone stays live instead of silently dropping out of the room.
        assert!(selection.lock().unwrap().audio_requested());
        assert!(
            selection
                .lock()
                .unwrap()
                .add(Kind::Input, "private-mac-input".into(), "Generic".into())
                .is_err()
        );
        assert!(
            selection
                .lock()
                .unwrap()
                .replace(0, Kind::Input, "private-mac-input".into(), "Generic".into())
                .is_err()
        );
        assert_eq!(calls.load(Ordering::Acquire), 0);
        owner.shutdown();
        devices.join();
    });
}
