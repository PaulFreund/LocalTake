//! Only compiled with the opt-in fixture feature, never the normal app.
use super::{
    android_camera_clock::{self as camera_clock, Attempt, Reading, Stamp},
    android_platform,
    video_encoder::Settings,
    video_source::{self, Color, Control, Error, Observer, Source, State, android::Capture},
};
use slint::android::{
    AndroidApp,
    android_activity::{MainEvent, PollEvent},
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

struct Sink;
impl Observer for Sink {
    fn frame(&self, _: Settings, _: Color, _: u64, _: &[u8]) {}
    fn close(&self) {}
}
#[derive(Default)]
struct Outcome {
    frames: u32,
    tokens: (i64, i64),
    explicit_start: bool,
    exact_release: bool,
    exception_clear: bool,
    first_join_false: bool,
    refused_replacement: bool,
    closed: (bool, bool, bool),
    slot_retired: bool,
    stopped_before_start: bool,
    clock_origin: Option<Instant>,
    clock_observations: Vec<(&'static str, Reading)>,
    clock_attempts: Vec<Attempt>,
    clock_stamps: Vec<Stamp>,
    clock_failure: Option<camera_clock::Error>,
    clock_policy_checked: bool,
    synthetic_future: Option<(u64, i64)>,
}
fn clock_test(capture: &mut Capture, mode: &str, out: &mut Outcome) -> video_source::Result<()> {
    let mut clock = capture.clock()?;
    out.clock_origin = Some(clock.key().origin);
    out.clock_observations
        .push(("anchor-native", clock.anchor()));
    let result = (|| {
        if mode == "clock-pairs" {
            // No repeating capture request. Each Java/native reading is bounded
            // by this same Rust Instant, without comparing unrelated epochs.
            for _ in 0..16 {
                let java = capture.probe_java_reading()?;
                out.clock_observations.push(("java-realtime", java));
                clock.observe(java).map_err(|_| Error::Timestamp)?;
                let native = camera_clock::read().map_err(|error| {
                    clock.invalidate(error);
                    Error::Timestamp
                })?;
                out.clock_observations.push(("native-boottime", native));
                clock.observe(native).map_err(|_| Error::Timestamp)?;
            }
            out.clock_policy_checked = true;
            return Ok(());
        }
        capture.wait_start()?.ok_or(Error::Input)?;
        capture.start()?;
        out.explicit_start = true;
        let count = if mode == "clock-frames" { 4 } else { 1 };
        for _ in 0..count {
            let result = if mode == "clock-future" {
                capture.probe_future_frame(&mut clock, &mut out.synthetic_future)
            } else {
                capture.next_timed_frame(
                    &mut clock,
                    Instant::now() + Duration::from_secs(10),
                    |frame| {
                        if frame.data.len() != 1_382_400 {
                            return Err(Error::Input);
                        }
                        for index in [0, frame.data.len() / 2, frame.data.len() - 1] {
                            std::hint::black_box(frame.data[index]);
                        }
                        std::hint::black_box(frame.copy_nanos);
                        out.clock_stamps.push(frame.stamp);
                        out.frames += 1;
                        Ok(())
                    },
                )
            };
            // Retain even a rejected raw attempt and verify the real Java lease
            // was released before propagating its original clock error.
            if let Some(attempt) = clock.last_attempt() {
                if out
                    .clock_attempts
                    .last()
                    .is_none_or(|last| last.sequence != attempt.sequence)
                {
                    out.clock_attempts.push(attempt);
                    out.exact_release =
                        capture.probe_released_and_exception_clear(attempt.sequence as i64)?;
                    if !out.exact_release {
                        return Err(Error::Input);
                    }
                }
            }
            if mode == "clock-future" {
                if matches!(result, Err(Error::Timestamp))
                    && clock.failure() == Some(camera_clock::Error::Age)
                    && out.synthetic_future.is_some()
                    && out.exact_release
                {
                    out.clock_policy_checked = true;
                } else {
                    result?;
                    return Err(Error::Input);
                }
            } else {
                result?.ok_or(Error::Input)?;
                out.clock_policy_checked = true;
            }
        }
        Ok(())
    })();
    out.clock_failure = clock.failure();
    result
}
// Decimal strings preserve nanoseconds beyond JavaScript's exact integer range.
// Serialize invalid observations too; formatting must not clamp/reject them.
fn relative_ns(value: Instant, origin: Instant) -> String {
    if let Some(delta) = value.checked_duration_since(origin) {
        delta.as_nanos().to_string()
    } else {
        format!("-{}", origin.duration_since(value).as_nanos())
    }
}
fn reading_json(reading: Reading, origin: Instant) -> String {
    format!(
        "\"beforeNs\":\"{}\",\"bootNs\":\"{}\",\"afterNs\":\"{}\"",
        relative_ns(reading.before, origin),
        reading.boot_ns,
        relative_ns(reading.after, origin)
    )
}
fn clock_json(out: &Outcome) -> String {
    let Some(origin) = out.clock_origin else {
        return "null".to_owned();
    };
    let observations = out
        .clock_observations
        .iter()
        .map(|(kind, reading)| {
            format!("{{\"kind\":\"{kind}\",{}}}", reading_json(*reading, origin))
        })
        .collect::<Vec<_>>()
        .join(",");
    let attempts = out
        .clock_attempts
        .iter()
        .map(|attempt| {
            format!(
                "{{\"sequence\":{},\"sensorNs\":\"{}\",{}}}",
                attempt.sequence,
                attempt.sensor_ns,
                reading_json(attempt.reading, origin)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let stamps = out.clock_stamps.iter().map(|stamp| {
        format!("{{\"sequence\":{},\"sensorNs\":\"{}\",\"atUs\":{},\"signedAgeNs\":\"{}\",\"errorBoundNs\":\"{}\"}}",
            stamp.sequence, stamp.sensor_ns, stamp.at_us, stamp.signed_age_ns, stamp.error_bound_ns)
    }).collect::<Vec<_>>().join(",");
    let synthetic = out.synthetic_future.map_or("null".to_owned(), |(raw, injected)| {
        format!("{{\"fault\":\"boottime-plus-50ms\",\"actualSensorNs\":\"{raw}\",\"injectedSensorNs\":\"{injected}\"}}")
    });
    let failure = out.clock_failure.map_or(0, |error| error as u8);
    format!(
        "{{\"source\":1,\"fixedAnchor\":true,\"policyChecked\":{},\"failure\":{failure},\"observations\":[{observations}],\"attempts\":[{attempts}],\"stamps\":[{stamps}],\"syntheticFuture\":{synthetic}}}",
        out.clock_policy_checked
    )
}
fn java_bool(app: &AndroidApp, method: &str) -> bool {
    android_platform::call_on(app, |env, activity| {
        env.call_method(activity, method, "()Z", &[])?.z()
    })
    .unwrap_or(false)
}
fn java_void(app: &AndroidApp, method: &str) -> video_source::Result<()> {
    android_platform::call_on(app, |env, activity| {
        env.call_method(activity, method, "()V", &[]).map(|_| ())
    })
    .ok_or(Error::Platform("Probe-JNI", -1))
}
fn test(
    app: AndroidApp,
    control: &Control,
    mode: &str,
    camera: &str,
    out: &mut Outcome,
) -> video_source::Result<()> {
    let mut capture = Capture::open(app.clone(), control, camera)?;
    out.tokens = capture.tokens();
    let result = (|| {
        if !capture.prepare(Instant::now() + Duration::from_secs(10))? {
            return Err(Error::Input);
        }
        java_void(&app, "localTakeCameraProbeReady")?;
        app.create_waker().wake();
        if mode.starts_with("clock-") {
            return clock_test(&mut capture, mode, out);
        }
        let started = capture.wait_start();
        if mode == "stop-prepared" || mode == "pause-prepared" {
            out.stopped_before_start = matches!(started, Ok(None))
                || matches!(started, Err(Error::Platform("Android-Kamera", 7)));
            if !out.stopped_before_start {
                return Err(Error::Input);
            }
        } else {
            started?.ok_or(Error::Input)?;
            capture.start()?;
            out.explicit_start = true;
            let count = if mode == "normal" { 4 } else { 1 };
            let mut previous = 0;
            for _ in 0..count {
                if mode == "jni-exception" {
                    let deadline = Instant::now() + Duration::from_secs(10);
                    loop {
                        let generation = control.generation();
                        match capture.probe_bad_field() {
                            Err(Error::Platform("Android-Kamera-JNI", -1)) => break,
                            Ok(None) => {
                                if !control.wait_event(generation, deadline)? {
                                    return Err(Error::Input);
                                }
                            }
                            _ => return Err(Error::Input),
                        }
                    }
                    out.exact_release = capture.probe_released_and_exception_clear(1)?;
                    out.exception_clear = out.exact_release;
                } else {
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        capture.next_frame(Instant::now() + Duration::from_secs(10), |frame| {
                            if frame.sequence != u64::from(out.frames) + 1
                                || frame.sensor_nanos <= previous
                                || frame.data.len() != 1_382_400
                            {
                                return Err(Error::Input);
                            }
                            previous = frame.sensor_nanos;
                            // Touch borrowed memory, retain no samples/digest/raw media.
                            for index in [0, frame.data.len() / 2, frame.data.len() - 1] {
                                std::hint::black_box(frame.data[index]);
                            }
                            std::hint::black_box(frame.copy_nanos);
                            out.frames += 1;
                            if mode == "consumer-error" {
                                return Err(Error::Input);
                            }
                            if mode == "consumer-panic" {
                                panic!("expected camera JNI probe consumer unwind");
                            }
                            Ok(())
                        })
                    }));
                    match (mode, result) {
                        ("consumer-error", Ok(Err(Error::Input))) | ("consumer-panic", Err(_)) => {}
                        (_, Ok(Ok(Some(()))))
                            if mode != "consumer-error" && mode != "consumer-panic" => {}
                        (_, Ok(Err(error))) => return Err(error),
                        _ => return Err(Error::Input),
                    }
                    out.exact_release =
                        capture.probe_released_and_exception_clear(i64::from(out.frames))?;
                }
                if !out.exact_release {
                    return Err(Error::Input);
                }
            }
            if mode == "join-timeout" {
                if !java_bool(&app, "localTakeCameraProbeHoldEvents") {
                    return Err(Error::Input);
                }
                let first = capture.close_and_join(1);
                out.first_join_false = first == Ok(false);
                out.refused_replacement = matches!(
                    Capture::open(app.clone(), control, camera),
                    Err(Error::Unavailable)
                );
                // Always unblock the test gate before any error return/Drop join.
                java_void(&app, "localTakeCameraProbeReleaseEvents")?;
                if !out.first_join_false || !out.refused_replacement {
                    return Err(Error::Input);
                }
            }
        }
        Ok(())
    })();
    // Keep failed originals useful: cleanup and its observed flags are recorded
    // after a processing error too. Never replace that primary error.
    let cleanup = (|| {
        if !capture.close_and_join(10_000)? {
            return Err(Error::Timeout);
        }
        out.closed = capture.probe_closed()?;
        if out.closed != (true, true, true) {
            return Err(Error::Thread);
        }
        Ok(())
    })();
    drop(capture);
    out.slot_retired = video_source::android::probe_slot_available(control, out.tokens.0);
    result.and(cleanup).and(if out.slot_retired {
        Ok(())
    } else {
        Err(Error::Input)
    })
}

pub(crate) fn run(app: AndroidApp) {
    let args = android_platform::call_on(&app, |env, activity| {
        let array = jni::objects::JObjectArray::from(
            env.call_method(
                activity,
                "localTakeCameraProbeArgs",
                "()[Ljava/lang/String;",
                &[],
            )?
            .l()?,
        );
        if env.get_array_length(&array)? != 3 {
            return Ok(None);
        }
        let mut values = Vec::new();
        for i in 0..3 {
            let value = jni::objects::JString::from(env.get_object_array_element(&array, i)?);
            values.push(String::from(env.get_string(&value)?));
        }
        Ok(Some(values))
    })
    .flatten();
    let Some(args) = args else {
        return;
    };
    if uuid::Uuid::parse_str(&args[0]).is_err() {
        return;
    }
    let mode = args[1].clone();
    let (tx, rx) = mpsc::sync_channel(1);
    let mut source = None;
    let mut state = None;
    let mut started = false;
    let mut published = false;
    let mut destroyed = false;
    while !destroyed {
        let mut resume = false;
        app.poll_events(None, |event| match event {
            PollEvent::Main(MainEvent::Resume { .. }) => resume = true,
            PollEvent::Main(MainEvent::Destroy) => {
                destroyed = true;
                if let Some(source) = &source {
                    Source::request_close(source);
                }
            }
            _ => {}
        });
        if resume && !started {
            started = true;
            let worker_app = app.clone();
            let worker_mode = mode.clone();
            let camera = args[2].clone();
            let done = tx.clone();
            match Source::spawn_live(
                Instant::now(),
                video_source::live_settings(),
                move |control| {
                    let mut out = Outcome::default();
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        test(
                            worker_app.clone(),
                            &control,
                            &worker_mode,
                            &camera,
                            &mut out,
                        )
                    }))
                    .unwrap_or(Err(Error::Thread));
                    let _ = done.send((out, result));
                    worker_app.create_waker().wake();
                    Ok(())
                },
            ) {
                Ok((owner, updates)) => {
                    source = Some(owner);
                    state = Some(updates);
                }
                Err(_) => return,
            }
        }
        if !published {
            if let (Some(source), Some(state)) = (&source, &state) {
                if *state.borrow() == State::Prepared {
                    if mode == "stop-prepared" {
                        source.request_close();
                    } else if mode != "pause-prepared" && mode != "clock-pairs" {
                        let _ = source.start_live(Arc::new(Sink));
                    }
                }
            }
            if let Ok((out, result)) = rx.try_recv() {
                // Device/Capture cleanup already completed on the worker. This
                // joins that exact source thread before publishing the result.
                drop(source.take());
                published = true;
                let phase = if result.is_ok() {
                    "succeeded"
                } else {
                    "failed"
                };
                let error = match result {
                    Ok(()) => 0,
                    Err(Error::Platform(_, code)) => code,
                    Err(Error::Timeout) => -2,
                    Err(Error::Thread) => -3,
                    Err(_) => -4,
                };
                let json = format!(
                    "{{\"id\":\"{}\",\"mode\":\"{}\",\"phase\":\"{phase}\",\"error\":{error},\"frames\":{},\"positiveTokens\":{},\"explicitStart\":{},\"exactRelease\":{},\"exceptionCleared\":{},\"firstJoinFalse\":{},\"replacementRefused\":{},\"deviceClosedCallback\":{},\"readerClosed\":{},\"eventsJoined\":{},\"ownerRetired\":{},\"stoppedBeforeStart\":{},\"sourceThreadJoined\":true,\"actualAndroidApp\":true,\"rawMediaSaved\":false,\"clockCorrelationClaimed\":false,\"clock\":{}}}",
                    args[0],
                    mode,
                    out.frames,
                    out.tokens.0 > 0 && out.tokens.1 > 0,
                    out.explicit_start,
                    out.exact_release,
                    out.exception_clear,
                    out.first_join_false,
                    out.refused_replacement,
                    out.closed.0,
                    out.closed.1,
                    out.closed.2,
                    out.slot_retired,
                    out.stopped_before_start,
                    clock_json(&out)
                );
                let _ = android_platform::call_on(&app, |env, activity| {
                    let json = env.new_string(json)?;
                    env.call_method(
                        activity,
                        "localTakeCameraProbeComplete",
                        "(Ljava/lang/String;)V",
                        &[jni::objects::JValue::Object(&json)],
                    )
                    .map(|_| ())
                });
            }
        }
    }
    drop(source);
}
