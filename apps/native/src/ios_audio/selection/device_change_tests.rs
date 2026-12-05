use super::fixtures::{Harness, headless, headless_with_recorder, until};
use crate::media_recorder::device_test_room::Room;
use localtake_native_core::{
    Quality,
    originals::{Archive, SourceState},
    recording::{Input, Phase, RecorderSnapshot},
};
use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

fn pump(h: &Harness) {
    h.driver.pump();
    slint::platform::update_timers_and_animations();
}

async fn wait_room(
    h: &Harness,
    room: &mut Room,
    ready: impl FnMut(&RecorderSnapshot) -> bool,
) -> RecorderSnapshot {
    let main = async {
        loop {
            pump(h);
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    };
    tokio::select! {
        state = room.wait(ready) => state,
        _ = main => unreachable!(),
    }
}

#[test]
fn room_microphone_handover_joins_both_workers_and_saves_one_take() {
    headless_with_recorder(|| async {
        let h = Harness::room_changes();
        h.choose();
        let mut output = h.port();
        let (initial, consent) = h.freeze();
        let changes = consent.source_updates();
        assert!(h.app.get_ios_room_inputs_supported());
        h.app.invoke_toggle_playback();
        h.ready(&output.audio).await;

        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path().join("archive")).unwrap());
        let (plan, start, _) = crate::video_source::macos::original_tests::plans(800);
        let mut room = Room::start(
            root.path(),
            archive.clone(),
            plan.clone(),
            initial.clone(),
            changes,
        )
        .await;
        room.commands
            .send(Input::Prepare {
                plan: plan.clone(),
                quality: Quality::P720,
            })
            .await
            .unwrap();
        wait_room(&h, &mut room, |s| s.phase == Phase::Prepared).await;
        h.app.set_recording_phase(1);
        h.app.invoke_replace_microphone(0, 1);
        assert_eq!(h.app.get_source_count(), 1);
        assert_eq!(h.driver.installs.get(), 1);
        room.commands
            .send(Input::Start(start.clone()))
            .await
            .unwrap();
        let recording = |count: usize| {
            move |s: &RecorderSnapshot| {
                s.status.as_ref().is_some_and(|t| {
                    t.sources.len() == count
                        && t.sources[count - 1].state == SourceState::Recording
                        && t.sources[count - 1].captured_seconds > 0.0
                })
            }
        };
        assert_eq!(
            wait_room(&h, &mut room, recording(1)).await.recording_id,
            Some(plan.recording_id())
        );
        h.app.set_recording_phase(2);
        h.app.invoke_query_active_inputs();
        assert_eq!(h.driver.fixture(0).count("deactivate"), 0);
        assert_eq!(h.app.get_microphone_choice(), 0);
        tokio::time::sleep(Duration::from_millis(160)).await;

        let input_hold = h.driver.input_end.hold();
        let output_hold = h.output_end.hold();
        let old = h.driver.fixture(0);
        h.app.invoke_replace_microphone(0, 1);
        assert!(h.app.get_ios_input_changing());
        assert!(!output.audio.state().enabled);
        until(|| {
            pump(&h);
            h.driver.input_end.entered() && h.output_end.entered()
        })
        .await;
        assert_eq!(h.driver.installs.get(), 1);
        h.denied(initial[0].clone());
        drop(input_hold);
        wait_room(&h, &mut room, |s| {
            s.status
                .as_ref()
                .is_some_and(|t| t.sources.len() == 1 && t.sources[0].state == SourceState::Saved)
        })
        .await;
        pump(&h);
        assert!(old.occupied());
        assert!(h.app.get_ios_input_changing());
        assert_eq!(h.driver.installs.get(), 1);
        assert_eq!(old.count("deactivate"), 0);
        drop(output_hold);

        let next = wait_room(&h, &mut room, recording(2)).await;
        assert_eq!(next.recording_id, Some(plan.recording_id()));
        assert_eq!(old.count("deactivate"), 1);
        assert_eq!(h.driver.installs.get(), 2);
        assert_eq!(h.app.get_microphone_choice(), 1);
        assert!(!h.app.get_ios_input_changing());
        assert!(!output.audio.state().enabled);
        h.app.invoke_toggle_playback();
        h.ready(&output.audio).await;
        tokio::time::sleep(Duration::from_millis(160)).await;

        h.app.invoke_remove_source(0);
        until(|| {
            pump(&h);
            !h.app.get_ios_input_changing()
        })
        .await;
        assert_eq!(h.app.get_source_count(), 0);
        assert_eq!(h.driver.installs.get(), 3);
        assert!(!output.audio.state().enabled);
        h.app.invoke_toggle_playback();
        h.ready(&output.audio).await;
        let receive_only = h.driver.output_fixture(2);
        assert_eq!(receive_only.count("playback_category"), 1);
        assert_eq!(h.outputs.load(Ordering::Acquire), 3);

        h.app.invoke_authorize_microphone(0);
        let added = wait_room(&h, &mut room, recording(3)).await;
        assert_eq!(added.recording_id, Some(plan.recording_id()));
        assert_eq!(receive_only.count("deactivate"), 1);
        assert_eq!(h.driver.installs.get(), 4);
        assert!(!output.audio.state().enabled);
        tokio::time::sleep(Duration::from_millis(160)).await;
        room.commands
            .send(Input::Stop(start.stop_source_at(Instant::now()).unwrap()))
            .await
            .unwrap();
        let finished = wait_room(&h, &mut room, |s| s.phase == Phase::Finished).await;
        assert_eq!(
            finished.status.unwrap().state,
            SourceState::Saved,
            "{}",
            finished.reason
        );
        room.close().await;
        let report = archive
            .scan(plan.recording_id(), plan.participant_id())
            .unwrap();
        assert!(
            report.complete && report.coverage_verified,
            "{:?}",
            report.issues
        );
        assert_eq!(report.tracks.len(), 3);
        assert_eq!(report.recording.track_windows.len(), 3);
        let track = |label| report.tracks.iter().find(|t| t.label == label).unwrap();
        assert_eq!(track("Mikrofon 1").sample_rate, Some(48_000));
        assert_eq!(track("Mikrofon 1").channels, Some(2));
        assert_eq!(track("Mikrofon 1 (2)").sample_rate, Some(44_100));
        assert_eq!(track("Mikrofon 1 (2)").channels, Some(1));
        let window = |label| {
            let track = track(label);
            report
                .recording
                .track_windows
                .iter()
                .find(|w| w.track_id == track.track_id)
                .unwrap()
        };
        assert!(window("Mikrofon 1").stop_ms <= window("Mikrofon 1 (2)").start_ms);
        assert!(window("Mikrofon 1 (2)").stop_ms <= window("Mikrofon 2").start_ms);

        output.close().await.unwrap();
        drop(consent);
        h.room_ended();
        h.driver.pump();
        h.finish();
    });
}

#[test]
fn pending_microphone_change_cannot_authorize_a_later_room() {
    headless(|| async {
        let h = Harness::room_changes();
        h.choose();
        let mut old_output = h.port();
        let (specs, old_room) = h.freeze();
        let mut source = h.source(&specs[0], false).await;
        let input_hold = h.driver.input_end.hold();
        h.app.set_recording_phase(2);
        h.app.invoke_replace_microphone(0, 1);
        assert!(h.app.get_ios_input_changing());
        source.request_close();
        until(|| h.driver.input_end.entered()).await;
        drop(old_room);
        h.room_ended();

        let mut next_output = h.port();
        let (next_specs, next_room) = h.freeze();
        assert!(next_specs.is_empty());
        until(|| {
            pump(&h);
            !h.app.get_ios_input_changing()
        })
        .await;
        assert!(h.app.get_source_error().contains("unterbrochen"));
        assert_eq!(h.driver.installs.get(), 1);
        assert_eq!(h.app.get_source_count(), 0);
        h.app.invoke_toggle_playback();
        assert!(!next_output.audio.state().enabled);

        drop(input_hold);
        source.close().await.unwrap();
        old_output.close().await.unwrap();
        next_output.close().await.unwrap();
        drop(next_room);
        h.room_ended();
        h.driver.pump();
        h.finish();
    });
}
