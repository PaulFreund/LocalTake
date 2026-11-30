//! Existing SDK and actual live worker, with no Original consent at all.
use super::*;
use crate::live_camera::codec::Test;
struct Release(Test);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.hold_push(false);
        self.0.hold_drop(false);
    }
}
async fn until(mut f: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !f() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
fn source(
    h: &Harness,
    plan: &PreparedTake,
) -> (Channel, Test, localtake_native_core::live::Screen) {
    let channel = Channel::spawn_live(owner(h, plan, 1000), plan.origin(), 7).unwrap();
    let codec = Test::default();
    channel.test_live_codec(codec.clone());
    let screen = localtake_native_core::live::Screen::default();
    screen.set_enabled(true);
    channel.set_live_allowed(true);
    channel.bind_live(screen.clone(), plan.origin()).unwrap();
    (channel, codec, screen)
}
#[test]
fn live_only_encodes_without_original_consent_and_rejects_even_matching_original_binding() {
    runtime(async {
        let (plan, _, _) = crate::video_source::macos::original_tests::plans(1000);
        let h = Harness::new();
        // A fixed 251-ms completion must predate this delayed activation.
        // The normal post-readiness source schedule still has to publish.
        tokio::time::sleep(Duration::from_millis(1300)).await;
        let (channel, codec, screen) = source(&h, &plan);
        let _release = Release(codec.clone());
        let _unblock = Unblock(h.clone());
        h.called("qualified", 1);
        inject(&h, &plan, 1000, next_live_image(&plan, 1000)).await;
        until(|| screen.state().active).await;
        assert!(!channel.original_allowed() && !channel.ready());
        for _ in 0..2 {
            let input = writer::fixture_input(&plan, profile().settings(), 7);
            assert!(
                channel
                    .open(plan.clone(), localtake_native_core::Quality::P720, input)
                    .is_err()
            );
        }
        assert!(channel.available());
        inject(&h, &plan, 1000, next_live_image(&plan, 1000)).await;
        codec.wait(|s| s.pushes >= 2);
        assert!(screen.state().active);
        channel.close_room().await.unwrap();
        proof(&channel, true);
        assert_eq!(codec.snapshot().created, codec.snapshot().drops);
        h.edit(|s| assert_eq!(s.calls.iter().filter(|c| **c == "claim").count(), 1));
    });
}
#[test]
fn live_only_failure_retries_only_after_explicit_new_epoch_with_same_sdk() {
    runtime(async {
        let (plan, _, _) = crate::video_source::macos::original_tests::plans(1000);
        let h = Harness::new();
        let channel = Channel::spawn_live(owner(&h, &plan, 1000), plan.origin(), 7).unwrap();
        let codec = Test::default();
        codec.fail_next_push();
        channel.test_live_codec(codec.clone());
        let _release = Release(codec.clone());
        let _unblock = Unblock(h.clone());
        let screen = localtake_native_core::live::Screen::default();
        screen.set_enabled(true);
        channel.set_live_allowed(true);
        channel.bind_live(screen.clone(), plan.origin()).unwrap();
        h.called("qualified", 1);
        inject(&h, &plan, 1000, next_live_image(&plan, 1000)).await;
        until(|| !screen.state().error.is_empty()).await;
        let next_image = || next_live_image(&plan, 1000);
        inject(&h, &plan, 1000, next_image()).await;
        assert_eq!(codec.snapshot().attempts, 1);
        screen.set_enabled(false);
        screen.set_enabled(true);
        until(|| screen.state().error.is_empty()).await;
        // The failed push follows the held-frame timer. Fixed image 3 can
        // therefore predate this new epoch and must correctly be rejected.
        inject(&h, &plan, 1000, next_image()).await;
        let retried = tokio::time::timeout(Duration::from_secs(5), async {
            while !screen.state().active || codec.snapshot().attempts != 2 {
                tokio::task::yield_now().await;
            }
        })
        .await;
        if retried.is_err() {
            let (qualified, pauses, dropped) = {
                let s = h.0.0.lock().unwrap();
                (
                    s.calls.iter().filter(|c| **c == "qualified").count(),
                    s.calls.iter().filter(|c| **c == "pause").count(),
                    s.dropped,
                )
            };
            let codec = codec.snapshot();
            panic!(
                "Live retry: state={:?}, attempts={}, pushes={}, drops={}, qualified={qualified}, pauses={pauses}, dropped={dropped}",
                screen.state(),
                codec.attempts,
                codec.pushes,
                codec.drops
            );
        }
        assert!(!channel.original_allowed());
        channel.close_room().await.unwrap();
        proof(&channel, true);
        h.edit(|s| assert_eq!(s.calls.iter().filter(|c| **c == "claim").count(), 1));
    });
}
#[test]
fn cancelled_live_only_close_keeps_actual_codec_join_and_does_not_fabricate_original_stop() {
    runtime(async {
        let (plan, _, _) = crate::video_source::macos::original_tests::plans(1000);
        let h = Harness::new();
        let (channel, codec, screen) = source(&h, &plan);
        let _release = Release(codec.clone());
        let _unblock = Unblock(h.clone());
        codec.hold_push(true);
        h.called("qualified", 1);
        inject(&h, &plan, 1000, next_live_image(&plan, 1000)).await;
        codec.wait(|s| s.pushes == 1);
        channel.request_close();
        for _ in 0..3 {
            assert!(
                tokio::time::timeout(Duration::from_millis(10), channel.close_room())
                    .await
                    .is_err()
            );
        }
        until(|| channel.join_jobs() == 1).await;
        h.wait(|s| s.dropped);
        assert!(channel.completion().is_none());
        assert!(!screen.state().active && !channel.original_allowed());
        codec.hold_push(false);
        channel.close_room().await.unwrap();
        proof(&channel, true);
        assert_eq!(channel.join_jobs(), 1);
        assert_eq!(codec.snapshot().drops, 1);
    });
}
