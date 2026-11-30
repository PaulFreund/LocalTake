use super::super::media_take::tests::plans;
use super::*;
fn settings() -> Settings {
    Settings {
        sample_rate: 48000,
        channels: 2,
    }
}
fn input(plan: &PreparedTake, settings: Settings) -> Input {
    let mailbox = Arc::new(Mailbox::new(plan, settings));
    mailbox.queue.lock().unwrap().admission = Admission::Prepared;
    Input { mailbox }
}
fn sample_clock(start: &StartedTake, settings: Settings) -> SampleClock {
    SampleClock::new(
        start,
        settings,
        1000,
        start.prepared().origin()
            + std::time::Duration::from_secs_f64(start.local_start_ms() / 1000.),
    )
    .unwrap()
}
#[test]
fn original_mute_preserves_admitted_prefix_clock_and_coalescing_without_hiding_invalid_samples() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (_, plan, start, stop) = plans();
    let format = settings();
    let input = input(&plan, format);
    let clone = input.clone();
    let gate = Arc::new(AtomicBool::new(false));
    let clock = sample_clock(&start, format);
    input.start(start).unwrap();
    // Audio provider Start follows the take owner's writer Start.
    input.bind_original_mute(gate.clone()).unwrap();
    assert_eq!(clone.bind_original_mute(gate.clone()), Err(Error::State));
    input.samples(&clock, 1000, vec![0.25; 8]).unwrap();
    gate.store(true, Ordering::Release);
    clone.samples(&clock, 1004, vec![0.75; 8]).unwrap();
    gate.store(false, Ordering::Release);
    input.samples(&clock, 1008, vec![-0.5; 8]).unwrap();
    input.stop(stop).unwrap();
    assert_eq!(input.mailbox.queue.lock().unwrap().muted_frames, 4);
    assert!(matches!(input.mailbox.next(), Ok(Message::Start(_))));
    let Ok(Message::Block(block)) = input.mailbox.next() else {
        panic!("coalesced audio");
    };
    assert_eq!(block.absolute, clock.first_sample());
    assert_eq!(
        block.values,
        [vec![0.25; 8], vec![0.; 8], vec![-0.5; 8]].concat()
    );
    assert!(matches!(input.mailbox.next(), Ok(Message::Stop(_))));

    let (_, plan, start, _) = plans();
    let samples = super::tests::input(&plan, format);
    samples
        .bind_original_mute(Arc::new(AtomicBool::new(true)))
        .unwrap();
    let clock = sample_clock(&start, format);
    samples.start(start).unwrap();
    assert_eq!(
        samples.samples(&clock, 1000, vec![f32::NAN, 1.]),
        Err(Error::Input)
    );
    assert_eq!(samples.mailbox.queue.lock().unwrap().muted_frames, 0);
}
#[test]
fn original_mute_cannot_bind_after_samples_or_suppress_a_clock_failure() {
    use std::sync::atomic::AtomicBool;
    let (_, plan, start, _) = plans();
    let samples = input(&plan, settings());
    let clock = sample_clock(&start, settings());
    samples.start(start).unwrap();
    samples.samples(&clock, 1000, vec![0.25; 2]).unwrap();
    assert_eq!(
        samples.bind_original_mute(Arc::new(AtomicBool::new(true))),
        Err(Error::State)
    );
    assert_eq!(
        samples.samples(&clock, 1002, vec![0.25; 2]),
        Err(Error::Clock)
    );
}
#[test]
fn sample_clock_uses_device_positions_and_rejects_unmeasured_or_foreign_time() {
    let (_, plan, start, _) = plans();
    let format = settings();
    let clock = sample_clock(&start, format);
    assert_eq!(clock.absolute(1000).unwrap(), clock.first_sample());
    assert_eq!(clock.absolute(1480).unwrap(), clock.first_sample() + 480);
    assert_eq!(clock.absolute(999), Err(Error::Clock));
    assert!(
        SampleClock::new(
            &start,
            format,
            0,
            plan.origin() - std::time::Duration::from_millis(1)
        )
        .is_err()
    );
    assert!(SampleClock::new(&start, format, MAX_SAMPLE + 1, plan.origin()).is_err());
    assert!(
        SampleClock::new(
            &start,
            format,
            0,
            plan.origin()
                + std::time::Duration::from_secs_f64(start.local_start_ms() / 1000. + 1.001)
        )
        .is_err()
    );
    assert_eq!(
        Settings {
            sample_rate: 7999,
            channels: 1
        }
        .validate(),
        Err(Error::Input)
    );
    assert_eq!(
        Settings {
            sample_rate: 48000,
            channels: 9
        }
        .validate(),
        Err(Error::Input)
    );
}
#[test]
fn full_queue_reserves_ordered_stop_and_rejects_post_stop_samples() {
    let (_, plan, start, stop) = plans();
    let format = Settings {
        sample_rate: 48000,
        channels: 1,
    };
    let input = input(&plan, format);
    let clock = sample_clock(&start, format);
    let (_, _, foreign, _) = plans();
    assert_eq!(input.start(foreign), Err(Error::State));
    input.start(start.clone()).unwrap();
    assert_eq!(input.start(start), Err(Error::State));
    for i in 0..MAX_BLOCKS {
        input
            .samples(
                &clock,
                1000 + (i * MAX_BLOCK_FRAMES) as u64,
                vec![0.; MAX_BLOCK_FRAMES],
            )
            .unwrap();
    }
    input.stop(stop.clone()).unwrap();
    assert_eq!(input.stop(stop), Err(Error::State));
    assert_eq!(
        input.samples(
            &clock,
            1000 + (MAX_BLOCKS * MAX_BLOCK_FRAMES) as u64,
            vec![0.]
        ),
        Err(Error::State)
    );
    assert_eq!(
        input.mailbox.queue.lock().unwrap().messages.len(),
        MAX_BLOCKS + 2
    );
    input.mailbox.close();
    assert!(matches!(input.mailbox.next(), Ok(Message::Start(_))));
    for _ in 0..MAX_BLOCKS {
        assert!(matches!(input.mailbox.next(), Ok(Message::Block(_))));
    }
    assert!(matches!(input.mailbox.next(), Ok(Message::Stop(_))));
    assert!(matches!(input.mailbox.next(), Err(None)));
}
#[test]
fn byte_budget_and_invalid_samples_end_after_the_accepted_prefix() {
    let (_, plan, start, _) = plans();
    let format = Settings {
        sample_rate: 192000,
        channels: 8,
    };
    let input = input(&plan, format);
    let clock = sample_clock(&start, format);
    input.start(start).unwrap();
    let values = vec![0.; MAX_BLOCK_FRAMES * 8];
    let count = MAX_BYTES / (values.len() * 4);
    for i in 0..count {
        input
            .samples(&clock, 1000 + (i * MAX_BLOCK_FRAMES) as u64, values.clone())
            .unwrap();
    }
    assert_eq!(
        input.samples(&clock, 1000 + (count * MAX_BLOCK_FRAMES) as u64, values),
        Err(Error::Capacity)
    );
    assert_eq!(input.mailbox.queue.lock().unwrap().bytes, MAX_BYTES);
    let (_, plan, start, _) = plans();
    for values in [
        vec![],
        vec![0.],
        vec![f32::NAN, 0.],
        vec![f32::INFINITY, 0.],
        vec![0.; (MAX_BLOCK_FRAMES + 1) * 2],
    ] {
        let i = super::tests::input(&plan, settings());
        i.start(start.clone()).unwrap();
        let clock = sample_clock(&start, settings());
        assert_eq!(i.samples(&clock, 1000, values), Err(Error::Input));
        assert!(matches!(i.mailbox.next(), Ok(Message::Start(_))));
        assert!(matches!(i.mailbox.next(), Err(Some(Error::Input))));
    }
}
#[test]
fn gaps_duplicates_clock_replacement_and_rate_changes_are_not_silently_filled() {
    let (_, plan, start, _) = plans();
    for mode in 0..4 {
        let i = input(&plan, settings());
        i.start(start.clone()).unwrap();
        let clock = sample_clock(&start, settings());
        i.samples(&clock, 1000, vec![0., 0.]).unwrap();
        let mut other = clock.clone();
        let position = match mode {
            0 => 1000,
            1 => 1002,
            2 => {
                other.id = Uuid::new_v4();
                1001
            }
            _ => {
                other.rate = 44100;
                1001
            }
        };
        assert_eq!(i.samples(&other, position, vec![0., 0.]), Err(Error::Clock));
        assert_eq!(i.samples(&clock, 1001, vec![0., 0.]), Err(Error::State));
        assert!(matches!(i.mailbox.next(), Ok(Message::Start(_))));
        assert!(matches!(i.mailbox.next(), Ok(Message::Block(_))));
        assert!(matches!(i.mailbox.next(), Err(Some(Error::Clock))));
    }
}
#[tokio::test(flavor = "current_thread")]
async fn pull_wait_has_no_polling_and_stop_wakes_without_capacity() {
    let (_, plan, start, stop) = plans();
    let format = Settings {
        sample_rate: 48000,
        channels: 1,
    };
    let i = input(&plan, format);
    let clock = sample_clock(&start, format);
    i.start(start).unwrap();
    for n in 0..MAX_BLOCKS {
        i.samples(
            &clock,
            1000 + (n * MAX_BLOCK_FRAMES) as u64,
            vec![0.; MAX_BLOCK_FRAMES],
        )
        .unwrap();
    }
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(5), i.wait_capacity())
            .await
            .is_err()
    );
    i.stop(stop).unwrap();
    assert_eq!(i.wait_capacity().await, Err(Error::State));
}
#[test]
fn small_native_packets_share_the_bounded_backlog_without_losing_sample_or_control_order() {
    let (_, plan, start, stop) = plans();
    let input = input(&plan, settings());
    let clock = sample_clock(&start, settings());
    input.start(start).unwrap();
    let mut expected = Vec::new();
    // 2.4 s of 10-ms stereo packets must use more than the former 16
    // descriptors while remaining inside the unchanged one-MiB byte budget.
    for packet in 0..240u64 {
        let values = (packet * 480..(packet + 1) * 480)
            .flat_map(|n| {
                let v = (n % 257) as f32 / 256. - 0.5;
                [v, -v * 0.5]
            })
            .collect::<Vec<_>>();
        expected.extend_from_slice(&values);
        input.samples(&clock, 1000 + packet * 480, values).unwrap();
    }
    {
        let q = input.mailbox.queue.lock().unwrap();
        assert!(q.blocks <= MAX_BLOCKS);
        assert!(q.blocks > 16);
        assert_eq!(q.bytes, 240 * 480 * 2 * 4);
        assert!(q.bytes <= MAX_BYTES);
    }
    input.stop(stop).unwrap();
    input.mailbox.close();
    assert!(matches!(input.mailbox.next(), Ok(Message::Start(_))));
    let mut actual = Vec::new();
    let mut absolute = clock.first_sample();
    loop {
        match input.mailbox.next() {
            Ok(Message::Block(block)) => {
                assert_eq!(block.absolute, absolute);
                assert!(block.values.len() / 2 <= MAX_BLOCK_FRAMES);
                absolute += (block.values.len() / 2) as u64;
                actual.extend(block.values);
            }
            Ok(Message::Stop(_)) => break,
            _ => panic!("missing ordered audio prefix/stop"),
        }
    }
    assert_eq!(actual, expected);
    assert!(matches!(input.mailbox.next(), Err(None)));
}
#[cfg(debug_assertions)]
#[test]
fn held_seal_exposes_pressure_without_waiting_or_discarding_the_admitted_prefix() {
    use std::{sync::mpsc, time::Duration};
    let (_, plan, start, _) = plans();
    let input = input(&plan, settings());
    let clock = sample_clock(&start, settings());
    input.start(start).unwrap();
    assert!(matches!(input.mailbox.next(), Ok(Message::Start(_))));
    let (ready_tx, ready_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let mailbox = input.mailbox.clone();
    let held = std::thread::spawn(move || {
        mailbox.measure(WritePhase::Seal, || {
            ready_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        });
    });
    ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(MAX_BYTES, 1024 * 1024);
    assert_eq!(MAX_BLOCKS, 64);
    let frames = MAX_BYTES / (settings().channels as usize * 4);
    for position in (0..frames).step_by(MAX_BLOCK_FRAMES) {
        input
            .samples(
                &clock,
                1000 + position as u64,
                vec![0.125; MAX_BLOCK_FRAMES * 2],
            )
            .unwrap();
    }
    assert_eq!(
        input.samples(&clock, 1000 + frames as u64, vec![0.25; 2]),
        Err(Error::Capacity)
    );
    let q = input.mailbox.queue.lock().unwrap();
    let full = q.diagnostics.snapshot(q.blocks, q.bytes, Instant::now());
    drop(q);
    assert_eq!((full.admitted, full.dequeued), (frames as u64, 0));
    assert_eq!((full.bytes, full.peak_bytes), (MAX_BYTES, MAX_BYTES));
    assert_eq!((full.blocks, full.peak_blocks), (32, 32));
    assert_eq!(full.active, "seal");
    assert_eq!(full.costs[2].calls, 0);
    assert_eq!(
        input.samples(&clock, 1000 + frames as u64, vec![0.25; 2]),
        Err(Error::State)
    );
    release_tx.send(()).unwrap();
    held.join().unwrap();
    let mut drained = 0;
    while let Ok(Message::Block(block)) = input.mailbox.next() {
        assert_eq!(block.absolute, clock.first_sample() + drained);
        assert!(block.values.iter().all(|v| *v == 0.125));
        drained += (block.values.len() / 2) as u64;
    }
    assert_eq!(drained, frames as u64);
    assert!(matches!(input.mailbox.next(), Err(Some(Error::Capacity))));
    let q = input.mailbox.queue.lock().unwrap();
    let drained = q.diagnostics.snapshot(q.blocks, q.bytes, Instant::now());
    assert_eq!(
        (drained.admitted, drained.dequeued),
        (frames as u64, frames as u64)
    );
    assert_eq!((drained.bytes, drained.blocks), (0, 0));
    assert_eq!(drained.active, "idle");
    assert_eq!(drained.costs[2].calls, 1);
}
pub(crate) fn held(
    plan: &PreparedTake,
    format: Settings,
    source: SourceStatus,
    owner: Arc<Archive>,
    gate: Arc<(Mutex<bool>, Condvar)>,
) -> Worker {
    let mailbox = Arc::new(Mailbox::new(plan, format));
    mailbox.queue.lock().unwrap().admission = Admission::Prepared;
    let thread = std::thread::spawn(move || {
        let mut released = gate.0.lock().unwrap();
        while !*released {
            released = gate.1.wait(released).unwrap();
        }
        drop(owner);
        Outcome {
            status: Status {
                state: State::Failed,
                ..Default::default()
            },
            source,
        }
    });
    Worker {
        mailbox,
        thread: Some(thread),
        joining: None,
        joined: Arc::new((Mutex::new(None), Condvar::new())),
    }
}
