//! One OS-owned iOS media question per process. Retiring a UI cannot cancel
//! the system question or free its slot before the actual reply.
use super::Snapshot;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
#[derive(Default)]
struct Process {
    last: u64,
    current: Option<u64>,
    closed: bool,
}
#[derive(Default)]
struct Broker(Mutex<Process>);
impl Broker {
    fn process() -> Arc<Self> {
        static ONE: OnceLock<Arc<Broker>> = OnceLock::new();
        ONE.get_or_init(|| Arc::new(Self::default())).clone()
    }
    fn lock(&self) -> MutexGuard<'_, Process> {
        match self.0.lock() {
            Ok(s) => s,
            Err(e) => {
                let mut s = e.into_inner();
                s.closed = true;
                s
            }
        }
    }
    fn begin(&self) -> Option<u64> {
        let mut s = self.lock();
        if s.closed || s.current.is_some() {
            return None;
        }
        let Some(id) = s.last.checked_add(1) else {
            s.closed = true;
            return None;
        };
        s.last = id;
        s.current = Some(id);
        Some(id)
    }
    fn complete(&self, id: u64) {
        let mut s = self.lock();
        if s.current == Some(id) {
            s.current = None;
        }
    }
    fn status(&self) -> (bool, bool) {
        let s = self.lock();
        (s.current.is_some(), s.closed)
    }
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Waiting,
    Queued,
}
#[derive(Default)]
struct State {
    closed: bool,
    id: u64,
    phase: Phase,
    failed: bool,
}
struct Shared {
    state: Mutex<State>,
    broker: Arc<Broker>,
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        match self.state.lock() {
            Ok(s) => s,
            Err(e) => {
                let mut s = e.into_inner();
                s.closed = true;
                s.phase = Phase::Idle;
                s
            }
        }
    }
    fn failed(&self, id: u64) {
        let mut s = self.lock();
        if !s.closed && s.id == id {
            s.phase = Phase::Idle;
            s.failed = true;
        }
    }
}
pub(crate) struct Owner(Arc<Shared>);
#[derive(Clone, Copy)]
pub(crate) struct Status {
    pub closed: bool,
    pub pending: bool,
    pub failed: bool,
    pub process_busy: bool,
    pub process_closed: bool,
}
impl Default for Owner {
    fn default() -> Self {
        Self::with_broker(Broker::process())
    }
}
impl Owner {
    #[cfg(test)]
    pub(crate) fn test_pair() -> (Self, Self) {
        let broker = Arc::new(Broker::default());
        (Self::with_broker(broker.clone()), Self::with_broker(broker))
    }
    fn with_broker(broker: Arc<Broker>) -> Self {
        Self(Arc::new(Shared {
            state: Mutex::new(State::default()),
            broker,
        }))
    }
    pub fn status(&self) -> Status {
        let s = self.0.lock();
        let (closed, pending, failed) = (s.closed, s.phase != Phase::Idle, s.failed);
        drop(s);
        let (process_busy, process_closed) = self.0.broker.status();
        Status {
            closed,
            pending,
            failed,
            process_busy,
            process_closed,
        }
    }
    pub fn begin(&self, snapshot: Snapshot) -> Option<Callback> {
        self.begin_if(snapshot.requestable())
    }
    /// Camera and microphone UIs share the same process broker. The caller
    /// supplies its own freshly checked, media-specific bundle/permission policy.
    pub(crate) fn begin_if(&self, requestable: bool) -> Option<Callback> {
        if !requestable {
            return None;
        }
        let mut s = self.0.lock();
        if s.closed || s.phase != Phase::Idle {
            return None;
        }
        let id = self.0.broker.begin()?;
        s.id = id;
        s.phase = Phase::Waiting;
        s.failed = false;
        Some(Callback {
            shared: self.0.clone(),
            id,
        })
    }
    pub fn shutdown(&self) {
        let mut s = self.0.lock();
        s.closed = true;
        s.phase = Phase::Idle;
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.shutdown();
    }
}
#[derive(Clone)]
pub(crate) struct Callback {
    shared: Arc<Shared>,
    id: u64,
}
impl Callback {
    pub fn current(&self) -> bool {
        let s = self.shared.lock();
        !s.closed && s.id == self.id
    }
    pub fn not_started(&self) {
        self.shared.broker.complete(self.id);
        self.shared.failed(self.id);
    }
    pub fn notify(&self, post: impl FnOnce(Update) -> Result<(), ()>) {
        self.shared.broker.complete(self.id);
        {
            let mut s = self.shared.lock();
            if s.closed || s.id != self.id || s.phase != Phase::Waiting {
                return;
            }
            s.phase = Phase::Queued;
        }
        let update = Update {
            shared: self.shared.clone(),
            id: self.id,
        };
        let sent = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| post(update)));
        if !matches!(sent, Ok(Ok(()))) {
            self.shared.failed(self.id);
        }
    }
}
pub(crate) struct Update {
    shared: Arc<Shared>,
    id: u64,
}
impl Update {
    pub fn apply(self, refresh: impl FnOnce()) -> bool {
        {
            let mut s = self.shared.lock();
            if s.closed || s.id != self.id || s.phase != Phase::Queued {
                return false;
            }
            s.phase = Phase::Idle;
            s.failed = false;
        }
        if self.shared.lock().closed {
            return false;
        }
        refresh();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::Permission;
    use super::*;
    fn snapshot() -> Snapshot {
        Snapshot {
            permission: Permission::Undetermined,
            bundle: true,
            purpose: true,
        }
    }
    #[test]
    fn shutdown_retains_process_slot_until_real_reply_and_old_reply_cannot_release_new_request() {
        let broker = Arc::new(Broker::default());
        let owner = Owner::with_broker(broker.clone());
        let old = owner.begin(snapshot()).unwrap();
        assert!(owner.begin(snapshot()).is_none());
        owner.shutdown();
        drop(owner);
        let next = Owner::with_broker(broker);
        assert!(next.begin(snapshot()).is_none());
        old.notify(|_| panic!("retired UI must not dispatch"));
        let current = next.begin(snapshot()).unwrap();
        old.notify(|_| panic!("duplicate old reply"));
        assert!(next.status().process_busy);
        current.not_started();
        assert!(!next.status().process_busy);
    }
    #[test]
    fn background_duplicate_replies_queue_exactly_one_refresh_without_callback_boolean() {
        let owner = Owner::with_broker(Arc::new(Broker::default()));
        let callback = owner.begin(snapshot()).unwrap();
        let pending = Arc::new(Mutex::new(Vec::new()));
        let queued = pending.clone();
        std::thread::spawn(move || {
            for _ in 0..3 {
                callback.notify(|update| {
                    queued.lock().unwrap().push(update);
                    Ok(())
                });
            }
        })
        .join()
        .unwrap();
        assert_eq!(pending.lock().unwrap().len(), 1);
        assert!(owner.status().pending);
        assert!(!owner.status().process_busy);
        assert!(owner.begin(snapshot()).is_none());
        let called = std::cell::Cell::new(0);
        let update = pending.lock().unwrap().pop().unwrap();
        assert!(update.apply(|| called.set(called.get() + 1)));
        assert_eq!(called.get(), 1);
        assert!(!owner.status().pending);
    }
    #[test]
    fn queued_update_after_shutdown_cannot_read_platform_or_touch_ui() {
        let owner = Owner::with_broker(Arc::new(Broker::default()));
        let callback = owner.begin(snapshot()).unwrap();
        let mut pending = None;
        callback.notify(|u| {
            pending = Some(u);
            Ok(())
        });
        owner.shutdown();
        assert!(!pending.unwrap().apply(|| panic!("late platform read")));
        assert!(owner.status().closed);
    }
    #[test]
    fn proven_non_dispatch_and_dispatch_failure_release_only_their_own_request() {
        let owner = Owner::with_broker(Arc::new(Broker::default()));
        let old = owner.begin(snapshot()).unwrap();
        old.not_started();
        assert!(owner.status().failed && !owner.status().pending && !owner.status().process_busy);
        let new = owner.begin(snapshot()).unwrap();
        old.not_started();
        assert!(owner.status().process_busy);
        new.notify(|_| Err(()));
        assert!(owner.status().failed && !owner.status().pending && !owner.status().process_busy);
        assert!(owner.begin(snapshot()).is_some());
    }
    #[test]
    fn dispatcher_panic_is_contained_and_poison_or_id_exhaustion_fail_closed() {
        let broker = Arc::new(Broker::default());
        let owner = Owner::with_broker(broker.clone());
        owner
            .begin(snapshot())
            .unwrap()
            .notify(|_| panic!("synthetic dispatch panic"));
        assert!(owner.status().failed);
        broker.0.lock().unwrap().last = u64::MAX;
        assert!(owner.begin(snapshot()).is_none());
        assert!(owner.status().process_closed);
        let broker = Arc::new(Broker::default());
        let broken = broker.clone();
        assert!(
            std::thread::spawn(move || {
                let _held = broken.0.lock().unwrap();
                panic!("synthetic process poison");
            })
            .join()
            .is_err()
        );
        let owner = Owner::with_broker(broker);
        assert!(owner.begin(snapshot()).is_none());
        assert!(owner.status().process_closed);
    }
    #[test]
    fn invalid_policy_never_reserves_an_os_question() {
        let owner = Owner::with_broker(Arc::new(Broker::default()));
        for s in [
            Snapshot {
                bundle: false,
                ..snapshot()
            },
            Snapshot {
                purpose: false,
                ..snapshot()
            },
            Snapshot {
                permission: Permission::Granted,
                ..snapshot()
            },
            Snapshot {
                permission: Permission::Unknown,
                ..snapshot()
            },
        ] {
            assert!(owner.begin(s).is_none());
        }
        assert!(!owner.status().process_busy);
    }
}
