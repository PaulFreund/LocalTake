//! Genuine Core profile/identity/archive leases with deliberately synthetic
//! plan clock and SDK. No readiness override or native acquisition assertion.
use super::*;
use crate::{
    ios_screen::process::fixture as sdk,
    media_take::FinalizerStage,
    video_encoder::{Time, macos::ios_screen::original::fixture::Factory},
};
use localtake_native_core::{
    Command, Snapshot, Store,
    originals::{Archive, Completion, OriginalError, SourceState},
};
use std::{fs::OpenOptions, sync::Condvar, thread, time::Duration};
use tokio::sync::watch;

const WAIT: Duration = Duration::from_secs(5);
#[derive(Clone, Copy, PartialEq, Eq)]
enum Loss {
    Waiting,
    Prepared,
    Recording,
}
#[derive(Default)]
struct Gate(std::sync::Mutex<(bool, bool)>, Condvar);
impl Gate {
    fn enter(&self) {
        let mut state = self.0.lock().unwrap();
        state.0 = true;
        self.1.notify_all();
        let (state, deadline) = self.1.wait_timeout_while(state, WAIT, |s| !s.1).unwrap();
        assert!(!deadline.timed_out() && state.1, "lease finalizer deadline");
    }
    fn entered(&self) -> bool {
        self.0.lock().unwrap().0
    }
    fn release(&self) {
        self.0.lock().unwrap().1 = true;
        self.1.notify_all();
    }
}

async fn exercise(loss: Loss, stage: FinalizerStage) {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let root = tempfile::tempdir().unwrap();
    let profile = root.path().join("profile");
    let locks = root.path().join("locks");
    let store = Arc::new(Store::open(&profile, &locks).unwrap());
    let originals = root.path().join("originals");
    std::fs::create_dir(&originals).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let coordinator = localtake_server::coordinator::Coordinator::new(
        localtake_server::coordinator::Config::new("l".repeat(64), endpoint.clone()),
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
    let selection: Selection = Default::default();
    let mut main = Service::<super::super::lifecycle_fixture::FakeCapture>::new(
        selection.clone(),
        Lifecycle::default(),
    )
    .unwrap();
    let (channel, mut inbox) = channel(Arc::new(|| {}));
    let (clock, _, _) = crate::media_take::tests::prepared_plan();
    let clock = Arc::new(std::sync::Mutex::new(clock));
    let (cancel, cancelled) = watch::channel(false);
    let (observed, mut result) = watch::channel(None);
    let (delivered, mut has_recorder) = watch::channel(false);
    let factory: recording::Factory = Arc::new(move |mut scope| {
        // The real actor owns identity/store/archive. Replace ONLY the clock,
        // explicitly; commands below exercise the component, not signaling.
        let clock = clock.lock().unwrap();
        scope.origin = clock.origin();
        let wire: localtake_native_core::RecorderTake = serde_json::from_value(
            serde_json::json!({"id":uuid::Uuid::new_v4(),"commandId":uuid::Uuid::new_v4(),"createdAt":"2026-11-14T00:00:00Z","phase":"preparing","participants":[scope.participant_id],"ready":[]})
        ).unwrap();
        let plan = clock
            .prepare_take(scope.room_id, scope.participant_id, wire.clone())
            .unwrap();
        let (start, _) = crate::media_take::tests::start_plan(&clock, &plan, wire);
        let (_, consent) = crate::media_recorder::selected(&scope, selection.clone());
        assert!(consent.is_some());
        let (channel, mut cancelled, observed, delivered) = (
            channel.clone(),
            cancelled.clone(),
            observed.clone(),
            delivered.clone(),
        );
        recording::Recorder::spawn(scope, move |scope, _io| async move {
            let room = Arc::new(scope);
            observed.send_replace(Some((plan.clone(), Arc::downgrade(&room))));
            // Dropping the whole waiting operation is the case under test.
            // No Consent.close await or extra Scope owner masks Main's lease.
            let _consent = consent;
            let preparing = channel.prepare(room, plan, Quality::P720);
            tokio::pin!(preparing);
            let recorder = tokio::select! {
                biased;
                _=cancelled.changed()=>return,
                response=&mut preparing=>response.unwrap(),
            };
            if loss == Loss::Recording {
                recorder.start(start).unwrap();
            }
            delivered.send_replace(true);
            let _ = cancelled.changed().await;
            drop(recorder);
        })
    });
    let (commands, input) = mpsc::channel(8);
    let (updates, mut state) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(localtake_native_core::run_with_lifecycle(
        store,
        input,
        updates,
        factory,
        None,
        Lifecycle::default(),
    ));
    commands
        .send(Command::Archive {
            directory: Some(originals.clone()),
        })
        .await
        .unwrap();
    tokio::time::timeout(WAIT, async {
        while !state.borrow().archive.available {
            state.changed().await.unwrap();
        }
    })
    .await
    .unwrap();
    commands
        .send(Command::Create {
            server: endpoint,
            name: "Own lost recorder lease".into(),
            room_name: "Private lease test".into(),
        })
        .await
        .unwrap();
    let request = tokio::time::timeout(WAIT, async {
        loop {
            if let Some(request) = inbox.next() {
                break request;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    let spec = Spec {
        participant_name: request.participant_name().into(),
        label: "Lost owner draft".into(),
        settings: sdk::settings(),
    };
    let gate = Arc::new(Gate::default());
    let held = gate.clone();
    let control = Arc::new(sdk::Control::default());
    let backend = control.clone();
    let codec = Factory::default();
    let encoder = codec.clone();
    let main_thread = thread::current().id();
    let non_send = Rc::new(());
    request
        .install_using::<sdk::Fake, _>(
            &mut main,
            sdk::PLAN,
            spec,
            Arc::new(|| {}),
            move |archive, plan, spec, scope| {
                Take::prepare_bound_test(archive, plan, spec, scope, move |current| {
                    if current == stage {
                        held.enter();
                    }
                })
            },
            move |take, start, scope| {
                assert_eq!(main_thread, thread::current().id());
                let _keep = non_send;
                let timestamp_us = (start.local_start_ms() * 1000.).round() as u64;
                take.start(
                    start,
                    scope,
                    sdk::PLAN,
                    move |permit| backend.backend(permit),
                    Arc::new(|| {}),
                    move || encoder.create(sdk::settings()).map_err(|_| Error::Platform),
                    move |_| {
                        Ok(Time {
                            timestamp_us,
                            duration_us: 100_000,
                        })
                    },
                )
            },
        )
        .unwrap();
    if loss != Loss::Waiting {
        tokio::time::timeout(WAIT, async {
            loop {
                main.poll();
                if *has_recorder.borrow_and_update() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
    }
    if loss == Loss::Recording {
        tokio::time::timeout(WAIT, async {
            while control.opens.load(Ordering::Acquire) != 1 {
                main.poll();
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        control.frame(true);
        tokio::time::timeout(WAIT, async {
            while codec.0.lock().unwrap().inputs.len() != 2 {
                main.poll();
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
    }
    cancel.send_replace(true);
    commands.send(Command::Shutdown).await.unwrap();
    tokio::time::timeout(WAIT, actor).await.unwrap().unwrap();
    drop(commands);
    assert!(!state.borrow().recorder.source_ready);
    let (plan, weak) = result.borrow_and_update().clone().unwrap();
    drop(result);
    assert!(
        weak.upgrade().is_some(),
        "Main must retain the genuine Core Scope after actor exit"
    );
    if loss == Loss::Recording {
        tokio::time::timeout(WAIT, async {
            while !control.stop_pending() {
                main.poll();
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(control.drops.load(Ordering::Acquire), 0);
        assert!(matches!(
            Store::open(&profile, &locks),
            Err(localtake_native_core::Error::ProfileInUse)
        ));
        control.stop_ack();
    }
    tokio::time::timeout(WAIT, async {
        while !gate.entered() {
            main.poll();
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    assert!(main.original.is_some());
    assert!(weak.upgrade().is_some());
    assert!(matches!(
        Store::open(&profile, &locks),
        Err(localtake_native_core::Error::ProfileInUse)
    ));
    assert!(matches!(
        Archive::open(&originals),
        Err(OriginalError::Busy)
    ));
    let identity = std::fs::read_dir(&locks)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with(&format!("-{}.lock", plan.participant_id()))
        })
        .unwrap();
    let probe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(identity)
        .unwrap();
    assert!(matches!(
        probe.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));
    let completion = originals
        .join("local")
        .join(plan.recording_id().to_string())
        .join(plan.participant_id().to_string())
        .join("completion.json");
    assert_eq!(completion.exists(), stage == FinalizerStage::BeforeReturn);
    let before = completion
        .exists()
        .then(|| std::fs::read(&completion).unwrap());
    for _ in 0..3 {
        assert!(!main.poll());
    }
    assert!(weak.upgrade().is_some());
    gate.release();
    tokio::time::timeout(WAIT, async {
        while main.original.is_some() {
            main.poll();
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    assert!(weak.upgrade().is_none());
    assert!(Store::open(&profile, &locks).is_ok());
    assert!(Archive::open(&originals).is_ok());
    probe.try_lock().unwrap();
    probe.unlock().unwrap();
    let bytes = std::fs::read(&completion).unwrap();
    if let Some(before) = before {
        assert_eq!(before, bytes);
    }
    let report: Completion = serde_json::from_slice(&bytes).unwrap();
    assert!(
        report
            .sources
            .iter()
            .all(|s| s.captured_seconds == 0. && s.state != SourceState::Saved)
    );
    assert_eq!(
        control.opens.load(Ordering::Acquire),
        usize::from(loss == Loss::Recording)
    );
    assert_eq!(
        control.drops.load(Ordering::Acquire),
        usize::from(loss == Loss::Recording)
    );
    assert_eq!(
        codec.0.lock().unwrap().drops,
        usize::from(loss == Loss::Recording)
    );
    sdk::free();
    stop_server.send(()).unwrap();
    tokio::time::timeout(WAIT, server).await.unwrap().unwrap();
}

#[tokio::test]
async fn lost_waiter_keeps_real_core_leases_through_unfinished_archive_work() {
    exercise(Loss::Waiting, FinalizerStage::BeforeFinish).await;
}
#[tokio::test]
async fn lost_prepared_recorder_keeps_real_core_leases_after_completion_file_exists() {
    exercise(Loss::Prepared, FinalizerStage::BeforeReturn).await;
}
#[tokio::test]
async fn lost_running_recorder_keeps_real_core_leases_through_sdk_and_finalizer_joins() {
    exercise(Loss::Recording, FinalizerStage::BeforeReturn).await;
}
