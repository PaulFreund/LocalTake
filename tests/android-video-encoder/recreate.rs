//! Actual Activity.recreate with the production codec/file workers. Synthetic
//! input only: this does not exercise Camera2, Source, or rendered Slint UI.
use super::super::{
    android_platform,
    video_encoder::{Error, Result},
    video_worker::{self, State, Worker},
};
use super::worker::{picture, runtime, settings};
use jni::objects::JValue;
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

fn request(app: &AndroidApp, checkpoint: &str, pause: &mpsc::Receiver<()>) -> Result<()> {
    android_platform::call_on(app, |e, a| {
        let text = e.new_string(checkpoint)?;
        e.call_method(
            a,
            "localTakeRecreate",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&text)],
        )?;
        Ok(())
    })
    .ok_or(Error::State)?;
    pause
        .recv_timeout(Duration::from_secs(20))
        .map_err(|_| Error::Limit)
}

fn test(app: AndroidApp, generation: i32, mode: &str, pause: mpsc::Receiver<()>) -> Result<String> {
    let path = app
        .internal_data_path()
        .filter(|p| p.is_absolute())
        .ok_or(Error::State)?
        .join("worker-archives")
        .join(Uuid::new_v4().to_string());
    if path.exists() {
        return Err(Error::State);
    }
    let archive = Arc::new(Archive::open(&path).map_err(|_| Error::Sink)?);
    let mut clock = SessionClock::new();
    clock.welcome("synthetic-recreation-clock");
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(2));
        let now = clock.now_ms();
        let token = clock.probe(now).ok_or(Error::Timing)?;
        if !clock.accept(
            token,
            now + 100.,
            now + 100.,
            now,
            "synthetic-recreation-clock",
        ) {
            return Err(Error::Timing);
        }
    }
    let participant = Uuid::new_v4();
    let mut take = RecorderTake {
        id: Uuid::new_v4(),
        command_id: Uuid::new_v4(),
        created_at: "2026-11-07T16:00:00Z".into(),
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
        .map_err(|_| Error::Timing)?;
    let context = android_platform::Context::install(app.clone());
    let (mut worker, input, mut status) = Worker::spawn(
        archive.clone(),
        plan.clone(),
        video_worker::Spec {
            participant_name: "Synthetic Activity recreation".into(),
            label: "Synthetic NV12".into(),
            settings: settings(),
        },
    )
    .map_err(|_| Error::State)?;
    drop(context);
    if android_platform::activity().is_some() {
        return Err(Error::State);
    }
    let rt = runtime()?;
    rt.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(20),
            status.wait_for(|s| s.state != State::Preparing),
        )
        .await
        .map_err(|_| Error::Limit)?
        .map_err(|_| Error::State)?;
        if status.borrow().state != State::Prepared {
            return Err(Error::State);
        }
        Ok(())
    })?;
    let prepared = generation == 1 && mode == "recreate-prepared";
    let saved = generation == 2 || mode == "recreate-stopped";
    let mut before = status.borrow().clone();
    let mut started = None;
    let mut start_us = 0;
    if prepared {
        request(&app, "prepared", &pause)?;
        input.fail(video_worker::Error::Interrupted);
    } else {
        take.phase = "recording".into();
        take.ready.push(participant);
        start_us = ((clock.now_ms() + 500.) * 1000.).ceil() as u64;
        take.start_at = Some(start_us as f64 / 1000. + 100.);
        let start = plan.start(&take, &clock).map_err(|_| Error::Timing)?;
        if (start.local_start_ms() * 1000.).round() as u64 != start_us {
            return Err(Error::Timing);
        }
        input.start(start.clone()).map_err(|_| Error::State)?;
        for (i, (offset, duration)) in [0, 16667, 66667, 100000]
            .into_iter()
            .zip([16667, 50000, 33333, 33334])
            .enumerate()
        {
            input
                .frame(
                    plan.origin() + Duration::from_micros(start_us + offset),
                    duration,
                    picture(i),
                )
                .map_err(|_| Error::Input)?;
        }
        // Only the Activity that will be recreated needs an already-observed
        // running checkpoint. The replacement generation must enqueue Stop and
        // let the production EOS drain deliver a delayed final output normally.
        if generation == 1 {
            rt.block_on(async {
                tokio::time::timeout(
                    Duration::from_secs(20),
                    status.wait_for(|s| {
                        s.frames >= 1 || matches!(s.state, State::Failed | State::Partial)
                    }),
                )
                .await
                .map_err(|_| Error::Limit)?
                .map_err(|_| Error::State)?;
                if status.borrow().frames == 0 {
                    return Err(Error::State);
                }
                Ok(())
            })?;
        }
        before = status.borrow().clone();
        if saved {
            let stop = start
                .stop(take.id, start.server_start_ms() + 133.334, &clock)
                .map_err(|_| Error::Timing)?;
            input.stop(stop).map_err(|_| Error::State)?;
        }
        if generation == 1 {
            request(
                &app,
                if saved { "stop-enqueued" } else { "running" },
                &pause,
            )?;
            if !saved {
                input.fail(video_worker::Error::Interrupted);
            }
        }
        started = Some(start);
    }
    // Dedicated fixture thread joins the actual codec and scoped file owner.
    // The Activity thread continues polling Pause/Stop/Destroy throughout.
    let outcome = worker.close_blocking().map_err(|_| Error::State)?;
    let expected_state = if prepared {
        State::Failed
    } else if saved {
        State::Saved
    } else {
        State::Partial
    };
    let expected_error = if saved {
        None
    } else {
        Some(video_worker::Error::Interrupted)
    };
    let count = if prepared { 0 } else { 4 };
    let duration = if prepared { 0 } else { 133334 };
    if outcome.status.state != expected_state
        || outcome.status.error != expected_error
        || outcome.status.frames != count
        || outcome.status.segments != u32::from(!prepared)
        || outcome.status.saved_us != duration
        || outcome.status.captured_us != duration
    {
        eprintln!(
            "recreation outcome state={:?} frames={} segments={} saved={} captured={} error={:?}",
            outcome.status.state,
            outcome.status.frames,
            outcome.status.segments,
            outcome.status.saved_us,
            outcome.status.captured_us,
            outcome.status.error
        );
        return Err(Error::State);
    }
    let report = archive
        .scan(plan.recording_id(), participant)
        .map_err(|_| Error::Sink)?;
    if report.complete != saved
        || report.segments.len() != usize::from(!prepared)
        || !report.uncommitted.is_empty()
    {
        return Err(Error::Sink);
    }
    let mut decoded = 0;
    let mut sha = None;
    if !prepared {
        let segment = &report.segments[0];
        if segment.frame_count != Some(4)
            || segment.media_start_us != start_us
            || segment.media_duration_us != 133334
            || segment.first_frame_is_key != Some(true)
        {
            return Err(Error::Timing);
        }
        sha = Some(segment.sha256.clone());
        let file = path
            .join("local")
            .join(plan.recording_id().to_string())
            .join(participant.to_string())
            .join("tracks")
            .join(segment.track_id.to_string())
            .join(segment.epoch_id.to_string())
            .join(&segment.file_name);
        decoded = android_platform::call_on(&app, |e, a| {
            let text = e.new_string(
                file.to_str()
                    .ok_or(jni::errors::Error::NullPtr("recreation file"))?,
            )?;
            e.call_method(
                a,
                "localTakeStoredCheck",
                "(Ljava/lang/String;)I",
                &[JValue::Object(&text)],
            )?
            .i()
        })
        .ok_or(Error::Bitstream)?;
        if decoded != 4 {
            return Err(Error::Bitstream);
        }
    }
    let late_frame_rejected = input
        .frame(
            plan.origin() + Duration::from_micros(start_us + duration),
            1,
            picture(0),
        )
        .is_err();
    let late_start_rejected = started.is_none_or(|start| input.start(start).is_err());
    if !late_frame_rejected || !late_start_rejected {
        return Err(Error::State);
    }
    drop(worker);
    drop(archive);
    let reopened = Archive::open(&path).map_err(|_| Error::Sink)?;
    let rescanned = reopened
        .scan(plan.recording_id(), participant)
        .map_err(|_| Error::Sink)?;
    if rescanned.complete != saved
        || rescanned.segments.len() != report.segments.len()
        || rescanned
            .segments
            .iter()
            .map(|s| &s.sha256)
            .ne(report.segments.iter().map(|s| &s.sha256))
        || !rescanned.uncommitted.is_empty()
    {
        return Err(Error::Sink);
    }
    let sha = match sha {
        Some(sha) if sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()) => {
            format!("\"{sha}\"")
        }
        None => "null".into(),
        _ => return Err(Error::State),
    };
    Ok(format!(
        concat!(
            "{{\"workerJoined\":true,\"archiveReopened\":true,\"contextCleared\":true,\"state\":\"{:?}\",",
            "\"frames\":{},\"segments\":{},\"decoded\":{},\"savedUs\":{},\"capturedUs\":{},\"startUs\":{},",
            "\"complete\":{},\"sha256\":{},\"lateFrameRejected\":{},\"lateStartRejected\":{},",
            "\"pauseCausedInterrupt\":{},\"confirmedStopSurvivedPause\":{},\"stateBeforeLifecycle\":\"{:?}\",\"framesBeforeLifecycle\":{},",
            "\"archive\":\"worker-archives/{}\",\"recordingId\":\"{}\",\"participantId\":\"{}\"}}"
        ),
        outcome.status.state,
        count,
        u32::from(!prepared),
        decoded,
        duration,
        duration,
        start_us,
        saved,
        sha,
        late_frame_rejected,
        late_start_rejected,
        generation == 1 && !saved,
        generation == 1 && saved,
        before.state,
        before.frames,
        path.file_name().unwrap().to_str().unwrap(),
        plan.recording_id(),
        participant
    ))
}

pub(super) fn run(app: AndroidApp, id: &str, mode: &str) {
    if !matches!(
        mode,
        "recreate-prepared" | "recreate-running" | "recreate-stopped"
    ) {
        return;
    }
    let generation = android_platform::call_on(&app, |e, a| {
        e.call_method(a, "localTakeEncoderProbeGeneration", "()I", &[])?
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
    let mut published = false;
    let mut pause_observed = false;
    let mut destroyed = false;
    let started_at = Instant::now();
    while !destroyed {
        let mut resume = false;
        app.poll_events(Some(Duration::from_millis(100)), |event| match event {
            PollEvent::Main(MainEvent::Resume { .. }) => resume = true,
            PollEvent::Main(MainEvent::Pause) => pause_observed = true,
            PollEvent::Main(MainEvent::Destroy) => destroyed = true,
            _ => {}
        });
        if pause_observed || destroyed || started_at.elapsed() > Duration::from_secs(60) {
            if let Some(tx) = pause_tx.take() {
                let _ = tx.send(());
            }
        }
        if resume && worker.is_none() && !published {
            let owned = app.clone();
            let mode = mode.to_owned();
            let rx = pause_rx.take().unwrap();
            worker = Some(std::thread::spawn(move || {
                let result = catch_unwind(AssertUnwindSafe(|| {
                    test(owned.clone(), generation, &mode, rx)
                }))
                .unwrap_or(Err(Error::State));
                owned.create_waker().wake();
                result
            }));
        }
        if worker.as_ref().is_some_and(|w| w.is_finished()) || destroyed {
            if let Some(w) = worker.take() {
                let joined = w.join();
                let thread_joined = joined.is_ok();
                let result = joined.unwrap_or(Err(Error::State));
                if let Err(e) = &result {
                    eprintln!("Activity recreation failed: {e:?}");
                }
                let code = match result.as_ref().err() {
                    None => 0,
                    Some(Error::Input) => 1,
                    Some(Error::Limit) => 2,
                    Some(Error::State) => 3,
                    Some(Error::Bitstream) => 4,
                    Some(Error::Timing) => 5,
                    Some(Error::Sink) => 6,
                    Some(Error::Platform(_, code)) => *code,
                };
                let json = format!(
                    concat!(
                        "{{\"id\":\"{}\",\"mode\":\"{}\",\"generation\":{},\"phase\":\"{}\",\"error\":{},",
                        "\"outerWorkerJoined\":{},\"pauseObservedBeforeJoin\":{},\"destroyObservedBeforeJoin\":{},",
                        "\"syntheticOnly\":true,\"productionVideoWorker\":true,\"cameraOrSourceUsed\":false,\"integration\":{}}}"
                    ),
                    id,
                    mode,
                    generation,
                    if result.is_ok() && thread_joined {
                        "succeeded"
                    } else {
                        "failed"
                    },
                    code,
                    thread_joined,
                    pause_observed,
                    destroyed,
                    result.unwrap_or_else(|_| "null".into())
                );
                let receipt = android_platform::call_on(&app, |e, a| {
                    let text = e.new_string(json)?;
                    e.call_method(
                        a,
                        "localTakeRecreateComplete",
                        "(Ljava/lang/String;)V",
                        &[JValue::Object(&text)],
                    )?;
                    Ok(())
                });
                published = receipt.is_some();
            }
        }
    }
    // onDestroy's Java super call waits for this native entry point to return.
    // File-only footer: no UI operation after the Destroy event.
    let footer = format!(
        concat!(
            "{{\"id\":\"{}\",\"mode\":\"{}\",\"generation\":{},\"nativeDestroyObserved\":{},",
            "\"outerWorkerJoined\":{},\"resultPublished\":{},\"pauseObserved\":{}}}"
        ),
        id,
        mode,
        generation,
        destroyed,
        worker.is_none(),
        published,
        pause_observed
    );
    if let Ok(mut f) =
        std::fs::File::create_new(dir.join(format!("{id}-g{generation}-native-ended.json")))
    {
        let _ = f.write_all(footer.as_bytes()).and_then(|_| f.sync_all());
    }
}
