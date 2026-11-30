//! Private bounded actor-to-Main preparation. Native acquisition and normal UI
//! registration remain gated; a prepared store never makes a source ready.
use super::*;
use crate::ios_screen::original::{
    owner::MainOwner,
    take::{Take, main::Main, recorder::Recorder},
};
use crate::{media_take, video_worker::Spec};
use localtake_native_core::{PreparedTake, Quality, StartedTake, recording};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::{mpsc, oneshot};

#[cfg(test)]
mod lease_tests;
mod pending;
mod port;
#[cfg(test)]
mod tests;

type Open<B> = Box<dyn FnOnce(&mut Take<B>, StartedTake, &OriginalScope) -> Result<()>>;
type Ready = oneshot::Receiver<media_take::Result<()>>;

#[derive(Clone)]
pub(in crate::ios_screen) struct Channel(mpsc::Sender<Request>, crate::ios_screen::Wake);
pub(in crate::ios_screen) struct Inbox(mpsc::Receiver<Request>);
pub(in crate::ios_screen) struct Request {
    room: Arc<recording::Scope>,
    plan: PreparedTake,
    quality: Quality,
    cancel: Arc<AtomicBool>,
    reply: oneshot::Sender<Result<Recorder>>,
}
pub(in crate::ios_screen) fn channel(wake: crate::ios_screen::Wake) -> (Channel, Inbox) {
    let (tx, rx) = mpsc::channel(1);
    (Channel(tx, wake), Inbox(rx))
}
impl Inbox {
    pub(in crate::ios_screen) fn next(&mut self) -> Option<Request> {
        self.0.try_recv().ok()
    }
}
struct Cancel(Option<Arc<AtomicBool>>);
impl Drop for Cancel {
    fn drop(&mut self) {
        if let Some(cancel) = &self.0 {
            cancel.store(true, Ordering::Release);
        }
    }
}
impl Channel {
    async fn prepare(
        &self,
        room: Arc<recording::Scope>,
        plan: PreparedTake,
        quality: Quality,
    ) -> Result<Recorder> {
        let cancel = Arc::new(AtomicBool::new(false));
        let mut guard = Cancel(Some(cancel.clone()));
        let (reply, response) = oneshot::channel();
        self.0
            .try_send(Request {
                room,
                plan,
                quality,
                cancel,
                reply,
            })
            .map_err(|_| Error::Busy)?;
        (self.1)();
        let result = response.await.map_err(|_| Error::State)?;
        guard.0.take();
        result
    }
}
/// Keeps the genuine Core Scope, including its private profile/identity lease,
/// on Main independently of a canceled actor future or lost response receiver.
struct Held<B: crate::ios_screen::Backend> {
    pending: pending::Pending<B>,
    _room: Arc<recording::Scope>,
    ended: bool,
}
impl<B: crate::ios_screen::Backend + 'static> MainOwner for Held<B> {
    fn request_close(&self) {
        self.pending.request_close();
    }
    fn poll(&mut self) -> Phase {
        let phase = self.pending.poll();
        self.ended = matches!(phase, Phase::Ended(_));
        phase
    }
}
impl<B: crate::ios_screen::Backend> Drop for Held<B> {
    fn drop(&mut self) {
        if !self.ended {
            // Exceptional loss of Main cannot release the genuine profile
            // while Take's existing Retained fallback still owns file work.
            std::mem::forget(self._room.clone());
        }
    }
}
impl Request {
    pub(in crate::ios_screen) fn quality(&self) -> Quality {
        self.quality
    }
    pub(in crate::ios_screen) fn participant_name(&self) -> &str {
        &self.room.participant_name
    }
    /// Main calls this synchronously, before any file worker can be awaited.
    /// The opener may capture Rc/native objects and never leaves Main.
    pub(in crate::ios_screen) fn install<B: crate::ios_screen::Backend + 'static, C: Capture>(
        self,
        service: &mut Service<C>,
        raw: Plan,
        spec: Spec,
        wake: crate::ios_screen::Wake,
        open: impl FnOnce(&mut Take<B>, StartedTake, &OriginalScope) -> Result<()> + 'static,
    ) -> Result<()> {
        self.install_using(service, raw, spec, wake, Take::prepare_bound, open)
    }
    fn install_using<B: crate::ios_screen::Backend + 'static, C: Capture>(
        self,
        service: &mut Service<C>,
        raw: Plan,
        spec: Spec,
        wake: crate::ios_screen::Wake,
        prepare: impl FnOnce(
            Arc<localtake_native_core::originals::Archive>,
            PreparedTake,
            Spec,
            OriginalScope,
        ) -> media_take::Result<(Take<B>, Ready)>,
        open: impl FnOnce(&mut Take<B>, StartedTake, &OriginalScope) -> Result<()> + 'static,
    ) -> Result<()> {
        let room = &self.room;
        let valid = !self.cancel.load(Ordering::Acquire)
            && !self.reply.is_closed()
            && self.plan.room_id() == room.room_id
            && self.plan.participant_id() == room.participant_id
            && self.plan.origin() == room.origin
            && spec.participant_name == room.participant_name
            && room.archive.is_some()
            && service
                .selection
                .lock()
                .unwrap()
                .ios_screen_room()
                .is_some_and(|lease| lease.origin() == room.origin);
        if !valid || room::validate_profile(raw, spec.settings).is_err() {
            let _ = self.reply.send(Err(Error::State));
            return Err(Error::State);
        }
        let lease = match service.prepare_next_original(raw) {
            Ok(lease) if lease.origin() == room.origin => lease,
            Ok(lease) => {
                let _ = self.reply.send(Err(Error::State));
                return service.original_started(lease, Err(Error::State));
            }
            Err(error) => {
                let _ = self.reply.send(Err(error));
                return Err(error);
            }
        };
        let scope = lease.original();
        let prepared = prepare(
            room.archive.as_ref().unwrap().clone(),
            self.plan,
            spec,
            scope.clone(),
        );
        let (take, ready) = match prepared {
            Ok(pair) => pair,
            Err(_) => {
                let _ = self.reply.send(Err(Error::Platform));
                return service.original_started(lease, Err(Error::Platform));
            }
        };
        let pending = pending::Pending::new(
            take,
            ready,
            scope,
            self.cancel,
            self.reply,
            wake,
            Box::new(open),
        );
        service.original_started(
            lease,
            Ok(Box::new(Held {
                pending,
                _room: self.room,
                ended: false,
            })),
        )
    }
}
