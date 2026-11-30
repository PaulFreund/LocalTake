//! Same SDK/Take/Archive across a live failure, held codec Drop and user retry.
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
#[test]
fn live_failure_and_held_disposal_can_retry_during_the_same_complete_original_take() {
    runtime(async {
        let (plan, start, stop) =
            crate::video_source::macos::original_tests::plans_with_span(1000, 2300);
        let first = (start.local_start_ms() * 1000.).round() as u64 + 1000;
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, first), plan.origin(), consent(7)).unwrap();
        let codec = Test::default();
        codec.fail_push(true);
        codec.hold_drop(true);
        channel.test_live_codec(codec.clone());
        channel.set_live_allowed(true);
        let screen = localtake_native_core::live::Screen::default();
        screen.set_enabled(true);
        let original = video_worker::codec::Synthetic::default();
        let mut f = Fixture::new_with_screen(
            channel.clone(),
            plan.clone(),
            original.clone(),
            false,
            Some(screen.clone()),
        )
        .await;
        let _release = Release(codec.clone());
        let _unblock = Unblock(h.clone());
        prepared(&f).await;
        f.start(start).unwrap();
        inject(&h, &plan, first, 0).await;
        inject(&h, &plan, first, 1).await;
        until(|| !screen.state().error.is_empty()).await;
        codec.wait(|p| p.drop_entered == 1);
        assert!(!screen.state().active);
        assert_eq!(codec.snapshot().drops, 0);
        let old = screen.capture_revision().unwrap();
        channel.set_live_allowed(false);
        screen.set_enabled(false);
        codec.fail_push(false);
        channel.set_live_allowed(true);
        screen.set_enabled(true);
        assert_ne!(screen.capture_revision(), Some(old));
        inject(&h, &plan, first, 2).await;
        inject(&h, &plan, first, 3).await;
        // Delivery keeps the current image pending until its next observation.
        // Supply that next image before waiting for four encoded originals;
        // waiting first would make this synthetic observation arrive late.
        inject(&h, &plan, first, 4).await;
        until(|| original.trace.lock().unwrap().pixels.len() >= 4).await;
        assert_eq!(
            codec.snapshot().attempts,
            1,
            "overlapping codecs during native Drop"
        );
        codec.hold_drop(false);
        inject(&h, &plan, first, 5).await;
        inject(&h, &plan, first, 6).await;
        until(|| screen.state().active).await;
        assert!(screen.state().error.is_empty());
        assert_eq!(codec.snapshot().attempts, 2);
        // Exercise continuous original observations through the planned Stop;
        // held presentation intervals remain separately marked by the writer.
        for index in 7..=8 {
            inject(&h, &plan, first, index).await;
        }
        let end = f.finish(Some(stop)).await;
        assert!(
            channel.completion().unwrap().end.is_ok(),
            "{:?}; {:?}; {:?}",
            channel.completion(),
            end.report.issues,
            end.snapshot.reason
        );
        proof(&channel, true);
        assert!(end.report.complete, "{:?}", end.report.issues);
        assert!(end.completion.issues.is_empty());
        assert!(end.snapshot.reason.is_empty());
        assert!(original.trace.lock().unwrap().pixels.len() >= 9);
        assert_eq!(codec.snapshot().created, 2);
        assert_eq!(codec.snapshot().drops, 2);
        assert_eq!(
            end.report.tracks[0].settings["nativeAndroidScreenConsentRevision"],
            7
        );
        h.edit(|s| {
            assert_eq!(s.calls.iter().filter(|x| **x == "qualified").count(), 1);
            assert_eq!(s.calls.iter().filter(|x| **x == "claim").count(), 1);
            assert!(s.dropped);
        });
    });
}
