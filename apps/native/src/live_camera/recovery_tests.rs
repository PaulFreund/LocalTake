//! Real live worker and publication; only the explicit !Send codec is synthetic.
use super::*;
use codec::{Failure, Test};
struct Release(Test);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.hold_push(false);
        self.0.hold_drop(false);
    }
}
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 8_000_000,
    }
}
fn start(screen: bool, codec: &Test) -> (Worker, Input, Video) {
    let video = if screen {
        (*Screen::default()).clone()
    } else {
        (*Camera::default()).clone()
    };
    video.set_enabled(true);
    let (worker, input) = Worker::spawn_owned(
        video.clone(),
        settings(),
        screen.then(Instant::now),
        "Live-Test",
        codec::Factory::Test(codec.clone()),
    )
    .unwrap();
    (worker, input, video)
}
fn until(mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < deadline, "live recovery deadline");
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn pair(input: &Input, revision: u64, at: u64) {
    let bytes = vec![128; settings().frame_bytes().unwrap()];
    input.frame_at_revision(settings(), at, &bytes, Some(revision));
    std::thread::sleep(Duration::from_millis(75));
    input.frame_at_revision(settings(), at + 75_000, &bytes, Some(revision));
}
fn close(worker: &mut Worker) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(worker.close());
}
#[test]
fn construction_prime_description_push_and_packet_failures_need_fresh_consent_for_both_roles() {
    for screen in [false, true] {
        for stage in [
            Failure::Create,
            Failure::Prime,
            Failure::Description,
            Failure::Push,
            Failure::Packet,
        ] {
            let codec = Test::default();
            codec.fail(Some(stage));
            let (mut worker, input, video) = start(screen, &codec);
            let _release = Release(codec.clone());
            let old = video.capture_revision().unwrap();
            pair(&input, old, 1);
            until(|| video.state().error.contains("pausieren und fortsetzen"));
            assert!(!video.state().active, "{screen}/{stage:?}");
            assert!(video.state().error.contains("pausieren und fortsetzen"));
            assert!(!worker.thread.as_ref().unwrap().is_finished());
            codec.fail(None);
            pair(&input, old, 200_000);
            assert_eq!(
                codec.snapshot().attempts,
                1,
                "same revision retried: {screen}/{stage:?}"
            );
            {
                let q = input.mailbox.queue.lock().unwrap();
                assert_eq!(q.failed_revision, Some(old));
                assert!(q.latest.is_none() && q.held.is_none());
            }
            video.set_enabled(false);
            video.set_enabled(true);
            let fresh = video.capture_revision().unwrap();
            assert_ne!(old, fresh);
            pair(&input, fresh, 500_000);
            until(|| video.state().active);
            assert!(video.state().error.is_empty());
            assert_eq!(codec.snapshot().attempts, 2);
            assert_eq!(codec.snapshot().screen, screen);
            close(&mut worker);
            assert!(!video.state().active);
            assert_eq!(codec.snapshot().created, codec.snapshot().drops);
        }
    }
}
#[test]
fn keyframe_failure_retires_publication_before_actual_disposal_and_waits_before_recreation() {
    let codec = Test::default();
    codec.fail(Some(Failure::Keyframe));
    codec.hold_drop(true);
    let (mut worker, input, video) = start(true, &codec);
    let _release = Release(codec.clone());
    let old = video.capture_revision().unwrap();
    pair(&input, old, 1);
    until(|| video.state().active);
    until(|| !video.state().error.is_empty());
    codec.wait(|p| p.drop_entered == 1);
    assert!(!video.state().active);
    assert_eq!(codec.snapshot().drops, 0);
    codec.fail(None);
    video.set_enabled(false);
    video.set_enabled(true);
    let fresh = video.capture_revision().unwrap();
    pair(&input, fresh, 4_000_000);
    assert_eq!(
        codec.snapshot().attempts,
        1,
        "new codec overlapped old destruction"
    );
    codec.hold_drop(false);
    pair(&input, fresh, 4_200_000);
    until(|| video.state().active);
    assert_eq!(codec.snapshot().attempts, 2);
    close(&mut worker);
    assert_eq!(codec.snapshot().created, codec.snapshot().drops);
}
#[test]
fn a_late_failed_old_encode_preserves_the_new_revisions_queue_and_status() {
    let codec = Test::default();
    codec.hold_push(true);
    codec.hold_drop(true);
    codec.fail_next_push();
    let (mut worker, input, video) = start(true, &codec);
    let _release = Release(codec.clone());
    let old = video.capture_revision().unwrap();
    pair(&input, old, 1);
    codec.wait(|p| p.pushes == 1);
    video.set_enabled(false);
    video.set_enabled(true);
    let fresh = video.capture_revision().unwrap();
    let status = video.state();
    pair(&input, fresh, 200_000);
    codec.hold_push(false);
    codec.wait(|p| p.drop_entered == 1);
    assert_eq!(
        video.state(),
        status,
        "stale failure overwrote a newer user revision"
    );
    {
        let q = input.mailbox.queue.lock().unwrap();
        assert_eq!(q.latest.as_ref().unwrap().revision, fresh);
        assert_eq!(q.held.as_ref().unwrap().revision, fresh);
    }
    assert_eq!(codec.snapshot().attempts, 1);
    codec.hold_drop(false);
    pair(&input, fresh, 400_000);
    until(|| video.state().active);
    assert!(video.state().error.is_empty());
    close(&mut worker);
    assert_eq!(codec.snapshot().created, codec.snapshot().drops);
}
#[test]
fn cancelled_close_after_failure_keeps_the_actual_join_and_cannot_recreate_after_close() {
    let codec = Test::default();
    codec.fail(Some(Failure::Push));
    codec.hold_drop(true);
    let (mut worker, input, video) = start(true, &codec);
    let _release = Release(codec.clone());
    pair(&input, video.capture_revision().unwrap(), 1);
    until(|| !video.state().error.is_empty());
    codec.wait(|p| p.drop_entered == 1);
    assert!(!video.state().active);
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            for _ in 0..3 {
                assert!(
                    tokio::time::timeout(Duration::from_millis(20), worker.close())
                        .await
                        .is_err()
                );
                assert!(worker.joining.is_some());
            }
            codec.fail(None);
            video.set_enabled(false);
            video.set_enabled(true);
            pair(&input, video.capture_revision().unwrap(), 200_000);
            assert_eq!(codec.snapshot().attempts, 1);
            assert!(input.mailbox.queue.lock().unwrap().closed);
            codec.hold_drop(false);
            tokio::time::timeout(Duration::from_secs(5), worker.close())
                .await
                .unwrap();
        });
    assert!(!video.state().active);
    assert_eq!(codec.snapshot().created, codec.snapshot().drops);
    assert_eq!(codec.snapshot().attempts, 1);
}
