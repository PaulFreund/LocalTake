//! Genuine Core room/Scope/identity lease with synthetic Store and recording
//! Io. The thin factory uses the same selected/run_selected path as production;
//! only clock/archive/record commands are injected. No signaling peer/media.
#[path = "actor_handoff_tests.rs"]
mod handoff;
#[path = "signaling_tests.rs"]
mod signaling;
#[path = "actor_timing_tests.rs"]
mod timing;
use super::*;
use crate::{media_recorder, source_choices::Selection};
use localtake_native_core::{
    Command, Credentials, Endpoint, SavedRoom, Snapshot, Store,
    originals::{Archive, Completion},
    recording::{self, Phase, Recorder, RecorderSnapshot},
};
use std::{fs, io::Write, path::PathBuf, sync::mpsc as sync_channel};
use tokio::sync::{mpsc, watch};

struct Room {
    root: tempfile::TempDir,
    worker: Option<thread::JoinHandle<()>>,
    core: mpsc::Sender<Command>,
    input: mpsc::Sender<recording::Input>,
    state: watch::Receiver<RecorderSnapshot>,
    screen: Screen,
    choices: Selection,
    lock: PathBuf,
}
impl Room {
    fn new(plan: &PreparedTake) -> Self {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().to_owned();
        let plan = plan.clone();
        let choices: Selection = Default::default();
        choices.lock().unwrap().reserve_macos_screen().unwrap();
        let selection = choices.clone();
        let (ready, result) = sync_channel::sync_channel(1);
        let worker = thread::spawn(move || {
            runtime().block_on(async move {
                let profile = path.join("profile");
                let locks = path.join("locks");
                let store = Arc::new(Store::open(&profile, &locks).unwrap());
                let archive = Arc::new(Archive::open(path.join("archive")).unwrap());
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let room = SavedRoom {
                    version: 1,
                    endpoint: Endpoint::parse(&format!(
                        "http://{}",
                        listener.local_addr().unwrap()
                    ))
                    .unwrap(),
                    name: "Synthetic Mac screen factory".into(),
                    credentials: Credentials {
                        room_id: plan.room_id(),
                        participant_id: plan.participant_id(),
                        token: "synthetic-only".into(),
                        invite_token: None,
                    },
                };
                let file = profile.join("rooms").join(format!("{}.json", room.key()));
                fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(file)
                    .unwrap()
                    .write_all(&serde_json::to_vec(&room).unwrap())
                    .unwrap();
                let lock = locks.join(format!("{}-{}.lock", room.key(), plan.participant_id()));
                let (created, mut creation) = mpsc::unbounded_channel();
                let factory: recording::Factory = Arc::new(move |mut scope| {
                    scope.origin = plan.origin();
                    scope.archive = Some(archive.clone());
                    let selected = media_recorder::selected(&scope, selection.clone());
                    let (input, commands) = mpsc::channel(4);
                    let (stop, shutdown) = watch::channel(false);
                    let (updates, state) = watch::channel(RecorderSnapshot::default());
                    created.send((input, state, scope.screen.clone())).unwrap();
                    Recorder::spawn(scope, move |scope, mut core_io| async move {
                        let run = media_recorder::run_selected(
                            scope,
                            recording::Io {
                                commands,
                                shutdown,
                                updates,
                            },
                            selected,
                            None,
                        );
                        tokio::pin!(run);
                        tokio::select! {
                            _=&mut run=>{},
                            _=async {let _=core_io.shutdown.wait_for(|s| *s).await;}=>{
                                stop.send_replace(true);
                                run.await;
                            },
                        }
                        // Core Io stays owned until the actual adapter and all of
                        // its source/writer/selection/live children have joined.
                        drop(core_io);
                    })
                });
                let (core, commands) = mpsc::channel(4);
                let (updates, _snapshots) = watch::channel(Snapshot::default());
                let actor = tokio::spawn(localtake_native_core::run_with_recorder(
                    store, commands, updates, factory,
                ));
                core.send(Command::Resume { key: room.key() })
                    .await
                    .unwrap();
                let (input, state, screen) =
                    tokio::time::timeout(Duration::from_secs(4), creation.recv())
                        .await
                        .unwrap()
                        .unwrap();
                let _socket = tokio::time::timeout(Duration::from_secs(4), listener.accept())
                    .await
                    .unwrap()
                    .unwrap()
                    .0;
                ready.send((core, input, state, screen, lock)).unwrap();
                actor.await.unwrap();
            })
        });
        let (core, input, state, screen, lock) =
            result.recv_timeout(Duration::from_secs(5)).unwrap();
        Self {
            root,
            worker: Some(worker),
            core,
            input,
            state,
            screen,
            choices,
            lock,
        }
    }
    fn send(&self, command: recording::Input) {
        self.input.try_send(command).unwrap();
    }
    fn prepare(&self, plan: &PreparedTake) {
        self.send(recording::Input::Prepare {
            plan: plan.clone(),
            quality: Quality::P720,
        });
    }
    fn stop_after_capture(&self, planned: StoppedTake, clock: &SessionClock) {
        // Mint the successful fixture's authentic stop after its final async
        // capture/live work. A stale pre-start window may already precede a
        // valid encoded hold and must remain invalid in the negative fixture.
        let start = planned.started();
        let mapping = start.prepared().clock();
        let local = planned.local_stop_ms().max(clock.now_ms());
        let server =
            mapping.local_ms + mapping.offset_ms + (local - mapping.local_ms) * mapping.drift;
        let stop = start
            .stop(start.prepared().recording_id(), server, clock)
            .unwrap();
        eprintln!(
            "synthetic actor stop: start={}ms, planned={}ms, issued={}ms",
            start.local_start_ms(),
            planned.local_stop_ms(),
            stop.local_stop_ms()
        );
        self.send(recording::Input::Stop(stop));
    }
    fn phase(&self, phase: Phase, clock: &pump::Clock) {
        clock.until(|| self.state.borrow().phase == phase);
        if phase == Phase::Finished {
            let state = self.state.borrow();
            if state
                .status
                .as_ref()
                .is_some_and(|s| s.state != SourceState::Saved)
            {
                eprintln!(
                    "synthetic actor completion: reason={:?}, status={:?}",
                    state.reason, state.status
                );
            }
        }
    }
    fn leased(&self) -> bool {
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.lock)
            .unwrap();
        match file.try_lock() {
            Ok(()) => false,
            Err(std::fs::TryLockError::WouldBlock) => true,
            Err(error) => panic!("identity lock: {error}"),
        }
    }
    fn disconnect(&self) {
        self.core.try_send(Command::Disconnect).unwrap();
    }
    fn unleased(
        &self,
        main: &crate::macos_screen::pump::Pump<FakePlatform>,
        channel: &Channel,
        clock: &pump::Clock,
    ) {
        if let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            clock.until(|| !self.leased())
        })) {
            eprintln!(
                "room release: main={:?}, control={:?}, joined={}, channelClosed={}, live={:?}",
                main.observe().snapshot(),
                channel.control_for_test().progress(),
                channel.control_for_test().worker_joined(),
                channel.closed(),
                channel.live_progress()
            );
            let state = self.state.borrow();
            eprintln!(
                "recorder phase={:?}, reason={:?}, status={:?}",
                state.phase, state.reason, state.status
            );
            std::panic::resume_unwind(panic);
        }
    }
    fn finish(self, clock: &pump::Clock) {
        self.finish_inspect(clock, |_| {});
    }
    fn finish_inspect(mut self, clock: &pump::Clock, inspect: impl FnOnce(&Archive)) {
        self.core.try_send(Command::Shutdown).unwrap();
        clock.until(|| self.worker.as_ref().unwrap().is_finished());
        self.worker.take().unwrap().join().unwrap();
        assert!(!self.leased());
        assert!(!self.choices.lock().unwrap().locked());
        assert!(self.choices.lock().unwrap().macos_screen_origin().is_none());
        let _reopened = Archive::open(self.root.path().join("archive")).unwrap();
        inspect(&_reopened);
    }
    fn path(&self, plan: &PreparedTake) -> PathBuf {
        self.root
            .path()
            .join("archive/local")
            .join(plan.recording_id().to_string())
            .join(plan.participant_id().to_string())
            .join("completion.json")
    }
    fn completion(&self, plan: &PreparedTake) -> Completion {
        serde_json::from_slice(&fs::read(self.path(plan)).unwrap()).unwrap()
    }
    fn pick(
        &self,
        pump: &crate::macos_screen::pump::Pump<FakePlatform>,
        plans: &Plans,
        codec: Factory,
    ) -> Channel {
        assert_eq!(
            self.choices.lock().unwrap().macos_screen_origin(),
            Some(plans.plan.origin())
        );
        let (_, channel) = pump
            .request_original(plans.request(), OriginalConsent::granted(7, true).unwrap())
            .unwrap();
        let mut choices = self.choices.lock().unwrap();
        choices
            .select_macos_screen(channel.clone(), profile)
            .unwrap();
        choices.macos_screen_codec(codec);
        channel
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        let _ = self.core.try_send(Command::Shutdown);
    }
}
fn picked(
    room: &Room,
    pump: &crate::macos_screen::pump::Pump<FakePlatform>,
    p: &FakePlatform,
    clock: &pump::Clock,
    plans: &Plans,
) -> Channel {
    let channel = room.pick(pump, plans, Factory::new(settings()));
    clock.step(Duration::ZERO);
    let index = p.picks() - 1;
    p.complete(index, Ok(()));
    room.prepare(&plans.plan);
    room.phase(Phase::Prepared, clock);
    assert_eq!(p.probe(index).starts.load(Ordering::Acquire), 0);
    channel
}
fn start(
    room: &Room,
    plans: &mut Plans,
    p: &FakePlatform,
    index: usize,
    clock: &pump::Clock,
) -> StoppedTake {
    let (start, stop) = plans.window(240.);
    let start_ms = start.local_start_ms();
    room.send(recording::Input::Start(start));
    room.phase(Phase::Recording, clock);
    clock.until(|| p.probe(index).starts.load(Ordering::Acquire) == 1);
    clock.until(|| plans.plan.origin().elapsed().as_secs_f64() * 1000. >= start_ms);
    assert!(p.probe(index).emit([10, 20, 30, 255], Color::Srgb));
    thread::sleep(Duration::from_millis(35));
    assert!(p.probe(index).emit([40, 20, 30, 255], Color::Srgb));
    stop
}
fn next(plans: &mut Plans) {
    plans.take.id = uuid::Uuid::new_v4();
    plans.take.command_id = uuid::Uuid::new_v4();
    plans.take.phase = "preparing".into();
    plans.take.ready.clear();
    plans.take.start_at = None;
    plans.take.stop_at = None;
    plans.plan = plans
        .clock
        .prepare_take(
            plans.plan.room_id(),
            plans.plan.participant_id(),
            plans.take.clone(),
        )
        .unwrap();
}

#[test]
fn real_room_factory_requires_explicit_pick_and_fresh_channel_for_each_saved_take() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let room = Room::new(&plans.plan);
        assert!(room.leased());
        assert!(!room.state.borrow().source_ready);
        assert_eq!(p.picks(), 0);
        assert!(!room.screen.state().enabled);
        let first = plans.plan.clone();
        let channel = picked(&room, &pump, &p, clock, &plans);
        let stop = start(&room, &mut plans, &p, 0, clock);
        room.stop_after_capture(stop, &plans.clock);
        room.phase(Phase::Finished, clock);
        assert_eq!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        assert!(room.completion(&first).timing.is_some());
        assert!(!room.state.borrow().source_ready);
        clock.until(|| channel.closed() && pump.observe().snapshot().view.owner.is_none());
        // An unrelated watch refresh cannot re-advertise a consumed channel.
        let mut observed = room.state.clone();
        observed.borrow_and_update();
        room.choices
            .lock()
            .unwrap()
            .macos_screen_codec(Factory::new(settings()));
        clock.until(|| observed.has_changed().unwrap());
        assert!(!room.state.borrow().source_ready);
        let first_bytes = fs::read(room.path(&first)).unwrap();
        next(&mut plans);
        assert!(
            room.choices
                .lock()
                .unwrap()
                .select_macos_screen(channel, profile)
                .is_err()
        );
        room.prepare(&plans.plan);
        clock.until(|| {
            room.state.borrow().recording_id == Some(plans.plan.recording_id())
                && room.state.borrow().phase == Phase::Finished
        });
        assert_ne!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        assert!(!room.path(&plans.plan).exists());
        assert_eq!(p.picks(), 1);
        next(&mut plans);
        let fresh = picked(&room, &pump, &p, clock, &plans);
        let stop = start(&room, &mut plans, &p, 1, clock);
        room.stop_after_capture(stop, &plans.clock);
        room.phase(Phase::Finished, clock);
        assert_eq!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        assert_eq!(fs::read(room.path(&first)).unwrap(), first_bytes);
        assert_eq!(room.completion(&plans.plan).sources.len(), 1);
        assert_eq!(p.picks(), 2);
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
        clock.until(|| fresh.closed());
        room.disconnect();
        clock.until(|| !room.leased());
        room.finish(clock);
        pump::end(pump, clock);
    });
}
#[test]
fn real_room_disconnect_before_selection_releases_lease_without_implicit_capture() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let plans = Plans::new();
        let room = Room::new(&plans.plan);
        assert!(room.leased());
        room.disconnect();
        clock.until(|| !room.leased());
        assert_eq!(p.picks(), 0);
        assert!(!room.path(&plans.plan).exists());
        room.finish(clock);
        pump::end(pump, clock);
    });
}
#[test]
fn real_room_disconnect_waits_for_unbound_picker_main_acknowledgement() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let plans = Plans::new();
        let room = Room::new(&plans.plan);
        let channel = room.pick(&pump, &plans, Factory::new(settings()));
        clock.step(Duration::ZERO);
        assert_eq!(p.picks(), 1);
        room.disconnect();
        thread::sleep(Duration::from_millis(20));
        assert!(room.leased());
        assert!(!channel.closed());
        assert!(p.0.borrow().probes.is_empty());
        clock.until(|| !room.leased());
        assert!(channel.closed());
        assert!(!room.path(&plans.plan).exists());
        room.finish(clock);
        pump::end(pump, clock);
    });
}
#[test]
fn real_room_interrupt_prepared_take_never_starts_and_preserves_failed_completion() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let plans = Plans::new();
        let room = Room::new(&plans.plan);
        let channel = picked(&room, &pump, &p, clock, &plans);
        room.send(recording::Input::Interrupt(
            "Synthetic prepared interruption".into(),
        ));
        room.phase(Phase::Finished, clock);
        assert_eq!(p.probe(0).starts.load(Ordering::Acquire), 0);
        assert_ne!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        let before = fs::read(room.path(&plans.plan)).unwrap();
        clock.until(|| channel.closed());
        room.disconnect();
        clock.until(|| !room.leased());
        assert_eq!(fs::read(room.path(&plans.plan)).unwrap(), before);
        room.finish(clock);
        pump::end(pump, clock);
    });
}
#[test]
fn real_room_disconnect_holds_identity_until_actual_source_os_join_and_archive_finish() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let room = Room::new(&plans.plan);
        let channel = picked(&room, &pump, &p, clock, &plans);
        let control = channel.control_for_test();
        let entered = Arc::new(AtomicBool::new(false));
        let mark = entered.clone();
        let block = JoinBlock {
            released: Arc::new((Mutex::new(false), Condvar::new())),
        };
        let gate = block.released.clone();
        control.set_exit_hook(Arc::new(move || {
            mark.store(true, Ordering::Release);
            let mut ready = gate.0.lock().unwrap();
            while !*ready {
                ready = gate.1.wait(ready).unwrap();
            }
        }));
        let _stop = start(&room, &mut plans, &p, 0, clock);
        room.disconnect();
        clock.until(|| entered.load(Ordering::Acquire));
        assert!(room.leased());
        assert!(!control.worker_joined());
        assert!(!room.path(&plans.plan).exists());
        assert!(room.choices.lock().unwrap().locked());
        block.open();
        room.unleased(&pump, &channel, clock);
        assert!(control.worker_joined());
        assert_ne!(
            room.completion(&plans.plan).sources[0].state,
            SourceState::Saved
        );
        room.finish(clock);
        pump::end(pump, clock);
    });
}
#[test]
fn real_room_lease_outlives_saved_original_while_optional_live_destructor_is_blocked() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let mut plans = Plans::new();
        let room = Room::new(&plans.plan);
        room.screen.set_enabled(true);
        let live = Factory::new(settings());
        let block = live.block_drop();
        let channel = room.pick(&pump, &plans, Factory::new(settings()));
        room.prepare(&plans.plan);
        // Keep Main unserviced until the real writer binds the channel, then
        // inject only the test codec for the separately consented live branch.
        let end = Instant::now() + Duration::from_secs(4);
        loop {
            let bound = channel.bound_for_test();
            if bound {
                break;
            }
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(2));
        }
        channel.live_factory(live.clone());
        clock.step(Duration::ZERO);
        p.complete(0, Ok(()));
        room.phase(Phase::Prepared, clock);
        let stop = start(&room, &mut plans, &p, 0, clock);
        clock.until(|| channel.live_progress() == Some(Progress::Running));
        room.stop_after_capture(stop, &plans.clock);
        room.phase(Phase::Finished, clock);
        assert_eq!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        clock.until(|| block.entered());
        let before = fs::read(room.path(&plans.plan)).unwrap();
        room.disconnect();
        thread::sleep(Duration::from_millis(20));
        assert!(room.leased());
        assert!(!channel.closed());
        assert!(room.choices.lock().unwrap().locked());
        block.open();
        room.unleased(&pump, &channel, clock);
        assert!(channel.closed());
        assert_eq!(fs::read(room.path(&plans.plan)).unwrap(), before);
        room.finish(clock);
        pump::end(pump, clock);
    });
}
#[test]
fn real_room_picker_failure_cannot_publish_prepared_or_saved_or_leak_lease() {
    pump::headless(|clock| {
        let (pump, p, _) = pump::setup_pump();
        let plans = Plans::new();
        let room = Room::new(&plans.plan);
        let channel = room.pick(&pump, &plans, Factory::new(settings()));
        room.prepare(&plans.plan);
        clock.step(Duration::ZERO);
        p.complete(0, Err(Error::Cancelled));
        room.phase(Phase::Finished, clock);
        assert!(p.0.borrow().probes.is_empty());
        assert_ne!(
            room.state.borrow().status.as_ref().unwrap().state,
            SourceState::Saved
        );
        clock.until(|| channel.closed());
        room.disconnect();
        clock.until(|| !room.leased());
        room.finish(clock);
        pump::end(pump, clock);
    });
}
