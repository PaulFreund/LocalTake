//! Keep the real room clock and its start deadline. Schedule only after the
//! synthetic codec/store preparation has actually completed, like a host does.
use localtake_native_core::{PreparedTake, RecorderTake, SessionClock, StartedTake, StoppedTake};
use std::time::Duration;

pub(super) struct Schedule {
    pub(super) plan: PreparedTake,
    clock: SessionClock,
    take: RecorderTake,
}
impl Schedule {
    pub(super) fn new() -> Self {
        let mut clock = SessionClock::new();
        clock.welcome("synthetic-android-original-clock");
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(2));
            let now = clock.now_ms();
            let token = clock.probe(now).unwrap();
            assert!(clock.accept(
                token,
                now + 100.,
                now + 100.,
                now,
                "synthetic-android-original-clock"
            ));
        }
        let participant = uuid::Uuid::new_v4();
        let take = RecorderTake {
            id: uuid::Uuid::new_v4(),
            command_id: uuid::Uuid::new_v4(),
            created_at: "2026-11-15T13:00:00.000Z".into(),
            phase: "preparing".into(),
            participants: vec![participant],
            ready: vec![],
            excluded: Default::default(),
            start_at: None,
            stop_at: None,
            markers: Vec::new(),
        };
        let plan = clock
            .prepare_take(uuid::Uuid::new_v4(), participant, take.clone())
            .unwrap();
        Self { plan, clock, take }
    }
    pub(super) fn start(&self, span_ms: u64) -> (StartedTake, StoppedTake) {
        let mut take = self.take.clone();
        take.phase = "recording".into();
        take.ready = take.participants.clone();
        let mapping = self.plan.clock();
        let local_start = self.clock.now_ms() + 1000.;
        take.start_at = Some(
            mapping.local_ms + mapping.offset_ms + (local_start - mapping.local_ms) * mapping.drift,
        );
        let start = self.plan.start(&take, &self.clock).unwrap();
        let stop = start
            .stop(
                take.id,
                start.server_start_ms() + span_ms as f64 * mapping.drift,
                &self.clock,
            )
            .unwrap();
        (start, stop)
    }
}
