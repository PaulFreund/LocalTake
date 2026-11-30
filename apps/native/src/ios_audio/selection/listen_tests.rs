//! The receive candidate uses real Slint callbacks, real playback workers and,
//! in the actor case, the production recorder and an owned loopback server.
use super::fixtures::{headless, until};
use crate::{
    StudioWindow, device_ui,
    ios_audio::{
        self, bridge,
        scope::Output,
        session::{self, Close, tests::playback::Fixture},
        sources::Sources,
    },
    playback, playback_ui,
    source_choices::{self, Selection},
};
use localtake_native_core::{Command, Lifecycle, Snapshot, Store};
use std::{
    cell::{Cell, RefCell},
    fs,
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

trait Link {
    fn pump(&self);
    fn close(&self) -> Result<Close, String>;
}
struct Bound<B: session::Backend> {
    owner: bridge::Owner<B>,
    receive: mpsc::Receiver<bridge::Wake>,
}
impl<B: session::Backend> Link for Bound<B> {
    fn pump(&self) {
        while let Ok(wake) = self.receive.try_recv() {
            let _ = wake.deliver(&self.owner);
        }
    }
    fn close(&self) -> Result<Close, String> {
        self.owner.close().map_err(|e| e.to_string())
    }
}
struct Slot {
    link: Box<dyn Link>,
    client: bridge::Client,
    fixture: Fixture,
}
struct Driver {
    selection: Selection,
    life: Lifecycle,
    slot: RefCell<Option<Slot>>,
    installs: Cell<usize>,
}
impl super::super::Owner for Driver {
    fn choose(&self, _: &Selection, _: String, _: String) -> Result<(), String> {
        panic!("receive-only UI must not choose input")
    }
    fn choose_output(&self, selection: &Selection) -> Result<(), String> {
        assert!(selection.try_lock().is_ok());
        assert!(self.slot.borrow().is_none());
        let fixture = Fixture::new();
        let data = fixture.clone();
        let sources = Sources::playback(self.life.clone(), move |life| data.prepare(life)).unwrap();
        let (send, receive) = mpsc::sync_channel(1);
        let (owner, client) = bridge::Owner::new(
            sources,
            self.life.clone(),
            Arc::new(move |wake| send.try_send(wake).map_err(|_| ())),
            Arc::new(|_, _| panic!("receive-only cannot capture")),
        )
        .unwrap();
        selection
            .lock()
            .unwrap()
            .set_ios_output(Some(Output::new(client.clone()).unwrap()))?;
        self.slot.replace(Some(Slot {
            link: Box::new(Bound { owner, receive }),
            client,
            fixture,
        }));
        self.installs.set(self.installs.get() + 1);
        Ok(())
    }
    fn revoke_input(&self) { /* This driver owns no microphone. */
    }
    fn revoke(&self) {
        assert!(self.selection.try_lock().is_ok());
        if let Some(slot) = self.slot.borrow().as_ref() {
            slot.client.revoke();
        }
    }
    fn retire(&self) -> Result<(), String> {
        assert!(self.selection.try_lock().is_ok());
        let result = self
            .slot
            .borrow()
            .as_ref()
            .map(|slot| slot.link.close())
            .transpose()?;
        match result {
            Some(Close::Pending) => Err("Ausgabe noch nicht bestätigt beendet.".into()),
            _ => {
                self.slot.take();
                Ok(())
            }
        }
    }
}
impl Driver {
    fn pump(&self) {
        if let Some(slot) = self.slot.borrow().as_ref() {
            slot.link.pump();
        }
    }
    fn fixture(&self) -> Fixture {
        self.slot.borrow().as_ref().unwrap().fixture.clone()
    }
}
#[derive(Clone)]
struct Denied(Rc<Cell<usize>>);
impl ios_audio::Backend for Denied {
    type KeepAlive = ();
    fn snapshot(&self) -> ios_audio::Snapshot {
        self.0.set(self.0.get() + 1);
        ios_audio::Snapshot {
            bundle: true,
            purpose: true,
            permission: ios_audio::Permission::Denied,
        }
    }
    fn request(
        &self,
        _: impl Fn(bool) + Send + Sync + 'static,
    ) -> Result<(), ios_audio::NotStarted> {
        panic!("listen must not request microphone permission")
    }
    fn inventory(&self) -> crate::devices::Inventory {
        panic!("listen must not query microphone inventory")
    }
    fn active_inputs(&self, _: Lifecycle) -> crate::devices::Inventory {
        panic!("listen must not query active inputs")
    }
}
#[derive(Default)]
struct Gate {
    hold: Mutex<bool>,
    entered: AtomicBool,
    wake: Condvar,
}
impl Gate {
    fn release(&self) {
        *self.hold.lock().unwrap() = false;
        self.wake.notify_all();
    }
    fn wait(&self) -> bool {
        let mut hold = self.hold.lock().unwrap();
        self.entered.store(true, Ordering::Release);
        let end = Instant::now() + Duration::from_secs(5);
        while *hold && Instant::now() < end {
            hold = self
                .wake
                .wait_timeout(hold, end.saturating_duration_since(Instant::now()))
                .unwrap()
                .0;
        }
        !*hold
    }
}
struct Sink {
    signal: Arc<playback::Signal>,
    end: Arc<Gate>,
}
impl playback::Output for Sink {
    fn capacity(&mut self) -> playback::Result<Option<usize>> {
        thread::sleep(Duration::from_millis(1));
        Ok((!self.signal.stopped()).then_some(960))
    }
    fn write(&mut self, s: &[f32]) -> playback::Result<()> {
        assert_eq!(s.len(), 960);
        assert!(s.iter().all(|v| v.is_finite()));
        Ok(())
    }
}
impl Drop for Sink {
    fn drop(&mut self) {
        self.signal.ios_queue_disposed(self.end.wait());
    }
}
struct Ui {
    app: StudioWindow,
    selection: Selection,
    driver: Rc<Driver>,
    permission: Denied,
    ui: Rc<ios_audio::Ui<Denied>>,
    controls: playback::Controls,
    end: Arc<Gate>,
    outputs: Arc<AtomicUsize>,
    life: Lifecycle,
}
impl Ui {
    fn new() -> Self {
        let app = StudioWindow::new().unwrap();
        let life = Lifecycle::default();
        let selection: Selection = Default::default();
        let driver = Rc::new(Driver {
            selection: selection.clone(),
            life: life.clone(),
            slot: RefCell::default(),
            installs: Cell::new(0),
        });
        let permission = Denied(Rc::new(Cell::new(0)));
        let controls = playback::Controls::default();
        let devices = device_ui::bind_with_playback(&app, selection.clone(), controls.clone());
        let choices =
            ios_audio::selection::Choices::new(selection.clone(), driver.clone(), life.clone());
        let ui =
            ios_audio::bind_sources_with(&app, devices, life.clone(), permission.clone(), choices);
        playback_ui::bind(&app, controls.clone());
        playback_ui::render(&app, &controls);
        assert_eq!(permission.0.get(), 0);
        assert_eq!(driver.installs.get(), 0);
        Self {
            app,
            selection,
            driver,
            permission,
            ui,
            controls,
            end: Arc::default(),
            outputs: Arc::default(),
            life,
        }
    }
    fn factory(&self) -> localtake_native_core::playback::Factory {
        let end = self.end.clone();
        let outputs = self.outputs.clone();
        source_choices::ios_playback_factory(
            self.selection.clone(),
            self.controls.clone(),
            Arc::new(move |signal| {
                signal.ios_queue_attempt()?;
                outputs.fetch_add(1, Ordering::AcqRel);
                Ok(Box::new(Sink {
                    signal,
                    end: end.clone(),
                }))
            }),
        )
    }
    fn render(&self) {
        self.driver.pump();
        playback_ui::render(&self.app, &self.controls);
    }
    fn choose(&self) {
        self.app.invoke_choose_ios_output(true);
        assert!(
            self.app.get_source_error().is_empty(),
            "{}",
            self.app.get_source_error()
        );
        assert!(self.app.get_ios_output_consent_selected());
        assert_eq!(self.app.get_source_count(), 0);
    }
    fn finish(&self) {
        use ios_audio::selection::Owner;
        self.ui.shutdown();
        self.driver.pump();
        self.driver.retire().unwrap();
        self.controls.shutdown();
    }
}

#[test]
fn receive_ui_works_with_denied_microphone_and_never_makes_an_input_row_or_permission_request() {
    headless(|| async {
        let h = Ui::new();
        assert!(h.app.get_ios_audio_candidate());
        assert!(!h.app.get_playback_available());
        h.choose();
        let data = h.driver.fixture();
        assert_eq!(h.permission.0.get(), 0);
        assert_eq!(data.count("watch"), 0);
        h.app.invoke_refresh_microphone_permission();
        assert!(!h.app.get_microphone_permission_granted());
        assert!(h.app.get_ios_output_consent_selected());
        assert_eq!(data.count("watch"), 0);
        let mut output = h.factory()();
        let (specs, consent) = source_choices::freeze(h.selection.clone()).unwrap();
        assert!(specs.is_empty());
        h.app.set_source_choice_locked(true);
        h.app.set_connected(true);
        h.render();
        assert!(h.app.get_playback_available());
        assert!(!h.app.get_playback_enabled());
        h.app.invoke_choose_ios_output(false);
        assert_eq!(h.driver.installs.get(), 1);
        h.app.invoke_toggle_playback();
        until(|| {
            h.render();
            output.audio.state().ready
        })
        .await;
        assert_eq!(data.count("activate"), 1);
        assert_eq!(h.outputs.load(Ordering::Acquire), 1);
        h.app.invoke_refresh_microphone_permission();
        assert!(output.audio.state().enabled);
        output.close().await.unwrap();
        consent.close_ios_playback().await;
        drop(consent);
        h.app.set_source_choice_locked(false);
        h.app.set_connected(false);
        h.render();
        assert!(!h.app.get_ios_output_consent_selected());
        assert!(!h.app.get_playback_available());
        h.finish();
        assert_eq!(data.count("deactivate"), 1);
    });
}

struct Core {
    root: tempfile::TempDir,
    store: Arc<Store>,
    commands: tokio::sync::mpsc::Sender<Command>,
    updates: tokio::sync::watch::Receiver<Snapshot>,
    endpoint: String,
    close: crate::session_close::SessionClose,
    picker: Rc<crate::folder_picker::FolderPicker>,
}
impl Core {
    fn new(h: &Ui) -> Self {
        use localtake_server::coordinator::{Config, Coordinator};
        let root = tempfile::tempdir().unwrap();
        let store = Arc::new(
            Store::open(
                root.path().join("profiles/default"),
                root.path().join("locks"),
            )
            .unwrap(),
        );
        let (commands, receiver) = tokio::sync::mpsc::channel(16);
        let (updates, state) = tokio::sync::watch::channel(Snapshot::default());
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let (ready, startup) = mpsc::sync_channel(1);
        let picker = crate::bind(&h.app, commands.clone());
        let recorder = crate::media_recorder::factory(h.selection.clone(), None);
        let playback = h.factory();
        let life = h.life.clone();
        let child_store = store.clone();
        let shutdown = commands.clone();
        let worker = thread::spawn(move || -> std::io::Result<()> {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            rt.block_on(async move{
                let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let endpoint=format!("http://{}",listener.local_addr().unwrap());
                let mut config=Config::new("x".repeat(64),endpoint.clone());config.turn_enabled=false;assert!(config.telemetry.is_none()&&config.client_dir.is_none());
                let coordinator=Coordinator::new(config).unwrap();let app=coordinator.clone();let(server_stop,server_stopped)=tokio::sync::oneshot::channel();
                let server=tokio::spawn(async move{axum::serve(listener,localtake_server::http::router(app)).with_graceful_shutdown(async{let _=server_stopped.await;}).await.unwrap();});
                ready.send(endpoint).unwrap();let mut actor=tokio::spawn(localtake_native_core::run_with_lifecycle(child_store,receiver,updates,recorder,Some(playback),life));
                tokio::select!{result=&mut actor=>result.unwrap(),_=stopped=>{let _=shutdown.send(Command::Shutdown).await;actor.await.unwrap();}}
                coordinator.shutdown();let _=server_stop.send(());tokio::time::timeout(Duration::from_secs(5),server).await.unwrap().unwrap();
            });
            Ok(())
        });
        let endpoint = startup.recv_timeout(Duration::from_secs(5)).unwrap();
        let driver = h.driver.clone();
        let selection = h.selection.clone();
        let mut close = crate::session_close::SessionClose::new(stop, move || {
            use ios_audio::selection::Owner;
            driver.retire()?;
            selection.lock().unwrap().clear()
        });
        let ui = h.ui.clone();
        close.cancel_before_stop(move || ui.shutdown());
        close.attach(worker);
        Self {
            root,
            store,
            commands,
            updates: state,
            endpoint,
            close,
            picker,
        }
    }
    fn tick(&mut self, h: &Ui) -> Snapshot {
        h.driver.pump();
        let s = self.updates.borrow_and_update().clone();
        crate::render(&h.app, s.clone());
        h.render();
        s
    }
    async fn wait(&mut self, h: &Ui, ready: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let mut result = Snapshot::default();
        until(|| {
            result = self.tick(h);
            ready(&result)
        })
        .await;
        result
    }
    async fn finish(&mut self, h: &Ui) {
        self.picker.shutdown();
        self.close.request();
        until(|| {
            h.driver.pump();
            self.close.poll()
        })
        .await;
        self.close.result().unwrap();
        assert!(self.close.evidence().worker_joined);
        h.finish();
    }
}

#[test]
fn real_receive_only_core_keeps_identity_and_consent_until_output_join_then_requires_new_click() {
    headless(|| async {
        let h = Ui::new();
        let mut core = Core::new(&h);
        h.choose();
        let first_data = h.driver.fixture();
        h.app.invoke_create_room(
            core.endpoint.clone().into(),
            "Synthetic receiver".into(),
            "Owned output-only room".into(),
        );
        let first = core
            .wait(&h, |s| s.connected && !s.busy && s.session_open)
            .await;
        assert!(h.selection.lock().unwrap().locked());
        assert_eq!(h.app.get_source_count(), 0);
        assert!(h.app.get_playback_available());
        let key = first.active.as_ref().unwrap().key.clone();
        let participant = first.participant_id.unwrap();
        let profile = core
            .root
            .path()
            .join("profiles/default/rooms")
            .join(format!("{key}.json"));
        let saved = fs::read(&profile).unwrap();
        let lock = fs::File::options()
            .read(true)
            .write(true)
            .open(
                core.root
                    .path()
                    .join("locks")
                    .join(format!("{key}-{participant}.lock")),
            )
            .unwrap();
        assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
        h.app.invoke_toggle_playback();
        until(|| {
            core.tick(&h);
            h.app
                .get_playback_status()
                .starts_with("Audioausgabe aktiv")
        })
        .await;
        *h.end.hold.lock().unwrap() = true;
        h.app.invoke_disconnect_room();
        until(|| {
            core.tick(&h);
            h.end.entered.load(Ordering::Acquire)
        })
        .await;
        assert!(h.selection.lock().unwrap().locked());
        assert!(h.app.get_source_choice_locked());
        assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
        assert_eq!(fs::read(&profile).unwrap(), saved);
        assert_eq!(first_data.count("deactivate"), 0);
        h.app.invoke_choose_ios_output(true);
        assert_eq!(h.driver.installs.get(), 1);
        h.end.release();
        core.wait(&h, |s| !s.connected && !s.busy && !s.session_open)
            .await;
        lock.try_lock().unwrap();
        lock.unlock().unwrap();
        assert!(!h.app.get_ios_output_consent_selected());
        // A later opening cannot inherit the old checkbox or output capability.
        h.app.invoke_resume_room(key.clone().into());
        let without = core
            .wait(&h, |s| s.connected && !s.busy && s.session_open)
            .await;
        assert_eq!(without.participant_id, Some(participant));
        assert!(!h.app.get_playback_available());
        assert!(!h.app.get_ios_output_consent_selected());
        assert_eq!(h.outputs.load(Ordering::Acquire), 1);
        h.app.invoke_disconnect_room();
        core.wait(&h, |s| !s.connected && !s.busy && !s.session_open)
            .await;
        h.choose();
        assert_eq!(h.driver.installs.get(), 2);
        let next_data = h.driver.fixture();
        h.app.invoke_resume_room(key.clone().into());
        let resumed = core
            .wait(&h, |s| s.connected && !s.busy && s.session_open)
            .await;
        assert_eq!(resumed.active.as_ref().unwrap().key, key);
        assert_eq!(resumed.participant_id, Some(participant));
        assert_eq!(fs::read(&profile).unwrap(), saved);
        h.app.invoke_toggle_playback();
        until(|| {
            core.tick(&h);
            h.outputs.load(Ordering::Acquire) == 2 && h.app.get_playback_enabled()
        })
        .await;
        assert_eq!(h.permission.0.get(), 0);
        assert_eq!(core.store.list().unwrap().rooms.len(), 1);
        assert!(
            !core.root.path().join("archive").exists()
                && !core.root.path().join("originals").exists()
        );
        core.finish(&h).await;
        lock.try_lock().unwrap();
        lock.unlock().unwrap();
        assert_eq!(next_data.count("deactivate"), 1);
        assert!(core.commands.is_closed());
    });
}

#[test]
fn receive_shutdown_cancels_queued_main_job_before_sdk_preparation_and_unlocks_only_after_join() {
    headless(|| async {
        let h = Ui::new();
        h.choose();
        let data = h.driver.fixture();
        let mut output = h.factory()();
        let (_, consent) = source_choices::freeze(h.selection.clone()).unwrap();
        h.app.set_source_choice_locked(true);
        h.app.set_connected(true);
        h.render();
        h.app.invoke_toggle_playback();
        until(|| output.audio.state().enabled).await;
        // Do not pump the main bridge. Cancellation must unblock the real worker.
        h.ui.shutdown();
        output.request_close();
        output.close().await.unwrap();
        consent.close_ios_playback().await;
        drop(consent);
        h.driver.pump();
        assert!(!h.selection.lock().unwrap().locked());
        assert_eq!(data.count("watch"), 0);
        assert_eq!(h.outputs.load(Ordering::Acquire), 0);
        assert_eq!(h.permission.0.get(), 0);
        h.finish();
    });
}

// Always retire the owned workers/server before reporting an expected red
// assertion. This regression must not leave background fixture work behind.
async fn revoked_receive_ui(revoke: impl FnOnce(&Ui)) {
    let h = Ui::new();
    h.choose();
    let data = h.driver.fixture();
    let mut output = h.factory()();
    let (_, consent) = source_choices::freeze(h.selection.clone()).unwrap();
    h.app.set_source_choice_locked(true);
    h.app.set_connected(true);
    h.render();
    h.app.invoke_toggle_playback();
    until(|| {
        h.render();
        output.audio.state().ready
    })
    .await;
    revoke(&h);
    h.render();
    let hidden = !h.app.get_playback_available() && !h.controls.ios_granted();
    let choice_cleared = !h.app.get_ios_output_consent_selected();
    output.audio.set_enabled(false);
    h.app.invoke_toggle_playback();
    let enable_denied = !output.audio.state().enabled;
    output.close().await.unwrap();
    consent.close_ios_playback().await;
    drop(consent);
    h.driver.pump();
    h.app.set_connected(false);
    h.app.set_source_choice_locked(false);
    h.render();
    h.finish();
    assert_eq!(data.count("activate"), 1);
    assert_eq!(data.count("deactivate"), 1);
    assert_eq!(h.outputs.load(Ordering::Acquire), 1);
    assert_eq!(h.permission.0.get(), 0);
    assert!(choice_cleared);
    assert!(
        hidden,
        "revoked room must not retain cached UI playback admission"
    );
    assert!(
        enable_denied,
        "a forged callback must not enable a revoked room"
    );
}

#[test]
fn receive_ui_rechecks_fast_lifecycle_before_display_and_enable() {
    headless(|| async {
        revoked_receive_ui(|h| {
            h.life.suspend();
            h.life.resume();
        })
        .await;
    });
}

#[test]
fn receive_ui_rechecks_explicit_revocation_before_display_and_enable() {
    headless(|| async {
        revoked_receive_ui(|h| {
            ios_audio::selection::Owner::revoke(&*h.driver);
        })
        .await;
    });
}

#[test]
fn receive_core_fast_scene_cycle_holds_identity_until_join_and_requires_new_choice_and_ack() {
    headless(|| async {
        let h = Ui::new();
        let mut core = Core::new(&h);
        h.choose();
        let old = h.driver.fixture();
        h.app.invoke_create_room(
            core.endpoint.clone().into(),
            "Synthetic receiver".into(),
            "Owned lifecycle room".into(),
        );
        let first = core
            .wait(&h, |s| s.connected && !s.busy && s.session_open)
            .await;
        let key = first.active.as_ref().unwrap().key.clone();
        let participant = first.participant_id.unwrap();
        let profile = core
            .root
            .path()
            .join("profiles/default/rooms")
            .join(format!("{key}.json"));
        let saved = fs::read(&profile).unwrap();
        let lock = fs::File::options()
            .read(true)
            .write(true)
            .open(
                core.root
                    .path()
                    .join("locks")
                    .join(format!("{key}-{participant}.lock")),
            )
            .unwrap();
        h.app.invoke_toggle_playback();
        until(|| {
            core.tick(&h);
            h.app
                .get_playback_status()
                .starts_with("Audioausgabe aktiv")
        })
        .await;
        *h.end.hold.lock().unwrap() = true;
        h.life.suspend();
        h.life.resume();
        until(|| {
            core.tick(&h);
            h.end.entered.load(Ordering::Acquire)
        })
        .await;
        let pending = core.tick(&h);
        assert_eq!(pending.lifecycle.generation, 1);
        assert!(pending.lifecycle.reopen_required && pending.busy);
        assert!(h.selection.lock().unwrap().locked());
        assert!(h.app.get_source_choice_locked());
        assert!(!h.app.get_playback_available());
        assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
        assert_eq!(fs::read(&profile).unwrap(), saved);
        h.app.invoke_choose_ios_output(true);
        assert_eq!(h.driver.installs.get(), 1);
        assert_eq!(old.count("deactivate"), 0);
        h.end.release();
        let closed = core
            .wait(&h, |s| !s.connected && !s.busy && !s.session_open)
            .await;
        assert!(closed.lifecycle.reopen_required && !closed.lifecycle.suspended);
        lock.try_lock().unwrap();
        lock.unlock().unwrap();
        assert!(!h.app.get_ios_output_consent_selected());
        assert_eq!(h.outputs.load(Ordering::Acquire), 1);
        h.choose();
        assert_eq!(h.driver.installs.get(), 2);
        let next = h.driver.fixture();
        h.app.invoke_resume_room(key.clone().into());
        let resumed = core
            .wait(&h, |s| s.connected && !s.busy && s.session_open)
            .await;
        assert_eq!(resumed.active.as_ref().unwrap().key, key);
        assert_eq!(resumed.participant_id, Some(participant));
        assert!(!resumed.lifecycle.reopen_required);
        assert_eq!(fs::read(&profile).unwrap(), saved);
        assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
        assert!(!h.app.get_playback_enabled());
        h.app.invoke_toggle_playback();
        until(|| {
            core.tick(&h);
            h.outputs.load(Ordering::Acquire) == 2
                && h.app
                    .get_playback_status()
                    .starts_with("Audioausgabe aktiv")
        })
        .await;
        assert_eq!(h.permission.0.get(), 0);
        assert_eq!(h.app.get_source_count(), 0);
        core.finish(&h).await;
        lock.try_lock().unwrap();
        lock.unlock().unwrap();
        assert_eq!(next.count("deactivate"), 1);
        assert!(
            !core.root.path().join("archive").exists()
                && !core.root.path().join("originals").exists()
        );
    });
}
