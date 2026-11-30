//! Explicit room-local Opus publication. No devices, PCM, files or playback.
use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use tokio::sync::watch;
use uuid::Uuid;

mod diagnostics;
pub use diagnostics::{CaptureEvent, Diagnostics};

pub const RATE: u32 = 48_000;
pub const SAMPLES: usize = 960; // 20 ms, RFC 7587 fixed 48-kHz RTP clock
pub const MAX_PACKET: usize = 1200;
const PACKETS: usize = 10;
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioState {
    pub allowed: bool,
    pub enabled: bool,
    pub active: bool,
    pub error: String,
}
#[derive(Default)]
struct Stamp {
    enabled: AtomicBool,
    offered: AtomicBool,
    revision: AtomicU64,
    generation: AtomicU64,
}
struct Inner {
    state: AudioState,
    revision: u64,
    generation: u64,
    serial: u64,
    source: Option<Uuid>,
    packets: VecDeque<Arc<Frame>>,
}
#[derive(Clone)]
pub struct Audio {
    inner: Arc<Mutex<Inner>>,
    stamp: Arc<Stamp>,
    changed: watch::Sender<u64>,
    status: watch::Sender<AudioState>,
    pub(crate) counters: Arc<diagnostics::Counters>,
}
pub struct Source {
    audio: Audio,
    id: Uuid,
    revision: u64,
    next: Option<u64>,
}
#[derive(Clone)]
pub struct Stop {
    audio: Audio,
    id: Uuid,
}
pub(crate) struct Frame {
    pub(crate) generation: u64,
    pub(crate) serial: u64,
    pub(crate) at: u64,
    pub(crate) bytes: Vec<u8>,
}
pub(crate) struct Subscription {
    audio: Audio,
    changed: watch::Receiver<u64>,
    serial: u64,
    generation: u64,
}
impl Default for Audio {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                state: AudioState::default(),
                revision: 0,
                generation: 0,
                serial: 0,
                source: None,
                packets: VecDeque::new(),
            })),
            stamp: Arc::new(Stamp::default()),
            changed: watch::channel(0).0,
            status: watch::channel(AudioState::default()).0,
            counters: Arc::default(),
        }
    }
}
impl Audio {
    /// Local diagnostics only; never part of room signalling or UI updates.
    /// RTP counters sum over links. Positions use the 48-kHz source clock,
    /// except CaptureEvent positions/units, which use the input sample rate.
    pub fn diagnostics(&self) -> Diagnostics {
        self.counters.snapshot()
    }
    pub fn note_capture(&self, event: CaptureEvent, at: u64, units: u64) {
        self.counters.capture(event, at, units);
    }
    pub fn state(&self) -> AudioState {
        self.status.borrow().clone()
    }
    /// Observe consent/publication changes without polling or opening a device.
    pub fn updates(&self) -> watch::Receiver<AudioState> {
        self.status.subscribe()
    }
    fn notify(&self, inner: &Inner) {
        self.status.send_if_modified(|s| {
            if *s != inner.state {
                *s = inner.state.clone();
                true
            } else {
                false
            }
        });
        self.changed.send_modify(|n| *n = n.wrapping_add(1));
    }
    fn clear(&self, inner: &mut Inner) {
        inner.generation = inner.generation.wrapping_add(1);
        self.stamp
            .generation
            .store(inner.generation, Ordering::Release);
        inner.source = None;
        inner.packets.clear();
        inner.state.active = false;
    }
    pub fn set_enabled(&self, enabled: bool) {
        let mut inner = self.inner.lock().unwrap();
        if inner.state.enabled == enabled {
            return;
        }
        inner.revision = inner.revision.wrapping_add(1);
        self.stamp.revision.store(inner.revision, Ordering::Release);
        self.stamp.enabled.store(enabled, Ordering::Release);
        inner.state.enabled = enabled;
        inner.state.allowed |= enabled;
        if enabled {
            self.stamp.offered.store(true, Ordering::Release);
        }
        self.clear(&mut inner);
        self.notify(&inner);
    }
    pub fn capture_revision(&self) -> Option<u64> {
        self.stamp
            .enabled
            .load(Ordering::Acquire)
            .then(|| self.stamp.revision.load(Ordering::Acquire))
    }
    pub fn source_at_revision(&self, revision: u64) -> Option<Source> {
        let mut inner = self.inner.lock().unwrap();
        if !inner.state.enabled || inner.revision != revision {
            return None;
        }
        self.clear(&mut inner);
        let id = Uuid::new_v4();
        inner.source = Some(id);
        inner.state.error.clear();
        self.notify(&inner);
        Some(Source {
            audio: self.clone(),
            id,
            revision,
            next: None,
        })
    }
    pub fn failed(&self, revision: u64, reason: &str) {
        let mut inner = self.inner.lock().unwrap();
        if !inner.state.enabled || inner.revision != revision {
            return;
        }
        self.clear(&mut inner);
        inner.state.error = reason
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect();
        self.notify(&inner);
    }
    pub(crate) fn offered(&self) -> bool {
        self.stamp.offered.load(Ordering::Acquire)
    }
    pub(crate) fn current(&self, generation: u64) -> bool {
        self.stamp.enabled.load(Ordering::Acquire)
            && self.stamp.generation.load(Ordering::Acquire) == generation
    }
    pub(crate) fn subscribe(&self) -> Subscription {
        let changed = self.changed.subscribe();
        let inner = self.inner.lock().unwrap();
        Subscription {
            audio: self.clone(),
            changed,
            serial: inner.serial,
            generation: inner.generation,
        }
    }
}
impl Source {
    pub fn stopper(&self) -> Stop {
        Stop {
            audio: self.audio.clone(),
            id: self.id,
        }
    }
    /// No capacity wait; a slow peer loses live packets, never original samples.
    pub fn packet(&mut self, at: u64, bytes: Vec<u8>) {
        self.audio.counters.opus_offered.add(at, 1);
        if !valid_packet(&bytes) {
            self.audio.counters.opus_invalid.add(at, 1);
            return;
        }
        if self.audio.capture_revision() != Some(self.revision) {
            self.audio.counters.opus_stale.add(at, 1);
            return;
        }
        let Some(end) = at.checked_add(SAMPLES as u64) else {
            return;
        };
        if self.next.is_some_and(|n| at < n) {
            self.audio.counters.opus_backward.add(at, 1);
            return;
        }
        if let Some(next) = self.next.filter(|next| at > *next) {
            self.audio.counters.opus_gaps.add(at, at - next);
        }
        self.next = Some(end);
        let Ok(mut inner) = self.audio.inner.try_lock() else {
            self.audio.counters.opus_busy.add(at, 1);
            return;
        };
        if inner.source != Some(self.id) || inner.revision != self.revision || !inner.state.enabled
        {
            self.audio.counters.opus_stale.add(at, 1);
            return;
        }
        inner.serial = inner.serial.wrapping_add(1);
        let frame = Arc::new(Frame {
            generation: inner.generation,
            serial: inner.serial,
            at,
            bytes,
        });
        if inner.packets.len() == PACKETS {
            inner.packets.pop_front();
        }
        inner.packets.push_back(frame);
        self.audio.counters.opus_published.add(at, 1);
        inner.state.active = true;
        self.audio.notify(&inner);
    }
}
// TOC duration/admission only, not a decoder. The capture adapter separately
// checks libopus's output. Keep the common room hub independent of C codecs.
fn valid_packet(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > MAX_PACKET {
        return false;
    }
    let toc = bytes[0];
    let config = toc >> 3;
    let samples = if config >= 16 {
        120usize << (config & 3)
    } else if config >= 12 {
        480usize << (config & 1)
    } else {
        [480, 960, 1920, 2880][(config & 3) as usize]
    };
    let count = match toc & 3 {
        0 => 1,
        1 | 2 if bytes.len() >= 2 => 2,
        3 => bytes.get(1).map_or(0, |v| usize::from(v & 63)),
        _ => 0,
    };
    samples * count == SAMPLES
}
impl Stop {
    pub fn close(&self) {
        let mut inner = self.audio.inner.lock().unwrap();
        if inner.source == Some(self.id) {
            self.audio.clear(&mut inner);
            self.audio.notify(&inner);
        }
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        self.stopper().close();
    }
}
impl Subscription {
    pub(crate) async fn next(&mut self) -> Option<Arc<Frame>> {
        loop {
            {
                let inner = self.audio.inner.lock().unwrap();
                // If the cursor lost its prefix, start at the current packet.
                let frame = if inner
                    .packets
                    .front()
                    .is_some_and(|f| f.serial > self.serial.wrapping_add(1))
                {
                    inner.packets.back()
                } else {
                    inner.packets.iter().find(|f| f.serial > self.serial)
                };
                if let Some(frame) = frame {
                    if frame.generation != self.generation {
                        self.audio.counters.subscriber_resets.add(frame.at, 1);
                    } else {
                        let skipped = frame.serial.wrapping_sub(self.serial).saturating_sub(1);
                        if skipped > 0 {
                            self.audio
                                .counters
                                .subscriber_skipped
                                .add(frame.at, skipped);
                        }
                    }
                    self.generation = frame.generation;
                    self.serial = frame.serial;
                    return Some(frame.clone());
                }
            }
            self.changed.changed().await.ok()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn consent_revisions_bounded_cursors_and_stale_owners_are_independent() {
        let audio = Audio::default();
        assert!(!audio.offered());
        assert!(audio.source_at_revision(0).is_none());
        audio.set_enabled(true);
        let rev = audio.capture_revision().unwrap();
        let mut source = audio.source_at_revision(rev).unwrap();
        let stop = source.stopper();
        let mut fast = audio.subscribe();
        let mut slow = audio.subscribe();
        for n in 0..25 {
            source.packet(n * SAMPLES as u64, vec![0xf8, n as u8]);
            assert_eq!(fast.next().await.unwrap().at, n * SAMPLES as u64);
        }
        assert_eq!(audio.inner.lock().unwrap().packets.len(), PACKETS);
        assert_eq!(slow.next().await.unwrap().at, 24 * SAMPLES as u64);
        assert_eq!(audio.diagnostics().subscriber_skipped.units, 24);
        audio.set_enabled(false);
        assert!(!audio.state().active);
        assert!(audio.offered());
        audio.set_enabled(true);
        assert!(audio.source_at_revision(rev).is_none());
        source.packet(40000, vec![0xf8, 0]);
        audio.failed(rev, "late");
        let mut replacement = audio
            .source_at_revision(audio.capture_revision().unwrap())
            .unwrap();
        replacement.packet(50000, vec![0xf8, 42]);
        stop.close();
        drop(source);
        assert!(audio.state().active);
        assert_eq!(slow.next().await.unwrap().bytes, vec![0xf8, 42]);
        assert_eq!(audio.diagnostics().subscriber_skipped.units, 24);
        assert_eq!(audio.diagnostics().subscriber_resets.units, 1);
        replacement.packet(50001, vec![0xf8, 0]);
        assert_eq!(audio.inner.lock().unwrap().packets.len(), 1);
        drop(replacement);
        assert!(!audio.state().active);
    }
    #[test]
    fn diagnostics_distinguish_publication_contention_source_gaps_and_invalid_input() {
        let audio = Audio::default();
        audio.set_enabled(true);
        let revision = audio.capture_revision().unwrap();
        let mut source = audio.source_at_revision(revision).unwrap();
        let held = audio.inner.lock().unwrap();
        source.packet(0, vec![0xf8]);
        drop(held);
        source.packet(960, vec![0xf8]);
        source.packet(2880, vec![0xf8]);
        source.packet(2881, vec![0xf8]);
        source.packet(3840, vec![]);
        audio.set_enabled(false);
        source.packet(4800, vec![0xf8]);
        let d = audio.diagnostics();
        assert_eq!(d.opus_offered.units, 6);
        assert_eq!(d.opus_published.units, 2);
        assert_eq!(d.opus_busy.units, 1);
        assert_eq!(d.opus_busy.last_at, 0);
        assert_eq!(d.opus_gaps.units, 960);
        assert_eq!(d.opus_gaps.last_at, 2880);
        assert_eq!(d.opus_backward.units, 1);
        assert_eq!(d.opus_invalid.units, 1);
        assert_eq!(d.opus_stale.units, 1);
        assert_eq!(d.subscriber_skipped.units, 0);
    }
    #[test]
    fn packet_admission_requires_one_bounded_twenty_ms_opus_payload() {
        for bytes in [
            vec![0xf8],
            vec![0x08, 0],
            vec![0x28, 0],
            vec![0x68, 0],
            vec![0x90 | 1, 0],
            vec![0x83, 8],
        ] {
            assert!(valid_packet(&bytes), "{bytes:?}");
        }
        for bytes in [
            vec![],
            vec![0xf0],
            vec![0xf9, 0],
            vec![0xfb],
            vec![0xfb, 0],
            vec![0xfb, 2],
            vec![0xf8; 1201],
        ] {
            assert!(!valid_packet(&bytes), "{bytes:?}");
        }
    }
}
