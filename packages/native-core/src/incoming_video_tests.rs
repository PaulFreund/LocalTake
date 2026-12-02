use super::*;
fn unit(key: bool, size: usize) -> Unit {
    Unit {
        timestamp: 0,
        sender_time: None,
        key,
        received: Instant::now(),
        bytes: vec![1; size],
    }
}
fn frame() -> Frame {
    Frame {
        width: 16,
        height: 16,
        rgb: vec![90; 16 * 16 * 3],
        monochrome: true,
        timing: None,
        presentation: None,
    }
}
#[test]
fn three_peers_bounded_queue_overflow_requires_key_and_fences_inflight_pixels() {
    let v = Video::available();
    let sources: Vec<_> = (0..PEERS)
        .map(|_| v.source(Uuid::new_v4()).unwrap())
        .collect();
    assert!(v.source(Uuid::new_v4()).is_none());
    assert!(v.source(Uuid::nil()).is_none());
    for s in &sources {
        assert!(s.submit(0, unit(true, MAX_UNIT)));
        for _ in 1..UNITS {
            assert!(s.submit(0, unit(false, MAX_UNIT)));
        }
    }
    assert_eq!(
        v.0.inner
            .lock()
            .unwrap()
            .streams
            .values()
            .map(|s| s.units.iter().map(|u| u.bytes.len()).sum::<usize>())
            .sum::<usize>(),
        PEERS * UNITS * MAX_UNIT
    );
    let old = v.take(0).unwrap();
    for s in &sources {
        assert!(s.submit(0, unit(false, 1)));
        assert!(!s.submit(0, unit(false, 1)));
        assert!(s.waiting());
        assert!(s.submit(0, unit(true, 1)));
    }
    for b in old {
        v.publish(b.peer, b.stream, 0, b.epoch, frame());
    }
    assert!(v.state().rows.iter().all(|r| r.frame.is_none()));
    for b in v.take(0).unwrap() {
        v.publish(b.peer, b.stream, 0, b.epoch, frame());
    }
    assert!(v.state().rows.iter().all(|r| r.frame.is_some()));
}
#[test]
fn pause_replacement_old_failures_and_closed_sources_cannot_revive_images() {
    let v = Video::available();
    let peer = Uuid::new_v4();
    let first = v.source(peer).unwrap();
    first.submit(0, unit(true, 1));
    let b = v.take(0).unwrap().pop().unwrap();
    v.set_enabled(false);
    v.set_enabled(true);
    v.publish(peer, b.stream, 0, b.epoch, frame());
    v.reset_stream(peer, b.stream, 0, b.epoch, Some("old"));
    assert!(v.state().rows[0].frame.is_none() && v.state().rows[0].error.is_empty());
    let current = v.state().revision;
    let next = v.source(peer).unwrap();
    drop(first);
    assert!(!next.submit(current, unit(false, 1)));
    assert!(next.submit(current, unit(true, 1)));
    let b = v.take(current).unwrap().pop().unwrap();
    v.publish(peer, b.stream, current, b.epoch, frame());
    let frozen = v.state().rows[0].frame.clone().unwrap();
    next.lost();
    // Loss keeps the last picture frozen; the stale epoch cannot replace it.
    next.submit(current, unit(true, 1));
    v.publish(peer, b.stream, current, b.epoch, frame());
    assert!(std::sync::Arc::ptr_eq(
        &frozen,
        v.state().rows[0].frame.as_ref().unwrap()
    ));
    v.reset_stream(peer, b.stream, current, b.epoch + 1, None);
    assert!(v.state().rows[0].frame.is_some() && v.state().rows[0].error.is_empty());
    v.reset_stream(peer, b.stream, current, b.epoch + 2, Some("kaputt"));
    assert!(v.state().rows[0].frame.is_none() && v.state().rows[0].error == "kaputt");
    assert!(!next.submit(current, unit(true, 1)));
    v.close();
    v.set_enabled(true);
    assert!(v.state().closed && !v.state().enabled && v.state().rows.is_empty());
    assert!(v.source(peer).is_none() && !Video::default().offered());
}
#[test]
fn queue_contention_does_not_discard_a_complete_delta_picture() {
    let video = Video::available();
    let source = video.source(Uuid::new_v4()).unwrap();
    assert!(source.submit(0, unit(true, 1)));
    assert!(video.take(0).unwrap()[0].unit.as_ref().unwrap().key);

    std::thread::scope(|scope| {
        let held = video.0.inner.lock().unwrap();
        let (entered, started) = std::sync::mpsc::sync_channel(0);
        let (done, result) = std::sync::mpsc::channel();
        let source = &source;
        scope.spawn(move || {
            entered.send(()).unwrap();
            done.send(source.submit(0, unit(false, 1))).unwrap();
        });
        started.recv().unwrap();
        let early = result.recv_timeout(Duration::from_millis(50));
        drop(held);
        assert!(matches!(early, Err(std::sync::mpsc::RecvTimeoutError::Timeout)));
        assert!(result.recv().unwrap());
        assert!(!video.take(0).unwrap()[0].unit.as_ref().unwrap().key);
    });
}
#[tokio::test]
async fn audio_and_video_are_both_cancelled_before_either_actual_join() {
    let video = Video::available();
    let (release, held) = tokio::sync::oneshot::channel();
    let mut p = crate::playback::Port::spawn(Default::default(), |_, mut stop| async move {
        stop.wait_for(|v| *v).await.ok();
        held.await.ok();
    })
    .with_video(video.clone(), |v, mut stop| async move {
        stop.wait_for(|v| *v).await.ok();
        assert!(v.state().closed);
    });
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(20), p.close())
            .await
            .is_err()
    );
    assert!(video.state().closed);
    release.send(()).unwrap();
    p.close().await.unwrap();
}
