//! Real Slint callbacks and one-use room freeze, with a fake SDK angle sample.
use super::*;
use crate::{device_ui, media_recorder::Spec, source_choices, video_source};
use localtake_native_core::Quality;

struct Angles {
    value: Cell<Option<Orientation>>,
    ids: RefCell<Vec<String>>,
    hook: RefCell<Option<Box<dyn Fn()>>>,
}
struct Auto(Rc<Fake>, Rc<Angles>);
impl Backend for Auto {
    type KeepAlive = Keep;
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }
    fn request(&self, reply: impl Fn(bool) + Send + Sync + 'static) -> Result<Keep, NotStarted> {
        self.0.request(reply)
    }
    fn inventory(&self) -> Inventory {
        self.0.inventory()
    }
    fn orientation(&self, id: &str) -> Result<Orientation, String> {
        self.1.ids.borrow_mut().push(id.into());
        if let Some(hook) = self.1.hook.borrow_mut().take() {
            hook();
        }
        self.1
            .value
            .get()
            .ok_or("synthetic angle unavailable".into())
    }
}
fn automatic() -> (StudioWindow, Rc<Ui<Auto>>, Rc<Fake>, Lifecycle, Rc<Angles>) {
    let (app, previous, fake, life, _) = setup();
    drop(previous);
    let angles = Rc::new(Angles {
        value: Cell::new(Some(Orientation::Portrait270)),
        ids: RefCell::default(),
        hook: RefCell::default(),
    });
    let (owner, _) = requests::Owner::test_pair();
    let ui = bind_inner(
        &app,
        life.clone(),
        Auto(fake.clone(), angles.clone()),
        owner,
    );
    (app, ui, fake, life, angles)
}
fn routes() -> OriginalRoutes {
    (
        Arc::new(|_, _| Arc::new(|_| Err(video_source::Error::Unavailable))),
        Arc::new(|_, _| Arc::new(|_, _, _| Err(video_source::Error::Unavailable))),
    )
}

#[test]
fn automatic_choice_samples_only_explicit_listed_camera_and_freezes_all_four_angles() {
    for mode in [
        Orientation::Sensor,
        Orientation::Portrait,
        Orientation::Sensor180,
        Orientation::Portrait270,
    ] {
        headless(move |_| {
            let (app, ui, fake, _, angles) = automatic();
            angles.value.set(Some(mode));
            let choices: source_choices::Selection = Default::default();
            let devices = device_ui::bind_with_selection(&app, choices.clone());
            ui.attach_sources_with(&app, choices.clone(), Some(routes()));
            app.invoke_set_ios_camera_automatic(true);
            assert!(angles.ids.borrow().is_empty());
            assert_eq!(
                (fake.reads.get(), fake.queries.get(), fake.asks.get()),
                (0, 0, 0)
            );
            app.invoke_query_ios_cameras();
            assert!(angles.ids.borrow().is_empty());
            assert!(ui.select(-1).is_err());
            assert!(ui.select(2).is_err());
            assert!(angles.ids.borrow().is_empty());
            app.invoke_authorize_camera(1);
            assert!(app.get_source_error().is_empty());
            assert_eq!(&*angles.ids.borrow(), &["private-camera-b"]);
            // The explicitly chosen camera is live in the room (Paul, 25.11.).
            assert!(choices.lock().unwrap().live_requested());
            let (specs, room) = source_choices::freeze(choices.clone()).unwrap();
            let Spec::IosCamera {
                orientation,
                settings,
                ..
            } = &specs[0]
            else {
                panic!("iOS original")
            };
            assert_eq!(*orientation, mode);
            for q in [Quality::P720, Quality::P1080, Quality::P2160] {
                let s = settings(q);
                assert_eq!(s.height > s.width, mode.portrait());
                assert!(mode.validate(s).is_ok());
            }
            angles.value.set(Some(Orientation::Sensor));
            app.invoke_replace_camera(0, 0);
            assert_eq!(angles.ids.borrow().len(), 1);
            app.invoke_set_ios_camera_automatic(false);
            app.invoke_set_ios_camera_portrait(true);
            assert!(app.get_ios_camera_automatic());
            assert_eq!(*orientation, mode);
            assert!(source_choices::freeze(choices.clone()).is_none());
            app.set_connected(true);
            app.set_source_choice_locked(true);
            app.set_recording_phase(2);
            app.invoke_replace_camera(0, 0);
            assert!(app.get_source_error().is_empty(), "{}", app.get_source_error());
            assert_eq!(&*angles.ids.borrow(), &["private-camera-b", "private-camera-a"]);
            let sources = room.source_updates();
            let current = sources.borrow();
            let Spec::IosCamera { orientation: next, .. } = &current[0] else {
                panic!("iOS replacement original")
            };
            assert_eq!(*next, Orientation::Sensor);
            assert_eq!(*orientation, mode);
            drop(current);
            drop(room);
            ui.shutdown();
            devices.join();
        });
    }
}

#[test]
fn unavailable_angle_never_substitutes_manual_orientation_or_grants_live() {
    headless(|_| {
        let (app, ui, _, _, angles) = automatic();
        let choices: source_choices::Selection = Default::default();
        let devices = device_ui::bind_with_selection(&app, choices.clone());
        ui.attach_sources_with(&app, choices.clone(), Some(routes()));
        app.invoke_set_ios_camera_automatic(true);
        app.invoke_query_ios_cameras();
        angles.value.set(None);
        app.invoke_authorize_camera(0);
        assert!(app.get_source_error().contains("angle unavailable"));
        assert!(!choices.lock().unwrap().has_camera());
        assert!(!choices.lock().unwrap().live_requested());
        app.invoke_set_ios_camera_automatic(false);
        assert!(!app.get_camera_selection_supported());
        assert!(ui.select(0).is_err());
        ui.shutdown();
        devices.join();
    });
}

#[test]
fn sampling_permission_or_lifecycle_loss_revokes_the_complete_catalog() {
    for suspend in [false, true] {
        headless(move |_| {
            let (app, ui, fake, life, angles) = automatic();
            app.invoke_set_ios_camera_automatic(true);
            app.invoke_query_ios_cameras();
            let f = fake.clone();
            *angles.hook.borrow_mut() = Some(Box::new(move || {
                if suspend {
                    life.suspend();
                    life.resume();
                } else {
                    f.snapshot.set(Snapshot {
                        authorization: 2,
                        ..granted()
                    });
                }
            }));
            assert!(ui.select(0).is_err());
            assert!(ui.catalog.borrow().is_none());
            assert!(!app.get_camera_selection_supported());
            assert_eq!(angles.ids.borrow().len(), 1);
            ui.shutdown();
        });
    }
}

#[test]
fn automatic_mode_revokes_old_factory_consent_and_obeys_each_busy_gate() {
    headless(|_| {
        let (app, ui, fake, life, angles) = automatic();
        app.invoke_query_ios_cameras();
        let (old, _) = ui.select(0).unwrap();
        app.invoke_set_ios_camera_automatic(true);
        assert!(!old.current());
        assert!(ui.select(0).is_err());
        for gate in 0..11 {
            match gate {
                0 => app.set_connected(true),
                1 => app.set_busy(true),
                2 => app.set_source_choice_locked(true),
                3 => app.set_screen_handover_pending(true),
                4 => app.set_devices_busy(true),
                5 => app.set_export_running(true),
                6 => app.set_folder_picker_open(true),
                7 => app.set_document_export_active(true),
                8 => app.set_camera_permission_pending(true),
                9 => app.set_microphone_permission_pending(true),
                _ => life.suspend(),
            }
            app.invoke_set_ios_camera_automatic(false);
            assert!(app.get_ios_camera_automatic());
            app.set_connected(false);
            app.set_busy(false);
            app.set_source_choice_locked(false);
            app.set_screen_handover_pending(false);
            app.set_devices_busy(false);
            app.set_export_running(false);
            app.set_folder_picker_open(false);
            app.set_document_export_active(false);
            app.set_camera_permission_pending(false);
            app.set_microphone_permission_pending(false);
            life.resume();
        }
        assert!(angles.ids.borrow().is_empty());
        assert_eq!((fake.queries.get(), fake.asks.get()), (1, 0));
        ui.shutdown();
    });
}
