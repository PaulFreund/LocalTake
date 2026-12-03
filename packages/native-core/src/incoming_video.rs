//! Disposable room video, independent of capture and original storage. Each
//! source has three bounded access units and one replaceable RGB thumbnail.
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Notify;
use uuid::Uuid;

pub const PEERS: usize = 3;
pub const UNITS: usize = 3;
/// Live goes up to the source quality (Paul, 25.11.): screens up to 4K, so a
/// keyframe may exceed 1 MiB. Decoders still show bounded thumbnails.
pub const MAX_UNIT: usize = 2 * 1024 * 1024;
pub const MAX_WIDTH: u32 = 3840;
pub const MAX_HEIGHT: u32 = 2160;
/// Largest RGB display picture per source: the own preview's size since B23.
/// It was 320x180 while previews were thumbnails; decoders that followed the
/// larger preview size then had every bigger picture silently refused here.
pub const DISPLAY_WIDTH: u32 = 1920;
pub const DISPLAY_HEIGHT: u32 = 1080;
pub struct Unit {
    pub timestamp: u32,
    pub key: bool,
    pub received: Instant,
    pub sender_time: Option<crate::media_clock::SenderTime>,
    /// Complete Annex B access unit. IDRs include their SPS and PPS.
    pub bytes: Vec<u8>,
}
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    pub monochrome: bool,
    /// Association obtained from the actual decoded output sample, not the
    /// most recently submitted input. Synthetic/unsupported adapters may omit it.
    pub timing: Option<FrameTiming>,
    /// Software publication decision; this is not a display scanout receipt.
    pub presentation: Option<Presentation>,
}
#[derive(Clone, Copy, Debug)]
pub struct Presentation {
    pub held: Duration,
    /// Picture minus the last measured audio-device source time. No projection
    /// to the current instant or physical latency compensation is applied.
    pub audio_difference_us: Option<i64>,
    pub wait_limit: bool,
    /// Diagnostic only: sender wall clock (RTCP) to the output read head for
    /// this peer's audio at publication; device latency after it excluded.
    pub audio_delay_us: Option<i64>,
}
impl Frame {
    pub fn valid(&self, now: Instant) -> bool {
        self.width > 0
            && self.height > 0
            && self.width <= DISPLAY_WIDTH
            && self.height <= DISPLAY_HEIGHT
            && self.rgb.len() == self.width as usize * self.height as usize * 3
            && self.timing.is_none_or(|t| t.fresh(now))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameTiming {
    pub timestamp: u32,
    pub received: Instant,
    pub sender_time: Option<crate::media_clock::SenderTime>,
}
impl FrameTiming {
    pub fn fresh(&self, now: Instant) -> bool {
        now.checked_duration_since(self.received)
            .is_some_and(|age| age <= Duration::from_millis(250))
    }
}
#[derive(Clone)]
pub struct Row {
    pub peer: Uuid,
    pub stream: Uuid,
    pub frame: Option<Arc<Frame>>,
    pub error: String,
}
#[derive(Clone, Default)]
pub struct State {
    pub enabled: bool,
    pub closed: bool,
    pub revision: u64,
    pub rows: Vec<Row>,
    pub timing: Vec<crate::media_clock::Timing>,
}
struct Stream {
    row: Row,
    units: VecDeque<Unit>,
    waiting: bool,
    failed: bool,
    epoch: u64,
    timing: crate::media_clock::Timing,
}
struct Inner {
    state: State,
    streams: HashMap<Uuid, Stream>,
}
struct Shared {
    offered: bool,
    inner: Mutex<Inner>,
    changed: Notify,
    wake: Condvar,
}
impl Shared {
    fn notify(&self) {
        self.changed.notify_one();
        self.wake.notify_all();
    }
}
#[derive(Clone)]
pub struct Video(Arc<Shared>);
impl Default for Video {
    fn default() -> Self {
        Self::create(false)
    }
}
pub struct Source {
    video: Video,
    peer: Uuid,
    id: Uuid,
}
pub struct Batch {
    pub peer: Uuid,
    pub stream: Uuid,
    pub epoch: u64,
    pub unit: Option<Unit>,
}
impl Video {
    fn create(offered: bool) -> Self {
        Self(Arc::new(Shared {
            offered,
            inner: Mutex::new(Inner {
                state: State {
                    enabled: offered,
                    ..Default::default()
                },
                streams: HashMap::new(),
            }),
            changed: Notify::new(),
            wake: Condvar::new(),
        }))
    }
    pub fn available() -> Self {
        Self::create(true)
    }
    pub fn offered(&self) -> bool {
        self.0.offered
    }
    pub fn state(&self) -> State {
        let inner = self.0.inner.lock().unwrap();
        let mut state = inner.state.clone();
        state.rows = inner.streams.values().map(|s| s.row.clone()).collect();
        state.timing = inner.streams.values().map(|s| s.timing.clone()).collect();
        drop(inner);
        state.rows.sort_by_key(|r| r.peer);
        state.timing.sort_by_key(|t| t.peer);
        state
    }
    pub async fn changed(&self) {
        self.0.changed.notified().await;
    }
    /// Blocking decoder-owner wait. A queued unit is checked under the same
    /// lock as producer insertion; close/pause wake the actual owner promptly.
    pub fn wait(&self) {
        self.wait_for(Duration::from_secs(1));
    }
    /// A decoder with a pending picture may recheck the optional audio clock
    /// without adding a timer/task or missing a concurrently queued unit.
    pub fn wait_for(&self, timeout: Duration) {
        let inner = self.0.inner.lock().unwrap();
        if inner.state.closed
            || inner.state.enabled && inner.streams.values().any(|s| !s.units.is_empty())
        {
            return;
        }
        drop(
            self.0
                .wake
                .wait_timeout(inner, timeout.min(Duration::from_secs(1)))
                .unwrap(),
        );
    }
    pub fn current(&self, revision: u64) -> bool {
        let inner = self.0.inner.lock().unwrap();
        inner.state.enabled && !inner.state.closed && inner.state.revision == revision
    }
    pub fn set_enabled(&self, enabled: bool) {
        let mut inner = self.0.inner.lock().unwrap();
        if !self.offered() || inner.state.closed || inner.state.enabled == enabled {
            return;
        }
        inner.state.enabled = enabled;
        inner.state.revision += 1;
        for s in inner.streams.values_mut() {
            s.units.clear();
            s.timing.latest = None;
            s.row.frame = None;
            s.row.error.clear();
            s.waiting = true;
            s.failed = false;
            s.epoch += 1;
        }
        self.0.notify();
    }
    pub fn close(&self) {
        let mut inner = self.0.inner.lock().unwrap();
        if inner.state.closed {
            return;
        }
        inner.state.closed = true;
        inner.state.enabled = false;
        inner.state.revision += 1;
        inner.streams.clear();
        self.0.notify();
    }
    pub(crate) fn clear_sources(&self) {
        self.0.inner.lock().unwrap().streams.clear();
        self.0.notify();
    }
    pub fn source(&self, peer: Uuid) -> Option<Source> {
        let mut inner = self.0.inner.lock().unwrap();
        if !self.offered()
            || inner.state.closed
            || peer.is_nil()
            || !inner.streams.contains_key(&peer) && inner.streams.len() == PEERS
        {
            return None;
        }
        let id = Uuid::new_v4();
        inner.streams.insert(
            peer,
            Stream {
                row: Row {
                    peer,
                    stream: id,
                    frame: None,
                    error: String::new(),
                },
                units: VecDeque::new(),
                waiting: true,
                failed: false,
                epoch: 0,
                timing: crate::media_clock::Timing::new(peer, id),
            },
        );
        self.0.notify();
        Some(Source {
            video: self.clone(),
            peer,
            id,
        })
    }
    /// One unit per source per pass; a slow decoder cannot accumulate a batch.
    pub fn take(&self, revision: u64) -> Option<Vec<Batch>> {
        let mut inner = self.0.inner.lock().unwrap();
        if !inner.state.enabled || inner.state.closed || inner.state.revision != revision {
            return None;
        }
        Some(
            inner
                .streams
                .values_mut()
                .filter(|s| !s.failed)
                .map(|s| Batch {
                    peer: s.row.peer,
                    stream: s.row.stream,
                    epoch: s.epoch,
                    unit: s.units.pop_front(),
                })
                .collect(),
        )
    }
    pub fn publish(&self, peer: Uuid, stream: Uuid, revision: u64, epoch: u64, frame: Frame) {
        let mut inner = self.0.inner.lock().unwrap();
        if inner.state.closed
            || !inner.state.enabled
            || inner.state.revision != revision
            || !frame.valid(Instant::now())
        {
            return;
        }
        if let Some(s) = inner
            .streams
            .get_mut(&peer)
            .filter(|s| s.row.stream == stream && s.epoch == epoch && !s.failed && !s.waiting)
        {
            s.row.frame = Some(Arc::new(frame));
            self.0.notify();
        }
    }
    pub fn stream_failed(&self, peer: Uuid, stream: Uuid, message: &'static str) {
        let mut inner = self.0.inner.lock().unwrap();
        if let Some(s) = inner
            .streams
            .get_mut(&peer)
            .filter(|s| s.row.stream == stream)
        {
            s.units.clear();
            s.timing.latest = None;
            s.row.frame = None;
            s.row.error = message.into();
            s.failed = true;
            self.0.notify();
        }
    }
    /// Decoder failure/reset belongs only to the batch which caused it.
    pub fn reset_stream(
        &self,
        peer: Uuid,
        stream: Uuid,
        revision: u64,
        epoch: u64,
        error: Option<&'static str>,
    ) {
        let mut inner = self.0.inner.lock().unwrap();
        if inner.state.closed || inner.state.revision != revision {
            return;
        }
        if let Some(s) = inner
            .streams
            .get_mut(&peer)
            .filter(|s| s.row.stream == stream && s.epoch == epoch)
        {
            s.units.clear();
            s.timing.latest = None;
            s.waiting = true;
            s.epoch += 1;
            // A transient reset (late unit, missing reference) keeps the last
            // picture frozen until the next keyframe instead of a grey tile
            // (Paul, 02.12.). Older epochs still cannot publish over it.
            if let Some(error) = error {
                s.row.frame = None;
                s.row.error = error.into();
                s.failed = true;
            }
            self.0.notify();
        }
    }
}
impl Source {
    pub fn active(&self) -> Option<u64> {
        let inner = self.video.0.inner.lock().unwrap();
        (inner.state.enabled
            && !inner.state.closed
            && inner
                .streams
                .get(&self.peer)
                .is_some_and(|s| s.row.stream == self.id && !s.failed))
        .then_some(inner.state.revision)
    }
    pub fn waiting(&self) -> bool {
        self.video
            .0
            .inner
            .lock()
            .unwrap()
            .streams
            .get(&self.peer)
            .is_none_or(|s| s.row.stream != self.id || s.waiting)
    }
    pub fn lost(&self) {
        let mut inner = self.video.0.inner.lock().unwrap();
        if let Some(s) = inner
            .streams
            .get_mut(&self.peer)
            .filter(|s| s.row.stream == self.id)
        {
            // Packet loss: the last picture stays frozen until the next keyframe.
            s.units.clear();
            s.timing.latest = None;
            s.waiting = true;
            s.epoch += 1;
            self.video.0.notify();
        }
    }
    pub fn failed(&self, message: &'static str) {
        self.video.stream_failed(self.peer, self.id, message);
    }
    pub fn submit(&self, revision: u64, unit: Unit) -> bool {
        if unit.bytes.is_empty() || unit.bytes.len() > MAX_UNIT {
            return false;
        }
        // A concurrent snapshot or decoder dequeue is not packet loss. The
        // RTP reader already takes this short lock to check the source. Wait
        // for its queue here too, or contention forces recovery at an IDR.
        let mut inner = self.video.0.inner.lock().unwrap();
        if !inner.state.enabled || inner.state.closed || inner.state.revision != revision {
            return false;
        }
        let Some(s) = inner
            .streams
            .get_mut(&self.peer)
            .filter(|s| s.row.stream == self.id && !s.failed)
        else {
            return false;
        };
        if s.units.len() == UNITS {
            // Overflow is a transient stall; keep the frozen last picture.
            s.units.clear();
            s.timing.latest = None;
            s.waiting = true;
            s.epoch += 1;
            self.video.0.notify();
        }
        if s.waiting && !unit.key {
            return false;
        }
        if unit.key {
            s.waiting = false;
        }
        s.timing.record(unit.sender_time);
        s.units.push_back(unit);
        self.video.0.wake.notify_all();
        true
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        let mut inner = self.video.0.inner.lock().unwrap();
        if inner
            .streams
            .get(&self.peer)
            .is_some_and(|s| s.row.stream == self.id)
        {
            inner.streams.remove(&self.peer);
            self.video.0.notify();
        }
    }
}

#[cfg(test)]
#[path = "incoming_video_tests.rs"]
mod tests;
