//! Successive one-shot sources through the real fixed layout and local archive.
use super::*;
use crate::media_recorder::{Spec, android_screen_tests::sequence::Sequence};
use localtake_native_core::{RecorderTake, SessionClock};
use tokio::sync::watch;
fn plan(
    clock: &SessionClock,
    room: uuid::Uuid,
    participant: uuid::Uuid,
) -> (PreparedTake, StartedTake, StoppedTake) {
    let mut take = RecorderTake {
        id: uuid::Uuid::new_v4(),
        command_id: uuid::Uuid::new_v4(),
        created_at: "2026-11-13T15:00:00.000Z".into(),
        phase: "preparing".into(),
        participants: vec![participant],
        ready: vec![],
        excluded: Default::default(),
        start_at: None,
        stop_at: None,
        markers: Vec::new(),
    };
    let plan = clock.prepare_take(room, participant, take.clone()).unwrap();
    take.phase = "recording".into();
    take.ready.push(participant);
    take.start_at = Some(clock.now_ms() + 100. + 1000.);
    let start = plan.start(&take, clock).unwrap();
    let stop = start
        .stop(take.id, start.server_start_ms() + 300., clock)
        .unwrap();
    (plan, start, stop)
}
#[test]
fn fixed_room_watch_records_two_fresh_screen_grants_without_overwriting_first_take() {
    runtime(async {
        let mut clock = SessionClock::new();
        clock.welcome("synthetic-android-repeat");
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(2));
            let now = clock.now_ms();
            let token = clock.probe(now).unwrap();
            assert!(clock.accept(
                token,
                now + 100.,
                now + 100.,
                now,
                "synthetic-android-repeat"
            ));
        }
        let room = uuid::Uuid::new_v4();
        let participant = uuid::Uuid::new_v4();
        let (first_plan, start, stop) = plan(&clock, room, participant);
        let first_at = (start.local_start_ms() * 1000.).round() as u64 + 1000;
        let first_sdk = Harness::new();
        let _unblock = Unblock(first_sdk.clone());
        let first = Channel::spawn(
            owner(&first_sdk, &first_plan, first_at),
            first_plan.origin(),
            consent(7),
        )
        .unwrap();
        let spec = |source, codec| Spec::AndroidScreen {
            source,
            label: "Bildschirm 1".into(),
            codec: Some(codec),
        };
        let first_codec = video_worker::codec::Synthetic::default();
        let (updates, changes) =
            watch::channel(Arc::new(vec![spec(first.clone(), first_codec.clone())]));
        let mut sequence = Sequence::new(changes);
        sequence.prepare(first_plan.clone()).await;
        tokio::time::timeout(Duration::from_secs(5), async {
            while !sequence.prepared() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        sequence.start(start);
        inject(&first_sdk, &first_plan, first_at, 0).await;
        let before = sequence.finish(&first_plan, stop).await;
        assert!(before.complete, "{:?}", before.issues);
        assert!(!first_codec.trace.lock().unwrap().pixels.is_empty());
        proof(&first, true);
        assert!(!first.ready());
        let (second_plan, start, stop) = plan(&clock, room, participant);
        assert_eq!(second_plan.origin(), first_plan.origin());
        assert_eq!(second_plan.room_id(), first_plan.room_id());
        assert_eq!(second_plan.participant_id(), first_plan.participant_id());
        assert_ne!(second_plan.recording_id(), first_plan.recording_id());
        let second_at = (start.local_start_ms() * 1000.).round() as u64 + 1000;
        let second_sdk = Harness::new();
        let _unblock_second = Unblock(second_sdk.clone());
        let second = Channel::spawn(
            owner(&second_sdk, &second_plan, second_at),
            second_plan.origin(),
            consent(8),
        )
        .unwrap();
        let second_codec = video_worker::codec::Synthetic::default();
        updates.send_replace(Arc::new(vec![spec(second.clone(), second_codec.clone())]));
        sequence.prepare(second_plan.clone()).await;
        tokio::time::timeout(Duration::from_secs(5), async {
            while !sequence.prepared() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(second.revision(), 8);
        assert!(first.validate(&second_plan, profile().settings()).is_err());
        sequence.start(start);
        inject(&second_sdk, &second_plan, second_at, 0).await;
        let after = sequence.finish(&second_plan, stop).await;
        assert!(after.complete, "{:?}", after.issues);
        assert!(!second_codec.trace.lock().unwrap().pixels.is_empty());
        proof(&second, true);
        let retained = sequence.report(&first_plan);
        assert!(retained.complete);
        assert_eq!(retained.segments.len(), before.segments.len());
        for (old, current) in before.segments.iter().zip(&retained.segments) {
            assert_eq!(old.sha256, current.sha256);
            assert_eq!(old.byte_length, current.byte_length);
        }
        assert_eq!(after.tracks.len(), 1);
        assert_eq!(after.tracks[0].kind, Kind::Screen);
        assert_eq!(
            after.tracks[0].settings["nativeAndroidScreenConsentRevision"],
            8
        );
        assert_eq!(
            before.tracks[0].settings["nativeAndroidScreenConsentRevision"],
            7
        );
    });
}
