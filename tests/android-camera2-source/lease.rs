//! Actual-packet regressions for normal/error/panic/Java-exception lease exits.
//! Preview modes normalize one owned actual frame after producer stop/release.
//! No encoder, raw-media writer or throughput acceptance.
use super::{Color, Error, Observer, Settings, Source, State, android, quote, timing};
use slint::android::AndroidApp;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

struct Noop;
impl Observer for Noop {
    fn frame(&self, _: Settings, _: Color, _: u64, _: &[u8]) {}
    fn close(&self) {}
}
pub(super) fn exercise(
    app: AndroidApp,
    mode: &str,
    settings: Settings,
    rt: &tokio::runtime::Runtime,
) -> (bool, String) {
    let acquired = Arc::new(AtomicBool::new(false));
    let scenario = Arc::new(AtomicBool::new(false));
    let released = Arc::new(AtomicBool::new(false));
    let flags = (acquired.clone(), scenario.clone(), released.clone());
    let kind = mode.to_owned();
    let owned = app.clone();
    let preview_benchmark = Arc::new(std::sync::Mutex::new(None));
    let worker_benchmark = preview_benchmark.clone();
    let color_benchmark = Arc::new(std::sync::Mutex::new(None));
    let worker_color = color_benchmark.clone();
    let color_diagnosis = Arc::new(std::sync::Mutex::new(None));
    let worker_diagnosis = color_diagnosis.clone();
    let color_comparison = Arc::new(std::sync::Mutex::new(None));
    let worker_comparison = color_comparison.clone();
    let spawned = Source::spawn_live(Instant::now(), settings, move |control| {
        let trace_app = owned.clone();
        let mut trace = timing::Trace::new();
        let mut capture = android::Capture::open(owned, &control, "android-camera:30")?;
        trace.opened();
        let result = (|| -> super::super::Result<()> {
            if !capture.prepare(Instant::now() + Duration::from_secs(10))? {
                return Err(Error::Input);
            }
            trace.prepared();
            if capture.wait_start()?.is_none() {
                return Err(Error::Input);
            }
            capture.start()?;
            trace.begin();
            let deadline = Instant::now() + Duration::from_secs(2);
            if kind == "lease-benchmark" {
                capture.probe_request_benchmark();
            }
            let satisfied = match kind.as_str() {
                "lease-color-divide-first" | "lease-color-shift-first" => {
                    capture.probe_stop_before_next_frame();
                    let raw = capture
                        .next_frame(deadline, |frame| {
                            if frame.data.len() != 1_382_400 {
                                return Err(Error::Input);
                            }
                            flags.0.store(true, Ordering::Release);
                            Ok((frame.data_space, frame.data.to_vec()))
                        })?
                        .ok_or(Error::Input)?;
                    let exact = capture.probe_released_and_exception_clear(1)?;
                    flags.2.store(exact, Ordering::Release);
                    if !exact {
                        return Err(Error::Input);
                    }
                    capture.error()?;
                    let result = super::color_compare::run(
                        &capture,
                        raw.0,
                        &raw.1,
                        kind == "lease-color-shift-first",
                    )?;
                    capture.error()?;
                    *worker_comparison.lock().unwrap() = Some(result);
                    true
                }
                "lease-color-normal-first" | "lease-color-probe-first" => {
                    capture.probe_stop_before_next_frame();
                    let raw = capture
                        .next_frame(deadline, |frame| {
                            if frame.data.len() != 1_382_400 {
                                return Err(Error::Input);
                            }
                            flags.0.store(true, Ordering::Release);
                            Ok((frame.data_space, frame.data.to_vec()))
                        })?
                        .ok_or(Error::Input)?;
                    let exact = capture.probe_released_and_exception_clear(1)?;
                    flags.2.store(exact, Ordering::Release);
                    if !exact {
                        return Err(Error::Input);
                    }
                    capture.error()?;
                    let (result, diagnosis) = super::color_bench::run(
                        &capture,
                        raw.0,
                        &raw.1,
                        kind == "lease-color-probe-first",
                    );
                    *worker_diagnosis.lock().unwrap() = Some(diagnosis);
                    let result = result?;
                    capture.error()?;
                    *worker_color.lock().unwrap() = Some(result);
                    true
                }
                "lease-preview-old-first" | "lease-preview-static-first" => {
                    capture.probe_stop_before_next_frame();
                    let raw = capture
                        .next_frame(deadline, |frame| {
                            if frame.data.len() != 1_382_400 {
                                return Err(Error::Input);
                            }
                            flags.0.store(true, Ordering::Release);
                            Ok((frame.data_space, frame.data.to_vec()))
                        })?
                        .ok_or(Error::Input)?;
                    // next_frame returned only after with_release completed.
                    let exact = capture.probe_released_and_exception_clear(1)?;
                    flags.2.store(exact, Ordering::Release);
                    if !exact {
                        return Err(Error::Input);
                    }
                    capture.error()?;
                    let meter = timing::Meter::new();
                    let normalized = capture.probe_normalize_owned(raw.0, raw.1)?;
                    let (wall, cpu) = meter.finish();
                    let result = super::preview_bench::run(
                        settings,
                        &normalized,
                        [wall, cpu],
                        kind == "lease-preview-static-first",
                    )?;
                    capture.error()?;
                    *worker_benchmark.lock().unwrap() = Some(result);
                    true
                }
                "lease-exception" => loop {
                    let generation = control.generation();
                    match capture.probe_bad_field() {
                        Ok(None) => {
                            if !control.wait_event(generation, deadline)? {
                                return Err(Error::Timeout);
                            }
                        }
                        Err(Error::Platform("Android-Kamera-JNI", -1)) => {
                            flags.0.store(true, Ordering::Release);
                            break true;
                        }
                        _ => break false,
                    }
                },
                "lease-panic" => catch_unwind(AssertUnwindSafe(|| {
                    capture.next_frame(deadline, |frame| -> super::super::Result<()> {
                        if frame.data.len() != 1_382_400 {
                            return Err(Error::Input);
                        }
                        flags.0.store(true, Ordering::Release);
                        panic!("Camera2 fixture deliberate consumer panic");
                    })
                }))
                .is_err(),
                _ => {
                    let result = capture.next_frame(deadline, |frame| {
                        if frame.data.len() != 1_382_400 {
                            return Err(Error::Input);
                        }
                        flags.0.store(true, Ordering::Release);
                        if kind == "lease-error" {
                            Err(Error::Input)
                        } else {
                            Ok(())
                        }
                    });
                    if kind == "lease-error" {
                        matches!(result, Err(Error::Input))
                    } else {
                        matches!(result, Ok(Some(())))
                    }
                }
            };
            flags.1.store(satisfied, Ordering::Release);
            let exact =
                flags.2.load(Ordering::Acquire) || capture.probe_released_and_exception_clear(1)?;
            flags.2.store(exact, Ordering::Release);
            if satisfied && exact && flags.0.load(Ordering::Acquire) {
                Ok(())
            } else {
                Err(Error::Input)
            }
        })();
        trace.boundary(capture.probe_boundary());
        trace.benchmark(capture.probe_take_benchmark());
        trace.end();
        let before = Instant::now();
        let closed = capture
            .close_and_join(10_000)
            .and_then(|joined| if joined { Ok(()) } else { Err(Error::Thread) });
        drop(capture);
        trace.joined(before.elapsed());
        if !trace.publish(&trace_app) {
            return Err(Error::Input);
        }
        result.and(closed)
    });
    let (mut source, mut state) = match spawned {
        Ok(v) => v,
        Err(e) => {
            return (
                false,
                format!(
                    "{{\"stage\":\"lease-spawn\",\"sourceError\":{}}}",
                    quote(&format!("{e:?}"))
                ),
            );
        }
    };
    let mut prepared = false;
    let mut started = false;
    let primary = (|| -> super::super::Result<()> {
        rt.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(12),
                state.wait_for(|s| *s != State::Preparing),
            )
            .await
            .map_err(|_| Error::Timeout)?
            .map_err(|_| Error::Thread)?;
            Ok::<_, Error>(())
        })?;
        if *state.borrow() != State::Prepared {
            return Err(super::error(&state));
        }
        prepared = true;
        source.start_live(Arc::new(Noop))?;
        started = true;
        rt.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(if mode.starts_with("lease-color-") {
                    60
                } else {
                    12
                }),
                state.wait_for(|s| matches!(s, State::Ended(_))),
            )
            .await
            .map_err(|_| Error::Timeout)?
            .map_err(|_| Error::Thread)?;
            Ok::<_, Error>(())
        })?;
        let final_state = *state.borrow();
        match final_state {
            State::Ended(r) => r,
            _ => Err(Error::Input),
        }
    })();
    let closed = rt.block_on(source.close());
    drop(source);
    let acquired = acquired.load(Ordering::Acquire);
    let scenario = scenario.load(Ordering::Acquire);
    let released = released.load(Ordering::Acquire);
    let preview_benchmark = preview_benchmark
        .lock()
        .unwrap()
        .as_ref()
        .map(|b| b.json())
        .unwrap_or_else(|| "null".into());
    let color_benchmark = color_benchmark
        .lock()
        .unwrap()
        .as_ref()
        .map(|b| b.json())
        .unwrap_or_else(|| "null".into());
    let color_comparison = color_comparison
        .lock()
        .unwrap()
        .as_ref()
        .map(|b| b.json())
        .unwrap_or_else(|| "null".into());
    let color_diagnosis = color_diagnosis
        .lock()
        .unwrap()
        .as_ref()
        .map(|d| d.json())
        .unwrap_or_else(|| "null".into());
    let passed = prepared
        && started
        && primary.is_ok()
        && closed.is_ok()
        && acquired
        && scenario
        && released;
    (
        passed,
        format!(
            "{{\"stage\":\"raw-lease-regression\",\"leaseScenario\":{},\"prepared\":{prepared},\"started\":{started},\"sourceJoined\":true,\"leaseAcquired\":{acquired},\"scenarioSatisfied\":{scenario},\"exactReleaseAndExceptionClear\":{released},\"frames\":0,\"normalizedObserverUsed\":false,\"throughputQualified\":false,\"previewBenchmark\":{preview_benchmark},\"colorBenchmark\":{color_benchmark},\"colorProfileDiagnosis\":{color_diagnosis},\"colorComparison\":{color_comparison},\"sourceError\":{},\"closeError\":{},\"intentionalPanic\":{},\"originalWriterUsed\":false,\"liveEncoderUsed\":false}}",
            quote(mode),
            quote(&format!("{primary:?}")),
            quote(&format!("{closed:?}")),
            mode == "lease-panic"
        ),
    )
}
