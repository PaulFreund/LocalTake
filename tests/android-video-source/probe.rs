//! Synthetic Java endpoint -> actual Rust source/clock/preview/live/file owners.
//! The fixture does not open or qualify Camera2 or a physical capture device.
use super::{
    android_camera_clock, android_platform, live_camera, preview,
    video_encoder::Settings,
    video_source::{self, Camera, Color, Error, Observer, Source, State},
    video_worker,
};
use jni::objects::{JLongArray, JObjectArray, JString, JValue};
use localtake_native_core::{RecorderTake, SessionClock, originals::Archive};
use slint::android::{
    AndroidApp,
    android_activity::{MainEvent, PollEvent},
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use tokio::sync::watch;
use uuid::Uuid;
mod combined;
pub(crate) mod capacity;
pub(crate) mod controller;
mod recreate;

struct Tap {
    next: Arc<dyn Observer>,
    frames: watch::Sender<Vec<u64>>,
}
impl Observer for Tap {
    fn frame(&self, s: Settings, c: Color, t: u64, b: &[u8]) {
        self.next.frame(s, c, t, b);
        self.frames.send_modify(|v| {
            if v.len() < 64 {
                v.push(t);
            }
        });
    }
    fn close(&self) {
        self.next.close();
    }
}
fn runtime() -> video_source::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .map_err(|_| Error::Thread)
}
fn set_start(app: &AndroidApp, target: Instant) -> video_source::Result<()> {
    let r = android_camera_clock::read().map_err(|_| Error::Timestamp)?;
    if r.after.duration_since(r.before) > Duration::from_millis(5) {
        return Err(Error::Timestamp);
    }
    let center = r.before + r.after.duration_since(r.before) / 2;
    let remaining = target
        .checked_duration_since(center)
        .ok_or(Error::Timestamp)?;
    let nanos = r
        .boot_ns
        .checked_add(i64::try_from(remaining.as_nanos()).map_err(|_| Error::Timestamp)?)
        .ok_or(Error::Timestamp)?;
    android_platform::call_on(app, |e, a| {
        e.call_method(a, "localTakeSyntheticStart", "(J)V", &[JValue::Long(nanos)])?;
        Ok(())
    })
    .ok_or(Error::Input)
}
fn stats(app: &AndroidApp) -> video_source::Result<Vec<i64>> {
    android_platform::call_on(app, |e, a| {
        let x = JLongArray::from(
            e.call_method(a, "localTakeSyntheticStats", "()[J", &[])?
                .l()?,
        );
        let mut b = vec![0; e.get_array_length(&x)? as usize];
        e.get_long_array_region(&x, 0, &mut b)?;
        Ok(b)
    })
    .ok_or(Error::Input)
}
async fn prepared(state: &mut watch::Receiver<State>) -> video_source::Result<()> {
    tokio::time::timeout(
        Duration::from_secs(10),
        state.wait_for(|s| *s != State::Preparing),
    )
    .await
    .map_err(|_| Error::Timeout)?
    .map_err(|_| Error::Thread)?;
    if *state.borrow() != State::Prepared {
        return Err(Error::Input);
    }
    Ok(())
}
async fn ended(state: &mut watch::Receiver<State>) -> video_source::Result<()> {
    tokio::time::timeout(
        Duration::from_secs(10),
        state.wait_for(|s| matches!(s, State::Ended(_))),
    )
    .await
    .map_err(|_| Error::Timeout)?
    .map_err(|_| Error::Thread)?;
    Ok(())
}
async fn frames(
    source: &mut watch::Receiver<State>,
    samples: &mut watch::Receiver<Vec<u64>>,
    count: usize,
) -> video_source::Result<()> {
    let result = tokio::time::timeout(Duration::from_secs(15), async {
        tokio::select! {
            biased;
            a = source.wait_for(|s| matches!(s, State::Ended(_))) => {
                let state = *a.map_err(|_| Error::Thread)?;
                Err(source_end_error(state).ok_or(Error::Input)?)
            },
            a = samples.wait_for(|v| v.len() >= count) => {
                a.map_err(|_| Error::Thread)?;
                Ok(())
            }
        }
    })
    .await
    .map_err(|_| Error::Timeout)?;
    if result.is_err() {
        eprintln!(
            "synthetic frame wait ended: state={:?}, observed={}",
            *source.borrow(),
            samples.borrow().len()
        );
    }
    result
}
fn source_end_error(state: State) -> Option<Error> {
    match state {
        State::Ended(result) => Some(result.err().unwrap_or(Error::Input)),
        _ => None,
    }
}
async fn live_active(
    source: &mut watch::Receiver<State>,
    active: &mut watch::Receiver<localtake_native_core::live::CameraState>,
) -> video_source::Result<()> {
    live_active_after(source, active, || Ok(())).await
}
// The optional callback is fixture-only: it injects a real Java mailbox failure
// after this wait has observed a running Source and inactive live destination.
// watch::changed also catches changes between this checkpoint and the await.
async fn live_active_after(
    source: &mut watch::Receiver<State>,
    active: &mut watch::Receiver<localtake_native_core::live::CameraState>,
    on_pending: impl FnOnce() -> video_source::Result<()>,
) -> video_source::Result<()> {
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut on_pending = Some(on_pending);
        loop {
            if let Some(error) = source_end_error(*source.borrow_and_update()) {
                return Err(error);
            }
            let camera = active.borrow_and_update().clone();
            if !camera.error.is_empty() {
                return Err(Error::Input);
            }
            if camera.active {
                return source_end_error(*source.borrow()).map_or(Ok(()), Err);
            }
            if let Some(inject) = on_pending.take() {
                if *source.borrow() != State::Running {
                    return Err(Error::Input);
                }
                inject()?;
            }
            tokio::select! {
                biased;
                a = source.changed() => a.map_err(|_| Error::Thread)?,
                a = active.changed() => a.map_err(|_| Error::Thread)?,
            }
        }
    })
    .await
    .map_err(|_| Error::Timeout)?
}
fn observer(
    hub: &preview::Hub,
    live: Option<live_camera::Input>,
) -> (Arc<Tap>, watch::Receiver<Vec<u64>>) {
    let (tx, rx) = watch::channel(Vec::new());
    (
        Arc::new(Tap {
            next: Arc::new(live_camera::Views {
                preview: Some(hub.source("Synthetic source".into())),
                live,
            }),
            frames: tx,
        }),
        rx,
    )
}
fn good_preview(hub: &preview::Hub) -> bool {
    hub.snapshot().frame.is_some_and(|f| {
        f.width == 320 && f.height == 180 && f.rgb.len() == 320 * 180 * 3 && !f.monochrome
    })
}
fn saved_mode(mode: &str) -> bool {
    matches!(
        mode,
        "record"
            | "jfif"
            | "jfif-switch"
            | "rotate-90"
            | "rotate-180"
            | "rotate-270"
            | "jfif-rotate-270"
    )
}
fn record(app: AndroidApp, mode: &str) -> video_source::Result<String> {
    let rt = runtime()?;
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
    clock.welcome("synthetic-source-clock");
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(2));
        let n = clock.now_ms();
        let t = clock.probe(n).ok_or(Error::Timestamp)?;
        if !clock.accept(t, n + 100., n + 100., n, "synthetic-source-clock") {
            return Err(Error::Timestamp);
        }
    }
    let participant = Uuid::new_v4();
    let mut take = RecorderTake {
        id: Uuid::new_v4(),
        command_id: Uuid::new_v4(),
        created_at: "2026-11-06T23:00:00Z".into(),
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
    let (mut worker, input, mut worker_status) = video_worker::Worker::spawn(
        archive.clone(),
        plan.clone(),
        video_worker::Spec {
            participant_name: "Synthetic source".into(),
            label: "Synthetic NV12".into(),
            settings,
        },
    )
    .map_err(Error::Worker)?;
    drop(context);
    rt.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(20),
            worker_status.wait_for(|s| s.state != video_worker::State::Preparing),
        )
        .await
        .map_err(|_| Error::Timeout)?
        .map_err(|_| Error::Thread)?;
        Ok::<_, Error>(())
    })?;
    if worker_status.borrow().state != video_worker::State::Prepared {
        return Err(Error::Input);
    }
    // Actual scheduling follows Source Prepared, as it does at the coordinator.
    set_start(&app, Instant::now() + Duration::from_secs(30))?;
    let factory = Camera::synthetic_probe(app.clone()).factory();
    let (mut source, mut state) = factory(plan.clone(), settings, input.clone())?;
    let hub = preview::Hub::new();
    let (tap, mut samples) = observer(&hub, None);
    if mode != "orientation" {
        source.observe(tap)?;
    }
    let expected = match mode {
        "orientation" => Some(Error::Input),
        "unknown" | "changed-color" | "jfif-unconfirmed" => Some(Error::Input),
        "future" => Some(Error::Timestamp),
        _ => None,
    };
    let mut start = None;
    let mut first_us = 0;
    if mode == "orientation" {
        rt.block_on(ended(&mut state))?;
    } else {
        rt.block_on(prepared(&mut state))?;
        if mode != "stop-prepared" {
            first_us = ((clock.now_ms() + 1000.) * 1000.).ceil() as u64;
            // Explicit synthetic 10-ms sensor phase after Start. No production
            // timestamp rebasing or clock/age/future/gap limit change.
            set_start(
                &app,
                plan.origin() + Duration::from_micros(first_us + 10000),
            )?;
            take.phase = "recording".into();
            take.ready.push(participant);
            take.start_at = Some(first_us as f64 / 1000. + 100.);
            let s = plan.start(&take, &clock).map_err(|_| Error::Timestamp)?;
            input.start(s.clone()).map_err(Error::Worker)?;
            source.start(s.clone())?;
            start = Some(s);
            if saved_mode(mode) {
                rt.block_on(frames(&mut state, &mut samples, 4))?;
            } else {
                rt.block_on(ended(&mut state))?;
            }
        }
    }
    let thumbnail = good_preview(&hub);
    let result = rt.block_on(source.close());
    if result.err() != expected {
        eprintln!("unexpected source close {result:?}, expected {expected:?}");
        return Err(Error::Input);
    }
    if saved_mode(mode) {
        let started = start.as_ref().ok_or(Error::Input)?;
        input
            .stop(
                started
                    .stop(take.id, started.server_start_ms() + 410., &clock)
                    .map_err(|_| Error::Timestamp)?,
            )
            .map_err(Error::Worker)?;
    } else {
        input.fail(video_worker::Error::Interrupted);
    }
    let outcome = worker.close_blocking().map_err(Error::Worker)?;
    let saved = saved_mode(mode);
    let count = if saved { 4 } else { 0 };
    if outcome.status.frames != count
        || outcome.status.state
            != if saved {
                video_worker::State::Saved
            } else {
                video_worker::State::Failed
            }
    {
        eprintln!("unexpected original status {:?}", outcome.status);
        return Err(Error::Input);
    }
    let scan = archive
        .scan(plan.recording_id(), participant)
        .map_err(|_| Error::Input)?;
    if scan.complete != saved || !scan.uncommitted.is_empty() {
        return Err(Error::Input);
    }
    let mut decoded = 0;
    if saved {
        let s = scan.segments.first().ok_or(Error::Input)?;
        if s.frame_count != Some(4) || s.media_duration_us != 400000 || !thumbnail {
            return Err(Error::Input);
        }
        let file = root
            .join("local")
            .join(take.id.to_string())
            .join(participant.to_string())
            .join("tracks")
            .join(s.track_id.to_string())
            .join(s.epoch_id.to_string())
            .join(&s.file_name);
        decoded = android_platform::call_on(&app, |e, a| {
            let p = e.new_string(file.to_str().unwrap())?;
            e.call_method(
                a,
                "localTakeStoredCheck",
                "(Ljava/lang/String;)I",
                &[JValue::Object(&p)],
            )?
            .i()
        })
        .ok_or(Error::Input)?;
        if decoded != 4 {
            return Err(Error::Input);
        }
    }
    let observed = samples.borrow().clone();
    if saved
        && (observed.len() != 4
            || observed[0] < first_us
            || observed[0] > first_us + 20000
            || observed.windows(2).any(|w| w[1] - w[0] != 100000))
    {
        return Err(Error::Timestamp);
    }
    let status = stats(&app)?;
    let released = match mode {
        "orientation" | "stop-prepared" => 0,
        "changed-color" => 2,
        "record" | "jfif" | "jfif-switch" | "rotate-90" | "rotate-180" | "rotate-270"
        | "jfif-rotate-270" => 4,
        _ => 1,
    };
    if status.len() != 6
        || status[1] != released
        || status[2] != released
        || status[3] != 1
        || status[4] != 0
        || status[5] != released
    {
        return Err(Error::Input);
    }
    drop(source);
    drop(worker);
    drop(archive);
    let reopened = Archive::open(&root).map_err(|_| Error::Input)?;
    let again = reopened
        .scan(plan.recording_id(), participant)
        .map_err(|_| Error::Input)?;
    if again.complete != saved {
        return Err(Error::Input);
    }
    Ok(format!(
        "{{\"sourceJoined\":true,\"fileWorkerJoined\":true,\"archiveReopened\":true,\"contextCleared\":true,\"sourceError\":\"{}\",\"frames\":{count},\"decoded\":{decoded},\"complete\":{saved},\"previewRgb\":{thumbnail},\"sourceTimesUs\":{observed:?},\"syntheticJavaStats\":{status:?}}}",
        match expected {
            Some(Error::Timestamp) => "Timestamp",
            Some(Error::Input) => "Input",
            _ => "None",
        }
    ))
}
fn live(app: AndroidApp) -> video_source::Result<String> {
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
    let factory = Camera::synthetic_probe(app.clone()).live_factory();
    let (mut source, mut state) = factory(origin)?;
    rt.block_on(prepared(&mut state))?;
    set_start(&app, Instant::now() + Duration::from_secs(1))?;
    let hub = preview::Hub::new();
    let (tap, mut samples) = observer(&hub, Some(input));
    source.start_live(tap)?;
    let mut active = camera.updates();
    rt.block_on(async {
        frames(&mut state, &mut samples, 12).await?;
        live_active(&mut state, &mut active).await?;
        Ok::<_, Error>(())
    })?;
    if !camera.state().active || !camera.state().error.is_empty() || !good_preview(&hub) {
        return Err(Error::Input);
    }
    rt.block_on(source.close())?;
    rt.block_on(worker.close());
    let status = stats(&app)?;
    if status.len() != 6
        || status[5] != status[2]
        || status[1] < status[5]
        || status[1] > status[5] + 1
        || status[3] != 1
        || status[4] != 0
        || camera.state().active
    {
        return Err(Error::Input);
    }
    Ok(format!(
        "{{\"sourceJoined\":true,\"liveWorkerJoined\":true,\"contextCleared\":true,\"liveIdrAccepted\":true,\"previewRgb\":true,\"retired\":true,\"sourceFrames\":{},\"syntheticJavaStats\":{status:?}}}",
        samples.borrow().len()
    ))
}
fn live_source_error(app: AndroidApp) -> video_source::Result<String> {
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
    let tokens = android_platform::call_on(&app, |e, a| {
        let array = JLongArray::from(
            e.call_method(a, "localTakeSourceProbeTokens", "()[J", &[])?
                .l()?,
        );
        let mut keys = [0; 6];
        e.get_long_array_region(&array, 0, &mut keys)?;
        Ok(keys)
    })
    .ok_or(Error::Input)?;
    set_start(&app, Instant::now() + Duration::from_secs(1))?;
    let hub = preview::Hub::new();
    // Intentionally no frames to the live owner: no codec/IDR is claimed by
    // this pending-wait test. The same real Source still produces RGB preview.
    let (tap, mut samples) = observer(&hub, None);
    source.start_live(tap.clone())?;
    rt.block_on(frames(&mut state, &mut samples, 12))?;
    if !good_preview(&hub) || camera.state().active || !camera.state().error.is_empty() {
        return Err(Error::Input);
    }
    let mut active = camera.updates();
    let mut pending = false;
    let began = Instant::now();
    let actual = rt.block_on(live_active_after(&mut state, &mut active, || {
        pending = true;
        android_platform::call_on(&app, |e, a| {
            e.call_method(a, "localTakeSyntheticFail", "()V", &[])?;
            Ok(())
        })
        .ok_or(Error::Input)
    }));
    let wait_us = began.elapsed().as_micros();
    let expected = Error::Platform("Android-Kamera", 9);
    if !pending || actual != Err(expected) || *state.borrow() != State::Ended(Err(expected)) {
        eprintln!(
            "pending live wait returned={actual:?}, Source={:?}",
            *state.borrow()
        );
        return Err(Error::Input);
    }
    if rt.block_on(source.close()) != Err(expected) {
        return Err(Error::Input);
    }
    drop(input);
    rt.block_on(worker.close());
    if !video_source::android::probe_recreated_slot_retired([tokens[3], tokens[4], tokens[5]])
        || stats(&app)? != vec![1, 12, 12, 1, 9, 12]
        || samples.borrow().len() != 12
        || camera.state().active
        || hub.snapshot().frame.is_some()
    {
        return Err(Error::Input);
    }
    let settings = video_source::live_settings();
    tap.next.frame(
        settings,
        Color::Bt709Limited(video_source::Transfer::Bt709),
        9_000_000,
        &vec![0; settings.frame_bytes().map_err(|_| Error::Input)?],
    );
    if hub.snapshot().frame.is_some() || camera.state().active {
        return Err(Error::Input);
    }
    Ok(format!(
        concat!(
            "{{\"sourceJoined\":true,\"liveWorkerJoined\":true,\"contextCleared\":true,",
            "\"pendingWaitObserved\":true,\"sourceError\":\"Android-Kamera9\",\"actualErrorReturned\":true,",
            "\"waitMicros\":{wait_us},\"sourceFrames\":12,\"liveIdrAccepted\":false,",
            "\"liveCodecsAllocated\":0,\"previewRgbBeforeClose\":true,\"staleTapIgnored\":true,",
            "\"retired\":true,\"slotRetired\":true,\"syntheticJavaStats\":[1,12,12,1,9,12]}}"
        ),
        wait_us = wait_us
    ))
}
fn test(app: AndroidApp, mode: &str) -> video_source::Result<String> {
    if android_platform::call_on(&app, |e, a| {
        e.call_method(a, "localTakeColorContracts", "()Z", &[])?.z()
    }) != Some(true)
    {
        return Err(Error::Input);
    }
    if super::android_cameras::CAPTURE_SUPPORTED
        || Camera::selected("android-camera:73796e746865746963".into()).is_ok()
    {
        return Err(Error::Input);
    }
    if mode == "live-source-error" {
        live_source_error(app)
    } else if mode == "live" || mode == "jfif-live" {
        live(app)
    } else {
        record(app, mode)
    }
}
pub(crate) fn run(app: AndroidApp) {
    let args = android_platform::call_on(&app, |e, a| {
        let x = JObjectArray::from(
            e.call_method(a, "localTakeSourceProbeArgs", "()[Ljava/lang/String;", &[])?
                .l()?,
        );
        let mut v = Vec::new();
        for i in 0..e.get_array_length(&x)? {
            let s = JString::from(e.get_object_array_element(&x, i)?);
            v.push(String::from(e.get_string(&s)?));
        }
        Ok(v)
    });
    let Some(args) = args else {
        return;
    };
    if args.len() != 2 || Uuid::parse_str(&args[0]).is_err() {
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
        let mut resumed = false;
        app.poll_events(None, |event| match event {
            PollEvent::Main(MainEvent::Resume { .. }) => resumed = true,
            PollEvent::Main(MainEvent::Destroy) => destroyed = true,
            _ => {}
        });
        if resumed && !started {
            started = true;
            let owned = app.clone();
            let mode = args[1].clone();
            let done = tx.clone();
            worker = Some(std::thread::spawn(move || {
                let result = catch_unwind(AssertUnwindSafe(|| test(owned.clone(), &mode)))
                    .unwrap_or(Err(Error::Thread));
                if let Err(e) = result.as_ref() {
                    eprintln!("source probe failure: {e:?}");
                }
                let _ = done.send(result);
                owned.create_waker().wake();
            }));
        }
        if !published {
            if let Ok(result) = rx.try_recv() {
                let joined = worker.take().is_some_and(|w| w.join().is_ok());
                let code = if result.is_ok() { 0 } else { 1 };
                let facts = result.unwrap_or_else(|_| "null".into());
                let text = format!(
                    "{{\"id\":\"{}\",\"mode\":\"{}\",\"phase\":\"{}\",\"error\":{code},\"workerJoined\":{joined},\"syntheticJavaCameraReplacement\":true,\"productionRustSource\":true,\"nativeContractsPassed\":{},\"physicalCameraUsed\":false,\"facts\":{facts}}}",
                    args[0],
                    args[1],
                    if code == 0 && joined {
                        "succeeded"
                    } else {
                        "failed"
                    },
                    code == 0 && joined
                );
                let _ = android_platform::call_on(&app, |e, a| {
                    let s = e.new_string(text)?;
                    e.call_method(
                        a,
                        "localTakeSourceProbeComplete",
                        "(Ljava/lang/String;)V",
                        &[JValue::Object(&s)],
                    )?;
                    Ok(())
                });
                published = true;
            }
        }
    }
    if let Some(worker) = worker {
        let _ = worker.join();
    }
}
