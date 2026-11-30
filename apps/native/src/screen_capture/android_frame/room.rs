//! One explicitly consented projection is owned through one recorder take.
//! Rust commands cross to a producer; SDK objects remain on the existing Owner.
use super::super::{live_camera, video_encoder::Settings, video_worker};
use super::{
    owner,
    stream::{self, Profile, original::Consent},
};
use localtake_native_core::{PreparedTake, Quality, StartedTake, StoppedTake};
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::watch;
#[path = "room/idle.rs"]
mod idle;
#[path = "room/join.rs"]
mod join;
#[path = "room/live.rs"]
mod live;
#[path = "room/worker.rs"]
mod worker;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Input,
    Interrupted,
    Thread,
    Owner(owner::Error),
    Frame(stream::Error),
    Writer(video_worker::Error),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input => f.write_str(
                "Android-Screen-Auftrag passt nicht zum freigegebenen Raum, Take oder Profil.",
            ),
            Self::Interrupted => f.write_str(
                "Android-Screen ohne bestätigten Abschluss beendet. Teilbestand erhalten.",
            ),
            Self::Thread => {
                f.write_str("Android-Screen-Produzent konnte nicht bestätigt beendet werden.")
            }
            Self::Owner(e) => write!(f, "Android-Screen-Besitzer beendet ({e:?})."),
            Self::Frame(e) => e.fmt(f),
            Self::Writer(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Preparing,
    Prepared,
    Running,
    Ended(Result<()>),
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Completion {
    pub(crate) end: Result<()>,
    pub(crate) owner: Option<owner::Completion>,
    pub(crate) actual_producer_thread_joined: bool,
}
struct Binding {
    plan: PreparedTake,
    profile: Profile,
    input: video_worker::Input,
    live: Option<live_camera::Input>,
}
#[derive(Default)]
struct Commands {
    opened: bool,
    closing: bool,
    binding: Option<Binding>,
    start: Option<StartedTake>,
    stop: Option<StoppedTake>,
    writer: Option<video_worker::Input>,
}
struct Shared {
    origin: Instant,
    size: (u32, u32),
    revision: u64,
    original: bool,
    stop: owner::Stop,
    commands: Mutex<Commands>,
    wake: Condvar,
    updates: watch::Sender<State>,
    live_allowed: AtomicBool,
    live: Mutex<Option<live_camera::Input>>,
    idle_screen: Mutex<Option<localtake_native_core::live::Screen>>,
    idle_live: Mutex<Option<live_camera::Input>>,
    failed_live: Mutex<Option<u64>>,
    #[cfg(test)]
    live_codec: Mutex<Option<live_camera::codec::Test>>,
}
impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Commands> {
        self.commands.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn cancel(&self) {
        self.lock().closing = true;
        self.live_allowed.store(false, Ordering::Release);
        self.close_live();
        self.stop.request();
        self.wake.notify_all();
    }
    fn close_live(&self) {
        self.close_idle_live();
        if let Some(input) = self.live.lock().unwrap_or_else(|e| e.into_inner()).take() {
            input.close();
        }
    }
    fn close_idle_live(&self) {
        if let Some(input) = self
            .idle_live
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            input.close();
        }
    }
    fn fail_writer(&self) {
        if let Some(input) = &self.lock().writer {
            input.fail(video_worker::Error::Interrupted);
        }
    }
}
/// Clone only the room command/retirement lease, never an SDK owner or grant.
/// One projection/consent is consumed once; the next take needs a fresh channel.
#[derive(Clone)]
pub(crate) struct Channel(Arc<join::Owned>);
impl Channel {
    pub(crate) fn spawn(owner: owner::Owner, origin: Instant, consent: Consent) -> Result<Self> {
        Self::spawn_owned(owner, origin, consent.revision(), Some(consent))
    }
    pub(crate) fn spawn_live(owner: owner::Owner, origin: Instant, revision: u64) -> Result<Self> {
        Self::spawn_owned(owner, origin, revision, None)
    }
    fn spawn_owned(
        owner: owner::Owner,
        origin: Instant,
        revision: u64,
        consent: Option<Consent>,
    ) -> Result<Self> {
        if origin > Instant::now() || !(1..=9_007_199_254_740_991).contains(&revision) {
            return Err(Error::Input);
        }
        let size = owner
            .wait_prepared(Instant::now())
            .map_err(Error::Owner)?
            .ok_or(Error::Owner(owner::Error::Preparing))?;
        Profile::new(size.0, size.1, Quality::P2160).map_err(Error::Frame)?;
        let (updates, _) = watch::channel(State::Preparing);
        let shared = Arc::new(Shared {
            origin,
            size,
            revision,
            original: consent.is_some(),
            stop: owner.stop_control(),
            commands: Mutex::new(Commands::default()),
            wake: Condvar::new(),
            updates,
            live_allowed: AtomicBool::new(false),
            live: Mutex::new(None),
            idle_screen: Mutex::new(None),
            idle_live: Mutex::new(None),
            failed_live: Mutex::new(None),
            #[cfg(test)]
            live_codec: Mutex::new(None),
        });
        join::Owned::spawn(owner, consent, shared).map(|owned| Self(Arc::new(owned)))
    }
    fn shared(&self) -> &Shared {
        &self.0.shared
    }
    pub(crate) fn revision(&self) -> u64 {
        self.shared().revision
    }
    pub(crate) fn origin(&self) -> Instant {
        self.shared().origin
    }
    /// Independent user permission for this exact one-take grant. The room's
    /// Video revision provides the second fence at conversion and publication.
    pub(crate) fn set_live_allowed(&self, enabled: bool) {
        let c = self.shared().lock();
        self.shared()
            .live_allowed
            .store(enabled && !c.closing, Ordering::Release);
        if !enabled && let Some(screen) = &*self.shared().idle_screen.lock().unwrap() {
            screen.set_enabled(false);
        }
        self.shared().wake.notify_all();
    }
    /// The normal room binds its separately typed live capability once, before
    /// Prepare. This grants no capture permission and consumes no Original.
    pub(crate) fn bind_live(
        &self,
        screen: localtake_native_core::live::Screen,
        origin: Instant,
    ) -> Result<()> {
        let c = self.shared().lock();
        let mut current = self.shared().idle_screen.lock().unwrap();
        if origin != self.origin() || c.opened || c.closing || current.is_some() {
            return Err(Error::Input);
        }
        *current = Some(screen);
        self.shared().wake.notify_all();
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn test_live_codec(&self, codec: live_camera::codec::Test) {
        *self.shared().live_codec.lock().unwrap() = Some(codec);
    }
    #[cfg(test)]
    pub(crate) fn live_codec(&self) -> Option<live_camera::codec::Test> {
        self.shared().live_codec.lock().unwrap().clone()
    }
    pub(crate) fn settings(&self, quality: Quality) -> Result<Settings> {
        let (w, h) = self.shared().size;
        Ok(Profile::new(w, h, quality)
            .map_err(Error::Frame)?
            .settings())
    }
    pub(crate) fn ready(&self) -> bool {
        self.shared().original && self.available()
    }
    pub(crate) fn original_allowed(&self) -> bool {
        self.shared().original
    }
    pub(crate) fn available(&self) -> bool {
        let c = self.shared().lock();
        !c.opened && !c.closing && !matches!(*self.shared().updates.borrow(), State::Ended(_))
    }
    pub(crate) fn validate(&self, plan: &PreparedTake, settings: Settings) -> Result<()> {
        let (w, h) = self.shared().size;
        let profile = [Quality::P720, Quality::P1080, Quality::P2160]
            .into_iter()
            .any(|q| Profile::new(w, h, q).is_ok_and(|p| p.settings() == settings));
        if plan.origin() != self.shared().origin || !self.ready() || !profile {
            return Err(Error::Input);
        }
        Ok(())
    }
    pub(crate) fn open(
        &self,
        plan: PreparedTake,
        quality: Quality,
        input: video_worker::Input,
    ) -> Result<(Source, watch::Receiver<State>)> {
        self.open_tapped(plan, quality, input, None)
    }
    pub(crate) fn open_tapped(
        &self,
        plan: PreparedTake,
        quality: Quality,
        input: video_worker::Input,
        live: Option<live_camera::Input>,
    ) -> Result<(Source, watch::Receiver<State>)> {
        if live
            .as_ref()
            .is_some_and(|tap| !tap.screen_scope(plan.origin()))
        {
            return Err(Error::Input);
        }
        let (w, h) = self.shared().size;
        let profile = Profile::new(w, h, quality).map_err(Error::Frame)?;
        self.validate(&plan, profile.settings())?;
        input
            .validate_android_screen_binding(&plan, profile.settings(), self.revision())
            .map_err(Error::Writer)?;
        let mut c = self.shared().lock();
        if c.opened || c.closing || matches!(*self.shared().updates.borrow(), State::Ended(_)) {
            return Err(Error::Input);
        }
        c.opened = true;
        c.writer = Some(input.clone());
        *self.shared().live.lock().unwrap() = live.clone();
        c.binding = Some(Binding {
            plan: plan.clone(),
            profile,
            input,
            live,
        });
        self.shared().wake.notify_all();
        Ok((
            Source {
                channel: self.clone(),
                plan,
            },
            self.shared().updates.subscribe(),
        ))
    }
    pub(crate) fn request_close(&self) {
        self.shared().cancel();
    }
    pub(crate) async fn close_room(&self) -> Result<()> {
        self.request_close();
        self.0.clone().join_async().await?.end
    }
    pub(crate) fn completion(&self) -> Option<Completion> {
        self.0.completion()
    }
    /// Main polls actual thread completion; never waits for SDK cleanup here.
    pub(crate) fn poll_join(&self) -> Option<Completion> {
        self.0.poll_join()
    }
    #[cfg(test)]
    pub(crate) fn join_jobs(&self) -> usize {
        self.0.join_jobs.load(std::sync::atomic::Ordering::SeqCst)
    }
}
pub(crate) struct Source {
    channel: Channel,
    plan: PreparedTake,
}
fn same_start(a: &StartedTake, b: &StartedTake) -> bool {
    a.prepared().token() == b.prepared().token()
        && a.prepared().origin() == b.prepared().origin()
        && a.local_start_ms() == b.local_start_ms()
        && a.server_start_ms() == b.server_start_ms()
}
impl Source {
    pub(crate) fn start(&self, start: StartedTake) -> Result<()> {
        let shared = self.channel.shared();
        let mut c = shared.lock();
        if start.prepared().token() != self.plan.token()
            || start.prepared().origin() != self.plan.origin()
        {
            return Err(Error::Input);
        }
        if let Some(old) = &c.start {
            return if same_start(old, &start) {
                Ok(())
            } else {
                Err(Error::Input)
            };
        }
        if c.closing || *shared.updates.borrow() != State::Prepared {
            return Err(Error::Input);
        }
        c.start = Some(start);
        shared.wake.notify_all();
        Ok(())
    }
    pub(crate) fn finish(&self, stop: StoppedTake) -> Result<()> {
        let shared = self.channel.shared();
        let mut c = shared.lock();
        if c.start
            .as_ref()
            .is_none_or(|s| !same_start(s, stop.started()))
        {
            return Err(Error::Input);
        }
        if let Some(old) = &c.stop {
            return if old.local_stop_ms() == stop.local_stop_ms() {
                Ok(())
            } else {
                Err(Error::Input)
            };
        }
        if c.closing || matches!(*shared.updates.borrow(), State::Ended(_)) {
            return Err(Error::Input);
        }
        c.stop = Some(stop);
        shared.wake.notify_all();
        Ok(())
    }
    pub(crate) fn request_close(&self) {
        self.channel.request_close();
    }
    pub(crate) async fn close(&self) -> Result<()> {
        let abort = {
            let c = self.channel.shared().lock();
            c.stop.is_none()
        };
        if abort {
            self.request_close();
        }
        self.channel.0.clone().join_async().await?.end
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        self.request_close();
        self.channel.0.join();
    }
}
