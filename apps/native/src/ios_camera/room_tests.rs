use super::*;
use crate::{
    device_ui,
    source_choices::{self, Selection},
};

fn staged() -> (
    StudioWindow,
    Rc<Ui<Rc<Fake>>>,
    Rc<Fake>,
    Lifecycle,
    Selection,
    Rc<device_ui::DeviceUi>,
) {
    let (app, ui, fake, life, _) = setup();
    let choices: Selection = Default::default();
    choices
        .lock()
        .unwrap()
        .add(
            Kind::Input,
            "private-audio".into(),
            "Gewähltes Mikrofon".into(),
        )
        .unwrap();
    choices.lock().unwrap().choose_audio(true).unwrap();
    let devices = device_ui::bind_with_selection(&app, choices.clone());
    ui.attach_sources(&app, choices.clone());
    (app, ui, fake, life, choices, devices)
}
#[test]
fn staged_binding_and_camera_query_preserve_the_existing_audio_choice() {
    headless(|_| {
        let (app, _ui, fake, _, choices, devices) = staged();
        assert_eq!(fake.reads.get(), 0);
        assert_eq!(fake.queries.get(), 0);
        assert!(choices.lock().unwrap().has_microphone());
        assert!(choices.lock().unwrap().audio_requested());
        app.invoke_query_ios_cameras();
        assert!(app.get_camera_selection_supported());
        assert_eq!(app.get_camera_labels().row_count(), 2);
        assert_eq!(choices.lock().unwrap().len(), 1);
        assert!(choices.lock().unwrap().audio_requested());
        app.invoke_authorize_camera(1);
        assert_eq!(app.get_source_count(), 2);
        assert!(app.get_source_error().is_empty());
        let c = choices.lock().unwrap();
        assert!(c.has_camera() && c.has_microphone() && c.audio_requested());
        // The explicitly chosen camera is live in the room (Paul, 25.11.).
        assert!(c.live_requested());
        assert!(c.rows()[1].contains("Kamera 1"));
        assert!(!c.rows().join("").contains("private-camera"));
        drop(c);
        assert_eq!(fake.asks.get(), 0);
        devices.join();
    });
}
#[test]
fn camera_recovery_maps_previous_device_by_id_after_catalog_changes() {
    headless(|_| {
        let (app, ui, _, _, choices, devices) = staged();
        *ui.devices.borrow_mut() = Some(devices.clone());
        app.invoke_query_ios_cameras();
        app.invoke_authorize_camera(1);
        assert_eq!(app.get_camera_choice(), 1);
        let old = ("private-camera-a".into(), "Kamera".into());
        let current = ("private-camera-b".into(), "Kamera".into());
        devices.present_ios_cameras(&app, vec![old.clone(), current.clone()]);

        app.invoke_update_camera_recovery("private-camera-a".into());
        assert!(app.get_camera_recovery_active());
        assert_eq!(app.get_previous_camera_choice(), 0);
        assert_eq!(app.get_camera_choice(), 1);
        devices.present_ios_cameras(&app, vec![current.clone(), old.clone()]);
        assert_eq!(app.get_previous_camera_choice(), 1);
        assert_eq!(app.get_camera_choice(), 0);
        devices.present_ios_cameras(&app, vec![current.clone()]);
        assert!(app.get_camera_recovery_active());
        assert_eq!(app.get_previous_camera_choice(), -1);
        assert_eq!(
            choices.lock().unwrap().device_ids()[1].1,
            "private-camera-b"
        );
        devices.present_ios_cameras(&app, vec![old, current]);
        assert_eq!(app.get_previous_camera_choice(), 0);
        app.invoke_update_camera_recovery("".into());
        assert!(!app.get_camera_recovery_active());
        assert_eq!(app.get_previous_camera_choice(), -1);
        devices.join();
    });
}
#[test]
fn one_room_consumes_camera_choice_and_same_uid_requires_new_explicit_consent() {
    headless(|_| {
        let (app, _ui, _fake, _, choices, devices) = staged();
        app.invoke_query_ios_cameras();
        app.invoke_authorize_camera(0);
        app.invoke_choose_live(true);
        assert!(choices.lock().unwrap().live_requested());
        let (_, room) = source_choices::freeze(choices.clone()).unwrap();
        assert!(source_choices::freeze(choices.clone()).is_none());
        drop(room);
        device_ui::render_selection(&app, &choices);
        assert!(!app.get_live_can_request());
        assert!(!app.get_live_requested());
        assert!(source_choices::freeze(choices.clone()).is_none());
        app.invoke_replace_camera(1, 0);
        assert!(app.get_source_error().is_empty());
        assert!(choices.lock().unwrap().has_camera());
        // The same-uid reselection is an explicit choice; the live choice stays.
        assert!(choices.lock().unwrap().live_requested());
        app.invoke_choose_live(true);
        let (_, room) = source_choices::freeze(choices.clone()).unwrap();
        drop(room);
        assert!(source_choices::freeze(choices.clone()).is_none());
        devices.join();
    });
}
#[test]
fn permission_or_scene_revocation_disables_camera_while_audio_consent_is_preserved() {
    headless(|_| {
        for scene in [false, true] {
            let (app, ui, fake, life, choices, devices) = staged();
            app.invoke_query_ios_cameras();
            app.invoke_authorize_camera(0);
            app.invoke_choose_live(true);
            if scene {
                life.suspend();
                life.resume();
            } else {
                fake.snapshot.set(Snapshot {
                    authorization: 2,
                    ..granted()
                });
            }
            app.invoke_refresh_camera_permission();
            assert!(!app.get_live_can_request());
            assert!(!app.get_live_requested());
            assert!(!app.get_camera_selection_supported());
            let c = choices.lock().unwrap();
            assert!(!c.has_camera());
            assert!(c.has_microphone() && c.audio_requested());
            assert!(c.rows()[1].contains("erneut auswählen"));
            drop(c);
            assert!(source_choices::freeze(choices.clone()).is_none());
            ui.shutdown();
            devices.join();
        }
    });
}
#[test]
fn forced_callbacks_during_bound_room_never_query_replace_or_reopen_camera() {
    headless(|_| {
        let (app, _ui, fake, _, choices, devices) = staged();
        app.invoke_query_ios_cameras();
        app.invoke_authorize_camera(0);
        let (_, room) = source_choices::freeze(choices.clone()).unwrap();
        app.set_connected(true);
        app.set_source_choice_locked(true);
        let reads = fake.reads.get();
        app.invoke_query_ios_cameras();
        app.invoke_authorize_camera(1);
        app.invoke_replace_camera(1, 1);
        app.invoke_request_camera_permission();
        assert_eq!(fake.reads.get(), reads);
        assert_eq!(choices.lock().unwrap().len(), 2);
        assert!(
            choices
                .lock()
                .unwrap()
                .replace_ios_camera(
                    1,
                    Camera::selected("new-camera".into(), Lifecycle::default()).unwrap(),
                    "new".into()
                )
                .is_err()
        );
        drop(room);
        app.set_connected(false);
        app.set_source_choice_locked(false);
        devices.join();
    });
}
#[test]
fn replacing_and_removing_camera_never_removes_or_reauthorizes_microphone() {
    headless(|_| {
        let (app, _ui, fake, _, choices, devices) = staged();
        app.invoke_query_ios_cameras();
        app.invoke_authorize_camera(0);
        app.invoke_choose_live(true);
        app.invoke_replace_camera(0, 1);
        assert!(!app.get_source_error().is_empty());
        assert_eq!(choices.lock().unwrap().len(), 2);
        app.invoke_replace_camera(1, 1);
        assert!(app.get_source_error().is_empty());
        // A replacement keeps the existing live choice.
        assert!(choices.lock().unwrap().live_requested());
        app.invoke_remove_source(1);
        assert_eq!(app.get_source_count(), 1);
        assert!(choices.lock().unwrap().has_microphone());
        assert!(choices.lock().unwrap().audio_requested());
        assert_eq!(fake.asks.get(), 0);
        devices.join();
    });
}
#[test]
fn stale_bound_room_can_mute_but_forced_toggle_cannot_reenable_camera() {
    headless(|_| {
        let (app, _ui, fake, _, choices, devices) = staged();
        app.invoke_query_ios_cameras();
        app.invoke_authorize_camera(0);
        app.invoke_choose_live(true);
        let (_, mut room) = source_choices::freeze(choices.clone()).unwrap();
        let camera = localtake_native_core::live::Camera::default();
        room.bind_live(camera.clone());
        assert!(camera.state().enabled);
        fake.snapshot.set(Snapshot {
            authorization: 2,
            ..granted()
        });
        app.invoke_refresh_camera_permission();
        app.invoke_toggle_live();
        assert!(!camera.state().enabled);
        app.invoke_toggle_live();
        assert!(!camera.state().enabled);
        assert!(!app.get_source_error().is_empty());
        drop(room);
        devices.join();
    });
}
#[test]
fn native_status_reads_and_reentrant_close_stay_outside_shared_selection_mutex() {
    headless(|_| {
        let (app, ui, fake, _, choices, devices) = staged();
        app.invoke_query_ios_cameras();
        let check = choices.clone();
        *fake.snapshot_hook.borrow_mut() =
            Some(Box::new(move || assert!(check.try_lock().is_ok())));
        app.invoke_authorize_camera(0);
        assert!(choices.lock().unwrap().has_camera());
        app.invoke_remove_source(1);
        let weak = Rc::downgrade(&ui);
        *fake.snapshot_hook.borrow_mut() =
            Some(Box::new(move || weak.upgrade().unwrap().shutdown()));
        let reads = fake.reads.get();
        app.invoke_authorize_camera(0);
        assert_eq!(fake.reads.get(), reads + 1);
        assert!(!choices.lock().unwrap().has_camera());
        assert!(choices.lock().unwrap().has_microphone());
        devices.join();
    });
}
#[test]
fn shutdown_during_query_never_performs_a_second_native_read_or_installs_a_choice() {
    headless(|_| {
        let (app, ui, fake, _, choices, devices) = staged();
        let weak = Rc::downgrade(&ui);
        *fake.query_hook.borrow_mut() = Some(Box::new(move || weak.upgrade().unwrap().shutdown()));
        app.invoke_query_ios_cameras();
        let reads = fake.reads.get();
        app.invoke_refresh_camera_permission();
        app.invoke_authorize_camera(0);
        assert_eq!(fake.reads.get(), reads);
        assert_eq!(fake.queries.get(), 1);
        assert!(!app.get_devices_busy());
        assert!(!choices.lock().unwrap().has_camera());
        assert!(choices.lock().unwrap().has_microphone());
        devices.join();
    });
}
