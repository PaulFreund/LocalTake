//! Opt-in actual Camera2 source fixture, restricted by its software-AVD Activity.
use super::{Color, Error, Observer, Source, State, Transfer, android};
use crate::client::{android_platform, preview, video_encoder::Settings};
use jni::objects::{JIntArray, JObjectArray, JString, JValue};
use slint::android::{
    AndroidApp,
    android_activity::{MainEvent, PollEvent},
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tokio::sync::watch;
mod clock_probe;
mod clock_rows;
mod color_bench;
pub(crate) mod color_checks;
mod color_compare;
#[path = "lease.rs"]
mod lease;
#[path = "preview_bench.rs"]
mod preview_bench;
#[path = "timing.rs"]
pub(crate) mod timing;
mod warm;

fn quote(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    )
}
struct Tap {
    settings: Settings,
    hub: Arc<preview::Hub>,
    next: Arc<dyn Observer>,
    times: Mutex<Vec<u64>>,
    preview_nanos: Mutex<Vec<u64>>,
    preview_cpu_nanos: Mutex<Vec<u64>>,
    observer_timings: Mutex<Vec<[u64; 16]>>,
    count: watch::Sender<usize>,
    total: AtomicUsize,
    last: AtomicU64,
    invalid: AtomicBool,
    preview_rgb: AtomicBool,
    closed: AtomicBool,
}
impl Tap {
    fn new(settings: Settings) -> Arc<Self> {
        let hub = Arc::new(preview::Hub::new());
        Arc::new(Self {
            settings,
            hub: hub.clone(),
            next: hub.source("Software Camera2".into()),
            times: Mutex::new(Vec::with_capacity(128)),
            preview_nanos: Mutex::new(Vec::with_capacity(32)),
            preview_cpu_nanos: Mutex::new(Vec::with_capacity(32)),
            observer_timings: Mutex::new(Vec::with_capacity(32)),
            count: watch::channel(0).0,
            total: AtomicUsize::new(0),
            last: AtomicU64::new(0),
            invalid: AtomicBool::new(false),
            preview_rgb: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        })
    }
}
impl Observer for Tap {
    fn frame(&self, s: Settings, c: Color, t: u64, b: &[u8]) {
        let observer_started = timing::Meter::new();
        let validation_started = timing::Meter::new();
        let expected = self.settings;
        if s.width != expected.width
            || s.height != expected.height
            || s.rate_num != expected.rate_num
            || s.rate_den != 1
            || b.len() != 1_382_400
            || c != Color::Bt709Limited(Transfer::Bt709)
        {
            self.invalid.store(true, Ordering::Release);
        }
        let validation = validation_started.finish();
        let preview_started = timing::Meter::new();
        self.next.frame(s, c, t, b);
        let (preview_nanos, preview_cpu_nanos) = preview_started.finish();
        let snapshot_started = timing::Meter::new();
        if self.hub.snapshot().frame.is_some_and(|f| {
            f.width > 0
                && f.width <= 320
                && f.height > 0
                && f.height <= 180
                && f.rgb.len() == (f.width * f.height * 3) as usize
                && !f.monochrome
        }) {
            self.preview_rgb.store(true, Ordering::Release);
        }
        let snapshot = snapshot_started.finish();
        let counters_started = timing::Meter::new();
        let total = self.total.fetch_add(1, Ordering::AcqRel) + 1;
        let previous = self.last.swap(t, Ordering::AcqRel);
        if total > 1 && t <= previous {
            self.invalid.store(true, Ordering::Release);
        }
        let counters = counters_started.finish();
        let metadata_started = timing::Meter::new();
        let mut times = self.times.lock().unwrap();
        if times.len() < 128 {
            times.push(t);
        }
        let mut preview = self.preview_nanos.lock().unwrap();
        if preview.len() < 32 {
            preview.push(preview_nanos);
            self.preview_cpu_nanos
                .lock()
                .unwrap()
                .push(preview_cpu_nanos);
        }
        let metadata = metadata_started.finish();
        let notification_started = timing::Meter::new();
        self.count.send_replace(total);
        let notification = notification_started.finish();
        let observed = observer_started.finish();
        // Bounded primitives only; this additional row insertion and final
        // guard drops are outside `observed`, inside Android's delivery span.
        // Keep the existing times/preview lock lifetimes across notification.
        let mut rows = self.observer_timings.lock().unwrap();
        if rows.len() < 32 {
            rows.push([
                total as u64,
                t,
                validation.0,
                validation.1,
                preview_nanos,
                preview_cpu_nanos,
                snapshot.0,
                snapshot.1,
                counters.0,
                counters.1,
                metadata.0,
                metadata.1,
                notification.0,
                notification.1,
                observed.0,
                observed.1,
            ]);
        }
    }
    fn close(&self) {
        self.next.close();
        self.closed.store(true, Ordering::Release);
    }
}
fn error(state: &watch::Receiver<State>) -> Error {
    match *state.borrow() {
        State::Ended(Err(e)) => e,
        _ => Error::Timeout,
    }
}
fn info(app: &AndroidApp) -> super::Result<Vec<i32>> {
    android_platform::call_on(app, |e, a| {
        let values = JIntArray::from(e.call_method(a, "localTakeCamera2Info", "()[I", &[])?.l()?);
        let mut out = vec![0; e.get_array_length(&values)? as usize];
        e.get_int_array_region(&values, 0, &mut out)?;
        Ok(out)
    })
    .ok_or(Error::Input)
}
fn ready(app: &AndroidApp, running: bool) -> super::Result<()> {
    android_platform::call_on(app, |e, a| {
        e.call_method(
            a,
            "localTakeCamera2Ready",
            "(Z)V",
            &[JValue::Bool(u8::from(running))],
        )?;
        Ok(())
    })
    .ok_or(Error::Input)
}
fn exercise(app: AndroidApp, mode: &str, camera: &str) -> (bool, String) {
    if crate::client::android_cameras::CAPTURE_SUPPORTED
        || super::Camera::selected("android-camera:30".into()).is_ok()
    {
        return (false, "{\"stage\":\"public-gate\"}".into());
    }
    let config = match info(&app) {
        Ok(v) if v.len() == 5 => v,
        _ => {
            return (
                false,
                "{\"stage\":\"metadata\",\"sourceError\":\"Input\"}".into(),
            );
        }
    };
    if mode == "metadata" {
        return (
            true,
            format!(
                "{{\"stage\":\"metadata-only\",\"info\":{config:?},\"sourceJoined\":false,\"frames\":0}}"
            ),
        );
    }
    let foreground = android_platform::call_on(&app, |e, a| {
        e.call_method(
            a,
            "localTakeCamera2AwaitForeground",
            "(I)Z",
            &[JValue::Int(10_000)],
        )?
        .z()
    });
    if foreground != Some(true) {
        return (
            false,
            "{\"stage\":\"foreground-readiness\",\"sourceJoined\":false,\"frames\":0}".into(),
        );
    }
    if matches!(mode, "clock-forward" | "clock-reverse") {
        return clock_probe::exercise(&app, mode == "clock-reverse");
    }
    if !matches!(config[0], 720 | 1280)
        || !matches!(config[1], 720 | 1280)
        || config[0] * config[1] != 921600
        || config[2] != 30
    {
        return (false, "{\"stage\":\"profile\"}".into());
    }
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        Ok(v) => v,
        Err(_) => return (false, "{\"stage\":\"runtime\"}".into()),
    };
    let settings = Settings {
        width: config[0] as u32,
        height: config[1] as u32,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    };
    if mode.starts_with("lease-") {
        if camera != "0" {
            return (false, "{\"stage\":\"lease-camera\"}".into());
        }
        return lease::exercise(app, mode, settings, &rt);
    }
    let prewarm = if matches!(mode, "observe-prewarm" | "pause-running-prewarm") {
        if camera != "0" {
            return (
                false,
                "{\"stage\":\"prewarm-camera\",\"sourceJoined\":false,\"frames\":0}".into(),
            );
        }
        let (complete, facts) = warm::run(&app, settings);
        if !complete {
            return (
                false,
                format!(
                    "{{\"stage\":\"synthetic-prewarm\",\"sourceJoined\":false,\"prepared\":false,\"frames\":0,\"prewarm\":{facts}}}"
                ),
            );
        }
        facts
    } else {
        "null".into()
    };
    let id = if camera == "0" {
        "android-camera:30"
    } else {
        "android-camera:31"
    }
    .to_owned();
    let worker_app = app.clone();
    let (mut source, mut state) =
        match Source::spawn_live(Instant::now(), settings, move |control| {
            android::run(worker_app, &id, control)
        }) {
            Ok(v) => v,
            Err(e) => {
                return (
                    false,
                    format!(
                        "{{\"stage\":\"spawn\",\"sourceError\":{}}}",
                        quote(&format!("{e:?}"))
                    ),
                );
            }
        };
    let tap = Tap::new(settings);
    let mut frames = tap.count.subscribe();
    let mut prepared = false;
    let mut started = false;
    let mut ready_sent = false;
    let mut actual_preview_empty_before_start = false;
    let mut stage = "prepare";
    let primary = (|| -> super::Result<()> {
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
            return Err(error(&state));
        }
        prepared = true;
        if mode == "stop-prepared" {
            stage = "stop-prepared";
            return Ok(());
        }
        if mode == "pause-prepared" {
            stage = "pause-prepared";
            ready(&app, false)?;
            ready_sent = true;
            rt.block_on(async {
                tokio::time::timeout(
                    Duration::from_secs(15),
                    state.wait_for(|s| matches!(s, State::Ended(_))),
                )
                .await
                .map_err(|_| Error::Timeout)?
                .map_err(|_| Error::Thread)?;
                Ok::<_, Error>(())
            })?;
            return Err(error(&state));
        }
        stage = "start";
        actual_preview_empty_before_start = tap.total.load(Ordering::Acquire) == 0
            && tap.hub.snapshot().frame.is_none()
            && tap.times.lock().unwrap().is_empty();
        if !actual_preview_empty_before_start {
            return Err(Error::Input);
        }
        source.start_live(tap.clone())?;
        started = true;
        stage = "frames";
        let target = if matches!(mode, "pause-running" | "pause-running-prewarm") {
            4
        } else {
            120
        };
        let reached=rt.block_on(async{tokio::time::timeout(Duration::from_secs(15),async{tokio::select!{v=frames.wait_for(|v|*v>=target)=>v.map(|_|true).map_err(|_|Error::Thread),_=state.wait_for(|s|matches!(s,State::Ended(_)))=>Ok(false)}}).await.map_err(|_|Error::Timeout)?})?;
        if !reached {
            return Err(error(&state));
        }
        if matches!(mode, "pause-running" | "pause-running-prewarm") {
            stage = "pause-running";
            ready(&app, true)?;
            ready_sent = true;
            rt.block_on(async {
                tokio::time::timeout(
                    Duration::from_secs(15),
                    state.wait_for(|s| matches!(s, State::Ended(_))),
                )
                .await
                .map_err(|_| Error::Timeout)?
                .map_err(|_| Error::Thread)?;
                Ok::<_, Error>(())
            })?;
            return Err(error(&state));
        }
        stage = "observed";
        Ok(())
    })();
    let closed = rt.block_on(source.close());
    drop(source);
    let times = tap.times.lock().unwrap().clone();
    let preview_nanos = tap.preview_nanos.lock().unwrap().clone();
    let preview_cpu_nanos = tap.preview_cpu_nanos.lock().unwrap().clone();
    let observer_timings = tap.observer_timings.lock().unwrap().clone();
    let total = tap.total.load(Ordering::Acquire);
    let truncated = total > times.len();
    let invalid = tap.invalid.load(Ordering::Acquire);
    let rgb = tap.preview_rgb.load(Ordering::Acquire);
    let observer_closed = tap.closed.load(Ordering::Acquire);
    let lifecycle = matches!(
        mode,
        "pause-prepared" | "pause-running" | "pause-running-prewarm"
    );
    let lifecycle_error = matches!(primary, Err(Error::Platform("Android-Kamera", 7)))
        || matches!(closed, Err(Error::Platform("Android-Kamera", 7)));
    let passed = prepared
        && !invalid
        && if lifecycle {
            ready_sent
                && lifecycle_error
                && (mode == "pause-prepared" || (total >= 4 && rgb && observer_closed))
        } else {
            primary.is_ok()
                && closed.is_ok()
                && (mode == "stop-prepared" || total >= 120 && rgb && observer_closed)
        };
    (
        passed,
        format!(
            "{{\"prewarm\":{prewarm},\"actualPreviewEmptyBeforeStart\":{actual_preview_empty_before_start},\"stage\":{},\"info\":{config:?},\"prepared\":{prepared},\"started\":{started},\"readySent\":{ready_sent},\"sourceJoined\":true,\"sourceError\":{},\"closeError\":{},\"frames\":{},\"timesUs\":{times:?},\"previewNanos\":{preview_nanos:?},\"previewCpuNanos\":{preview_cpu_nanos:?},\"previewCpuClock\":\"CLOCK_THREAD_CPUTIME_ID on calling source thread; MAX invalid\",\"previewTimingCapacity\":32,\"observerTimingCapacity\":32,\"observerTimingColumns\":\"frame,atUs,inputValidationWallNs,inputValidationCpuNs,productionPreviewWallNs,productionPreviewCpuNs,fixtureSnapshotValidationWallNs,fixtureSnapshotValidationCpuNs,fixtureCountersWallNs,fixtureCountersCpuNs,fixtureMetadataWallNs,fixtureMetadataCpuNs,fixtureWatchWallNs,fixtureWatchCpuNs,tapBeforeDiagnosticRowWallNs,tapBeforeDiagnosticRowCpuNs\",\"observerTimingRows\":{observer_timings:?},\"observerTimingsTruncated\":{},\"observerTimingIncludesClockCost\":true,\"observerTotalExcludesNewRowInsertionAndGuardDrops\":true,\"metadataSampleCapacity\":128,\"metadataSamplesTruncated\":{truncated},\"invalidFrame\":{invalid},\"previewRgb\":{rgb},\"observerClosed\":{observer_closed},\"lifecycleErrorObserved\":{lifecycle_error},\"originalWriterUsed\":false,\"liveEncoderUsed\":false}}",
            quote(stage),
            quote(&format!("{primary:?}")),
            quote(&format!("{closed:?}")),
            total,
            total > observer_timings.len()
        ),
    )
}
pub(crate) fn run(app: AndroidApp) {
    let args = android_platform::call_on(&app, |e, a| {
        let array = JObjectArray::from(
            e.call_method(a, "localTakeCamera2Args", "()[Ljava/lang/String;", &[])?
                .l()?,
        );
        let mut out = Vec::new();
        for i in 0..e.get_array_length(&array)? {
            let s = JString::from(e.get_object_array_element(&array, i)?);
            out.push(String::from(e.get_string(&s)?));
        }
        Ok(out)
    });
    let Some(args) = args else { return };
    if args.len() != 3
        || uuid::Uuid::parse_str(&args[0]).is_err()
        || !matches!(args[2].as_str(), "0" | "1")
    {
        return;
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
            let camera = args[2].clone();
            let done = tx.clone();
            worker = Some(std::thread::spawn(move || {
                let result =
                    catch_unwind(AssertUnwindSafe(|| exercise(owned.clone(), &mode, &camera)))
                        .unwrap_or((false, "{\"panicCaught\":true}".into()));
                let _ = done.send(result);
                owned.create_waker().wake();
            }));
        }
        if !published {
            if let Ok((passed, facts)) = rx.try_recv() {
                let joined = worker.take().is_some_and(|w| w.join().is_ok());
                let phase = if passed && joined {
                    "succeeded"
                } else {
                    "failed"
                };
                let text = format!(
                    "{{\"id\":{},\"mode\":{},\"camera\":{},\"phase\":{},\"workerJoined\":{joined},\"productionRustSource\":true,\"publicCaptureSupported\":false,\"facts\":{facts}}}",
                    quote(&args[0]),
                    quote(&args[1]),
                    quote(&args[2]),
                    quote(phase)
                );
                let _ = android_platform::call_on(&app, |e, a| {
                    let s = e.new_string(text)?;
                    e.call_method(
                        a,
                        "localTakeCamera2Complete",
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
