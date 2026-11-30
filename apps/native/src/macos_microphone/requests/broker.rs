//! One process-wide outstanding camera/audio system request. UI retirement
//! never pretends to cancel it. Only its exact reply or proven non-dispatch
//! releases the slot; generations never wrap or release a later request.
use super::super::Media;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ticket {
    id: u64,
    pub(super) media: Media,
}
#[derive(Default)]
struct State {
    last: u64,
    current: Option<Ticket>,
    closed: bool,
}
#[derive(Default)]
pub(super) struct Broker(Mutex<State>);
impl Broker {
    pub(super) fn process() -> Arc<Self> {
        static PROCESS: OnceLock<Arc<Broker>> = OnceLock::new();
        PROCESS.get_or_init(|| Arc::new(Self::default())).clone()
    }
    fn lock(&self) -> MutexGuard<'_, State> {
        match self.0.lock() {
            Ok(state) => state,
            Err(error) => {
                let mut state = error.into_inner();
                state.closed = true;
                state
            }
        }
    }
    pub(super) fn begin(&self, media: Media) -> Option<Ticket> {
        let mut state = self.lock();
        if state.closed || state.current.is_some() {
            return None;
        }
        let Some(id) = state.last.checked_add(1) else {
            state.closed = true;
            return None;
        };
        let ticket = Ticket { id, media };
        state.last = id;
        state.current = Some(ticket);
        Some(ticket)
    }
    pub(super) fn complete(&self, ticket: Ticket) {
        let mut state = self.lock();
        if state.current == Some(ticket) {
            state.current = None;
        }
    }
    pub(super) fn status(&self) -> (Option<Media>, bool) {
        let state = self.lock();
        (state.current.map(|ticket| ticket.media), state.closed)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_ticket_and_media_fence_late_replies_after_another_request() {
        let broker = Broker::default();
        let first = broker.begin(Media::Microphone).unwrap();
        assert!(broker.begin(Media::Camera).is_none());
        broker.complete(Ticket {
            media: Media::Camera,
            ..first
        });
        assert!(broker.begin(Media::Camera).is_none());
        broker.complete(first);
        let second = broker.begin(Media::Microphone).unwrap();
        assert_ne!(first, second);
        broker.complete(first);
        assert_eq!(broker.status(), (Some(Media::Microphone), false));
        broker.complete(second);
        assert_eq!(broker.status(), (None, false));
    }
    #[test]
    fn exhaustion_or_poison_never_reopens_a_process_slot() {
        let broker = Broker::default();
        broker.0.lock().unwrap().last = u64::MAX;
        assert!(broker.begin(Media::Camera).is_none());
        assert_eq!(broker.status(), (None, true));
        let broker = Arc::new(Broker::default());
        let shared = broker.clone();
        assert!(
            std::thread::spawn(move || {
                let _held = shared.0.lock().unwrap();
                panic!("synthetic broker poison");
            })
            .join()
            .is_err()
        );
        assert!(broker.begin(Media::Microphone).is_none());
        assert_eq!(broker.status(), (None, true));
    }
}
