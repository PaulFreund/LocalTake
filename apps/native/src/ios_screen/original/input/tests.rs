//! Actual core Prepared/Started/StoppedTake objects, synthetic room clock,
//! planes/SDK/codec. Explicit presentation tests are not acquisition mapping.
use super::*;
use crate::ios_screen::{
    Phase,
    frames::{
        self, Chroma, Key, Meta, Orientation, Plan, Tag, Time as NativeTime,
        ordered::Port,
        pixels::{Info, Pixel},
    },
    original::{owner::Owner, scope::Scope, worker::Consumer},
    process,
    process::fixture as process_test,
};
use crate::video_encoder::macos::ios_screen::original::{
    Encoder,
    fixture::{Factory, Fake, Gate},
};
use localtake_native_core::{Lifecycle, SessionClock};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread::{self, ThreadId},
    time::Instant,
};

const RAW: Plan = Plan {
    width: 16,
    height: 32,
};
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 32,
        rate_num: 30_000,
        rate_den: 1001,
        bitrate: 750_000,
    }
}
fn plans() -> (SessionClock, PreparedTake, StartedTake, StoppedTake) {
    crate::media_take::tests::plans()
}
fn source(prepared: PreparedTake, port: &Arc<Port>) -> Input {
    Input::new(prepared, settings(), port.source()).unwrap()
}
struct Pixels([u8; 768]);
// SAFETY: immutable owned packed planes outlive the synchronous read lock.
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
fn frame(port: &Arc<Port>, n: i64, received: Instant) -> Frame {
    assert_eq!(
        port.submit(
            Meta {
                pts: NativeTime {
                    value: 8_000_000_000_000 + n * 1001,
                    scale: 30_000,
                    flags: 1,
                    epoch: 0
                },
                duration: NativeTime {
                    value: 1001,
                    scale: 30_000,
                    flags: 1,
                    epoch: 0
                },
                received,
                orientation: Orientation::Exif(1)
            },
            &Pixels([64; 768])
        ),
        Ok(true)
    );
    port.take().unwrap()
}
fn time(start: &StartedTake, duration_us: u32) -> Time {
    Time {
        timestamp_us: micros(start.local_start_ms()).unwrap(),
        duration_us,
    }
}

#[test]
fn weak_source_identity_rejects_lookalike_port_ordinals_before_more_codec_input() {
    let (_clock, prepared, start, _stop) = plans();
    let port = Port::new(RAW).unwrap();
    let other = Port::new(RAW).unwrap();
    let received = Instant::now();
    let mut input = source(prepared, &port);
    input.start(start.clone()).unwrap();
    assert_eq!(Arc::strong_count(&port), 1); // The input's source token is weak.
    let original = frame(&port, 0, received);
    let lookalike = frame(&other, 0, received);
    assert_eq!(original.bytes(), lookalike.bytes());
    assert_eq!(original.meta().pts, lookalike.meta().pts);
    assert_eq!(original.sequence(), lookalike.sequence());
    let factory = Factory::default();
    let mut codec = factory.create(settings()).unwrap();
    codec.prime().unwrap();
    let sample = input.frame(&original, time(&start, 33_367)).unwrap();
    codec
        .push(sample.picture(), sample.time(), &mut |_| Ok(()))
        .unwrap();
    drop(sample);
    drop(original);
    drop(lookalike);
    let wrong = frame(&other, 1, received);
    let before = factory.0.lock().unwrap().inputs.len();
    let next = Time {
        timestamp_us: micros(start.local_start_ms()).unwrap() + 33_367,
        duration_us: 33_366,
    };
    assert!(matches!(input.frame(&wrong, next), Err(Error::State)));
    let right = frame(&port, 1, received);
    assert!(matches!(input.frame(&right, next), Err(Error::State))); // No recovery after provenance fault.
    assert_eq!(factory.0.lock().unwrap().inputs.len(), before);
    drop(right);
    drop(wrong);
    port.stop();
    other.stop();
    assert_eq!(port.completion(), Ok(true));
    assert_eq!(other.completion(), Ok(true));
    codec.finish(&mut |_| Ok(())).unwrap();
    let weak = Arc::downgrade(&port);
    drop(port);
    assert!(weak.upgrade().is_none());
    drop(input);
}

#[test]
fn actual_preparation_token_and_started_instance_are_required_for_start_and_stop() {
    let (clock, prepared, wire) = crate::media_take::tests::prepared_plan();
    let another = clock
        .prepare_take(prepared.room_id(), prepared.participant_id(), wire.clone())
        .unwrap();
    assert_ne!(prepared.token(), another.token());
    assert_eq!(prepared.recording_id(), another.recording_id());
    let (start, stop) = crate::media_take::tests::start_plan(&clock, &prepared, wire.clone());
    let (other_start, other_stop) =
        crate::media_take::tests::start_plan(&clock, &another, wire.clone());
    for wrong in [other_start, crate::media_take::tests::plans().2] {
        let port = Port::new(RAW).unwrap();
        let mut input = source(prepared.clone(), &port);
        assert_eq!(input.start(wrong), Err(Error::State));
        assert_eq!(input.start(start.clone()), Err(Error::State));
        port.stop();
    }
    let port = Port::new(RAW).unwrap();
    let mut input = source(prepared.clone(), &port);
    input.start(start.clone()).unwrap();
    assert_eq!(input.start(start.clone()), Err(Error::State));
    assert!(matches!(input.stop(&stop), Err(Error::State)));
    port.stop();
    let mut changed = wire;
    changed.phase = "recording".into();
    changed.ready.push(prepared.participant_id());
    changed.start_at = Some(start.server_start_ms() + 100.);
    let changed_start = prepared.start(&changed, &clock).unwrap();
    let changed_stop = changed_start
        .stop(
            prepared.recording_id(),
            changed_start.server_start_ms() + 3000.,
            &clock,
        )
        .unwrap();
    for wrong in [&other_stop, &changed_stop] {
        let port = Port::new(RAW).unwrap();
        let mut input = source(prepared.clone(), &port);
        input.start(start.clone()).unwrap();
        assert!(matches!(input.stop(wrong), Err(Error::State)));
        port.stop();
    }
}

#[test]
fn explicit_window_drains_after_stop_without_rewriting_raw_meta_and_rejects_interval_faults() {
    let (_clock, prepared, start, stop) = plans();
    let port = Port::new(RAW).unwrap();
    let received = Instant::now();
    let mut input = source(prepared.clone(), &port);
    input.start(start.clone()).unwrap();
    let first = micros(start.local_start_ms()).unwrap();
    let end = micros(stop.local_stop_ms()).unwrap();
    let mut at = first;
    for n in 0..4 {
        let frame = frame(&port, n, received);
        if n == 3 {
            port.stop();
        }
        let duration_us = if n == 3 {
            (end - at).try_into().unwrap()
        } else {
            750_000
        };
        let proposed = Time {
            timestamp_us: at,
            duration_us,
        };
        let sample = input.frame(&frame, proposed).unwrap();
        assert_eq!(sample.time(), proposed);
        assert_eq!(sample.prepared().token(), prepared.token());
        assert_eq!(sample.picture().source_sequence(), n as u64 + 1);
        let meta = sample.picture().source_meta();
        assert_eq!(meta.pts, frame.meta().pts);
        assert_eq!(meta.duration, frame.meta().duration);
        assert_eq!(meta.received, received);
        assert_eq!(meta.orientation, Orientation::Exif(1));
        at += u64::from(duration_us);
    }
    assert_eq!(port.completion(), Ok(true));
    let prefix = input.stop(&stop).unwrap();
    assert_eq!(prefix.prepared.token(), prepared.token());
    assert_eq!(prefix.frames, 4);
    assert_eq!(prefix.end_us, end);
    assert!(matches!(input.stop(&stop), Err(Error::State)));
    // Checked explicit presentation is not a ReplayKit clock or durable store result.
    for case in 0..8 {
        let port = Port::new(RAW).unwrap();
        let mut input = source(prepared.clone(), &port);
        if case != 0 {
            input.start(start.clone()).unwrap();
        }
        let frame = frame(&port, 0, received);
        let mut proposed = time(&start, 33_367);
        match case {
            1 => proposed.timestamp_us += 1,
            2 => proposed.timestamp_us -= 1,
            3 => proposed.duration_us = 0,
            4 => proposed.duration_us = 1_000_001,
            5 => proposed.timestamp_us = MAX_TIME,
            6 | 7 => {
                drop(input.frame(&frame, proposed).unwrap());
                proposed.timestamp_us += if case == 6 { 33_366 } else { 33_368 };
            }
            _ => {}
        }
        assert!(input.frame(&frame, proposed).is_err());
        assert!(input.frame(&frame, time(&start, 33_367)).is_err());
        drop(frame);
        port.stop();
        assert_eq!(port.completion(), Ok(true));
    }
    let port = Port::new(RAW).unwrap();
    let mut empty = source(prepared, &port);
    empty.start(start).unwrap();
    assert!(matches!(empty.stop(&stop), Err(Error::Time)));
    port.stop();
}

#[derive(Default)]
struct Trace {
    threads: Mutex<Vec<ThreadId>>,
    frames: AtomicUsize,
    finished: AtomicUsize,
    dropped: AtomicUsize,
    prefix: Mutex<Option<(uuid::Uuid, u64, u64)>>,
}
struct BoundConsumer {
    input: Input,
    start: StartedTake,
    stop: StoppedTake,
    factory: Factory,
    codec: Option<Encoder<Fake>>,
    trace: Arc<Trace>,
}
impl Consumer for BoundConsumer {
    fn frame(&mut self, frame: &Frame) -> Result<()> {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        self.trace.frames.fetch_add(1, Ordering::AcqRel);
        let at = micros(self.start.local_start_ms())?;
        let end = micros(self.stop.local_stop_ms())?;
        let sample = self.input.frame(
            frame,
            Time {
                timestamp_us: at,
                duration_us: (end - at).try_into().unwrap(),
            },
        )?;
        assert_eq!(sample.prepared().token(), self.start.prepared().token());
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
            .push(sample.picture(), sample.time(), &mut |_| Ok(()))
            .map_err(|_| Error::Platform)
    }
    fn finish(&mut self, input: Result<()>) -> Result<()> {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        if input.is_ok() {
            let prefix = self.input.stop(&self.stop)?;
            *self.trace.prefix.lock().unwrap() =
                Some((prefix.prepared.token(), prefix.frames, prefix.end_us));
        }
        if let Some(codec) = &mut self.codec {
            codec.finish(&mut |_| Ok(())).map_err(|_| Error::Platform)?;
        }
        self.trace.finished.fetch_add(1, Ordering::AcqRel);
        input
    }
}
impl Drop for BoundConsumer {
    fn drop(&mut self) {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        self.trace.dropped.fetch_add(1, Ordering::AcqRel);
    }
}
fn scope(origin: Instant) -> Scope {
    Scope::new(origin, Lifecycle::default())
}
fn short_plan() -> (PreparedTake, StartedTake, StoppedTake) {
    let (clock, prepared, start, _) = plans();
    let stop = start
        .stop(
            prepared.recording_id(),
            start.server_start_ms() + 100.,
            &clock,
        )
        .unwrap();
    (prepared, start, stop)
}
fn create(
    input: Input,
    start: StartedTake,
    stop: StoppedTake,
    started: bool,
    factory: Factory,
    trace: Arc<Trace>,
) -> Result<BoundConsumer> {
    assert_eq!(input.prepared().token(), start.prepared().token());
    trace.threads.lock().unwrap().push(thread::current().id());
    let mut input = input;
    if started {
        input.start(start.clone())?;
    }
    Ok(BoundConsumer {
        input,
        start,
        stop,
        factory,
        codec: None,
        trace,
    })
}
fn joined(trace: &Trace, factory: &Factory, codecs: usize) {
    assert_eq!(trace.frames.load(Ordering::Acquire), 1);
    assert_eq!(trace.finished.load(Ordering::Acquire), 1);
    assert_eq!(trace.dropped.load(Ordering::Acquire), 1);
    let ids = trace.threads.lock().unwrap();
    assert_ne!(ids[0], thread::current().id());
    assert!(ids.iter().all(|id| *id == ids[0]));
    let codec = factory.0.lock().unwrap();
    assert_eq!(codec.creates, codecs);
    assert_eq!(codec.drops, codecs);
    assert!(codec.threads.iter().all(|id| *id == ids[0]));
}

#[test]
fn take_preflight_rejects_another_room_origin_or_profile_before_reservation_or_factories() {
    let _serial = process_test::SERIAL.lock().unwrap();
    process_test::free();
    let (prepared, start, stop) = short_plan();
    for wrong_origin in [true, false] {
        let scope = scope(if wrong_origin {
            Instant::now()
        } else {
            prepared.origin()
        });
        let control = Arc::new(process_test::Control::default());
        let backend = control.clone();
        let mut profile = settings();
        if !wrong_origin {
            profile.rate_num = 0;
        }
        let factory = Factory::default();
        let trace = Arc::new(Trace::default());
        let seen = trace.clone();
        let s = start.clone();
        let e = stop.clone();
        let result = Owner::start_take_in_process(
            &scope,
            RAW,
            &prepared,
            profile,
            move |permit| backend.backend(permit),
            Arc::new(|| {}),
            move |input| create(input, s, e, true, factory, seen),
        );
        assert!(matches!(result, Err(Error::State | Error::Format)));
        assert!(scope.available());
        assert_eq!(control.factories.load(Ordering::Acquire), 0);
        assert_eq!(control.opens.load(Ordering::Acquire), 0);
        assert!(trace.threads.lock().unwrap().is_empty());
        process_test::free();
    }
}

#[test]
fn actual_take_bound_consumer_keeps_weak_port_provenance_and_gate_through_codec_destructor_join() {
    let _serial = process_test::SERIAL.lock().unwrap();
    process_test::free();
    let (prepared, start, stop) = short_plan();
    let scope = scope(prepared.origin());
    let control = Arc::new(process_test::Control::default());
    let backend = control.clone();
    let factory = Factory::default();
    let gate = Arc::new(Gate::default());
    factory.0.lock().unwrap().block_drop = Some(gate.clone());
    let trace = Arc::new(Trace::default());
    let f = factory.clone();
    let t = trace.clone();
    let s = start.clone();
    let e = stop.clone();
    let mut owner = Owner::start_take_in_process(
        &scope,
        RAW,
        &prepared,
        settings(),
        move |permit| backend.backend(permit),
        Arc::new(|| {}),
        move |input| create(input, s, e, true, f, t),
    )
    .unwrap();
    control.frame(true);
    process_test::wait(|| factory.0.lock().unwrap().inputs.len() == 2);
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
    assert_eq!(
        *trace.prefix.lock().unwrap(),
        Some((prepared.token(), 1, micros(stop.local_stop_ms()).unwrap()))
    );
    assert_eq!(trace.finished.load(Ordering::Acquire), 0);
    assert_eq!(trace.dropped.load(Ordering::Acquire), 0);
    let other = Scope::new(prepared.origin(), Lifecycle::default());
    let blocked = Arc::new(process_test::Control::default());
    let b = blocked.clone();
    let f = Factory::default();
    let t = Arc::new(Trace::default());
    let s = start;
    let e = stop;
    assert!(matches!(
        Owner::start_take_in_process(
            &other,
            RAW,
            &prepared,
            settings(),
            move |permit| b.backend(permit),
            Arc::new(|| {}),
            move |input| create(input, s, e, true, f, t)
        ),
        Err(Error::Busy)
    ));
    assert_eq!(blocked.factories.load(Ordering::Acquire), 0);
    gate.open();
    process_test::wait(|| owner.poll() == Phase::Ended(Ok(())));
    joined(&trace, &factory, 1);
    process_test::free();
}

#[test]
fn actual_take_input_before_started_plan_fails_without_codec_and_waits_for_sdk_ack() {
    let _serial = process_test::SERIAL.lock().unwrap();
    process_test::free();
    let (prepared, start, stop) = short_plan();
    let scope = scope(prepared.origin());
    let control = Arc::new(process_test::Control::default());
    let backend = control.clone();
    let factory = Factory::default();
    let trace = Arc::new(Trace::default());
    let f = factory.clone();
    let t = trace.clone();
    let mut owner = Owner::start_take_in_process(
        &scope,
        RAW,
        &prepared,
        settings(),
        move |permit| backend.backend(permit),
        Arc::new(|| {}),
        move |input| create(input, start, stop, false, f, t),
    )
    .unwrap();
    control.frame(true);
    process_test::wait(|| {
        owner.poll();
        control.stop_pending() && trace.dropped.load(Ordering::Acquire) == 1
    });
    assert!(process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert!(!scope.ended());
    assert_eq!(control.drops.load(Ordering::Acquire), 0);
    assert!(trace.prefix.lock().unwrap().is_none());
    control.stop_ack();
    process_test::wait(|| owner.poll() == Phase::Ended(Err(Error::State)));
    joined(&trace, &factory, 0);
    process_test::free();
}
