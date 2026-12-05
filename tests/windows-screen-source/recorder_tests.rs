use super::*;
use crate::media_take::MAX_TRACKS;
use crate::{
    screen_frame,
    screen_source::fixture,
    screen_source::{self, Screen},
};
use localtake_native_core::{
    RecorderTake, SessionClock,
    originals::{Archive, Kind},
};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, atomic::AtomicBool},
    time::Duration,
};
type Proof = Arc<(Mutex<Option<screen_source::Completion>>, Condvar)>;
async fn prepared(
    root: &Path,
    screen: &Screen,
) -> (
    Take,
    Arc<Archive>,
    SessionClock,
    RecorderTake,
    PreparedTake,
    Proof,
) {
    let (clock, wire, plan) = fixture::clock();
    let archive = Arc::new(Archive::open(root).unwrap());
    let specs = [Spec::Screen {
        source: screen.clone(),
        label: "Bildschirm 1".into(),
    }];
    let mut take = Take::default();
    take.begin(plan.clone(), Quality::P720, &specs, None).unwrap();
    let tracks = take.tracks().unwrap().unwrap();
    assert!(matches!(tracks[0], media_take::TrackSpec::Screen { .. }));
    let writer = media_take::Take::prepare(
        archive.clone(),
        plan.clone(),
        "Synthetic Screen provider".into(),
        tracks,
    )
    .await
    .unwrap();
    take.attach(writer, &Default::default(), &Default::default())
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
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
    let Some(Provider::Screen(source, _)) = &take.slots[0].provider else {
        panic!("Screen provider missing")
    };
    let proof = source.join_proof();
    take.acknowledged = true;
    (take, archive, clock, wire, plan, proof)
}
fn completion(proof: &Proof) -> serde_json::Value {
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
    json!({"end":c.end.map_err(|e|e.to_string()),"sourceFrames":c.source_frames,"pictures":c.presentation_pictures,"heldPictures":c.held_pictures,"firstSource":c.first_source,"lastSource":c.last_source,"actualSourceThreadJoined":c.actual_source_thread_joined,"capture":{"actualThreadJoined":n.actual_thread_joined,"published":n.published,"overwritten":n.overwritten,"frameLeases":n.frame_leases,"framesClosed":n.frames_closed,"closeErrors":n.frame_close_errors,"sessionClosed":n.session_closed,"poolClosed":n.pool_closed,"handlersRemoved":n.handlers_removed}})
}
fn start(
    take: &mut Take,
    clock: &SessionClock,
    plan: &PreparedTake,
    mut wire: RecorderTake,
) -> (StartedTake, u64) {
    let at = ((clock.now_ms() + 350.) * 1000.).ceil() as u64;
    wire.phase = "recording".into();
    wire.ready = vec![plan.participant_id()];
    wire.start_at = Some(at as f64 / 1000. + 500.);
    let started = plan.start(&wire, clock).unwrap();
    take.start(started.clone()).unwrap();
    take.recording = true;
    (started, at)
}
async fn until(plan: &PreparedTake, at: u64) {
    tokio::time::sleep_until(tokio::time::Instant::from_std(
        plan.origin() + Duration::from_micros(at),
    ))
    .await;
}
#[test]
#[ignore = "Explicit own-window production Source/Recorder test. Fresh root, no real room/device/desktop."]
fn owns_static_source_and_recorder_through_cancelled_stop_and_partial_interrupt() {
    let root = fixture::fresh_root();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(run(root));
}
async fn run(root: PathBuf) {
    let mut window = fixture::Fixture::create();
    let selected = window.selected.as_ref().unwrap().clone();
    assert_eq!(window.pid, std::process::id());
    assert!(matches!(
        Screen::new(selected.clone(), screen_frame::Color::Unconfirmed),
        Err(screen_source::Error::Frame(screen_frame::Error::Color))
    ));
    assert!(!selected.busy());
    let screen = Screen::new(selected.clone(), screen_frame::Color::OpaqueSdrSrgb709).unwrap();
    let selection: crate::source_choices::Selection = Default::default();
    {
        let mut c = selection.lock().unwrap();
        c.set_screen(Some(screen.clone())).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c.rows(), vec!["Bildschirm · Freigegebene Auswahl"]);
        assert_eq!(c.camera_rows(), vec![false]);
        assert!(!c.has_camera());
        assert!(c.choose_live(true).is_err());
        assert!(
            c.toggle_original_mute(crate::devices::Kind::Camera)
                .is_err()
        );
    }
    let (frozen, consent) = crate::source_choices::freeze(selection.clone()).unwrap();
    assert!(matches!(&frozen[0],Spec::Screen{label,..} if label=="Bildschirm 1"));
    assert!(selection.lock().unwrap().set_screen(None).is_err());
    drop(consent);
    selection.lock().unwrap().clear().unwrap();
    assert_eq!(selection.lock().unwrap().len(), 0);
    assert!(
        matches!(&frozen[0],Spec::Screen{source,..} if source.settings(Quality::P720).unwrap().width==640)
    );
    drop(frozen);
    {
        let mut c = selection.lock().unwrap();
        c.set_screen(Some(screen.clone())).unwrap();
        for i in 0..MAX_TRACKS - 1 {
            c.add(
                crate::devices::Kind::Input,
                format!("synthetic-screen-limit-{i}"),
                "Synthetic only".into(),
            )
            .unwrap();
        }
        assert_eq!(c.len(), MAX_TRACKS);
        assert!(
            c.add(
                crate::devices::Kind::Input,
                "synthetic-screen-over-limit".into(),
                "Synthetic only".into()
            )
            .is_err()
        );
        c.remove(MAX_TRACKS - 1).unwrap();
        assert_eq!(c.len(), MAX_TRACKS - 1);
        c.clear().unwrap();
    }
    assert!(!selected.busy());
    drop(selection);
    assert_eq!(
        (
            screen.settings(Quality::P720).unwrap().width,
            screen.settings(Quality::P720).unwrap().height
        ),
        (640, 360)
    );
    // Wrong writer identity must be rejected before any source thread/capture.
    let (_, wire, plan) = fixture::clock();
    let camera_archive = Arc::new(Archive::open(root.join("wrong-binding")).unwrap());
    let mut camera = media_take::Take::prepare(
        camera_archive.clone(),
        plan.clone(),
        "Synthetic binding".into(),
        vec![media_take::TrackSpec::Video {
            label: "Kamera 1".into(),
            settings: screen.settings(Quality::P720).unwrap(),
        }],
    )
    .await
    .unwrap();
    let media_take::Input::Video(input) = camera.inputs()[0].clone() else {
        panic!("video input")
    };
    assert!(matches!(
        screen.open(plan, Quality::P720, input),
        Err(screen_source::Error::Writer(
            crate::video_worker::Error::Input
        ))
    ));
    assert!(!selected.busy());
    camera.close(None).await.unwrap();
    drop((camera, camera_archive, wire));
    // Prepared static source blocks on events. Busy attempt never replaces it.
    let (mut prepared_owner, archive, _, _, plan, proof) =
        prepared(&root.join("prepared-cancel"), &screen).await;
    let media_take::Input::Video(input) =
        prepared_owner.worker.as_ref().unwrap().inputs()[0].clone()
    else {
        panic!("screen input")
    };
    let (mut busy, mut state) = screen.open(plan.clone(), Quality::P720, input).unwrap();
    tokio::time::timeout(
        Duration::from_secs(3),
        state.wait_for(|s| matches!(s, screen_source::State::Ended(_))),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(matches!(
        busy.close().await.unwrap().end,
        Err(screen_source::Error::Capture(
            crate::screen_capture::Error::Busy
        ))
    ));
    assert!(selected.busy());
    drop(busy);
    let (tx, updates) = watch::channel(RecorderSnapshot::default());
    prepared_owner
        .finish(&tx, None, "Synthetic preparation cancelled".into(), false)
        .await;
    assert!(!selected.busy());
    let preparation = completion(&proof);
    assert_eq!(preparation["pictures"], 0);
    assert!(proof.0.lock().unwrap().unwrap().end.is_ok());
    assert!(
        archive
            .scan(plan.recording_id(), plan.participant_id())
            .unwrap()
            .segments
            .is_empty()
    );
    drop((prepared_owner, archive, updates, tx));
    // Stop is supplied at the actual end, not preinstalled into the source.
    let (mut owner, archive, clock, wire, plan, proof) =
        prepared(&root.join("recorded"), &screen).await;
    let (started, start_us) = start(&mut owner, &clock, &plan, wire);
    let stop_us = start_us + 6_250_001;
    until(&plan, start_us + 2_250_000).await;
    window.change();
    until(&plan, start_us + 4_800_000).await;
    let checkpoint = archive
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    assert!(checkpoint.segments.len() >= 1 && !checkpoint.complete);
    until(&plan, stop_us).await;
    let delivered = plan.origin().elapsed().as_micros() as u64;
    assert!(
        delivered - stop_us < 25_000,
        "Stop fixture itself delivered too late"
    );
    let stop = started
        .stop(plan.recording_id(), stop_us as f64 / 1000. + 500., &clock)
        .unwrap();
    let (tx, updates) = watch::channel(RecorderSnapshot::default());
    assert!(
        tokio::time::timeout(
            Duration::from_millis(5),
            owner.finish(&tx, Some(stop.clone()), String::new(), true)
        )
        .await
        .is_err()
    );
    assert!(owner.slots[0].provider.is_some() && owner.worker.is_some());
    assert!(proof.0.lock().unwrap().is_none());
    assert!(selected.busy());
    assert!(
        !archive
            .scan(plan.recording_id(), plan.participant_id())
            .unwrap()
            .complete
    );
    // Resume after the source really exited, not only while its join is held.
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(proof.0.lock().unwrap().unwrap().actual_source_thread_joined);
    assert!(!selected.busy());
    assert!(
        !archive
            .scan(plan.recording_id(), plan.participant_id())
            .unwrap()
            .complete
    );
    owner.finish(&tx, Some(stop), String::new(), true).await;
    assert!(!selected.busy());
    let report = archive
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    assert!(report.complete);
    assert_eq!(report.tracks[0].kind, Kind::Screen);
    assert_eq!(
        report
            .segments
            .iter()
            .map(|s| s.media_duration_us)
            .sum::<u64>(),
        6_250_001
    );
    assert!(report.segments.len() >= 3);
    assert!(
        report
            .segments
            .iter()
            .all(|s| s.media_duration_us <= 4_000_000)
    );
    let joined = completion(&proof);
    assert_eq!(joined["sourceFrames"], 2);
    assert!(joined["heldPictures"].as_u64().unwrap() >= 10);
    assert_eq!(updates.borrow().phase, Phase::Finished);
    assert_eq!(
        updates.borrow().status.as_ref().unwrap().state,
        SourceState::Saved
    );
    fs::create_dir(root.join("video-export")).unwrap();
    let export = archive
        .export_video(
            plan.recording_id(),
            plan.participant_id(),
            &root.join("video-export"),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert!(export.timeline.source_complete && export.timeline.coverage_verified);
    let ids = (plan.recording_id(), plan.participant_id());
    drop((owner, archive, updates, tx));
    let reopened = Archive::open(root.join("recorded"))
        .unwrap()
        .scan(ids.0, ids.1)
        .unwrap();
    assert!(reopened.complete && reopened.segments == report.segments);
    // Interrupt uses abort rather than a fabricated successful Stop.
    let (mut interrupted, archive, clock, wire, plan, interrupt_proof) =
        prepared(&root.join("interrupted"), &screen).await;
    let (_, at) = start(&mut interrupted, &clock, &plan, wire);
    until(&plan, at + 2_800_000).await;
    interrupted.retire(0, "Synthetic Screen interruption".into());
    let (tx, state) = watch::channel(RecorderSnapshot::default());
    interrupted
        .finish(&tx, None, "Synthetic interruption".into(), false)
        .await;
    assert!(!selected.busy());
    let partial = archive
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    assert!(!partial.complete && !partial.segments.is_empty());
    assert_eq!(
        state.borrow().status.as_ref().unwrap().state,
        SourceState::Partial
    );
    let interrupted_join = completion(&interrupt_proof);
    drop((interrupted, archive, state, tx));
    drop((screen, selected));
    window.close();
    fixture::write(&root,"consent-proof.json",&serde_json::to_vec_pretty(&json!({"distinctScreenSpec":true,"frozenLabel":"Bildschirm 1","lockedReplacementRejected":true,"immutableFactorySurvivesSelectionClear":true,"cameraLiveAndMaskConsentRejectedForScreenOnlySelection":true,"sharedEightTrackLimit":true,"removeAndClearWork":true,"noCaptureOpenedBySelectionOrFreeze":true,"normalUiBindingStillPending":true})).unwrap());
    fixture::write(&root,"result.json",&serde_json::to_vec_pretty(&json!({"ownProcessId":std::process::id(),"targetProcessId":window.pid,"wrongCameraBindingRejectedBeforeCapture":true,"unconfirmedColorRejectedBeforeCapture":true,"busyDoesNotReplaceOwner":true,"preparedCancel":preparation,"recorded":{"startUs":start_us,"stopUs":stop_us,"stopDeliveredUs":delivered,"durationUs":6250001,"finishAwaitCancelledAndResumed":true,"source":joined,"checkpoint":{"segments":checkpoint.segments.len(),"complete":checkpoint.complete},"complete":report.complete,"reopenedComplete":reopened.complete,"segments":report.segments,"videoExport":export},"interrupted":{"complete":partial.complete,"segments":partial.segments,"source":interrupted_join},"creationQueueShutdown":true,"targetThreadJoined":true,"normalUiRecordingEnabled":false,"normalConsentAndLivePending":true,"syntheticRoomClock":true,"realRoomTransportOpened":false})).unwrap());
}
