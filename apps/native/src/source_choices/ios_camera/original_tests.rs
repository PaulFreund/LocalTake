//! Freeze-to-source integration with explicit fake SDK and structural AVC.
//! No camera, platform encoder or normal iOS UI entry is activated.
use super::*;
use crate::video_source::macos::managed_test_source::{self as sdk, Probe};
use crate::{
    media_take,
    video_source::{Color, Observer, Source, State},
    video_worker::{self, codec::Synthetic},
};
use localtake_native_core::{
    Lifecycle, PreparedTake, Quality, StartedTake, StoppedTake,
    originals::{Archive, SourceState},
};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

async fn until(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !ready() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
async fn ready(state: &watch::Receiver<State>) {
    until(|| !matches!(*state.borrow(), State::Preparing)).await;
    assert_eq!(*state.borrow(), State::Prepared);
}
#[derive(Default)]
struct View {
    pixels: Mutex<Vec<u8>>,
    closed: AtomicBool,
}
impl Observer for View {
    fn frame(&self, settings: crate::video_encoder::Settings, _: Color, _: u64, bytes: &[u8]) {
        assert!(settings == sdk::settings(Quality::P720));
        assert!(!self.closed.load(Ordering::Acquire));
        self.pixels.lock().unwrap().push(bytes[0]);
    }
    fn close(&self) {
        self.closed.store(true, Ordering::Release);
    }
}
struct Choice {
    selection: Selection,
    probe: Arc<Probe>,
    life: Lifecycle,
}
impl Choice {
    fn new() -> Self {
        Self {
            selection: Default::default(),
            probe: Default::default(),
            life: Default::default(),
        }
    }
    fn install(&self, index: Option<usize>) {
        let live = self.probe.clone();
        let original = self.probe.clone();
        self.selection
            .lock()
            .unwrap()
            .set_ios_original_camera_with(
                index,
                Camera::selected(
                    "private-synthetic-camera-identifier".into(),
                    self.life.clone(),
                )
                .unwrap(),
                "Friendly device name".into(),
                Arc::new(move |camera, room| live.ios_live_factory(camera, room)),
                Arc::new(move |camera, room| original.ios_factory(camera, room)),
            )
            .unwrap();
    }
    fn freeze(&self) -> (Spec, Consent) {
        let (mut specs, room) = freeze(self.selection.clone()).unwrap();
        assert_eq!(specs.len(), 1);
        (specs.remove(0), room)
    }
}
impl Drop for Choice {
    fn drop(&mut self) {
        self.probe.release_stop();
    }
}
fn routes(spec: &Spec) -> (video_source::Factory, LiveFactory) {
    let Spec::IosCamera {
        source,
        live_source: Some(live),
        settings,
        label,
        ..
    } = spec
    else {
        panic!("explicit frozen iOS original spec")
    };
    assert_eq!(label, "Kamera 1");
    assert!(settings(Quality::P720) == quality_settings(Quality::P720));
    (source.clone(), live.clone())
}
struct Prepared {
    take: media_take::Take,
    plan: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    input: video_worker::Input,
    codec: Synthetic,
    archive: Arc<Archive>,
    root: tempfile::TempDir,
}
impl Prepared {
    async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let (plan, start, stop) = video_source::macos::original_tests::plans_with_span(400, 300);
        let codec = Synthetic::default();
        let take = media_take::Take::prepare(
            archive.clone(),
            plan.clone(),
            "Synthetic choice room".into(),
            vec![media_take::TrackSpec::IosCamera {
                label: "Kamera 1".into(),
                settings: sdk::settings(Quality::P720),
                orientation: video_source::ios::orientation::Orientation::Sensor,
                codec: Some(codec.clone()),
            }],
        )
        .await
        .unwrap();
        until(|| take.updates().iter().all(media_take::Updates::prepared)).await;
        let media_take::Input::Video(input) = take.inputs().remove(0) else {
            panic!("iOS video input")
        };
        Self {
            take,
            plan,
            start,
            stop,
            input,
            codec,
            archive,
            root,
        }
    }
    fn open(
        &self,
        factory: &video_source::Factory,
    ) -> video_source::Result<(Source, watch::Receiver<State>)> {
        factory(
            self.plan.clone(),
            sdk::settings(Quality::P720),
            self.input.clone(),
        )
    }
}

#[tokio::test(flavor = "current_thread")]
async fn private_original_freeze_is_inert_consumed_once_and_both_old_routes_stay_revoked() {
    let c = Choice::new();
    c.install(None);
    let unbound = c.selection.lock().unwrap().specs().remove(0);
    assert!(matches!(unbound, Spec::Video { .. }));
    let (spec, room) = c.freeze();
    let (original, live) = routes(&spec);
    assert_eq!(c.probe.prepared.load(Ordering::Acquire), 0);
    assert_eq!(c.probe.starts.load(Ordering::Acquire), 0);
    assert!(freeze(c.selection.clone()).is_none());
    let mut p = Prepared::new().await;
    drop(room);
    assert!(matches!(
        p.open(&original),
        Err(video_source::Error::Unavailable)
    ));
    assert!(matches!(
        live(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    assert!(freeze(c.selection.clone()).is_none());
    p.take.close(None).await.unwrap();
    c.install(Some(0));
    let (fresh, new_room) = c.freeze();
    routes(&fresh);
    // A factory attempt consumes its original-mute input binding, including
    // a rejected attempt. A later room must use a fresh recorder input.
    let mut p = Prepared::new().await;
    assert!(matches!(
        p.open(&original),
        Err(video_source::Error::Unavailable)
    ));
    assert!(matches!(
        live(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    assert_eq!(c.probe.prepared.load(Ordering::Acquire), 0);
    p.take.close(None).await.unwrap();
    drop(new_room);
}

#[tokio::test(flavor = "current_thread")]
async fn frozen_original_mute_survives_real_store_reopen_and_leaves_live_pixels_unmasked() {
    let c = Choice::new();
    c.install(None);
    c.selection
        .lock()
        .unwrap()
        .toggle_original_mute(Kind::Camera)
        .unwrap();
    let (spec, _room) = c.freeze();
    let (original, live) = routes(&spec);
    let mut p = Prepared::new().await;
    let (mut source, state) = p.open(&original).unwrap();
    ready(&state).await;
    p.take.start(p.start.clone()).unwrap();
    source.start(p.start.clone()).unwrap();
    until(|| c.probe.running()).await;
    let start = (p.start.local_start_ms() * 1000.).round() as u64;
    for n in 0..9 {
        let at = start + n * 1_000_000 / 30;
        tokio::time::sleep_until((p.plan.origin() + Duration::from_micros(at)).into()).await;
        c.probe.sample(&p.plan, at, n);
        until(|| p.codec.trace.lock().unwrap().pixels.len() >= n as usize).await;
    }
    source.request_close();
    source.close().await.unwrap();
    let report = p.take.close(Some(p.stop.clone())).await.unwrap();
    assert!(
        p.archive
            .scan(
                report.recording.recording_id,
                report.recording.participant_id
            )
            .unwrap()
            .complete
    );
    assert!(
        report.complete && report.coverage_verified,
        "{:?}",
        report.issues
    );
    assert_eq!(report.tracks[0].label, "Kamera 1");
    assert!(
        report.tracks[0]
            .settings
            .contains_key("nativeIosCameraInput")
    );
    let trace = p.codec.trace.lock().unwrap();
    assert_eq!(trace.pixels.len(), 9);
    assert!(trace.pixels.iter().all(|b| *b == 16));
    drop(trace);
    assert_eq!(p.take.statuses()[0].state, SourceState::Saved);
    assert!(p.take.statuses()[0].warning.as_ref().unwrap().contains('9'));
    drop(p.take);
    drop(p.input);
    drop(p.archive);
    let reopened = Archive::open(p.root.path())
        .unwrap()
        .scan(
            report.recording.recording_id,
            report.recording.participant_id,
        )
        .unwrap();
    assert!(reopened.complete && reopened.coverage_verified);
    assert_eq!(reopened.segments.len(), report.segments.len());
    let origin = Instant::now();
    let (mut preview, state) = live(origin).unwrap();
    ready(&state).await;
    let view = Arc::new(View::default());
    preview.start_live(view.clone()).unwrap();
    until(|| c.probe.running()).await;
    assert_eq!(c.probe.live_sample(origin, 77), Ok(true));
    until(|| !view.pixels.lock().unwrap().is_empty()).await;
    assert_eq!(*view.pixels.lock().unwrap(), vec![77]);
    preview.close().await.unwrap();
    assert!(view.closed.load(Ordering::Acquire));
    assert_eq!(c.probe.prepared.load(Ordering::Acquire), 2);
    assert_eq!(c.probe.stops.load(Ordering::Acquire), 2);
    assert_eq!(c.probe.drains.load(Ordering::Acquire), 2);
    assert_eq!(c.probe.disposed.load(Ordering::Acquire), 2);
}

#[tokio::test(flavor = "current_thread")]
async fn frozen_live_slot_blocks_original_until_actual_stop_drain_and_thread_join() {
    let c = Choice::new();
    c.install(None);
    let (spec, _room) = c.freeze();
    let (original, live) = routes(&spec);
    let (mut source, state) = live(Instant::now()).unwrap();
    ready(&state).await;
    source.start_live(Arc::new(View::default())).unwrap();
    until(|| c.probe.running()).await;
    let mut first = Prepared::new().await;
    c.probe.hold_stop();
    struct Release(Arc<Probe>);
    impl Drop for Release {
        fn drop(&mut self) {
            self.0.release_stop();
        }
    }
    let _release = Release(c.probe.clone());
    {
        let closing = source.close();
        tokio::pin!(closing);
        tokio::select! {_=&mut closing=>panic!("held stop completed"),_=until(||c.probe.stops.load(Ordering::Acquire)==1)=>{}}
    }
    assert_eq!(c.probe.drains.load(Ordering::Acquire), 0);
    assert_eq!(c.probe.disposed.load(Ordering::Acquire), 0);
    let (mut denied, state) = first.open(&original).unwrap();
    until(|| matches!(*state.borrow(), State::Ended(_))).await;
    assert_eq!(
        *state.borrow(),
        State::Ended(Err(video_source::Error::Unavailable))
    );
    assert_eq!(denied.close().await, Err(video_source::Error::Unavailable));
    assert_eq!(c.probe.prepared.load(Ordering::Acquire), 1);
    first.take.close(None).await.unwrap();
    c.probe.release_stop();
    source.close().await.unwrap();
    assert_eq!(c.probe.drains.load(Ordering::Acquire), 1);
    assert_eq!(c.probe.disposed.load(Ordering::Acquire), 1);
    let mut fresh = Prepared::new().await;
    let (mut admitted, state) = fresh.open(&original).unwrap();
    ready(&state).await;
    assert_eq!(c.probe.prepared.load(Ordering::Acquire), 2);
    admitted.close().await.unwrap();
    fresh.take.close(None).await.unwrap();
    assert_eq!(c.probe.drains.load(Ordering::Acquire), 2);
    assert_eq!(c.probe.disposed.load(Ordering::Acquire), 2);
}

#[tokio::test(flavor = "current_thread")]
async fn short_scene_cycle_revokes_both_frozen_routes_before_sdk_preparation() {
    let c = Choice::new();
    c.install(None);
    let (spec, _room) = c.freeze();
    let (original, live) = routes(&spec);
    c.life.suspend();
    c.life.resume();
    let mut p = Prepared::new().await;
    assert!(matches!(
        p.open(&original),
        Err(video_source::Error::Unavailable)
    ));
    assert!(matches!(
        live(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    assert_eq!(c.probe.prepared.load(Ordering::Acquire), 0);
    p.take.close(None).await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn ordinary_reselection_keeps_original_gate_and_cannot_revive_private_old_factory() {
    let c = Choice::new();
    c.install(None);
    let (spec, room) = c.freeze();
    let (old, old_live) = routes(&spec);
    drop(room);
    let live = c.probe.clone();
    c.selection
        .lock()
        .unwrap()
        .replace_ios_camera_with(
            0,
            Camera::selected("private-synthetic-camera-identifier".into(), c.life.clone()).unwrap(),
            "Same UID".into(),
            Arc::new(move |camera, room| live.ios_live_factory(camera, room)),
        )
        .unwrap();
    let (ordinary, _room) = c.freeze();
    let Spec::Video {
        source,
        live_source: Some(_),
        ..
    } = ordinary
    else {
        panic!("ordinary original gate")
    };
    let mut p = Prepared::new().await;
    assert!(matches!(
        p.open(&source),
        Err(video_source::Error::Unavailable)
    ));
    p.take.close(None).await.unwrap();
    let mut p = Prepared::new().await;
    assert!(matches!(
        p.open(&old),
        Err(video_source::Error::Unavailable)
    ));
    assert!(matches!(
        old_live(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    assert_eq!(c.probe.prepared.load(Ordering::Acquire), 0);
    p.take.close(None).await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn rejected_prestart_sample_keeps_strict_assertion_and_reports_actual_capture_state() {
    let c = Choice::new();
    c.install(None);
    let (spec, _room) = c.freeze();
    let (original, _) = routes(&spec);
    let mut p = Prepared::new().await;
    let (mut source, state) = p.open(&original).unwrap();
    ready(&state).await;
    let at = p.plan.origin().elapsed().as_micros() as u64;
    let rejected = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        c.probe.sample(&p.plan, at, 0);
    }));
    assert!(rejected.is_err());
    let diagnostic = c.probe.sample_diagnostic(&p.plan, at, 0);
    assert!(
        diagnostic.contains("index=0")
            && diagnostic.contains("phase=Some(")
            && diagnostic.contains("source=Some(")
            && diagnostic.contains("lag_us=")
    );
    assert_eq!(c.probe.starts.load(Ordering::Acquire), 0);
    assert!(p.codec.trace.lock().unwrap().pixels.is_empty());
    let closed = source.close().await;
    assert!(matches!(
        closed,
        Ok(())
            | Err(video_source::Error::Worker(
                video_worker::Error::Interrupted
            ))
    ));
    assert!(!p.take.close(None).await.unwrap().complete);
    assert_eq!(c.probe.stops.load(Ordering::Acquire), 1);
    assert_eq!(c.probe.drains.load(Ordering::Acquire), 1);
    assert_eq!(c.probe.disposed.load(Ordering::Acquire), 1);
}
