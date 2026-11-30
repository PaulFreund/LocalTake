//! Opt-in fixture: synthetic NV12 only, no capture permissions or media files.
use super::{
    android_platform,
    video_encoder::{self, Error, Packet, Settings, Time, android::Encoder},
};
use jni::objects::{JObject, JValue};
use slint::android::{
    AndroidApp,
    android_activity::{MainEvent, PollEvent},
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::mpsc,
    thread,
};
mod recreate;
mod worker;
#[derive(Default)]
struct Outcome {
    integration: String,
    primed: bool,
    hardware: i32,
    frames: usize,
    decoded: i32,
    inputs: i32,
    outputs: i32,
    releases: i32,
    closed: bool,
    expected_fault: bool,
    terminal: bool,
    released_before_close: bool,
    pts: Vec<u64>,
    durations: Vec<u32>,
    sizes: Vec<usize>,
    first_key: bool,
    codec: String,
}
fn decode(app: &AndroidApp, description: &[u8], packets: &[Packet]) -> Option<i32> {
    android_platform::call_on(app, |env, activity| {
        let config = env.byte_array_from_slice(description)?;
        let null = JObject::null();
        let array = env.new_object_array(packets.len() as i32, "[B", &null)?;
        for (i, p) in packets.iter().enumerate() {
            let bytes = env.byte_array_from_slice(&p.bytes)?;
            env.set_object_array_element(&array, i as i32, &bytes)?;
        }
        let pts = env.new_long_array(packets.len() as i32)?;
        let times = packets
            .iter()
            .map(|p| p.timestamp_us as i64)
            .collect::<Vec<_>>();
        env.set_long_array_region(&pts, 0, &times)?;
        env.call_method(
            activity,
            "localTakeDecodeCheck",
            "([B[[B[J)I",
            &[
                JValue::Object(&config),
                JValue::Object(&array),
                JValue::Object(&pts),
            ],
        )?
        .i()
    })
}
fn test(app: AndroidApp, mode: &str, out: &mut Outcome) -> video_encoder::Result<()> {
    if mode.starts_with("worker-") {
        return worker::test(app, mode, out);
    }
    let settings = Settings {
        width: 1280,
        height: 720,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    };
    let mut encoder = Encoder::new(app.clone(), settings)?;
    let result = (|| {
        out.codec = encoder.codec_name()?;
        out.hardware = encoder.probe_hardware()?;
        encoder.prime()?;
        out.primed = true;
        let description = encoder.description()?.to_vec();
        let times = [
            Time {
                timestamp_us: 5_000_000,
                duration_us: 16667,
            },
            Time {
                timestamp_us: 5_016_667,
                duration_us: 50000,
            },
            Time {
                timestamp_us: 5_066_667,
                duration_us: 33333,
            },
            Time {
                timestamp_us: 5_100_000,
                duration_us: 33334,
            },
        ];
        let mut retained = Vec::new();
        let mut sink = |packet: Packet| {
            if out.frames == 0 {
                out.first_key = packet.key;
            }
            out.frames += 1;
            out.pts.push(packet.timestamp_us);
            out.durations.push(packet.duration_us);
            out.sizes.push(packet.bytes.len());
            if mode == "sink-error" {
                return Err(Error::Sink);
            }
            if mode == "sink-panic" {
                panic!("expected encoder probe sink unwind");
            }
            retained.push(packet);
            Ok(())
        };
        if mode == "jni-exception" {
            encoder.probe_bad_output_field();
        }
        let processing = catch_unwind(AssertUnwindSafe(|| {
            for (i, time) in times.into_iter().enumerate() {
                let mut bytes = vec![0; settings.frame_bytes()?];
                let y = settings.width as usize * settings.height as usize;
                bytes[..y].fill(32 + i as u8 * 32);
                for pair in bytes[y..].chunks_exact_mut(2) {
                    pair[0] = 96;
                    pair[1] = 160;
                }
                let time = if mode == "invalid-time" {
                    Time {
                        duration_us: 0,
                        ..time
                    }
                } else {
                    time
                };
                encoder.push(&bytes, time, &mut sink)?;
            }
            encoder.finish(&mut sink)
        }));
        match (mode, processing) {
            ("normal", Ok(Ok(()))) => {
                if retained.len() != 4 || !out.first_key {
                    return Err(Error::Timing);
                }
                out.decoded = decode(&app, &description, &retained).ok_or(Error::Bitstream)?;
                if out.decoded != 4 {
                    return Err(Error::Bitstream);
                }
            }
            ("sink-error", Ok(Err(Error::Sink)))
            | ("sink-panic", Err(_))
            | ("invalid-time", Ok(Err(Error::Timing))) => out.expected_fault = true,
            ("jni-exception", Ok(Err(Error::Platform("Android-Encoder-JNI", -1)))) => {
                out.expected_fault = true
            }
            (_, Ok(Err(e))) => return Err(e),
            _ => return Err(Error::State),
        }
        let mut discard = |_: Packet| Ok(());
        out.terminal = matches!(encoder.push(&[], times[0], &mut discard), Err(Error::State))
            && matches!(encoder.finish(&mut discard), Err(Error::State));
        if !out.terminal {
            return Err(Error::State);
        }
        Ok(())
    })();
    if let Ok((_, outputs, releases, _)) = encoder.probe_stats() {
        out.released_before_close = outputs == releases;
    }
    let cleanup = encoder.probe_close();
    if let Ok((inputs, outputs, releases, closed)) = encoder.probe_stats() {
        out.inputs = inputs;
        out.outputs = outputs;
        out.releases = releases;
        out.closed = closed;
    }
    drop(encoder);
    result.and(cleanup).and(
        if out.closed && out.outputs == out.releases && out.released_before_close {
            Ok(())
        } else {
            Err(Error::State)
        },
    )
}
pub(crate) fn run(app: AndroidApp) {
    let args = android_platform::call_on(&app, |env, activity| {
        let array = jni::objects::JObjectArray::from(
            env.call_method(
                activity,
                "localTakeEncoderProbeArgs",
                "()[Ljava/lang/String;",
                &[],
            )?
            .l()?,
        );
        if env.get_array_length(&array)? != 2 {
            return Ok(None);
        }
        let mut args = Vec::new();
        for i in 0..2 {
            let value = jni::objects::JString::from(env.get_object_array_element(&array, i)?);
            args.push(String::from(env.get_string(&value)?));
        }
        Ok(Some(args))
    })
    .flatten();
    let Some(args) = args else {
        return;
    };
    if uuid::Uuid::parse_str(&args[0]).is_err() {
        return;
    }
    if args[1].starts_with("recreate-") {
        return recreate::run(app, &args[0], &args[1]);
    }
    let (tx, rx) = mpsc::sync_channel(1);
    let mut worker = None;
    let mut started = false;
    let mut published = false;
    let mut destroyed = false;
    while !destroyed {
        let mut resume = false;
        app.poll_events(None, |event| match event {
            PollEvent::Main(MainEvent::Resume { .. }) => resume = true,
            PollEvent::Main(MainEvent::Destroy) => destroyed = true,
            _ => {}
        });
        if resume && !started {
            started = true;
            let worker_app = app.clone();
            let mode = args[1].clone();
            let done = tx.clone();
            worker = Some(thread::spawn(move || {
                let mut out = Outcome::default();
                let result = catch_unwind(AssertUnwindSafe(|| {
                    test(worker_app.clone(), &mode, &mut out)
                }))
                .unwrap_or(Err(Error::State));
                let _ = done.send((out, result));
                worker_app.create_waker().wake();
            }));
        }
        if !published {
            if let Ok((out, result)) = rx.try_recv() {
                let joined = worker.take().is_some_and(|w| w.join().is_ok());
                published = true;
                let error = match result {
                    Ok(()) => 0,
                    Err(Error::Input) => 1,
                    Err(Error::Limit) => 2,
                    Err(Error::State) => 3,
                    Err(Error::Bitstream) => 4,
                    Err(Error::Timing) => 5,
                    Err(Error::Sink) => 6,
                    Err(Error::Platform(_, code)) => code,
                };
                let json = format!(
                    "{{\"id\":\"{}\",\"mode\":\"{}\",\"phase\":\"{}\",\"error\":{error},\"primed\":{},\"hardware\":{},\"frames\":{},\"decoded\":{},\"inputs\":{},\"outputs\":{},\"releases\":{},\"closed\":{},\"expectedFault\":{},\"terminal\":{},\"releasedBeforeClose\":{},\"pts\":{:?},\"durations\":{:?},\"sizes\":{:?},\"firstKey\":{},\"workerJoined\":{},\"syntheticOnly\":true,\"mediaFilesSaved\":{},\"integration\":{}}}",
                    args[0],
                    args[1],
                    if result.is_ok() && joined {
                        "succeeded"
                    } else {
                        "failed"
                    },
                    out.primed,
                    out.hardware,
                    out.frames,
                    out.decoded,
                    out.inputs,
                    out.outputs,
                    out.releases,
                    out.closed,
                    out.expected_fault,
                    out.terminal,
                    out.released_before_close,
                    out.pts,
                    out.durations,
                    out.sizes,
                    out.first_key,
                    joined,
                    matches!(args[1].as_str(), "worker-save" | "worker-interrupt"),
                    if out.integration.is_empty() {
                        "null"
                    } else {
                        &out.integration
                    }
                );
                let _ = android_platform::call_on(&app, |env, activity| {
                    let text = env.new_string(json)?;
                    let codec = env.new_string(out.codec)?;
                    env.call_method(
                        activity,
                        "localTakeEncoderProbeComplete",
                        "(Ljava/lang/String;Ljava/lang/String;)V",
                        &[JValue::Object(&text), JValue::Object(&codec)],
                    )?;
                    Ok(())
                });
            }
        }
    }
    if let Some(worker) = worker {
        let _ = worker.join();
    }
}
