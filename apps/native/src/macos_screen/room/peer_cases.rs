use super::*;
#[path = "capability_tests.rs"]
mod capabilities;

#[test]
fn native_peer_live_needs_separate_consent_and_no_archive_or_original_pick() {
    pump::headless(|clock| {
        let room = connected(false);
        let (main, p, lease) = room.setup(false);
        let mut peer = Peer::new(&room);
        let initial_link = peer.linked(&room, clock);
        assert!(main.request(request(&room)).is_err());
        assert_eq!(p.picks(), 0);
        assert!(peer.output.screen.state().rows.is_empty());
        room.choices
            .lock()
            .unwrap()
            .choose_macos_screen_live(true)
            .unwrap();
        // The existing Core deliberately fixes offered slots per mesh link.
        // Consent after the initial inactive SDP needs a fresh actual link.
        peer.send(Command::Disconnect);
        peer.disconnected(clock);
        peer.resume(clock);
        assert_ne!(peer.linked(&room, clock), initial_link);
        live(&room, &main, &p, 0, clock);
        peer.unit(&room, &p, 0, &p.factory(0), clock);
        assert_eq!(p.picks(), 1);
        assert!(!room.state.borrow().recorder.source_ready);
        assert!(!room.root.path().join("archive").exists());
        assert!(room.leased() && peer.leased());
        room.unchanged();
        peer.close(clock);
        room.close(main, lease, clock);
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
        assert_eq!(p.factory(0).creates(), 1);
        assert_eq!(p.factory(0).drops(), 1);
    });
}

#[test]
fn native_peer_source_replacement_waits_actual_sdk_and_codec_join_before_new_pick() {
    pump::headless(|clock| {
        let room = connected(false);
        let (main, p, lease) = room.setup(true);
        let peer = Peer::new(&room);
        let link = peer.linked(&room, clock);
        let old = live(&room, &main, &p, 0, clock);
        let before = peer.unit(&room, &p, 0, &p.factory(0), clock);
        let held = handoff::HeldSdk::new(p.probe(0));
        let discarded = main.request(request(&room)).unwrap();
        let next = main.request(request(&room)).unwrap();
        assert_ne!(next, discarded);
        clock.until(|| p.probe(0).stops.load(Ordering::Acquire) > 0);
        assert_eq!(p.picks(), 1);
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 0);
        assert!(!matches!(
            main.handle(old).unwrap().unwrap().progress().source,
            Progress::Ended(_)
        ));
        assert!(room.leased() && !lease.closed());
        held.open();
        clock.until(|| p.picks() == 2);
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
        assert_eq!(p.factory(0).drops(), 1);
        p.complete(1, Ok(()));
        clock.until(|| {
            main.handle(next)
                .unwrap()
                .is_some_and(|h| h.progress().source == Progress::Running)
        });
        let after = peer.unit(&room, &p, 1, &p.factory(1), clock);
        assert_ne!(after.timestamp, before.timestamp);
        assert_eq!(peer.linked(&room, clock), link);
        assert_eq!(p.picks(), 2);
        room.unchanged();
        peer.unchanged();
        peer.close(clock);
        room.close(main, lease, clock);
        assert_eq!(p.probe(1).disposed.load(Ordering::Acquire), 1);
        assert_eq!(p.factory(1).drops(), 1);
    });
}

#[test]
fn native_peer_disconnect_joins_playback_before_identity_unlock_then_resumes_fresh_mesh() {
    pump::headless(|clock| {
        let room = connected(false);
        let (main, p, lease) = room.setup(true);
        let mut peer = Peer::new(&room);
        let old_link = peer.linked(&room, clock);
        live(&room, &main, &p, 0, clock);
        peer.unit(&room, &p, 0, &p.factory(0), clock);
        peer.output.release.send_replace(false);
        peer.send(Command::Disconnect);
        clock.until(|| peer.output.stopping.load(Ordering::Acquire));
        assert!(peer.output.screen.state().closed);
        assert!(peer.output.screen.state().rows.is_empty());
        assert!(!peer.output.ended.load(Ordering::Acquire));
        assert!(peer.leased());
        assert!(peer.state.borrow().session_open);
        assert!(room.leased() && !lease.closed());
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 0);
        peer.output.release.send_replace(true);
        peer.disconnected(clock);
        peer.resume(clock);
        assert_ne!(peer.linked(&room, clock), old_link);
        peer.unit(&room, &p, 0, &p.factory(0), clock);
        assert_eq!(p.picks(), 1);
        assert_eq!(p.factory(0).creates(), 1);
        room.unchanged();
        peer.unchanged();
        peer.close(clock);
        room.close(main, lease, clock);
        assert_eq!(p.factory(0).drops(), 1);
    });
}

#[test]
fn native_peer_without_sources_is_excluded_while_host_records() {
    pump::headless(|clock| {
        let room = connected(true);
        let (main, p, lease) = room.setup(false);
        let peer = Peer::new(&room);
        peer.linked(&room, clock);
        let codec = Factory::new(settings());
        let (_, channel) = original(&room, &main, &codec);
        let id = room.prepare(&channel, clock);
        no_original_segments(&room.root.path().join("archive"));
        p.complete(0, Ok(()));
        room.recording(&codec, &p, 0, clock);
        let host_id = room.saved.credentials.participant_id;
        let guest_id = peer.saved.credentials.participant_id;
        room.until(
            clock,
            "healthy host recording with excluded peer still connected",
            || {
                let state = room.state.borrow();
                state.room_take.as_ref().is_some_and(|take| {
                    take.id == id
                        && take.participants == [host_id]
                        && take
                            .excluded
                            .get(&guest_id)
                            .is_some_and(|reason| !reason.is_empty())
                }) && state
                    .participants
                    .iter()
                    .any(|member| member.id == guest_id && member.connected)
            },
        );
        assert!(peer.state.borrow().recorder.recording_id.is_none());
        room.stop(id, &channel, clock);
        assert_eq!(room.completion(id).sources[0].state, SourceState::Saved);
        assert!(peer.state.borrow().recorder.recording_id.is_none());
        assert_eq!(p.picks(), 1);
        room.unchanged();
        peer.unchanged();
        peer.close(clock);
        room.close(main, lease, clock);
    });
}

#[test]
fn native_peer_late_join_cannot_turn_original_only_capture_into_live_screen() {
    pump::headless(|clock| {
        let room = connected(true);
        let (main, p, lease) = room.setup(false);
        let codec = Factory::new(settings());
        let (_, channel) = original(&room, &main, &codec);
        let id = room.prepare(&channel, clock);
        p.complete(0, Ok(()));
        room.recording(&codec, &p, 0, clock);
        let peer = Peer::new(&room);
        peer.linked(&room, clock);
        let before = codec.inputs().len();
        room.until(clock, "original continues with receiving peer", || {
            let _ = p.probe(0).emit([40, 50, 60, 255], Color::Srgb);
            codec.inputs().len() >= before + 3
        });
        assert!(peer.output.screen.state().rows.is_empty());
        assert!(
            !room.state.borrow().live_screen.enabled && !room.state.borrow().live_screen.active
        );
        assert!(channel.live_progress().is_none());
        room.stop(id, &channel, clock);
        let original = take_bytes(&room.directory(id));
        assert_eq!(room.completion(id).sources[0].state, SourceState::Saved);
        peer.close(clock);
        assert_eq!(take_bytes(&room.directory(id)), original);
        assert_eq!(p.picks(), 1);
        assert_eq!(codec.creates(), 1);
        assert_eq!(codec.drops(), 1);
        room.unchanged();
        room.close(main, lease, clock);
    });
}

#[test]
fn native_peer_live_off_keeps_original_running_and_fresh_live_preserves_all_saved_bytes() {
    pump::headless(|clock| {
        let room = connected(true);
        let (main, p, lease) = room.setup(true);
        let codec = Factory::new(settings());
        let (original_main, channel) = original(&room, &main, &codec);
        let id = room.prepare(&channel, clock);
        // Replace only the synthetic live codec before Main binds the source;
        // the real Core/recording factory, Scope and original codec stay intact.
        let live_codec = Factory::new(settings());
        channel.live_factory(live_codec.clone());
        p.complete(0, Ok(()));
        room.recording(&codec, &p, 0, clock);
        let mut peer = Peer::new(&room);
        peer.linked(&room, clock);
        peer.unit(&room, &p, 0, &live_codec, clock);
        assert_eq!(p.picks(), 1);
        room.choices
            .lock()
            .unwrap()
            .choose_macos_screen_live(false)
            .unwrap();
        room.until(clock, "live observer actual codec join", || {
            channel.live_progress() == Some(Progress::Ended(Ok(())))
        });
        assert_eq!(live_codec.drops(), 1);
        let live_inputs = live_codec.inputs().len();
        let before = codec.inputs().len();
        room.choices
            .lock()
            .unwrap()
            .choose_macos_screen_live(true)
            .unwrap();
        room.until(clock, "original survives revoked live revision", || {
            let _ = p.probe(0).emit([40, 50, 60, 255], Color::Srgb);
            codec.inputs().len() >= before + 3
        });
        assert_eq!(live_codec.inputs().len(), live_inputs);
        assert_eq!(live_codec.creates(), 1);
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 0);
        assert_eq!(room.state.borrow().recorder.phase, Phase::Recording);
        assert!(main.resume_live(original_main, request(&room)).is_err());
        room.stop(id, &channel, clock);
        let old = take_bytes(&room.directory(id));
        assert_eq!(room.completion(id).sources[0].state, SourceState::Saved);
        let next = main.resume_live(original_main, request(&room)).unwrap();
        clock.until(|| p.picks() == 2);
        p.complete(1, Ok(()));
        clock.until(|| {
            main.handle(next)
                .unwrap()
                .is_some_and(|h| h.progress().source == Progress::Running)
        });
        peer.unit(&room, &p, 1, &p.factory(0), clock);
        peer.send(Command::Disconnect);
        peer.disconnected(clock);
        peer.resume(clock);
        peer.linked(&room, clock);
        peer.unit(&room, &p, 1, &p.factory(0), clock);
        assert_eq!(take_bytes(&room.directory(id)), old);
        assert_eq!(p.picks(), 2);
        room.unchanged();
        peer.unchanged();
        peer.close(clock);
        let held = handoff::HeldSdk::new(p.probe(1));
        let closing_request = request(&room);
        room.send(Command::Disconnect);
        clock.until(|| p.probe(1).stops.load(Ordering::Acquire) > 0);
        assert!(room.leased() && !lease.closed());
        assert!(main.request(closing_request).is_err());
        held.open();
        clock.until(|| !room.leased());
        assert_eq!(take_bytes(&room.directory(id)), old);
        assert_eq!(codec.drops(), 1);
        assert_eq!(p.factory(0).drops(), 1);
        room.close(main, lease, clock);
    });
}
