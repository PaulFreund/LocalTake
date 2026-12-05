//! The real UI callbacks and one-use freeze, without any device registration.
use super::*;
use crate::{device_ui, media_recorder::Spec, source_choices, video_source};
use localtake_native_core::Quality;

#[test]
fn portrait_choice_is_inert_and_freezes_matching_original_quality() {
    headless(|_| {
        let (app, ui, fake, _, _) = setup();
        let choices: source_choices::Selection = Default::default();
        let devices = device_ui::bind_with_selection(&app, choices.clone());
        let builds = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let live_builds = builds.clone();
        let original_builds = builds.clone();
        ui.attach_sources_with(
            &app,
            choices.clone(),
            Some((
                Arc::new(move |camera, _| {
                    assert_eq!(camera.orientation(), Orientation::Portrait);
                    live_builds.fetch_add(1, Ordering::AcqRel);
                    Arc::new(|_| Err(video_source::Error::Unavailable))
                }),
                Arc::new(move |camera, _| {
                    assert_eq!(camera.orientation(), Orientation::Portrait);
                    original_builds.fetch_add(1, Ordering::AcqRel);
                    Arc::new(|_, _, _| Err(video_source::Error::Unavailable))
                }),
            )),
        );
        app.invoke_set_ios_camera_portrait(true);
        assert!(app.get_ios_camera_portrait());
        assert_eq!(
            (fake.reads.get(), fake.queries.get(), fake.asks.get()),
            (0, 0, 0)
        );
        app.invoke_query_ios_cameras();
        app.invoke_authorize_camera(0);
        assert!(app.get_source_error().is_empty());
        assert_eq!(builds.load(Ordering::Acquire), 0);
        let (current, _) = ui.select(0).unwrap();
        let (specs, room) = source_choices::freeze(choices.clone()).unwrap();
        assert_eq!(builds.load(Ordering::Acquire), 2);
        let Spec::IosCamera {
            settings, label, ..
        } = &specs[0]
        else {
            panic!("iOS original route");
        };
        assert_eq!(label, "Kamera 1");
        assert_eq!(
            (
                settings(Quality::P720).width,
                settings(Quality::P720).height
            ),
            (720, 1280)
        );
        assert_eq!(
            (
                settings(Quality::P1080).width,
                settings(Quality::P1080).height
            ),
            (1080, 1920)
        );
        // The explicitly chosen camera is live in the room (Paul, 25.11.).
        assert!(choices.lock().unwrap().live_requested());
        assert!(source_choices::freeze(choices.clone()).is_none());
        assert!(ui.select(0).is_err());
        // Deliberately stale UI flags: the real room authority alone must
        // prevent a mode change and leave current factory copies admitted.
        assert!(!app.get_connected() && !app.get_source_choice_locked());
        app.invoke_set_ios_camera_portrait(false);
        assert!(app.get_ios_camera_portrait());
        assert!(current.current());
        assert!(choices.lock().unwrap().locked());
        assert_eq!(builds.load(Ordering::Acquire), 2);
        drop(room);
        ui.shutdown();
        devices.join();
    });
}

#[test]
fn mode_change_revokes_old_copies_and_needs_new_camera_and_live_consent() {
    headless(|_| {
        let (app, ui, fake, _, _) = setup();
        let choices: source_choices::Selection = Default::default();
        let devices = device_ui::bind_with_selection(&app, choices.clone());
        ui.attach_sources(&app, choices.clone());
        app.invoke_query_ios_cameras();
        let (old, _) = ui.select(0).unwrap();
        app.invoke_authorize_camera(0);
        app.invoke_choose_live(true);
        assert!(choices.lock().unwrap().live_requested());
        let reads = fake.reads.get();
        app.invoke_set_ios_camera_portrait(true);
        assert!(!old.current());
        assert!(!choices.lock().unwrap().has_camera());
        assert!(!app.get_live_can_request());
        assert!(!app.get_camera_selection_supported());
        assert!(source_choices::freeze(choices.clone()).is_none());
        assert_eq!(fake.reads.get(), reads);
        assert_eq!(fake.queries.get(), 1);
        *fake.list.borrow_mut() = list(&["private-camera-a"]);
        app.invoke_query_ios_cameras();
        app.invoke_replace_camera(0, 0);
        assert!(app.get_source_error().is_empty());
        assert!(choices.lock().unwrap().has_camera());
        // The new explicit camera choice is the live consent again.
        assert!(choices.lock().unwrap().live_requested());
        assert_eq!(ui.select(0).unwrap().0.orientation(), Orientation::Portrait);
        assert_eq!(fake.asks.get(), 0);
        ui.shutdown();
        devices.join();
    });
}

#[test]
fn camera_mode_stays_frozen_during_room_and_each_existing_busy_gate() {
    headless(|_| {
        let (app, ui, fake, life, _) = setup();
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
            app.invoke_set_ios_camera_portrait(true);
            assert!(!app.get_ios_camera_portrait());
            assert_eq!(ui.orientation.get(), Orientation::Sensor);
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
        assert_eq!(
            (fake.reads.get(), fake.queries.get(), fake.asks.get()),
            (0, 0, 0)
        );
        ui.shutdown();
    });
}

#[test]
fn selected_portrait_camera_freezes_2160p_host_quality_without_opening_a_source() {
    headless(|_| {
        let (app, ui, fake, _, _) = setup();
        let choices: source_choices::Selection = Default::default();
        let devices = device_ui::bind_with_selection(&app, choices.clone());
        ui.attach_sources_with(
            &app,
            choices.clone(),
            Some((
                Arc::new(|_, _| Arc::new(|_| Err(video_source::Error::Unavailable))),
                Arc::new(|_, _| Arc::new(|_, _, _| Err(video_source::Error::Unavailable))),
            )),
        );
        app.invoke_set_ios_camera_portrait(true);
        app.invoke_query_ios_cameras();
        app.invoke_authorize_camera(0);
        assert!(app.get_source_error().is_empty());
        let (specs, room) = source_choices::freeze(choices.clone()).unwrap();
        let Spec::IosCamera { settings, .. } = &specs[0] else {
            panic!("portrait camera route")
        };
        let profile = settings(Quality::P2160);
        assert_eq!(
            (profile.width, profile.height, profile.bitrate),
            (2160, 3840, 50_000_000)
        );
        assert_eq!(profile.frame_bytes().unwrap(), 12_441_600);
        assert!(choices.lock().unwrap().locked());
        assert!(choices.lock().unwrap().live_requested());
        assert_eq!(fake.asks.get(), 0);
        drop(room);
        ui.shutdown();
        devices.join();
    });
}
