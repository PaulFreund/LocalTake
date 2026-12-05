//! Main-thread keeper for sequential sources using one explicit iOS input.
//! A source's Ended message is not a join. Keep the previous session until the
//! existing Source has actually joined, then prepare a fresh owner and access.
//! This private component does not enable the synchronous UI/actor factories.
use super::session::{self, Access, Close, Owner};
use crate::audio_source::{self, Control, Source, State};
use localtake_native_core::{Lifecycle, PreparedTake};
use std::{marker::PhantomData, rc::Rc, time::Instant};
use tokio::sync::watch;

type Spawned = (Source, watch::Receiver<State>);
type Prepare<B> = Box<dyn FnMut(String, Lifecycle) -> session::Result<Owner<B>>>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Session(session::Error),
    Source(audio_source::Error),
}
pub(crate) type Result<T> = std::result::Result<T, Error>;

// No Debug/Serialize: this fixed UID is volatile, explicit input consent.
// Neither this keeper nor its native owner may move to the source worker.
pub(crate) struct Sources<B: session::Backend> {
    uid: String,
    playback_only: bool,
    lifecycle: Lifecycle,
    generation: u64,
    prepare: Prepare<B>,
    owner: Option<Owner<B>>,
    closing: bool,
    failure: Option<session::Error>,
    _main_only: PhantomData<Rc<()>>,
}
impl<B: session::Backend> Sources<B> {
    pub(super) fn input_id(&self) -> &str {
        &self.uid
    }
    /// Pure Rust construction. No permission request, native query or activation.
    /// The caller must obtain this UID from an explicit, current input choice.
    pub(crate) fn new(
        uid: String,
        lifecycle: Lifecycle,
        prepare: impl FnMut(String, Lifecycle) -> session::Result<Owner<B>> + 'static,
    ) -> session::Result<Self> {
        if uid.is_empty() || uid.contains('\0') || uid.encode_utf16().count() > 4096 {
            return Err(session::Error::Input);
        }
        Self::build(uid, lifecycle, false, prepare)
    }
    /// Pure Rust receive-only keeper. It has no input identifier/capability;
    /// even an erroneous caller of acquire/spawn cannot open a microphone.
    pub(crate) fn playback(
        lifecycle: Lifecycle,
        mut prepare: impl FnMut(Lifecycle) -> session::Result<Owner<B>> + 'static,
    ) -> session::Result<Self> {
        Self::build(String::new(), lifecycle, true, move |uid, life| {
            debug_assert!(uid.is_empty());
            prepare(life)
        })
    }
    fn build(
        uid: String,
        lifecycle: Lifecycle,
        playback_only: bool,
        prepare: impl FnMut(String, Lifecycle) -> session::Result<Owner<B>> + 'static,
    ) -> session::Result<Self> {
        let result = Self {
            uid,
            playback_only,
            generation: lifecycle.interruption_count(),
            lifecycle,
            prepare: Box::new(prepare),
            owner: None,
            closing: false,
            failure: None,
            _main_only: PhantomData,
        };
        if !result.current_lifecycle() {
            return Err(session::Error::Interrupted);
        }
        Ok(result)
    }
    fn current_lifecycle(&self) -> bool {
        self.generation != u64::MAX
            && !self.lifecycle.is_suspended()
            && self.lifecycle.interruption_count() == self.generation
    }
    pub(super) fn input_inventory(&self) -> session::Result<Option<crate::devices::Inventory>> {
        if self.closing || !self.current_lifecycle() {
            return Err(session::Error::Interrupted);
        }
        self.owner.as_ref().map(Owner::input_inventory).transpose()
    }
    /// Reap only a joined or unused source. Merely checking a busy keeper must
    /// not retire the current source. No Source join or wait occurs on main.
    pub(crate) fn reap(&mut self) -> session::Result<Close> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        let Some(owner) = self.owner.as_mut() else {
            return Ok(Close::Closed);
        };
        if !self.closing {
            if owner.output_pending() && (owner.input_joined() || owner.input_unused()) {
                // The old input has joined; keep the shared output session.
                return Ok(Close::Closed);
            }
            if owner.source_pending() || owner.output_pending() {
                return Ok(Close::Pending);
            }
        }
        match owner.close() {
            Ok(Close::Closed) => {
                self.owner.take();
                Ok(Close::Closed)
            }
            Ok(Close::Pending) => Ok(Close::Pending),
            Err(error) => {
                self.failure = Some(error);
                Err(error)
            }
        }
    }
    /// Retire access immediately, while retaining native ownership until the
    /// caller has separately completed Source::close (or its actual Drop join).
    pub(crate) fn close(&mut self) -> session::Result<Close> {
        self.closing = true;
        self.reap()
    }
    fn rejected(&mut self, error: Error) -> Error {
        // With no admitted Source this can release immediately. Cleanup failure
        // takes precedence and is cached; never retry an uncertain native close.
        self.reap().err().map_or(error, Error::Session)
    }
    fn begin(&mut self, origin: Instant) -> Result<Access> {
        if self.playback_only {
            return Err(Error::Session(session::Error::Input));
        }
        if let Some(error) = self.failure {
            return Err(Error::Session(error));
        }
        if self.closing || !self.current_lifecycle() {
            return Err(self
                .close()
                .err()
                .map_or(Error::Session(session::Error::Interrupted), Error::Session));
        }
        if origin > Instant::now() {
            return Err(Error::Source(audio_source::Error::Timestamp));
        }
        match self.reap().map_err(Error::Session)? {
            Close::Pending => return Err(Error::Session(session::Error::Busy)),
            Close::Closed => {}
        }
        if let Some(owner) = self.owner.as_mut() {
            if owner.input_joined() {
                owner.rearm_input().map_err(Error::Session)?;
            }
            return owner.access().map_err(Error::Session);
        }
        let owner = match (self.prepare)(self.uid.clone(), self.lifecycle.clone()) {
            Ok(owner) => owner,
            Err(error) => {
                if matches!(error, session::Error::Release(_)) {
                    self.failure = Some(error);
                }
                return Err(Error::Session(error));
            }
        };
        self.owner = Some(owner);
        let access = self.owner.as_ref().unwrap().access();
        // Preparation can call native code and process notifications. A short
        // suspend/resume must also invalidate the original choice generation.
        if !self.current_lifecycle() {
            self.closing = true;
            return Err(self.rejected(Error::Session(session::Error::Interrupted)));
        }
        access.map_err(|error| self.rejected(Error::Session(error)))
    }
    /// Main-thread preparation for the bounded worker bridge. The reply holds
    /// only Rust access; Source construction and joining stay on its caller.
    pub(crate) fn acquire(&mut self, origin: Instant) -> Result<Access> {
        self.begin(origin)
    }
    pub(crate) fn output_access(&mut self) -> session::Result<session::OutputAccess> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        if self.closing || !self.current_lifecycle() {
            return Err(session::Error::Interrupted);
        }
        if self.playback_only {
            // An ended output-only session cannot be silently rearmed. Reap
            // only its actual join; a fresh explicit request then prepares a
            // fresh owner and route. Pending/uncertain teardown stays owned.
            self.reap()?;
        }
        // Explicit output may arrive before the first input Source. Preparation
        // remains main-only and does not create/start either native queue.
        if self.owner.is_none() {
            let owner =
                (self.prepare)(self.uid.clone(), self.lifecycle.clone()).inspect_err(|error| {
                    if matches!(error, session::Error::Release(_)) {
                        self.failure = Some(*error);
                    }
                })?;
            self.owner = Some(owner);
            if !self.current_lifecycle() {
                return self.close().and(Err(session::Error::Interrupted));
            }
        }
        self.owner
            .as_mut()
            .ok_or(session::Error::Busy)?
            .output_access()
    }
    pub(crate) fn spawn_live(
        &mut self,
        origin: Instant,
        run: impl FnOnce(Control, Access) -> audio_source::Result<()> + Send + 'static,
    ) -> Result<Spawned> {
        let access = self.begin(origin)?;
        access
            .spawn_live(origin, run)
            .map_err(|error| self.rejected(Error::Source(error)))
    }
    pub(crate) fn spawn_recording(
        &mut self,
        plan: PreparedTake,
        run: impl FnOnce(Control, Access) -> audio_source::Result<()> + Send + 'static,
    ) -> Result<Spawned> {
        let access = self.begin(plan.origin())?;
        access
            .spawn_recording(plan, run)
            .map_err(|error| self.rejected(Error::Source(error)))
    }
}
impl<B: session::Backend> Drop for Sources<B> {
    fn drop(&mut self) {
        // Losing a Pending keeper leaves the existing process slot quarantined.
        // The owner cannot infer a join or deactivate still-owned native IO.
        let _ = self.close();
    }
}

#[cfg(target_os = "ios")]
pub(crate) fn native(
    uid: String,
    lifecycle: Lifecycle,
) -> session::Result<Sources<session::Native>> {
    Sources::new(uid, lifecycle, session::prepare)
}
#[cfg(target_os = "ios")]
pub(crate) fn native_duplex(
    uid: String,
    lifecycle: Lifecycle,
) -> session::Result<Sources<session::Native>> {
    Sources::new(uid, lifecycle, session::prepare_duplex)
}
#[cfg(target_os = "ios")]
pub(crate) fn native_playback(lifecycle: Lifecycle) -> session::Result<Sources<session::Native>> {
    Sources::playback(lifecycle, session::prepare_playback)
}
#[cfg(target_os = "ios")]
impl Sources<session::Native> {
    pub(crate) fn live(&mut self, origin: Instant) -> Result<Spawned> {
        self.spawn_live(origin, crate::audio_source::run_ios)
    }
    pub(crate) fn recording(&mut self, plan: PreparedTake) -> Result<Spawned> {
        self.spawn_recording(plan, crate::audio_source::run_ios)
    }
}
