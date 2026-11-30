use super::*;
use crate::ios_screen::{
    Phase,
    frames::{
        self, Chroma, Key, Meta, Orientation, Plan, Tag, Time as NativeTime,
        ordered::Port,
        pixels::{Info as PixelInfo, Pixel},
    },
    original::{owner::Owner, scope::Scope, worker::Consumer},
    process::{self, fixture as sdk},
};
use crate::video_encoder::macos::ios_screen::original::fixture::{Factory, Fake, Gate};
use localtake_native_core::Lifecycle;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread::{self, ThreadId},
    time::{Duration, Instant},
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
fn us(ms: f64) -> u64 {
    (ms * 1000.).round() as u64
}
struct Pixels([u8; 768]);
// SAFETY: Immutable owned packed NV12 planes live through each read-only lock.
unsafe impl Pixel for Pixels {
    fn info(&self) -> PixelInfo {
        PixelInfo {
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
fn frame(port: &Arc<Port>, n: i64) -> Frame {
    let meta = Meta {
        pts: NativeTime {
            value: 9_007_199_254_741_115 + n * 1001,
            scale: 1_000_003,
            flags: 1,
            epoch: 0,
        },
        duration: NativeTime::default(),
        received: Instant::now(),
        orientation: Orientation::Exif(1),
    };
    assert_eq!(port.submit(meta, &Pixels([64; 768])), Ok(true));
    port.take().unwrap()
}
fn draft(prepared: &PreparedTake, start: &StartedTake) -> (Draft<Fake>, Arc<Port>, Factory) {
    let port = Port::new(RAW).unwrap();
    let input = Input::new(prepared.clone(), settings(), port.source()).unwrap();
    let factory = Factory::default();
    (
        Draft::new(input, start.clone(), factory.create(settings()).unwrap()).unwrap(),
        port,
        factory,
    )
}
fn time(start: &StartedTake, n: u64, duration: u32) -> Time {
    Time {
        timestamp_us: us(start.local_start_ms()) + n,
        duration_us: duration,
    }
}
// Independent length-delimited AVC/SEI reader, never the metadata writer.
fn facts(packet: &Packet) -> Vec<u8> {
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
    assert_eq!(
        nals[1],
        if packet.key {
            &[0x65, 0x80][..]
        } else {
            &[0x41, 0x80][..]
        }
    );
    let encoded = &nals[0][1..];
    let mut rbsp = Vec::new();
    for i in 0..encoded.len() {
        if i >= 2 && encoded[i] == 3 && encoded[i - 2..i] == [0, 0] {
            assert!(encoded[i + 1] <= 3);
            continue;
        }
        rbsp.push(encoded[i]);
    }
    assert_eq!(&rbsp[..2], &[5, 229]);
    assert_eq!(rbsp.len(), 232);
    assert_eq!(rbsp[231], 0x80);
    let p = rbsp[2..231].to_vec();
    assert_eq!(
        &p[..16],
        Uuid::parse_str("4e28eb93-6949-4024-ac9b-452e60dd2e15")
            .unwrap()
            .as_bytes()
    );
    assert_eq!(&p[16..18], &[1, 0]);
    p
}
fn get64(p: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(p[at..at + 8].try_into().unwrap())
}

#[test]
fn owned_idr_segments_preserve_exact_packet_facts_config_and_identity_after_input_port_drop() {
    let (clock, prepared, start, _) = crate::media_take::tests::plans();
    let stop = start
        .stop(
            prepared.recording_id(),
            start.server_start_ms() + 3600.,
            &clock,
        )
        .unwrap();
    let (mut draft, port, factory) = draft(&prepared, &start);
    let weak = Arc::downgrade(&port);
    let mut output = Vec::new();
    for n in 0..36 {
        let f = frame(&port, n);
        draft
            .frame(&f, time(&start, n as u64 * 100_000, 100_000), &mut |s| {
                output.push(s);
                Ok(())
            })
            .unwrap();
    }
    assert_eq!(output.len(), 1);
    assert_eq!(output[0].packets().len(), 20);
    port.stop();
    assert_eq!(port.completion(), Ok(true));
    let prefix = draft
        .finish(Ok(()), Some(&stop), &mut |s| {
            assert_eq!(factory.0.lock().unwrap().drops, 1);
            output.push(s);
            Ok(())
        })
        .unwrap();
    assert_eq!(prefix.frames, 36);
    assert_eq!(prefix.prepared.token(), prepared.token());
    assert_eq!(prefix.end_us, us(stop.local_stop_ms()));
    drop(port);
    assert!(weak.upgrade().is_none());
    drop(draft);
    assert_eq!(output.len(), 2);
    assert!(Arc::ptr_eq(&output[0].config, &output[1].config));
    for (i, segment) in output.iter().enumerate() {
        assert_eq!(segment.index(), i as u32);
        assert_eq!(segment.prepared().token(), prepared.token());
        assert!(segment.settings() == settings(), "exact output profile");
        assert_eq!(segment.first_sequence(), if i == 0 { 1 } else { 21 });
        assert_eq!(segment.source_id(), output[0].source_id());
        assert_eq!(segment.description()[0], 1);
        assert!(segment.description().len() > 10);
        assert_eq!(
            segment.start_us(),
            us(start.local_start_ms()) + i as u64 * 2_000_000
        );
        assert_eq!(
            segment.duration_us(),
            if i == 0 { 2_000_000 } else { 1_600_000 }
        );
        assert!(segment.packets()[0].key);
        assert_eq!(
            segment.byte_len(),
            segment
                .packets()
                .iter()
                .map(|p| p.bytes.len())
                .sum::<usize>()
        );
        for (j, packet) in segment.packets().iter().enumerate() {
            let ordinal = segment.first_sequence() + j as u64;
            let p = facts(packet);
            assert_eq!(&p[18..34], segment.source_id().as_bytes());
            assert_eq!(&p[34..50], prepared.token().as_bytes());
            assert_eq!(get64(&p, 171), ordinal);
            assert_eq!(get64(&p, 114), 9_007_199_254_741_115 + (ordinal - 1) * 1001);
            assert_eq!(get64(&p, 179), packet.timestamp_us);
            assert_eq!(packet.duration_us, 100_000);
        }
    }
    assert_eq!(factory.0.lock().unwrap().inputs.len(), 37);
}

#[test]
fn wrong_start_never_primes_and_stop_input_or_codec_fault_saves_only_an_explicit_partial_prefix() {
    let (clock, prepared, start, _) = crate::media_take::tests::plans();
    let (_, foreign, foreign_start, foreign_stop) = crate::media_take::tests::plans();
    let port = Port::new(RAW).unwrap();
    let factory = Factory::default();
    assert!(
        Draft::new(
            Input::new(prepared.clone(), settings(), port.source()).unwrap(),
            foreign_start,
            factory.create(settings()).unwrap()
        )
        .is_err()
    );
    assert_eq!(factory.0.lock().unwrap().inputs.len(), 0);
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    assert_ne!(prepared.token(), foreign.token());
    port.stop();
    for case in 0..4 {
        let stop = start
            .stop(
                prepared.recording_id(),
                start.server_start_ms() + 100.,
                &clock,
            )
            .unwrap();
        let (mut draft, port, factory) = draft(&prepared, &start);
        let f = frame(&port, 0);
        draft
            .frame(&f, time(&start, 0, 100_000), &mut |_| {
                panic!("no early segment")
            })
            .unwrap();
        drop(f);
        if case == 3 {
            factory.0.lock().unwrap().fail = true;
            let f = frame(&port, 1);
            assert_eq!(
                draft.frame(&f, time(&start, 100_000, 100_000), &mut |_| panic!(
                    "fault segment"
                )),
                Err(Error::Platform)
            );
        }
        let mut partial = Vec::new();
        let input = if case == 2 {
            Err(Error::Interrupted)
        } else {
            Ok(())
        };
        let stop = match case {
            0 => Some(&foreign_stop),
            1 => None,
            _ => Some(&stop),
        };
        assert!(
            draft
                .finish(input, stop, &mut |s| {
                    assert_eq!(factory.0.lock().unwrap().drops, 1);
                    partial.push(s);
                    Ok(())
                })
                .is_err()
        );
        assert_eq!(partial.len(), 1);
        assert_eq!(partial[0].packets().len(), 1);
        assert_eq!(&facts(&partial[0].packets()[0])[16..18], &[1, 0]);
        let before = factory.0.lock().unwrap().inputs.len();
        let f = frame(&port, 2);
        assert_eq!(
            draft.frame(&f, time(&start, 200_000, 100_000), &mut |_| panic!(
                "closed segment"
            )),
            Err(Error::State)
        );
        drop(f);
        assert!(
            draft
                .finish(Ok(()), stop, &mut |_| panic!("repeated partial delivery"))
                .is_err()
        );
        assert_eq!(factory.0.lock().unwrap().inputs.len(), before);
        port.stop();
        assert_eq!(port.completion(), Ok(true));
    }
}

#[test]
fn packet_count_and_byte_pressure_are_terminal_and_retain_the_bounded_accepted_prefix() {
    let (_, prepared, start, _) = crate::media_take::tests::plans();
    let (mut draft, port, factory) = draft(&prepared, &start);
    for n in 0..=256 {
        let f = frame(&port, n);
        let result = draft.frame(&f, time(&start, n as u64, 1), &mut |_| {
            panic!("no IDR boundary yet")
        });
        if n < 256 {
            assert_eq!(result, Ok(()));
        } else {
            assert_eq!(result, Err(Error::Loss));
        }
    }
    assert_eq!(draft.pending.as_ref().unwrap().packets().len(), 256);
    let mut partial = Vec::new();
    assert!(
        draft
            .finish(Err(Error::Loss), None, &mut |s| {
                partial.push(s);
                Ok(())
            })
            .is_err()
    );
    assert_eq!(partial[0].packets().len(), 256);
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    port.stop();
    assert_eq!(port.completion(), Ok(true));
    let (mut draft, port, factory) = self::draft(&prepared, &start);
    let f = frame(&port, 0);
    draft
        .frame(&f, time(&start, 0, 100_000), &mut |_| {
            panic!("no early segment")
        })
        .unwrap();
    drop(f);
    let first = draft.pending.as_ref().unwrap();
    let info = first.info;
    let saved = first.byte_len();
    // Direct private buffer guard with synthetic encoded bytes; the old codec
    // fixture is unchanged and does not pretend to produce a16-MiB picture.
    let packet = Packet {
        timestamp_us: us(start.local_start_ms()) + 100_000,
        duration_us: 100_000,
        key: false,
        bytes: vec![0xff; MAX_BYTES],
    };
    assert_eq!(
        draft.guarded(|d| d.packet(packet, info, &mut |_| panic!("oversize segment"))),
        Err(Error::Loss)
    );
    assert_eq!(draft.pending.as_ref().unwrap().byte_len(), saved);
    let mut partial = Vec::new();
    assert!(
        draft
            .finish(Err(Error::Loss), None, &mut |s| {
                partial.push(s);
                Ok(())
            })
            .is_err()
    );
    assert_eq!(partial[0].packets().len(), 1);
    assert_eq!(partial[0].byte_len(), saved);
    assert_eq!(factory.0.lock().unwrap().inputs.len(), 2);
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    port.stop();
    assert_eq!(port.completion(), Ok(true));
}

#[test]
fn rejected_or_uncertain_segment_sink_is_never_retried_and_no_later_frame_reaches_codec() {
    let (_, prepared, start, stop) = crate::media_take::tests::plans();
    let (mut draft, port, factory) = draft(&prepared, &start);
    let mut delivered = Vec::new();
    for n in 0..21 {
        let f = frame(&port, n);
        let result = draft.frame(&f, time(&start, n as u64 * 100_000, 100_000), &mut |s| {
            delivered.push(s);
            Err(Error::Platform)
        });
        if n < 20 {
            assert_eq!(result, Ok(()));
        } else {
            assert_eq!(result, Err(Error::Platform));
        }
    }
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].packets().len(), 20);
    let before = factory.0.lock().unwrap().inputs.len();
    let f = frame(&port, 21);
    assert_eq!(
        draft.frame(&f, time(&start, 2_100_000, 100_000), &mut |_| panic!(
            "sink retry"
        )),
        Err(Error::State)
    );
    drop(f);
    assert!(
        draft
            .finish(Ok(()), Some(&stop), &mut |_| panic!("uncertain sink retry"))
            .is_err()
    );
    assert_eq!(factory.0.lock().unwrap().inputs.len(), before);
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    port.stop();
    assert_eq!(port.completion(), Ok(true));
}

#[derive(Default)]
struct Trace {
    threads: Mutex<Vec<ThreadId>>,
    segments: Mutex<Vec<Segment>>,
    frames: AtomicUsize,
    entered: AtomicUsize,
    prefixes: AtomicUsize,
    finished: AtomicUsize,
    drops: AtomicUsize,
}
struct Bound {
    draft: Draft<Fake>,
    start: StartedTake,
    stop: StoppedTake,
    factory: Factory,
    trace: Arc<Trace>,
    gate: Option<Arc<Gate>>,
    fail_sink: bool,
}
impl Consumer for Bound {
    fn frame(&mut self, f: &Frame) -> Result<()> {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        self.draft
            .frame(f, time(&self.start, 0, 100_000), &mut |_| {
                panic!("single frame emitted early")
            })?;
        self.trace.frames.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn finish(&mut self, input: Result<()>) -> Result<()> {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        let result = self.draft.finish(input, Some(&self.stop), &mut |s| {
            assert_eq!(self.factory.0.lock().unwrap().drops, 1);
            self.trace.entered.fetch_add(1, Ordering::AcqRel);
            if let Some(gate) = &self.gate {
                let mut state = gate.0.lock().unwrap();
                state.0 = true;
                gate.1.notify_all();
                let (state, timeout) = gate
                    .1
                    .wait_timeout_while(state, Duration::from_secs(5), |s| !s.1)
                    .unwrap();
                assert!(!timeout.timed_out() && state.1, "segment sink deadline");
            }
            if self.fail_sink {
                return Err(Error::Platform);
            }
            self.trace.segments.lock().unwrap().push(s);
            Ok(())
        });
        self.trace.finished.fetch_add(1, Ordering::AcqRel);
        if result.is_ok() {
            self.trace.prefixes.fetch_add(1, Ordering::AcqRel);
        }
        result.map(|_| ())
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
fn worker(
    gate: Option<Arc<Gate>>,
    fail_sink: bool,
) -> (
    Owner<sdk::Fake>,
    Scope,
    Arc<sdk::Control>,
    Factory,
    Arc<Trace>,
) {
    let (clock, prepared, start, _) = crate::media_take::tests::plans();
    let stop = start
        .stop(
            prepared.recording_id(),
            start.server_start_ms() + 100.,
            &clock,
        )
        .unwrap();
    let scope = Scope::new(prepared.origin(), Lifecycle::default());
    let control = Arc::new(sdk::Control::default());
    let factory = Factory::default();
    let trace = Arc::new(Trace::default());
    let (backend, cf, ct) = (control.clone(), factory.clone(), trace.clone());
    let owner = Owner::start_take_in_process(
        &scope,
        RAW,
        &prepared,
        settings(),
        move |permit| backend.backend(permit),
        Arc::new(|| {}),
        move |input| {
            ct.threads.lock().unwrap().push(thread::current().id());
            let codec = cf.create(settings()).unwrap();
            let draft = Draft::new(input, start.clone(), codec)?;
            Ok(Bound {
                draft,
                start,
                stop,
                factory: cf,
                trace: ct,
                gate,
                fail_sink,
            })
        },
    )
    .unwrap();
    (owner, scope, control, factory, trace)
}
fn joined(factory: &Factory, trace: &Trace, accepted: usize) {
    assert_eq!(trace.frames.load(Ordering::Acquire), 1);
    assert_eq!(trace.entered.load(Ordering::Acquire), 1);
    assert_eq!(trace.finished.load(Ordering::Acquire), 1);
    assert_eq!(trace.drops.load(Ordering::Acquire), 1);
    assert_eq!(trace.prefixes.load(Ordering::Acquire), accepted);
    assert_eq!(trace.segments.lock().unwrap().len(), accepted);
    let ids = trace.threads.lock().unwrap();
    assert_ne!(ids[0], thread::current().id());
    assert!(ids.iter().all(|id| *id == ids[0]));
    let codec = factory.0.lock().unwrap();
    assert_eq!(codec.creates, 1);
    assert_eq!(codec.drops, 1);
    assert!(codec.threads.iter().all(|id| *id == ids[0]));
}
#[test]
fn actual_worker_keeps_scope_and_process_gate_through_final_segment_sink_after_codec_and_sdk_end() {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let gate = Arc::new(Gate::default());
    let (mut owner, scope, control, factory, trace) = worker(Some(gate.clone()), false);
    control.frame(true);
    sdk::wait(|| trace.frames.load(Ordering::Acquire) == 1);
    scope.request_close();
    sdk::wait(|| {
        owner.poll();
        control.stop_pending() && gate.entered()
    });
    control.stop_ack();
    sdk::wait(|| {
        owner.poll();
        control.drops.load(Ordering::Acquire) == 1
    });
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    assert!(!process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert!(!scope.ended());
    assert_eq!(trace.finished.load(Ordering::Acquire), 0);
    assert_eq!(trace.prefixes.load(Ordering::Acquire), 0);
    gate.open();
    sdk::wait(|| owner.poll() == Phase::Ended(Ok(())));
    joined(&factory, &trace, 1);
    sdk::free();
    let output = trace.segments.lock().unwrap();
    assert_eq!(output[0].packets().len(), 1);
    assert_eq!(&facts(&output[0].packets()[0])[16..18], &[1, 0]);
}
#[test]
fn actual_worker_final_sink_failure_is_not_a_prefix_and_still_needs_sdk_reply_and_join() {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let (mut owner, scope, control, factory, trace) = worker(None, true);
    control.frame(true);
    sdk::wait(|| trace.frames.load(Ordering::Acquire) == 1);
    scope.request_close();
    sdk::wait(|| {
        owner.poll();
        control.stop_pending() && trace.drops.load(Ordering::Acquire) == 1
    });
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    assert!(process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert!(!scope.ended());
    assert_eq!(control.drops.load(Ordering::Acquire), 0);
    control.stop_ack();
    sdk::wait(|| owner.poll() == Phase::Ended(Err(Error::Platform)));
    joined(&factory, &trace, 0);
    sdk::free();
}
