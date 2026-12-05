#[path = "actor_tests.rs"]
mod actor_tests;
#[path = "room_fixtures.rs"]
mod fixtures;
#[path = "listen_tests.rs"]
mod listen_tests;
#[cfg(any(windows, target_os = "macos"))]
#[path = "device_change_tests.rs"]
mod device_changes;
use fixtures::*;
use std::{sync::atomic::Ordering, thread, time::Instant};

#[test]
fn camera_revocation_preserves_actual_duplex_workers_and_existing_microphone_consent() {
    headless(|| async {
        let life = localtake_native_core::Lifecycle::default();
        let h = Harness::with_lifecycle(life.clone(), false);
        h.choose();
        h.app.invoke_choose_audio(true);
        let admitted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let camera = crate::video_source::ios::Camera::selected_under(
            "private-room-camera".into(),
            life,
            admitted.clone(),
        )
        .unwrap();
        h.selection
            .lock()
            .unwrap()
            .add_ios_camera(camera, "Kamera".into())
            .unwrap();
        let fixture = h.driver.fixture(0);
        let mut output = h.port();
        let (specs, room) = h.freeze();
        assert_eq!(specs.len(), 2);
        h.app.invoke_toggle_playback();
        h.ready(&output.audio).await;
        let mut source = h.source(&specs[0], false).await;
        admitted.store(false, Ordering::Release);
        {
            let choices = h.selection.lock().unwrap();
            assert!(!choices.has_camera());
            assert!(choices.has_microphone());
            assert!(choices.audio_requested());
        }
        assert!(output.audio.state().enabled);
        source.close().await.unwrap();
        h.driver.pump();
        let mut original = h.source(&specs[0], true).await;
        assert_eq!(fixture.count("activate"), 1);
        assert_eq!(fixture.count("deactivate"), 0);
        assert_eq!(h.driver.installs.get(), 1);
        assert_eq!(h.outputs.load(Ordering::Acquire), 1);
        original.close().await.unwrap();
        drop(room);
        h.room_ended();
        output.close().await.unwrap();
        h.driver.pump();
        assert_eq!(fixture.count("deactivate"), 1);
        h.app.invoke_remove_source(1);
        assert_eq!(h.selection.lock().unwrap().len(), 1);
        assert_eq!(fixture.count("deactivate"), 1);
        h.app.invoke_remove_source(0);
        assert_eq!(fixture.count("deactivate"), 1);
        assert!(!fixture.occupied());
        h.finish();
    });
}

#[test]
fn ui_choice_and_live_original_live_share_one_real_worker_session_with_playback() {
    headless(|| async {
        let h = Harness::new();
        h.choose();
        let fixture = h.driver.fixture(0);
        assert_eq!(fixture.count("activate"), 0);
        let mut output = h.port();
        assert!(!output.audio.state().enabled);
        let (specs, room) = h.freeze();
        assert_eq!(specs[0].label(), "Mikrofon 1");
        h.app.invoke_toggle_playback();
        h.ready(&output.audio).await;
        for original in [false, true, false] {
            let mut source = h.source(&specs[0], original).await;
            assert_eq!(fixture.count("activate"), 1);
            assert!(fixture.occupied());
            source.close().await.unwrap();
            h.driver.pump();
            assert!(output.audio.state().enabled);
            assert_eq!(fixture.count("deactivate"), 0);
        }
        until(|| h.writes.load(Ordering::Acquire) > 0).await;
        assert_eq!(h.outputs.load(Ordering::Acquire), 1);
        drop(room);
        h.room_ended();
        output.close().await.unwrap();
        h.driver.pump();
        h.app.invoke_remove_source(0);
        assert_eq!(h.app.get_source_count(), 0);
        assert_eq!(fixture.count("deactivate"), 1);
        assert!(!fixture.occupied());
        h.denied(specs[0].clone());
        h.finish();
    });
}
#[test]
fn ui_reselection_waits_both_actual_joins_and_same_uid_cannot_revive_old_room() {
    headless(|| async {
        let h = Harness::new();
        h.choose();
        let old = h.driver.fixture(0);
        let mut output = h.port();
        let (specs, room) = h.freeze();
        h.app.invoke_toggle_playback();
        h.ready(&output.audio).await;
        let mut source = h.source(&specs[0], false).await;
        let input_hold = h.driver.input_end.hold();
        let output_hold = h.output_end.hold();
        source.request_close();
        drop(room);
        h.room_ended();
        until(|| h.driver.input_end.entered() && h.output_end.entered()).await;
        h.app.invoke_remove_source(0);
        assert_eq!(h.app.get_source_count(), 0);
        assert!(h.app.get_source_error().contains("nicht bestätigt beendet"));
        h.app.invoke_authorize_microphone(0);
        assert_eq!(h.driver.installs.get(), 1);
        assert!(old.occupied());
        assert_eq!(old.count("deactivate"), 0);
        drop(input_hold);
        source.close().await.unwrap();
        h.driver.pump();
        assert!(h.retire().is_err(), "output worker still held");
        h.app.invoke_authorize_microphone(0);
        assert_eq!(h.driver.installs.get(), 1);
        assert_eq!(old.count("deactivate"), 0);
        drop(output_hold);
        output.close().await.unwrap();
        h.driver.pump();
        h.app.invoke_authorize_microphone(0);
        assert_eq!(h.driver.installs.get(), 2);
        assert_eq!(old.count("deactivate"), 1);
        assert!(!old.occupied());
        h.denied(specs[0].clone());
        let next = h.driver.fixture(1);
        assert_eq!(next.count("activate"), 0);
        let mut next_output = h.port();
        let (next_specs, next_room) = h.freeze();
        h.app.invoke_toggle_playback();
        h.ready(&next_output.audio).await;
        let mut next_source = h.source(&next_specs[0], false).await;
        assert_eq!(next.count("activate"), 1);
        h.denied(specs[0].clone());
        next_source.close().await.unwrap();
        drop(next_room);
        h.room_ended();
        next_output.close().await.unwrap();
        h.app.invoke_remove_source(0);
        assert_eq!(next.count("deactivate"), 1);
        h.finish();
    });
}
#[test]
fn permission_refresh_revokes_locked_real_room_and_requires_fresh_explicit_recovery() {
    headless(|| async {
        let h = Harness::new();
        h.choose();
        let old = h.driver.fixture(0);
        let mut output = h.port();
        let (specs, room) = h.freeze();
        h.app.invoke_toggle_playback();
        h.ready(&output.audio).await;
        let mut source = h.source(&specs[0], false).await;
        let input_hold = h.driver.input_end.hold();
        h.permission.granted.set(false);
        h.app.invoke_refresh_microphone_permission();
        assert!(h.selection.lock().unwrap().locked());
        assert!(!h.app.get_microphone_selection_supported());
        assert_eq!(old.count("deactivate"), 0);
        h.denied(specs[0].clone());
        source.request_close();
        until(|| h.driver.input_end.entered()).await;
        drop(room);
        h.room_ended();
        output.close().await.unwrap();
        h.driver.pump();
        h.permission.granted.set(true);
        h.app.invoke_refresh_microphone_permission();
        assert!(!h.app.get_microphone_selection_supported());
        let queries = h.permission.queries.get();
        h.app.invoke_query_active_inputs();
        assert_eq!(
            h.permission.queries.get(),
            queries,
            "pending session prevents even an inventory transaction"
        );
        h.app.invoke_authorize_microphone(0);
        assert_eq!(h.driver.installs.get(), 1);
        drop(input_hold);
        source.close().await.unwrap();
        h.driver.pump();
        h.app.invoke_query_active_inputs();
        assert!(h.app.get_microphone_selection_supported());
        assert_eq!(
            h.driver.installs.get(),
            1,
            "query or permission grant cannot select"
        );
        h.app.invoke_authorize_microphone(0);
        assert_eq!(h.driver.installs.get(), 2);
        assert_eq!(old.count("deactivate"), 1);
        h.denied(specs[0].clone());
        h.finish();
    });
}
#[test]
fn actual_session_cleanup_failure_keeps_ui_reselection_blocked_without_native_retry() {
    headless(|| async {
        let h = Harness::new();
        h.choose();
        let fixture = h.driver.fixture(0);
        let mut output = h.port();
        let (specs, room) = h.freeze();
        h.app.invoke_toggle_playback();
        h.ready(&output.audio).await;
        let mut source = h.source(&specs[0], false).await;
        source.close().await.unwrap();
        fixture.fail("deactivate");
        drop(room);
        h.room_ended();
        output.close().await.unwrap();
        h.app.invoke_remove_source(0);
        assert!(!h.app.get_source_error().is_empty());
        assert_eq!(fixture.count("deactivate"), 1);
        assert!(fixture.occupied());
        for _ in 0..2 {
            h.app.invoke_query_active_inputs();
            h.app.invoke_authorize_microphone(0);
        }
        assert_eq!(h.driver.installs.get(), 1);
        assert_eq!(fixture.count("deactivate"), 1);
        assert_eq!(h.app.get_source_count(), 0);
        assert!(!h.app.get_microphone_selection_supported());
        h.denied(specs[0].clone());
        h.finish_retained();
        assert_eq!(fixture.count("deactivate"), 1);
    });
}
#[test]
fn ui_shutdown_cancels_queued_input_and_output_before_any_native_preparation() {
    headless(|| async {
        let h = Harness::new();
        h.choose();
        let fixture = h.driver.fixture(0);
        let mut output = h.port();
        let (specs, room) = h.freeze();
        let spec = specs[0].clone();
        let caller = thread::spawn(move || {
            let crate::media_recorder::Spec::Audio { live_source, .. } = spec else {
                panic!("audio");
            };
            live_source.unwrap()(Instant::now())
        });
        h.app.invoke_toggle_playback();
        // Deliberately do not pump the real bridge: neither request may perform
        // a native preparation once shutdown cancels its Rust tickets.
        until(|| h.driver.both_queued()).await;
        h.ui.shutdown();
        until(|| caller.is_finished()).await;
        assert!(caller.join().unwrap().is_err());
        output.close().await.unwrap();
        drop(room);
        h.room_ended();
        h.retire().unwrap();
        assert_eq!(fixture.count("watch"), 0);
        assert_eq!(fixture.count("activate"), 0);
        assert_eq!(h.outputs.load(Ordering::Acquire), 0);
        assert!(!fixture.occupied());
        let reads = h.permission.reads.get();
        h.app.invoke_query_active_inputs();
        h.app.invoke_authorize_microphone(0);
        assert_eq!(h.permission.reads.get(), reads);
        assert_eq!(h.driver.installs.get(), 1);
        h.finish();
    });
}
