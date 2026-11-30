//! No Take is needed for the live producer. SDK/clock/AVC edges are synthetic;
//! consumer retirement, codec joins, recorder/store/Archive are production paths.
use super::*;
use crate::live_camera::codec::Test;
struct Release(Test);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.hold_push(false);
        self.0.hold_drop(false);
    }
}
async fn until(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !ready() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
fn live_room(
    h: &Harness,
    plan: &PreparedTake,
    first: u64,
) -> (Channel, Test, localtake_native_core::live::Screen) {
    let channel = Channel::spawn(owner(h, plan, first), plan.origin(), consent(7)).unwrap();
    let codec = Test::default();
    channel.test_live_codec(codec.clone());
    let screen = localtake_native_core::live::Screen::default();
    (channel, codec, screen)
}
#[test]
fn idle_live_requires_both_permissions_and_exact_room_and_never_consumes_original() {
    runtime(async {
        let (plan, _, _) = crate::video_source::macos::original_tests::plans(1000);
        let h = Harness::new();
        let (channel, codec, screen) = live_room(&h, &plan, 1000);
        let _release = Release(codec.clone());
        let _unblock = Unblock(h.clone());
        assert!(channel.bind_live(screen.clone(), Instant::now()).is_err());
        channel.bind_live(screen.clone(), plan.origin()).unwrap();
        assert!(channel.bind_live(screen.clone(), plan.origin()).is_err());
        screen.set_enabled(true);
        tokio::time::sleep(Duration::from_millis(70)).await;
        h.edit(|s| assert!(!s.calls.contains(&"qualified")));
        assert_eq!(codec.snapshot().created, 0);
        // A buffered completion predating the explicit Live epoch cannot seed
        // its first publication, even though the converter can validate it.
        h.push(IMAGE);
        channel.set_live_allowed(true);
        h.called("qualified", 1);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            codec.snapshot().created,
            0,
            "pre-activation completion leaked into Live"
        );
        inject(&h, &plan, 1000, next_live_image(&plan, 1000)).await;
        codec.wait(|s| s.pushes >= 1);
        until(|| screen.state().active).await;
        assert!(channel.ready());
        assert!(codec.snapshot().screen);
        assert_eq!(codec.snapshot().settings, Some((16, 16, 15, 1, 2_500_000)));
        assert!(
            codec
                .snapshot()
                .frames
                .iter()
                .all(|(at, _, bytes)| *at < 10_000_000 && *bytes == 384)
        );
        channel.set_live_allowed(false);
        assert!(
            !screen.state().enabled,
            "grant revocation immediately retires held publication"
        );
        h.called("pause", 1);
        assert!(!screen.state().active);
        channel.close_room().await.unwrap_err();
        proof(&channel, false);
        assert_eq!(codec.snapshot().created, codec.snapshot().drops);
        h.edit(|s| assert_eq!(s.calls.iter().filter(|c| **c == "claim").count(), 1));
    });
}
#[test]
fn prepare_waits_for_idle_native_drain_and_codec_drop_then_saves_only_original_images() {
    runtime(async {
        let schedule = Schedule::new();
        let plan = schedule.plan.clone();
        let first = 1_001_000;
        let h = Harness::new();
        let (channel, codec, screen) = live_room(&h, &plan, first);
        let _release = Release(codec.clone());
        let _unblock = Unblock(h.clone());
        screen.set_enabled(true);
        channel.set_live_allowed(true);
        channel.bind_live(screen.clone(), plan.origin()).unwrap();
        h.called("qualified", 1);
        inject(&h, &plan, first, 0).await;
        codec.wait(|s| s.pushes >= 1);
        until(|| screen.state().active).await;
        codec.hold_drop(true);
        h.edit(|s| s.pause_gate = true);
        let original = video_worker::codec::Synthetic::default();
        let mut f = Fixture::new_with_screen(
            channel.clone(),
            plan.clone(),
            original.clone(),
            false,
            Some(screen.clone()),
        )
        .await;
        h.called("pause", 1);
        codec.wait(|s| s.drop_entered == 1);
        assert!(
            !screen.state().active,
            "publication retires before native waits"
        );
        assert!(!f.prepared());
        assert!(original.trace.lock().unwrap().pixels.is_empty());
        h.edit(|s| s.pause_gate = false);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(
            !f.prepared(),
            "codec destructor is an actual handover barrier"
        );
        assert_eq!(codec.snapshot().created, 1);
        h.edit(|s| assert_eq!(s.calls.iter().filter(|c| **c == "qualified").count(), 1));
        codec.hold_drop(false);
        let (start, stop, first) = schedule_after_prepared(&schedule, &h, &f, 1000, 4).await;
        assert_eq!(codec.snapshot().drops, 1);
        f.start(start).unwrap();
        for index in 4..8 {
            inject(&h, &plan, first, index).await;
        }
        until(|| codec.snapshot().created == 2 && screen.state().active).await;
        let end = f.finish(Some(stop)).await;
        proof(&channel, true);
        assert!(end.report.complete, "{:?}", end.report.issues);
        assert!(end.completion.issues.is_empty());
        assert!(original.trace.lock().unwrap().pixels.len() >= 4);
        assert_eq!(codec.snapshot().created, codec.snapshot().drops);
        h.edit(|s| {
            assert_eq!(s.calls.iter().filter(|c| **c == "claim").count(), 1);
            assert_eq!(s.calls.iter().filter(|c| **c == "qualified").count(), 2);
        });
    });
}
#[test]
fn idle_failed_epoch_is_not_retried_by_prepare_but_explicit_resume_during_take_works() {
    runtime(async {
        let schedule = Schedule::new();
        let plan = schedule.plan.clone();
        let h = Harness::new();
        let (channel, codec, screen) = live_room(&h, &plan, 1000);
        let _release = Release(codec.clone());
        let _unblock = Unblock(h.clone());
        codec.fail_next_push();
        screen.set_enabled(true);
        channel.set_live_allowed(true);
        channel.bind_live(screen.clone(), plan.origin()).unwrap();
        h.called("qualified", 1);
        // Initial Live also needs a post-activation completion, even when
        // starting the native reader itself consumed the old fixed lead time.
        let first = u64::try_from(plan.origin().elapsed().as_micros()).unwrap() + 1_000_000;
        h.edit(|s| s.qualified_first = Some(first));
        inject(&h, &plan, first, 0).await;
        until(|| !screen.state().error.is_empty()).await;
        let mut f = Fixture::new_with_screen(
            channel.clone(),
            plan.clone(),
            Default::default(),
            false,
            Some(screen.clone()),
        )
        .await;
        let (start, stop, first) = schedule_after_prepared(&schedule, &h, &f, 1500, 4).await;
        f.start(start).unwrap();
        for index in 4..6 {
            inject(&h, &plan, first, index).await;
        }
        assert_eq!(
            codec.snapshot().created,
            1,
            "Prepare does not authorize a retry"
        );
        assert!(!screen.state().active);
        let failed_revision = screen.capture_revision().unwrap();
        screen.set_enabled(false);
        screen.set_enabled(true);
        assert_ne!(screen.capture_revision(), Some(failed_revision));
        // The publisher clears its old error only after receiving new images.
        // Waiting for that status here would prevent the retry itself.
        for index in 6..10 {
            inject(&h, &plan, first, index).await;
        }
        let retried = tokio::time::timeout(Duration::from_secs(5), async {
            while codec.snapshot().created != 2 || !screen.state().active {
                tokio::task::yield_now().await;
            }
        })
        .await;
        if retried.is_err() {
            let state = codec.snapshot();
            panic!(
                "Idle retry: state={:?}, attempts={}, pushes={}, drops={}, producer={:?}",
                screen.state(),
                state.attempts,
                state.pushes,
                state.drops,
                channel.completion()
            );
        }
        let end = f.finish(Some(stop)).await;
        proof(&channel, true);
        assert!(end.report.complete, "{:?}", end.report.issues);
        assert_eq!(codec.snapshot().created, codec.snapshot().drops);
    });
}
#[test]
fn cancelled_idle_close_retains_sdk_and_actual_codec_join_without_a_take() {
    runtime(async {
        let (plan, _, _) = crate::video_source::macos::original_tests::plans(1000);
        let h = Harness::new();
        let (channel, codec, screen) = live_room(&h, &plan, 1000);
        let _release = Release(codec.clone());
        let _unblock = Unblock(h.clone());
        codec.hold_push(true);
        screen.set_enabled(true);
        channel.set_live_allowed(true);
        channel.bind_live(screen.clone(), plan.origin()).unwrap();
        h.called("qualified", 1);
        inject(&h, &plan, 1000, next_live_image(&plan, 1000)).await;
        codec.wait(|s| s.pushes == 1);
        h.edit(|s| s.close_gate = true);
        channel.request_close();
        assert!(!screen.state().active);
        for _ in 0..3 {
            assert!(
                tokio::time::timeout(Duration::from_millis(10), channel.close_room())
                    .await
                    .is_err()
            );
        }
        until(|| channel.join_jobs() == 1).await;
        assert!(channel.completion().is_none());
        h.edit(|s| s.close_gate = false);
        h.wait(|s| s.dropped);
        assert!(
            channel.completion().is_none(),
            "SDK end does not imply codec join"
        );
        codec.hold_push(false);
        assert!(channel.close_room().await.is_err());
        proof(&channel, false);
        assert_eq!(channel.join_jobs(), 1);
        assert_eq!(codec.snapshot().drops, 1);
        assert!(!screen.state().active);
    });
}
