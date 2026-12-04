//! Real Activity recreation around the production Rust Source and its owners.
//! Java supplies controlled synthetic images; no Camera2 or physical device.
use super::super::{
    android_platform, live_camera, preview,
    video_encoder::Settings,
    video_source::{self, Camera, Color, Error, Transfer},
    video_worker,
};
use super::{
    ended, frames, good_preview, live_active, observer, prepared, runtime, set_start, stats,
};
use jni::objects::{JLongArray, JValue};
use localtake_native_core::{RecorderTake, SessionClock, originals::Archive};
use slint::android::{
    AndroidApp,
    android_activity::{MainEvent, PollEvent},
};
use std::{
    io::Write,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use uuid::Uuid;

// Fixture-only, bounded preparation evidence. No per-frame calls or file I/O.
// A failed diagnostic call is counted and never changes the functional result.
pub(super) struct StageTrace {
    app: AndroidApp,
    missed: i32,
}
impl StageTrace {
    pub(super) fn step(
        &mut self,
        stage: &str,
        worker: Option<&video_worker::Status>,
        source: Option<&video_source::State>,
        result: &str,
    ) {
        let context = match android_platform::activity() {
            None => "clear",
            Some(app) if app == self.app => "same",
            Some(_) => "different",
        };
        let worker = worker.map(|s| format!("{s:?}")).unwrap_or_default();
        let source = source.map(|s| format!("{s:?}")).unwrap_or_default();
        if android_platform::call_on(&self.app, |e, a| {
            let stage = e.new_string(stage)?;
            let worker = e.new_string(worker)?;
            let source = e.new_string(source)?;
            let context = e.new_string(context)?;
            let result = e.new_string(result)?;
            e.call_method(
                a,
                "localTakeSourceProbeStage",
                "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
                &[
                    JValue::Object(&stage), JValue::Object(&worker),
                    JValue::Object(&source), JValue::Object(&context),
                    JValue::Object(&result),
                ],
            )?;
            Ok(())
        }).is_none() {
            self.missed += 1;
        }
    }
    fn finish(&self, result: &video_source::Result<String>) {
        let error = result
            .as_ref()
            .err()
            .map(|e| format!("{e:?}"))
            .unwrap_or_default();
        let _ = android_platform::call_on(&self.app, |e, a| {
            let text = e.new_string(error)?;
            e.call_method(
                a,
                "localTakeSourceProbeTraceEnd",
                "(Ljava/lang/String;I)V",
                &[JValue::Object(&text), JValue::Int(self.missed)],
            )?;
            Ok(())
        });
    }
}
fn intentional_fault(app: &AndroidApp) -> i32 {
    android_platform::call_on(app, |e, a| {
        e.call_method(a, "localTakeSourceProbeFault", "()I", &[])?
            .i()
    })
    .unwrap_or(0)
}
fn empty_failed(status: &video_worker::Status, expected: video_worker::Error) -> bool {
    status.state == video_worker::State::Failed
        && status.error == Some(expected)
        && status.frames == 0
        && status.segments == 0
        && status.bytes == 0
        && status.saved_us == 0
        && status.captured_us == 0
}

fn tokens(app: &AndroidApp) -> video_source::Result<[i64; 6]> {
    android_platform::call_on(app, |e, a| {
        let value = JLongArray::from(
            e.call_method(a, "localTakeSourceProbeTokens", "()[J", &[])?
                .l()?,
        );
        if e.get_array_length(&value)? != 6 {
            return Err(jni::errors::Error::NullPtr("source token count"));
        }
        let mut values = [0; 6];
        e.get_long_array_region(&value, 0, &mut values)?;
        Ok(values)
    })
    .ok_or(Error::Input)
}
pub(super) fn request(
    app: &AndroidApp,
    checkpoint: &str,
    pause: &mpsc::Receiver<()>,
) -> video_source::Result<()> {
    android_platform::call_on(app, |e, a| {
        let text = e.new_string(checkpoint)?;
        e.call_method(
            a,
            "localTakeSourceRecreate",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&text)],
        )?;
        Ok(())
    })
    .ok_or(Error::Input)?;
    pause
        .recv_timeout(Duration::from_secs(20))
        .map_err(|_| Error::Timeout)
}
pub(super) fn lifecycle() -> Error {
    Error::Platform("Android-Kamera", 7)
}
pub(super) fn callback_check(
    app: &AndroidApp,
    generation: i32,
) -> video_source::Result<([i64; 6], [u64; 3])> {
    let key = tokens(app)?;
    let counters = if generation == 2 {
        video_source::android::probe_recreated_callbacks(app, key)?
    } else {
        [0; 3]
    };
    Ok((key, counters))
}
pub(super) fn retirement(key: [i64; 6]) -> video_source::Result<()> {
    if !video_source::android::probe_recreated_slot_retired([key[3], key[4], key[5]]) {
        return Err(Error::Input);
    }
    Ok(())
}
fn source_close(
    result: video_source::Result<()>,
    expected: Option<Error>,
) -> video_source::Result<()> {
    if result.err() != expected {
        eprintln!("recreate Source close={result:?}, expected={expected:?}");
        return Err(Error::Input);
    }
    Ok(())
}
fn closed_stats(
    app: &AndroidApp,
    expected: Option<Error>,
    prepared: bool,
    live: bool,
) -> video_source::Result<Vec<i64>> {
    let s = stats(app)?;
    let code = if expected.is_some() { 7 } else { 0 };
    if s.len() != 6
        || s[2] != s[5]
        || s[3] != 1
        || s[4] != code
        || s[1] < s[2]
        || s[1] > s[2] + i64::from(live)
        || (!live && s[1] != if prepared { 0 } else { 4 })
        || s[0] != i64::from(!prepared)
    {
        return Err(Error::Input);
    }
    Ok(s)
}
fn stale_tap(
    tap: &Arc<super::Tap>,
    hub: &preview::Hub,
    settings: Settings,
    at: u64,
) -> video_source::Result<()> {
    if hub.snapshot().frame.is_some() {
        return Err(Error::Input);
    }
    // The external old tap remains held, but both actual destinations retired.
    // Do not add a fake observation to Tap's source-time counter.
    let bytes = vec![0; settings.frame_bytes().map_err(|_| Error::Input)?];
    tap.next
        .frame(settings, Color::Bt709Limited(Transfer::Bt709), at, &bytes);
    if hub.snapshot().frame.is_some() {
        return Err(Error::Input);
    }
    Ok(())
}

fn record(
    app: AndroidApp,
    generation: i32,
    mode: &str,
    pause: mpsc::Receiver<()>,
    trace: &mut StageTrace,
) -> video_source::Result<String> {
    trace.step("record-enter", None, None, "");
    let rt = runtime()?;
    let prepare_fault = generation == 2 && mode == "recreate-original-prepare-fault";
    let source_fault = generation == 2 && mode == "recreate-source-open-fault";
    let combined = matches!(
        mode,
        "recreate-combined"
            | "recreate-combined-live-error"
            | "recreate-combined-live-encode-error"
    );
    let expect_output_failure = mode == "recreate-combined-live-encode-error" && generation == 1;
    let expect_live_failure =
        (mode == "recreate-combined-live-error" && generation == 1) || expect_output_failure;
    let long_control = mode == "recreate-original-control";
    let long = combined || long_control;
    let frame_limit = if long { 40 } else { 4 };
    let root = app
        .internal_data_path()
        .ok_or(Error::Input)?
        .join("synthetic-archives")
        .join(Uuid::new_v4().to_string());
    if root.exists() {
        return Err(Error::Input);
    }
    let archive = Arc::new(Archive::open(&root).map_err(|_| Error::Input)?);
    let settings = Settings {
        width: 1280,
        height: 720,
        rate_num: 10,
        rate_den: 1,
        bitrate: 2_000_000,
    };
    let mut clock = SessionClock::new();
    clock.welcome("synthetic-source-recreation-clock");
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(2));
        let n = clock.now_ms();
        let t = clock.probe(n).ok_or(Error::Timestamp)?;
        if !clock.accept(
            t,
            n + 100.,
            n + 100.,
            n,
            "synthetic-source-recreation-clock",
        ) {
            return Err(Error::Timestamp);
        }
    }
    let participant = Uuid::new_v4();
    let mut take = RecorderTake {
        id: Uuid::new_v4(),
        command_id: Uuid::new_v4(),
        created_at: "2026-11-07T16:30:00Z".into(),
        phase: "preparing".into(),
        participants: vec![participant],
        ready: vec![],
        excluded: Default::default(),
        start_at: None,
        stop_at: None,
        markers: Vec::new(),
    };
    let plan = clock
        .prepare_take(Uuid::new_v4(), participant, take.clone())
        .map_err(|_| Error::Timestamp)?;
    let context = android_platform::Context::install(app.clone());
    trace.step("original-context-installed", None, None, "");
    let (mut worker, input, mut worker_status) = video_worker::Worker::spawn(
        archive.clone(),
        plan.clone(),
        video_worker::Spec {
            participant_name: "Synthetic Source recreation".into(),
            label: "Synthetic NV12".into(),
            settings,
        },
    )
    .map_err(Error::Worker)?;
    drop(context);
    trace.step(
        "original-owner-created-context-cleared",
        Some(&worker_status.borrow()),
        None,
        "",
    );
    if android_platform::activity().is_some() {
        return Err(Error::Input);
    }
    let prepare_result = rt.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(20),
            worker_status.wait_for(|s| s.state != video_worker::State::Preparing),
        )
        .await
        .map_err(|_| Error::Timeout)?
        .map_err(|_| Error::Thread)?;
        Ok::<_, Error>(())
    });
    trace.step(
        "original-prepare-result",
        Some(&worker_status.borrow()),
        None,
        &format!("{prepare_result:?}"),
    );
    prepare_result?;
    if prepare_fault {
        let outcome = worker.close_blocking().map_err(Error::Worker)?;
        trace.step(
            "expected-original-failure-joined",
            Some(&outcome.status),
            None,
            "",
        );
        let expected = video_worker::Error::Encoder(super::super::video_encoder::Error::Platform(
            "Android-Encoder-JNI",
            -1,
        ));
        if intentional_fault(&app) != 1 || !empty_failed(&outcome.status, expected) {
            return Err(Error::Input);
        }
        return Ok("{\"expectedOriginalPrepareFailure\":true,\"fileWorkerJoined\":true,\"sourceCreated\":false,\"contextCleared\":true,\"frames\":0,\"segments\":0,\"state\":\"Failed\",\"workerError\":\"Android-Encoder-JNI:-1\"}".into());
    }
    if worker_status.borrow().state != video_worker::State::Prepared {
        return Err(Error::Input);
    }
    trace.step(
        "synthetic-schedule-call",
        Some(&worker_status.borrow()),
        None,
        "",
    );
    let schedule_result = set_start(&app, Instant::now() + Duration::from_secs(30));
    trace.step(
        "synthetic-schedule-result",
        Some(&worker_status.borrow()),
        None,
        &format!("{schedule_result:?}"),
    );
    schedule_result?;
    trace.step(
        "source-factory-call",
        Some(&worker_status.borrow()),
        None,
        "",
    );
    let (mut source, mut state) =
        Camera::synthetic_probe(app.clone()).factory()(plan.clone(), settings, input.clone())?;
    trace.step(
        "source-factory-returned",
        Some(&worker_status.borrow()),
        Some(&state.borrow()),
        "",
    );
    let hub = preview::Hub::new();
    let (graph, mut live_worker) = if combined {
        let (graph, worker) = super::combined::Graph::new(
            app.clone(),
            settings,
            hub.clone(),
            expect_live_failure,
            expect_output_failure,
        )?;
        (Some(graph), Some(worker))
    } else {
        (None, None)
    };
    let (tap, mut samples) = if long {
        let (tx, rx) = tokio::sync::watch::channel(Vec::new());
        let next: Arc<dyn video_source::Observer> = if let Some(graph) = &graph {
            graph.clone()
        } else {
            Arc::new(live_camera::Views {
                preview: None,
                live: None,
            })
        };
        (Arc::new(super::Tap { next, frames: tx }), rx)
    } else {
        observer(&hub, None)
    };
    if source_fault {
        // Failure can finish before factory() returns. No observer is needed
        // for a test that deliberately never creates a Java capture or frame.
        trace.step(
            "observer-skipped-expected-open-failure",
            Some(&worker_status.borrow()),
            Some(&state.borrow()),
            "",
        );
    } else {
        let observe_result = source.observe(tap.clone());
        trace.step(
            "observer-result",
            Some(&worker_status.borrow()),
            Some(&state.borrow()),
            &format!("{observe_result:?}"),
        );
        observe_result?;
    }
    let source_result = rt.block_on(prepared(&mut state));
    trace.step(
        "source-prepare-result",
        Some(&worker_status.borrow()),
        Some(&state.borrow()),
        &format!("{source_result:?}"),
    );
    if source_fault {
        let expected = Error::Platform("Android-Kamera-JNI", -1);
        if intentional_fault(&app) != 2
            || source_result != Err(Error::Input)
            || *state.borrow() != video_source::State::Ended(Err(expected))
        {
            return Err(Error::Input);
        }
        source_close(rt.block_on(source.close()), Some(expected))?;
        input.fail(video_worker::Error::Interrupted);
        let outcome = worker.close_blocking().map_err(Error::Worker)?;
        trace.step(
            "expected-source-failure-joined",
            Some(&outcome.status),
            Some(&state.borrow()),
            "",
        );
        if !empty_failed(&outcome.status, video_worker::Error::Interrupted)
            || !stats(&app)?.is_empty()
        {
            return Err(Error::Input);
        }
        return Ok("{\"expectedSourceOpenFailure\":true,\"sourceRustJoined\":true,\"javaCaptureCreated\":false,\"fileWorkerJoined\":true,\"contextCleared\":true,\"frames\":0,\"segments\":0,\"state\":\"Failed\",\"sourceError\":\"Android-Kamera-JNI:-1\",\"workerError\":\"Interrupted\"}".into());
    }
    source_result?;
    let (key, callback_counters) = callback_check(&app, generation)?;
    trace.step(
        "callbacks-checked",
        Some(&worker_status.borrow()),
        Some(&state.borrow()),
        "",
    );
    let is_prepared = generation == 1 && mode == "recreate-prepared";
    let saved = generation == 2 || mode == "recreate-stopped";
    let expected_source = if generation == 1 && !saved {
        Some(lifecycle())
    } else {
        None
    };
    let mut first_us = 0;
    let mut started = None;
    let mut thumbnail = false;
    trace.step(
        "before-start",
        Some(&worker_status.borrow()),
        Some(&state.borrow()),
        "",
    );
    if !is_prepared {
        first_us = ((clock.now_ms() + 1000.) * 1000.).ceil() as u64;
        set_start(
            &app,
            plan.origin() + Duration::from_micros(first_us + 10000),
        )?;
        take.phase = "recording".into();
        take.ready.push(participant);
        take.start_at = Some(first_us as f64 / 1000. + 100.);
        let start = plan.start(&take, &clock).map_err(|_| Error::Timestamp)?;
        input.start(start.clone()).map_err(Error::Worker)?;
        source.start(start.clone())?;
        started = Some(start);
        if expect_live_failure {
            rt.block_on(frames(&mut state, &mut samples, 30))?;
            // Join the actual optional owner before Source/original finish;
            // subsequent frames must still reach original and RGB preview.
            rt.block_on(live_worker.take().ok_or(Error::Input)?.close());
            if *state.borrow() != video_source::State::Running
                || worker_status.borrow().state == video_worker::State::Failed
            {
                return Err(Error::Input);
            }
            graph
                .as_ref()
                .ok_or(Error::Input)?
                .live_joined_while_source_running()?;
        }
        rt.block_on(frames(&mut state, &mut samples, frame_limit))?;
        thumbnail = good_preview(&hub);
        if thumbnail == long_control {
            return Err(Error::Input);
        }
        if let Some(graph) = &graph {
            graph.before_close()?;
        }
    }
    if saved {
        // The existing coordinator ordering: join the orderly Source tail first,
        // then enqueue Stop behind every admitted original frame.
        source_close(rt.block_on(source.close()), None)?;
        let start = started.as_ref().ok_or(Error::Input)?;
        input
            .stop(
                start
                    .stop(
                        take.id,
                        start.server_start_ms() + (frame_limit * 100 + 10) as f64,
                        &clock,
                    )
                    .map_err(|_| Error::Timestamp)?,
            )
            .map_err(Error::Worker)?;
    }
    if generation == 1 {
        request(
            &app,
            if is_prepared {
                "prepared"
            } else if saved {
                "source-joined-stop-enqueued"
            } else {
                "running-lookahead"
            },
            &pause,
        )?;
        if !saved {
            // Observe the actual Java lifecycle failure before asking Source to
            // close. An orderly close here would fabricate a nominal last tail.
            rt.block_on(ended(&mut state))?;
            source_close(rt.block_on(source.close()), expected_source)?;
            input.fail(video_worker::Error::Interrupted);
        }
    }
    let observed = samples.borrow().clone();
    if observed.len() != if is_prepared { 0 } else { frame_limit }
        || (!is_prepared
            && (observed[0] < first_us
                || observed[0] > first_us + 20000
                || observed.windows(2).any(|w| w[1] - w[0] != 100000)))
    {
        return Err(Error::Timestamp);
    }
    retirement(key)?;
    let java = if long {
        let s = stats(&app)?;
        if s != vec![
            1,
            40,
            40,
            1,
            if expected_source.is_some() { 7 } else { 0 },
            40,
        ] {
            return Err(Error::Input);
        }
        s
    } else {
        closed_stats(&app, expected_source, is_prepared, false)?
    };
    if let Some(worker) = &mut live_worker {
        rt.block_on(worker.close());
    }
    let graph_facts = if let Some(graph) = &graph {
        graph.after_close(settings, first_us + 9_000_000)?
    } else {
        "null".into()
    };
    stale_tap(&tap, &hub, settings, first_us + 900000)?;
    let late_source_start = started
        .as_ref()
        .is_none_or(|s| source.start(s.clone()).is_err());
    if !late_source_start {
        return Err(Error::Input);
    }
    let outcome = worker.close_blocking().map_err(Error::Worker)?;
    let count = if is_prepared {
        0
    } else if saved {
        frame_limit as u64
    } else {
        frame_limit as u64 - 1
    };
    let duration = count * 100000;
    let expected_state = if is_prepared {
        video_worker::State::Failed
    } else if saved {
        video_worker::State::Saved
    } else {
        video_worker::State::Partial
    };
    let error = if saved {
        None
    } else {
        Some(video_worker::Error::Interrupted)
    };
    if outcome.status.state != expected_state
        || outcome.status.error != error
        || outcome.status.frames != count
        || (if long {
            !(1..=2).contains(&outcome.status.segments)
        } else {
            outcome.status.segments != u32::from(!is_prepared)
        })
        || outcome.status.saved_us != duration
        || outcome.status.captured_us != duration
    {
        eprintln!("recreate original status={:?}", outcome.status);
        return Err(Error::Input);
    }
    let report = archive
        .scan(plan.recording_id(), participant)
        .map_err(|_| Error::Input)?;
    if report.complete != saved
        || report.segments.len() != outcome.status.segments as usize
        || !report.uncommitted.is_empty()
    {
        return Err(Error::Input);
    }
    let mut decoded = 0;
    let mut digest = "null".to_owned();
    let mut segment_sha256 = Vec::new();
    let mut segment_frames = Vec::new();
    let mut seen = 0usize;
    for segment in &report.segments {
        let n = segment.frame_count.ok_or(Error::Input)? as usize;
        if n == 0
            || seen + n > count as usize
            || segment.media_duration_us != n as u64 * 100000
            || segment.first_frame_is_key != Some(true)
            || segment.media_start_us != observed[seen]
        {
            return Err(Error::Input);
        }
        if segment.sha256.len() != 64 || !segment.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Input);
        }
        if seen == 0 {
            digest = format!("\"{}\"", segment.sha256);
        }
        segment_sha256.push(segment.sha256.clone());
        segment_frames.push(n);
        let file = root
            .join("local")
            .join(plan.recording_id().to_string())
            .join(participant.to_string())
            .join("tracks")
            .join(segment.track_id.to_string())
            .join(segment.epoch_id.to_string())
            .join(&segment.file_name);
        let part = android_platform::call_on(&app, |e, a| {
            let text = e.new_string(
                file.to_str()
                    .ok_or(jni::errors::Error::NullPtr("Source recreation archive"))?,
            )?;
            if long {
                e.call_method(
                    a,
                    "localTakeStoredCycleCheck",
                    "(Ljava/lang/String;II)I",
                    &[
                        JValue::Object(&text),
                        JValue::Int(seen as i32),
                        JValue::Int(n as i32),
                    ],
                )?
                .i()
            } else {
                e.call_method(
                    a,
                    "localTakeStoredPrefixCheck",
                    "(Ljava/lang/String;I)I",
                    &[JValue::Object(&text), JValue::Int(n as i32)],
                )?
                .i()
            }
        })
        .ok_or(Error::Input)?;
        if part != n as i32 {
            return Err(Error::Input);
        }
        decoded += part;
        seen += n;
    }
    if seen != count as usize || decoded != count as i32 {
        return Err(Error::Input);
    }
    let bytes = vec![0; settings.frame_bytes().map_err(|_| Error::Input)?];
    let late_input = input
        .frame(
            plan.origin() + Duration::from_micros(first_us + duration + 10000),
            1,
            bytes,
        )
        .is_err();
    if !late_input {
        return Err(Error::Input);
    }
    drop(source);
    drop(worker);
    drop(archive);
    let reopened = Archive::open(&root).map_err(|_| Error::Input)?;
    let again = reopened
        .scan(plan.recording_id(), participant)
        .map_err(|_| Error::Input)?;
    if again.complete != saved
        || again.segments.len() != report.segments.len()
        || again
            .segments
            .iter()
            .map(|s| &s.sha256)
            .ne(report.segments.iter().map(|s| &s.sha256))
        || !again.uncommitted.is_empty()
    {
        return Err(Error::Input);
    }
    Ok(format!(
        concat!(
            "{{\"sourceJoined\":true,\"fileWorkerJoined\":true,\"archiveReopened\":true,\"contextCleared\":true,",
            "\"sourceError\":\"{}\",\"sourceFrames\":{},\"frames\":{},\"decoded\":{},\"savedUs\":{},\"capturedUs\":{},\"complete\":{},\"state\":\"{:?}\",",
            "\"previewRgbBeforeClose\":{},\"previewRetired\":true,\"staleTapIgnored\":true,\"lateSourceStartRejected\":{},\"lateInputRejected\":{},\"slotRetired\":true,",
            "\"callbacksTested\":{},\"callbackGenerations\":{:?},\"tokens\":{:?},\"sourceTimesUs\":{:?},\"syntheticJavaStats\":{:?},\"sha256\":{},",
            "\"archive\":\"synthetic-archives/{}\",\"recordingId\":\"{}\",\"participantId\":\"{}\",\"combined\":{},\"longControl\":{},\"graph\":{},\"segmentSha256\":{:?},\"segmentFrames\":{:?}}}"
        ),
        if expected_source.is_some() {
            "Lifecycle7"
        } else {
            "None"
        },
        observed.len(),
        count,
        decoded,
        duration,
        duration,
        saved,
        outcome.status.state,
        thumbnail,
        late_source_start,
        late_input,
        generation == 2,
        callback_counters,
        key,
        observed,
        java,
        digest,
        root.file_name().unwrap().to_str().unwrap(),
        plan.recording_id(),
        participant,
        combined,
        long_control,
        graph_facts,
        segment_sha256,
        segment_frames
    ))
}

fn live(
    app: AndroidApp,
    generation: i32,
    pause: mpsc::Receiver<()>,
) -> video_source::Result<String> {
    let rt = runtime()?;
    let origin = Instant::now();
    set_start(&app, Instant::now() + Duration::from_secs(30))?;
    let camera = localtake_native_core::live::Camera::default();
    camera.set_enabled(true);
    let context = android_platform::Context::install(app.clone());
    let (mut worker, input) =
        live_camera::Worker::spawn(camera.clone(), video_source::live_settings())
            .map_err(|_| Error::Input)?;
    drop(context);
    if android_platform::activity().is_some() {
        return Err(Error::Input);
    }
    let (mut source, mut state) = Camera::synthetic_probe(app.clone()).live_factory()(origin)?;
    rt.block_on(prepared(&mut state))?;
    let (key, callback_counters) = callback_check(&app, generation)?;
    set_start(&app, Instant::now() + Duration::from_secs(1))?;
    let hub = preview::Hub::new();
    let (tap, mut samples) = observer(&hub, Some(input));
    source.start_live(tap.clone())?;
    let mut active = camera.updates();
    rt.block_on(async {
        frames(&mut state, &mut samples, 12).await?;
        live_active(&mut state, &mut active).await?;
        Ok::<_, Error>(())
    })?;
    if !camera.state().active || !camera.state().error.is_empty() || !good_preview(&hub) {
        return Err(Error::Input);
    }
    let expected = if generation == 1 {
        Some(lifecycle())
    } else {
        None
    };
    if generation == 1 {
        request(&app, "live-active", &pause)?;
        rt.block_on(ended(&mut state))?;
    }
    source_close(rt.block_on(source.close()), expected)?;
    retirement(key)?;
    rt.block_on(worker.close());
    if camera.state().active {
        return Err(Error::Input);
    }
    stale_tap(&tap, &hub, video_source::live_settings(), 9_000_000)?;
    if camera.state().active {
        return Err(Error::Input);
    }
    let java = closed_stats(&app, expected, false, true)?;
    let observed = samples.borrow().len();
    Ok(format!(
        concat!(
            "{{\"sourceJoined\":true,\"liveWorkerJoined\":true,\"contextCleared\":true,\"sourceError\":\"{}\",",
            "\"liveIdrAccepted\":true,\"previewRgbBeforeClose\":true,\"previewRetired\":true,\"staleTapIgnored\":true,\"retired\":true,\"slotRetired\":true,",
            "\"sourceFrames\":{},\"callbacksTested\":{},\"callbackGenerations\":{:?},\"tokens\":{:?},\"syntheticJavaStats\":{:?}}}"
        ),
        if expected.is_some() {
            "Lifecycle7"
        } else {
            "None"
        },
        observed,
        generation == 2,
        callback_counters,
        key,
        java
    ))
}
fn test(
    app: AndroidApp,
    id: &str,
    generation: i32,
    mode: &str,
    pause: mpsc::Receiver<()>,
    trace: &mut StageTrace,
) -> video_source::Result<String> {
    if super::super::android_cameras::CAPTURE_SUPPORTED
        || Camera::selected("android-camera:73796e746865746963".into()).is_ok()
    {
        return Err(Error::Input);
    }
    if mode.starts_with("recreate-controller-") {
        super::controller::test(app, id, generation, mode, pause, trace)
    } else if mode == "recreate-live" {
        live(app, generation, pause)
    } else {
        record(app, generation, mode, pause, trace)
    }
}

pub(super) fn run(app: AndroidApp, id: &str, mode: &str) {
    if !matches!(
        mode,
        "recreate-prepared"
            | "recreate-running"
            | "recreate-stopped"
            | "recreate-live"
            | "recreate-combined"
            | "recreate-combined-live-error"
            | "recreate-combined-live-encode-error"
            | "recreate-original-control"
            | "recreate-original-prepare-fault"
            | "recreate-source-open-fault"
            | "recreate-controller-original"
            | "recreate-controller-live"
            | "recreate-controller-live-diagnostic"
            | "recreate-controller-capacity-diagnostic"
            | "recreate-controller-capacity-consumer"
            | "recreate-controller-live-consumer"
            | "recreate-controller-process-live"
            | "recreate-controller-process-original"
            | "recreate-controller-active-abort"
            | "recreate-controller-raw-abort"
    ) {
        return;
    }
    let generation = android_platform::call_on(&app, |e, a| {
        e.call_method(a, "localTakeSourceProbeGeneration", "()I", &[])?
            .i()
    })
    .unwrap_or(0);
    if !(1..=2).contains(&generation) {
        return;
    }
    let Some(dir) = app.internal_data_path() else {
        return;
    };
    let (pause_tx, pause_rx) = mpsc::sync_channel(1);
    let mut pause_tx = Some(pause_tx);
    let mut pause_rx = Some(pause_rx);
    let mut worker = None;
    let mut started = false;
    let mut resume_seen = false;
    let mut published = false;
    let mut paused = false;
    let mut destroyed = false;
    while !destroyed {
        app.poll_events(Some(Duration::from_millis(100)), |event| match event {
            PollEvent::Main(MainEvent::Resume { .. }) => resume_seen = true,
            PollEvent::Main(MainEvent::Pause) => paused = true,
            PollEvent::Main(MainEvent::Destroy) => destroyed = true,
            _ => {}
        });
        if paused || destroyed {
            if let Some(tx) = pause_tx.take() {
                let _ = tx.send(());
            }
        }
        let ready = resume_seen
            && !started
            && !paused
            && android_platform::call_on(&app, |e, a| {
                e.call_method(a, "localTakeSourceProbeReady", "()Z", &[])?
                    .z()
            }) == Some(true);
        if ready {
            started = true;
            let owned = app.clone();
            let id = id.to_owned();
            let mode = mode.to_owned();
            let rx = pause_rx.take().unwrap();
            worker = Some(std::thread::spawn(move || {
                let mut trace = StageTrace {
                    app: owned.clone(),
                    missed: 0,
                };
                let result = catch_unwind(AssertUnwindSafe(|| {
                    test(owned.clone(), &id, generation, &mode, rx, &mut trace)
                }))
                .unwrap_or(Err(Error::Thread));
                trace.finish(&result);
                owned.create_waker().wake();
                result
            }));
        }
        if worker.as_ref().is_some_and(|w| w.is_finished()) || destroyed {
            if let Some(w) = worker.take() {
                let joined = w.join();
                let actual_join = joined.is_ok();
                let result = joined.unwrap_or(Err(Error::Thread));
                if let Err(e) = &result {
                    eprintln!("Source recreation failed: {e:?}");
                }
                let code = if result.is_ok() && actual_join { 0 } else { 1 };
                let text = format!(
                    concat!(
                        "{{\"id\":\"{}\",\"mode\":\"{}\",\"generation\":{},\"phase\":\"{}\",\"error\":{},",
                        "\"outerWorkerJoined\":{},\"pauseObservedBeforeJoin\":{},\"destroyObservedBeforeJoin\":{},\"syntheticJavaCameraReplacement\":{},\"productionRustSource\":{},\"physicalCameraUsed\":false,\"facts\":{}}}"
                    ),
                    id,
                    mode,
                    generation,
                    if code == 0 { "succeeded" } else { "failed" },
                    code,
                    actual_join,
                    paused,
                    destroyed,
                    mode != "recreate-controller-raw-abort",
                    mode != "recreate-controller-raw-abort",
                    result.unwrap_or_else(|_| "null".into())
                );
                published = android_platform::call_on(&app, |e, a| {
                    let value = e.new_string(text)?;
                    e.call_method(
                        a,
                        "localTakeSourceRecreateComplete",
                        "(Ljava/lang/String;)V",
                        &[JValue::Object(&value)],
                    )?;
                    Ok(())
                })
                .is_some();
            }
        }
    }
    let footer = format!(
        "{{\"id\":\"{id}\",\"mode\":\"{mode}\",\"generation\":{generation},\"nativeDestroyObserved\":{destroyed},\"outerWorkerJoined\":{},\"resultPublished\":{published},\"pauseObserved\":{paused}}}",
        worker.is_none()
    );
    if let Ok(mut f) =
        std::fs::File::create_new(dir.join(format!("{id}-g{generation}-native-ended.json")))
    {
        let _ = f.write_all(footer.as_bytes()).and_then(|_| f.sync_all());
    }
}
