use super::*;
use input::{Consumer, Producer, SLOTS, Timebase, pool};
use std::{
    ptr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub(super) fn settings() -> Settings {
    Settings {
        sample_rate: 48000,
        channels: 1,
    }
}
pub(super) fn pair() -> (Producer, Consumer) {
    pool(stream(settings()), Timebase::new(1, 1).unwrap()).unwrap()
}
fn stream(settings: Settings) -> ffi::StreamFormat {
    ffi::StreamFormat {
        sample_rate: f64::from(settings.sample_rate),
        format: u32::from_be_bytes(*b"lpcm"),
        flags: 9,
        bytes_per_packet: u32::from(settings.channels) * 4,
        frames_per_packet: 1,
        bytes_per_frame: u32::from(settings.channels) * 4,
        channels: u32::from(settings.channels),
        bits: 32,
        reserved: 0,
    }
}

#[test]
fn only_a_verified_float_interleaved_stream_description_can_create_the_pool() {
    for mode in 0..11 {
        let mut s = stream(settings());
        match mode {
            0 => s.format = 0,
            1 => s.flags = 8,
            2 => s.flags = 11,
            3 => s.flags = 41,
            4 => s.bits = 64,
            5 => s.frames_per_packet = 2,
            6 => s.bytes_per_frame = 8,
            7 => s.bytes_per_packet = 8,
            8 => s.sample_rate = 48000.5,
            9 => s.sample_rate = f64::NAN,
            10 => s.reserved = 1,
            _ => unreachable!(),
        }
        assert!(pool(s, Timebase::new(1, 1).unwrap()).is_err());
    }
}
pub(super) fn stamp(position: f64, host: u64) -> ffi::Timestamp {
    ffi::Timestamp {
        sample_time: position,
        host_time: host,
        flags: 3,
        ..Default::default()
    }
}
pub(super) fn buffer(bytes: &mut [u8]) -> ffi::QueueBuffer {
    ffi::QueueBuffer {
        capacity: bytes.len() as u32,
        data: bytes.as_mut_ptr().cast(),
        byte_size: bytes.len() as u32,
        user_data: ptr::null_mut(),
        description_capacity: 0,
        descriptions: ptr::null(),
        description_count: 0,
    }
}
fn emit(producer: &Producer, values: &[f32], position: f64, host: u64) -> Result<bool> {
    let mut bytes: Vec<_> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    unsafe { producer.receive(&buffer(&mut bytes), &stamp(position, host), 0, ptr::null()) }
}

#[test]
fn layout_and_timebase_budgets_reject_invalid_and_overflowing_values() {
    for s in [
        Settings {
            sample_rate: 7999,
            channels: 1,
        },
        Settings {
            sample_rate: 192001,
            channels: 1,
        },
        Settings {
            sample_rate: 48000,
            channels: 0,
        },
        Settings {
            sample_rate: 48000,
            channels: 9,
        },
    ] {
        assert!(input::Layout::new(s).is_err());
    }
    let max = input::Layout::new(Settings {
        sample_rate: 192000,
        channels: 8,
    })
    .unwrap();
    assert_eq!(max.frames, 3840);
    assert_eq!(max.bytes * SLOTS, 983040);
    assert!(Timebase::new(0, 1).is_err());
    assert!(Timebase::new(1, 0).is_err());
    let t = Timebase::new(125, 3).unwrap();
    assert_eq!(t.hns(2400), Ok(1000));
    assert!(t.hns(0).is_err());
    assert!(Timebase::new(u32::MAX, 1).unwrap().hns(u64::MAX).is_err());
}

#[test]
fn copied_pcm_survives_sdk_buffer_reuse_and_leases_recycle() {
    let (p, mut c) = pair();
    for frame in 0..64 {
        let mut bytes = 0.25f32.to_le_bytes();
        assert!(
            unsafe {
                p.receive(
                    &buffer(&mut bytes),
                    &stamp(frame as f64, 1_000_000_000 + frame * 20833),
                    1,
                    ptr::null(),
                )
            }
            .unwrap()
        );
        bytes.fill(0); // SDK-owned storage is already reusable.
        let lease = c.next().unwrap().unwrap();
        let packet = lease.packet();
        assert_eq!(packet.position, frame);
        assert_eq!(packet.frames, 1);
        assert_eq!(packet.bytes.unwrap(), &0.25f32.to_le_bytes());
        assert_eq!(packet.qpc_hns, (1_000_000_000 + frame * 20833) / 100);
        drop(lease);
    }
    assert!(c.next().unwrap().is_none());
}

#[test]
fn capacity_failure_is_sticky_instead_of_silently_dropping_or_overwriting() {
    let (p, mut c) = pair();
    for frame in 0..SLOTS {
        assert!(emit(&p, &[0.5], frame as f64, 1_000_000_000).unwrap());
    }
    let capacity = Error::Worker(audio_worker::Error::Capacity);
    assert_eq!(emit(&p, &[1.0], 8.0, 1_000_000_000), Err(capacity));
    assert_eq!(c.next().err(), Some(capacity));
    assert_eq!(emit(&p, &[1.0], 9.0, 1_000_000_000), Err(capacity));
}

#[test]
fn sample_counter_and_host_flags_are_not_replaced_with_callback_arrival_time() {
    for sample in [-1.0, 0.5, f64::NAN, f64::INFINITY, 9_007_199_254_740_992.0] {
        let (p, mut c) = pair();
        assert_eq!(
            emit(&p, &[0.0], sample, 1_000_000_000),
            Err(Error::Timestamp)
        );
        assert_eq!(c.next().err(), Some(Error::Timestamp));
    }
    for flags in [0, 1, 2] {
        let (p, _c) = pair();
        let mut bytes = [0; 4];
        let mut time = stamp(0.0, 1_000_000_000);
        time.flags = flags;
        assert_eq!(
            unsafe { p.receive(&buffer(&mut bytes), &time, 0, ptr::null()) },
            Err(Error::Timestamp)
        );
    }
    let (closed, owner) = pair();
    drop(owner);
    assert_eq!(emit(&closed, &[0.0], 0.0, 0), Ok(false));
    let (p, _c) = pair();
    assert_eq!(emit(&p, &[0.0], 0.0, 0), Err(Error::Timestamp));
}

#[test]
fn malformed_extents_packet_counts_and_descriptions_are_rejected_before_copy() {
    for mode in 0..7 {
        let (p, _c) = pair();
        let mut bytes = [0; 8];
        let mut b = buffer(&mut bytes);
        let (mut packets, mut descriptions) = (0, ptr::null());
        match mode {
            0 => b.capacity = 1,
            1 => b.byte_size = 7,
            2 => b.byte_size = 4096,
            3 => b.data = ptr::null_mut(),
            4 => packets = 3,
            5 => descriptions = ptr::dangling::<u8>().cast(),
            6 => b.description_count = 1,
            _ => unreachable!(),
        }
        assert_eq!(
            unsafe { p.receive(&b, &stamp(0.0, 1_000_000_000), packets, descriptions) },
            Err(Error::Input)
        );
    }
    let (p, _c) = pair();
    assert_eq!(
        unsafe { p.receive(ptr::null(), ptr::null(), 0, ptr::null()) },
        Err(Error::Input)
    );
}

#[test]
fn empty_and_retired_callbacks_never_dereference_a_timestamp_or_sample_pointer() {
    let (p, mut c) = pair();
    let mut empty = buffer(&mut []);
    empty.data = ptr::null_mut();
    assert_eq!(
        unsafe { p.receive(&empty, ptr::null(), 0, ptr::null()) },
        Ok(false)
    );
    assert!(c.next().unwrap().is_none());
    c.close();
    assert_eq!(
        unsafe { p.receive(ptr::null(), ptr::null(), 0, ptr::null()) },
        Ok(false)
    );
    drop(c);
    assert_eq!(
        unsafe { p.receive(ptr::null(), ptr::null(), 0, ptr::null()) },
        Ok(false)
    );
}

#[test]
fn bounded_channels_preserve_order_across_owned_callback_and_consumer_threads() {
    let (p, mut c) = pair();
    let late = p.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let (ack, acked) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        for n in 0..256 {
            emit(&p, &[n as f32], n as f64, 1_000_000_000 + n * 20833).unwrap();
            tx.send(n).unwrap();
            acked.recv().unwrap();
        }
    });
    for n in 0..256 {
        assert_eq!(rx.recv().unwrap(), n);
        let lease = c.next().unwrap().unwrap();
        assert_eq!(lease.packet().position, n);
        assert_eq!(lease.packet().bytes.unwrap(), &(n as f32).to_le_bytes());
        drop(lease);
        ack.send(()).unwrap();
    }
    c.close();
    worker.join().unwrap();
    assert_eq!(
        unsafe { late.receive(ptr::null(), ptr::null(), 0, ptr::null()) },
        Ok(false)
    );
}

#[derive(Default)]
pub(super) struct Observed {
    pub(super) rows: Mutex<Vec<(u64, Vec<f32>)>>,
    pub(super) closed: AtomicBool,
}
impl super::super::Observer for Observed {
    fn samples(&self, _: Settings, at: u64, values: &[f32]) {
        self.rows.lock().unwrap().push((at, values.to_vec()));
    }
    fn close(&self) {
        self.closed.store(true, Ordering::Release);
    }
}
fn live(at: Instant) -> (Delivery, Producer, Consumer, Arc<Observed>) {
    let origin = at - Duration::from_secs(1);
    let observed = Arc::new(Observed::default());
    let delivery = Delivery::new(
        CaptureStart::Live(observed.clone()),
        Format::float(settings()).unwrap(),
        Correlation::new(origin, at, 10_000_000, at).unwrap(),
        origin,
    )
    .unwrap();
    let (p, c) = pair();
    (delivery, p, c, observed)
}

#[test]
fn shared_live_timeline_preserves_pcm_and_sample_positions_and_rejects_gaps() {
    let at = Instant::now();
    let (mut d, p, mut c, o) = live(at);
    emit(&p, &vec![0.25; 480], 1000.0, 1_000_000_000).unwrap();
    assert_eq!(
        d.drain(&mut c, at + Duration::from_millis(10), || Ok(())),
        Ok(1)
    );
    {
        let rows = o.rows.lock().unwrap();
        assert_eq!(rows[0].0, 48000);
        assert_eq!(rows[0].1, vec![0.25; 480]);
    }
    emit(&p, &[0.5], 1481.0, 1_010_000_000).unwrap(); // one missing sample
    assert_eq!(
        d.drain(&mut c, at + Duration::from_millis(20), || Ok(())),
        Err(Error::Timestamp)
    );
    assert!(o.closed.load(Ordering::Acquire));
    assert_eq!(d.drain(&mut c, at, || Ok(())), Err(Error::State));
    assert_eq!(o.rows.lock().unwrap().len(), 1);
}

#[test]
fn invalid_pcm_or_pool_failure_retires_delivery_without_emitting_later_samples() {
    let at = Instant::now();
    let (mut d, p, mut c, o) = live(at);
    emit(&p, &[f32::NAN], 0.0, 1_000_000_000).unwrap();
    assert_eq!(d.drain(&mut c, at, || Ok(())), Err(Error::Input));
    assert!(o.closed.load(Ordering::Acquire));
    assert!(o.rows.lock().unwrap().is_empty());
    let (mut d, p, mut c, o) = live(at);
    for n in 0..SLOTS {
        emit(&p, &[0.0], n as f64, 1_000_000_000).unwrap();
    }
    assert!(emit(&p, &[0.0], 8.0, 1_000_000_000).is_err());
    assert_eq!(
        d.drain(&mut c, at, || Ok(())),
        Err(Error::Worker(audio_worker::Error::Capacity))
    );
    assert!(o.closed.load(Ordering::Acquire));
    assert!(o.rows.lock().unwrap().is_empty());
}

#[test]
fn pool_rate_or_channel_mismatch_cannot_emit_under_a_different_timeline_format() {
    for wrong in [
        Settings {
            sample_rate: 44100,
            channels: 1,
        },
        Settings {
            sample_rate: 48000,
            channels: 2,
        },
    ] {
        let at = Instant::now();
        let (mut d, _unused, _unused_consumer, o) = live(at);
        let (p, mut c) = pool(stream(wrong), Timebase::new(1, 1).unwrap()).unwrap();
        emit(&p, &[0.1, 0.2], 0.0, 1_000_000_000).unwrap();
        assert_eq!(d.drain(&mut c, at, || Ok(())), Err(Error::Input));
        assert!(o.rows.lock().unwrap().is_empty());
        assert!(o.closed.load(Ordering::Acquire));
    }
}

#[tokio::test(flavor = "current_thread")]
async fn recording_bridge_seals_only_the_valid_prefix_and_cannot_confirm_a_failed_take() {
    use super::super::timeline::tests::{first_at, writer};
    use crate::media_take::tests::{prepared_plan, start_plan};
    let (clock, plan, wire) = prepared_plan();
    let format = Format::float(settings()).unwrap();
    let (_root, _archive, mut take, samples) = writer(plan.clone(), format).await;
    let (start, stop) = start_plan(&clock, &plan, wire);
    take.start(start.clone()).unwrap();
    let at = first_at(&start, format);
    let mut d = Delivery::new(
        CaptureStart::Recording(super::super::Start {
            take: start,
            samples,
            observer: None,
        }),
        format,
        Correlation::new(plan.origin(), at, 10_000_000, at).unwrap(),
        plan.origin(),
    )
    .unwrap();
    let (p, mut c) = pair();
    emit(&p, &vec![0.25; 480], 2000.0, 1_000_000_000).unwrap();
    assert_eq!(
        d.drain(&mut c, at + Duration::from_millis(10), || Ok(())),
        Ok(1)
    );
    emit(&p, &[0.0], 2481.0, 1_010_000_000).unwrap();
    assert_eq!(
        d.drain(&mut c, at + Duration::from_millis(20), || Ok(())),
        Err(Error::Timestamp)
    );
    let report = take.close(Some(stop)).await.unwrap();
    assert!(!report.complete);
    assert_eq!(report.segments.len(), 1);
    assert_eq!(report.segments[0].sample_count, Some(480));
    assert_eq!(report.segments[0].byte_length, 1976);
}

#[tokio::test(flavor = "current_thread")]
async fn existing_source_owner_requires_explicit_start_and_retires_the_bridge_before_join() {
    let origin = Instant::now();
    let format = Format::float(settings()).unwrap();
    let observed = Arc::new(Observed::default());
    let (tx, rx) = std::sync::mpsc::channel();
    let (mut source, mut state) = super::super::Source::spawn_live(origin, move |control| {
        let (p, mut c) = pair();
        tx.send(p.clone()).unwrap();
        control.prepared(format)?;
        let Some(start) = control.wait_capture() else {
            return Ok(());
        };
        let at = origin + Duration::from_millis(20);
        let mut d = Delivery::new(
            start,
            format,
            Correlation::new(origin, at, 10_000_000, at)?,
            origin,
        )?;
        emit(&p, &[0.125], 0.0, 1_000_000_000)?;
        d.drain(&mut c, at, || Ok(()))?;
        control.running()?;
        control.wait_until(Instant::now() + Duration::from_secs(60));
        c.close();
        Ok(())
    })
    .unwrap();
    tokio::time::timeout(
        Duration::from_secs(3),
        state.wait_for(|s| matches!(s, super::super::State::Prepared(_))),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(observed.rows.lock().unwrap().is_empty());
    source.start_live(observed.clone()).unwrap();
    tokio::time::timeout(
        Duration::from_secs(3),
        state.wait_for(|s| matches!(s, super::super::State::Running)),
    )
    .await
    .unwrap()
    .unwrap();
    source.close().await.unwrap();
    assert!(observed.closed.load(Ordering::Acquire));
    assert_eq!(observed.rows.lock().unwrap()[0].1, [0.125]);
    let late = rx.recv().unwrap();
    assert_eq!(
        unsafe { late.receive(ptr::null(), ptr::null(), 0, ptr::null()) },
        Ok(false)
    );
}
