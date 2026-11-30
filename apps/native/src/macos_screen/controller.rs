//! Private, manually serviced main owner. Only an explicit request can present
//! the existing system picker and then start the selected live Session.
use super::{
    Error, Kind, Result, Retirement, room,
    session::{Handle, Session, Status},
    source::Driver,
    source::Source,
    stream::original::OriginalConsent,
    stream::{Plan, Progress},
};
use crate::video_encoder::Settings;
use localtake_native_core::live::Screen;
use std::{cell::Cell, marker::PhantomData, rc::Rc, time::Instant};
use uuid::Uuid;
mod activity;
use activity::Activity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Id(Uuid);
/// Main-only, irrevocable signal; it can close admission even during a
/// reentrant progress call without borrowing the Controller again.
#[derive(Clone)]
pub(crate) struct Shutdown(Rc<Cell<bool>>);
impl Shutdown {
    pub(crate) fn close(&self) {
        self.0.set(true);
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Request {
    pub(crate) kind: Kind,
    pub(crate) plan: Plan,
    pub(crate) settings: Settings,
    pub(crate) origin: Instant,
}
impl Request {
    pub(crate) fn local_preview(kind: Kind, origin: Instant) -> Self {
        Self {
            kind,
            origin,
            plan: Plan {
                width: 320,
                height: 180,
                fps: 5,
                cursor: true,
            },
            // No encoder is created. The existing qualified converter accepts
            // the same bounded settings, including its normal bitrate checks.
            settings: Settings {
                width: 320,
                height: 180,
                rate_num: 5,
                rate_den: 1,
                bitrate: 750_000,
            },
        }
    }
    pub(super) fn validate(self) -> Result<()> {
        if self.origin > Instant::now() {
            return Err(Error::Time);
        }
        self.plan.validate()?;
        self.settings.frame_bytes().map_err(|_| Error::Format)?;
        if self.plan.width != self.settings.width as usize
            || self.plan.height != self.settings.height as usize
            || self.plan.fps != self.settings.rate_num
            || self.settings.rate_den != 1
        {
            return Err(Error::Format);
        }
        Ok(())
    }
}
/// One narrow seam for the existing picker and Session, not a media framework.
/// Pending/Selection/Capture remain on this main owner and need not be Send.
pub(crate) trait Platform {
    type Pending;
    type Selection;
    type Capture: Driver;
    fn retirement(&self) -> Retirement;
    fn present(&mut self, kind: Kind) -> Result<Self::Pending>;
    fn take(&mut self, pending: &mut Self::Pending) -> Result<Option<Self::Selection>>;
    fn close(&mut self, pending: &mut Self::Pending);
    fn kind(&self, selection: &Self::Selection) -> Kind;
    fn prepare(
        &mut self,
        selection: Self::Selection,
        screen: Screen,
        request: Request,
    ) -> Result<Session<Self::Capture>>;
    fn prepare_original(
        &mut self,
        _selection: Self::Selection,
        _request: Request,
        _binding: &room::Binding,
        _consent: OriginalConsent,
    ) -> Result<Source<Self::Capture>> {
        Err(Error::Unavailable)
    }
    fn prepare_preview(
        &mut self,
        _selection: Self::Selection,
        _request: Request,
    ) -> Result<Source<Self::Capture>> {
        Err(Error::Unavailable)
    }
}
#[derive(Clone, Copy)]
struct Intent {
    id: Id,
    revision: u64,
    request: Request,
    preview: bool,
}
struct Picking<P> {
    intent: Intent,
    picker: P,
}
struct Active<D: Driver> {
    intent: Intent,
    session: Activity<D>,
}
struct Original<S, D: Driver> {
    intent: Intent,
    predecessor: Option<Id>,
    channel: room::Channel,
    consent: Option<OriginalConsent>,
    selection: Option<S>,
    owner: Option<room::Main<D>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Queued,
    Picking,
    Session(Progress),
    Ended(Result<()>),
}
#[derive(Clone, Debug)]
pub(crate) struct Report {
    pub(crate) id: Id,
    pub(crate) stage: Stage,
    pub(crate) session: Option<Status>,
}
#[derive(Clone, Debug)]
pub(crate) struct View {
    pub(crate) queued: Option<Id>,
    pub(crate) owner: Option<Report>,
    /// Only the latest completion is retained; this is not a durable history.
    pub(crate) last: Option<Report>,
}
pub(crate) struct Controller<P: Platform> {
    platform: P,
    screen: Screen,
    wanted: Option<Intent>,
    picking: Option<Picking<P::Pending>>,
    active: Option<Active<P::Capture>>,
    original: Option<Original<P::Selection, P::Capture>>,
    last: Option<Report>,
    last_original: Option<(Id, Instant)>,
    shutdown: Shutdown,
    _main: PhantomData<Rc<()>>,
}
impl<P: Platform> Controller<P> {
    pub(crate) fn new(platform: P, screen: Screen) -> Self {
        Self {
            platform,
            screen,
            wanted: None,
            picking: None,
            active: None,
            original: None,
            last: None,
            last_original: None,
            shutdown: Shutdown(Rc::new(Cell::new(false))),
            _main: PhantomData,
        }
    }
    fn owns(&self, id: Id) -> bool {
        self.picking.as_ref().is_some_and(|p| p.intent.id == id)
            || self.active.as_ref().is_some_and(|a| a.intent.id == id)
            || self.original.as_ref().is_some_and(|o| {
                o.intent.id == id
                    && (o.predecessor.is_some() || o.selection.is_some() || o.owner.is_some())
            })
    }
    fn finish(&mut self, intent: Intent, result: Result<()>, session: Option<Status>) {
        if let Some(original) = &mut self.original {
            if original.predecessor == Some(intent.id) {
                original.predecessor = None;
                original.channel.predecessor_ended(result);
            }
        }
        if self
            .original
            .as_ref()
            .is_some_and(|o| o.intent.id == intent.id)
        {
            let mut original = self.original.take().unwrap();
            self.last_original = Some((intent.id, intent.request.origin));
            if original.owner.is_none() {
                drop(original.selection.take());
                original
                    .channel
                    .reject(result.err().unwrap_or(Error::State));
            }
            let channel = original.channel.clone();
            drop(original); // SDK/source/live joins and Main selection release
            channel.retired();
        }
        self.last = Some(Report {
            id: intent.id,
            stage: Stage::Ended(result),
            session,
        });
        if self.wanted.is_some_and(|w| w.id == intent.id) {
            self.wanted = None;
        }
    }
    /// Queues explicit intent; no SDK call is made here. At most one latest
    /// replacement waits; the old actual owner is never replaced by dropping it.
    pub(crate) fn request(&mut self, request: Request) -> Result<Id> {
        self.request_mode(request, false)
    }
    pub(crate) fn request_preview(&mut self, request: Request) -> Result<Id> {
        let expected = Request::local_preview(request.kind, request.origin);
        if request.settings != expected.settings || request.plan != expected.plan {
            return Err(Error::Format);
        }
        self.request_mode(request, true)
    }
    fn request_mode(&mut self, request: Request, preview: bool) -> Result<Id> {
        if self.original.is_some() {
            return Err(Error::Busy);
        }
        if self.shutdown.0.get() {
            return Err(Error::State);
        }
        request.validate()?;
        let revision = if preview {
            0
        } else {
            self.screen.capture_revision().ok_or(Error::State)?
        };
        let id = Id(Uuid::new_v4());
        if let Some(old) = self.wanted.take() {
            if !self.owns(old.id) {
                self.finish(old, Err(Error::Changed), None);
            }
        }
        self.wanted = Some(Intent {
            id,
            revision,
            request,
            preview,
        });
        if let Some(active) = &self.active {
            active.session.stop();
        }
        Ok(id)
    }
    /// Private one-take original route. Picker/selection remain on this same
    /// owner; no live permission is inferred from the original permission.
    pub(crate) fn request_original(
        &mut self,
        request: Request,
        consent: OriginalConsent,
    ) -> Result<(Id, room::Channel)> {
        if self.shutdown.0.get() {
            return Err(Error::State);
        }
        if self.wanted.is_some()
            || self.picking.is_some()
            || self.active.is_some()
            || self.original.is_some()
        {
            return Err(Error::Busy);
        }
        request.validate()?;
        let intent = Intent {
            id: Id(Uuid::new_v4()),
            revision: consent.revision(),
            request,
            preview: false,
        };
        let channel = room::Channel::new(request.settings, request.origin, &consent);
        self.original = Some(Original {
            intent,
            predecessor: None,
            channel: channel.clone(),
            consent: Some(consent),
            selection: None,
            owner: None,
        });
        self.wanted = Some(intent);
        Ok((intent.id, channel))
    }
    /// Explicit original permission may retire this exact live-only owner.
    /// The existing wanted slot waits behind its actual SDK/source/codec joins.
    pub(crate) fn handoff_original(
        &mut self,
        from: Id,
        request: Request,
        consent: OriginalConsent,
    ) -> Result<(Id, room::Channel)> {
        if self.shutdown.0.get() {
            return Err(Error::State);
        }
        if self.original.is_some() {
            return Err(Error::Busy);
        }
        request.validate()?;
        let active = self
            .active
            .as_ref()
            .filter(|a| a.intent.id == from)
            .ok_or(Error::State)?;
        if !self.current(active.intent) {
            return Err(Error::State);
        }
        if active.intent.request.origin != request.origin {
            return Err(Error::Time);
        }
        let intent = Intent {
            id: Id(Uuid::new_v4()),
            revision: consent.revision(),
            request,
            preview: false,
        };
        let channel = room::Channel::new(request.settings, request.origin, &consent);
        self.original = Some(Original {
            intent,
            predecessor: Some(from),
            channel: channel.clone(),
            consent: Some(consent),
            selection: None,
            owner: None,
        });
        self.wanted = Some(intent);
        self.active.as_ref().unwrap().session.stop();
        Ok((intent.id, channel))
    }
    /// Never interrupts a running original. A fresh live request may wait
    /// behind an already-ended original source's remaining native joins.
    pub(crate) fn resume_live(&mut self, from: Id, request: Request) -> Result<Id> {
        if self.shutdown.0.get() {
            return Err(Error::State);
        }
        request.validate()?;
        let origin = if let Some(original) = &self.original {
            if original.intent.id != from
                || original.owner.is_none()
                || !original.channel.source_ended()
            {
                return Err(Error::State);
            }
            if self.wanted.is_some_and(|w| w.id != from) {
                return Err(Error::Busy);
            }
            original.intent.request.origin
        } else {
            if self.active.is_some() || self.picking.is_some() || self.wanted.is_some() {
                return Err(Error::Busy);
            }
            self.last_original
                .filter(|(id, _)| *id == from && self.last.as_ref().is_some_and(|r| r.id == from))
                .map(|(_, origin)| origin)
                .ok_or(Error::State)?
        };
        if request.origin != origin {
            return Err(Error::Time);
        }
        let revision = self.screen.capture_revision().ok_or(Error::State)?;
        let id = Id(Uuid::new_v4());
        self.wanted = Some(Intent {
            id,
            revision,
            request,
            preview: false,
        });
        Ok(id)
    }
    /// Stale IDs, including IDs from another Controller, affect nothing.
    pub(crate) fn cancel(&mut self, id: Id) -> bool {
        if !self.wanted.is_some_and(|w| w.id == id) {
            return false;
        }
        let old = self.wanted.take().unwrap();
        if !self.owns(id) {
            self.finish(old, Err(Error::Cancelled), None);
        }
        if let Some(active) = &self.active {
            active.session.stop();
        }
        if let Some(original) = &self.original {
            original.channel.cancel();
        }
        true
    }
    fn current(&self, intent: Intent) -> bool {
        !self.shutdown.0.get()
            && self.wanted.is_some_and(|w| w.id == intent.id)
            && self
                .original
                .as_ref()
                .filter(|o| o.intent.id == intent.id)
                .map_or_else(
                    || intent.preview || self.screen.capture_revision() == Some(intent.revision),
                    |o| !o.channel.cancelled(),
                )
    }
    fn obsolete(&self, intent: Intent) -> Error {
        if self.shutdown.0.get()
            || self
                .original
                .as_ref()
                .filter(|o| o.intent.id == intent.id)
                .map_or_else(
                    || !intent.preview && self.screen.capture_revision() != Some(intent.revision),
                    |o| o.channel.cancelled(),
                )
        {
            Error::State
        } else if self.wanted.is_some() {
            Error::Changed
        } else {
            Error::Cancelled
        }
    }
    fn close_picker(&mut self, mut picking: Picking<P::Pending>, error: Error) {
        self.platform.close(&mut picking.picker);
        drop(picking.picker); // exact pending lease is retired on main
        self.finish(picking.intent, Err(error), None);
    }
    pub(crate) fn handle(&self, id: Id) -> Option<Handle> {
        self.active
            .as_ref()
            .filter(|a| a.intent.id == id)
            .and_then(|a| a.session.handle())
    }
    pub(crate) fn preview(&self, id: Id) -> Option<super::source::preview::Preview> {
        if self.shutdown.0.get() {
            return None;
        }
        self.active
            .as_ref()
            .filter(|a| a.intent.id == id)
            .map(|a| a.session.preview())
            .or_else(|| {
                self.original
                    .as_ref()
                    .filter(|o| o.intent.id == id)
                    .and_then(|o| o.channel.preview())
            })
            .filter(|p| !p.closed())
    }
    pub(crate) fn shutdown_signal(&self) -> Shutdown {
        self.shutdown.clone()
    }
    pub(crate) fn retirement(&self) -> Retirement {
        self.platform.retirement()
    }
    pub(crate) fn view(&self) -> View {
        let owner = if let Some(original) = self
            .original
            .as_ref()
            .filter(|o| o.owner.is_some() || o.selection.is_some())
        {
            Some(Report {
                id: original.intent.id,
                stage: Stage::Session(
                    original
                        .owner
                        .as_ref()
                        .map_or(Progress::Starting, room::Main::status),
                ),
                session: None,
            })
        } else if let Some(active) = &self.active {
            let (progress, status) = active.session.status();
            Some(Report {
                id: active.intent.id,
                stage: Stage::Session(progress),
                session: status,
            })
        } else if let Some(picking) = &self.picking {
            Some(Report {
                id: picking.intent.id,
                stage: Stage::Picking,
                session: None,
            })
        } else {
            self.wanted.map(|w| Report {
                id: w.id,
                stage: Stage::Queued,
                session: None,
            })
        };
        View {
            queued: self
                .wanted
                .filter(|w| {
                    !self.owns(w.id)
                        || self
                            .original
                            .as_ref()
                            .is_some_and(|o| o.intent.id == w.id && o.predecessor.is_some())
                })
                .map(|w| w.id),
            owner,
            last: self.last.clone(),
        }
    }
    /// Call on the owning main thread while picking, starting and retiring. No
    /// timer, event-loop callback or normal UI action is installed by this type.
    pub(crate) fn progress(&mut self) -> View {
        if self.shutdown.0.get() {
            if let Some(wanted) = self.wanted.take() {
                if !self.owns(wanted.id) {
                    self.finish(wanted, Err(Error::State), None);
                }
            }
        }
        if let Some(wanted) = self.wanted {
            if !self.current(wanted) {
                self.wanted = None;
                if !self.owns(wanted.id) {
                    self.finish(wanted, Err(Error::State), None);
                }
            }
        }
        if self
            .picking
            .as_ref()
            .is_some_and(|p| !self.current(p.intent))
        {
            let picking = self.picking.take().unwrap();
            let error = self.obsolete(picking.intent);
            self.close_picker(picking, error);
        }
        let obsolete = self
            .active
            .as_ref()
            .is_some_and(|a| !self.current(a.intent));
        if let Some(active) = &mut self.active {
            if obsolete {
                active.session.stop();
            }
            let (progress, status) = active.session.progress();
            if let Progress::Ended(result) = progress {
                let active = self.active.take().unwrap();
                let intent = active.intent;
                drop(active); // actual selection release + both joins were required
                self.finish(intent, result, status);
            }
        }
        if self.active.is_some() {
            return self.view();
        } // Retained/Closing blocks replacement
        if self.original.is_some() {
            let intent = self.original.as_ref().unwrap().intent;
            if !self.current(intent) {
                self.original.as_ref().unwrap().channel.cancel();
            }
            if let Some(owner) = self.original.as_mut().unwrap().owner.as_mut() {
                if let Progress::Ended(result) = owner.progress() {
                    self.finish(intent, result, None);
                }
                return self.view();
            }
            if self.original.as_ref().unwrap().channel.cancelled() {
                if let Some(picking) = self.picking.take() {
                    self.close_picker(picking, Error::Cancelled);
                } else {
                    self.finish(intent, Err(Error::Cancelled), None);
                }
                return self.view();
            }
            if self.original.as_ref().unwrap().selection.is_some() {
                let original = self.original.as_mut().unwrap();
                if let Some(binding) = original.channel.take_binding() {
                    let selection = original.selection.take().unwrap();
                    let failed = binding.input.clone();
                    match self.platform.prepare_original(
                        selection,
                        intent.request,
                        &binding,
                        original.consent.take().unwrap(),
                    ) {
                        Ok(source) => {
                            original.owner = Some(room::Main::new(
                                source,
                                original.channel.clone(),
                                binding,
                                &self.platform.retirement(),
                            ));
                        }
                        Err(error) => {
                            failed.fail(crate::video_worker::Error::Interrupted);
                            self.finish(intent, Err(error), None);
                        }
                    }
                }
                return self.view();
            }
        }
        if let Some(mut picking) = self.picking.take() {
            let intent = picking.intent;
            match self.platform.take(&mut picking.picker) {
                Ok(None) => self.picking = Some(picking),
                Err(error) => self.close_picker(picking, error),
                Ok(Some(selection)) => {
                    self.platform.close(&mut picking.picker);
                    drop(picking.picker);
                    if !self.current(intent)
                        || self.platform.kind(&selection) != intent.request.kind
                    {
                        let error = if !self.current(intent) {
                            self.obsolete(intent)
                        } else {
                            Error::Changed
                        };
                        drop(selection);
                        self.finish(intent, Err(error), None);
                    } else if let Some(original) = self.original.as_mut() {
                        original.selection = Some(selection);
                    } else {
                        let prepared = if intent.preview {
                            self.platform
                                .prepare_preview(selection, intent.request)
                                .map(Activity::Preview)
                        } else {
                            self.platform
                                .prepare(selection, self.screen.clone(), intent.request)
                                .map(Activity::Live)
                        };
                        match prepared {
                            Err(error) => self.finish(intent, Err(error), None),
                            Ok(mut session) => {
                                if self.current(intent) {
                                    let _ = session.start();
                                } else {
                                    session.stop();
                                }
                                self.active = Some(Active { intent, session });
                            }
                        }
                    }
                }
            }
        }
        if self.picking.is_none()
            && self.active.is_none()
            && !self
                .original
                .as_ref()
                .is_some_and(|o| o.selection.is_some() || o.owner.is_some())
        {
            if let Some(intent) = self.wanted {
                if !self.current(intent) {
                    self.finish(intent, Err(Error::State), None);
                    return self.view();
                }
                match self.platform.present(intent.request.kind) {
                    Ok(picker) => self.picking = Some(Picking { intent, picker }),
                    Err(error) => self.finish(intent, Err(error), None),
                }
            }
        }
        self.view()
    }
}
impl<P: Platform> Drop for Controller<P> {
    fn drop(&mut self) {
        self.wanted = None;
        if let Some(mut picking) = self.picking.take() {
            self.platform.close(&mut picking.picker);
        }
        if let Some(active) = &self.active {
            active.session.stop();
        }
        if let Some(original) = self.original.take() {
            original.channel.cancel();
            if original.owner.is_none() && original.predecessor.is_none() {
                drop(original.selection);
                original.channel.reject(Error::Interrupted);
                original.channel.retired();
            }
        }
        // Session's exact SDK owner/handles retain their existing retirement
        // paths. Dropping the controller never activates its queued request.
    }
}
#[cfg(target_os = "macos")]
pub(crate) struct Native(objc2::MainThreadMarker);
#[cfg(target_os = "macos")]
impl Native {
    pub(crate) fn new(main: objc2::MainThreadMarker) -> Self {
        Self(main)
    }
}
#[cfg(target_os = "macos")]
impl Platform for Native {
    type Pending = super::Picker;
    type Selection = super::Selection;
    type Capture = super::stream::Capture;
    fn retirement(&self) -> Retirement {
        super::Picker::retirement()
    }
    fn present(&mut self, kind: Kind) -> Result<Self::Pending> {
        super::Picker::present(kind, self.0)
    }
    fn take(&mut self, pending: &mut Self::Pending) -> Result<Option<Self::Selection>> {
        pending.take()
    }
    fn close(&mut self, pending: &mut Self::Pending) {
        pending.close();
    }
    fn kind(&self, selection: &Self::Selection) -> Kind {
        selection.kind()
    }
    fn prepare(
        &mut self,
        selection: Self::Selection,
        screen: Screen,
        request: Request,
    ) -> Result<Session<Self::Capture>> {
        Session::prepare(
            selection,
            screen,
            request.plan,
            request.settings,
            request.origin,
            self.0,
        )
    }
    fn prepare_original(
        &mut self,
        selection: Self::Selection,
        request: Request,
        binding: &room::Binding,
        consent: OriginalConsent,
    ) -> Result<Source<Self::Capture>> {
        Source::prepare_original(
            selection,
            request.plan,
            request.settings,
            binding.plan.clone(),
            consent,
            binding.input.clone(),
            self.0,
        )
    }
    fn prepare_preview(
        &mut self,
        selection: Self::Selection,
        request: Request,
    ) -> Result<Source<Self::Capture>> {
        Source::prepare(
            selection,
            request.plan,
            request.settings,
            request.origin,
            self.0,
        )
    }
}
