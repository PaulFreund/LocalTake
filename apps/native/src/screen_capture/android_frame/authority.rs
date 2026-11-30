//! Volatile exact-grant barrier shared by the normal Main owner and recorder.
//! SDK/producer joins never imply that Java's service authority was released.
use super::owner;
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::watch;

#[derive(Clone, Copy, Default)]
struct State {
    origin: Option<Instant>,
    admitted: bool,
    closing: bool,
    native_joined: bool,
    service_released: bool,
    main_ended: bool,
}
#[derive(Clone)]
pub(crate) struct Lease(Arc<Shared>);
struct Shared {
    revision: u64,
    stop: Mutex<Option<owner::Stop>>,
    state: watch::Sender<State>,
}
impl Lease {
    pub(crate) fn new(revision: u64, stop: owner::Stop) -> Self {
        let lease = Self::pending(revision);
        lease.attach(stop);
        lease.admit();
        lease
    }
    /// A replacement picker is registered atomically with its positive Android
    /// request token, before room close can pass the selection mutex. It has no
    /// original permission and cannot start a native producer yet.
    pub(crate) fn pending(revision: u64) -> Self {
        Self(Arc::new(Shared {
            revision,
            stop: Mutex::new(None),
            state: watch::channel(State::default()).0,
        }))
    }
    pub(crate) fn attach(&self, stop: owner::Stop) {
        let mut current = self.0.stop.lock().unwrap();
        assert!(current.is_none(), "one SDK owner per Android grant");
        if self.closing() {
            stop.request();
        }
        *current = Some(stop);
    }
    pub(crate) fn admitted(&self) -> bool {
        self.0.state.borrow().admitted
    }
    /// Called only after the new explicit output/timing confirmations and
    /// actual preview retirement. Registration alone grants no original.
    pub(crate) fn admit(&self) -> bool {
        let mut admitted = false;
        self.0.state.send_modify(|s| {
            if !s.closing && !s.admitted {
                s.admitted = true;
                admitted = true;
            }
        });
        admitted
    }
    pub(crate) fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub(crate) fn revision(&self) -> u64 {
        self.0.revision
    }
    pub(crate) fn origin(&self) -> Option<Instant> {
        self.0.state.borrow().origin
    }
    pub(crate) fn bind(&self, origin: Instant) -> bool {
        let mut accepted = false;
        self.0.state.send_modify(|s| {
            if !s.closing && s.origin.is_none() {
                s.origin = Some(origin);
                accepted = true;
            }
        });
        accepted
    }
    pub(crate) fn closing(&self) -> bool {
        self.0.state.borrow().closing
    }
    pub(crate) fn request_close(&self) {
        self.0.state.send_modify(|s| s.closing = true);
        if let Some(stop) = &*self.0.stop.lock().unwrap() {
            stop.request();
        }
    }
    /// Main calls this only after actually joining its SDK owner, construction
    /// job, and (if constructed) the Channel's SDK+producer threads.
    pub(crate) fn native_joined(&self) {
        self.0.state.send_modify(|s| s.native_joined = true);
    }
    /// Exact positive request token returned phase 0 on the original Activity.
    pub(crate) fn service_released(&self) {
        self.0.state.send_modify(|s| s.service_released = true);
    }
    /// Exceptional return from the event loop only. Java retains authority
    /// independently until onDestroy; this explicitly is not release evidence.
    pub(crate) fn main_ended(&self) {
        self.0.state.send_modify(|s| {
            s.closing = true;
            s.main_ended = true;
        });
    }
    pub(crate) fn released(&self) -> bool {
        let s = *self.0.state.borrow();
        s.native_joined && s.service_released
    }
    pub(crate) fn settled(&self) -> bool {
        let s = *self.0.state.borrow();
        s.native_joined && (s.service_released || s.main_ended)
    }
    pub(crate) async fn wait_closing(&self) {
        let _ = self.0.state.subscribe().wait_for(|s| s.closing).await;
    }
    pub(crate) async fn close(&self) {
        self.request_close();
        let _ = self
            .0
            .state
            .subscribe()
            .wait_for(|s| s.native_joined && (s.service_released || s.main_ended))
            .await;
    }
}
