//! Actual room producer/recorder/Archive, with the existing !Send fake SDK.
#[path = "idle_live_tests.rs"]
mod idle_live_tests;
#[path = "live_only_tests.rs"]
mod live_only_tests;
#[path = "live_recovery_tests.rs"]
mod live_recovery_tests;
#[path = "live_tests.rs"]
mod live_tests;
#[path = "replacement_tests.rs"]
mod replacement_tests;
use super::*;
use crate::media_recorder::android_screen_tests::{self as recorder, Fixture};
use capture::room::{Channel, State as Progress};
async fn prepared(f: &Fixture) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !f.prepared() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
async fn schedule_after_prepared(
    schedule: &Schedule,
    h: &Harness,
    f: &Fixture,
    span: u64,
    first_ordinal: u64,
) -> (StartedTake, StoppedTake, u64) {
    prepared(f).await;
    // The old fixed start would be expired even without disk/codec latency.
    // Keep the real 250-ms rejection and all five-second waits unchanged.
    tokio::time::sleep(Duration::from_millis(1300)).await;
    let (start, stop) = schedule.start(span);
    let first = (start.local_start_ms() * 1000.).round() as u64 + 1000 - first_ordinal * 250_000;
    h.edit(|s| s.qualified_first = Some(first));
    (start, stop, first)
}
async fn inject(h: &Harness, plan: &PreparedTake, first: u64, index: u64) {
    let at = plan.origin() + Duration::from_micros(first + index * 250_000 + 2000);
    if let Some(left) = at.checked_duration_since(Instant::now()) {
        tokio::time::sleep(left).await;
    }
    h.push(IMAGE + index as i64);
}
fn next_live_image(plan: &PreparedTake, first: u64) -> u64 {
    // Keep the fixed SDK completion clock and its 250-ms image spacing.
    // Reader/codec setup can already outlast the old fixed image 1. Pick an
    // unseen completion after actual readiness and the new Live epoch instead.
    let ready = u64::try_from(plan.origin().elapsed().as_micros())
        .unwrap()
        .checked_add(1_000_000)
        .unwrap();
    ready.saturating_sub(first).div_ceil(250_000)
}
fn proof(channel: &Channel, success: bool) {
    let p = channel.completion().expect("actual producer join");
    assert_eq!(p.end.is_ok(), success);
    assert!(p.actual_producer_thread_joined);
    assert!(p.owner.unwrap().actual_owner_thread_joined);
}
#[test]
fn room_binding_and_scheduled_start_reject_foreign_commands_without_starting_sdk() {
    runtime(async {
        let (plan, start, stop) = crate::video_source::macos::original_tests::plans(1000);
        let first = (start.local_start_ms() * 1000.).round() as u64 + 1000;
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, first), plan.origin(), consent(7)).unwrap();
        let (other, other_start, other_stop) =
            crate::video_source::macos::original_tests::plans(1000);
        assert!(channel.validate(&other, profile().settings()).is_err());
        let mut wrong = profile().settings();
        wrong.rate_num = 60;
        assert!(channel.validate(&plan, wrong).is_err());
        let wrong = writer::fixture_input(&plan, profile().settings(), 8);
        assert!(
            channel
                .open(plan.clone(), localtake_native_core::Quality::P720, wrong)
                .is_err()
        );
        assert!(channel.ready());
        let input = writer::fixture_input(&plan, profile().settings(), 7);
        let (source, mut updates) = channel
            .open(plan.clone(), localtake_native_core::Quality::P720, input)
            .unwrap();
        let _unblock = Unblock(h.clone());
        tokio::time::timeout(
            Duration::from_secs(5),
            updates.wait_for(|s| *s == Progress::Prepared),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(!channel.ready());
        assert!(source.start(other_start).is_err());
        assert!(source.finish(other_stop).is_err());
        source.start(start.clone()).unwrap();
        source.start(start).unwrap();
        assert!(source.finish(stop.clone()).is_ok());
        assert!(source.finish(stop).is_ok());
        channel.request_close();
        assert!(source.close().await.is_err());
        proof(&channel, false);
        h.edit(|s| {
            assert!(!s.calls.contains(&"qualified"));
            assert!(s.dropped);
        });
    });
}
#[test]
fn recorder_mixed_sources_save_measured_and_held_screen_intervals_after_both_joins() {
    runtime(async {
        let (plan, start, stop) =
            crate::video_source::macos::original_tests::plans_with_span(1000, 900);
        let first = (start.local_start_ms() * 1000.).round() as u64 + 1000;
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, first), plan.origin(), consent(7)).unwrap();
        let codec = video_worker::codec::Synthetic::default();
        let mut f = Fixture::new(channel.clone(), plan.clone(), codec.clone(), true).await;
        let _unblock = Unblock(h.clone());
        prepared(&f).await;
        f.start(start.clone()).unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !f.camera_running() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        inject(&h, &plan, first, 0).await;
        let camera_codec = f.camera_codec();
        for index in 0..27 {
            let at =
                plan.origin() + Duration::from_micros(first - 1000 + index * 1_000_000 / 30 + 2000);
            if let Some(left) = at.checked_duration_since(Instant::now()) {
                tokio::time::sleep(left).await;
            }
            f.camera_sample();
            camera_codec.wait_for_frames(index as usize);
        }
        let end = f.finish(Some(stop.clone())).await;
        proof(&channel, true);
        assert!(end.report.complete, "{:?}", end.report.issues);
        assert!(end.completion.issues.is_empty());
        assert_eq!(end.completion.sources.len(), 2);
        assert!(
            end.completion
                .sources
                .iter()
                .all(|s| s.state == SourceState::Saved)
        );
        assert_eq!(end.completion.timing.unwrap().stop_ms, stop.local_stop_ms());
        assert_eq!(
            end.report
                .tracks
                .iter()
                .filter(|t| t.kind == Kind::Screen)
                .count(),
            1
        );
        assert_eq!(codec.trace.lock().unwrap().pixels.len(), 2);
        assert!(!end.snapshot.source_ready);
        h.edit(|s| {
            assert_eq!(s.calls.iter().filter(|s| **s == "qualified").count(), 1);
            assert!(s.dropped);
        });
    });
}
#[test]
fn cancelled_recorder_wait_keeps_native_pause_and_cleanup_owned_until_actual_join() {
    runtime(async {
        let (plan, start, stop) =
            crate::video_source::macos::original_tests::plans_with_span(1000, 700);
        let first = (start.local_start_ms() * 1000.).round() as u64 + 1000;
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, first), plan.origin(), consent(7)).unwrap();
        let mut f = Fixture::new(channel.clone(), plan.clone(), Default::default(), false).await;
        let _unblock = Unblock(h.clone());
        prepared(&f).await;
        f.start(start).unwrap();
        inject(&h, &plan, first, 0).await;
        h.edit(|s| {
            s.pause_gate = true;
            s.close_gate = true;
        });
        let path = f.path();
        let mut finishing = Box::pin(f.finish(Some(stop.clone())));
        tokio::select! {_=&mut finishing=>panic!("native pause gate was skipped"),_=tokio::time::sleep(Duration::from_millis(850))=>{}}
        h.called("pause", 1);
        assert!(!path.exists());
        assert!(channel.completion().is_none());
        drop(finishing);
        h.edit(|s| s.pause_gate = false);
        h.called("close", 1);
        assert!(!path.exists());
        assert!(channel.completion().is_none());
        let mut finishing = Box::pin(f.finish(Some(stop)));
        tokio::select! {_=&mut finishing=>panic!("native cleanup gate was skipped"),_=tokio::time::sleep(Duration::from_millis(10))=>{}}
        h.edit(|s| s.close_gate = false);
        let end = tokio::time::timeout(Duration::from_secs(5), finishing)
            .await
            .unwrap();
        proof(&channel, true);
        assert!(end.report.complete, "{:?}", end.report.issues);
        assert!(path.exists());
    });
}
#[test]
fn failed_native_pause_is_partial_in_the_real_recorder_and_keeps_the_saved_prefix() {
    runtime(async {
        let (plan, start, stop) =
            crate::video_source::macos::original_tests::plans_with_span(1000, 1000);
        let first = (start.local_start_ms() * 1000.).round() as u64 + 1000;
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, first), plan.origin(), consent(7)).unwrap();
        let codec = video_worker::codec::Synthetic::default();
        let mut f = Fixture::new(channel.clone(), plan.clone(), codec.clone(), false).await;
        let _unblock = Unblock(h.clone());
        prepared(&f).await;
        f.start(start).unwrap();
        inject(&h, &plan, first, 0).await;
        codec.wait_for_frames(1);
        h.edit(|s| s.pause_error = Some(capture::Error::Native));
        let end = f.finish(Some(stop)).await;
        proof(&channel, false);
        assert!(!end.report.complete);
        assert!(!end.report.segments.is_empty());
        assert_eq!(end.completion.sources[0].state, SourceState::Partial);
        assert!(!end.completion.issues.is_empty());
    });
}
#[test]
fn unopened_layout_shutdown_and_cancelled_room_wait_still_join_the_sdk_owner() {
    runtime(async {
        let (plan, _, _) = crate::video_source::macos::original_tests::plans(1000);
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, 1000), plan.origin(), consent(7)).unwrap();
        let _unblock = Unblock(h.clone());
        h.edit(|s| s.close_gate = true);
        recorder::release_layout(channel.clone());
        h.called("close", 1);
        assert!(channel.completion().is_none());
        for _ in 0..10 {
            assert!(
                tokio::time::timeout(Duration::from_millis(10), channel.close_room())
                    .await
                    .is_err()
            );
        }
        tokio::time::timeout(Duration::from_secs(5), async {
            while channel.join_jobs() == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(channel.join_jobs(), 1);
        assert!(channel.completion().is_none());
        h.edit(|s| s.close_gate = false);
        assert!(channel.close_room().await.is_err());
        proof(&channel, false);
        h.edit(|s| assert!(!s.calls.contains(&"qualified")));
    });
}
#[test]
fn dropping_layout_cancels_an_unobserved_latest_source_before_joining_either_owner() {
    runtime(async {
        let (plan, _, _) = crate::video_source::macos::original_tests::plans(1000);
        let a = Harness::new();
        let first = Channel::spawn(owner(&a, &plan, 1000), plan.origin(), consent(7)).unwrap();
        let b = Harness::new();
        let latest = Channel::spawn(owner(&b, &plan, 1000), plan.origin(), consent(8)).unwrap();
        let _first_unblock = Unblock(a.clone());
        let _latest_unblock = Unblock(b.clone());
        a.edit(|s| s.close_gate = true);
        b.edit(|s| s.close_gate = true);
        recorder::release_layout_with_unobserved_update(first.clone(), latest.clone());
        a.called("close", 1);
        b.called("close", 1);
        assert!(!first.ready());
        assert!(!latest.ready());
        assert!(first.completion().is_none());
        assert!(latest.completion().is_none());
        a.edit(|s| s.close_gate = false);
        b.edit(|s| s.close_gate = false);
        let (a, b) = tokio::join!(first.close_room(), latest.close_room());
        assert!(a.is_err() && b.is_err());
        proof(&first, false);
        proof(&latest, false);
    });
}
#[test]
fn source_clock_loss_reaches_the_recorder_and_preserves_a_partial_archive() {
    runtime(async {
        let (plan, start, stop) =
            crate::video_source::macos::original_tests::plans_with_span(1000, 1000);
        let first = (start.local_start_ms() * 1000.).round() as u64 + 1000;
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, first), plan.origin(), consent(7)).unwrap();
        let codec = video_worker::codec::Synthetic::default();
        let mut f = Fixture::new(channel.clone(), plan.clone(), codec.clone(), false).await;
        let _unblock = Unblock(h.clone());
        prepared(&f).await;
        f.start(start).unwrap();
        inject(&h, &plan, first, 0).await;
        codec.wait_for_frames(1);
        h.push(IMAGE);
        let end = f.finish(Some(stop)).await;
        proof(&channel, false);
        assert!(!end.report.complete);
        assert!(!end.report.segments.is_empty());
        assert_eq!(end.completion.sources[0].state, SourceState::Partial);
    });
}
