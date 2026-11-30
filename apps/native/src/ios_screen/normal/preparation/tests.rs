//! Synthetic SDK/pixels/AVC and genuine Take/Service/store/finalizer owners.
//! Withheld readiness is a notification delay, not a physical disk timing test.
use super::*;
use crate::{
    ios_screen::process::fixture as sdk,
    media_take::FinalizerStage,
    source_choices,
    video_encoder::{Time, macos::ios_screen::original::fixture::Factory},
};
use localtake_native_core::{
    SessionClock, StartedTake, StoppedTake,
    originals::{Archive, Completion, SourceState},
};
use std::{
    sync::{Condvar, Mutex},
    thread,
};

const WAIT: Duration = Duration::from_secs(5);
#[derive(Default)]
struct Gate(Mutex<(bool, bool)>, Condvar);
impl Gate {
    fn wait(&self) {
        let mut s = self.0.lock().unwrap();
        s.0 = true;
        self.1.notify_all();
        let (s, t) = self.1.wait_timeout_while(s, WAIT, |s| !s.1).unwrap();
        assert!(
            !t.timed_out() && s.1,
            "pending preparation finalizer deadline"
        );
    }
    fn entered(&self) -> bool {
        self.0.lock().unwrap().0
    }
    fn open(&self) {
        self.0.lock().unwrap().1 = true;
        self.1.notify_all();
    }
}
struct Case {
    root: tempfile::TempDir,
    archive: Arc<Archive>,
    clock: SessionClock,
    plan: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    main: Service<super::super::lifecycle_fixture::FakeCapture>,
    selection: Selection,
    consent: Option<source_choices::Consent>,
    lifecycle: Lifecycle,
    scope: OriginalScope,
    gate: Arc<Gate>,
    cancel: Arc<AtomicBool>,
    response: Option<oneshot::Receiver<Result<Recorder>>>,
    withheld: Option<Ready>,
    notification: Option<oneshot::Sender<media_take::Result<()>>>,
    control: Arc<sdk::Control>,
    codec: Factory,
    opens: Rc<Cell<usize>>,
}
impl Case {
    fn new(withhold: bool) -> Self {
        sdk::free();
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let (clock, plan, start, _) = crate::media_take::tests::plans();
        let stop = start
            .stop(plan.recording_id(), start.server_start_ms() + 100., &clock)
            .unwrap();
        let selection: Selection = Default::default();
        let lifecycle = Lifecycle::default();
        let main = Service::new(selection.clone(), lifecycle.clone()).unwrap();
        let (_, mut consent) = source_choices::freeze(selection.clone()).unwrap();
        consent.bind_screen(localtake_native_core::live::Screen::default());
        consent.bind_ios_screen_scope(plan.origin());
        let scope = selection
            .lock()
            .unwrap()
            .ios_screen_room()
            .unwrap()
            .original();
        let mut c = Self {
            root,
            archive,
            clock,
            plan,
            start,
            stop,
            main,
            selection,
            consent: Some(consent),
            lifecycle,
            scope,
            gate: Arc::new(Gate::default()),
            cancel: Arc::new(AtomicBool::new(false)),
            response: None,
            withheld: None,
            notification: None,
            control: Arc::new(sdk::Control::default()),
            codec: Factory::default(),
            opens: Rc::new(Cell::new(0)),
        };
        c.install(withhold);
        c
    }
    fn install(&mut self, withhold: bool) {
        let lease = self.main.prepare_next_original(sdk::PLAN).unwrap();
        self.scope = lease.original();
        self.gate = Arc::new(Gate::default());
        let gate = self.gate.clone();
        let (take, ready) = Take::prepare_bound_test(
            self.archive.clone(),
            self.plan.clone(),
            Spec {
                participant_name: "Pending Main case".into(),
                label: "Own draft".into(),
                settings: sdk::settings(),
            },
            self.scope.clone(),
            move |stage| {
                if stage == FinalizerStage::BeforeReturn {
                    gate.wait();
                }
            },
        )
        .unwrap();
        self.attach(lease, take, ready, withhold);
    }
    fn attach(&mut self, lease: Lease, take: Take<sdk::Fake>, ready: Ready, withhold: bool) {
        let ready = if withhold {
            let (tx, rx) = oneshot::channel();
            self.withheld = Some(ready);
            self.notification = Some(tx);
            rx
        } else {
            ready
        };
        self.cancel = Arc::new(AtomicBool::new(false));
        let (reply, response) = oneshot::channel();
        self.response = Some(response);
        self.control = Arc::new(sdk::Control::default());
        self.codec = Factory::default();
        let backend = self.control.clone();
        let codec = self.codec.clone();
        let opened = self.opens.clone();
        let main = thread::current().id();
        let open: Open<sdk::Fake> = Box::new(move |take, start, scope| {
            assert_eq!(thread::current().id(), main);
            opened.set(opened.get() + 1);
            let at = (start.local_start_ms() * 1000.).round() as u64;
            take.start(
                start,
                scope,
                sdk::PLAN,
                move |p| backend.backend(p),
                Arc::new(|| {}),
                move || codec.create(sdk::settings()).map_err(|_| Error::Platform),
                move |_| {
                    Ok(Time {
                        timestamp_us: at,
                        duration_us: 100_000,
                    })
                },
            )
        });
        let pending = pending::Pending::new(
            take,
            ready,
            self.scope.clone(),
            self.cancel.clone(),
            reply,
            Arc::new(|| {}),
            open,
        );
        self.main
            .original_started(lease, Ok(Box::new(pending)))
            .unwrap();
    }
    fn path(&self) -> std::path::PathBuf {
        self.root
            .path()
            .join("local")
            .join(self.plan.recording_id().to_string())
            .join(self.plan.participant_id().to_string())
            .join("completion.json")
    }
    async fn until(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
        tokio::time::timeout(WAIT, async {
            loop {
                self.main.poll();
                if ready(self) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
    }
    async fn recorder(&mut self) -> Recorder {
        let mut out = None;
        self.until(|c| {
            if let Ok(result) = c.response.as_mut().unwrap().try_recv() {
                out = Some(result.unwrap());
                true
            } else {
                false
            }
        })
        .await;
        self.response.take();
        out.unwrap()
    }
    fn held(&self) {
        assert!(self.gate.entered());
        assert!(self.path().exists());
        assert!(!self.scope.ended());
        assert!(!self.scope.available());
        assert!(self.main.original.is_some());
        assert!(source_choices::freeze(self.selection.clone()).is_none());
    }
    async fn finish(&mut self) {
        self.gate.open();
        self.until(|c| c.main.original.is_none()).await;
        assert!(self.scope.ended());
        sdk::free();
        let done: Completion =
            serde_json::from_slice(&std::fs::read(self.path()).unwrap()).unwrap();
        assert!(done.sources.iter().all(|s| matches!(
            s.state,
            SourceState::Partial | SourceState::Failed
        ) && s.captured_seconds == 0.));
    }
    async fn close(mut self) {
        if let Some(consent) = &mut self.consent {
            let _ = consent.close_ios_screen().await;
        }
        self.consent.take();
        assert!(!self.selection.lock().unwrap().locked());
        assert!(self.main.poll());
        sdk::free();
    }
}

#[tokio::test]
async fn reservation_precedes_readiness_and_main_close_waits_for_actual_report_join() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(true);
    assert!(!c.scope.available());
    assert!(c.main.original.is_some());
    assert!(matches!(
        c.response.as_mut().unwrap().try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    c.main.request_close();
    c.until(|c| c.gate.entered()).await;
    c.held();
    assert_eq!(c.opens.get(), 0);
    assert!(matches!(
        c.response.as_mut().unwrap().try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    c.finish().await;
    assert!(c.response.take().unwrap().await.unwrap().is_err());
    c.close().await;
}
#[tokio::test]
async fn ready_response_then_valid_start_stop_joins_real_sdk_codec_store_and_finalizer() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(false);
    let recorder = c.recorder().await;
    assert_eq!(c.opens.get(), 0);
    assert!(!recorder.updates().borrow().snapshot.source_ready);
    recorder.start(c.start.clone()).unwrap();
    c.until(|c| c.opens.get() == 1).await;
    c.control.frame(true);
    c.until(|c| c.codec.0.lock().unwrap().inputs.len() == 2)
        .await;
    recorder.stop(c.stop.clone()).unwrap();
    c.until(|c| c.control.stop_pending()).await;
    c.control.stop_ack();
    c.until(|c| c.gate.entered()).await;
    c.held();
    assert!(recorder.updates().borrow().report.is_none());
    assert_eq!(c.control.drops.load(Ordering::Acquire), 1);
    assert_eq!(c.codec.0.lock().unwrap().drops, 1);
    c.finish().await;
    let report = recorder.close().await.unwrap();
    assert_eq!(report.segments.len(), 1);
    assert!(!report.complete && !report.coverage_verified);
    drop(recorder);
    c.close().await;
}
#[tokio::test]
async fn lost_response_receiver_retires_unopened_take_only_after_real_finalizer() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(true);
    c.response.take();
    c.until(|c| c.gate.entered()).await;
    c.held();
    assert_eq!(c.opens.get(), 0);
    c.finish().await;
    c.close().await;
}
#[tokio::test]
async fn suspend_resume_during_pending_preparation_never_refreshes_consent_or_opens_sdk() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(true);
    c.lifecycle.suspend();
    c.lifecycle.resume();
    c.until(|c| c.gate.entered()).await;
    c.held();
    assert_eq!(c.opens.get(), 0);
    c.finish().await;
    assert!(matches!(
        c.response.take().unwrap().await.unwrap(),
        Err(Error::Interrupted)
    ));
    assert!(matches!(c.scope.successor(), Err(Error::Interrupted)));
    c.close().await;
}
#[tokio::test]
async fn canceled_pending_take_allows_successor_only_after_join_and_preserves_first_files() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(true);
    c.cancel.store(true, Ordering::Release);
    c.until(|c| c.gate.entered()).await;
    c.held();
    assert!(matches!(
        c.main.prepare_next_original(sdk::PLAN),
        Err(Error::Busy)
    ));
    c.finish().await;
    let old = c.scope.clone();
    let path = c.path();
    let bytes = std::fs::read(&path).unwrap();
    let wire=serde_json::from_value(serde_json::json!({"id":uuid::Uuid::new_v4(),"commandId":uuid::Uuid::new_v4(),"createdAt":"2026-11-14T00:00:00Z","phase":"preparing","participants":[c.plan.participant_id()],"ready":[]})).unwrap();
    c.plan = c
        .clock
        .prepare_take(c.plan.room_id(), c.plan.participant_id(), wire)
        .unwrap();
    c.install(true);
    assert!(!old.is(&c.scope));
    old.request_close();
    assert!(!c.scope.ended());
    c.cancel.store(true, Ordering::Release);
    c.until(|c| c.gate.entered()).await;
    c.finish().await;
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(c.opens.get(), 0);
    c.close().await;
}
#[tokio::test]
async fn bound_preparation_rejects_another_equal_origin_scope_without_releasing_real_reservation() {
    let _serial = sdk::SERIAL.lock().unwrap();
    let mut c = Case::new(true);
    c.cancel.store(true, Ordering::Release);
    c.until(|c| c.gate.entered()).await;
    c.finish().await;
    let wire=serde_json::from_value(serde_json::json!({"id":uuid::Uuid::new_v4(),"commandId":uuid::Uuid::new_v4(),"createdAt":"2026-11-14T00:00:00Z","phase":"preparing","participants":[c.plan.participant_id()],"ready":[]})).unwrap();
    c.plan = c
        .clock
        .prepare_take(c.plan.room_id(), c.plan.participant_id(), wire)
        .unwrap();
    let lease = c.main.prepare_next_original(sdk::PLAN).unwrap();
    c.scope = lease.original();
    let gate = Arc::new(Gate::default());
    let held = gate.clone();
    let (take, ready) = Take::prepare_bound_test(
        c.archive.clone(),
        c.plan.clone(),
        Spec {
            participant_name: "Pending Main case".into(),
            label: "Other scope case".into(),
            settings: sdk::settings(),
        },
        c.scope.clone(),
        move |s| {
            if s == FinalizerStage::BeforeReturn {
                held.wait()
            }
        },
    )
    .unwrap();
    let wrong = OriginalScope::new(c.scope.origin(), Lifecycle::default());
    let (error, take) =
        match take.connect_main(wrong, Arc::new(|| {}), |_, _, _| panic!("foreign opener")) {
            Err(e) => e,
            Ok(_) => panic!("foreign scope accepted"),
        };
    assert_eq!(error, Error::State);
    assert!(!c.scope.available());
    c.gate = gate;
    c.attach(lease, take, ready, true);
    c.cancel.store(true, Ordering::Release);
    c.until(|c| c.gate.entered()).await;
    c.finish().await;
    c.close().await;
}

#[tokio::test]
async fn actual_core_scope_rejects_foreign_request_before_main_reservation_or_file_work() {
    use localtake_native_core::{Command, Snapshot, Store};
    use tokio::sync::watch;
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let root = tempfile::tempdir().unwrap();
    let store =
        Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let coordinator = localtake_server::coordinator::Coordinator::new(
        localtake_server::coordinator::Config::new("q".repeat(64), endpoint.clone()),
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
    let (_, foreign, _) = crate::media_take::tests::prepared_plan();
    let (observed, mut result) = watch::channel(None);
    let factory: recording::Factory = Arc::new(move |scope| {
        assert_ne!(scope.origin, foreign.origin());
        assert!(scope.archive.is_some());
        let (_, mut consent) = crate::media_recorder::selected(&scope, selection.clone());
        let (channel, plan, observed) = (channel.clone(), foreign.clone(), observed.clone());
        recording::Recorder::spawn(scope, move |scope, _io| async move {
            let answer = channel.prepare(Arc::new(scope), plan, Quality::P720).await;
            observed.send_replace(Some(matches!(answer, Err(Error::State))));
            if let Some(consent) = &mut consent {
                let _ = consent.close_ios_screen().await;
            }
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
    let originals = root.path().join("originals");
    std::fs::create_dir(&originals).unwrap();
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
            name: "Actual preparation scope".into(),
            room_name: "Own foreign plan check".into(),
        })
        .await
        .unwrap();
    let request = tokio::time::timeout(WAIT, async {
        loop {
            if let Some(r) = inbox.next() {
                break r;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    let spec = Spec {
        participant_name: request.participant_name().into(),
        label: "Rejected foreign draft".into(),
        settings: sdk::settings(),
    };
    assert_eq!(request.quality(), Quality::P720);
    assert_eq!(
        request.install::<sdk::Fake, _>(
            &mut main,
            sdk::PLAN,
            spec,
            Arc::new(|| {}),
            |_, _, _| panic!("foreign request opened")
        ),
        Err(Error::State)
    );
    tokio::time::timeout(WAIT, async {
        while result.borrow().is_none() {
            result.changed().await.unwrap();
        }
    })
    .await
    .unwrap();
    assert_eq!(*result.borrow(), Some(true));
    assert!(main.original.is_none());
    assert!(main.original_opening.is_none());
    assert!(!originals.join("local").exists());
    commands.send(Command::Shutdown).await.unwrap();
    tokio::time::timeout(WAIT, actor).await.unwrap().unwrap();
    main.poll();
    assert!(!state.borrow_and_update().recorder.source_ready);
    sdk::free();
    stop_server.send(()).unwrap();
    tokio::time::timeout(WAIT, server).await.unwrap().unwrap();
}

#[tokio::test]
async fn two_room_io_takes_use_main_requests_and_real_identity_with_explicit_synthetic_scope_clock()
{
    // Component seam only: actor issues the genuine identity/archive Scope;
    // this fixture replaces its origin with a synthetic measured plan clock.
    // Commands enter the real Io directly, never through readiness overrides.
    use localtake_native_core::{Command, Snapshot, Store, recording::Phase as Progress};
    use tokio::sync::watch;
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let root = tempfile::tempdir().unwrap();
    let store =
        Arc::new(Store::open(root.path().join("profile"), root.path().join("locks")).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let coordinator = localtake_server::coordinator::Coordinator::new(
        localtake_server::coordinator::Config::new("p".repeat(64), endpoint.clone()),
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
    let clock = Arc::new(Mutex::new(clock));
    let (created, mut observed) = watch::channel(None);
    let factory: recording::Factory = Arc::new(move |mut scope| {
        assert!(scope.archive.is_some());
        let clock = clock.lock().unwrap();
        scope.origin = clock.origin();
        let mut plans = vec![];
        for _ in 0..2 {
            let wire: localtake_native_core::RecorderTake=serde_json::from_value(serde_json::json!({"id":uuid::Uuid::new_v4(),"commandId":uuid::Uuid::new_v4(),"createdAt":"2026-11-14T00:00:00Z","phase":"preparing","participants":[scope.participant_id],"ready":[]})).unwrap();
            let plan = clock
                .prepare_take(scope.room_id, scope.participant_id, wire.clone())
                .unwrap();
            let (start, _) = crate::media_take::tests::start_plan(&clock, &plan, wire);
            let stop = start
                .stop(plan.recording_id(), start.server_start_ms() + 100., &clock)
                .unwrap();
            plans.push((plan, start, stop));
        }
        let (_, mut consent) = crate::media_recorder::selected(&scope, selection.clone());
        let channel = channel.clone();
        let created = created.clone();
        recording::Recorder::spawn(scope, move |scope, io| async move {
            let (tx, rx) = mpsc::channel(4);
            created.send_replace(Some((tx, plans, io.updates.subscribe())));
            channel
                .run(
                    Arc::new(scope),
                    recording::Io {
                        commands: rx,
                        shutdown: io.shutdown,
                        updates: io.updates,
                    },
                    Quality::P720,
                )
                .await;
            if let Some(consent) = &mut consent {
                let _ = consent.close_ios_screen().await;
            }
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
    let originals = root.path().join("originals");
    std::fs::create_dir(&originals).unwrap();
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
            name: "Synthetic room Io".into(),
            room_name: "Own two-take component".into(),
        })
        .await
        .unwrap();
    tokio::time::timeout(WAIT, async {
        while observed.borrow().is_none() {
            observed.changed().await.unwrap();
        }
    })
    .await
    .unwrap();
    let (tx, plans, progress) = observed.borrow_and_update().clone().unwrap();
    let mut first = None;
    for (plan, start, stop) in plans {
        tx.send(recording::Input::Prepare {
            plan: plan.clone(),
            quality: Quality::P720,
        })
        .await
        .unwrap();
        let request = tokio::time::timeout(WAIT, async {
            loop {
                if let Some(r) = inbox.next() {
                    break r;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        let control = Arc::new(sdk::Control::default());
        let codec = Factory::default();
        let backend = control.clone();
        let encoder = codec.clone();
        let owner = thread::current().id();
        let non_send = Rc::new(());
        let spec = Spec {
            participant_name: request.participant_name().into(),
            label: "Room Io draft".into(),
            settings: sdk::settings(),
        };
        request
            .install::<sdk::Fake, _>(
                &mut main,
                sdk::PLAN,
                spec,
                Arc::new(|| {}),
                move |take, start, scope| {
                    assert_eq!(thread::current().id(), owner);
                    let _keep = non_send;
                    let at = (start.local_start_ms() * 1000.).round() as u64;
                    take.start(
                        start,
                        scope,
                        sdk::PLAN,
                        move |p| backend.backend(p),
                        Arc::new(|| {}),
                        move || encoder.create(sdk::settings()).map_err(|_| Error::Platform),
                        move |_| {
                            Ok(Time {
                                timestamp_us: at,
                                duration_us: 100_000,
                            })
                        },
                    )
                },
            )
            .unwrap();
        tokio::time::timeout(WAIT, async {
            loop {
                main.poll();
                if progress.borrow().phase == Progress::Prepared {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        assert!(!progress.borrow().source_ready);
        tx.send(recording::Input::Start(start)).await.unwrap();
        tokio::time::timeout(WAIT, async {
            loop {
                main.poll();
                if control.opens.load(Ordering::Acquire) == 1 {
                    break;
                }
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
        tx.send(recording::Input::Stop(stop)).await.unwrap();
        tokio::time::timeout(WAIT, async {
            loop {
                main.poll();
                if control.stop_pending() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        assert!(main.original.is_some());
        assert_ne!(progress.borrow().phase, Progress::Finished);
        control.stop_ack();
        tokio::time::timeout(WAIT, async {
            loop {
                main.poll();
                if main.original.is_none() && progress.borrow().phase == Progress::Finished {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        sdk::free();
        assert_eq!(control.drops.load(Ordering::Acquire), 1);
        assert_eq!(codec.0.lock().unwrap().drops, 1);
        assert!(!progress.borrow().source_ready);
        let path = originals
            .join("local")
            .join(plan.recording_id().to_string())
            .join(plan.participant_id().to_string())
            .join("completion.json");
        let bytes = std::fs::read(&path).unwrap();
        let done: Completion = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(done.sources[0].state, SourceState::Partial);
        assert_eq!(done.sources[0].captured_seconds, 0.);
        if let Some((old_path, old_bytes)) = &first {
            assert_eq!(std::fs::read(old_path).unwrap(), *old_bytes);
        } else {
            first = Some((path, bytes));
        }
    }
    commands.send(Command::Shutdown).await.unwrap();
    tokio::time::timeout(WAIT, async {
        while !actor.is_finished() {
            main.poll();
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    actor.await.unwrap();
    assert!(main.poll());
    stop_server.send(()).unwrap();
    tokio::time::timeout(WAIT, server).await.unwrap().unwrap();
    sdk::free();
}
