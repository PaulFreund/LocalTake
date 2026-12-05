//! A real Recorder Take and native Screen source inside a held session thread.
//! Audio/camera factories below are synthetic and open no physical device.
use super::*;
use crate::{screen_source, source_choices};
use localtake_native_core::originals::Archive;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Shared {
    pub ready: AtomicBool,
    pub close_at: Mutex<Option<Instant>>,
    pub stopped: AtomicUsize,
    pub audio_closed: AtomicBool,
    pub video_closed: AtomicBool,
    pub cancelled_finish: AtomicBool,
    pub runtime_dropped: AtomicBool,
    pub result: Mutex<Option<Value>>,
    pub events: Mutex<Vec<&'static str>>,
    audio: (Mutex<bool>, Condvar),
    video: (Mutex<bool>, Condvar),
}
impl Shared {
    pub(crate) fn release_audio(&self) {
        *self.audio.0.lock().unwrap() = true;
        self.audio.1.notify_all();
    }
    pub(crate) fn release_video(&self) {
        *self.video.0.lock().unwrap() = true;
        self.video.1.notify_all();
    }
    fn hold(&self, audio: bool) {
        self.events.lock().unwrap().push(if audio {
            "audio-stop-observed"
        } else {
            "camera-stop-observed"
        });
        self.stopped.fetch_add(1, Ordering::AcqRel);
        let gate = if audio { &self.audio } else { &self.video };
        let mut released = gate.0.lock().unwrap();
        while !*released {
            released = gate.1.wait(released).unwrap();
        }
        if audio {
            self.audio_closed.store(true, Ordering::Release);
        } else {
            self.video_closed.store(true, Ordering::Release);
        }
    }
}
pub(crate) fn spawn(
    selection: source_choices::Selection,
    stopped: tokio::sync::oneshot::Receiver<()>,
    root: PathBuf,
    mixed: bool,
    shared: Arc<Shared>,
) -> std::thread::JoinHandle<std::io::Result<()>> {
    std::thread::Builder::new()
        .name("localtake-session-close-test".into())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(run(selection, stopped, root, mixed, shared.clone()));
            drop(runtime);
            shared.events.lock().unwrap().push("runtime-dropped");
            shared.runtime_dropped.store(true, Ordering::Release);
            Ok(())
        })
        .unwrap()
}
async fn run(
    selection: source_choices::Selection,
    stopped: tokio::sync::oneshot::Receiver<()>,
    root: PathBuf,
    mixed: bool,
    shared: Arc<Shared>,
) {
    let (mut specs, consent) = source_choices::freeze(selection).unwrap();
    assert!(matches!(&specs[..], [Spec::Screen { .. }]));
    if mixed {
        let held = shared.clone();
        specs.push(Spec::Audio {
            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
            device_id: None,
            label: "Synthetic held microphone".into(),
            live_source: None,
            source: Arc::new(move |plan| {
                let held = held.clone();
                audio_source::Source::spawn(plan, move |control| {
                    let format = audio_source::Format::parse(&[
                        3, 0, 1, 0, 128, 187, 0, 0, 0, 238, 2, 0, 4, 0, 32, 0, 0, 0,
                    ])
                    .unwrap();
                    control.prepared(format)?;
                    control.wait_capture();
                    held.hold(true);
                    Ok(())
                })
            }),
        });
        let held = shared.clone();
        specs.push(Spec::Video {
            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
            device_id: None,
            label: "Synthetic held camera".into(),
            live_source: None,
            settings: quality_settings,
            source: Arc::new(move |plan, settings, input| {
                let held = held.clone();
                video_source::Source::spawn(plan, settings, input, move |control| {
                    control.prepared();
                    control.wait_capture();
                    held.hold(false);
                    Ok(())
                })
            }),
        });
    }
    let (clock, mut wire, plan) = screen_source::fixture::clock();
    let archive = Arc::new(Archive::open(root.join("original")).unwrap());
    let mut take = Take::default();
    take.begin(plan.clone(), Quality::P720, &specs, None).unwrap();
    let tracks = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(tracks) = take.tracks().unwrap() {
                break tracks;
            }
            let (_, _, open) = changed(&mut take.slots).await;
            assert!(open);
        }
    })
    .await
    .unwrap();
    let writer = media_take::Take::prepare(
        archive.clone(),
        plan.clone(),
        "Own session close fixture".into(),
        tracks,
    )
    .await
    .unwrap();
    take.attach(writer, &Default::default(), &Default::default())
        .unwrap();
    tokio::time::timeout(Duration::from_secs(8), async {
        while !take.prepared() {
            let (i, source, open) = changed(&mut take.slots).await;
            assert!(open);
            if source {
                assert!(take.slots[i].provider.as_ref().unwrap().ended().is_none());
            }
        }
    })
    .await
    .unwrap();
    take.acknowledged = true;
    let Some(Provider::Screen(source, _)) = &take.slots[0].provider else {
        panic!("Screen source")
    };
    let proof = source.join_proof();
    if !mixed {
        let at = ((clock.now_ms() + 350.) * 1000.).ceil() as u64;
        wire.phase = "recording".into();
        wire.ready = vec![plan.participant_id()];
        wire.start_at = Some(at as f64 / 1000. + 500.);
        take.start(plan.start(&wire, &clock).unwrap()).unwrap();
        take.recording = true;
        *shared.close_at.lock().unwrap() =
            Some(plan.origin() + Duration::from_micros(at + 2_800_000));
    }
    shared.events.lock().unwrap().push("recorder-prepared");
    shared.ready.store(true, Ordering::Release);
    stopped.await.unwrap();
    shared.events.lock().unwrap().push("session-stop-received");
    let before = archive
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    if !mixed {
        assert!(!before.segments.is_empty() && !before.complete);
    }
    let (updates, _state) = watch::channel(RecorderSnapshot::default());
    if mixed {
        assert!(
            tokio::time::timeout(
                Duration::from_millis(5),
                take.finish(
                    &updates,
                    None,
                    "Synthetic close in preparation".into(),
                    false
                )
            )
            .await
            .is_err()
        );
        assert!(take.worker.is_some() && take.slots.iter().any(|s| s.provider.is_some()));
        shared
            .events
            .lock()
            .unwrap()
            .push("recorder-finish-await-cancelled");
        shared.cancelled_finish.store(true, Ordering::Release);
    }
    take.finish(&updates, None, "Application closing".into(), false)
        .await;
    let c = proof.0.lock().unwrap().unwrap();
    let n = c.capture.unwrap();
    assert!(
        c.actual_source_thread_joined
            && n.actual_thread_joined
            && n.session_closed
            && n.pool_closed
            && n.handlers_removed
    );
    assert_eq!(n.frame_leases, n.frames_closed);
    assert_eq!(n.frame_close_errors, 0);
    let after = archive
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    assert!(!after.complete);
    if mixed {
        assert!(after.segments.is_empty());
        assert!(
            shared.audio_closed.load(Ordering::Acquire)
                && shared.video_closed.load(Ordering::Acquire)
        );
    } else {
        assert!(!after.segments.is_empty());
        assert!(c.presentation_pictures > 0);
    }
    let result = json!({"mixedPrepared":mixed,"activeScreenInterrupted":!mixed,"syntheticClock":true,"roomTransport":false,
      "capture":{"actualThreadJoined":n.actual_thread_joined,"frameLeases":n.frame_leases,"framesClosed":n.frames_closed,"closeErrors":n.frame_close_errors,"sessionClosed":n.session_closed,"poolClosed":n.pool_closed,"handlersRemoved":n.handlers_removed},
      "source":{"actualThreadJoined":c.actual_source_thread_joined,"sourceFrames":c.source_frames,"pictures":c.presentation_pictures,"held":c.held_pictures},
      "archive":{"complete":after.complete,"segments":after.segments.len(),"durationsUs":after.segments.iter().map(|s|s.media_duration_us).collect::<Vec<_>>()},
      "audioJoined":mixed,"cameraJoined":mixed,"cancelledFinishAwait":mixed});
    drop((take, specs, consent, archive, updates));
    shared
        .events
        .lock()
        .unwrap()
        .push("recorder-and-consent-dropped");
    *shared.result.lock().unwrap() = Some(result);
}
