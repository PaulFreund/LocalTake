use super::*;

#[test]
fn signaling_idle_room_has_real_clock_no_implicit_pick_and_closes_without_main_tick() {
    pump::headless(|clock| {
        let room = Connected::new(false);
        let (main, p, lease) = room.setup(false);
        assert!(room.state.borrow().clock.synchronized);
        assert!(!room.state.borrow().archive.available);
        assert!(!room.state.borrow().recorder.source_ready);
        assert!(room.leased());
        room.unchanged();
        room.send(Command::Disconnect);
        handoff::until_without_main(|| !room.leased());
        assert!(lease.closed());
        assert_eq!(main.observe().snapshot().ticks, 0);
        assert!(!main.observe().snapshot().ended);
        assert_eq!(p.picks(), 0);
        room.close(main, lease, clock);
    });
}

#[test]
fn signaling_prepare_waits_for_explicit_picker_and_deduplicates_real_prepare_stop() {
    pump::headless(|clock| {
        let room = Connected::new(true);
        let (main, p, lease) = room.setup(false);
        let codec = Factory::new(settings());
        let (_, channel) = room.arm(&main, &codec);
        let id = room.prepare(&channel, clock);
        assert_eq!(p.picks(), 1);
        assert!(p.0.borrow().probes.is_empty());
        assert!(codec.creates() <= 1);
        only_codec_probe(&codec);
        if room.directory(id).exists() {
            assert!(!take_bytes(&room.directory(id)).keys().any(|path| {
                path.extension()
                    .is_some_and(|ext| ext == "mp4" || ext == "wav")
            }));
        }
        assert_eq!(room.state.borrow().recorder.phase, Phase::Preparing);
        p.complete(0, Ok(()));
        room.recording(&codec, &p, 0, clock);
        room.stop(id, &channel, clock);
        let completion = room.completion(id);
        assert_eq!(completion.sources.len(), 1);
        assert_eq!(completion.sources[0].state, SourceState::Saved);
        let files = take_bytes(&room.directory(id));
        let epoch = room.state.borrow().server_epoch.clone().unwrap();
        assert!(
            files
                .values()
                .any(|b| std::str::from_utf8(b).is_ok_and(|s| s.contains(&epoch)))
        );
        assert!(!room.state.borrow().recorder.source_ready);
        room.unchanged();
        assert_eq!(p.picks(), 1);
        assert_eq!(codec.creates(), 1);
        room.close(main, lease, clock);
    });
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn signaling_desktop_output_rebind_keeps_the_same_take_and_original_writer() {
    use crate::playback;
    struct Silent {
        signal: Arc<playback::Signal>,
        name: String,
    }
    impl playback::Output for Silent {
        fn capacity(&mut self) -> playback::Result<Option<usize>> {
            std::thread::sleep(Duration::from_millis(5));
            Ok((!self.signal.stopped()).then_some(240))
        }
        fn write(&mut self, _: &[f32]) -> playback::Result<()> {
            Ok(())
        }
        fn name(&self) -> Option<&str> {
            Some(&self.name)
        }
    }
    pump::headless(|clock| {
        let controls = playback::Controls::default().start_on();
        let selection = controls.clone();
        let playback = playback::factory_with(
            controls.clone(),
            Arc::new(move |signal| {
                let name = selection
                    .preferred_output()
                    .map_or_else(|| "Monitor".into(), |(_, label)| label);
                Ok(Box::new(Silent { signal, name }))
            }),
        );
        let room = Connected::with_media(true, Some(playback));
        let (main, platform, lease) = room.setup(false);
        let codec = Factory::new(settings());
        let (_, channel) = room.arm(&main, &codec);
        let id = room.prepare(&channel, clock);
        platform.complete(0, Ok(()));
        room.recording(&codec, &platform, 0, clock);
        let before = room.state.borrow().clone();
        let frames = codec.inputs().len();
        controls
            .select_desktop_output(Some(("headset", "Kopfhörer")))
            .unwrap();
        room.until(clock, "rebound output and new original samples", || {
            let _ = platform.probe(0).emit([30, 20, 10, 255], Color::Srgb);
            controls
                .state()
                .is_some_and(|s| s.ready && s.output_name.as_deref() == Some("Kopfhörer"))
                && codec.inputs().len() >= frames + 3
        });
        let after = room.state.borrow().clone();
        assert!(after.connected);
        assert_eq!(after.recorder.phase, Phase::Recording);
        assert_eq!(after.recorder.token, before.recorder.token);
        assert_eq!(after.recorder.recording_id, Some(id));
        room.stop(id, &channel, clock);
        assert_eq!(room.completion(id).sources[0].state, SourceState::Saved);
        assert_eq!(codec.creates(), 1);
        room.close(main, lease, clock);
    });
}

#[test]
fn signaling_saved_original_live_original_keeps_all_first_take_bytes_and_identity() {
    pump::headless(|clock| {
        let room = Connected::new(true);
        let (main, p, lease) = room.setup(false);
        let codec = Factory::new(settings());
        let (first_main, first) = room.arm(&main, &codec);
        let first_id = room.prepare(&first, clock);
        p.complete(0, Ok(()));
        room.recording(&codec, &p, 0, clock);
        room.stop(first_id, &first, clock);
        let old = take_bytes(&room.directory(first_id));
        room.choices
            .lock()
            .unwrap()
            .choose_macos_screen_live(true)
            .unwrap();
        let live_id = main.resume_live(first_main, room.request()).unwrap();
        clock.until(|| p.picks() == 2);
        p.complete(1, Ok(()));
        clock.until(|| {
            main.handle(live_id)
                .unwrap()
                .is_some_and(|h| h.progress().source == Progress::Running)
        });
        let (second_main, second) = main
            .handoff_original(
                live_id,
                room.request(),
                OriginalConsent::granted(12, true).unwrap(),
            )
            .unwrap();
        assert_ne!(second_main, first_main);
        room.choices
            .lock()
            .unwrap()
            .choose_macos_screen_live(false)
            .unwrap();
        let second_codec = Factory::new(settings());
        room.selected(&second, &second_codec);
        let second_id = room.prepare(&second, clock);
        assert_ne!(second_id, first_id);
        clock.until(|| p.picks() == 3);
        assert_eq!(p.probe(1).disposed.load(Ordering::Acquire), 1);
        assert!(second.predecessor().is_some());
        p.complete(2, Ok(()));
        room.recording(&second_codec, &p, 2, clock);
        room.stop(second_id, &second, clock);
        assert_eq!(
            room.completion(second_id).sources[0].state,
            SourceState::Saved
        );
        assert_eq!(take_bytes(&room.directory(first_id)), old);
        assert_eq!(p.picks(), 3);
        assert!(room.leased());
        room.unchanged();
        room.close(main, lease, clock);
    });
}

#[test]
fn signaling_live_without_archive_disconnect_holds_identity_until_actual_sdk_join() {
    pump::headless(|clock| {
        let room = Connected::new(false);
        let (main, p, lease) = room.setup(true);
        let id = main.request(room.request()).unwrap();
        clock.step(Duration::ZERO);
        p.complete(0, Ok(()));
        clock.until(|| {
            main.handle(id)
                .unwrap()
                .is_some_and(|h| h.progress().source == Progress::Running)
        });
        let gate = handoff::HeldSdk::new(p.probe(0));
        let request = room.request();
        room.send(Command::Disconnect);
        clock.until(|| p.probe(0).stops.load(Ordering::Acquire) > 0);
        assert!(room.leased());
        assert!(!lease.closed());
        assert!(!room.root.path().join("archive").exists());
        assert!(main.request(request).is_err());
        gate.open();
        clock.until(|| !room.leased());
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
        room.close(main, lease, clock);
    });
}

#[test]
fn signaling_disconnect_during_bound_preparation_never_starts_capture_or_saves() {
    pump::headless(|clock| {
        let room = Connected::new(true);
        let (main, p, lease) = room.setup(false);
        let codec = Factory::new(settings());
        let (_, channel) = room.arm(&main, &codec);
        let id = room.prepare(&channel, clock);
        room.send(Command::Disconnect);
        clock.until(|| !room.leased());
        assert!(channel.closed() && lease.closed());
        assert!(p.0.borrow().probes.is_empty());
        assert!(codec.creates() <= 1);
        assert_eq!(codec.drops(), codec.creates());
        only_codec_probe(&codec);
        assert_ne!(room.completion(id).sources[0].state, SourceState::Saved);
        room.close(main, lease, clock);
    });
}

#[test]
fn signaling_recording_disconnect_keeps_identity_until_actual_original_codec_drop() {
    pump::headless(|clock| {
        let room = Connected::new(true);
        let (main, p, lease) = room.setup(false);
        let codec = Factory::new(settings());
        let block = codec.block_drop();
        let (_, channel) = room.arm(&main, &codec);
        let id = room.prepare(&channel, clock);
        p.complete(0, Ok(()));
        room.recording(&codec, &p, 0, clock);
        room.send(Command::Disconnect);
        if let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            clock.until(|| block.entered());
        })) {
            eprintln!(
                "original codec drop: main={:?}, control={:?}, joined={}, sdk={:?}, creates={}, drops={}, frames={}, leaseClosed={}, channelClosed={}",
                main.observe().snapshot(),
                channel.control_for_test().progress(),
                channel.control_for_test().worker_joined(),
                p.probe(0).shared.lock().progress(),
                codec.creates(),
                codec.drops(),
                codec.inputs().len(),
                lease.closed(),
                channel.closed()
            );
            let state = room.state.borrow();
            eprintln!(
                "Core connected={}, busy={}, phase={:?}, reason={:?}, error={:?}",
                state.connected,
                state.busy,
                state.recorder.phase,
                state.recorder.reason,
                state.error
            );
            std::panic::resume_unwind(panic);
        }
        assert!(room.leased());
        assert!(room.choices.lock().unwrap().locked());
        assert!(!room.directory(id).join("completion.json").exists());
        block.open();
        clock.until(|| !room.leased());
        assert_ne!(room.completion(id).sources[0].state, SourceState::Saved);
        room.close(main, lease, clock);
    });
}

#[test]
fn signaling_coordinator_restart_interrupts_take_and_fresh_pick_keeps_previous_bytes() {
    pump::headless(|clock| {
        let room = Connected::new(true);
        let (main, p, lease) = room.setup(false);
        let codec = Factory::new(settings());
        let (_, first) = room.arm(&main, &codec);
        let id = room.prepare(&first, clock);
        p.complete(0, Ok(()));
        room.recording(&codec, &p, 0, clock);
        let epoch = room.state.borrow().server_epoch.clone().unwrap();
        room.restart.try_send(()).unwrap();
        clock.until(|| {
            let s = room.state.borrow();
            s.connected
                && s.clock.synchronized
                && s.server_epoch.as_ref().is_some_and(|e| *e != epoch)
                && s.recorder.phase == Phase::Finished
        });
        clock.until(|| first.closed());
        assert_ne!(room.completion(id).sources[0].state, SourceState::Saved);
        let old = take_bytes(&room.directory(id));
        assert_eq!(p.picks(), 1);
        assert!(room.leased() && !lease.closed());
        room.unchanged();
        let fresh_codec = Factory::new(settings());
        let (_, fresh) = room.arm(&main, &fresh_codec);
        let next = room.prepare(&fresh, clock);
        assert_ne!(next, id);
        p.complete(1, Ok(()));
        room.recording(&fresh_codec, &p, 1, clock);
        room.stop(next, &fresh, clock);
        assert_eq!(take_bytes(&room.directory(id)), old);
        room.unchanged();
        room.close(main, lease, clock);
    });
}

#[test]
fn signaling_durable_coordinator_restart_preserves_active_native_recording() {
    pump::headless(|clock| {
        let room = Connected::with_take_state();
        let (main, platform, lease) = room.setup(false);
        let codec = Factory::new(settings());
        let (_, channel) = room.arm(&main, &codec);
        let id = room.prepare(&channel, clock);
        platform.complete(0, Ok(()));
        room.recording(&codec, &platform, 0, clock);
        let before = room.state.borrow().clone();
        let participant = room.saved.credentials.participant_id;
        let connection = |state: &Snapshot| {
            state
                .participants
                .iter()
                .find(|peer| peer.id == participant && peer.connected)
                .and_then(|peer| peer.connection_id)
        };
        let original_connection = connection(&before).unwrap();
        room.restart.try_send(()).unwrap();
        room.until(clock, "resume after coordinator restart", || {
            let state = room.state.borrow();
            state.connected
                && state.clock.synchronized
                && connection(&state).is_some_and(|id| id != original_connection)
        });
        {
            let state = room.state.borrow();
            assert_eq!(state.server_epoch, before.server_epoch);
            assert_eq!(state.recorder.phase, Phase::Recording);
            assert_eq!(state.recorder.token, before.recorder.token);
            let take = state.room_take.as_ref().unwrap();
            assert_eq!(take.id, id);
            assert_eq!(take.start_at, before.room_take.unwrap().start_at);
        }
        let frames = codec.inputs().len();
        room.until(clock, "frames after coordinator restart", || {
            let _ = platform.probe(0).emit([30, 20, 10, 255], Color::Srgb);
            codec.inputs().len() >= frames + 3
        });
        room.stop(id, &channel, clock);
        assert_eq!(room.completion(id).sources[0].state, SourceState::Saved);
        assert_eq!(platform.picks(), 1);
        room.unchanged();
        room.close(main, lease, clock);
    });
}

#[test]
fn signaling_picker_failure_then_fresh_take_does_not_rearm_failed_channel() {
    pump::headless(|clock| {
        let room = Connected::new(true);
        let (main, p, lease) = room.setup(false);
        let codec = Factory::new(settings());
        let (_, failed) = room.arm(&main, &codec);
        let id = room.prepare(&failed, clock);
        p.complete(0, Err(Error::Cancelled));
        room.until(clock, "failed picker finish", || {
            room.state.borrow().recorder.phase == Phase::Finished && failed.closed()
        });
        assert_ne!(room.completion(id).sources[0].state, SourceState::Saved);
        let old = take_bytes(&room.directory(id));
        assert!(
            room.choices
                .lock()
                .unwrap()
                .select_macos_screen(failed, profile)
                .is_err()
        );
        let fresh_codec = Factory::new(settings());
        let (_, fresh) = room.arm(&main, &fresh_codec);
        let next = room.prepare(&fresh, clock);
        p.complete(1, Ok(()));
        // Failed picker0 made no Source. Picker1 therefore owns probe0.
        room.recording(&fresh_codec, &p, 0, clock);
        room.stop(next, &fresh, clock);
        assert_eq!(take_bytes(&room.directory(id)), old);
        room.unchanged();
        room.close(main, lease, clock);
    });
}
