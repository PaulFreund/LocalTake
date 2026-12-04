//! Real production workers, isolated UUID archive and synthetic pixels only.
use super::super::{
    android_platform, live_camera,
    video_encoder::{Error, Result, Settings},
    video_source::{Color, Observer, Transfer},
    video_worker::{self, State, Worker},
};
use super::Outcome;
use localtake_native_core::{RecorderTake, SessionClock, originals::Archive};
use slint::android::AndroidApp;
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

pub(super) fn settings() -> Settings {
    Settings {
        width: 1280,
        height: 720,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
pub(super) fn picture(i: usize) -> Vec<u8> {
    let s = settings();
    let mut b = vec![0; s.frame_bytes().unwrap()];
    let y = s.width as usize * s.height as usize;
    b[..y].fill(32 + i as u8 * 32);
    for p in b[y..].chunks_exact_mut(2) {
        p[0] = 96;
        p[1] = 160;
    }
    b
}
pub(super) fn runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .map_err(|_| Error::State)
}
pub(super) fn test(app: AndroidApp, mode: &str, out: &mut Outcome) -> Result<()> {
    if mode == "worker-live" {
        return live(app, out);
    }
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
    clock.welcome("synthetic-worker-clock");
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(2));
        let now = clock.now_ms();
        let t = clock.probe(now).ok_or(Error::Timing)?;
        if !clock.accept(t, now + 100., now + 100., now, "synthetic-worker-clock") {
            return Err(Error::Timing);
        }
    }
    let participant = Uuid::new_v4();
    let mut take = RecorderTake {
        id: Uuid::new_v4(),
        command_id: Uuid::new_v4(),
        created_at: "2026-11-06T22:30:00Z".into(),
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
            participant_name: "Synthetic worker".into(),
            label: "Synthetic NV12".into(),
            settings: settings(),
        },
    )
    .map_err(|_| Error::State)?;
    // The global context disappears before any start/frame. The owner must use
    // its captured exact Activity, including deferred codec initialization.
    drop(context);
    let rt = runtime()?;
    rt.block_on(async {
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let state = status.borrow().state;
                if state == State::Prepared {
                    return Ok(());
                }
                if matches!(state, State::Failed | State::Partial) {
                    return Err(Error::State);
                }
                status.changed().await.map_err(|_| Error::State)?;
            }
        })
        .await
    })
    .map_err(|_| Error::Limit)??;
    take.phase = "recording".into();
    take.ready.push(participant);
    let start_us = ((clock.now_ms() + 500.) * 1000.).ceil() as u64;
    take.start_at = Some(start_us as f64 / 1000. + 100.);
    let start = plan.start(&take, &clock).map_err(|_| Error::Timing)?;
    if (start.local_start_ms() * 1000.).round() as u64 != start_us {
        return Err(Error::Timing);
    }
    input.start(start.clone()).map_err(|_| Error::State)?;
    let offsets = [0, 16667, 66667, 100000];
    let durations = [16667, 50000, 33333, 33334];
    for i in 0..4 {
        input
            .frame(
                plan.origin() + Duration::from_micros(start_us + offsets[i]),
                durations[i],
                picture(i),
            )
            .map_err(|_| Error::Input)?;
    }
    if mode == "worker-save" {
        let stop = start
            .stop(take.id, start.server_start_ms() + 133.334, &clock)
            .map_err(|_| Error::Timing)?;
        input.stop(stop).map_err(|_| Error::State)?;
    } else if mode == "worker-interrupt" {
        input.fail(video_worker::Error::Interrupted);
    } else {
        return Err(Error::Input);
    }
    // close_blocking is allowed here: this is the fixture's dedicated worker,
    // never the Activity event/UI thread. It joins codec and scoped file owner.
    let outcome = worker.close_blocking().map_err(|_| Error::State)?;
    let saved = mode == "worker-save";
    if outcome.status.frames != 4
        || outcome.status.segments != 1
        || outcome.status.saved_us != 133334
        || outcome.status.captured_us != 133334
        || outcome.status.state != if saved { State::Saved } else { State::Partial }
        || outcome.status.error
            != if saved {
                None
            } else {
                Some(video_worker::Error::Interrupted)
            }
    {
        return Err(Error::State);
    }
    let report = archive
        .scan(plan.recording_id(), participant)
        .map_err(|_| Error::Sink)?;
    if report.complete != saved || report.segments.len() != 1 || !report.uncommitted.is_empty() {
        return Err(Error::Sink);
    }
    let segment = &report.segments[0];
    if segment.frame_count != Some(4)
        || segment.media_start_us != start_us
        || segment.media_duration_us != 133334
        || segment.first_frame_is_key != Some(true)
    {
        return Err(Error::Timing);
    }
    let file = path
        .join("local")
        .join(plan.recording_id().to_string())
        .join(participant.to_string())
        .join("tracks")
        .join(segment.track_id.to_string())
        .join(segment.epoch_id.to_string())
        .join(&segment.file_name);
    let decoded = android_platform::call_on(&app, |env, activity| {
        let text = env.new_string(
            file.to_str()
                .ok_or(jni::errors::Error::NullPtr("fixture path"))?,
        )?;
        env.call_method(
            activity,
            "localTakeStoredCheck",
            "(Ljava/lang/String;)I",
            &[jni::objects::JValue::Object(&text)],
        )?
        .i()
    })
    .ok_or(Error::Bitstream)?;
    if decoded != 4 {
        return Err(Error::Bitstream);
    }
    let terminal = input
        .frame(
            plan.origin() + Duration::from_micros(start_us + 133334),
            1,
            picture(0),
        )
        .is_err()
        && input.start(start).is_err();
    drop(worker);
    drop(archive);
    let reopened = Archive::open(&path).map_err(|_| Error::State)?;
    let rescanned = reopened
        .scan(plan.recording_id(), participant)
        .map_err(|_| Error::Sink)?;
    if rescanned.complete != saved || rescanned.segments[0].sha256 != segment.sha256 || !terminal {
        return Err(Error::State);
    }
    out.integration = format!(
        "{{\"workerJoined\":true,\"archiveReopened\":true,\"contextCleared\":true,\"state\":\"{}\",\"frames\":4,\"segments\":1,\"decoded\":4,\"savedUs\":133334,\"capturedUs\":133334,\"startUs\":{start_us},\"complete\":{saved},\"terminal\":{terminal},\"sha256\":\"{}\"}}",
        if saved { "Saved" } else { "Partial" },
        segment.sha256
    );
    Ok(())
}

struct Preview(AtomicUsize);
impl Observer for Preview {
    fn frame(&self, _: Settings, _: Color, _: u64, _: &[u8]) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
    fn close(&self) {}
}
fn live(app: AndroidApp, out: &mut Outcome) -> Result<()> {
    let context = android_platform::Context::install(app);
    let camera = localtake_native_core::live::Camera::default();
    camera.set_enabled(true);
    let (mut worker, input) =
        live_camera::Worker::spawn(camera.clone(), settings()).map_err(|_| Error::State)?;
    drop(context);
    let preview = Arc::new(Preview(AtomicUsize::new(0)));
    let revision = camera.capture_revision().ok_or(Error::State)?;
    let views = input
        .clone()
        .views_at_revision(revision, Some(preview.clone()));
    // Keep sending bounded synthetic input until an actual encoded IDR is
    // admitted by the production live Source. Optional live may replace frames.
    let mut sequence = 0;
    for round in 0..2 {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !camera.state().active {
            if Instant::now() >= deadline || !camera.state().error.is_empty() {
                return Err(Error::State);
            }
            let bytes = picture(0);
            views.frame(
                settings(),
                Color::Bt709Limited(Transfer::Bt709),
                5_000_000 + sequence * 66667,
                &bytes,
            );
            sequence += 1;
            std::thread::sleep(Duration::from_millis(100));
        }
        if round == 0 {
            camera.set_enabled(false);
            camera.set_enabled(true);
            let next = camera.capture_revision().ok_or(Error::State)?;
            // Old taps cannot feed the new epoch or paint its preview.
            let before = preview.0.load(Ordering::Relaxed);
            views.frame(
                settings(),
                Color::Bt709Limited(Transfer::Bt709),
                9_000_000,
                &picture(0),
            );
            if preview.0.load(Ordering::Relaxed) != before || camera.state().active {
                return Err(Error::State);
            }
            let next_views = input.clone().views_at_revision(next, None);
            let end = Instant::now() + Duration::from_secs(20);
            while !camera.state().active {
                if Instant::now() >= end || !camera.state().error.is_empty() {
                    return Err(Error::State);
                }
                next_views.frame(
                    settings(),
                    Color::Bt709Limited(Transfer::Bt709),
                    10_000_000 + sequence * 66667,
                    &picture(0),
                );
                sequence += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    runtime()?.block_on(worker.close());
    if camera.state().active || !camera.state().error.is_empty() {
        return Err(Error::State);
    }
    out.integration = format!(
        "{{\"workerJoined\":true,\"contextCleared\":true,\"liveEpochsActive\":2,\"staleTapRejected\":true,\"previewFrames\":{},\"retired\":true}}",
        preview.0.load(Ordering::Relaxed)
    );
    Ok(())
}
