//! Genuine prepared plans through ordinary bounded recorder Io, plus a real
//! actor/profile lease on Scope rejection. Valid command cases are component
//! tests, not normal actor-origin iOS recording or source qualification.
use super::*;
use localtake_native_core::{Command, Quality, Snapshot, Store, recording};
use tokio::sync::{mpsc, oneshot, watch};

struct Port {
    commands: mpsc::Sender<recording::Input>,
    shutdown: watch::Sender<bool>,
    updates: watch::Receiver<recording::RecorderSnapshot>,
    task: tokio::task::JoinHandle<()>,
}
fn port(c: &mut Case) -> Port {
    let (commands, input) = mpsc::channel(4);
    let (shutdown, stopped) = watch::channel(false);
    let (updates, snapshots) = watch::channel(Default::default());
    let recorder = c.recorder.take().unwrap();
    let task = tokio::spawn(recorder.run_test_io(
        recording::Io {
            commands: input,
            shutdown: stopped,
            updates,
        },
        Quality::P720,
    ));
    Port {
        commands,
        shutdown,
        updates: snapshots,
        task,
    }
}
async fn prepare(c: &mut Case, p: &Port) {
    p.commands
        .send(recording::Input::Prepare {
            plan: c.prepared.clone(),
            quality: Quality::P720,
        })
        .await
        .unwrap();
    // Repeating the same preparation is harmless and never opens the SDK.
    p.commands
        .send(recording::Input::Prepare {
            plan: c.prepared.clone(),
            quality: Quality::P720,
        })
        .await
        .unwrap();
    p.commands
        .send(recording::Input::Start(c.start.clone()))
        .await
        .unwrap();
    c.until(|c| c.opens.get() == 1).await;
    assert!(!p.updates.borrow().source_ready);
}
async fn joined(p: Port) -> recording::RecorderSnapshot {
    tokio::time::timeout(WAIT, p.task).await.unwrap().unwrap();
    let snapshot = p.updates.borrow().clone();
    assert_eq!(snapshot.phase, RecorderPhase::Finished);
    assert!(!snapshot.source_ready);
    assert!(
        snapshot
            .status
            .as_ref()
            .unwrap()
            .sources
            .iter()
            .all(
                |s| matches!(s.state, SourceState::Partial | SourceState::Failed)
                    && s.captured_seconds == 0.
            )
    );
    snapshot
}

#[tokio::test]
async fn bounded_core_io_valid_stop_keeps_finalizing_until_report_join_and_preserves_published_window()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false).await;
    let p = port(&mut c);
    prepare(&mut c, &p).await;
    c.frame().await;
    p.commands
        .send(recording::Input::Stop(c.stop.clone()))
        .await
        .unwrap();
    c.ack().await;
    c.until(|c| c.gate.entered() && p.updates.borrow().phase == RecorderPhase::Finalizing)
        .await;
    c.held(true);
    assert!(!p.task.is_finished());
    assert_eq!(p.updates.borrow().phase, RecorderPhase::Finalizing);
    assert!(
        p.commands
            .try_send(recording::Input::Start(c.start.clone()))
            .is_err()
    );
    let bytes = std::fs::read(c.completion_path()).unwrap();
    let timing = c.completion().timing.unwrap();
    assert_eq!(
        timing.start_ms.to_bits(),
        c.start.local_start_ms().to_bits()
    );
    assert_eq!(timing.stop_ms.to_bits(), c.stop.local_stop_ms().to_bits());
    c.finish(Ok(()), 1).await;
    let snapshot = joined(p).await;
    assert_eq!(snapshot.token, Some(c.prepared.token()));
    assert_eq!(snapshot.recording_id, Some(c.prepared.recording_id()));
    assert_eq!(std::fs::read(c.completion_path()).unwrap(), bytes);
}

#[tokio::test]
async fn bad_prepare_quality_foreign_plan_and_start_without_prepare_close_unopened_without_relabeling()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    for kind in 0..3 {
        let mut c = Case::new(FinalizerStage::BeforeReturn, false, false).await;
        let p = port(&mut c);
        let input = match kind {
            0 => recording::Input::Prepare {
                plan: c.prepared.clone(),
                quality: Quality::P1080,
            },
            1 => recording::Input::Prepare {
                plan: crate::media_take::tests::plans().1,
                quality: Quality::P720,
            },
            _ => recording::Input::Start(c.start.clone()),
        };
        p.commands.send(input).await.unwrap();
        c.until(|c| c.gate.entered()).await;
        c.held(true);
        assert_eq!(c.opens.get(), 0);
        assert!(!p.task.is_finished());
        assert!(c.completion().timing.is_none());
        c.finish(Ok(()), 0).await;
        let snapshot = joined(p).await;
        assert_eq!(snapshot.recording_id, Some(c.prepared.recording_id()));
        assert!(!snapshot.reason.is_empty());
    }
}

#[tokio::test]
async fn foreign_io_stop_closes_actual_source_and_late_valid_stop_cannot_relabel_the_prefix() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false).await;
    let p = port(&mut c);
    prepare(&mut c, &p).await;
    c.frame().await;
    p.commands
        .send(recording::Input::Stop(crate::media_take::tests::plans().3))
        .await
        .unwrap();
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    assert!(
        p.commands
            .try_send(recording::Input::Stop(c.stop.clone()))
            .is_err()
    );
    assert!(c.completion().timing.is_none());
    c.finish(Err(Error::State), 1).await;
    joined(p).await;
}

#[tokio::test]
async fn shutdown_and_lost_command_or_shutdown_sender_retire_prepared_take_through_actual_report() {
    let _serial = sdk::SERIAL.lock().unwrap();
    for kind in 0..3 {
        let mut c = Case::new(FinalizerStage::BeforeFinish, false, false).await;
        let (commands, input) = mpsc::channel(4);
        let (shutdown, stopped) = watch::channel(false);
        let (updates, snapshots) = watch::channel(Default::default());
        if kind == 0 {
            commands
                .try_send(recording::Input::Prepare {
                    plan: c.prepared.clone(),
                    quality: Quality::P720,
                })
                .unwrap();
            commands
                .try_send(recording::Input::Start(c.start.clone()))
                .unwrap();
            shutdown.send_replace(true); // wins over queued commands before the first poll
        }
        let commands = (kind != 1).then_some(commands);
        let shutdown = (kind != 2).then_some(shutdown);
        let task = tokio::spawn(c.recorder.take().unwrap().run_test_io(
            recording::Io {
                commands: input,
                shutdown: stopped,
                updates,
            },
            Quality::P720,
        ));
        c.until(|c| c.gate.entered()).await;
        c.held(false);
        assert!(!task.is_finished());
        assert_eq!(c.opens.get(), 0);
        c.finish(Ok(()), 0).await;
        tokio::time::timeout(WAIT, task).await.unwrap().unwrap();
        assert_eq!(snapshots.borrow().phase, RecorderPhase::Finished);
        assert!(!snapshots.borrow().source_ready);
        drop((commands, shutdown));
    }
}

#[tokio::test]
async fn pending_start_io_interrupt_keeps_main_and_report_owned_through_late_sdk_ack() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, true, false).await;
    let p = port(&mut c);
    prepare(&mut c, &p).await;
    p.commands
        .send(recording::Input::Interrupt("Unterbrochen".repeat(100)))
        .await
        .unwrap();
    c.until(|_| p.commands.is_closed()).await;
    for _ in 0..10 {
        c.main.poll();
        tokio::task::yield_now().await;
    }
    assert!(!p.task.is_finished());
    assert!(!c.control.stop_pending());
    c.control.cb().started(Ok(()));
    c.ack().await;
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    assert!(!p.task.is_finished());
    c.finish(Err(Error::State), 0).await;
    assert_eq!(joined(p).await.reason.chars().count(), 190);
}

#[tokio::test]
async fn foreign_actual_actor_scope_exposes_no_draft_identity_and_holds_real_profile_until_finalizer_join()
 {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(FinalizerStage::BeforeReturn, false, false).await;
    let root = tempfile::tempdir().unwrap();
    let store =
        Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let coordinator = localtake_server::coordinator::Coordinator::new(
        localtake_server::coordinator::Config::new("i".repeat(64), endpoint.clone()),
    )
    .unwrap();
    let (stop_server, stopped) = oneshot::channel();
    let server = tokio::spawn(async move {
        axum::serve(listener, localtake_server::http::router(coordinator))
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
            .unwrap();
    });
    let recorder = Arc::new(Mutex::new(c.recorder.take()));
    let (observed, mut mirror) = watch::channel(None);
    let factory: recording::Factory = Arc::new(move |scope| {
        let recorder = recorder.lock().unwrap().take().unwrap();
        recording::Recorder::spawn(scope, {
            let observed = observed.clone();
            move |scope, io| async move {
                observed.send_replace(Some(io.updates.subscribe()));
                recorder.run(scope, io, Quality::P720).await;
            }
        })
    });
    let (commands, input) = mpsc::channel(8);
    let (updates, mut state) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(localtake_native_core::run_with_lifecycle(
        store.clone(),
        input,
        updates,
        factory,
        None,
        Lifecycle::default(),
    ));
    commands
        .send(Command::Create {
            server: endpoint,
            name: "Actual foreign room".into(),
            room_name: "Own Io identity case".into(),
        })
        .await
        .unwrap();
    tokio::time::timeout(WAIT, async {
        while !state.borrow().connected || state.borrow().busy || mirror.borrow().is_none() {
            state.changed().await.unwrap();
        }
    })
    .await
    .unwrap();
    let snapshot = state.borrow().clone();
    let key = snapshot.active.unwrap().key;
    let participant = snapshot.participant_id.unwrap();
    assert_ne!(participant, c.prepared.participant_id());
    let room_file = root
        .path()
        .join("profile/rooms")
        .join(format!("{key}.json"));
    let saved = std::fs::read(&room_file).unwrap();
    let lock = std::fs::File::options()
        .read(true)
        .write(true)
        .open(
            root.path()
                .join("locks")
                .join(format!("{key}-{participant}.lock")),
        )
        .unwrap();
    c.until(|c| c.gate.entered()).await;
    c.held(true);
    let observed = mirror.borrow_and_update().clone().unwrap();
    assert!(!observed.borrow().source_ready);
    assert!(
        observed.borrow().recording_id.is_none()
            && observed.borrow().token.is_none()
            && observed.borrow().status.is_none()
    );
    commands.send(Command::Shutdown).await.unwrap();
    for _ in 0..10 {
        c.main.poll();
        tokio::task::yield_now().await;
    }
    assert!(!actor.is_finished());
    assert!(matches!(
        lock.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));
    assert_eq!(c.opens.get(), 0);
    c.finish(Ok(()), 0).await;
    tokio::time::timeout(WAIT, actor).await.unwrap().unwrap();
    lock.try_lock().unwrap();
    lock.unlock().unwrap();
    assert_eq!(std::fs::read(room_file).unwrap(), saved);
    assert!(observed.borrow().recording_id.is_none());
    stop_server.send(()).unwrap();
    tokio::time::timeout(WAIT, server).await.unwrap().unwrap();
}
