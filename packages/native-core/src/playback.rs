//! Bounded, disposable Opus reception. No decoder, device, clock correction,
//! recording or file I/O. One room owns the adapter until its actual shutdown.
use std::{
    collections::{HashMap, VecDeque},
    future::Future,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::{
    sync::{Notify, watch},
    task::JoinHandle,
};
use uuid::Uuid;

pub const MAX_PACKET: usize = 4096;
pub const PACKETS: usize = 10;
pub const PEERS: usize = 3;
#[path = "playback_position.rs"]
mod position;
pub use position::{OutputHead, OutputPoint};
#[path = "playback_device.rs"]
mod device;
pub use device::{DeviceHead, DevicePosition};
#[path = "playback_video.rs"]
mod video;
pub use video::VideoPlan;
#[derive(Clone, Debug, Default)]
pub struct State {
    pub enabled: bool,
    pub ready: bool,
    pub closed: bool,
    pub revision: u64,
    pub peers: usize,
    pub error: String,
    /// Local display name of the currently opened output, when confirmed.
    pub output_name: Option<String>,
    pub timing: Vec<crate::media_clock::Timing>,
    /// Latest successfully written quantum only. Not a DAC/playhead reading.
    pub written: Vec<Written>,
    /// Observed client-buffer read head, not a device/DAC position.
    pub head: Option<OutputHead>,
    pub buffers: Vec<PlayoutBuffer>,
}
#[derive(Clone, Debug)]
pub struct PlayoutBuffer {
    pub peer: Uuid,
    pub target_frames: usize,
    pub queued_frames: usize,
    pub underruns: u64,
    pub concealed_frames: u64,
    pub last_recovery: Option<std::time::Duration>,
}
impl State {
    fn clear_output(&mut self) {
        self.output_name = None;
        self.written.clear();
        self.head = None;
        self.buffers.clear();
    }
    fn remove_peer_output(&mut self, peer: Uuid) {
        self.written.retain(|w| w.span.peer != peer);
        self.buffers.retain(|buffer| buffer.peer != peer);
        if let Some(head) = &mut self.head {
            head.sources.retain(|p| p.peer != peer);
            if let Some(device) = &mut head.device {
                device.sources.retain(|p| p.peer != peer);
            }
        }
    }
}
#[derive(Clone, Debug)]
pub struct OutputSpan {
    pub peer: Uuid,
    pub stream: Uuid,
    pub frames: usize,
    pub first: crate::media_clock::SampleTime,
    pub last: crate::media_clock::SampleTime,
    pub received: Instant,
}
#[derive(Clone, Debug)]
pub struct Written {
    pub span: OutputSpan,
    pub accepted: Instant,
}
pub struct Packet {
    pub sequence: u16,
    pub timestamp: u32,
    pub received: Instant,
    pub sender_time: Option<crate::media_clock::SenderTime>,
    pub bytes: Vec<u8>,
}
struct Stream {
    id: Uuid,
    packets: VecDeque<Packet>,
    failed: bool,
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
}
#[derive(Clone)]
pub struct Audio(Arc<Shared>);
impl Default for Audio {
    fn default() -> Self {
        Self::create(false)
    }
}
pub struct Batch {
    pub peer: Uuid,
    pub stream: Uuid,
    pub packets: Vec<Packet>,
}
pub struct Source {
    audio: Audio,
    peer: Uuid,
    id: Uuid,
}
impl Audio {
    pub fn update_buffers(&self, revision: u64, buffers: Vec<PlayoutBuffer>) {
        let mut inner = self.0.inner.lock().unwrap();
        if inner.state.revision == revision && inner.state.ready && buffers.len() <= PEERS {
            inner.state.buffers = buffers;
            self.0.changed.notify_one();
        }
    }
    fn create(offered: bool) -> Self {
        Self(Arc::new(Shared {
            offered,
            inner: Mutex::new(Inner {
                state: State::default(),
                streams: HashMap::new(),
            }),
            changed: Notify::new(),
        }))
    }
    /// Capability is negotiated even while locally muted. Enabling is volatile
    /// and explicit; no device is opened by this constructor.
    pub fn available() -> Self {
        Self::create(true)
    }
    pub fn offered(&self) -> bool {
        self.0.offered
    }
    pub fn state(&self) -> State {
        let inner = self.0.inner.lock().unwrap();
        let mut state = inner.state.clone();
        state.timing = inner.streams.values().map(|s| s.timing.clone()).collect();
        state.timing.sort_by_key(|t| t.peer);
        state
    }
    pub async fn changed(&self) {
        self.0.changed.notified().await;
    }
    pub fn set_enabled(&self, enabled: bool) {
        let mut inner = self.0.inner.lock().unwrap();
        if inner.state.closed || !self.offered() || inner.state.enabled == enabled {
            return;
        }
        inner.state.enabled = enabled;
        self.reset_output(&mut inner);
    }
    /// Replace the output generation while keeping the room's Opus sources and
    /// current receive consent. Old workers can no longer publish or take PCM.
    pub fn restart_output(&self, revision: u64) {
        let mut inner = self.0.inner.lock().unwrap();
        if inner.state.enabled && !inner.state.closed && inner.state.revision == revision {
            self.reset_output(&mut inner);
        }
    }
    fn reset_output(&self, inner: &mut Inner) {
        inner.state.ready = false;
        inner.state.revision += 1;
        inner.state.error.clear();
        inner.state.clear_output();
        for stream in inner.streams.values_mut() {
            stream.packets.clear();
            stream.timing.latest = None;
            stream.failed = false;
        }
        self.0.changed.notify_one();
    }
    pub fn current(&self, revision: u64) -> bool {
        let state = &self.0.inner.lock().unwrap().state;
        state.enabled && !state.closed && state.revision == revision
    }
    pub fn ready(&self, revision: u64) {
        self.ready_on(revision, None);
    }
    pub fn ready_on(&self, revision: u64, output_name: Option<String>) {
        let mut inner = self.0.inner.lock().unwrap();
        if inner.state.enabled
            && !inner.state.closed
            && inner.state.revision == revision
            && !inner.state.ready
        {
            inner.state.ready = true;
            inner.state.output_name = output_name;
            self.0.changed.notify_one();
        }
    }
    pub fn failed(&self, revision: u64, message: &'static str) {
        let mut inner = self.0.inner.lock().unwrap();
        if inner.state.enabled && !inner.state.closed && inner.state.revision == revision {
            inner.state.enabled = false;
            inner.state.ready = false;
            inner.state.revision += 1;
            inner.state.error = message.into();
            inner.state.clear_output();
            for stream in inner.streams.values_mut() {
                stream.packets.clear();
                stream.timing.latest = None;
            }
            self.0.changed.notify_one();
        }
    }
    pub fn close(&self) {
        let mut inner = self.0.inner.lock().unwrap();
        if inner.state.closed {
            return;
        }
        inner.state.closed = true;
        inner.state.enabled = false;
        inner.state.ready = false;
        inner.state.revision += 1;
        inner.streams.clear();
        inner.state.peers = 0;
        inner.state.clear_output();
        self.0.changed.notify_one();
    }
    pub(crate) fn clear_sources(&self) {
        let mut inner = self.0.inner.lock().unwrap();
        inner.streams.clear();
        inner.state.peers = 0;
        inner.state.clear_output();
        self.0.changed.notify_one();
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
        inner.state.remove_peer_output(peer);
        inner.streams.insert(
            peer,
            Stream {
                id,
                packets: VecDeque::new(),
                failed: false,
                timing: crate::media_clock::Timing::new(peer, id),
            },
        );
        inner.state.peers = inner.streams.len();
        self.0.changed.notify_one();
        Some(Source {
            audio: self.clone(),
            peer,
            id,
        })
    }
    /// Called by the output owner. No old revision or removed stream can keep
    /// previously decoded PCM alive at the next output quantum.
    pub fn take(&self, revision: u64) -> Option<Vec<Batch>> {
        let mut inner = self.0.inner.lock().unwrap();
        if !inner.state.enabled || inner.state.closed || inner.state.revision != revision {
            return None;
        }
        Some(
            inner
                .streams
                .iter_mut()
                .filter(|(_, s)| !s.failed)
                .map(|(peer, s)| Batch {
                    peer: *peer,
                    stream: s.id,
                    packets: s.packets.drain(..).collect(),
                })
                .collect(),
        )
    }
    pub fn stream_failed(&self, peer: Uuid, stream: Uuid) {
        let mut inner = self.0.inner.lock().unwrap();
        if let Some(s) = inner.streams.get_mut(&peer).filter(|s| s.id == stream) {
            s.failed = true;
            s.packets.clear();
            s.timing.latest = None;
            inner.state.remove_peer_output(peer);
            inner.state.error = "Raumaudio eines Teilnehmers konnte nicht dekodiert werden.".into();
            self.0.changed.notify_one();
        }
    }
    /// Call only after successful output.write. Keep at most three current
    /// source spans, without notifying the UI once per render quantum.
    pub fn written(&self, revision: u64, frames: usize, spans: Vec<OutputSpan>) {
        let accepted = Instant::now();
        let mut inner = self.0.inner.lock().unwrap();
        // A contended publication must not validate age against the earlier
        // write completion. The receipt retains that earlier software instant.
        let now = Instant::now();
        if !inner.state.enabled
            || !inner.state.ready
            || inner.state.closed
            || inner.state.revision != revision
        {
            return;
        }
        inner.state.written.clear();
        if frames == 0 || frames > 9600 || spans.len() > PEERS {
            return;
        }
        for span in spans {
            if span.frames != frames
                || !span.valid()
                || now
                    .checked_duration_since(span.received)
                    .is_none_or(|age| age > std::time::Duration::from_millis(200))
                || inner.state.written.iter().any(|w| w.span.peer == span.peer)
                || !inner
                    .streams
                    .get(&span.peer)
                    .is_some_and(|s| s.id == span.stream && !s.failed)
            {
                continue;
            }
            inner.state.written.push(Written { span, accepted });
        }
    }
}
impl Source {
    pub fn failed(&self) {
        self.audio.stream_failed(self.peer, self.id);
    }
    pub fn packet(&self, sequence: u16, timestamp: u32, bytes: &[u8]) {
        self.packet_timed(sequence, timestamp, bytes, None);
    }
    pub(crate) fn packet_timed(
        &self,
        sequence: u16,
        timestamp: u32,
        bytes: &[u8],
        sender_time: Option<crate::media_clock::SenderTime>,
    ) {
        if bytes.is_empty() || bytes.len() > MAX_PACKET {
            return;
        }
        let Ok(mut inner) = self.audio.0.inner.try_lock() else {
            return;
        };
        if !inner.state.enabled || inner.state.closed {
            return;
        }
        let Some(stream) = inner
            .streams
            .get_mut(&self.peer)
            .filter(|s| s.id == self.id && !s.failed)
        else {
            return;
        };
        if stream.packets.len() == PACKETS {
            stream.packets.clear();
        }
        stream.timing.record(sender_time);
        stream.packets.push_back(Packet {
            sequence,
            timestamp,
            received: Instant::now(),
            sender_time,
            bytes: bytes.to_vec(),
        });
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        let mut inner = self.audio.0.inner.lock().unwrap();
        if inner
            .streams
            .get(&self.peer)
            .is_some_and(|s| s.id == self.id)
        {
            inner.streams.remove(&self.peer);
            inner.state.remove_peer_output(self.peer);
            inner.state.peers = inner.streams.len();
            self.audio.0.changed.notify_one();
        }
    }
}

pub type Factory = Arc<dyn Fn() -> Port + Send + Sync>;
pub struct Port {
    pub audio: Audio,
    pub video: crate::incoming_video::Video,
    pub screen: crate::incoming_screen::Screen,
    stop: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
    video_task: Option<JoinHandle<()>>,
    screen_task: Option<JoinHandle<()>>,
}
impl Port {
    pub fn request_close(&self) {
        self.audio.close();
        self.video.close();
        self.screen.close();
        self.stop.send_replace(true);
    }
    pub fn spawn<F, Fut>(audio: Audio, run: F) -> Self
    where
        F: FnOnce(Audio, watch::Receiver<bool>) -> Fut,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let (stop, stopped) = watch::channel(false);
        let task = tokio::spawn(run(audio.clone(), stopped));
        Self {
            audio,
            video: Default::default(),
            screen: Default::default(),
            stop,
            task: Some(task),
            video_task: None,
            screen_task: None,
        }
    }
    /// Add a room-owned video adapter to the same awaited media lifetime.
    pub fn with_video<F, Fut>(mut self, video: crate::incoming_video::Video, run: F) -> Self
    where
        F: FnOnce(crate::incoming_video::Video, watch::Receiver<bool>) -> Fut,
        Fut: Future<Output = ()> + Send + 'static,
    {
        assert!(self.video_task.is_none());
        self.video_task = Some(tokio::spawn(run(video.clone(), self.stop.subscribe())));
        self.video = video;
        self
    }
    /// Attach a distinct Screen decoder owner to the same joined room lifetime.
    pub fn with_screen<F, Fut>(mut self, screen: crate::incoming_screen::Screen, run: F) -> Self
    where
        F: FnOnce(crate::incoming_screen::Screen, watch::Receiver<bool>) -> Fut,
        Fut: Future<Output = ()> + Send + 'static,
    {
        assert!(self.screen_task.is_none());
        self.screen_task = Some(tokio::spawn(run(screen.clone(), self.stop.subscribe())));
        self.screen = screen;
        self
    }
    pub async fn close(&mut self) -> Result<(), ()> {
        self.request_close();
        if let Some(task) = &mut self.task {
            task.await.map_err(|_| ())?;
            self.task.take();
        }
        if let Some(task) = &mut self.video_task {
            task.await.map_err(|_| ())?;
            self.video_task.take();
        }
        if let Some(task) = &mut self.screen_task {
            task.await.map_err(|_| ())?;
            self.screen_task.take();
        }
        Ok(())
    }
}
impl Drop for Port {
    fn drop(&mut self) {
        self.request_close();
    }
}

#[cfg(test)]
#[path = "playback_tests.rs"]
mod tests;
