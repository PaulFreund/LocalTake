//! Real Slint properties/callbacks and real adapter workers on a synthetic main
//! thread. No native window, event loop, Apple SDK or sensor is used. The
//! separate actor cases add their own loopback-only coordinator.
use super::super::*;
use crate::{
    StudioWindow,
    audio_source::{self, Control, Format, Source, State},
    device_ui,
    devices::{Device, Inventory},
    ios_audio::{
        self, bridge,
        scope::{Input, Output},
        session::{
            self, Close,
            tests::{duplex::Fixture, playback::Fixture as OutputFixture},
        },
        sources::Sources,
    },
    media_recorder::Spec,
    playback, playback_ui, source_choices,
};
use slint::platform::{
    Platform, WindowAdapter,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};
use std::{
    future::Future,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const UID: &str = "private-selected-input";
const NEXT_UID: &str = "private-next-input";
struct SoftwareOnly(Rc<Cell<usize>>);
impl Platform for SoftwareOnly {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        self.0.set(self.0.get() + 1);
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}
pub(super) fn headless<F, Fut>(test: F)
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + 'static,
{
    on_software_main(test, false);
}
#[cfg(any(windows, target_os = "macos"))]
pub(super) fn headless_with_recorder<F, Fut>(test: F)
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + 'static,
{
    on_software_main(test, true);
}
fn on_software_main<F, Fut>(test: F, threaded_recorder: bool)
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + 'static,
{
    static MAIN: Mutex<()> = Mutex::new(());
    let _main = MAIN.lock().unwrap_or_else(|e| e.into_inner());
    thread::Builder::new()
        .name("ios-synthetic-main".into())
        .spawn(move || {
            let windows = Rc::new(Cell::new(0));
            slint::platform::set_platform(Box::new(SoftwareOnly(windows.clone()))).unwrap();
            let mut runtime = if threaded_recorder {
                let mut builder = tokio::runtime::Builder::new_multi_thread();
                builder.worker_threads(2);
                builder
            } else {
                tokio::runtime::Builder::new_current_thread()
            };
            runtime.enable_all().build().unwrap().block_on(test());
            assert_eq!(
                windows.get(),
                1,
                "one software-only adapter, never a native window"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
pub(super) async fn until(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(4);
    while !ready() {
        assert!(Instant::now() < end, "integrated UI/bridge deadline");
        tokio::task::yield_now().await;
        thread::sleep(Duration::from_millis(1));
    }
}
#[derive(Default)]
pub(super) struct Gate {
    held: Mutex<bool>,
    wake: Condvar,
    entered: AtomicBool,
}
pub(super) struct Held(Arc<Gate>);
impl Drop for Held {
    fn drop(&mut self) {
        *self.0.held.lock().unwrap() = false;
        self.0.wake.notify_all();
    }
}
impl Gate {
    pub(super) fn hold(self: &Arc<Self>) -> Held {
        self.entered.store(false, Ordering::Release);
        *self.held.lock().unwrap() = true;
        Held(self.clone())
    }
    pub(super) fn entered(&self) -> bool {
        self.entered.load(Ordering::Acquire)
    }
    fn wait(&self) -> bool {
        let mut held = self.held.lock().unwrap();
        if !*held {
            return true;
        }
        self.entered.store(true, Ordering::Release);
        let end = Instant::now() + Duration::from_secs(5);
        while *held {
            let now = Instant::now();
            if now >= end {
                return false;
            }
            held = self.wake.wait_timeout(held, end - now).unwrap().0;
        }
        true
    }
}
trait Link {
    fn pump(&self);
    fn close(&self) -> audio_source::Result<Close>;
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
    fn close(&self) -> audio_source::Result<Close> {
        self.owner.close()
    }
}
struct Record {
    link: Rc<dyn Link>,
    client: bridge::Client,
    fixture: SessionFixture,
}
enum SessionFixture {
    Duplex(Fixture),
    Output(OutputFixture),
}
impl SessionFixture {
    fn occupied(&self) -> bool {
        match self {
            Self::Duplex(fixture) => fixture.occupied(),
            Self::Output(fixture) => fixture.occupied(),
        }
    }
}
pub(super) struct Driver {
    selection: Selection,
    life: Lifecycle,
    current: Cell<Option<usize>>,
    records: RefCell<Vec<Record>>,
    pub(super) input_end: Arc<Gate>,
    pub(super) installs: Cell<usize>,
    live_fixture: bool,
    room_changes: bool,
    pub(super) capture_starts: Arc<AtomicUsize>,
    pub(super) source_ends: Arc<AtomicUsize>,
    main: thread::ThreadId,
}
impl Driver {
    pub(super) fn fixture(&self, index: usize) -> Fixture {
        match &self.records.borrow()[index].fixture {
            SessionFixture::Duplex(fixture) => fixture.clone(),
            SessionFixture::Output(_) => panic!("expected a duplex fixture"),
        }
    }
    pub(super) fn output_fixture(&self, index: usize) -> OutputFixture {
        match &self.records.borrow()[index].fixture {
            SessionFixture::Duplex(_) => panic!("expected an output-only fixture"),
            SessionFixture::Output(fixture) => fixture.clone(),
        }
    }
    pub(super) fn pump(&self) {
        let links: Vec<_> = self
            .records
            .borrow()
            .iter()
            .map(|r| r.link.clone())
            .collect();
        for link in links {
            link.pump();
        }
    }
    pub(super) fn both_queued(&self) -> bool {
        self.current.get().is_some_and(|i| {
            self.records.borrow()[i].client.waiting_roles_for_test() == (true, true)
        })
    }
    pub(super) fn input_queued(&self) -> bool {
        self.current
            .get()
            .is_some_and(|i| self.records.borrow()[i].client.waiting_roles_for_test().0)
    }
    fn outside_choice_lock(&self) {
        assert_eq!(thread::current().id(), self.main);
        assert!(
            self.selection.try_lock().is_ok(),
            "native boundary under selection mutex"
        );
    }
    fn install_input(&self, uid: String) -> Result<Input, String> {
        self.outside_choice_lock();
        assert!(uid == UID || (self.room_changes && uid == NEXT_UID));
        assert!(self.current.get().is_none());
        assert!(
            self.records.borrow().iter().all(|r| !r.fixture.occupied()),
            "old actual session still owns input/output"
        );
        let fixture = Fixture::for_input(&uid);
        if uid == NEXT_UID {
            fixture.set_input_format(44_100.0, 1);
        }
        let seen = fixture.clone();
        let choices = self.selection.clone();
        let expected = uid.clone();
        let main = self.main;
        let sources = Sources::new(uid, self.life.clone(), move |uid, life| {
            assert_eq!(thread::current().id(), main);
            assert!(choices.try_lock().is_ok());
            assert_eq!(uid, expected);
            seen.prepare(life)
        })
        .map_err(|e| e.to_string())?;
        let (send, receive) = mpsc::sync_channel(1);
        let ending = self.input_end.clone();
        let live_fixture = self.live_fixture;
        #[cfg(any(windows, target_os = "macos"))]
        let room_changes = self.room_changes;
        let starts = self.capture_starts.clone();
        let ends = self.source_ends.clone();
        let (owner, client) = bridge::Owner::new(
            sources,
            self.life.clone(),
            Arc::new(move |wake| send.try_send(wake).map_err(|_| ())),
            Arc::new(move |control: Control, access| {
                access.check()?;
                #[cfg(any(windows, target_os = "macos"))]
                if room_changes && matches!(&control.plan, audio_source::Capture::Recording(_)) {
                    let result = crate::media_recorder::device_test_room::record_pcm(
                        control,
                        access.settings(),
                        || access.check(),
                    );
                    if !ending.wait() {
                        return Err(audio_source::Error::Release("synthetic input end", -1));
                    }
                    ends.fetch_add(1, Ordering::AcqRel);
                    return result;
                }
                if !control.prepared(Format::float(access.settings())?)? {
                    return Ok(());
                }
                let capture = control.wait_capture();
                if live_fixture {
                    if let Some(capture) = capture {
                        let audio_source::CaptureStart::Live(observer) = capture else {
                            panic!("actor fixture has no recording/archive capability");
                        };
                        if control.running()? {
                            starts.fetch_add(1, Ordering::AcqRel);
                            // One synthetic silent quantum, no microphone or
                            // original writer. The real live worker owns Opus.
                            let settings = access.settings();
                            observer.samples(
                                settings,
                                0,
                                &vec![0.0; 960 * usize::from(settings.channels)],
                            );
                            while control.wait_until(Instant::now() + Duration::from_millis(2)) {
                                if access.check().is_err() {
                                    break;
                                }
                            }
                        }
                    }
                } else {
                    assert!(capture.is_none(), "test never starts capture");
                }
                if ending.wait() {
                    ends.fetch_add(1, Ordering::AcqRel);
                    Ok(())
                } else {
                    Err(audio_source::Error::Release("synthetic input end", -1))
                }
            }),
        )
        .map_err(|e| e.to_string())?;
        let link: Rc<dyn Link> = Rc::new(Bound { owner, receive });
        self.add_record(link, client.clone(), SessionFixture::Duplex(fixture));
        Ok(Input::new(client))
    }
    fn add_record(&self, link: Rc<dyn Link>, client: bridge::Client, fixture: SessionFixture) {
        let index = self.records.borrow().len();
        self.records.borrow_mut().push(Record {
            link,
            client,
            fixture,
        });
        self.current.set(Some(index));
        self.installs.set(self.installs.get() + 1);
    }
    fn try_retire(&self) -> Result<bool, String> {
        self.outside_choice_lock();
        let Some(index) = self.current.get() else {
            return Ok(true);
        };
        let link = self.records.borrow()[index].link.clone();
        match link.close().map_err(|e| e.to_string())? {
            Close::Pending => Ok(false),
            Close::Closed => {
                self.current.set(None);
                Ok(true)
            }
        }
    }
}
impl Owner for Driver {
    fn choose(&self, selection: &Selection, uid: String, label: String) -> Result<(), String> {
        let input = self.install_input(uid)?;
        selection.lock().unwrap().add_ios_input(input, label)
    }
    fn revoke(&self) {
        self.outside_choice_lock();
        if let Some(index) = self.current.get() {
            self.records.borrow()[index].client.revoke();
        }
    }
    fn retire(&self) -> Result<(), String> {
        if self.try_retire()? {
            Ok(())
        } else {
            Err("Originale iOS-Quelle oder Ausgabe noch nicht bestätigt beendet.".into())
        }
    }
    fn room_devices_supported(&self) -> bool {
        self.room_changes
    }
    fn room_inputs(&self) -> Result<Inventory, String> {
        self.outside_choice_lock();
        Ok(inventory(self.room_changes))
    }
    fn retire_room_audio(&self) -> Result<bool, String> {
        self.outside_choice_lock();
        if self
            .current
            .get()
            .is_some_and(|index| !self.records.borrow()[index].client.input_released())
        {
            return Ok(false);
        }
        self.try_retire()
    }
    fn room_input(&self, uid: String) -> Result<Input, String> {
        self.install_input(uid)
    }
    fn room_output(&self) -> Result<Output, String> {
        self.outside_choice_lock();
        assert!(self.current.get().is_none());
        assert!(self.records.borrow().iter().all(|r| !r.fixture.occupied()));
        let fixture = OutputFixture::new();
        let seen = fixture.clone();
        let sources = Sources::playback(self.life.clone(), move |life| seen.prepare(life)).unwrap();
        let (send, receive) = mpsc::sync_channel(1);
        let (owner, client) = bridge::Owner::new(
            sources,
            self.life.clone(),
            Arc::new(move |wake| send.try_send(wake).map_err(|_| ())),
            Arc::new(|_, _| panic!("receive-only has no input")),
        )
        .map_err(|e| e.to_string())?;
        let output = Output::new(client.clone())?;
        self.add_record(
            Rc::new(Bound { owner, receive }),
            client,
            SessionFixture::Output(fixture),
        );
        Ok(output)
    }
}
#[derive(Clone)]
pub(super) struct PermissionSource {
    pub(super) granted: Rc<Cell<bool>>,
    pub(super) reads: Rc<Cell<usize>>,
    pub(super) queries: Rc<Cell<usize>>,
    room_changes: bool,
}
impl ios_audio::Backend for PermissionSource {
    type KeepAlive = ();
    fn snapshot(&self) -> ios_audio::Snapshot {
        self.reads.set(self.reads.get() + 1);
        ios_audio::Snapshot {
            bundle: true,
            purpose: true,
            permission: if self.granted.get() {
                ios_audio::Permission::Granted
            } else {
                ios_audio::Permission::Denied
            },
        }
    }
    fn request(
        &self,
        _: impl Fn(bool) + Send + Sync + 'static,
    ) -> Result<(), ios_audio::NotStarted> {
        panic!("no native permission dialog");
    }
    fn inventory(&self) -> Inventory {
        inventory(self.room_changes)
    }
    fn active_inputs(&self, _: Lifecycle) -> Inventory {
        self.queries.set(self.queries.get() + 1);
        inventory(self.room_changes)
    }
}
fn inventory(room_changes: bool) -> Inventory {
    Inventory {
        devices: [
            (UID, "Synthetic room microphone"),
            (NEXT_UID, "Synthetic spare microphone"),
        ]
        .into_iter()
        .take(if room_changes { 2 } else { 1 })
        .map(|(uid, label)| Device {
            id: uid.into(),
            label: label.into(),
            kind: Kind::Input,
            is_default: false,
            audio_format: None,
            issue: None,
        })
        .collect(),
        issues: vec![],
    }
}
struct Sink {
    signal: Arc<playback::Signal>,
    end: Arc<Gate>,
    writes: Arc<AtomicUsize>,
}
impl playback::Output for Sink {
    fn capacity(&mut self) -> playback::Result<Option<usize>> {
        thread::sleep(Duration::from_millis(1));
        Ok((!self.signal.stopped()).then_some(960))
    }
    fn write(&mut self, samples: &[f32]) -> playback::Result<()> {
        assert_eq!(samples.len(), 960);
        assert!(samples.iter().all(|n| n.is_finite()));
        self.writes.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}
impl Drop for Sink {
    fn drop(&mut self) {
        self.signal.ios_queue_disposed(self.end.wait());
    }
}
pub(super) struct Harness {
    pub(super) app: StudioWindow,
    pub(super) selection: Selection,
    pub(super) driver: Rc<Driver>,
    pub(super) permission: PermissionSource,
    pub(super) ui: Rc<ios_audio::Ui<PermissionSource>>,
    devices: Rc<device_ui::DeviceUi>,
    controls: playback::Controls,
    pub(super) output_end: Arc<Gate>,
    pub(super) outputs: Arc<AtomicUsize>,
    pub(super) writes: Arc<AtomicUsize>,
}
impl Harness {
    pub(super) fn new() -> Self {
        Self::with_lifecycle(Lifecycle::default(), false)
    }
    pub(super) fn with_lifecycle(life: Lifecycle, live_fixture: bool) -> Self {
        Self::build(life, live_fixture, false)
    }
    pub(super) fn room_changes() -> Self {
        Self::build(Lifecycle::default(), false, true)
    }
    fn build(life: Lifecycle, live_fixture: bool, room_changes: bool) -> Self {
        let app = StudioWindow::new().unwrap();
        let selection: Selection = Default::default();
        let driver = Rc::new(Driver {
            selection: selection.clone(),
            life: life.clone(),
            current: Cell::new(None),
            records: RefCell::default(),
            input_end: Arc::default(),
            installs: Cell::new(0),
            live_fixture,
            room_changes,
            capture_starts: Arc::default(),
            source_ends: Arc::default(),
            main: thread::current().id(),
        });
        let permission = PermissionSource {
            granted: Rc::new(Cell::new(true)),
            reads: Rc::new(Cell::new(0)),
            queries: Rc::new(Cell::new(0)),
            room_changes,
        };
        let controls = playback::Controls::default();
        let devices = device_ui::bind_with_playback(&app, selection.clone(), controls.clone());
        let sources = Choices::new(selection.clone(), driver.clone(), life.clone());
        let ui =
            ios_audio::bind_sources_with(&app, devices.clone(), life, permission.clone(), sources);
        playback_ui::bind(&app, controls.clone());
        assert_eq!(permission.reads.get(), 0);
        assert_eq!(driver.installs.get(), 0);
        Self {
            app,
            selection,
            driver,
            permission,
            ui,
            devices,
            controls,
            output_end: Arc::default(),
            outputs: Arc::default(),
            writes: Arc::default(),
        }
    }
    pub(super) fn choose(&self) {
        self.app.invoke_query_active_inputs();
        assert!(self.app.get_microphone_selection_supported());
        self.app.invoke_authorize_microphone(0);
        assert_eq!(self.app.get_source_count(), 1);
        assert!(
            self.app.get_source_error().is_empty(),
            "{}",
            self.app.get_source_error()
        );
    }
    pub(super) fn port(&self) -> localtake_native_core::playback::Port {
        self.playback_factory()()
    }
    pub(super) fn playback_factory(&self) -> localtake_native_core::playback::Factory {
        let (calls, end, writes) = (
            self.outputs.clone(),
            self.output_end.clone(),
            self.writes.clone(),
        );
        source_choices::ios_playback_factory(
            self.selection.clone(),
            self.controls.clone(),
            Arc::new(move |signal| {
                signal.ios_queue_attempt()?;
                calls.fetch_add(1, Ordering::AcqRel);
                Ok(Box::new(Sink {
                    signal,
                    end: end.clone(),
                    writes: writes.clone(),
                }))
            }),
        )
    }
    pub(super) fn render_playback(&self) {
        playback_ui::render(&self.app, &self.controls);
    }
    pub(super) fn freeze(&self) -> (Vec<Spec>, source_choices::Consent) {
        let result = source_choices::freeze(self.selection.clone()).unwrap();
        self.app.set_connected(true);
        self.app.set_source_choice_locked(true);
        result
    }
    pub(super) fn room_ended(&self) {
        self.app.set_connected(false);
        self.app.set_source_choice_locked(false);
    }
    pub(super) async fn ready(&self, audio: &localtake_native_core::playback::Audio) {
        until(|| {
            self.driver.pump();
            audio.state().ready
        })
        .await;
    }
    pub(super) async fn source(&self, spec: &Spec, original: bool) -> Source {
        let spec = spec.clone();
        let caller = thread::spawn(move || {
            let Spec::Audio {
                source,
                live_source,
                ..
            } = spec
            else {
                panic!("audio");
            };
            if original {
                let (_, plan, _, _) = crate::media_take::tests::plans();
                source(plan)
            } else {
                live_source.unwrap()(Instant::now())
            }
        });
        until(|| {
            self.driver.pump();
            caller.is_finished()
        })
        .await;
        let (source, state) = caller.join().unwrap().unwrap();
        until(|| matches!(*state.borrow(), State::Prepared(_) | State::Ended(_))).await;
        assert!(
            matches!(*state.borrow(), State::Prepared(_)),
            "provider not prepared: {:?}",
            *state.borrow()
        );
        source
    }
    pub(super) fn retire(&self) -> Result<(), String> {
        self.driver.retire()
    }
    pub(super) fn denied(&self, spec: Spec) {
        let installs = self.driver.installs.get();
        let outputs = self.outputs.load(Ordering::Acquire);
        thread::spawn(move || {
            let Spec::Audio {
                source,
                live_source,
                ..
            } = spec
            else {
                panic!("audio");
            };
            assert!(live_source.unwrap()(Instant::now()).is_err());
            let (_, plan, _, _) = crate::media_take::tests::plans();
            assert!(source(plan).is_err());
        })
        .join()
        .unwrap();
        assert_eq!(self.driver.installs.get(), installs);
        assert_eq!(self.outputs.load(Ordering::Acquire), outputs);
    }
    pub(super) fn finish(&self) {
        self.ui.shutdown();
        self.devices.shutdown();
        self.devices.join();
        self.driver.retire().unwrap();
    }
    pub(super) fn finish_retained(&self) {
        self.ui.shutdown();
        self.devices.shutdown();
        self.devices.join();
        assert!(self.driver.retire().is_err());
    }
}
