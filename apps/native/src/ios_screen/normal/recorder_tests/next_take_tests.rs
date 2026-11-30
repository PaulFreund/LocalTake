//! Sequential private takes on the same frozen room, through actual Main,
//! common source/store owners and finalizer reports. No source qualification.
use super::*;
use std::sync::Barrier;

async fn retire_keep_room(c: &mut Case) {
    c.gate.open();
    c.until(|c| c.main.original.is_none()).await;
    assert!(c.scope.ended());
    assert_eq!(c.main.result, Ok(()));
    assert!(c.selection.lock().unwrap().locked());
    assert!(source_choices::freeze(c.selection.clone()).is_none());
    assert!(!c.recorder().updates().borrow().snapshot.source_ready);
    assert_eq!(
        c.recorder().updates().borrow().snapshot.phase,
        RecorderPhase::Finished
    );
    assert!(!c.main.poll()); // the room itself is still open
    sdk::free();
}

async fn prepare_successor(c: &mut Case) {
    let old = c.scope.clone();
    let wire: localtake_native_core::RecorderTake = serde_json::from_value(serde_json::json!({
        "id": uuid::Uuid::new_v4(), "commandId": uuid::Uuid::new_v4(),
        "createdAt": "2026-11-14T10:30:00Z", "phase": "preparing",
        "participants": [c.prepared.participant_id()], "ready": []
    }))
    .unwrap();
    let prepared = c
        .clock
        .prepare_take(
            c.prepared.room_id(),
            c.prepared.participant_id(),
            wire.clone(),
        )
        .unwrap();
    let (start, _) = crate::media_take::tests::start_plan(&c.clock, &prepared, wire);
    let stop = start
        .stop(
            prepared.recording_id(),
            start.server_start_ms() + 100.,
            &c.clock,
        )
        .unwrap();
    assert_eq!(prepared.origin(), old.origin());
    assert_ne!(prepared.token(), c.prepared.token());
    assert_ne!(prepared.recording_id(), c.prepared.recording_id());
    let lease = c.main.prepare_next_original(sdk::PLAN).unwrap();
    let scope = lease.original();
    assert!(!scope.is(&old));
    assert_eq!(scope.origin(), old.origin());
    assert!(old.ended());
    assert!(!old.available());
    assert!(scope.available());
    let gate = Arc::new(Gate::default());
    let held = gate.clone();
    let take = Take::prepare_test(
        c.archive.clone(),
        prepared.clone(),
        crate::video_worker::Spec {
            participant_name: "Synthetic recorder bridge".into(),
            label: "Own successor draft".into(),
            settings: sdk::settings(),
        },
        move |at| {
            if at == FinalizerStage::BeforeReturn {
                held.wait();
            }
        },
    )
    .await
    .unwrap();
    let recording = take.recording().clone();
    let track = take.track().clone();
    let control = Arc::new(sdk::Control::default());
    let codec = Factory::default();
    let backend = control.clone();
    let factory = codec.clone();
    let opened = c.opens.clone();
    let owner_thread = thread::current().id();
    let chosen = c.selection.clone();
    let notified = c.wakes.clone();
    let wake: crate::ios_screen::Wake = Arc::new(move || {
        if thread::current().id() == owner_thread {
            assert!(chosen.try_lock().is_ok());
        }
        notified.fetch_add(1, Ordering::AcqRel);
    });
    let owner_wake = wake.clone();
    let end = (stop.local_stop_ms() * 1000.).round() as u64;
    let (owner, recorder) = take
        .connect_main(scope.clone(), wake, move |take, start, scope| {
            assert_eq!(thread::current().id(), owner_thread);
            opened.set(opened.get() + 1);
            let at = (start.local_start_ms() * 1000.).round() as u64;
            take.start(
                start,
                scope,
                sdk::PLAN,
                move |permit| backend.backend(permit),
                owner_wake,
                move || factory.create(sdk::settings()).map_err(|_| Error::Platform),
                move |_| {
                    Ok(Time {
                        timestamp_us: at,
                        duration_us: u32::try_from(end - at).unwrap(),
                    })
                },
            )
        })
        .unwrap_or_else(|(e, _)| panic!("successor connection failed: {e:?}"));
    c.main.original_started(lease, Ok(Box::new(owner))).unwrap();
    c.scope = scope;
    c.recording = recording;
    c.track = track;
    c.prepared = prepared;
    c.start = start;
    c.stop = stop;
    c.recorder = Some(recorder);
    c.control = control;
    c.codec = codec;
    c.gate = gate;
}

#[tokio::test]
async fn two_actual_take_reports_in_one_room_keep_old_callbacks_and_files_inert() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false).await;
    let room = c.selection.lock().unwrap().ios_screen_room().unwrap();
    c.start_on_recorder_thread().await;
    c.frame().await;
    c.recorder().stop(c.stop.clone()).unwrap();
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    assert!(matches!(
        c.main.prepare_next_original(sdk::PLAN),
        Err(Error::Busy)
    ));
    assert!(room.original().is(&c.scope));
    let first_path = c.completion_path();
    let first_bytes = std::fs::read(&first_path).unwrap();
    let first_id = c.prepared.recording_id();
    let participant = c.prepared.participant_id();
    let first_scope = c.scope.clone();
    let first_sdk = c.control.clone();
    retire_keep_room(&mut c).await;
    let first = c.recorder.take().unwrap();
    let report = first.close().await.unwrap();
    assert_eq!(report.recording.recording_id, first_id);
    assert_eq!(report.segments.len(), 1);
    assert!(!report.complete && !report.coverage_verified);
    prepare_successor(&mut c).await;
    assert!(
        c.selection
            .lock()
            .unwrap()
            .ios_screen_room()
            .unwrap()
            .is(&room)
    );
    c.recorder().start(c.start.clone()).unwrap();
    c.until(|c| c.opens.get() == 2).await;
    c.frame().await;
    first.request_close();
    assert_eq!(first.stop(c.stop.clone()), Err(Error::State));
    first_sdk.cb().started(Ok(()));
    first_sdk.cb().stopped(Ok(()));
    assert!(!first_sdk.frame(true));
    first_scope.request_close();
    c.main.poll();
    assert_eq!(c.scope.phase(), crate::ios_screen::Phase::Running);
    assert!(!c.control.stop_pending());
    assert_eq!(std::fs::read(&first_path).unwrap(), first_bytes);
    assert_eq!(c.prepared.participant_id(), participant);
    c.recorder().stop(c.stop.clone()).unwrap();
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    assert!(first_scope.ended());
    assert!(!c.scope.ended());
    assert!(!c.scope.is(&first_scope));
    assert!(matches!(
        c.main.prepare_next_original(sdk::PLAN),
        Err(Error::Busy)
    ));
    c.finish(Ok(()), 1).await;
    assert_eq!(c.report().recording.recording_id, c.prepared.recording_id());
    assert_eq!(std::fs::read(&first_path).unwrap(), first_bytes);
    assert_eq!(
        c.archive
            .scan(first_id, participant)
            .unwrap()
            .segments
            .len(),
        1
    );
}

#[tokio::test]
async fn unstarted_predecessor_must_join_before_a_fresh_preparation_can_start() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false).await;
    c.recorder().request_close();
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    assert_eq!(c.opens.get(), 0);
    assert!(matches!(
        c.main.prepare_next_original(sdk::PLAN),
        Err(Error::Busy)
    ));
    let old = c.scope.clone();
    retire_keep_room(&mut c).await;
    let first = c.recorder.take().unwrap();
    assert_eq!(first.close().await.unwrap().segments.len(), 0);
    prepare_successor(&mut c).await;
    first.request_close();
    old.request_close();
    assert!(c.scope.available() == false); // actual new preparation already owns it
    c.start_on_recorder_thread().await;
    c.frame().await;
    c.recorder().stop(c.stop.clone()).unwrap();
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    c.finish(Ok(()), 1).await;
}

#[tokio::test]
async fn successor_never_refreshes_the_frozen_room_consent_after_suspend_resume() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false).await;
    c.recorder().request_close();
    c.until(|c| c.gate.entered()).await;
    retire_keep_room(&mut c).await;
    let old = c.scope.clone();
    c.lifecycle.suspend();
    c.lifecycle.resume();
    assert!(matches!(
        c.main.prepare_next_original(sdk::PLAN),
        Err(Error::Interrupted)
    ));
    assert!(
        c.selection
            .lock()
            .unwrap()
            .ios_screen_room()
            .unwrap()
            .original()
            .is(&old)
    );
    assert!(old.ended());
    assert_eq!(c.opens.get(), 0);
    c.finish(Ok(()), 0).await;
}

#[test]
fn concurrent_room_close_and_successor_selection_close_every_current_scope() {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    for _ in 0..32 {
        let room = sdk::room();
        let predecessor = room.original();
        predecessor.request_close();
        assert!(predecessor.ended());
        let barrier = Arc::new(Barrier::new(3));
        let (a, b) = (room.clone(), room.clone());
        let ba = barrier.clone();
        let bb = barrier.clone();
        let prepare = thread::spawn(move || {
            ba.wait();
            a.prepare_next_original()
        });
        let close = thread::spawn(move || {
            bb.wait();
            b.request_close();
        });
        barrier.wait();
        let result = prepare.join().unwrap();
        close.join().unwrap();
        assert!(result.is_ok() || result == Err(Error::Busy));
        assert!(room.ended());
        assert!(room.original().ended());
        assert!(predecessor.ended());
        assert_eq!(room.prepare_next_original(), Err(Error::Busy));
    }
    sdk::free();
}

#[test]
fn an_actual_live_owner_cannot_be_rearmed_as_an_original_before_or_after_join() {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let room = sdk::room();
    let original = room.original();
    let control = Arc::new(sdk::Control::default());
    let factory = crate::video_encoder::macos::ios_screen::fixture::Factory::default();
    let mut owner = control.live(&room, factory).unwrap();
    assert_eq!(room.prepare_next_original(), Err(Error::Busy));
    assert!(room.original().is(&original));
    sdk::finish_live(&mut owner, &control);
    assert!(room.ended());
    assert_eq!(room.prepare_next_original(), Err(Error::Busy));
    assert!(room.original().is(&original));
    sdk::free();
}

#[tokio::test]
async fn invalid_plan_or_service_close_never_replaces_the_retired_scope() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false).await;
    c.recorder().request_close();
    c.until(|c| c.gate.entered()).await;
    retire_keep_room(&mut c).await;
    let old = c.scope.clone();
    assert!(matches!(
        c.main.prepare_next_original(Plan {
            width: 0,
            height: 32
        }),
        Err(Error::Format)
    ));
    assert!(
        c.selection
            .lock()
            .unwrap()
            .ios_screen_room()
            .unwrap()
            .original()
            .is(&old)
    );
    c.main.request_close();
    assert!(matches!(
        c.main.prepare_next_original(sdk::PLAN),
        Err(Error::Busy)
    ));
    assert!(
        c.selection
            .lock()
            .unwrap()
            .ios_screen_room()
            .unwrap()
            .original()
            .is(&old)
    );
    assert_eq!(c.opens.get(), 0);
    c.finish(Ok(()), 0).await;
}
