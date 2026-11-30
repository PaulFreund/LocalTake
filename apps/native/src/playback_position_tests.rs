use super::*;
use localtake_native_core::media_clock::SampleTime;
use uuid::Uuid;
fn snapshot(submitted: u64, queued: usize, now: Instant) -> Option<Position> {
    Some(Position {
        device: None,
        submitted,
        queued,
        observed: now,
        uncertainty: Duration::ZERO,
    })
}
fn span(first: u32, frames: usize, ratio: f64, now: Instant) -> port::OutputSpan {
    let first = SampleTime {
        timestamp: first,
        fraction: 0.37,
        sender_time: None,
    };
    port::OutputSpan {
        peer: Uuid::new_v4(),
        stream: Uuid::new_v4(),
        frames,
        first,
        last: first.advance((frames - 1) as f64 * ratio).unwrap(),
        received: now,
    }
}
#[test]
fn priming_and_variable_quanta_project_the_older_filtered_source_at_the_read_head() {
    let now = Instant::now();
    let mut t = Timeline::default();
    assert!(
        t.observe(snapshot(2400, 2400, now), now)
            .unwrap()
            .sources
            .is_empty()
    );
    let a = span(u32::MAX - 30, 960, 1.0007, now);
    let b = span(27_000, 480, 0.9993, now);
    t.written(960, vec![a.clone()]);
    t.written(480, vec![b.clone()]);
    let first = t.observe(snapshot(3840, 1200, now), now).unwrap();
    assert_eq!(first.frame, 2640);
    assert_eq!(first.sources.len(), 1);
    assert!((first.sources[0].position.distance(a.first).unwrap() - 240. * 1.0007).abs() < 1e-9);
    assert_eq!(first.sources[0].stream, a.stream);
    let second = t.observe(snapshot(3840, 240, now), now).unwrap();
    assert_eq!(second.sources[0].stream, b.stream);
    assert!((second.sources[0].position.distance(b.first).unwrap() - 240. * 0.9993).abs() < 1e-9);
    assert!(
        t.observe(snapshot(3840, 0, now), now)
            .unwrap()
            .sources
            .is_empty(),
        "empty queue has no source sample or extrapolated progress"
    );
}
#[test]
fn observation_loss_reset_regression_and_slow_or_stale_queries_never_guess_a_time() {
    let now = Instant::now();
    for kind in 0..7 {
        let mut t = Timeline::default();
        t.observe(snapshot(1000, 0, now), now);
        t.written(960, vec![span(100, 960, 1., now)]);
        assert_eq!(
            t.observe(snapshot(1960, 480, now), now)
                .unwrap()
                .sources
                .len(),
            1
        );
        let mut p = snapshot(1960, 400, now).unwrap();
        match kind {
            0 => p.submitted = 2000, // untracked write/reset
            1 => p.queued = 600,     // read head cannot move backwards
            2 => p.uncertainty = Duration::from_millis(11),
            3 => p.observed -= Duration::from_millis(101),
            4 => p.observed += Duration::from_secs(1),
            5 => p.queued = PCM + 1,
            _ => p.submitted = 1,
        }
        assert!(
            t.observe(Some(p), now).is_none_or(|h| h.sources.is_empty()),
            "invalid observation {kind}"
        );
    }
    let mut t = Timeline::default();
    t.observe(snapshot(1000, 0, now), now);
    t.written(960, vec![span(100, 960, 1., now)]);
    assert!(t.observe(None, now).is_none());
    assert!(
        t.observe(snapshot(1960, 480, now), now)
            .unwrap()
            .sources
            .is_empty()
    );
}
#[test]
fn bounded_metadata_silence_and_three_independent_contributors_keep_their_identity() {
    let now = Instant::now();
    let mut t = Timeline::default();
    t.observe(snapshot(9600, 9600, now), now);
    for n in 0..=INTERVALS {
        t.written(1, vec![span(n as u32, 1, 1., now)]);
    }
    assert_eq!(t.quanta.len(), INTERVALS);
    let submitted = 9600 + INTERVALS as u64 + 1;
    assert!(
        t.observe(snapshot(submitted, INTERVALS + 1, now), now)
            .unwrap()
            .sources
            .is_empty(),
        "discarded metadata is unknown, not relabeled"
    );
    assert_eq!(
        t.observe(snapshot(submitted, 1, now), now).unwrap().sources[0]
            .position
            .timestamp,
        INTERVALS as u32
    );
    t.written(960, vec![]);
    let end = submitted + 960;
    assert!(
        t.observe(snapshot(end, 480, now), now)
            .unwrap()
            .sources
            .is_empty(),
        "output silence has no fabricated source"
    );
    let spans: Vec<_> = [0.9993, 1., 1.0007]
        .into_iter()
        .enumerate()
        .map(|(i, r)| span(i as u32 * 10000, 960, r, now))
        .collect();
    t.written(960, spans.clone());
    let head = t.observe(snapshot(end + 960, 720, now), now).unwrap();
    assert_eq!(head.sources.len(), 3);
    for (p, s) in head.sources.iter().zip(spans) {
        assert_eq!(p.peer, s.peer);
        assert!(
            (p.position.distance(s.first).unwrap()
                - 240. * (s.last.distance(s.first).unwrap() / 959.))
                .abs()
                < 1e-9
        );
    }
    t.observe(snapshot(u64::MAX, 0, now), now);
    t.written(1, vec![]);
    assert!(t.submitted.is_none() && t.quanta.is_empty());
}
