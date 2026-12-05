use super::*;
use crate::{
    screen_source::{Screen, fixture},
    source_choices,
};
use localtake_native_core::originals::Archive;
use serde_json::json;
use std::{sync::Arc, time::Duration};

async fn active(screen: &localtake_native_core::live::Screen) {
    let mut updates = screen.updates();
    tokio::time::timeout(Duration::from_secs(7), async {
        loop {
            let state = updates.borrow_and_update().clone();
            assert!(state.error.is_empty(), "{}", state.error);
            if state.active {
                break;
            }
            updates.changed().await.unwrap();
        }
    })
    .await
    .expect("Screen encoder did not publish");
}
fn packets(proof: &[(u64, bool, usize)]) {
    assert!(proof.len() >= 4, "{proof:?}");
    assert!(proof.iter().all(|(_, _, n)| *n > 0 && *n <= 1024 * 1024));
    assert!(proof.windows(2).all(|p| p[1].0 > p[0].0));
    assert!(
        proof.iter().filter(|p| p.1).count() >= 2,
        "Static input must refresh IDR: {proof:?}"
    );
}
fn capture(
    proof: &Arc<(
        std::sync::Mutex<Option<crate::idle_screen::platform::Completion>>,
        std::sync::Condvar,
    )>,
) -> serde_json::Value {
    let out = proof.0.lock().unwrap().clone().unwrap();
    let c = out.capture.unwrap();
    assert!(out.end.is_ok(), "{:?}", out.end);
    assert!(
        out.actual_source_thread_joined
            && c.actual_thread_joined
            && c.session_closed
            && c.pool_closed
            && c.handlers_removed
    );
    assert_eq!(c.frame_leases, c.frames_closed);
    assert_eq!(c.frame_close_errors, 0);
    json!({"actualSourceJoin":true,"actualCaptureJoin":true,"frameLeases":c.frame_leases,"closedFrames":c.frames_closed,"nativePublished":c.published,"nativeReplaced":c.overwritten})
}
#[test]
#[ignore = "Explicit own-window guarded capture/encoder/original handover. Fresh root required."]
fn native_screen_live_static_pause_original_handover_and_failure_isolation() {
    let root = fixture::fresh_root();
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let mut window = fixture::Fixture::create();
        assert_eq!(window.pid, std::process::id());
        let selected = window.selected.as_ref().unwrap().clone();
        let source = Screen::guarded_sdr(selected.clone()).unwrap();
        let selection: source_choices::Selection = Default::default();
        {
            let mut c = selection.lock().unwrap();
            assert!(c.choose_screen_live(true).is_err());
            c.set_screen(Some(source.clone())).unwrap();
            assert!(!c.screen_live_requested());
            c.choose_screen_live(true).unwrap();
            assert!(c.choose_live(true).is_err());
        }
        let (specs, mut consent) = source_choices::freeze(selection.clone()).unwrap();
        let screen = localtake_native_core::live::Screen::default();
        let camera = localtake_native_core::live::Camera::default();
        consent.bind_screen(screen.clone()); consent.bind_live(camera.clone());
        assert!(screen.state().allowed && screen.state().enabled && !camera.state().allowed);
        assert!(selection.lock().unwrap().choose_screen_live(false).is_err());
        let (clock, mut wire, plan) = fixture::clock();
        let mut idle = IdleScreen::new(&specs);
        idle.reconcile(plan.origin(), &screen, ||true).await;
        let first = idle.proof();
        active(&screen).await;
        tokio::time::sleep(Duration::from_millis(2600)).await;
        let first_packets = idle.packet_proof(); packets(&first_packets);
        assert!(selected.busy());
        assert!(matches!(crate::screen_capture::Capture::start_format(&selected, crate::screen_capture::Format::SdrScRgb16), Err(crate::screen_capture::Error::Busy)));
        selection.lock().unwrap().toggle_screen_live().unwrap();
        assert!(!screen.state().active && !screen.state().enabled);
        idle.reconcile(plan.origin(), &screen, ||true).await;
        assert!(!selected.busy());
        selection.lock().unwrap().toggle_screen_live().unwrap();
        idle.reconcile(plan.origin(), &screen, ||true).await;
        let resumed = idle.proof(); active(&screen).await;
        idle.request_close(); idle.reconcile(plan.origin(), &screen, ||false).await;
        assert!(!selected.busy() && !screen.state().active);
        let archive = Arc::new(Archive::open(&root.join("archive")).unwrap());
        let mut take = Take::default(); take.screen_handle = Some(screen.clone());
        take.begin(plan.clone(), Quality::P720, &specs, None).unwrap();
        let writer = media_take::Take::prepare(archive.clone(), plan.clone(), "Synthetic Screen live".into(), take.tracks().unwrap().unwrap()).await.unwrap();
        take.attach(writer, &camera, &Default::default()).unwrap();
        tokio::time::timeout(Duration::from_secs(7), async {
            while !take.prepared() {
                let (i, provider, open) = changed(&mut take.slots).await;
                assert!(open);
                if provider { assert!(take.slots[i].provider.as_ref().unwrap().ended().is_none()); }
            }
        }).await.unwrap();
        let Some(Provider::Screen(owner, _)) = &take.slots[0].provider else {panic!()};
        let original_proof = owner.join_proof();
        active(&screen).await;
        take.acknowledged = true;
        let start_at = clock.now_ms()+300.;
        wire.phase="recording".into(); wire.ready=vec![plan.participant_id()]; wire.start_at=Some(start_at+500.);
        let started=plan.start(&wire,&clock).unwrap();
        take.start(started.clone()).unwrap(); take.recording=true;
        tokio::time::sleep(Duration::from_millis(1200)).await;
        // Resume on an unchanged target while Original owns the only capture.
        selection.lock().unwrap().toggle_screen_live().unwrap();
        assert!(!screen.state().active);
        selection.lock().unwrap().toggle_screen_live().unwrap();
        active(&screen).await;
        take.live_screen.as_ref().unwrap().request_close();
        let rev=screen.capture_revision().unwrap(); screen.failed(rev,"Synthetic live-only failure");
        tokio::time::sleep(Duration::from_millis(1600)).await;
        assert!(take.slots[0].provider.as_ref().unwrap().ended().is_none());
        assert!(take.slots[0].writer.as_ref().unwrap().ended().is_none());
        let stop_at=clock.now_ms()+150.;
        let stop=started.stop(plan.recording_id(),stop_at+500.,&clock).unwrap();
        let (updates,state)=watch::channel(RecorderSnapshot::default());
        take.finish(&updates,Some(stop),String::new(),true).await;
        assert!(!selected.busy());
        let c=original_proof.0.lock().unwrap().unwrap();
        let n=c.capture.unwrap();
        assert!(c.end.is_ok() && c.actual_source_thread_joined && n.actual_thread_joined && n.session_closed && n.pool_closed && n.handlers_removed);
        assert_eq!(n.frame_leases,n.frames_closed);assert_eq!(n.frame_close_errors,0);
        assert!(c.presentation_pictures>=4 && c.held_pictures>=3);
        assert!(state.borrow().reason.is_empty(),"{}",state.borrow().reason);
        // A new idle owner clears only this old live error after actual joins.
        idle.reconcile(plan.origin(),&screen,||true).await;
        let last=idle.proof(); active(&screen).await;
        drop(consent); assert!(!screen.state().enabled && !screen.state().active);
        idle.reconcile(plan.origin(),&screen,||true).await;
        assert!(!selected.busy());
        let a=capture(&first);let b=capture(&resumed);let d=capture(&last);
        assert!(!camera.state().allowed);
        selection.lock().unwrap().clear().unwrap();
        drop(take); drop(idle);drop(specs);drop(source);drop(selected);window.close();
        fixture::write(&root,"proof.json",&serde_json::to_vec_pretty(&json!({"scope":"Own fixed test window; normal guarded native capture, actual live encoder and original Take. Direct adapter integration, not full core actor/room/transport/decoder.","firstPackets":first_packets,"idleCaptures":[a,b,d],"original":{"sourceFrames":c.source_frames,"pictures":c.presentation_pictures,"heldPictures":c.held_pictures,"actualSourceJoin":true,"actualCaptureJoin":true,"frameLeases":n.frame_leases,"framesClosed":n.frames_closed},"sourceCaptureOwnersJoined":4,"cameraAllowed":false,"targetThreadJoined":true,"liveFailureDidNotEndOriginal":true})).unwrap());
    });
}
