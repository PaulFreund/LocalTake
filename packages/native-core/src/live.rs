//! Optional encoded video output. No device, encoder, file or UI ownership.
//! An adapter must explicitly enable this room-local feed after consent. The
//! default client remains inactive; this path accepts constrained-baseline
//! H.264 up to level 5.1, with four-byte AVCC lengths and periodic IDR pictures.
use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::watch;
use uuid::Uuid;

const MAX_FRAME: usize = 2 * 1024 * 1024;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_FRAMES: usize = 32;
const MAX_NALS: usize = 128;
const KEYFRAME_REQUEST_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoState {
    pub allowed: bool,
    pub enabled: bool,
    pub active: bool,
    pub error: String,
}
struct Inner {
    source: Option<Uuid>,
    generation: u64,
    revision: u64,
    serial: u64,
    bytes: usize,
    frames: VecDeque<Arc<Frame>>,
    keyframe_pending: bool,
    last_keyframe_request: Option<Instant>,
    state: VideoState,
    stamp: Arc<Stamp>,
}
#[derive(Default)]
struct Stamp {
    generation: AtomicU64,
    active: AtomicBool,
    enabled: AtomicBool,
    offered: AtomicBool,
    revision: AtomicU64,
}
#[derive(Clone)]
pub struct Video {
    role: Role,
    inner: Arc<Mutex<Inner>>,
    changed: watch::Sender<u64>,
    status: watch::Sender<VideoState>,
    stamp: Arc<Stamp>,
    /// Congestion estimate (bits/s) per sending link, see `link_target_bps`.
    targets: Arc<Mutex<Vec<(Uuid, u64, Instant)>>>,
}
/// An estimate older than this no longer limits the encoder.
const TARGET_FRESH: Duration = Duration::from_secs(5);

/// Identical bounded transport mechanics, independent room-local capability.
/// The handle types cannot be substituted; only the internal RTP sender shares
/// an encoded feed. No capture identity or original-media kind is aliased.
pub type CameraState = VideoState;
pub type ScreenState = VideoState;
#[derive(Clone, Copy)]
enum Role {
    Camera,
    Screen,
}
impl Role {
    fn label(self) -> &'static str {
        match self {
            Self::Camera => "Kamera",
            Self::Screen => "Bildschirm",
        }
    }
}
#[derive(Clone)]
pub struct Camera(Video);
#[derive(Clone)]
pub struct Screen(Video);
impl Default for Camera {
    fn default() -> Self {
        Self(Video::new(Role::Camera))
    }
}
impl Default for Screen {
    fn default() -> Self {
        Self(Video::new(Role::Screen))
    }
}
impl std::ops::Deref for Camera {
    type Target = Video;
    fn deref(&self) -> &Video {
        &self.0
    }
}
impl std::ops::Deref for Screen {
    type Target = Video;
    fn deref(&self) -> &Video {
        &self.0
    }
}
impl Camera {
    pub(crate) fn feed(&self) -> Video {
        self.0.clone()
    }
}
impl Screen {
    pub(crate) fn feed(&self) -> Video {
        self.0.clone()
    }
}

pub struct Source {
    video: Video,
    id: Uuid,
    config: Arc<Config>,
    last_us: Option<u64>,
    gap: bool,
}
#[derive(Clone)]
pub struct Stop {
    video: Video,
    id: Uuid,
}
pub(crate) struct Frame {
    pub(crate) generation: u64,
    pub(crate) serial: u64,
    pub(crate) at_us: u64,
    pub(crate) key: bool,
    pub(crate) config: Arc<Config>,
    pub(crate) bytes: Vec<u8>,
}
pub(crate) struct Config {
    pub(crate) sps: Vec<u8>,
    pub(crate) pps: Vec<u8>,
}
pub(crate) struct Subscription {
    video: Video,
    changed: watch::Receiver<u64>,
    serial: u64,
    generation: u64,
    needs_key: bool,
}
impl Video {
    fn new(role: Role) -> Self {
        let stamp = Arc::new(Stamp::default());
        Self {
            role,
            inner: Arc::new(Mutex::new(Inner {
                source: None,
                generation: 0,
                revision: 0,
                serial: 0,
                bytes: 0,
                frames: VecDeque::new(),
                keyframe_pending: false,
                last_keyframe_request: None,
                state: VideoState::default(),
                stamp: stamp.clone(),
            })),
            changed: watch::channel(0).0,
            status: watch::channel(VideoState::default()).0,
            stamp,
            targets: Arc::new(Mutex::new(Vec::new())),
        }
    }
}
impl Video {
    /// Lowest fresh congestion estimate over all links sending this feed,
    /// in bits per second for the whole connection (audio, camera, screen).
    /// One encoded copy serves every peer, so the weakest link sets the
    /// pace. None until a link has reported (no peer, or no feedback yet).
    pub fn link_target_bps(&self) -> Option<u64> {
        let mut targets = self.targets.lock().unwrap_or_else(|e| e.into_inner());
        targets.retain(|(_, _, at)| at.elapsed() < TARGET_FRESH);
        let total_video_and_audio_bps = 16_000_000;
        targets
            .iter()
            .map(|(_, bps, _)| *bps)
            .min()
            .map(|weakest| weakest.min(total_video_and_audio_bps / targets.len() as u64))
    }
    /// Transport side (one call per link and stats tick). Public so adapter
    /// tests can stand in for a link; it grants or opens nothing.
    pub fn report_target(&self, link: Uuid, bps: u64) {
        let mut targets = self.targets.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some(entry) = targets.iter_mut().find(|(id, _, _)| *id == link) {
            *entry = (link, bps, now);
        } else if targets.len() < 16 {
            targets.push((link, bps, now));
        }
    }
    pub(crate) fn forget_target(&self, link: Uuid) {
        self.targets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(id, _, _)| *id != link);
    }
}
impl Video {
    pub fn state(&self) -> VideoState {
        self.status.borrow().clone()
    }
    /// Observe room-local consent/status without polling or opening a device.
    pub fn updates(&self) -> watch::Receiver<VideoState> {
        self.status.subscribe()
    }
    /// A fresh explicitly enabled adapter attempt may clear an earlier failure.
    /// Stale callers and an already active publisher cannot clear its status.
    pub fn preparing(&self, revision: u64) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if !inner.state.enabled || inner.revision != revision || inner.state.active {
            return false;
        }
        if !inner.state.error.is_empty() {
            inner.state.error.clear();
            self.notify(&inner);
        }
        true
    }
    fn notify(&self, inner: &Inner) {
        self.status.send_if_modified(|state| {
            if *state != inner.state {
                *state = inner.state.clone();
                true
            } else {
                false
            }
        });
        self.changed.send_modify(|n| *n = n.wrapping_add(1));
    }
    /// Explicitly opt in to the room's send capability; later calls pause/resume.
    /// The offered capability stays fixed through a pause and transport rebuild.
    /// The session refreshes existing mesh links when a new send slot is added.
    pub fn set_enabled(&self, enabled: bool) {
        let mut inner = self.inner.lock().unwrap();
        if inner.state.enabled != enabled {
            inner.revision = inner.revision.wrapping_add(1);
            inner
                .stamp
                .revision
                .store(inner.revision, Ordering::Release);
            inner.state.allowed |= enabled;
            inner.state.enabled = enabled;
            inner.stamp.enabled.store(enabled, Ordering::Release);
            if enabled {
                inner.stamp.offered.store(true, Ordering::Release);
            }
            inner.clear();
            self.notify(&inner);
        }
    }
    /// Automatic "pause and resume" of the current enabled revision after its
    /// capture ended outside a take: a new revision with a cleared state, the
    /// enabled consent unchanged. Stale or paused callers change nothing.
    pub fn restart(&self, revision: u64) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if !inner.state.enabled || inner.revision != revision {
            return false;
        }
        inner.revision = inner.revision.wrapping_add(1);
        inner
            .stamp
            .revision
            .store(inner.revision, Ordering::Release);
        inner.clear();
        inner.source = None;
        inner.state.error.clear();
        self.notify(&inner);
        true
    }
    /// The returned source is the sole current publisher. A stale owner's Drop
    /// cannot retire its replacement. Invalid/unsupported config affects live
    /// output only; the caller must retain its independent original writer.
    pub fn source(&self, avcc: &[u8]) -> Option<Source> {
        self.source_at_revision(self.capture_revision()?, avcc)
    }
    /// Capture this token before an asynchronous conversion/encode. Pause and
    /// resume invalidate it even when both happen before encoding finishes.
    pub fn capture_revision(&self) -> Option<u64> {
        self.stamp
            .enabled
            .load(Ordering::Acquire)
            .then(|| self.stamp.revision.load(Ordering::Acquire))
    }
    pub fn source_at_revision(&self, revision: u64, avcc: &[u8]) -> Option<Source> {
        let mut inner = self.inner.lock().unwrap();
        if !inner.state.enabled || inner.revision != revision {
            return None;
        }
        inner.clear();
        inner.source = None;
        let config = match Config::parse(avcc) {
            Some(config) => config,
            None => {
                inner.state.error = format!(
                    "Live-{}: H.264-Konfiguration nicht unterstützt.",
                    self.role.label()
                );
                self.notify(&inner);
                return None;
            }
        };
        let id = Uuid::new_v4();
        inner.source = Some(id);
        inner.state.error.clear();
        self.notify(&inner);
        Some(Source {
            video: self.clone(),
            id,
            config: Arc::new(config),
            last_us: None,
            gap: false,
        })
    }
    pub fn failed(&self, revision: u64, reason: &str) {
        let mut inner = self.inner.lock().unwrap();
        if inner.revision != revision || !inner.state.enabled {
            return;
        }
        inner.clear();
        inner.source = None;
        inner.state.error = reason
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect();
        self.notify(&inner);
    }
    pub(crate) fn subscribe(&self) -> Subscription {
        let changed = self.changed.subscribe();
        let inner = self.inner.lock().unwrap();
        Subscription {
            video: self.clone(),
            changed,
            serial: inner.serial,
            generation: inner.generation,
            needs_key: true,
        }
    }
    pub(crate) fn current(&self, generation: u64) -> bool {
        self.stamp.enabled.load(Ordering::Acquire)
            && self.stamp.active.load(Ordering::Acquire)
            && self.stamp.generation.load(Ordering::Acquire) == generation
    }
    /// One pending request for the current feed, shared across all its links.
    pub(crate) fn request_keyframe(&self, generation: u64) {
        if !self.current(generation) {
            return;
        }
        self.inner.lock().unwrap().request_keyframe(generation);
    }
    fn take_keyframe_request(&self, id: Uuid, revision: u64) -> bool {
        let Ok(mut inner) = self.inner.try_lock() else {
            return false;
        };
        inner.take_keyframe_request(id, revision, Instant::now())
    }
    pub(crate) fn offered(&self) -> bool {
        self.stamp.offered.load(Ordering::Acquire)
    }
}
impl Inner {
    fn request_keyframe(&mut self, generation: u64) {
        if self.generation == generation && self.state.active {
            self.keyframe_pending = true;
        }
    }
    fn clear(&mut self) {
        self.stamp.active.store(false, Ordering::Release);
        self.generation = self.generation.wrapping_add(1);
        self.stamp
            .generation
            .store(self.generation, Ordering::Release);
        self.frames.clear();
        self.bytes = 0;
        self.keyframe_pending = false;
        self.last_keyframe_request = None;
        self.state.active = false;
    }
    fn take_keyframe_request(&mut self, id: Uuid, revision: u64, now: Instant) -> bool {
        if self.source != Some(id)
            || self.revision != revision
            || !self.keyframe_pending
            || self.last_keyframe_request.is_some_and(|last| {
                now.saturating_duration_since(last) < KEYFRAME_REQUEST_INTERVAL
            })
        {
            return false;
        }
        self.keyframe_pending = false;
        self.last_keyframe_request = Some(now);
        true
    }
}
impl Source {
    pub fn stopper(&self) -> Stop {
        Stop {
            video: self.video.clone(),
            id: self.id,
        }
    }
    /// On the live codec's owner, immediately before submitting a picture.
    pub fn take_keyframe_request(&self, revision: u64) -> bool {
        self.video.take_keyframe_request(self.id, revision)
    }
    /// No capacity wait, no error propagated to the encoder/original sink.
    /// One bounded encoded copy is shared by all (at most three) room peers.
    pub fn frame(&mut self, at_us: u64, key: bool, avcc: &[u8]) {
        let Some(revision) = self.video.capture_revision() else {
            return;
        };
        self.frame_at_revision(revision, at_us, key, avcc);
    }
    pub fn frame_at_revision(&mut self, revision: u64, at_us: u64, key: bool, avcc: &[u8]) {
        if self.video.capture_revision() != Some(revision) {
            return;
        }
        if self.last_us.is_some_and(|last| at_us <= last) || !valid_frame(avcc, key) {
            self.fail(revision);
            return;
        }
        let Ok(mut inner) = self.video.inner.try_lock() else {
            // Signal a discontinuity even if this frame could not take the
            // short state lock: the next admitted frame starts a new chain.
            self.gap = true;
            return;
        };
        if inner.source != Some(self.id) || !inner.state.enabled || inner.revision != revision {
            return;
        }
        self.last_us = Some(at_us);
        if self.gap {
            inner.clear();
            self.gap = false;
            self.video.notify(&inner);
        }
        if !inner.state.active && !key {
            return;
        }
        if key {
            // A periodic or requested IDR already satisfies this feedback.
            inner.keyframe_pending = false;
        }
        while inner.frames.len() >= MAX_FRAMES || inner.bytes + avcc.len() > MAX_BYTES {
            if let Some(old) = inner.frames.pop_front() {
                inner.bytes -= old.bytes.len();
            }
        }
        inner.serial = inner.serial.wrapping_add(1);
        let frame = Arc::new(Frame {
            generation: inner.generation,
            serial: inner.serial,
            at_us,
            key,
            config: self.config.clone(),
            bytes: avcc.to_vec(),
        });
        inner.bytes += frame.bytes.len();
        if matches!(self.video.role, Role::Camera) {
            // Host diagnostics: what the shared live encoder actually sends.
            crate::diagnostics::encoded(frame.bytes.len());
        }
        inner.frames.push_back(frame);
        inner.state.active = true;
        inner.stamp.active.store(true, Ordering::Release);
        self.video.notify(&inner);
    }
    fn fail(&mut self, revision: u64) {
        let mut inner = self.video.inner.lock().unwrap();
        if inner.source == Some(self.id) && inner.revision == revision {
            inner.clear();
            inner.source = None;
            inner.state.error = format!(
                "Live-{}: ungültiges Bild oder Zeitbasis.",
                self.video.role.label()
            );
            self.video.notify(&inner);
        }
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        self.stopper().close();
    }
}
impl Stop {
    /// For an encoder whose transport adapter owns the publishing Source.
    pub fn take_keyframe_request(&self, revision: u64) -> bool {
        self.video.take_keyframe_request(self.id, revision)
    }
    pub fn close(&self) {
        let mut inner = self.video.inner.lock().unwrap();
        if inner.source == Some(self.id) {
            inner.clear();
            inner.source = None;
            self.video.notify(&inner);
        }
    }
}
impl Subscription {
    pub(crate) fn reset(&mut self) {
        let inner = self.video.inner.lock().unwrap();
        self.serial = inner.serial;
        self.needs_key = true;
    }
    fn take(&mut self) -> Option<Arc<Frame>> {
        let mut inner = self.video.inner.lock().unwrap();
        if self.generation != inner.generation {
            self.generation = inner.generation;
            self.needs_key = true;
        }
        if inner
            .frames
            .front()
            .is_some_and(|f| f.serial > self.serial.wrapping_add(1))
        {
            self.needs_key = true;
        }
        let Some(frame) = inner
            .frames
            .iter()
            .find(|f| f.serial > self.serial && (!self.needs_key || f.key))
            .cloned()
        else {
            if self.needs_key {
                // This link withholds deltas until it has an IDR. A peer
                // joining mid-stream may have no RTP to trigger feedback yet.
                inner.request_keyframe(self.generation);
            }
            return None;
        };
        self.serial = frame.serial;
        self.needs_key = false;
        Some(frame)
    }
    pub(crate) async fn next(&mut self) -> Option<Arc<Frame>> {
        loop {
            if let Some(frame) = self.take() {
                return Some(frame);
            }
            self.changed.changed().await.ok()?;
        }
    }
}
impl Config {
    fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > 65536
            || bytes.len() < 13
            || bytes[0] != 1
            || bytes[1] != 66
            || bytes[2] & 0x40 == 0
            // Up to level 5.1: live may reach 4K screens (Paul, 25.11.).
            || bytes[3] > 51
            || bytes[4] != 0xff
            || bytes[5] != 0xe1
        {
            return None;
        }
        let mut pos = 6;
        let sps = config_nal(bytes, &mut pos, 7)?;
        if sps.len() < 4 || sps[1..4] != bytes[1..4] || *bytes.get(pos)? != 1 {
            return None;
        }
        pos += 1;
        let pps = config_nal(bytes, &mut pos, 8)?;
        (pos == bytes.len()).then(|| Self {
            sps: sps.to_vec(),
            pps: pps.to_vec(),
        })
    }
}
fn config_nal<'a>(bytes: &'a [u8], pos: &mut usize, kind: u8) -> Option<&'a [u8]> {
    let len = u16::from_be_bytes(bytes.get(*pos..*pos + 2)?.try_into().ok()?) as usize;
    *pos += 2;
    let nal = bytes.get(*pos..*pos + len)?;
    *pos += len;
    (nal.first().is_some_and(|b| b & 0x9f == kind)).then_some(nal)
}
pub(crate) fn nals(mut bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    std::iter::from_fn(move || {
        let len = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
        let end = 4usize.checked_add(len)?;
        let nal = bytes.get(4..end)?;
        bytes = &bytes[end..];
        Some(nal)
    })
}
fn valid_frame(bytes: &[u8], key: bool) -> bool {
    if bytes.is_empty() || bytes.len() > MAX_FRAME {
        return false;
    }
    let (mut used, mut count, mut vcl, mut idr) = (0, 0, false, false);
    for nal in nals(bytes) {
        count += 1;
        used += 4 + nal.len();
        let Some(&header) = nal.first() else {
            return false;
        };
        if count > MAX_NALS || header & 0x80 != 0 {
            return false;
        }
        match header & 31 {
            1 => vcl = true,
            5 => {
                vcl = true;
                idr = true;
            }
            6 | 9 | 10 | 11 | 12 => {}
            _ => return false,
        }
    }
    used == bytes.len() && vcl && idr == key
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "live_screen_tests.rs"]
mod screen_tests;
