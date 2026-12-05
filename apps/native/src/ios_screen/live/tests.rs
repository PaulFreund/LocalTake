//! Owned synthetic NV12 + real common pool/converter/Apple codec/driver. These
//! tests prove no ReplayKit, VideoToolbox, actual device or room integration.
use super::*;
use crate::ios_screen::{
    Backend, Callbacks, Consent, Owner, Phase,
    frames::{
        self, Key, Tag, Time as NativeTime,
        pixels::{Info, Pixel},
    },
};
use crate::video_encoder::macos::ios_screen::fixture::{Factory as TestFactory, Gate};
use localtake_native_core::Lifecycle;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
const RAW: Plan = Plan {
    width: 16,
    height: 32,
};
fn settings(exif: u8) -> Settings {
    let portrait = exif <= 4;
    Settings {
        width: if portrait { 16 } else { 32 },
        height: if portrait { 32 } else { 16 },
        rate_num: 10,
        rate_den: 1,
        bitrate: 750_000,
    }
}
struct BackendFake(Arc<Mutex<Option<Callbacks>>>);
impl Backend for BackendFake {
    fn start(&mut self, c: Callbacks) -> Result<()> {
        *self.0.lock().unwrap() = Some(c);
        Ok(())
    }
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self, c: Callbacks) {
        c.stopped(Ok(()));
    }
}
struct Rig {
    owner: Owner<BackendFake>,
    callback: Callbacks,
    pool: Arc<frames::Pool>,
    frames: Option<Frames>,
    lifecycle: Lifecycle,
}
impl Rig {
    fn new(fps: Option<u32>) -> Self {
        let lifecycle = Lifecycle::default();
        let slot = Arc::new(Mutex::new(None));
        let mut owner = Owner::start(
            Consent::app_screen(lifecycle.clone()).unwrap(),
            Arc::new(AtomicBool::new(false)),
            BackendFake(slot.clone()),
            Arc::new(|| {}),
        )
        .unwrap();
        let callback = slot.lock().unwrap().clone().unwrap();
        callback.started(Ok(()));
        assert_eq!(owner.poll(), Phase::Running);
        let pool = match fps {
            Some(fps) => frames::Pool::live(RAW, fps).unwrap(),
            None => frames::Pool::new(RAW).unwrap(),
        };
        let frames = Some(Frames::bind(pool.clone(), owner.shared.clone()));
        Self {
            owner,
            callback,
            pool,
            frames,
            lifecycle,
        }
    }
    fn submit(&self, number: i64, received: Instant, exif: u8, pixel: &Pixels) -> bool {
        let meta = Meta {
            pts: NativeTime {
                value: 8_000_000_000_000 + number,
                scale: 1_000_000,
                flags: 1,
                epoch: 0,
            },
            duration: NativeTime::default(),
            received,
            orientation: Orientation::Exif(exif),
        };
        let mut copied = false;
        assert!(self.callback.sample(0, false, || {
            copied = self
                .pool
                .submit(meta, pixel, || self.owner.shared.active())?;
            Ok(())
        }));
        copied
    }
    fn frame(&self) -> Frame {
        self.frames.as_ref().unwrap().latest().unwrap().unwrap()
    }
    fn driver(&mut self, exif: u8, factory: TestFactory, origin: Instant) -> Driver<TestFactory> {
        Driver::new(self.frames.take().unwrap(), settings(exif), factory, origin).unwrap()
    }
}
impl Drop for Rig {
    fn drop(&mut self) {
        self.pool.close();
        self.owner.shared.close(None);
        assert!(matches!(self.owner.poll(), Phase::Ended(_)));
    }
}
struct Pixels {
    y: Vec<u8>,
    uv: Vec<u8>,
    tags: [Tag; 3],
    chroma: Chroma,
    calls: AtomicUsize,
}
impl Pixels {
    fn new() -> Self {
        let mut y = vec![0; RAW.width * RAW.height];
        for row in 0..RAW.height {
            for x in 0..RAW.width {
                y[row * RAW.width + x] = [30, 60, 90, 120]
                    [2 * usize::from(row >= RAW.height / 2) + usize::from(x >= RAW.width / 2)];
            }
        }
        let mut uv = vec![0; RAW.width * RAW.height / 2];
        for row in 0..RAW.height / 2 {
            for x in 0..RAW.width / 2 {
                let q = 2 * usize::from(row >= RAW.height / 4) + usize::from(x >= RAW.width / 4);
                uv[row * RAW.width + 2 * x..row * RAW.width + 2 * x + 2]
                    .copy_from_slice(&[100 + q as u8, 150 + q as u8]);
            }
        }
        Self {
            y,
            uv,
            tags: [Tag::Bt709; 3],
            chroma: Chroma::Center,
            calls: AtomicUsize::new(0),
        }
    }
}
// SAFETY: these immutable owned vectors outlive each lock and reported extent.
unsafe impl Pixel for Pixels {
    fn info(&self) -> Info {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Info {
            format: frames::VIDEO,
            width: RAW.width,
            height: RAW.height,
            planes: 2,
            y_width: RAW.width,
            y_height: RAW.height,
            uv_width: RAW.width / 2,
            uv_height: RAW.height / 2,
            y_stride: RAW.width,
            uv_stride: RAW.width,
            bytes: self.y.len() + self.uv.len(),
        }
    }
    fn lock(&self) -> Result<()> {
        Ok(())
    }
    fn unlock(&self) -> Result<()> {
        Ok(())
    }
    unsafe fn plane(&self, i: usize) -> *const u8 {
        if i == 0 {
            self.y.as_ptr()
        } else {
            self.uv.as_ptr()
        }
    }
    fn tag(&self, k: Key) -> Tag {
        self.tags[match k {
            Key::Primaries => 0,
            Key::Transfer => 1,
            Key::Matrix => 2,
        }]
    }
    fn chroma(&self) -> Chroma {
        self.chroma
    }
}
fn wait(mut predicate: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !predicate() {
        assert!(Instant::now() < end, "new synthetic worker deadline");
        std::thread::sleep(Duration::from_millis(1));
    }
}
#[test]
fn live_profile_is_explicit_portrait_cap_and_ceiling_period() {
    assert_eq!(period(settings(1)).unwrap(), Duration::from_millis(100));
    for fps in 1..=15 {
        let mut s = settings(6);
        s.rate_num = fps;
        let p = period(s).unwrap();
        assert!(p.as_micros() * u128::from(fps) >= 1_000_000);
    }
    for (num, den) in [(0, 1), (16, 1), (30, 1), (30, 2), (1, 0)] {
        let mut s = settings(1);
        s.rate_num = num;
        s.rate_den = den;
        assert!(period(s).is_err());
    }
    assert!(frames::Pool::live(RAW, 0).is_err());
    assert!(frames::Pool::live(RAW, 16).is_err());
}
#[test]
fn exif_output_to_input_matches_all_eight_independent_rectangular_goldens() {
    let input = [1, 2, 3, 4, 5, 6];
    for (exif, expected) in [
        (1, vec![1, 2, 3, 4, 5, 6]),
        (2, vec![3, 2, 1, 6, 5, 4]),
        (3, vec![6, 5, 4, 3, 2, 1]),
        (4, vec![4, 5, 6, 1, 2, 3]),
        (5, vec![1, 4, 2, 5, 3, 6]),
        (6, vec![4, 1, 5, 2, 6, 3]),
        (7, vec![6, 3, 5, 2, 4, 1]),
        (8, vec![3, 6, 2, 5, 1, 4]),
    ] {
        let (w, h) = if exif <= 4 { (3, 2) } else { (2, 3) };
        let mut actual = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = source_xy(exif, x, y, 3, 2);
                actual.push(input[sy * 3 + sx]);
            }
        }
        assert_eq!(actual, expected, "EXIF{exif}");
    }
}
#[test]
fn actual_owned_planes_apply_all_exif_operations_without_swapping_uv_components() {
    let expected = [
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
        let rig = Rig::new(None);
        let pixel = Pixels::new();
        let at = Instant::now();
        assert!(rig.submit(0, at, exif, &pixel));
        let frame = rig.frame();
        let source = frame.bytes().unwrap().to_vec();
        let mut converter = Converter::new(settings(exif)).unwrap();
        let allocation = converter.bytes.as_ptr();
        let picture = converter.convert(&frame).unwrap();
        let (w, h) = (
            picture.settings.width as usize,
            picture.settings.height as usize,
        );
        let base = w * h;
        for (i, (x, y)) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                picture.bytes[y * w + x],
                [30, 60, 90, 120][expected[exif as usize - 1][i]]
            );
        }
        for (i, (x, y)) in [
            (0, 0),
            (w / 2 - 1, 0),
            (0, h / 2 - 1),
            (w / 2 - 1, h / 2 - 1),
        ]
        .into_iter()
        .enumerate()
        {
            let q = expected[exif as usize - 1][i] as u8;
            assert_eq!(
                &picture.bytes[base + y * w + 2 * x..base + y * w + 2 * x + 2],
                &[100 + q, 150 + q]
            );
        }
        assert_eq!(picture.bytes.as_ptr(), allocation);
        assert_ne!(picture.bytes.as_ptr(), frame.bytes().unwrap().as_ptr());
        assert_eq!(frame.bytes().unwrap(), source);
        drop(picture);
        assert_eq!(
            converter.convert(&frame).unwrap().bytes.as_ptr(),
            allocation
        );
    }
}
#[test]
fn unknown_or_changed_input_never_reuses_a_previously_qualified_picture() {
    for bad in 0..5 {
        let mut rig = Rig::new(None);
        let origin = Instant::now();
        let mut pixel = Pixels::new();
        if bad == 0 {
            pixel.tags[1] = Tag::Srgb;
        }
        if bad == 1 {
            pixel.tags[0] = Tag::Unknown;
        }
        if bad == 2 {
            pixel.chroma = Chroma::Unknown;
        }
        let factory = TestFactory::default();
        let mut driver = rig.driver(1, factory.clone(), origin);
        let mut sent = 0;
        assert!(rig.submit(
            1,
            origin,
            if bad == 3 {
                0
            } else if bad == 4 {
                6
            } else {
                1
            },
            &pixel
        ));
        assert_eq!(
            driver.tick(origin, &mut |_| {
                sent += 1;
                Ok(())
            }),
            Err(Error::Format)
        );
        assert_eq!(sent, 0);
        assert_eq!(factory.0.lock().unwrap().creates, 0);
        assert_eq!(driver.tick(origin, &mut |_| Ok(())), Err(Error::State));
    }
}
#[test]
fn callback_copy_cadence_skips_before_pixel_info_and_reuses_only_latest() {
    let rig = Rig::new(Some(10));
    let pixel = Pixels::new();
    let origin = Instant::now();
    let mut copied = 0;
    for n in 0..=100 {
        copied += usize::from(rig.submit(n, origin + Duration::from_millis(n as u64), 1, &pixel));
    }
    assert_eq!(copied, 2);
    assert_eq!(pixel.calls.load(Ordering::SeqCst), 2);
    let frame = rig.frame();
    assert_eq!(frame.sequence(), 2);
    assert_eq!(frame.meta().pts.value, 8_000_000_000_100);
    assert_eq!(frame.chroma(), Chroma::Center);
}
#[test]
fn driver_bounds_send_rate_and_keeps_native_pts_separate_from_live_intervals() {
    let mut rig = Rig::new(Some(10));
    let origin = Instant::now();
    let pixel = Pixels::new();
    let factory = TestFactory::default();
    let mut driver = rig.driver(1, factory.clone(), origin);
    let mut output = Vec::new();
    for n in 0..=500 {
        rig.submit(
            n * 1000,
            origin + Duration::from_millis(n as u64),
            1,
            &pixel,
        );
        driver
            .tick(origin + Duration::from_millis(n as u64), &mut |o| {
                output.push((
                    o.epoch,
                    o.packet.timestamp_us,
                    o.packet.duration_us,
                    o.packet.key,
                    o.source.pts,
                    o.source.received,
                    o.source_sequence,
                    o.description.to_vec(),
                ));
                Ok(())
            })
            .unwrap();
    }
    assert_eq!(output.len(), 6);
    assert_eq!(pixel.calls.load(Ordering::SeqCst), 6);
    for (i, o) in output.iter().enumerate() {
        assert_eq!((o.0, o.1, o.2), (1, i as u64 * 100_000, 100_000));
        assert_eq!(o.4.value, 8_000_000_000_000 + i as i64 * 100_000);
        assert_eq!(o.5, origin + Duration::from_millis(i as u64 * 100));
        assert_eq!(o.6, i as u64 + 1);
        assert!(!o.7.is_empty());
    }
    assert!(output[0].3);
    assert_eq!(factory.0.lock().unwrap().creates, 1);
}
#[test]
fn live_ios_screen_applies_recovery_on_the_next_picture_of_its_current_epoch() {
    let mut rig = Rig::new(None);
    let origin = Instant::now();
    let pixel = Pixels::new();
    let mut driver = rig.driver(1, TestFactory::default(), origin);
    let mut outputs = Vec::new();
    let mut sink = |out: Output<'_>| {
        outputs.push((out.epoch, out.packet.key));
        Ok(())
    };
    for (ms, request) in [(0, false), (100, false), (200, true), (350, true)] {
        let at = origin + Duration::from_millis(ms);
        assert!(rig.submit(ms as i64 * 1000, at, 1, &pixel));
        assert!(driver.tick_with_recovery(at, || {
            assert_ne!(ms, 0, "fresh encoder must start with its own IDR");
            request
        }, &mut sink).unwrap());
    }
    assert_eq!(outputs, [(1, true), (1, false), (1, true), (1, true)]);
}
#[test]
fn static_hold_expires_without_inventing_frames_and_next_picture_starts_keyed_epoch() {
    let mut rig = Rig::new(None);
    let origin = Instant::now();
    let pixel = Pixels::new();
    let factory = TestFactory::default();
    let mut driver = rig.driver(1, factory.clone(), origin);
    assert!(rig.submit(0, origin, 1, &pixel));
    let mut outputs = Vec::new();
    let mut sink = |o: Output<'_>| {
        outputs.push((
            o.epoch,
            o.packet.timestamp_us,
            o.packet.key,
            o.source_sequence,
        ));
        Ok(())
    };
    for ms in (0..=500).step_by(100) {
        assert!(
            driver
                .tick(origin + Duration::from_millis(ms), &mut sink)
                .unwrap()
        );
    }
    assert!(
        !driver
            .tick(origin + Duration::from_millis(600), &mut sink)
            .unwrap()
    );
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    assert!(rig.submit(2_000_000, origin + Duration::from_secs(2), 1, &pixel));
    assert!(
        driver
            .tick(origin + Duration::from_secs(2), &mut sink)
            .unwrap()
    );
    drop(sink);
    assert_eq!(outputs.len(), 7);
    assert_eq!(outputs[6], (2, 2_000_000, true, 2));
    assert_eq!(factory.0.lock().unwrap().creates, 2);
}
#[test]
fn delayed_tick_never_bursts_and_restarts_with_explicit_epoch() {
    let mut rig = Rig::new(None);
    let origin = Instant::now();
    let pixel = Pixels::new();
    let mut driver = rig.driver(1, TestFactory::default(), origin);
    assert!(rig.submit(0, origin, 1, &pixel));
    let mut outputs = Vec::new();
    let mut sink = |o: Output<'_>| {
        outputs.push((o.epoch, o.packet.timestamp_us, o.packet.key));
        Ok(())
    };
    assert!(driver.tick(origin, &mut sink).unwrap());
    assert!(rig.submit(350_000, origin + Duration::from_millis(350), 1, &pixel));
    assert!(
        driver
            .tick(origin + Duration::from_millis(350), &mut sink)
            .unwrap()
    );
    assert!(
        !driver
            .tick(origin + Duration::from_millis(351), &mut sink)
            .unwrap()
    );
    assert!(
        !driver
            .tick(origin + Duration::from_millis(449), &mut sink)
            .unwrap()
    );
    assert!(
        driver
            .tick(origin + Duration::from_millis(450), &mut sink)
            .unwrap()
    );
    drop(sink);
    assert_eq!(
        outputs,
        vec![(1, 0, true), (2, 350_000, true), (2, 450_000, false)]
    );
}
#[test]
fn fresh_unsupported_metadata_closes_before_resending_the_previous_image() {
    let mut rig = Rig::new(None);
    let origin = Instant::now();
    let mut pixel = Pixels::new();
    let mut driver = rig.driver(1, TestFactory::default(), origin);
    let mut sent = 0;
    assert!(rig.submit(0, origin, 1, &pixel));
    driver
        .tick(origin, &mut |_| {
            sent += 1;
            Ok(())
        })
        .unwrap();
    pixel.chroma = Chroma::Unknown;
    assert!(rig.submit(1, origin + Duration::from_millis(1), 1, &pixel));
    assert_eq!(
        driver.tick(origin + Duration::from_millis(1), &mut |_| {
            sent += 1;
            Ok(())
        }),
        Err(Error::Format)
    );
    assert_eq!(sent, 1);
}
#[test]
fn sink_codec_and_actual_sps_failures_latch_and_retire_the_source() {
    for mode in 0..3 {
        let mut rig = Rig::new(None);
        let origin = Instant::now();
        let pixel = Pixels::new();
        let factory = TestFactory::default();
        if mode == 1 {
            factory.0.lock().unwrap().fail = true;
        }
        if mode == 2 {
            factory.0.lock().unwrap().bad_sps = true;
        }
        let mut driver = rig.driver(1, factory.clone(), origin);
        assert!(rig.submit(0, origin, 1, &pixel));
        let mut sent = 0;
        assert!(
            driver
                .tick(origin, &mut |_| {
                    sent += 1;
                    Err(video_encoder::Error::Sink)
                })
                .is_err()
        );
        assert_eq!(sent, usize::from(mode == 0));
        assert_eq!(factory.0.lock().unwrap().drops, 1);
        assert!(!rig.owner.shared.active());
        assert_eq!(
            driver.tick(origin + Duration::from_millis(100), &mut |_| Ok(())),
            Err(Error::State)
        );
    }
}
#[test]
fn backward_worker_time_and_future_arrival_are_rejected_without_clock_anchoring() {
    for future in [false, true] {
        let mut rig = Rig::new(None);
        let origin = Instant::now();
        let pixel = Pixels::new();
        let mut driver = rig.driver(1, TestFactory::default(), origin);
        let arrival = if future {
            origin + Duration::from_millis(1)
        } else {
            origin
        };
        assert!(rig.submit(0, arrival, 1, &pixel));
        if future {
            assert_eq!(driver.tick(origin, &mut |_| Ok(())), Err(Error::Time));
        } else {
            driver.tick(origin, &mut |_| Ok(())).unwrap();
            assert_eq!(
                driver.tick(origin - Duration::from_nanos(1), &mut |_| Ok(())),
                Err(Error::Time)
            );
        }
    }
}
#[test]
fn short_lifecycle_generation_change_suppresses_held_pixels_and_retires_codec() {
    let mut rig = Rig::new(None);
    let origin = Instant::now();
    let pixel = Pixels::new();
    let factory = TestFactory::default();
    let mut driver = rig.driver(1, factory.clone(), origin);
    assert!(rig.submit(0, origin, 1, &pixel));
    let mut sent = 0;
    driver
        .tick(origin, &mut |_| {
            sent += 1;
            Ok(())
        })
        .unwrap();
    rig.lifecycle.suspend();
    rig.lifecycle.resume();
    assert!(
        driver
            .tick(origin + Duration::from_millis(100), &mut |_| {
                sent += 1;
                Ok(())
            })
            .is_err()
    );
    assert_eq!(sent, 1);
    assert_eq!(factory.0.lock().unwrap().drops, 1);
}
#[test]
fn worker_closes_admission_before_a_held_encode_returns_and_joins_real_destructor() {
    let mut rig = Rig::new(None);
    let pixel = Pixels::new();
    let factory = TestFactory::default();
    let encode = Arc::new(Gate::default());
    let destroy = Arc::new(Gate::default());
    factory.0.lock().unwrap().block_encode = Some(encode.clone());
    factory.0.lock().unwrap().block_drop = Some(destroy.clone());
    assert!(rig.submit(0, Instant::now(), 1, &pixel));
    let sent = Arc::new(AtomicUsize::new(0));
    let count = sent.clone();
    let worker = worker::Worker::spawn(
        rig.frames.take().unwrap(),
        settings(1),
        factory.clone(),
        move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(())
        },
    )
    .unwrap();
    wait(|| encode.entered());
    worker.request_close();
    assert!(!rig.owner.shared.active());
    let joined = Arc::new(AtomicBool::new(false));
    let done = joined.clone();
    let join = std::thread::spawn(move || {
        let mut worker = worker;
        let result = worker.close();
        done.store(true, Ordering::SeqCst);
        result
    });
    assert!(!joined.load(Ordering::SeqCst));
    encode.open();
    wait(|| destroy.entered());
    assert!(!joined.load(Ordering::SeqCst));
    assert_eq!(sent.load(Ordering::SeqCst), 0);
    assert_eq!(factory.0.lock().unwrap().drops, 0);
    destroy.open();
    assert!(join.join().unwrap().is_err());
    assert!(joined.load(Ordering::SeqCst));
    let trace = factory.0.lock().unwrap();
    assert_eq!(trace.drops, 1);
    assert!(trace.threads.iter().all(|id| *id == trace.threads[0]));
    assert_ne!(trace.threads[0], std::thread::current().id());
}

#[test]
fn worker_rechecks_actual_delivery_age_after_a_blocked_encoder_returns() {
    let mut rig = Rig::new(None);
    let pixel = Pixels::new();
    let factory = TestFactory::default();
    let encode = Arc::new(Gate::default());
    factory.0.lock().unwrap().block_encode = Some(encode.clone());
    let received = Instant::now();
    assert!(rig.submit(0, received, 1, &pixel));
    let sent = Arc::new(AtomicUsize::new(0));
    let count = sent.clone();
    let mut worker = worker::Worker::spawn(
        rig.frames.take().unwrap(),
        settings(1),
        factory.clone(),
        move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(())
        },
    )
    .unwrap();
    wait(|| encode.entered());
    wait(|| Instant::now().duration_since(received) > MAX_AGE);
    encode.open();
    wait(|| factory.0.lock().unwrap().drops == 1);
    assert!(worker.close().is_err());
    assert_eq!(sent.load(Ordering::SeqCst), 0);
    assert!(!rig.owner.shared.active());
}
