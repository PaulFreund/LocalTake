use super::*;
use std::time::Duration;
#[test]
fn idle_audio_revision_bound_observer_cannot_publish_old_endpoint_buffers_after_fast_resume() {
    let audio = Audio::default();
    audio.set_enabled(true);
    let settings = Settings {
        sample_rate: 48000,
        channels: 1,
    };
    let (mailbox, mut inbox) = Mailbox::new(audio.clone(), settings);
    let input = Input { mailbox };
    let old = audio.capture_revision().unwrap();
    let bound = input.clone().at_revision(old);
    bound.samples(settings, 0, &[0.25; 960]);
    assert_eq!(inbox.try_recv().unwrap().unwrap().revision, old);
    audio.set_enabled(false);
    audio.set_enabled(true);
    bound.samples(settings, 960, &[0.25; 960]);
    assert!(inbox.try_recv().is_err());
    let current = audio.capture_revision().unwrap();
    input
        .at_revision(current)
        .samples(settings, 1920, &[0.25; 960]);
    assert_eq!(inbox.try_recv().unwrap().unwrap().revision, current);
    bound.close();
}
fn signal(rate: u32, count: usize, hz: f64) -> Vec<f32> {
    (0..count)
        .map(|n| (2. * std::f64::consts::PI * hz * n as f64 / f64::from(rate)).sin() as f32 * 0.3)
        .collect()
}

#[test]
fn unused_prepared_filter_and_codec_preserve_exact_samples_positions_and_packets() {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        for first in [0, u64::from(rate) * 3600 + 137] {
            let audio = Audio::default();
            audio.set_enabled(true);
            let revision = audio.capture_revision().unwrap();
            let settings = Settings {
                sample_rate: rate,
                channels: 1,
            };
            let (mailbox, _inbox) = Mailbox::new(audio, settings);
            let preparation::Resources {
                mut filter,
                mut encoder,
                revision: prepared_revision,
            } = preparation::prepare(&mailbox, revision).unwrap().unwrap();
            assert_eq!(prepared_revision, revision);
            assert!(filter.values.is_empty() && filter.len == 0);
            filter.reset_at(first);
            let mut reference = Resampler::new(rate, first);
            let mut reference_encoder = opus_encoder::Encoder::new().unwrap();
            let input = signal(rate, rate as usize / 5, 660.);
            let (mut got, mut expected) = (Vec::new(), Vec::new());
            for block in input.chunks(1024) {
                filter.push(block, |at, samples| {
                    got.push((
                        at,
                        samples.map(f32::to_bits),
                        encoder.packet(&samples).unwrap(),
                    ));
                });
                reference.push(block, |at, samples| {
                    expected.push((
                        at,
                        samples.map(f32::to_bits),
                        reference_encoder.packet(&samples).unwrap(),
                    ));
                });
            }
            assert!(!got.is_empty());
            assert_eq!(got, expected, "rate={rate} first={first}");
            // Rebase after pending partial samples as well. They cannot enter
            // the next independently positioned filter window.
            let next = first + u64::from(rate) * 2 + 19;
            filter.reset_at(next);
            let mut reference = Resampler::new(rate, next);
            let (mut got, mut expected) = (Vec::new(), Vec::new());
            for block in input.chunks(1024) {
                filter.push(block, |at, samples| {
                    got.push((at, samples.map(f32::to_bits)))
                });
                reference.push(block, |at, samples| {
                    expected.push((at, samples.map(f32::to_bits)));
                });
            }
            assert_eq!(got, expected, "rebase rate={rate} first={next}");
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn pending_preparation_holds_actual_join_and_stale_failure_cannot_fail_new_consent() {
    use std::sync::atomic::AtomicUsize;
    for failure in [false, true] {
        let audio = Audio::default();
        audio.set_enabled(true);
        let revision = audio.capture_revision().unwrap();
        let settings = Settings {
            sample_rate: 48000,
            channels: 1,
        };
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let constructed = Arc::new(AtomicUsize::new(0));
        let (entered, entry) = oneshot::channel();
        let (g, c) = (gate.clone(), constructed.clone());
        let (mut worker, _observer, readiness) = Worker::spawn_prepared_with(
            audio.clone(),
            settings,
            revision,
            move |mailbox, revision| {
                let _ = entered.send(());
                let mut release = g.0.lock().unwrap();
                while !*release {
                    release = g.1.wait(release).unwrap();
                }
                drop(release);
                if failure {
                    Err(opusic_c::ErrorCode::BadArg)
                } else {
                    let resources = preparation::prepare(mailbox, revision)?;
                    if resources.is_some() {
                        c.fetch_add(1, Ordering::AcqRel);
                    }
                    Ok(resources)
                }
            },
        )
        .unwrap();
        let entry = tokio::time::timeout(Duration::from_secs(3), entry).await;
        audio.set_enabled(false);
        if failure {
            audio.set_enabled(true);
        }
        worker.request_close();
        let closing = tokio::time::timeout(Duration::from_millis(15), worker.close())
            .await
            .is_err();
        // Always release before an assertion so failed checks cannot strand a
        // Drop behind the deliberately held constructor.
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        worker.close().await;
        assert!(entry.is_ok() && closing);
        assert!(readiness.await.unwrap().is_err());
        assert_eq!(constructed.load(Ordering::Acquire), 0);
        assert!(audio.state().error.is_empty());
        assert_eq!(audio.diagnostics().opus_offered.events, 0);
    }
}

// Explicit finite cost fixture, not a wall-time pass/fail threshold. The exact
// same PCM and production filter/Opus configuration run with and without timers.
// No microphone, worker queue, file, RTC or playout work participates.
fn indexed_sum(values: &VecDeque<f32>, from: usize, weights: &[f32]) -> f32 {
    weights
        .iter()
        .enumerate()
        .map(|(n, weight)| values[from + n] * weight)
        .sum()
}

#[test]
fn contiguous_ring_iteration_preserves_filter_sum_bits_across_wrapped_windows() {
    for value in [0_f32, -0_f32, f32::from_bits(1), -f32::from_bits(1)] {
        for weight in [0_f32, -0_f32, 1_f32, -1_f32] {
            let values: VecDeque<_> = vec![value; 17].into();
            let weights = vec![weight; 5];
            for from in 0..=12 {
                assert_eq!(
                    weighted_sum(&values, from, &weights).to_bits(),
                    indexed_sum(&values, from, &weights).to_bits()
                );
            }
        }
    }
    for taps in [1, 25, 49, 97, 193] {
        let weights: Vec<_> = (0..taps)
            .map(|n| ((n * 13 % 29) as f32 - 14.) / 17.)
            .collect();
        let mut values: VecDeque<_> = (0..taps + 37)
            .map(|n| ((n * 31 % 97) as f32 - 48.) / 63.)
            .collect();
        for _ in 0..values.len() {
            for from in 0..=values.len() - taps {
                assert_eq!(
                    weighted_sum(&values, from, &weights).to_bits(),
                    indexed_sum(&values, from, &weights).to_bits()
                );
            }
            let first = values.pop_front().unwrap();
            values.push_back(first);
        }
    }
}

struct CostFixture {
    costs: cost::Costs,
    packets: Vec<(u64, Vec<u8>)>,
    sample_bits: Vec<(u64, [u32; SAMPLES])>,
}
fn cost_fixture(
    rate: u32,
    input: &[f32],
    timed: bool,
    indexed: bool,
    keep_samples: bool,
) -> CostFixture {
    let mut costs = cost::Costs::default();
    let start = timed.then(Instant::now);
    let mut filter = Resampler::new(rate, u64::from(rate) * 3600 + 137);
    if let Some(start) = start {
        costs.filter_prepare.add(start.elapsed());
    }
    let start = timed.then(Instant::now);
    let mut encoder = opus_encoder::Encoder::new().unwrap();
    if let Some(start) = start {
        costs.opus_prepare.add(start.elapsed());
    }
    let mut packets = Vec::new();
    let mut sample_bits = Vec::new();
    for block in input.chunks(1024) {
        let start = timed.then(Instant::now);
        let emit = |at, samples: [f32; SAMPLES]| {
            if keep_samples {
                sample_bits.push((at, samples.map(f32::to_bits)));
            }
            let opus_start = timed.then(Instant::now);
            let packet = encoder.packet(&samples).unwrap();
            if let Some(start) = opus_start {
                costs.opus.add(start.elapsed());
            }
            packets.push((at, packet));
        };
        if indexed {
            filter.push_with_sum(block, emit, indexed_sum);
        } else {
            filter.push(block, emit);
        }
        if let Some(start) = start {
            costs.filter_inclusive.add(start.elapsed());
        }
    }
    assert_eq!(packets.len(), 99);
    for pair in packets.windows(2) {
        assert_eq!(pair[1].0 - pair[0].0, SAMPLES as u64);
    }
    assert!(filter.values.len() <= filter.radius * 2 + 25);
    CostFixture {
        costs,
        packets,
        sample_bits,
    }
}

#[test]
#[ignore = "explicit finite timing fixture; no performance threshold or device claim"]
fn finite_filter_and_opus_cost_probe_preserves_exact_encoded_output() {
    for rate in [48000, 44100, 96000] {
        let input = signal(rate, rate as usize * 2, 660.);
        let reference = cost_fixture(rate, &input, false, true, true);
        let candidate = cost_fixture(rate, &input, false, false, true);
        assert_eq!(candidate.sample_bits, reference.sample_bits);
        assert_eq!(candidate.packets, reference.packets);
        for iteration in 0..6 {
            let order = if iteration % 2 == 0 {
                [true, false]
            } else {
                [false, true]
            };
            for indexed in order {
                let measured = cost_fixture(rate, &input, true, indexed, false);
                let costs = &measured.costs;
                let packets = &measured.packets;
                assert_eq!(
                    packets, &reference.packets,
                    "filter/timers changed output at {rate}/{iteration}"
                );
                let phase =
                    |c: cost::Cost| serde_json::json!({"calls":c.calls,"ns":c.ns,"maxNs":c.max_ns});
                println!(
                    "LIVE_COST_PROBE {}",
                    serde_json::json!({
                        "rate":rate,"inputFrames":input.len(),"blockFrames":1024,"iteration":iteration,"indexed":indexed,
                        "packets":packets.len(),"encodedBytes":packets.iter().map(|p|p.1.len()).sum::<usize>(),
                        "filterPrepare":phase(costs.filter_prepare),"opusPrepare":phase(costs.opus_prepare),
                    "filterInclusive":phase(costs.filter_inclusive),"opus":phase(costs.opus),"publish":phase(costs.publish),
                        "timedAndUntimedPacketsIdentical":true,"baselineAndCandidateSampleBitsIdentical":true,"syntheticOnly":true,"rawMediaSaved":false,
                        "queueOrRtcIncluded":false,"unpaced":true,"noPerformanceThreshold":true
                    })
                );
            }
        }
    }
}
fn convert(rate: u32, first: u64, values: &[f32], chunk: usize) -> Vec<(u64, [f32; SAMPLES])> {
    let mut filter = Resampler::new(rate, first);
    let mut packets = vec![];
    for block in values.chunks(chunk) {
        filter.push(block, |at, bytes| packets.push((at, bytes)));
    }
    assert!(filter.values.len() <= filter.radius * 2 + 25);
    assert!(filter.coefficients.iter().map(Vec::len).sum::<usize>() <= 65 * 193);
    packets
}
#[test]
fn live_filter_keeps_content_above_the_previous_speech_profile() {
    let packets = convert(48000, 0, &signal(48000, 12000, 6000.), 137);
    let energy = packets
        .iter()
        .flat_map(|p| p.1)
        .map(|v| f64::from(v).powi(2))
        .sum::<f64>()
        / (packets.len() * SAMPLES) as f64;
    assert!((0.04..0.05).contains(&energy), "{energy}");
}
#[test]
fn panicking_old_processing_cannot_fail_a_new_capture_revision() {
    let audio = Audio::default();
    audio.set_enabled(true);
    let old = audio.capture_revision().unwrap();
    audio.set_enabled(false);
    audio.set_enabled(true);
    let revision = audio.capture_revision().unwrap();
    let mut source = audio.source_at_revision(revision).unwrap();
    source.packet(0, vec![0xf8]);
    for rev in [old, revision] {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _processing = Processing(&audio, rev);
            panic!("synthetic held live encode panic");
        }));
        if rev == old {
            assert!(audio.state().active && audio.state().error.is_empty());
        }
    }
    assert!(!audio.state().active);
    assert!(audio.state().error.contains("Audiothread"));
}
#[test]
fn filter_preserves_sample_time_across_rates_blocks_and_long_room_positions() {
    for rate in [8000, 16000, 44100, 48000, 96000, 192000] {
        let input = signal(rate, rate as usize / 4, 660.);
        let first = u64::from(rate) * 60 * 60 * 48 + 137;
        let a = convert(rate, first, &input, 4096);
        assert_eq!(a, convert(rate, first, &input, 137));
        let expected = ((u128::from(first)
            + (u64::from(rate) * 24).div_ceil(u64::from(RATE)).max(12) as u128)
            * u128::from(RATE))
        .div_ceil(u128::from(rate)) as u64;
        assert_eq!(a[0].0, expected);
        assert_eq!(a.len(), 12);
        for pair in a.windows(2) {
            assert_eq!(pair[1].0 - pair[0].0, SAMPLES as u64);
        }
        let energy = a
            .iter()
            .flat_map(|p| p.1)
            .map(|v| f64::from(v).powi(2))
            .sum::<f64>()
            / (a.len() * SAMPLES) as f64;
        assert!((0.035..0.055).contains(&energy), "{rate}: {energy}");
    }
}
#[test]
fn anti_alias_filter_rejects_out_of_band_content_without_padding() {
    for rate in [96000, 192000] {
        let packets = convert(rate, 0, &signal(rate, rate as usize / 4, 30000.), 4096);
        let rms = (packets
            .iter()
            .flat_map(|p| p.1)
            .map(|v| f64::from(v).powi(2))
            .sum::<f64>()
            / (packets.len() * SAMPLES) as f64)
            .sqrt();
        assert!(rms < 0.002, "{rate}: {rms}");
    }
}
#[test]
fn queue_is_bounded_nonblocking_downmix_is_separate_and_pause_discards_stale_input() {
    let audio = Audio::default();
    audio.set_enabled(true);
    let (mailbox, mut inbox) = Mailbox::new(
        audio.clone(),
        Settings {
            sample_rate: 48000,
            channels: 2,
        },
    );
    let input = Input {
        mailbox: mailbox.clone(),
    };
    let values: Vec<_> = (0..4096).flat_map(|_| [0.5, -0.25]).collect();
    let original = values.clone();
    input.samples(mailbox.settings, 0, &values);
    let block = mailbox.next(&mut inbox).unwrap();
    assert!(block.values.iter().all(|v| *v == 0.125));
    for n in 1..=20 {
        input.samples(mailbox.settings, n * 4096, &values);
    }
    assert_eq!(values, original);
    assert_eq!(inbox.len(), BLOCKS);
    assert_eq!(audio.diagnostics().capture_overflow.units, 12);
    let consumer_mailbox = mailbox.clone();
    let (done, result) = std::sync::mpsc::channel();
    let consumer = std::thread::spawn(move || {
        let block = consumer_mailbox.next(&mut inbox);
        done.send(block).unwrap();
    });
    let until = Instant::now() + Duration::from_secs(2);
    while audio.diagnostics().capture_stale.units < BLOCKS as u64 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    let drained = audio.diagnostics().capture_stale.units;
    input.samples(mailbox.settings, 21 * 4096, &values);
    let received = result.recv_timeout(Duration::from_secs(2));
    mailbox.close();
    consumer.join().unwrap();
    assert_eq!(
        drained, BLOCKS as u64,
        "overflow invalidates every queued old block"
    );
    assert_eq!(received.unwrap().unwrap().position, 21 * 4096);
    input.samples(mailbox.settings, 22 * 4096, &values);
    assert!(mailbox.sender.is_closed());
}

#[test]
fn pause_and_queue_age_discard_old_blocks_before_the_encoder() {
    let audio = Audio::default();
    audio.set_enabled(true);
    let (mailbox, mut inbox) = Mailbox::new(
        audio.clone(),
        Settings {
            sample_rate: 48000,
            channels: 1,
        },
    );
    let input = Input {
        mailbox: mailbox.clone(),
    };
    input.samples(mailbox.settings, 0, &[0.25; 480]);
    audio.set_enabled(false);
    input.samples(mailbox.settings, 480, &[0.25; 480]);
    audio.set_enabled(true);
    input.samples(mailbox.settings, 960, &[0.5; 480]);
    assert_eq!(mailbox.next(&mut inbox).unwrap().position, 960);
    assert_eq!(audio.diagnostics().capture_stale.units, 1);
    input.samples(mailbox.settings, 1440, &[0.25; 480]);
    let mut old = inbox.try_recv().unwrap().unwrap();
    old.received = Instant::now() - Duration::from_millis(201);
    mailbox.sender.try_send(Some(old)).ok().unwrap();
    input.samples(mailbox.settings, 1920, &[0.5; 480]);
    let block = mailbox.next(&mut inbox).unwrap();
    assert_eq!(block.position, 1920);
    assert!(block.values.iter().all(|v| *v == 0.5));
    assert_eq!(audio.diagnostics().capture_expired.units, 1);
    input.close();
    assert!(mailbox.next(&mut inbox).is_none());
}

#[test]
fn capture_neither_waits_for_the_control_mutex_nor_drops_its_block() {
    let audio = Audio::default();
    audio.set_enabled(true);
    let (mailbox, mut inbox) = Mailbox::new(
        audio.clone(),
        Settings {
            sample_rate: 48000,
            channels: 1,
        },
    );
    let held_control = mailbox.stop.lock().unwrap();
    let input = Input {
        mailbox: mailbox.clone(),
    };
    let (done, result) = std::sync::mpsc::channel();
    let producer = std::thread::spawn(move || {
        input.samples(
            Settings {
                sample_rate: 48000,
                channels: 1,
            },
            1234,
            &[0.375; 480],
        );
        done.send(()).unwrap();
    });
    let returned_while_held = result.recv_timeout(Duration::from_secs(2));
    drop(held_control);
    producer.join().unwrap();
    assert!(returned_while_held.is_ok());
    let block = mailbox.next(&mut inbox).unwrap();
    assert_eq!(block.position, 1234);
    assert!(block.values.iter().all(|v| *v == 0.375));
    assert_eq!(audio.diagnostics().capture_queued.units, 480);
    assert_eq!(audio.diagnostics().capture_overflow.units, 0);
    mailbox.close();
}

#[test]
fn close_wakes_an_empty_inbox_without_a_timer_or_another_capture_callback() {
    let audio = Audio::default();
    let (mailbox, mut inbox) = Mailbox::new(
        audio,
        Settings {
            sample_rate: 48000,
            channels: 1,
        },
    );
    let owner = mailbox.clone();
    let (done, result) = std::sync::mpsc::channel();
    let consumer = std::thread::spawn(move || {
        let stopped = owner.next(&mut inbox).is_none();
        done.send(stopped).unwrap();
    });
    mailbox.close();
    let stopped = result.recv_timeout(Duration::from_secs(2));
    consumer.join().unwrap();
    assert_eq!(stopped.unwrap(), true);
}

#[tokio::test]
async fn actual_worker_preserves_a_contiguous_feed_across_consumer_wakeups() {
    let audio = Audio::default();
    audio.set_enabled(true);
    let settings = Settings {
        sample_rate: 48000,
        channels: 1,
    };
    let (mut worker, input) = Worker::spawn(audio.clone(), settings).unwrap();
    let mut completed = true;
    for n in 0..100 {
        input.samples(settings, n * 480, &[0.375; 480]);
        let until = Instant::now() + Duration::from_secs(2);
        while audio.diagnostics().capture_consumed.events < n + 1 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        if audio.diagnostics().capture_consumed.events < n + 1 {
            completed = false;
            break;
        }
    }
    let until = Instant::now() + Duration::from_secs(2);
    while audio.diagnostics().opus_published.units < 49 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    worker.close().await;
    let d = audio.diagnostics();
    assert!(completed);
    assert_eq!(d.capture_queued.units, 48000);
    assert_eq!(d.capture_consumed.units, 48000);
    assert_eq!(
        d.capture_gaps.units + d.capture_overflow.units + d.capture_expired.units,
        0
    );
    assert_eq!(d.opus_offered.units, 49);
    assert_eq!(d.opus_published.units, 49);
    assert_eq!(
        d.opus_gaps.units + d.opus_invalid.units + d.opus_busy.units,
        0
    );
    assert!(!audio.state().active);
}
pub(crate) fn held_worker(audio: Audio) -> (Worker, Arc<(Mutex<bool>, Condvar)>) {
    let (mailbox, inbox) = Mailbox::new(
        audio,
        Settings {
            sample_rate: 48000,
            channels: 1,
        },
    );
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let hold = gate.clone();
    let thread = std::thread::spawn(move || {
        let _inbox = inbox;
        let mut open = hold.0.lock().unwrap();
        while !*open {
            open = hold.1.wait(open).unwrap();
        }
    });
    (
        Worker {
            mailbox,
            thread: Some(thread),
            joining: None,
            joined: Arc::new((Mutex::new(false), Condvar::new())),
        },
        gate,
    )
}
#[tokio::test]
async fn cancelled_close_still_owns_actual_thread_until_drop_join() {
    let audio = Audio::default();
    audio.set_enabled(true);
    let (mut worker, gate) = held_worker(audio);
    assert!(
        tokio::time::timeout(Duration::from_millis(30), worker.close())
            .await
            .is_err()
    );
    let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done = dropped.clone();
    let owner = std::thread::spawn(move || {
        drop(worker);
        done.store(true, std::sync::atomic::Ordering::Release);
    });
    std::thread::sleep(Duration::from_millis(30));
    let early = dropped.load(std::sync::atomic::Ordering::Acquire);
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    owner.join().unwrap();
    assert!(!early);
    assert!(dropped.load(std::sync::atomic::Ordering::Acquire));
}
