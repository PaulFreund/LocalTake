use super::*;
use std::time::Duration;
fn mixed(buffer: &mut Buffer, now: Instant, count: usize) -> (Vec<f32>, Vec<u8>) {
    let mut output = vec![0.; count];
    let mut voices = vec![0; count];
    buffer.mix(now, &mut output, &mut voices);
    assert!(output.iter().all(|v| v.is_finite()));
    (output, voices)
}
#[test]
fn primes_whole_reserve_expires_idle_pcm_and_never_pads_filter_edges() {
    let now = Instant::now();
    let mut b = Buffer::default();
    b.push(&[0.25; 960], 0, now);
    assert!(mixed(&mut b, now, 960).1.iter().all(|n| *n == 0));
    b.push(&[0.25; 3000], 960, now + Duration::from_millis(20));
    let (values, voices) = mixed(&mut b, now + Duration::from_millis(20), 960);
    assert!(voices.iter().all(|n| *n == 1));
    assert!(values.iter().all(|v| (*v - 0.25).abs() < 0.000001));
    let (_, voices) = mixed(&mut b, now + Duration::from_millis(221), 960);
    assert!(voices.iter().all(|n| *n == 0));
    assert_eq!(b.len(), 0);
    assert!(!b.playing && b.timing.arrival.is_none());
}
#[test]
fn out_of_order_arrival_cannot_hide_expired_pcm_behind_a_fresh_span() {
    let now = Instant::now();
    let mut buffer = Buffer::default();
    buffer.push(&[0.1; 960], 0, now + Duration::from_millis(100));
    buffer.push(&[0.2; 960], 960, now);
    buffer.push(&[0.3; 960], 1920, now + Duration::from_millis(160));
    assert_eq!(buffer.len(), 2880);
    let (_, voices) = mixed(&mut buffer, now + Duration::from_millis(201), 480);
    assert!(voices.iter().all(|voice| *voice == 0));
    assert_eq!(buffer.len(), 960);
    assert_eq!(buffer.spans.front().unwrap().clock.timestamp, 1920);
}
#[test]
fn bounded_overflow_keeps_recent_pcm_and_supports_full_backend_quantum() {
    let now = Instant::now();
    let mut b = Buffer::default();
    for n in 0..30 {
        b.push(
            &[0.2; 960],
            n * 960,
            now + Duration::from_millis(u64::from(n) * 20),
        );
        assert!(b.len() <= CAPACITY);
    }
    assert_eq!(b.len(), CAPACITY);
    let (values, voices) = mixed(&mut b, now + Duration::from_millis(580), 9600);
    assert!(voices.iter().all(|v| *v == 1));
    assert!(values.iter().all(|v| (*v - 0.2).abs() < 0.000001));
    assert_eq!(b.len(), HISTORY);
    b.push(&vec![0.; CAPACITY + 1], 0, now);
    assert_eq!(b.len(), 0);
}
#[test]
fn timestamp_wrap_jitter_and_rebuffer_reserve_adapt_both_directions() {
    let now = Instant::now();
    let mut t = Timing::default();
    t.arrived(u32::MAX - 479, now);
    t.arrived(480, now + Duration::from_millis(20));
    assert_eq!(t.target(), MIN_RESERVE);
    for n in 0..12 {
        t.arrived(
            1440 + n * 960,
            now + Duration::from_millis(80 + u64::from(n) * 20),
        );
    }
    assert!(t.target() > MIN_RESERVE && t.target() <= MAX_RESERVE);
    let before = t.target();
    t.underrun();
    assert!(t.target() >= before);
    let elevated = t.floor;
    for _ in 0..3000 {
        t.played(t.target() as f64, 960);
    }
    assert!(t.floor < elevated && t.floor >= MIN_RESERVE);
    assert!((1. - MAX_RATIO_DELTA..=1. + MAX_RATIO_DELTA).contains(&t.ratio));
}
#[test]
fn underrun_rebuilds_reserve_instead_of_repeated_partial_output() {
    let now = Instant::now();
    let mut b = Buffer::default();
    b.push(&[0.3; 4000], 0, now);
    assert!(mixed(&mut b, now, 960).1.iter().all(|v| *v == 1));
    while b.playing {
        mixed(&mut b, now, 960);
    }
    let held = b.len();
    assert!(held < HISTORY + 960);
    let floor = b.timing.floor;
    assert!(floor > MIN_RESERVE);
    b.push(&[0.3; 960], 960, now + Duration::from_millis(20));
    assert!(
        mixed(&mut b, now + Duration::from_millis(20), 960)
            .1
            .iter()
            .all(|v| *v == 0)
    );
    b.push(&[0.3; 4800], 1920, now + Duration::from_millis(40));
    assert!(
        mixed(&mut b, now + Duration::from_millis(40), 960)
            .1
            .iter()
            .all(|v| *v == 1)
    );
}
#[test]
fn controlled_arrival_jitter_is_continuous_after_priming() {
    let now = Instant::now();
    let mut b = Buffer::default();
    let mut next = 0usize;
    let mut raw = 0usize;
    let mut unbuffered_gaps = 0;
    let mut started = false;
    let mut played = 0;
    for tick in 0..400usize {
        let ms = tick * 10;
        while next < 200 {
            let arrival_ms = next * 20 + (next / 40) * 5;
            if arrival_ms > ms {
                break;
            }
            b.push(
                &[0.2; 960],
                next as u32 * 960,
                now + Duration::from_millis(arrival_ms as u64),
            );
            raw += 960;
            next += 1;
        }
        if raw < 480 {
            unbuffered_gaps += 1;
            raw = 0;
        } else {
            raw -= 480;
        }
        let (values, voices) = mixed(&mut b, now + Duration::from_millis(ms as u64), 480);
        let ready = voices.iter().all(|n| *n == 1);
        if ready {
            started = true;
            played += 1;
        }
        if started {
            assert!(ready, "playout gap at {ms} ms");
            assert!(values.iter().all(|v| (*v - 0.2).abs() < 0.000001));
        }
        assert!(b.len() <= CAPACITY);
    }
    assert!(unbuffered_gaps > 0 && played > 350);
    println!(
        "Controlled 4s arrival-jitter fixture: unbuffered gaps={unbuffered_gaps}, continuous buffered quanta={played}; startup reserve deliberately adds latency."
    );
}

#[test]
fn quiet_playout_sheds_old_reserve_between_arrival_bursts_without_underrun() {
    let start = Instant::now();
    let mut buffer = Buffer::default();
    let packet = [0.; 960];
    let mut next = 0u32;
    let mut last_position = None;
    let mut last_delay_ms = 0.;

    // The device resumes with 120 ms of arrivals waiting. Packets continue
    // every 20 ms with up to 12 ms of arrival jitter after that backlog.
    for ms in (120..=340).step_by(10) {
        loop {
            let jitter = if next <= 6 {
                0
            } else {
                [0, 4, 0, 9, 0, 12][next as usize % 6]
            };
            let arrival = next * 20 + jitter;
            if arrival > ms {
                break;
            }
            buffer.push(
                &packet,
                next * 960,
                start + Duration::from_millis(arrival.into()),
            );
            next += 1;
        }
        let mut output = [0.; 480];
        let mut contributors = [0; 480];
        let window = buffer
            .mix_timed(
                start + Duration::from_millis(ms.into()),
                &mut output,
                &mut contributors,
            )
            .expect("continuous playout through a quiet backlog");
        assert!(output.iter().all(|value| *value == 0.));
        assert!(contributors.iter().all(|count| *count == 1));
        if let Some(previous) = last_position {
            let advance = window.first.distance(previous).unwrap();
            assert!((479. ..=962.).contains(&advance));
        }
        last_position = Some(window.first);
        let source_ms =
            (f64::from(window.first.timestamp) + window.first.fraction) * 1000. / f64::from(RATE);
        last_delay_ms = f64::from(ms) - source_ms;
    }
    println!("Synthetic quiet backlog: {last_delay_ms:.1} ms remaining after 220 ms");
    assert!(
        (30. ..=65.).contains(&last_delay_ms),
        "{last_delay_ms} ms after recovery"
    );
}

#[test]
fn a_sound_inside_the_discard_window_keeps_the_original_audio_and_timestamp() {
    let now = Instant::now();
    let mut buffer = Buffer::default();
    let mut samples = [0.; 5760];
    samples[730] = 0.5;
    buffer.push(&samples, 0, now);

    let mut output = [0.; 480];
    let mut contributors = [0; 480];
    let first = buffer
        .mix_timed(now, &mut output, &mut contributors)
        .unwrap();
    output.fill(0.);
    contributors.fill(0);
    let second = buffer
        .mix_timed(now, &mut output, &mut contributors)
        .unwrap();
    let advance = second.first.distance(first.first).unwrap();
    assert!((479. ..=481.).contains(&advance));
    assert!(contributors.iter().all(|count| *count == 1));
    assert!(output.iter().any(|value| value.abs() > 0.4));
}

#[test]
fn fractional_playout_retains_sine_phase_and_bandwidth() {
    let now = Instant::now();
    for frequency in [100., 440., 6000., 18000., 20000.] {
        for ratio in [0.9993, 1., 1.0007] {
            let mut b = Buffer::default();
            let input: Vec<_> = (0..8000)
                .map(|n| {
                    (0.08
                        * (2. * std::f64::consts::PI * frequency * n as f64 / f64::from(RATE))
                            .sin()) as f32
                })
                .collect();
            b.push(&input, 0, now);
            b.position += 0.37;
            b.timing.ratio = ratio;
            let mut values = vec![0.; 960];
            let mut voices = vec![0; 960];
            let window = b.mix_timed(now, &mut values, &mut voices).unwrap();
            let origin = SampleTime {
                timestamp: 0,
                fraction: 0.,
                sender_time: None,
            };
            assert!((window.first.distance(origin).unwrap() - (RADIUS as f64 + 0.37)).abs() < 1e-9);
            assert!((window.last.distance(window.first).unwrap() - 959. * ratio).abs() < 1e-9);
            assert_eq!(window.received, now);
            assert!(voices.iter().all(|n| *n == 1));
            let error = (values
                .iter()
                .enumerate()
                .map(|(n, v)| {
                    let at = RADIUS as f64 + 0.37 + n as f64 * ratio;
                    let expected =
                        0.08 * (2. * std::f64::consts::PI * frequency * at / f64::from(RATE)).sin();
                    (f64::from(*v) - expected).powi(2)
                })
                .sum::<f64>()
                / 960.)
                .sqrt();
            assert!(
                error < 0.001,
                "{frequency} Hz, ratio {ratio}, RMS error {error}"
            );
        }
    }
}
#[test]
fn source_coordinates_survive_partial_discard_overflow_and_wrap() {
    let now = Instant::now();
    let mut b = Buffer::default();
    let base = u32::MAX - 30;
    for n in 0..12u32 {
        b.push(&[0.2; 960], base.wrapping_add(n * 960), now);
    }
    let dropped = 12 * 960 - CAPACITY;
    let origin = SampleTime {
        timestamp: base,
        fraction: 0.,
        sender_time: None,
    };
    for n in 0..3 {
        b.timing.ratio = 1.0007;
        let mut output = vec![0.; 960];
        let mut voices = vec![0; 960];
        let w = b.mix_timed(now, &mut output, &mut voices).unwrap();
        let expected = (dropped + RADIUS) as f64 + n as f64 * 960. * 1.0007;
        assert!((w.first.distance(origin).unwrap() - expected).abs() < 1e-8);
        assert!((w.last.distance(w.first).unwrap() - 959. * 1.0007).abs() < 1e-8);
        assert!(voices.iter().all(|n| *n == 1));
        assert!(output.iter().all(|v| (*v - 0.2).abs() < 1e-6));
    }
}
#[test]
fn missing_or_discontinuous_timing_never_suppresses_pcm_or_invents_silence_positions() {
    let now = Instant::now();
    let mut b = Buffer::default();
    let mut output = vec![0.; 960];
    let mut voices = vec![0; 960];
    b.push(&[0.25; 960], 0, now);
    assert!(b.mix_timed(now, &mut output, &mut voices).is_none());
    b.push(&[0.25; 4000], 1920, now); // deliberate gap in metadata
    assert!(b.mix_timed(now, &mut output, &mut voices).is_none());
    assert!(voices.iter().all(|n| *n == 1));
    assert!(output.iter().all(|v| (*v - 0.25).abs() < 1e-6));
    output.fill(0.);
    voices.fill(0);
    let w = b.mix_timed(now, &mut output, &mut voices).unwrap();
    assert!(w.first.sender_time.is_none() && w.last.sender_time.is_none());
    assert_eq!(w.first.timestamp, 1920 + RADIUS as u32);
    output.fill(0.);
    voices.fill(0);
    assert!(
        b.mix_timed(now + Duration::from_millis(201), &mut output, &mut voices)
            .is_none()
    );
    assert!(output.iter().all(|v| *v == 0.) && voices.iter().all(|n| *n == 0));
}
#[test]
fn slow_clock_feedback_bounds_opposite_700ppm_sources_in_ten_minute_models() {
    for ppm in [-700., 700.] {
        let mut t = Timing::default();
        let mut queue = MIN_RESERVE as f64 + 960.;
        let mut uncontrolled = queue;
        let mut minimum = queue;
        let mut maximum = queue;
        for _ in 0..30000 {
            let incoming = 960. * (1. + ppm / 1_000_000.);
            queue += incoming;
            uncontrolled += incoming - 960.;
            queue -= 960. * t.ratio;
            t.played(queue, 960);
            minimum = minimum.min(queue);
            maximum = maximum.max(queue);
            assert!((1. - MAX_RATIO_DELTA..=1. + MAX_RATIO_DELTA).contains(&t.ratio));
        }
        // Never more than one 20 ms packet below the reserve floor.
        assert!(
            minimum > (MIN_RESERVE - 960) as f64 && maximum < 6000.,
            "ppm {ppm}: {minimum}..{maximum}"
        );
        assert!((t.ratio - (1. + ppm / 1_000_000.)).abs() < 0.00001);
        assert!(!(0. ..CAPACITY as f64).contains(&uncontrolled));
        println!(
            "600s mean-arrival clock model {ppm:+} ppm: controlled queue {minimum:.2}..{maximum:.2} frames, final ratio {:.9}, uncontrolled queue {uncontrolled:.2}; no device or scheduler timing simulated.",
            t.ratio
        );
    }
}
#[test]
fn correction_is_capped_for_untrackable_clock_error() {
    let mut t = Timing::default();
    for _ in 0..5000 {
        t.played(1e9, 960);
    }
    assert!(t.ratio <= 1. + MAX_RATIO_DELTA && t.ratio > 1.00099);
    t.underrun();
    assert_eq!(t.ratio, 1.);
    assert_eq!(t.error, 0.);
}

#[test]
fn fresh_arrivals_cannot_retain_expired_pcm_or_its_filter_history() {
    let now = Instant::now();
    for initially_playing in [false, true] {
        let mut b = Buffer::default();
        b.push(
            &vec![0.1; if initially_playing { 5000 } else { 960 }],
            0,
            now,
        );
        if initially_playing {
            assert!(mixed(&mut b, now, 960).1.iter().all(|n| *n == 1));
        }
        b.push(&[0.2; 960], 960, now + Duration::from_millis(150));
        assert!(
            mixed(&mut b, now + Duration::from_millis(201), 960)
                .1
                .iter()
                .all(|n| *n == 0)
        );
        assert_eq!(b.len(), 960, "only the fresh packet may remain");
        b.push(&[0.2; 5000], 1920, now + Duration::from_millis(210));
        let (values, voices) = mixed(&mut b, now + Duration::from_millis(210), 960);
        assert!(voices.iter().all(|n| *n == 1));
        assert!(
            values.iter().all(|v| (*v - 0.2).abs() < 0.000001),
            "expired audio leaked through the filter"
        );
        assert_eq!(b.spans.iter().map(|s| s.frames).sum::<usize>(), b.len());
    }
    let mut b = Buffer::default();
    for n in 0..1000 {
        b.push(&[0.2; 120], n * 120, now);
        assert!(b.spans.len() <= SPANS && b.len() <= CAPACITY);
        assert_eq!(b.spans.iter().map(|s| s.frames).sum::<usize>(), b.len());
    }
}
