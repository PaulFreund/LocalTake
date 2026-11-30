//! The production recorder/playback factories and main bind/render functions
//! are driven by real Core snapshots. No manual connected/freeze shortcuts.
use super::fixtures::*;
use localtake_native_core::Lifecycle;
use std::sync::atomic::Ordering;
#[path = "actor_fixtures.rs"]
mod actor_fixtures;
use actor_fixtures::*;

#[test]
fn core_disconnect_retains_identity_until_both_real_joins_then_explicit_same_uid_resume() {
    headless(|| async {
        let life = Lifecycle::default();
        let h = Harness::with_lifecycle(life.clone(), true);
        let mut core = Core::new(&h, life);
        h.choose();
        h.app.invoke_choose_audio(true);
        core.create(&h);
        let first = core.connected(&h).await;
        let identity = core.identity(&first);
        identity.held();
        core.media(&h, 1, 1).await;
        let old = h.driver.fixture(0);
        let input = h.driver.input_end.hold();
        let output = h.output_end.hold();
        h.app.invoke_disconnect_room();
        until(|| {
            core.tick(&h, true);
            h.driver.input_end.entered() && h.output_end.entered()
        })
        .await;
        identity.held();
        assert!(h.app.get_source_choice_locked());
        h.app.invoke_replace_microphone(0, 0);
        assert_eq!(h.driver.installs.get(), 1);
        assert_eq!(old.count("deactivate"), 0);
        drop(input);
        until(|| h.driver.source_ends.load(Ordering::Acquire) == 1).await;
        core.tick(&h, true);
        identity.held();
        assert!(h.retire().is_err());
        assert_eq!(old.count("deactivate"), 0);
        drop(output);
        core.disconnected(&h).await;
        identity.free();
        assert_eq!(h.driver.capture_starts.load(Ordering::Acquire), 1);
        h.app.invoke_remove_source(0);
        assert_eq!(old.count("deactivate"), 1);
        assert!(!old.occupied());
        h.choose();
        h.app.invoke_choose_audio(true);
        h.app.invoke_resume_room(identity.key.clone().into());
        let resumed = core.connected(&h).await;
        identity.resumed(&resumed);
        core.media(&h, 2, 2).await;
        assert_eq!(h.driver.installs.get(), 2);
        core.no_originals();
        core.finish(&h).await;
        identity.free();
        assert_eq!(h.driver.source_ends.load(Ordering::Acquire), 2);
        assert_eq!(h.driver.fixture(1).count("deactivate"), 1);
    });
}

#[test]
fn core_fast_scene_cycle_keeps_lease_through_media_end_and_ui_requires_fresh_choice_and_ack() {
    headless(|| async {
        let life = Lifecycle::default();
        let h = Harness::with_lifecycle(life.clone(), true);
        let mut core = Core::new(&h, life.clone());
        h.choose();
        h.app.invoke_choose_audio(true);
        core.create(&h);
        let first = core.connected(&h).await;
        let identity = core.identity(&first);
        core.media(&h, 1, 1).await;
        let input = h.driver.input_end.hold();
        let output = h.output_end.hold();
        life.suspend();
        life.resume();
        until(|| {
            core.tick(&h, true);
            h.driver.input_end.entered() && h.output_end.entered()
        })
        .await;
        identity.held();
        let s = core.tick(&h, true);
        assert_eq!(s.lifecycle.generation, 1);
        assert!(s.lifecycle.reopen_required && s.busy);
        h.app.invoke_query_active_inputs();
        assert_eq!(h.driver.installs.get(), 1);
        drop(output);
        core.tick(&h, true);
        identity.held();
        assert!(h.retire().is_err());
        drop(input);
        let closed = core.disconnected(&h).await;
        assert!(closed.lifecycle.reopen_required);
        assert!(!closed.lifecycle.suspended);
        identity.free();
        assert_eq!(h.driver.capture_starts.load(Ordering::Acquire), 1);
        assert_eq!(h.outputs.load(Ordering::Acquire), 1);
        // Permission/lifecycle refresh retires the old room, never selects it.
        h.app.invoke_query_active_inputs();
        assert_eq!(h.driver.installs.get(), 1);
        assert_eq!(h.app.get_source_count(), 0);
        h.app.invoke_authorize_microphone(0);
        assert_eq!(h.driver.installs.get(), 2);
        h.app.invoke_choose_audio(true);
        // main::submit supplies ConfirmLifecycle from the actual rendered
        // generation; the ordinary UI callback explicitly resumes this room.
        h.app.invoke_resume_room(identity.key.clone().into());
        let resumed = core.connected(&h).await;
        assert!(!resumed.lifecycle.reopen_required);
        identity.resumed(&resumed);
        core.media(&h, 2, 2).await;
        core.no_originals();
        core.finish(&h).await;
        identity.free();
    });
}

#[test]
fn actual_session_close_cancels_core_factory_wait_before_worker_join_or_sdk_preparation() {
    headless(|| async {
        let life = Lifecycle::default();
        let h = Harness::with_lifecycle(life.clone(), true);
        let mut core = Core::new(&h, life);
        h.choose();
        h.app.invoke_choose_audio(true);
        core.create(&h);
        // Do not deliver the bridge. The real recorder/actor thread, rather
        // than a manually called Source factory, reaches the waiting request.
        until(|| {
            core.tick(&h, false);
            h.driver.input_queued()
        })
        .await;
        let old = h.driver.fixture(0);
        let before = core.close.evidence();
        assert!(before.attached && !before.worker_joined && !before.selections_retired);
        assert_eq!(old.count("activate"), 0);
        core.close.request();
        assert!(core.close.evidence().stop_sent);
        assert!(!core.close.evidence().worker_joined);
        // SessionClose's real cancel-before-stop hook releases the bounded
        // main-thread request before entering its actual thread-join barrier.
        core.finish(&h).await;
        let ended = core.close.evidence();
        assert!(ended.worker_joined && ended.selections_retired);
        assert_eq!(old.count("watch"), 0);
        assert_eq!(old.count("activate"), 0);
        assert_eq!(h.driver.capture_starts.load(Ordering::Acquire), 0);
        assert_eq!(h.outputs.load(Ordering::Acquire), 0);
        assert!(!old.occupied());
        assert_eq!(h.app.get_source_count(), 1); // UI is closed, not re-rendered.
        assert_eq!(h.selection.lock().unwrap().len(), 0);
        core.no_originals();
    });
}
