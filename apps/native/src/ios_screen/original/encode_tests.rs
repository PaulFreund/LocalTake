//! Owned synthetic planes + actual ordered port/pixel adapter/structural codec.
//! Worker cases use the actual joint process owner. No SDK, acquisition clock,
//! real decoder, recording store, take finalization or native opener is proved.
use super::{owner::Owner, picture::Converter, worker::Consumer};
use crate::ios_screen::frames::{
    self, Chroma, Key, Meta, Orientation, Plan, Tag, Time as NativeTime,
    ordered::{Frame, Port},
    pixels::{Info, Pixel},
};
use crate::ios_screen::{Error, Phase, Result, process, process::fixture as process_test};
use crate::video_encoder::{
    self, Settings, Time,
    macos::ios_screen::original::{
        Encoder,
        fixture::{Factory, Fake, Gate},
    },
};
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    sync::{Arc, Mutex},
    thread::{self, ThreadId},
    time::Instant,
};

const RAW: Plan = Plan {
    width: 16,
    height: 32,
};
fn settings(exif: u8) -> Settings {
    Settings {
        width: if exif <= 4 { 16 } else { 32 },
        height: if exif <= 4 { 32 } else { 16 },
        rate_num: 30_000,
        rate_den: 1001,
        bitrate: 750_000,
    }
}
fn meta(n: i64, orientation: Orientation, received: Instant) -> Meta {
    Meta {
        pts: NativeTime {
            value: 8_000_000_000_000 + n * 1001,
            scale: 30_000,
            flags: 1,
            epoch: 0,
        },
        duration: NativeTime {
            value: 1001,
            scale: 30_000,
            flags: 1,
            epoch: 0,
        },
        received,
        orientation,
    }
}
struct Pixels {
    bytes: Vec<u8>,
    tags: [Tag; 3],
    chroma: Chroma,
    format: u32,
}
impl Pixels {
    fn new() -> Self {
        let mut bytes = Vec::new();
        for y in 0..32 {
            for x in 0..16 {
                bytes.push((16 + x + 3 * y) as u8);
            }
        }
        for y in 0..16 {
            for x in 0..8 {
                bytes.extend_from_slice(&[(64 + x + 3 * y) as u8, (128 + x + 2 * y) as u8]);
            }
        }
        Self {
            bytes,
            tags: [Tag::Bt709; 3],
            chroma: Chroma::Center,
            format: frames::VIDEO,
        }
    }
}
// SAFETY: Immutable owned packed NV12 planes outlive each synchronous lock.
unsafe impl Pixel for Pixels {
    fn info(&self) -> Info {
        Info {
            format: self.format,
            width: 16,
            height: 32,
            planes: 2,
            y_width: 16,
            y_height: 32,
            uv_width: 8,
            uv_height: 16,
            y_stride: 16,
            uv_stride: 16,
            bytes: self.bytes.len(),
        }
    }
    fn lock(&self) -> Result<()> {
        Ok(())
    }
    fn unlock(&self) -> Result<()> {
        Ok(())
    }
    unsafe fn plane(&self, i: usize) -> *const u8 {
        unsafe { self.bytes.as_ptr().add(if i == 0 { 0 } else { 512 }) }
    }
    fn tag(&self, key: Key) -> Tag {
        self.tags[match key {
            Key::Primaries => 0,
            Key::Transfer => 1,
            Key::Matrix => 2,
        }]
    }
    fn chroma(&self) -> Chroma {
        self.chroma
    }
}
fn submit(port: &Arc<Port>, n: i64, exif: u8, received: Instant, pixels: &Pixels) -> Frame {
    assert_eq!(
        port.submit(meta(n, Orientation::Exif(exif), received), pixels),
        Ok(true)
    );
    port.take().unwrap()
}
fn assert_meta(actual: Meta, expected: Meta) {
    assert_eq!(actual.pts, expected.pts);
    assert_eq!(actual.duration, expected.duration);
    assert_eq!(actual.received, expected.received);
    assert_eq!(actual.orientation, expected.orientation);
}

#[test]
fn ordered_original_all_exif_have_independent_luma_uv_goldens_and_preserve_raw_metadata_after_stop()
{
    let corner_order = [
        [0, 1, 2, 3],
        [1, 0, 3, 2],
        [3, 2, 1, 0],
        [2, 3, 0, 1],
        [0, 2, 1, 3],
        [2, 0, 3, 1],
        [3, 1, 2, 0],
        [1, 3, 0, 2],
    ];
    for exif in 1..=8 {
        let pixels = Pixels::new();
        let port = Port::new(RAW).unwrap();
        let received = Instant::now();
        let frame = submit(&port, 0, exif, received, &pixels);
        port.stop();
        let mut converter = Converter::new(settings(exif)).unwrap();
        let picture = converter.convert(&frame).unwrap();
        let (w, h) = (
            picture.settings().width as usize,
            picture.settings().height as usize,
        );
        assert_eq!(picture.bytes().len(), 768);
        assert_eq!(picture.source_plan(), RAW);
        assert_eq!(picture.source_sequence(), 1);
        assert_meta(
            picture.source_meta(),
            meta(0, Orientation::Exif(exif), received),
        );
        let corners = [0, w - 1, (h - 1) * w, h * w - 1];
        let uv_corners = [512, 512 + w - 2, 512 + (h / 2 - 1) * w, 768 - 2];
        for i in 0..4 {
            let input = corner_order[exif as usize - 1][i];
            assert_eq!(picture.bytes()[corners[i]], [16, 31, 109, 124][input]);
            assert_eq!(
                &picture.bytes()[uv_corners[i]..uv_corners[i] + 2],
                &[[64, 128], [71, 135], [109, 158], [116, 165]][input]
            );
        }
        assert_eq!(
            picture.bytes()[..512]
                .iter()
                .map(|n| u64::from(*n))
                .sum::<u64>(),
            pixels.bytes[..512]
                .iter()
                .map(|n| u64::from(*n))
                .sum::<u64>()
        );
        if exif == 1 {
            assert_eq!(picture.bytes().as_ptr(), frame.bytes().as_ptr());
        }
        drop(picture);
        drop(frame);
        assert_eq!(port.completion(), Ok(true));
    }
}

#[test]
fn ordered_original_reuses_one_orientation_buffer_without_cadence_and_rejects_gap_or_duplicate() {
    let received = Instant::now();
    let pixels = Pixels::new();
    let port = Port::new(RAW).unwrap();
    let mut converter = Converter::new(settings(1)).unwrap();
    let mut scratch = None;
    for n in 0..36 {
        let exif = if n % 2 == 0 { 1 } else { 2 };
        let frame = submit(&port, n, exif, received, &pixels);
        let picture = converter.convert(&frame).unwrap();
        assert_eq!(picture.source_sequence(), n as u64 + 1);
        if exif == 1 {
            assert_eq!(picture.bytes().as_ptr(), frame.bytes().as_ptr());
        } else {
            let ptr = picture.bytes().as_ptr();
            if let Some(previous) = scratch {
                assert_eq!(ptr, previous);
            } else {
                scratch = Some(ptr);
            }
            assert_ne!(ptr, frame.bytes().as_ptr());
        }
    }
    port.stop();
    assert_eq!(port.completion(), Ok(true));
    for gap in [false, true] {
        let port = Port::new(RAW).unwrap();
        let frame = submit(&port, 0, 1, received, &pixels);
        let mut converter = Converter::new(settings(1)).unwrap();
        if gap {
            drop(frame);
        } else {
            drop(converter.convert(&frame).unwrap());
            assert!(matches!(converter.convert(&frame), Err(Error::Loss)));
            assert!(matches!(converter.convert(&frame), Err(Error::State)));
            drop(frame);
            port.stop();
            continue;
        }
        let frame = submit(&port, 1, 1, received, &pixels);
        assert!(matches!(converter.convert(&frame), Err(Error::Loss)));
        assert!(matches!(converter.convert(&frame), Err(Error::State)));
        drop(frame);
        port.stop();
        assert_eq!(port.completion(), Ok(true));
    }
}

#[test]
fn ordered_original_rejects_unqualified_profiles_before_any_codec_and_failure_is_terminal() {
    for case in 0..8 {
        let mut pixels = Pixels::new();
        let mut orientation = Orientation::Exif(1);
        let mut profile = settings(1);
        match case {
            0 => pixels.tags[0] = Tag::Unknown,
            1 => pixels.tags[1] = Tag::Srgb,
            2 => pixels.format = frames::FULL,
            3 => pixels.chroma = Chroma::Unknown,
            4 => orientation = Orientation::Unknown,
            5 => orientation = Orientation::Exif(9),
            6 => profile.width = 32,
            _ => pixels.tags = [Tag::Bt601; 3],
        }
        let port = Port::new(RAW).unwrap();
        assert_eq!(
            port.submit(meta(0, orientation, Instant::now()), &pixels),
            Ok(true)
        );
        let frame = port.take().unwrap();
        let mut converter = Converter::new(profile).unwrap();
        let factory = Factory::default();
        assert!(matches!(converter.convert(&frame), Err(Error::Format)));
        assert!(matches!(converter.convert(&frame), Err(Error::State)));
        assert_eq!(factory.0.lock().unwrap().creates, 0);
        drop(frame);
        port.stop();
        assert_eq!(port.completion(), Ok(true));
    }
    for (width, height, num, den) in [
        (16, 32, 0, 1),
        (16, 32, 61, 1),
        (15, 32, 30, 1),
        (3842, 2160, 30, 1),
        (16, 32, 30, 0),
    ] {
        let mut s = settings(1);
        s.width = width;
        s.height = height;
        s.rate_num = num;
        s.rate_den = den;
        assert!(Converter::new(s).is_err());
    }
    for (width, height) in [(3840, 2160), (2160, 3840)] {
        let mut s = settings(1);
        s.width = width;
        s.height = height;
        s.rate_num = 60;
        s.rate_den = 1;
        assert!(Converter::new(s).is_ok()); // Validation only, no UHD hardware claim.
    }
}

#[test]
fn ordered_original_codec_keeps_explicit_intervals_two_second_idr_and_stopped_prefix() {
    let s = settings(1);
    assert!(video_encoder::macos::ios_screen::validate(s).is_err());
    let factory = Factory::default();
    let mut encoder = factory.create(s).unwrap();
    encoder.prime().unwrap();
    assert!(!encoder.description().unwrap().is_empty());
    let intervals = [
        (0, 999_999),
        (999_999, 1),
        (1_000_000, 999_999),
        (1_999_999, 1),
        (2_000_000, 33_367),
        (2_033_367, 33_366),
    ];
    let keys = [true, false, false, false, true, false];
    let pixels = Pixels::new();
    let received = Instant::now();
    let mut converter = Converter::new(s).unwrap();
    let port = Port::new(RAW).unwrap();
    for (n, ((timestamp_us, duration_us), key)) in intervals.into_iter().zip(keys).enumerate() {
        let frame = submit(&port, n as i64, 1, received, &pixels);
        if n == 5 {
            port.stop();
        }
        let picture = converter.convert(&frame).unwrap();
        let time = Time {
            timestamp_us,
            duration_us,
        };
        let mut emitted = 0;
        encoder
            .push(&picture, time, &mut |packet| {
                emitted += 1;
                assert_eq!(packet.timestamp_us, time.timestamp_us);
                assert_eq!(packet.duration_us, time.duration_us);
                assert_eq!(packet.key, key);
                Ok(())
            })
            .unwrap();
        assert_eq!(emitted, 1);
        assert_meta(
            picture.source_meta(),
            meta(n as i64, Orientation::Exif(1), received),
        );
    }
    encoder
        .finish(&mut |_| panic!("structural codec has no delayed packets"))
        .unwrap();
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    let trace = factory.0.lock().unwrap();
    assert_eq!(trace.inputs.len(), 7); // One isolated probe plus all six originals.
    for (n, ((at, duration), key)) in intervals.into_iter().zip(keys).enumerate() {
        assert_eq!(
            trace.inputs[n + 1].0,
            Time {
                timestamp_us: at,
                duration_us: duration
            }
        );
        assert_eq!(trace.inputs[n + 1].1, key);
        assert_eq!(trace.inputs[n + 1].2, pixels.bytes);
    }
    drop(trace);
    assert_eq!(port.completion(), Ok(true));
    assert!(encoder.finish(&mut |_| Ok(())).is_err());
}

#[test]
fn ordered_original_codec_rejects_changed_sps_wrong_pts_sink_and_profile_without_recovery() {
    for case in 0..5 {
        let port = Port::new(RAW).unwrap();
        let pixels = Pixels::new();
        let frame = submit(&port, 0, 1, Instant::now(), &pixels);
        port.stop();
        let mut converter = Converter::new(settings(1)).unwrap();
        let picture = converter.convert(&frame).unwrap();
        let factory = Factory::default();
        let mut s = settings(1);
        if case == 4 {
            s.bitrate += 1;
        }
        let mut encoder = factory.create(s).unwrap();
        encoder.prime().unwrap();
        {
            let mut trace = factory.0.lock().unwrap();
            trace.bad_sps = case == 0;
            trace.bad_pts = case == 1;
            trace.fail = case == 2;
        }
        let mut emitted = 0;
        assert!(
            encoder
                .push(
                    &picture,
                    Time {
                        timestamp_us: 0,
                        duration_us: 33_367
                    },
                    &mut |_| {
                        emitted += 1;
                        Err(video_encoder::Error::Sink)
                    }
                )
                .is_err()
        );
        assert_eq!(emitted, usize::from(case == 3));
        let before = factory.0.lock().unwrap().inputs.len();
        assert!(
            encoder
                .push(
                    &picture,
                    Time {
                        timestamp_us: 0,
                        duration_us: 33_367
                    },
                    &mut |_| panic!("terminal codec sink")
                )
                .is_err()
        );
        assert_eq!(factory.0.lock().unwrap().inputs.len(), before);
        assert!(encoder.finish(&mut |_| Ok(())).is_err());
        drop(encoder);
        assert_eq!(factory.0.lock().unwrap().drops, 1);
    }
}

#[derive(Default)]
struct WorkerTrace {
    threads: Mutex<Vec<ThreadId>>,
    packets: AtomicUsize,
    finished: AtomicUsize,
    drops: AtomicUsize,
}
struct CodecConsumer {
    converter: Converter,
    factory: Factory,
    encoder: Option<Encoder<Fake>>,
    trace: Arc<WorkerTrace>,
}
impl Consumer for CodecConsumer {
    fn frame(&mut self, frame: &Frame) -> Result<()> {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        let picture = self.converter.convert(frame)?;
        if self.encoder.is_none() {
            let mut encoder = self
                .factory
                .create(picture.settings())
                .map_err(|_| Error::Platform)?;
            encoder.prime().map_err(|_| Error::Platform)?;
            self.encoder = Some(encoder);
        }
        // Explicit test presentation time only. Never derive a ReplayKit/room
        // origin from received Instant or claim this is a recorder clock.
        self.encoder
            .as_mut()
            .unwrap()
            .push(
                &picture,
                Time {
                    timestamp_us: 0,
                    duration_us: 33_367,
                },
                &mut |_| {
                    self.trace.packets.fetch_add(1, Ordering::AcqRel);
                    Ok(())
                },
            )
            .map_err(|_| Error::Platform)
    }
    fn finish(&mut self, input: Result<()>) -> Result<()> {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        if let Some(encoder) = &mut self.encoder {
            encoder
                .finish(&mut |_| Ok(()))
                .map_err(|_| Error::Platform)?;
        }
        self.trace.finished.fetch_add(1, Ordering::AcqRel);
        input
    }
}
impl Drop for CodecConsumer {
    fn drop(&mut self) {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        self.trace.drops.fetch_add(1, Ordering::AcqRel);
    }
}
fn start(
    control: &Arc<process_test::Control>,
    scope: &super::scope::Scope,
    factory: Factory,
    trace: Arc<WorkerTrace>,
) -> Owner<process_test::Fake> {
    let control = control.clone();
    Owner::start_bound_in_process(
        scope,
        RAW,
        move |permit| control.backend(permit),
        Arc::new(|| {}),
        move || {
            trace.threads.lock().unwrap().push(thread::current().id());
            Ok(CodecConsumer {
                converter: Converter::new(settings(1))?,
                factory,
                encoder: None,
                trace,
            })
        },
    )
    .unwrap()
}
fn joined(trace: &WorkerTrace, factory: &Factory, packets: usize) {
    assert_eq!(trace.packets.load(Ordering::Acquire), packets);
    assert_eq!(trace.finished.load(Ordering::Acquire), 1);
    assert_eq!(trace.drops.load(Ordering::Acquire), 1);
    let threads = trace.threads.lock().unwrap();
    assert_ne!(threads[0], thread::current().id());
    assert!(threads.iter().all(|id| *id == threads[0]));
    let codec = factory.0.lock().unwrap();
    assert!(codec.threads.iter().all(|id| *id == threads[0]));
    assert_eq!(codec.creates, packets);
    assert_eq!(codec.drops, packets);
}

#[test]
fn original_codec_finish_destructor_and_actual_join_hold_room_gate_after_sdk_ack() {
    let _serial = process_test::SERIAL.lock().unwrap();
    process_test::free();
    let room = process_test::room();
    let scope = room.original();
    let control = Arc::new(process_test::Control::default());
    let factory = Factory::default();
    let gate = Arc::new(Gate::default());
    factory.0.lock().unwrap().block_drop = Some(gate.clone());
    let trace = Arc::new(WorkerTrace::default());
    let mut owner = start(&control, &scope, factory.clone(), trace.clone());
    assert!(control.frame(true));
    process_test::wait(|| trace.packets.load(Ordering::Acquire) == 1);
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
    assert!(!matches!(scope.phase(), Phase::Ended(_)));
    assert_eq!(trace.finished.load(Ordering::Acquire), 0);
    assert_eq!(trace.drops.load(Ordering::Acquire), 0);
    assert_eq!(factory.0.lock().unwrap().drops, 0);
    let other = process_test::room();
    let blocked = Arc::new(process_test::Control::default());
    assert!(matches!(
        blocked.original(&other.original(), Arc::new(process_test::Probe::default())),
        Err(Error::Busy)
    ));
    assert_eq!(blocked.factories.load(Ordering::Acquire), 0);
    gate.open();
    process_test::wait(|| owner.poll() == Phase::Ended(Ok(())));
    assert_eq!(scope.phase(), Phase::Ended(Ok(())));
    joined(&trace, &factory, 1);
    process_test::free();
}

#[test]
fn original_unqualified_first_picture_joins_without_codec_but_still_needs_sdk_stop_reply() {
    let _serial = process_test::SERIAL.lock().unwrap();
    process_test::free();
    let room = process_test::room();
    let scope = room.original();
    let control = Arc::new(process_test::Control::default());
    let factory = Factory::default();
    let trace = Arc::new(WorkerTrace::default());
    let mut owner = start(&control, &scope, factory.clone(), trace.clone());
    let mut pixels = Pixels::new();
    pixels.tags[1] = Tag::Srgb;
    let mut copied = false;
    control.cb().borrowed(0, false, |video| {
        video.copy_original(|| Ok((meta(0, Orientation::Exif(1), Instant::now()), pixels)))?;
        copied = true;
        Ok(())
    });
    assert!(copied);
    process_test::wait(|| {
        owner.poll();
        control.stop_pending() && trace.drops.load(Ordering::Acquire) == 1
    });
    joined(&trace, &factory, 0);
    assert!(process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert_eq!(control.drops.load(Ordering::Acquire), 0);
    assert!(!matches!(scope.phase(), Phase::Ended(_)));
    control.stop_ack();
    process_test::wait(|| owner.poll() == Phase::Ended(Err(Error::Format)));
    assert_eq!(scope.phase(), Phase::Ended(Err(Error::Format)));
    process_test::free();
}
