use super::*;
#[test]
fn keyframe_requests_coalesce_and_only_the_current_publisher_can_take_them() {
    let camera = Camera::default();
    let screen = Screen::default();
    camera.set_enabled(true);
    screen.set_enabled(true);
    let revision = camera.capture_revision().unwrap();
    let mut source = camera.source(&config()).unwrap();
    let other = screen.source(&config()).unwrap();
    let mut link = camera.subscribe();
    source.frame(1, true, &picture(true, 20));
    let generation = link.take().unwrap().generation;
    for _ in 0..16 {
        camera.request_keyframe(generation);
    }

    let now = Instant::now();
    let take_at = |at| {
        camera.inner.lock().unwrap().take_keyframe_request(source.id, revision, at)
    };
    assert!(!other.take_keyframe_request(screen.capture_revision().unwrap()));
    assert!(take_at(now));
    assert!(!take_at(now + KEYFRAME_REQUEST_INTERVAL));
    camera.request_keyframe(generation);
    assert!(!take_at(now + KEYFRAME_REQUEST_INTERVAL / 2));
    assert!(take_at(now + KEYFRAME_REQUEST_INTERVAL));

    camera.request_keyframe(generation);
    source.frame(2, true, &picture(true, 20));
    assert!(!source.take_keyframe_request(revision));
    camera.request_keyframe(generation);
    let mut replacement = camera.source(&config()).unwrap();
    replacement.frame(3, true, &picture(true, 20));
    camera.request_keyframe(generation);
    assert!(!source.stopper().take_keyframe_request(revision));
    assert!(!replacement.take_keyframe_request(revision));
    let next_generation = link.take().unwrap().generation;
    camera.request_keyframe(next_generation);
    assert!(!source.take_keyframe_request(revision));
    assert!(replacement.take_keyframe_request(revision));

    camera.request_keyframe(next_generation);
    camera.set_enabled(false);
    camera.request_keyframe(next_generation);
    assert!(!replacement.take_keyframe_request(revision));
    camera.set_enabled(true);
    let mut resumed = camera.source(&config()).unwrap();
    resumed.frame(4, true, &picture(true, 20));
    assert!(!resumed.take_keyframe_request(camera.capture_revision().unwrap()));
}

#[test]
fn restart_gives_the_current_enabled_attempt_a_fresh_revision_without_changing_consent() {
    let camera = Camera::default();
    assert!(!camera.restart(0));
    camera.set_enabled(true);
    let first = camera.capture_revision().unwrap();
    let mut source = camera.source(&config()).unwrap();
    source.frame(1, true, &picture(true, 20));
    assert!(camera.state().active);
    assert!(camera.restart(first));
    let second = camera.capture_revision().unwrap();
    assert_ne!(first, second);
    assert!(camera.state().enabled && !camera.state().active && camera.state().error.is_empty());
    // The old publisher is retired; stale or paused callers change nothing.
    assert!(!camera.restart(first));
    assert!(camera.preparing(second));
    camera.set_enabled(false);
    assert!(!camera.restart(camera.capture_revision().unwrap_or(second)));
    drop(source);
}
#[test]
fn preparing_clears_only_current_inactive_enabled_attempt_and_publishes_no_media() {
    let camera = Camera::default();
    assert!(!camera.preparing(0));
    let mut status = camera.updates();
    camera.set_enabled(true);
    let old = camera.capture_revision().unwrap();
    camera.failed(old, "old failed attempt");
    camera.set_enabled(false);
    camera.set_enabled(true);
    let current = camera.capture_revision().unwrap();
    camera.failed(current, "current failed attempt");
    assert!(!camera.preparing(old));
    assert_eq!(camera.state().error, "current failed attempt");
    assert!(camera.preparing(current));
    assert!(camera.state().error.is_empty());
    assert!(!camera.state().active);
    assert!(status.has_changed().unwrap());
    status.borrow_and_update();
    let mut source = camera.source(&config()).unwrap();
    source.frame(1, true, &picture(true, 20));
    assert!(camera.state().active);
    assert!(!camera.preparing(current));
    assert!(camera.state().active);
}
#[test]
fn capture_revision_and_stop_handle_reject_late_encode_config_errors_and_old_owners() {
    let camera = Camera::default();
    camera.set_enabled(true);
    let revision = camera.capture_revision().unwrap();
    let mut old = camera.source_at_revision(revision, &config()).unwrap();
    let stop = old.stopper();
    old.frame_at_revision(revision, 1, true, &picture(true, 20));
    assert!(camera.state().active);
    camera.set_enabled(false);
    camera.set_enabled(true);
    old.frame_at_revision(revision, 2, true, &picture(true, 20));
    assert!(!camera.state().active);
    assert!(camera.source_at_revision(revision, &config()).is_none());
    camera.failed(revision, "late old encoder failure");
    assert!(camera.state().error.is_empty());
    let current = camera.capture_revision().unwrap();
    let mut replacement = camera.source_at_revision(current, &config()).unwrap();
    replacement.frame_at_revision(current, 3, true, &picture(true, 20));
    stop.close();
    drop(old);
    assert!(camera.state().active);
    replacement.stopper().close();
    assert!(!camera.state().active);
    assert!(camera.state().allowed);
}
fn config() -> Vec<u8> {
    vec![
        1, 66, 0xe0, 31, 0xff, 0xe1, 0, 4, 0x67, 66, 0xe0, 31, 1, 0, 2, 0x68, 1,
    ]
}
fn picture(key: bool, size: usize) -> Vec<u8> {
    let mut bytes = (size as u32).to_be_bytes().to_vec();
    bytes.push(if key { 0x65 } else { 0x41 });
    bytes.resize(4 + size, 1);
    bytes
}
#[test]
fn explicit_enable_config_and_frame_validation_fail_only_the_live_source() {
    let camera = Camera::default();
    assert!(camera.source(&config()).is_none());
    camera.set_enabled(true);
    for index in [0, 1, 2, 3, 4, 5, 6, 8, 12, 14] {
        let mut invalid = config();
        invalid[index] ^= 0xff;
        assert!(camera.source(&invalid).is_none(), "config {index}");
        assert!(!camera.state().error.is_empty());
    }
    let mut source = camera.source(&config()).unwrap();
    assert!(camera.state().error.is_empty());
    source.frame(10, true, &picture(true, 20));
    assert!(camera.state().active);
    source.frame(11, false, &picture(true, 20));
    assert!(!camera.state().active);
    assert!(!camera.state().error.is_empty());
    assert!(camera.inner.lock().unwrap().frames.is_empty());
    for bytes in [
        vec![],
        vec![0, 0, 0, 1, 0x41, 2],
        vec![0, 0, 0, 0],
        picture(false, MAX_FRAME),
        vec![0, 0, 0, 1, 0xc1],
    ] {
        assert!(!valid_frame(&bytes, false));
    }
    assert!(!valid_frame(
        &[picture(false, 1).repeat(MAX_NALS + 1)].concat(),
        false
    ));
    let mut source = camera.source(&config()).unwrap();
    source.frame(12, true, &picture(true, 20));
    source.frame(12, false, &picture(false, 20));
    assert!(!camera.state().active);
}
#[test]
fn bounded_shared_ring_restarts_a_lagging_peer_at_idr_without_blocking_healthy_peer() {
    let camera = Camera::default();
    camera.set_enabled(true);
    let mut source = camera.source(&config()).unwrap();
    let mut healthy = camera.subscribe();
    let mut slow = camera.subscribe();
    for index in 1..=80 {
        let key = index == 1 || index == 60;
        let bytes = picture(key, 170_000);
        source.frame(index, key, &bytes);
        let frame = healthy.take().unwrap();
        assert_eq!(frame.at_us, index);
        assert_eq!(frame.bytes, bytes);
        if index == 1 {
            let other = slow.take().unwrap();
            assert!(Arc::ptr_eq(&frame, &other));
        }
        let inner = camera.inner.lock().unwrap();
        assert!(inner.frames.len() <= MAX_FRAMES);
        assert!(inner.bytes <= MAX_BYTES);
    }
    assert_eq!(slow.take().unwrap().at_us, 60);
    assert_eq!(slow.take().unwrap().at_us, 61);
    slow.reset();
    assert!(slow.take().is_none());
    source.frame(81, false, &picture(false, 20));
    assert!(slow.take().is_none());
    source.frame(82, true, &picture(true, 20));
    assert_eq!(slow.take().unwrap().at_us, 82);
}
#[test]
fn pause_replacement_drop_and_busy_state_invalidate_predictive_chains() {
    let camera = Camera::default();
    camera.set_enabled(true);
    let mut source = camera.source(&config()).unwrap();
    let mut peer = camera.subscribe();
    source.frame(1, true, &picture(true, 20));
    let old = peer.take().unwrap();
    {
        let _busy = camera.inner.lock().unwrap();
        source.frame(2, false, &picture(false, 20)); // try_lock must return
    }
    source.frame(3, false, &picture(false, 20));
    assert!(!camera.current(old.generation));
    assert!(peer.take().is_none());
    source.frame(4, true, &picture(true, 20));
    assert_eq!(peer.take().unwrap().at_us, 4);
    camera.set_enabled(false);
    assert!(
        camera.offered(),
        "pause must preserve the SDP camera capability on rebuild"
    );
    assert!(peer.take().is_none());
    source.frame(5, true, &picture(true, 20));
    assert!(!camera.state().active);
    camera.set_enabled(true);
    source.frame(6, false, &picture(false, 20));
    assert!(peer.take().is_none());
    source.frame(7, true, &picture(true, 20));
    assert_eq!(peer.take().unwrap().at_us, 7);
    let mut replacement = camera.source(&config()).unwrap();
    drop(source);
    replacement.frame(8, true, &picture(true, 20));
    assert!(camera.state().active);
    assert_eq!(peer.take().unwrap().at_us, 8);
    drop(replacement);
    assert!(!camera.state().active);
    assert!(peer.take().is_none());
}
#[tokio::test(flavor = "current_thread")]
async fn subscriber_wakes_and_starts_only_at_a_fresh_key_picture() {
    let camera = Camera::default();
    camera.set_enabled(true);
    let revision = camera.capture_revision().unwrap();
    let mut source = camera.source(&config()).unwrap();
    source.frame(1, true, &picture(true, 20));
    let mut states = camera.updates();
    let _ = states.borrow_and_update();
    let mut peer = camera.subscribe();
    source.frame(2, false, &picture(false, 20));
    assert!(
        !states.has_changed().unwrap(),
        "predictive frames do not wake room/UI status consumers"
    );
    assert!(peer.take().is_none());
    assert!(source.take_keyframe_request(revision));
    let task = tokio::spawn(async move { peer.next().await.unwrap().at_us });
    tokio::task::yield_now().await;
    source.frame(3, true, &picture(true, 20));
    assert_eq!(
        tokio::time::timeout(std::time::Duration::from_secs(1), task)
            .await
            .unwrap()
            .unwrap(),
        3
    );
    assert!(!camera.inner.lock().unwrap().keyframe_pending);
}
