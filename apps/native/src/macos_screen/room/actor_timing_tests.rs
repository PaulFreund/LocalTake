//! Real recorder/source/writer regression after a held presentation has crossed
//! the old planned stop. No camera, network peer or native SDK is opened.
use super::*;

fn after_presented_hold(refresh_stop: bool) {
    pump::headless(move |clock| {
        let (main, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let room = Room::new(&plans.plan);
        let codec = Factory::new(settings());
        let channel = room.pick(&main, &plans, codec.clone());
        clock.step(Duration::ZERO);
        p.complete(0, Ok(()));
        room.prepare(&plans.plan);
        room.phase(Phase::Prepared, clock);
        let planned = start(&room, &mut plans, &p, 0, clock);
        let old_end = (planned.local_stop_ms() * 1000.).round() as u64;
        // Observe actual encoder output beyond the old deadline. A fixed
        // sleep or merely dequeued acquisition would not establish this fact.
        clock.until(|| {
            codec.inputs()[1..]
                .iter()
                .any(|f| f.0.timestamp_us + u64::from(f.0.duration_us) > old_end)
        });
        if refresh_stop {
            room.stop_after_capture(planned.clone(), &plans.clock);
        } else {
            room.send(recording::Input::Stop(planned.clone()));
        }
        room.phase(Phase::Finished, clock);
        {
            let state = room.state.borrow();
            assert_eq!(
                state.status.as_ref().unwrap().state,
                if refresh_stop {
                    SourceState::Saved
                } else {
                    SourceState::Partial
                },
                "recorder reason={:?}, status={:?}",
                state.reason,
                state.status
            );
        }
        let completion = room.completion(&plans.plan);
        let window = completion.timing.as_ref().unwrap();
        assert_eq!(window.start_ms, planned.started().local_start_ms());
        assert_eq!(completion.recording_id, plans.plan.recording_id());
        assert_eq!(completion.participant_id, plans.plan.participant_id());
        assert_eq!(completion.sources.len(), 1);
        assert_eq!(
            completion.sources[0].kind,
            localtake_native_core::originals::Kind::Screen
        );
        if refresh_stop {
            assert!(window.stop_ms > planned.local_stop_ms());
            assert!(completion.issues.is_empty(), "{:?}", completion.issues);
            assert_eq!(completion.sources[0].state, SourceState::Saved);
        } else {
            assert_eq!(window.stop_ms, planned.local_stop_ms());
            assert!(!completion.issues.is_empty());
            assert_eq!(completion.sources[0].state, SourceState::Partial);
        }
        clock.until(|| channel.closed());
        assert!(channel.control_for_test().worker_joined());
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
        room.disconnect();
        room.unleased(&main, &channel, clock);
        // Phase::Finished alone does not release the Core's archive owner.
        // Inspect only after actual Core Io shutdown and OS thread join, while
        // the fixture still owns its TempDir and immutable completion bytes.
        room.finish_inspect(clock, |reopened| {
            let report = reopened
                .scan(completion.recording_id, completion.participant_id)
                .unwrap();
            if refresh_stop {
                assert!(report.complete, "{:?}", report.issues);
                assert!(!report.segments.is_empty());
                assert!(
                    report
                        .segments
                        .iter()
                        .all(|s| s.track_id == completion.sources[0].track_id)
                );
            } else {
                assert!(!report.complete);
            }
        });
        pump::end(main, clock);
    });
}

#[test]
fn turn277_late_actor_stop_retains_saved_original() {
    after_presented_hold(true);
}

#[test]
fn turn277_backdated_actor_stop_after_presented_hold_remains_partial() {
    after_presented_hold(false);
}
