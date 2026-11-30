//! Bound input -> real common codec -> owned AVC metadata packets. SDK/planes,
//! room clock and compressed video are synthetic. No recording/clock proof.
use super::{input::Input, owner::Owner, scope::Scope, worker::Consumer};
use crate::ios_screen::{
    Error, Phase, Result,
    frames::{
        self, Chroma, Key, Meta, Orientation, Plan, Tag, Time as NativeTime,
        ordered::{Frame, Port},
        pixels::{Info, Pixel},
    },
    process,
    process::fixture as process_test,
};
use crate::video_encoder::{
    self, Packet, Settings, Time,
    macos::ios_screen::original::{
        Encoder,
        fixture::{Factory, Fake, Gate},
    },
};
use localtake_native_core::{Lifecycle, PreparedTake, StartedTake, StoppedTake};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread::{self, ThreadId},
    time::{Duration, Instant},
};
use uuid::Uuid;

const RAW: Plan = Plan {
    width: 16,
    height: 32,
};
const UUID: [u8; 16] = [
    0x4e, 0x28, 0xeb, 0x93, 0x69, 0x49, 0x40, 0x24, 0xac, 0x9b, 0x45, 0x2e, 0x60, 0xdd, 0x2e, 0x15,
];
fn settings(exif: u8) -> Settings {
    Settings {
        width: if exif <= 4 { 16 } else { 32 },
        height: if exif <= 4 { 32 } else { 16 },
        rate_num: 30_000,
        rate_den: 1001,
        bitrate: 750_000,
    }
}
fn us(ms: f64) -> u64 {
    (ms * 1000.).round() as u64
}
fn begin(prepared: &PreparedTake, start: &StartedTake, port: &Arc<Port>, exif: u8) -> Input {
    let mut input = Input::new(prepared.clone(), settings(exif), port.source()).unwrap();
    input.start(start.clone()).unwrap();
    input
}
struct Pixels([u8; 768]);
// SAFETY: Immutable owned packed planes outlive each synchronous lock/unlock.
unsafe impl Pixel for Pixels {
    fn info(&self) -> Info {
        Info {
            format: frames::VIDEO,
            width: 16,
            height: 32,
            planes: 2,
            y_width: 16,
            y_height: 32,
            uv_width: 8,
            uv_height: 16,
            y_stride: 16,
            uv_stride: 16,
            bytes: 768,
        }
    }
    fn lock(&self) -> Result<()> {
        Ok(())
    }
    fn unlock(&self) -> Result<()> {
        Ok(())
    }
    unsafe fn plane(&self, i: usize) -> *const u8 {
        unsafe { self.0.as_ptr().add(if i == 0 { 0 } else { 512 }) }
    }
    fn tag(&self, _: Key) -> Tag {
        Tag::Bt709
    }
    fn chroma(&self) -> Chroma {
        Chroma::Center
    }
}
fn meta(n: i64, exif: u8, received: Instant) -> Meta {
    Meta {
        pts: NativeTime {
            value: 9_007_199_254_741_115 + n * 1001,
            scale: 1_000_003,
            flags: 1,
            epoch: 0,
        },
        duration: if exif % 2 == 0 {
            NativeTime {
                value: i64::MIN,
                scale: i32::MIN,
                flags: 0,
                epoch: i64::MAX,
            }
        } else {
            NativeTime {
                value: 1001,
                scale: 30_000,
                flags: 1,
                epoch: 0,
            }
        },
        received,
        orientation: Orientation::Exif(exif),
    }
}
fn frame(port: &Arc<Port>, n: i64, exif: u8, received: Instant) -> Frame {
    assert_eq!(
        port.submit(meta(n, exif, received), &Pixels([64; 768])),
        Ok(true)
    );
    port.take().unwrap()
}
fn time(start: &StartedTake, n: u64, duration_us: u32) -> Time {
    Time {
        timestamp_us: us(start.local_start_ms()) + n,
        duration_us,
    }
}
// Independent AVC-length and SEI reader. It never calls the packet writer or
// its payload builder; emulation-prevention removal uses encoded byte history.
fn payload(packet: &Packet) -> Vec<u8> {
    let mut at = 0;
    let mut nals = Vec::new();
    while at < packet.bytes.len() {
        let n = u32::from_be_bytes(packet.bytes[at..at + 4].try_into().unwrap()) as usize;
        assert!(n > 0);
        nals.push(&packet.bytes[at + 4..at + 4 + n]);
        at += 4 + n;
    }
    assert_eq!(at, packet.bytes.len());
    assert_eq!(nals.len(), 2);
    assert_eq!(nals[0][0] & 31, 6);
    assert!(matches!(nals[1][0] & 31, 1 | 5));
    let ebsp = &nals[0][1..];
    let mut rbsp = Vec::new();
    for i in 0..ebsp.len() {
        if i >= 2 && ebsp[i] == 3 && ebsp[i - 2..i] == [0, 0] {
            assert!(ebsp[i + 1] <= 3);
            continue;
        }
        rbsp.push(ebsp[i]);
    }
    assert_eq!(rbsp[0], 5);
    assert_eq!(rbsp[1], 229);
    assert_eq!(rbsp.len(), 232);
    assert_eq!(rbsp[231], 0x80);
    let result = rbsp[2..231].to_vec();
    assert_eq!(&result[..16], &UUID);
    assert_eq!(&result[16..18], &[1, 0]);
    result
}
fn get64(bytes: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(bytes[at..at + 8].try_into().unwrap())
}
fn check_ids(p: &[u8], source: Uuid, prepared: &PreparedTake) {
    for (at, id) in [
        (18, source),
        (34, prepared.token()),
        (50, prepared.recording_id()),
        (66, prepared.room_id()),
        (82, prepared.participant_id()),
        (98, prepared.clock().id),
    ] {
        assert_eq!(&p[at..at + 16], id.as_bytes());
    }
}

#[test]
fn bound_packet_has_independent_fixed_offsets_for_exact_raw_facts_all_exif_and_unqualified_time() {
    let (_clock, prepared, start, _stop) = crate::media_take::tests::plans();
    for exif in 1..=8 {
        let port = Port::new(RAW).unwrap();
        let mut input = begin(&prepared, &start, &port, exif);
        let delta: i128 = if exif % 2 == 0 {
            -123_456_789
        } else {
            987_654_321
        };
        let received = if delta < 0 {
            prepared.origin() - Duration::from_nanos((-delta) as u64)
        } else {
            prepared.origin() + Duration::from_nanos(delta as u64)
        };
        let frame = frame(&port, 0, exif, received);
        port.stop();
        let proposed = time(&start, 0, 33_367);
        let sample = input.frame(&frame, proposed).unwrap();
        let source = sample.source_id();
        let factory = Factory::default();
        let mut codec = factory.create(settings(exif)).unwrap();
        codec.prime().unwrap();
        let mut packets = Vec::new();
        codec
            .push_sample(&sample, &mut |p| {
                packets.push(p);
                Ok(())
            })
            .unwrap();
        assert_eq!(packets.len(), 1);
        let packet = packets.pop().unwrap();
        assert_eq!(packet.timestamp_us, proposed.timestamp_us);
        assert_eq!(packet.duration_us, proposed.duration_us);
        assert!(packet.key);
        assert!(packet.bytes.ends_with(&[0, 0, 0, 2, 0x65, 0x80]));
        let p = payload(&packet);
        check_ids(&p, source, &prepared);
        assert_eq!(get64(&p, 114), 9_007_199_254_741_115);
        assert_eq!(
            &p[122..138],
            &[
                1_000_003i32.to_be_bytes().as_slice(),
                1u32.to_be_bytes().as_slice(),
                0i64.to_be_bytes().as_slice()
            ]
            .concat()
        );
        if exif % 2 == 0 {
            assert_eq!(
                &p[138..162],
                &[
                    i64::MIN.to_be_bytes().as_slice(),
                    i32::MIN.to_be_bytes().as_slice(),
                    0u32.to_be_bytes().as_slice(),
                    i64::MAX.to_be_bytes().as_slice()
                ]
                .concat()
            );
        } else {
            assert_eq!(
                &p[138..162],
                &[
                    1001i64.to_be_bytes().as_slice(),
                    30_000i32.to_be_bytes().as_slice(),
                    1u32.to_be_bytes().as_slice(),
                    0i64.to_be_bytes().as_slice()
                ]
                .concat()
            );
        }
        assert_eq!(&p[162..170], &[0, 0, 0, 16, 0, 0, 0, 32]);
        assert_eq!(p[170], exif);
        assert_eq!(get64(&p, 171), 1);
        assert_eq!(get64(&p, 179), proposed.timestamp_us);
        assert_eq!(&p[187..191], &33_367u32.to_be_bytes());
        assert_eq!(i128::from_be_bytes(p[191..207].try_into().unwrap()), delta);
        let s = settings(exif);
        assert_eq!(
            &p[207..227],
            &[
                s.width.to_be_bytes(),
                s.height.to_be_bytes(),
                30_000u32.to_be_bytes(),
                1001u32.to_be_bytes(),
                750_000u32.to_be_bytes()
            ]
            .concat()
        );
        assert_eq!(&p[227..], &[1, 1]);
        drop(sample);
        drop(frame);
        assert_eq!(port.completion(), Ok(true));
        codec.finish(&mut |_| Ok(())).unwrap();
    }
}

#[test]
fn bound_codec_rejects_skipped_duplicate_foreign_input_or_profile_before_more_session_calls() {
    let (_clock, prepared, start, _) = crate::media_take::tests::plans();
    let received = Instant::now();
    for case in 0..4 {
        let port = Port::new(RAW).unwrap();
        let mut input = begin(&prepared, &start, &port, 1);
        let factory = Factory::default();
        let mut s = settings(1);
        if case == 3 {
            s.bitrate += 1;
        }
        let mut codec = factory.create(s).unwrap();
        codec.prime().unwrap();
        let a = frame(&port, 0, 1, received);
        let sample = input.frame(&a, time(&start, 0, 33_367)).unwrap();
        let first_source = sample.source_id();
        if case == 1 || case == 2 {
            codec.push_sample(&sample, &mut |_| Ok(())).unwrap();
        }
        if case == 1 || case == 3 {
            let before = factory.0.lock().unwrap().inputs.len();
            assert!(
                codec
                    .push_sample(&sample, &mut |_| panic!("rejected sample sink"))
                    .is_err()
            );
            assert_eq!(factory.0.lock().unwrap().inputs.len(), before);
            drop(sample);
            drop(a);
        } else {
            drop(sample);
            drop(a);
            if case == 0 {
                let b = frame(&port, 1, 1, received);
                let sample = input.frame(&b, time(&start, 33_367, 33_366)).unwrap();
                assert!(
                    codec
                        .push_sample(&sample, &mut |_| panic!("skipped sequence sink"))
                        .is_err()
                );
                assert_eq!(factory.0.lock().unwrap().inputs.len(), 1);
            } else {
                let other = Port::new(RAW).unwrap();
                let mut foreign = begin(&prepared, &start, &other, 1);
                let b = frame(&other, 0, 1, received);
                drop(foreign.frame(&b, time(&start, 0, 33_367)).unwrap());
                drop(b);
                let b = frame(&other, 1, 1, received);
                let sample = foreign.frame(&b, time(&start, 33_367, 33_366)).unwrap();
                assert_ne!(first_source, sample.source_id());
                assert_eq!(sample.picture().source_sequence(), 2);
                assert!(
                    codec
                        .push_sample(&sample, &mut |_| panic!("foreign input sink"))
                        .is_err()
                );
                assert_eq!(factory.0.lock().unwrap().inputs.len(), 2);
                drop(sample);
                drop(b);
                other.stop();
                assert_eq!(other.completion(), Ok(true));
            }
        }
        assert!(codec.finish(&mut |_| Ok(())).is_err());
        drop(codec);
        assert_eq!(factory.0.lock().unwrap().drops, 1);
        port.stop();
        assert_eq!(port.completion(), Ok(true));
    }
}

#[test]
fn typed_packet_errors_are_terminal_and_unprimed_or_sink_failure_cannot_retry_or_finish() {
    let (_clock, prepared, start, _) = crate::media_take::tests::plans();
    for case in 0..5 {
        let port = Port::new(RAW).unwrap();
        let mut input = begin(&prepared, &start, &port, 1);
        let frame = frame(&port, 0, 1, Instant::now());
        let sample = input.frame(&frame, time(&start, 0, 33_367)).unwrap();
        let factory = Factory::default();
        let mut codec = factory.create(settings(1)).unwrap();
        if case != 4 {
            codec.prime().unwrap();
        }
        {
            let mut t = factory.0.lock().unwrap();
            t.bad_sps = case == 0;
            t.bad_pts = case == 1;
            t.fail = case == 2;
        }
        let mut emitted = 0;
        assert!(
            codec
                .push_sample(&sample, &mut |p| {
                    emitted += 1;
                    payload(&p);
                    Err(video_encoder::Error::Sink)
                })
                .is_err()
        );
        assert_eq!(emitted, usize::from(case == 3));
        let before = factory.0.lock().unwrap().inputs.len();
        {
            let mut t = factory.0.lock().unwrap();
            t.bad_sps = false;
            t.bad_pts = false;
            t.fail = false;
        }
        if case == 4 {
            assert!(codec.prime().is_err());
        }
        assert!(
            codec
                .push_sample(&sample, &mut |_| panic!("terminal packet sink"))
                .is_err()
        );
        assert_eq!(factory.0.lock().unwrap().inputs.len(), before);
        assert!(codec.finish(&mut |_| Ok(())).is_err());
        drop(codec);
        drop(sample);
        drop(frame);
        port.stop();
        assert_eq!(port.completion(), Ok(true));
    }
}

#[test]
fn thirty_six_owned_packets_keep_one_source_and_survive_all_input_pixels_and_ports() {
    let (_clock, prepared, start, _) = crate::media_take::tests::plans();
    let port = Port::new(RAW).unwrap();
    let weak = Arc::downgrade(&port);
    let mut input = begin(&prepared, &start, &port, 1);
    let factory = Factory::default();
    let mut codec = factory.create(settings(1)).unwrap();
    codec.prime().unwrap();
    let mut source = None;
    let mut last = None;
    let received = Instant::now();
    for n in 0..36 {
        let frame = frame(&port, n, 1, received);
        let t = time(&start, n as u64 * 100_000, 100_000);
        let sample = input.frame(&frame, t).unwrap();
        if let Some(id) = source {
            assert_eq!(sample.source_id(), id);
        } else {
            source = Some(sample.source_id());
        }
        codec
            .push_sample(&sample, &mut |packet| {
                let p = payload(&packet);
                check_ids(&p, source.unwrap(), &prepared);
                assert_eq!(get64(&p, 171), n as u64 + 1);
                assert_eq!(get64(&p, 114), 9_007_199_254_741_115 + n as u64 * 1001);
                assert_eq!(packet.timestamp_us, t.timestamp_us);
                assert_eq!(packet.key, n == 0 || n == 20);
                last = Some(packet);
                Ok(())
            })
            .unwrap();
    }
    port.stop();
    assert_eq!(port.completion(), Ok(true));
    codec.finish(&mut |_| Ok(())).unwrap();
    drop(port);
    assert!(weak.upgrade().is_none());
    drop(input);
    let p = payload(&last.unwrap());
    assert_eq!(get64(&p, 171), 36);
    check_ids(&p, source.unwrap(), &prepared);
    assert_eq!(factory.0.lock().unwrap().inputs.len(), 37);
}

#[derive(Default)]
struct Trace {
    threads: Mutex<Vec<ThreadId>>,
    packets: Mutex<Vec<Packet>>,
    seen: AtomicUsize,
    finished: AtomicUsize,
    drops: AtomicUsize,
}
struct Bound {
    input: Input,
    start: StartedTake,
    stop: StoppedTake,
    factory: Factory,
    codec: Option<Encoder<Fake>>,
    trace: Arc<Trace>,
    fail_sink: bool,
}
impl Consumer for Bound {
    fn frame(&mut self, frame: &Frame) -> Result<()> {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        let at = us(self.start.local_start_ms());
        let end = us(self.stop.local_stop_ms());
        let sample = self.input.frame(
            frame,
            Time {
                timestamp_us: at,
                duration_us: (end - at).try_into().unwrap(),
            },
        )?;
        if self.codec.is_none() {
            let mut codec = self
                .factory
                .create(sample.picture().settings())
                .map_err(|_| Error::Platform)?;
            codec.prime().map_err(|_| Error::Platform)?;
            self.codec = Some(codec);
        }
        self.codec
            .as_mut()
            .unwrap()
            .push_sample(&sample, &mut |packet| {
                let p = payload(&packet);
                check_ids(&p, sample.source_id(), sample.prepared());
                self.trace.seen.fetch_add(1, Ordering::AcqRel);
                if self.fail_sink {
                    return Err(video_encoder::Error::Sink);
                }
                self.trace.packets.lock().unwrap().push(packet);
                Ok(())
            })
            .map_err(|_| Error::Platform)
    }
    fn finish(&mut self, input: Result<()>) -> Result<()> {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        if input.is_ok() {
            self.input.stop(&self.stop)?;
            if let Some(codec) = &mut self.codec {
                codec.finish(&mut |_| Ok(())).map_err(|_| Error::Platform)?;
            }
        } else {
            drop(self.codec.take());
        }
        self.trace.finished.fetch_add(1, Ordering::AcqRel);
        input
    }
}
impl Drop for Bound {
    fn drop(&mut self) {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        self.trace.drops.fetch_add(1, Ordering::AcqRel);
    }
}
fn make_owner(
    control: &Arc<process_test::Control>,
    scope: &Scope,
    prepared: &PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    factory: Factory,
    trace: Arc<Trace>,
    fail_sink: bool,
) -> Owner<process_test::Fake> {
    let backend = control.clone();
    Owner::start_take_in_process(
        scope,
        RAW,
        prepared,
        settings(1),
        move |permit| backend.backend(permit),
        Arc::new(|| {}),
        move |mut input| {
            input.start(start.clone())?;
            trace.threads.lock().unwrap().push(thread::current().id());
            Ok(Bound {
                input,
                start,
                stop,
                factory,
                codec: None,
                trace,
                fail_sink,
            })
        },
    )
    .unwrap()
}
fn short_plan() -> (PreparedTake, StartedTake, StoppedTake) {
    let (clock, prepared, start, _) = crate::media_take::tests::plans();
    let stop = start
        .stop(
            prepared.recording_id(),
            start.server_start_ms() + 100.,
            &clock,
        )
        .unwrap();
    (prepared, start, stop)
}
fn joined(trace: &Trace, factory: &Factory, packets: usize) {
    assert_eq!(trace.seen.load(Ordering::Acquire), 1);
    assert_eq!(trace.packets.lock().unwrap().len(), packets);
    assert_eq!(trace.finished.load(Ordering::Acquire), 1);
    assert_eq!(trace.drops.load(Ordering::Acquire), 1);
    let ids = trace.threads.lock().unwrap();
    assert_ne!(ids[0], thread::current().id());
    assert!(ids.iter().all(|id| *id == ids[0]));
    let codec = factory.0.lock().unwrap();
    assert_eq!(codec.creates, 1);
    assert_eq!(codec.drops, 1);
    assert!(codec.threads.iter().all(|id| *id == ids[0]));
}

#[test]
fn actual_bound_packet_worker_retains_gate_through_codec_drop_and_keeps_owned_metadata_after_join()
{
    let _serial = process_test::SERIAL.lock().unwrap();
    process_test::free();
    let (prepared, start, stop) = short_plan();
    let scope = Scope::new(prepared.origin(), Lifecycle::default());
    let control = Arc::new(process_test::Control::default());
    let factory = Factory::default();
    let gate = Arc::new(Gate::default());
    factory.0.lock().unwrap().block_drop = Some(gate.clone());
    let trace = Arc::new(Trace::default());
    let mut owner = make_owner(
        &control,
        &scope,
        &prepared,
        start,
        stop,
        factory.clone(),
        trace.clone(),
        false,
    );
    control.frame(true);
    process_test::wait(|| trace.seen.load(Ordering::Acquire) == 1);
    scope.request_close();
    process_test::wait(|| {
        owner.poll();
        control.stop_pending() && gate.entered()
    });
    control.stop_ack();
    process_test::wait(|| {
        owner.poll();
        control.drops.load(Ordering::Acquire) == 1
    });
    assert!(!process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert!(!scope.ended());
    assert_eq!(trace.finished.load(Ordering::Acquire), 0);
    gate.open();
    process_test::wait(|| owner.poll() == Phase::Ended(Ok(())));
    joined(&trace, &factory, 1);
    process_test::free();
    let packets = trace.packets.lock().unwrap();
    let p = payload(&packets[0]);
    assert_eq!(&p[34..50], prepared.token().as_bytes());
    assert_eq!(get64(&p, 171), 1);
    assert_eq!(&p[16..18], &[1, 0]);
}

#[test]
fn actual_bound_packet_sink_failure_retires_codec_and_requires_sdk_reply_without_successful_output()
{
    let _serial = process_test::SERIAL.lock().unwrap();
    process_test::free();
    let (prepared, start, stop) = short_plan();
    let scope = Scope::new(prepared.origin(), Lifecycle::default());
    let control = Arc::new(process_test::Control::default());
    let factory = Factory::default();
    let trace = Arc::new(Trace::default());
    let mut owner = make_owner(
        &control,
        &scope,
        &prepared,
        start,
        stop,
        factory.clone(),
        trace.clone(),
        true,
    );
    control.frame(true);
    process_test::wait(|| {
        owner.poll();
        control.stop_pending() && trace.drops.load(Ordering::Acquire) == 1
    });
    assert!(process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert!(!scope.ended());
    assert_eq!(control.drops.load(Ordering::Acquire), 0);
    control.stop_ack();
    process_test::wait(|| owner.poll() == Phase::Ended(Err(Error::Platform)));
    joined(&trace, &factory, 0);
    process_test::free();
}
