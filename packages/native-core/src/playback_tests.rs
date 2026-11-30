use super::*;
#[test]
fn observed_output_heads_are_fresh_and_fenced_by_current_sources_and_revision() {
    use crate::media_clock::SampleTime;
    use std::time::Duration;
    let audio = Audio::available();
    audio.set_enabled(true);
    let original = audio.source(Uuid::new_v4()).unwrap();
    let revision = audio.state().revision;
    let batch = audio.take(revision).unwrap().pop().unwrap();
    let now = Instant::now();
    let point = OutputPoint {
        peer: batch.peer,
        stream: batch.stream,
        position: SampleTime {
            timestamp: 123,
            fraction: 0.37,
            sender_time: None,
        },
        received: now,
    };
    let head = OutputHead {
        device: None,
        frame: 4800,
        queued: 1920,
        observed: now,
        uncertainty: Duration::ZERO,
        sources: vec![point.clone()],
    };
    audio.head(revision, Some(head.clone()));
    assert!(audio.state().head.is_none(), "no ready output");
    audio.ready(revision);
    audio.head(revision, Some(head.clone()));
    assert_eq!(
        audio.state().head.unwrap().sources[0].position,
        point.position
    );
    for kind in 0..4 {
        let mut bad = head.clone();
        match kind {
            0 => bad.observed -= Duration::from_millis(101),
            1 => bad.observed += Duration::from_secs(1),
            2 => bad.uncertainty = Duration::from_millis(11),
            _ => bad.queued = 9601,
        };
        audio.head(revision, Some(bad));
        assert!(audio.state().head.is_none(), "invalid observation {kind}");
    }
    for kind in 0..4 {
        let mut bad = head.clone();
        match kind {
            0 => bad.sources[0].received -= Duration::from_millis(401),
            1 => bad.sources[0].received += Duration::from_secs(1),
            2 => bad.sources[0].position.fraction = f64::NAN,
            _ => bad.queued = 0,
        };
        audio.head(revision, Some(bad));
        assert!(
            audio.state().head.unwrap().sources.is_empty(),
            "invalid source point {kind}"
        );
    }
    audio.head(revision, Some(head.clone()));
    let replacement = audio.source(batch.peer).unwrap();
    assert!(audio.state().head.unwrap().sources.is_empty());
    drop(original);
    audio.head(revision, Some(head.clone()));
    assert!(
        audio.state().head.unwrap().sources.is_empty(),
        "retired stream"
    );
    let mut current = head.clone();
    current.sources[0].stream = audio.take(revision).unwrap()[0].stream;
    audio.head(revision, Some(current.clone()));
    assert_eq!(audio.state().head.unwrap().sources.len(), 1);
    replacement.failed();
    assert!(audio.state().head.unwrap().sources.is_empty());
    audio.head(revision, Some(current));
    assert!(audio.state().head.unwrap().sources.is_empty());
    let last = audio.source(batch.peer).unwrap();
    let mut dropping = head.clone();
    dropping.sources[0].stream = audio.take(revision).unwrap()[0].stream;
    audio.head(revision, Some(dropping));
    assert_eq!(audio.state().head.unwrap().sources.len(), 1);
    drop(last);
    assert!(audio.state().head.unwrap().sources.is_empty());
    audio.set_enabled(false);
    audio.set_enabled(true);
    audio.ready(audio.state().revision);
    audio.head(revision, Some(head));
    assert!(audio.state().head.is_none(), "late old output");
    audio.close();
    assert!(audio.state().head.is_none());
}
#[test]
fn written_quanta_cannot_outlive_sources_revisions_or_input_age() {
    use crate::media_clock::SampleTime;
    use std::time::Duration;
    let audio = Audio::available();
    audio.set_enabled(true);
    let original = audio.source(Uuid::new_v4()).unwrap();
    let revision = audio.state().revision;
    audio.ready(revision);
    let batch = audio.take(revision).unwrap().pop().unwrap();
    let first = SampleTime {
        timestamp: 17,
        fraction: 0.25,
        sender_time: None,
    };
    let span = OutputSpan {
        peer: batch.peer,
        stream: batch.stream,
        frames: 960,
        first,
        last: first.advance(959.).unwrap(),
        received: Instant::now(),
    };
    audio.written(revision, 960, vec![span.clone(), span.clone()]);
    assert_eq!(audio.state().written.len(), 1, "one receipt per source");
    for kind in 0..5 {
        let mut bad = span.clone();
        match kind {
            0 => bad.received -= Duration::from_millis(201),
            1 => bad.received += Duration::from_secs(1),
            2 => bad.stream = Uuid::new_v4(),
            3 => bad.frames = 959,
            _ => bad.last = first.advance(2000.).unwrap(),
        }
        audio.written(revision, 960, vec![bad]);
        assert!(audio.state().written.is_empty(), "rejected receipt {kind}");
    }
    audio.written(revision, 960, vec![span.clone()]);
    audio.set_enabled(false);
    audio.set_enabled(true);
    let current = audio.state().revision;
    audio.ready(current);
    audio.written(revision, 960, vec![span.clone()]);
    assert!(
        audio.state().written.is_empty(),
        "late write cannot revive an old output"
    );
    audio.written(current, 960, vec![span.clone()]);
    assert_eq!(audio.state().written.len(), 1);
    let source = audio.source(batch.peer).unwrap();
    drop(original);
    assert!(audio.state().written.is_empty());
    audio.written(current, 960, vec![span.clone()]);
    assert!(
        audio.state().written.is_empty(),
        "replaced source has a new stream identity"
    );
    let mut replacement = span;
    replacement.stream = audio.take(current).unwrap()[0].stream;
    audio.written(current, 960, vec![replacement.clone()]);
    source.failed();
    assert!(audio.state().written.is_empty());
    audio.written(current, 960, vec![replacement]);
    assert!(audio.state().written.is_empty());
    audio.close();
    assert!(audio.state().written.is_empty());
}
#[test]
fn explicit_mute_bounds_replacement_and_old_failures_do_not_reach_new_output() {
    let audio = Audio::available();
    let peer = Uuid::new_v4();
    let first = audio.source(peer).unwrap();
    first.packet(0, 0, &[1]);
    assert!(audio.take(0).is_none());
    audio.set_enabled(true);
    let rev = audio.state().revision;
    for i in 0..31 {
        first.packet(i, u32::from(i) * 960, &[1; MAX_PACKET]);
    }
    let b = audio.take(rev).unwrap();
    assert_eq!(b[0].packets.len(), 1);
    assert_eq!(b[0].packets[0].sequence, 30);
    first.packet(31, 0, &[0; MAX_PACKET + 1]);
    assert!(audio.take(rev).unwrap()[0].packets.is_empty());
    let next = audio.source(peer).unwrap();
    first.packet(32, 0, &[1]);
    drop(first);
    next.packet(33, 0, &[1]);
    assert_eq!(audio.take(rev).unwrap()[0].packets[0].sequence, 33);
    audio.set_enabled(false);
    audio.set_enabled(true);
    audio.failed(rev, "old failure");
    assert!(audio.state().enabled && audio.state().error.is_empty());
    assert!(audio.take(rev).is_none());
    let current = audio.state().revision;
    assert!(audio.take(current).unwrap()[0].packets.is_empty());
    let held = audio.0.inner.lock().unwrap();
    next.packet(34, 0, &[1]); // no capacity wait on a busy consumer
    drop(held);
    drop(next);
    assert!(audio.take(current).unwrap().is_empty());
    audio.close();
    audio.set_enabled(true);
    assert!(!audio.state().enabled && audio.source(peer).is_none());
    assert!(!Audio::default().offered());
}
#[test]
fn independent_stream_errors_and_three_peers_keep_their_budgets() {
    let audio = Audio::available();
    audio.set_enabled(true);
    let peers: Vec<_> = (0..PEERS).map(|_| Uuid::new_v4()).collect();
    let sources: Vec<_> = peers.iter().map(|p| audio.source(*p).unwrap()).collect();
    assert!(audio.source(Uuid::new_v4()).is_none());
    let rev = audio.state().revision;
    for s in &sources {
        for i in 0..PACKETS {
            s.packet(i as u16, i as u32 * 960, &[1; MAX_PACKET]);
        }
    }
    let batches = audio.take(rev).unwrap();
    assert_eq!(
        batches
            .iter()
            .map(|b| b.packets.iter().map(|p| p.bytes.len()).sum::<usize>())
            .sum::<usize>(),
        PEERS * PACKETS * MAX_PACKET
    );
    let bad = &batches[0];
    audio.stream_failed(bad.peer, bad.stream);
    assert_eq!(audio.take(rev).unwrap().len(), PEERS - 1);
    assert!(audio.state().enabled && !audio.state().error.is_empty());
}
#[tokio::test]
async fn cancelled_adapter_close_keeps_the_actual_owner_until_join() {
    let audio = Audio::available();
    let (release, held) = tokio::sync::oneshot::channel();
    let mut port = Port::spawn(audio.clone(), |_, mut stop| async move {
        let _ = stop.wait_for(|v| *v).await;
        let _ = held.await;
    });
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(10), port.close())
            .await
            .is_err()
    );
    assert!(audio.state().closed && port.task.is_some());
    release.send(()).unwrap();
    port.close().await.unwrap();
    assert!(port.task.is_none());
}
