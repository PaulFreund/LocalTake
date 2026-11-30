//! One owned blocking file worker. Await close before releasing the owning
//! room/identity lease. Cancellation never turns late I/O into a wire ACK.
use crate::{
    original_sender::{self, SendContext, SendStage, Sender},
    original_transfer::{ReceiveContext, ReceiveStage, Receiver, Reply},
    originals::{Archive, OriginalError as Error, Result},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{SyncSender, sync_channel},
};
use tokio::sync::oneshot;

pub enum Input {
    Control(String),
    Marker(String),
    Bytes(Vec<u8>),
    Advance,
}
impl Input {
    fn validate(&self) -> Result<()> {
        if match self {
            Self::Control(s) => s.len() > 16384,
            Self::Marker(s) => s.len() > 1024,
            Self::Bytes(b) => b.is_empty() || b.len() > 16384,
            Self::Advance => false,
        } {
            Err(Error::Limit)
        } else {
            Ok(())
        }
    }
}
struct Request {
    input: Work,
    reply: oneshot::Sender<Result<Value>>,
}
enum Work {
    Receive(Input),
    Send(original_sender::Input),
    Session(crate::RoomState, uuid::Uuid),
}
enum Value {
    Receive(Option<Reply>),
    Send(original_sender::Output),
    Session(Option<crate::originals::SessionManifest>),
}
enum Backend {
    Receive(Receiver),
    Send(Sender),
    Sessions(Arc<Archive>, Option<RoomOwner>),
}
struct RoomOwner {
    _profile: Arc<crate::Store>,
    _identity: Arc<crate::store::IdentityLease>,
}
#[derive(Clone)]
pub struct Handle {
    sender: SyncSender<Option<Request>>,
    stopped: Arc<AtomicBool>,
}
pub struct Worker {
    sender: SyncSender<Option<Request>>,
    stopped: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    closing: Option<tokio::task::JoinHandle<Result<()>>>,
    closed: Option<Result<()>>,
}
impl Worker {
    pub fn start(archive: Arc<Archive>, context: ReceiveContext) -> Result<Self> {
        Self::start_with_progress(archive, context, |_| {})
    }
    /// Observers must return without reentering the worker. The probe uses this
    /// to hold real commit boundaries; normal application work uses start().
    pub fn start_with_progress(
        archive: Arc<Archive>,
        context: ReceiveContext,
        progress: impl Fn(ReceiveStage) + Send + 'static,
    ) -> Result<Self> {
        Self::spawn(
            Backend::Receive(Receiver::new(archive, context)?),
            progress,
            |_| {},
            |_| {},
        )
    }
    pub fn start_sender(archive: Arc<Archive>, context: SendContext) -> Result<Self> {
        Self::start_sender_with_progress(archive, context, |_| {})
    }
    pub fn start_sender_with_progress(
        archive: Arc<Archive>,
        context: SendContext,
        progress: impl Fn(SendStage) + Send + 'static,
    ) -> Result<Self> {
        Self::spawn(
            Backend::Send(Sender::new(archive, context)?),
            |_| {},
            progress,
            |_| {},
        )
    }
    pub fn start_sessions_with_progress(
        archive: Arc<Archive>,
        progress: impl Fn(crate::originals::SessionStage) + Send + 'static,
    ) -> Result<Self> {
        Self::spawn(Backend::Sessions(archive, None), |_| {}, |_| {}, progress)
    }
    #[cfg(feature = "rtc")]
    pub(crate) fn start_room_sessions(
        archive: Arc<Archive>,
        profile: Arc<crate::Store>,
        identity: Arc<crate::store::IdentityLease>,
    ) -> Result<Self> {
        Self::spawn(
            Backend::Sessions(
                archive,
                Some(RoomOwner {
                    _profile: profile,
                    _identity: identity,
                }),
            ),
            |_| {},
            |_| {},
            |_| {},
        )
    }
    #[cfg(all(test, feature = "rtc"))]
    pub(crate) fn start_room_sessions_with_progress(
        archive: Arc<Archive>,
        profile: Arc<crate::Store>,
        identity: Arc<crate::store::IdentityLease>,
        progress: impl Fn(crate::originals::SessionStage) + Send + 'static,
    ) -> Result<Self> {
        Self::spawn(
            Backend::Sessions(
                archive,
                Some(RoomOwner {
                    _profile: profile,
                    _identity: identity,
                }),
            ),
            |_| {},
            |_| {},
            progress,
        )
    }
    fn spawn(
        mut backend: Backend,
        receive_progress: impl Fn(ReceiveStage) + Send + 'static,
        send_progress: impl Fn(SendStage) + Send + 'static,
        session_progress: impl Fn(crate::originals::SessionStage) + Send + 'static,
    ) -> Result<Self> {
        let (sender, inbox) = sync_channel::<Option<Request>>(8);
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-original-io".into())
            .spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    let Ok(Some(request)) = inbox.recv() else {
                        break;
                    };
                    if stop.load(Ordering::Acquire) || request.reply.is_closed() {
                        break;
                    }
                    let result = match (&mut backend, request.input) {
                        (Backend::Receive(receiver), Work::Receive(input)) => match input {
                            Input::Control(text) => receiver.control(&text).map(|_| None),
                            Input::Marker(text) => receiver.file_marker(&text, &receive_progress),
                            Input::Bytes(bytes) => receiver.bytes(&bytes).map(|_| None),
                            Input::Advance => receiver.advance(&receive_progress),
                        }
                        .map(Value::Receive),
                        (Backend::Send(sender), Work::Send(input)) => {
                            sender.work(input, &send_progress).map(Value::Send)
                        }
                        (Backend::Sessions(archive, owner), Work::Session(state, own)) => {
                            let _keep_owner = &owner;
                            archive
                                .remember_session(&state, own, &session_progress)
                                .map(Value::Session)
                        }
                        _ => Err(Error::Invalid),
                    };
                    if stop.load(Ordering::Acquire) || request.reply.is_closed() {
                        break;
                    }
                    let failed = result.is_err() && matches!(backend, Backend::Receive(_));
                    if request.reply.send(result).is_err() || failed {
                        break;
                    }
                }
                match &mut backend {
                    Backend::Receive(receiver) => receiver.cancel(),
                    Backend::Send(sender) => sender.cancel(),
                    Backend::Sessions(_, _) => {}
                }
                stop.store(true, Ordering::Release);
            })
            .map_err(|_| Error::Storage)?;
        Ok(Self {
            sender,
            stopped,
            thread: Some(thread),
            closing: None,
            closed: None,
        })
    }
    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        // Wake an idle worker. A full queue is already a wakeup; its queued
        // inputs are discarded after the current real file operation ends.
        let _ = self.sender.try_send(None);
    }
    pub fn handle(&self) -> Handle {
        Handle {
            sender: self.sender.clone(),
            stopped: self.stopped.clone(),
        }
    }
    pub async fn request(&self, input: Input) -> Result<Option<Reply>> {
        self.handle().request(input).await
    }
    pub async fn send_request(
        &self,
        input: original_sender::Input,
    ) -> Result<original_sender::Output> {
        self.handle().send_request(input).await
    }
    /// Safe to time out this wait and retry it: the same join task and file
    /// owner survive until their actual end. No task abortion is used here.
    pub async fn close(&mut self) -> Result<()> {
        if let Some(result) = self.closed {
            return result;
        }
        self.stop();
        if self.closing.is_none() {
            let thread = self.thread.take().ok_or(Error::Storage)?;
            self.closing = Some(tokio::task::spawn_blocking(move || {
                thread.join().map_err(|_| Error::Storage)
            }));
        }
        let result = self
            .closing
            .as_mut()
            .ok_or(Error::Storage)?
            .await
            .unwrap_or(Err(Error::Storage));
        self.closed = Some(result);
        self.closing.take();
        result
    }
}
impl Handle {
    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        let _ = self.sender.try_send(None);
    }
    pub async fn request(&self, input: Input) -> Result<Option<Reply>> {
        if let Err(error) = input.validate() {
            self.stop();
            return Err(error);
        }
        match self.ask(Work::Receive(input)).await? {
            Value::Receive(reply) => Ok(reply),
            _ => Err(Error::Invalid),
        }
    }
    pub async fn remember_session(
        &self,
        state: crate::RoomState,
        own: uuid::Uuid,
    ) -> Result<Option<crate::originals::SessionManifest>> {
        if !crate::original_session::admitted(&state, own)? {
            return Ok(None);
        }
        match self.ask(Work::Session(state, own)).await? {
            Value::Session(value) => Ok(value),
            _ => Err(Error::Invalid),
        }
    }
    pub async fn send_request(
        &self,
        input: original_sender::Input,
    ) -> Result<original_sender::Output> {
        if matches!(&input,original_sender::Input::Control(text) if text.len() > 16_384) {
            self.stop();
            return Err(Error::Limit);
        }
        match self.ask(Work::Send(input)).await? {
            Value::Send(reply) => Ok(reply),
            _ => Err(Error::Invalid),
        }
    }
    async fn ask(&self, input: Work) -> Result<Value> {
        if self.stopped.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        let (reply, result) = oneshot::channel();
        if self
            .sender
            .try_send(Some(Request { input, reply }))
            .is_err()
        {
            self.stop();
            return Err(Error::Limit);
        }
        let result = result.await.map_err(|_| Error::Cancelled)?;
        if result.is_ok() && self.stopped.load(Ordering::Acquire) {
            Err(Error::Cancelled)
        } else {
            result
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}
