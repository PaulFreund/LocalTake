//! Accepted originals and the actual bounded live encoder/recorder workers.
//! Activity/SDK/clock/AVC edges are synthetic; no hardware or peer is opened.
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
#[test]
fn separate_live_permission_stays_off_after_original_start_then_can_opt_in_during_take() {
    runtime(async {
        let schedule = Schedule::new();
        let plan = schedule.plan.clone();
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, 1000), plan.origin(), consent(7)).unwrap();
        let live = Test::default();
        channel.test_live_codec(live.clone());
        let screen = localtake_native_core::live::Screen::default();
        let mut f = Fixture::new_with_screen(
            channel.clone(),
            plan.clone(),
            Default::default(),
            false,
            Some(screen.clone()),
        )
        .await;
        let _release = Release(live.clone());
        let _unblock = Unblock(h.clone());
        let (start, stop, first) = schedule_after_prepared(&schedule, &h, &f, 1000, 0).await;
        f.start(start).unwrap();
        inject(&h, &plan, first, 0).await;
        assert!(!screen.state().allowed);
        assert_eq!(live.snapshot().created, 0);
        // Permission is additional to original consent and may be given after
        // Prepare/Start. Only subsequent completion facts enter its new epoch.
        screen.set_enabled(true);
        channel.set_live_allowed(true);
        inject(&h, &plan, first, 1).await;
        inject(&h, &plan, first, 2).await;
        live.wait(|p| p.pushes >= 1);
        until(|| screen.state().active).await;
        assert!(screen.state().active);
        let end = f.finish(Some(stop)).await;
        proof(&channel, true);
        assert!(end.report.complete, "{:?}", end.report.issues);
        let p = live.snapshot();
        assert!(p.screen);
        assert_eq!(p.settings, Some((16, 16, 15, 1, 2_500_000)));
        assert_eq!(p.created, p.drops);
        assert!(!p.frames.is_empty());
        assert!(
            p.frames
                .iter()
                .all(|(at, _, n)| *at < 10_000_000 && *n == 384)
        );
        assert!(
            p.frames[0].0 >= first + 200_000,
            "pre-activation completion was reused"
        );
        assert_eq!(end.report.tracks[0].kind, Kind::Screen);
        assert_eq!(
            end.report.tracks[0].settings["nativeAndroidScreenConsentRevision"],
            7
        );
        h.edit(|s| assert_eq!(s.calls.iter().filter(|x| **x == "qualified").count(), 1));
    });
}
#[test]
fn foreign_live_room_clock_is_rejected_before_consuming_original_binding() {
    runtime(async {
        let (plan, _, _) = crate::video_source::macos::original_tests::plans(1000);
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, 1000), plan.origin(), consent(7)).unwrap();
        let live = Test::default();
        let screen = localtake_native_core::live::Screen::default();
        screen.set_enabled(true);
        let (mut worker, input) = crate::live_camera::Worker::spawn_screen_test(
            screen,
            profile().settings(),
            Instant::now(),
            live.clone(),
        )
        .unwrap();
        let _release = Release(live.clone());
        let _unblock = Unblock(h.clone());
        let writer = writer::fixture_input(&plan, profile().settings(), 7);
        assert!(
            channel
                .open_tapped(
                    plan,
                    localtake_native_core::Quality::P720,
                    writer,
                    Some(input)
                )
                .is_err()
        );
        assert!(channel.ready());
        assert_eq!(live.snapshot().created, 0);
        channel.close_room().await.unwrap_err();
        worker.close().await;
        h.edit(|s| assert!(!s.calls.contains(&"qualified")));
    });
}
#[test]
fn room_video_enable_alone_cannot_bypass_this_android_grants_separate_live_permission() {
    runtime(async {
        let schedule = Schedule::new();
        let plan = schedule.plan.clone();
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, 1000), plan.origin(), consent(7)).unwrap();
        let live = Test::default();
        channel.test_live_codec(live.clone());
        let screen = localtake_native_core::live::Screen::default();
        screen.set_enabled(true);
        let mut f = Fixture::new_with_screen(
            channel.clone(),
            plan.clone(),
            Default::default(),
            false,
            Some(screen.clone()),
        )
        .await;
        let _release = Release(live.clone());
        let _unblock = Unblock(h.clone());
        let (start, stop, first) = schedule_after_prepared(&schedule, &h, &f, 900, 0).await;
        f.start(start).unwrap();
        inject(&h, &plan, first, 0).await;
        inject(&h, &plan, first, 1).await;
        inject(&h, &plan, first, 2).await;
        let end = f.finish(Some(stop)).await;
        proof(&channel, true);
        assert!(end.report.complete, "{:?}", end.report.issues);
        assert_eq!(live.snapshot().created, 0);
        assert!(!screen.state().active);
    });
}
#[test]
fn failed_live_codec_keeps_originals_complete_and_sdk_owner_single() {
    runtime(async {
        let schedule = Schedule::new();
        let plan = schedule.plan.clone();
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, 1000), plan.origin(), consent(7)).unwrap();
        let live = Test::default();
        live.fail_push(true);
        channel.test_live_codec(live.clone());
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
        let _release = Release(live.clone());
        let _unblock = Unblock(h.clone());
        let (start, stop, first) = schedule_after_prepared(&schedule, &h, &f, 1000, 0).await;
        f.start(start).unwrap();
        inject(&h, &plan, first, 0).await;
        inject(&h, &plan, first, 1).await;
        until(|| !screen.state().error.is_empty()).await;
        inject(&h, &plan, first, 2).await;
        inject(&h, &plan, first, 3).await;
        let end = f.finish(Some(stop)).await;
        proof(&channel, true);
        assert!(end.report.complete, "{:?}", end.report.issues);
        assert!(end.completion.issues.is_empty());
        assert!(end.snapshot.reason.is_empty());
        assert!(original.trace.lock().unwrap().pixels.len() >= 4);
        assert_eq!(live.snapshot().created, 1);
        assert_eq!(live.snapshot().drops, 1);
        h.edit(|s| {
            assert_eq!(s.calls.iter().filter(|x| **x == "claim").count(), 1);
            assert!(s.dropped);
        });
    });
}
#[test]
fn blocked_live_encode_and_disposal_do_not_block_original_capture_or_archive_commit() {
    runtime(async {
        let schedule = Schedule::new();
        let plan = schedule.plan.clone();
        let h = Harness::new();
        let channel = Channel::spawn(owner(&h, &plan, 1000), plan.origin(), consent(7)).unwrap();
        let live = Test::default();
        live.hold_push(true);
        live.hold_drop(true);
        channel.test_live_codec(live.clone());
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
        let _release = Release(live.clone());
        let _unblock = Unblock(h.clone());
        let (start, stop, first) = schedule_after_prepared(&schedule, &h, &f, 900, 0).await;
        f.start(start).unwrap();
        inject(&h, &plan, first, 0).await;
        inject(&h, &plan, first, 1).await;
        live.wait(|p| p.pushes == 1);
        inject(&h, &plan, first, 2).await;
        inject(&h, &plan, first, 3).await;
        let path = f.path();
        let mut finishing = Box::pin(f.finish(Some(stop)));
        let committed = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::select! {
                _ = &mut finishing => panic!("actual live join was skipped"),
                _ = async {
                    while !path.exists() {
                        // Avoid flooding the real archive directory with
                        // metadata reads while its writer is committing it.
                        tokio::time::sleep(Duration::from_millis(1)).await;
                    }
                } => {}
            }
        })
        .await;
        if committed.is_err() {
            let state = live.snapshot();
            panic!(
                "Archive before Live release: producer={:?}, original_frames={}, live_pushes={}, live_drop_entered={}, live_drops={}",
                channel.completion(),
                original.trace.lock().unwrap().pixels.len(),
                state.pushes,
                state.drop_entered,
                state.drops
            );
        }
        assert!(channel.completion().unwrap().actual_producer_thread_joined);
        assert!(!screen.state().active);
        assert!(original.trace.lock().unwrap().pixels.len() >= 4);
        live.hold_push(false);
        live.wait(|p| p.drop_entered == 1);
        assert_eq!(live.snapshot().drops, 0);
        assert!(path.exists());
        live.hold_drop(false);
        let end = tokio::time::timeout(Duration::from_secs(5), finishing)
            .await
            .unwrap();
        assert!(end.report.complete, "{:?}", end.report.issues);
        proof(&channel, true);
        assert_eq!(live.snapshot().drops, 1);
    });
}
