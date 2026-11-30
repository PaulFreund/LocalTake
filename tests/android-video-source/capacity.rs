//! Bounded, source-feature-only evidence. No healthy Source-frame hooks.
use super::super::video_source;
use serde_json::{Value, json};
use std::{sync::Mutex, time::Instant};
use uuid::Uuid;

#[derive(Default)]
struct Evidence {
    rejected: Option<[u64; 7]>,
    rejection_count: u32,
    joins: Vec<(Option<Uuid>, video_source::Result<()>)>,
    overflow: bool,
    consumer_enabled: bool,
    origin: Option<Instant>,
    consumers: [Option<ConsumerState>; 4],
    rejected_consumers: Option<(u64, [Option<ConsumerState>; 4])>,
}
static EVIDENCE: Mutex<Option<Evidence>> = Mutex::new(None);
pub(super) struct Guard;
impl Guard {
    pub(super) fn install(consumer_enabled: bool) -> video_source::Result<Self> {
        let mut e = EVIDENCE.lock().map_err(|_| video_source::Error::Thread)?;
        if e.is_some() {
            return Err(video_source::Error::Input);
        }
        *e = Some(Evidence {
            consumer_enabled,
            origin: consumer_enabled.then(Instant::now),
            ..Default::default()
        });
        Ok(Self)
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        *EVIDENCE.lock().unwrap() = None;
    }
}
// Called only on the existing error branch while the original queue is locked.
// Fixed-size copy, no allocation/JNI/file I/O or capacity-policy changes.
pub(crate) fn rejected(
    frames: usize,
    bytes: usize,
    incoming: usize,
    max_frames: usize,
    max_bytes: usize,
    at_us: u64,
    duration_us: u32,
) {
    if let Some(e) = EVIDENCE.lock().unwrap().as_mut() {
        e.rejection_count = e.rejection_count.saturating_add(1);
        if e.rejected.is_none() {
            e.rejected = Some([
                frames as u64,
                bytes as u64,
                incoming as u64,
                max_frames as u64,
                max_bytes as u64,
                at_us,
                u64::from(duration_us),
            ]);
            // Error-only monotonic observation, outside the Source Clock bracket.
            // Copy the consumer phase under the same evidence lock as its updates.
            if let Some(origin) = e.origin {
                e.rejected_consumers = Some((ns(origin), e.consumers));
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Timing {
    entered: u64,
    completed: u64,
    errors: u64,
    total_ns: u64,
    max_ns: u64,
    last_ns: u64,
}
impl Timing {
    fn end(&mut self, elapsed: u64, ok: bool) {
        self.completed = self.completed.saturating_add(1);
        self.errors = self.errors.saturating_add(u64::from(!ok));
        self.total_ns = self.total_ns.saturating_add(elapsed);
        self.max_ns = self.max_ns.max(elapsed);
        self.last_ns = elapsed;
    }
    fn json(self) -> Value {
        json!({"entered":self.entered,"completed":self.completed,"errors":self.errors,
            "totalNs":self.total_ns,"maxNs":self.max_ns,"lastNs":self.last_ns})
    }
}
#[derive(Clone, Copy, Default)]
struct ConsumerState {
    token: Uuid,
    phase: u8,
    phase_since_ns: u64,
    frame_at_us: u64,
    frame_duration_us: u32,
    push_since_ns: u64,
    sink_since_ns: u64,
    finish_since_ns: u64,
    sink_parent: u8,
    packet_at_us: u64,
    packet_duration_us: u32,
    packet_bytes: usize,
    push: Timing,
    sink: Timing,
    finish: Timing,
    owner_scope_ended: bool,
    owner_end_ns: u64,
    invalid_transition: bool,
}
impl ConsumerState {
    fn json(self) -> Value {
        let phase = match self.phase {
            0 => "idle",
            1 => "encoder-push",
            2 => "encoded-queue-push",
            3 => "encoder-finish",
            4 => "owner-scope-ended",
            _ => "invalid",
        };
        json!({"token":self.token,"phase":phase,"phaseSinceNs":self.phase_since_ns,
            "frameAtUs":self.frame_at_us,"frameDurationUs":self.frame_duration_us,
            "pushSinceNs":self.push_since_ns,"sinkSinceNs":self.sink_since_ns,
            "finishSinceNs":self.finish_since_ns,"packetAtUs":self.packet_at_us,
            "packetDurationUs":self.packet_duration_us,"packetBytes":self.packet_bytes,
            "encoderPush":self.push.json(),"encodedQueuePush":self.sink.json(),
            "encoderFinish":self.finish.json(),"ownerScopeEnded":self.owner_scope_ended,
            "ownerEndNs":self.owner_end_ns,"invalidTransition":self.invalid_transition})
    }
}
fn ns(origin: Instant) -> u64 {
    u64::try_from(origin.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

// Only the actual original encoder owner calls these methods. Disabled modes
// return before taking a timestamp/lock. Active modes retain fixed counters and
// four owners, with no per-picture allocations, JNI or file writes here.
pub(crate) struct Consumer {
    slot: Option<(usize, Instant)>,
}
impl Consumer {
    pub(crate) fn new(token: Uuid) -> Self {
        let mut evidence = EVIDENCE.lock().unwrap();
        let slot = evidence.as_mut().and_then(|e| {
            if !e.consumer_enabled {
                return None;
            }
            let Some(index) = e.consumers.iter().position(Option::is_none) else {
                e.overflow = true;
                return None;
            };
            e.consumers[index] = Some(ConsumerState { token, ..Default::default() });
            Some((index, e.origin.unwrap()))
        });
        Self { slot }
    }
    fn update(&mut self, f: impl FnOnce(&mut ConsumerState, u64)) {
        let Some((index, origin)) = self.slot else { return; };
        let at = ns(origin);
        if let Some(e) = EVIDENCE.lock().unwrap().as_mut() {
            if let Some(state) = &mut e.consumers[index] {
                f(state, at);
            }
        }
    }
    pub(crate) fn push_begin(&mut self, at_us: u64, duration_us: u32) {
        self.update(|s, at| {
            s.invalid_transition |= s.phase != 0;
            s.phase = 1;
            s.phase_since_ns = at;
            s.push_since_ns = at;
            s.frame_at_us = at_us;
            s.frame_duration_us = duration_us;
            s.push.entered = s.push.entered.saturating_add(1);
        });
    }
    pub(crate) fn push_end(&mut self, ok: bool) {
        self.update(|s, at| {
            s.invalid_transition |= s.phase != 1;
            s.push.end(at.saturating_sub(s.push_since_ns), ok);
            s.phase = 0;
            s.phase_since_ns = at;
        });
    }
    pub(crate) fn sink_begin(&mut self, at_us: u64, duration_us: u32, bytes: usize) {
        self.update(|s, at| {
            s.invalid_transition |= !matches!(s.phase, 1 | 3);
            s.sink_parent = s.phase;
            s.phase = 2;
            s.phase_since_ns = at;
            s.sink_since_ns = at;
            s.packet_at_us = at_us;
            s.packet_duration_us = duration_us;
            s.packet_bytes = bytes;
            s.sink.entered = s.sink.entered.saturating_add(1);
        });
    }
    pub(crate) fn sink_scope(&mut self, at_us: u64, duration_us: u32, bytes: usize) -> Sink<'_> {
        self.sink_begin(at_us, duration_us, bytes);
        Sink { consumer: self, ok: true }
    }
    pub(crate) fn sink_end(&mut self, ok: bool) {
        self.update(|s, at| {
            s.invalid_transition |= s.phase != 2;
            s.sink.end(at.saturating_sub(s.sink_since_ns), ok);
            s.phase = s.sink_parent;
            s.phase_since_ns = at;
        });
    }
    pub(crate) fn finish_begin(&mut self) {
        self.update(|s, at| {
            s.invalid_transition |= s.phase != 0;
            s.phase = 3;
            s.phase_since_ns = at;
            s.finish_since_ns = at;
            s.finish.entered = s.finish.entered.saturating_add(1);
        });
    }
    pub(crate) fn finish_end(&mut self, ok: bool) {
        self.update(|s, at| {
            s.invalid_transition |= s.phase != 3;
            s.finish.end(at.saturating_sub(s.finish_since_ns), ok);
            s.phase = 0;
            s.phase_since_ns = at;
        });
    }
}
pub(crate) struct Sink<'a> {
    consumer: &'a mut Consumer,
    ok: bool,
}
impl Sink<'_> {
    pub(crate) fn failed(&mut self) {
        self.ok = false;
    }
}
impl Drop for Sink<'_> {
    fn drop(&mut self) {
        self.consumer.sink_end(self.ok && !std::thread::panicking());
    }
}
impl Drop for Consumer {
    fn drop(&mut self) {
        self.update(|s, at| {
            s.owner_scope_ended = true;
            s.owner_end_ns = at;
            s.phase = 4;
            s.phase_since_ns = at;
        });
    }
}
// Called after the actual OS-thread join was acknowledged, outside capture.
pub(crate) fn joined(token: Option<Uuid>, result: video_source::Result<()>) {
    if let Some(e) = EVIDENCE.lock().unwrap().as_mut() {
        if e.joins.len() < 4 {
            e.joins.push((token, result));
        } else {
            e.overflow = true;
        }
    }
}
pub(super) fn snapshot() -> Value {
    let e = EVIDENCE.lock().unwrap();
    let e = e.as_ref().unwrap();
    let rejected=e.rejected.map(|r|json!({"frames":r[0],"bytes":r[1],"incomingBytes":r[2],"maxFrames":r[3],"maxBytes":r[4],"atUs":r[5],"durationUs":r[6],"descriptorLimitReached":r[0]==r[3],"byteLimitReached":r[1]+r[2]>r[4]}));
    let owners = |states: [Option<ConsumerState>; 4]| states.into_iter().flatten().map(ConsumerState::json).collect::<Vec<_>>();
    let at_rejection = e.rejected_consumers.map(|(at, states)| json!({"observedNs":at,"owners":owners(states)}));
    json!({"firstRejected":rejected,"rejectionCount":e.rejection_count,"sourceJoins":e.joins.iter().map(|(t,r)|json!({"token":t,"result":format!("{r:?}")})).collect::<Vec<_>>(),"overflow":e.overflow,
        "consumerEnabled":e.consumer_enabled,"consumerOwners":owners(e.consumers),"consumerAtFirstRejection":at_rejection})
}
