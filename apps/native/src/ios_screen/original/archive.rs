//! Private partial-only archive adapter. One queued segment and one writer;
//! the capture lease survives the actual store join. No native route is enabled.
use super::segments::Segment;
use crate::video_encoder::Settings;
use crate::video_worker::{Binding, Error, Spec};
use localtake_native_core::{
    PreparedTake,
    originals::{
        Archive, CaptureLease, Codec, CommitStage, Kind, Recording, SourceState, SourceStatus,
        Track,
    },
};
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, SyncSender, TrySendError},
    },
    thread::JoinHandle,
};
use uuid::Uuid;
type Result<T> = std::result::Result<T, Error>;
const MARKER: &str = "ordered-proposed-raw-sei229-unqualified-v1";
const REASON: &str = "iOS-Screen-Entwurf: Aufnahmeuhr nicht qualifiziert; nur Teilbestand.";
fn tags(prepared: &PreparedTake) -> std::collections::BTreeMap<String, serde_json::Value> {
    [
        ("nativeIosScreenDraft", MARKER.to_string()),
        ("nativeIosScreenPreparation", prepared.token().to_string()),
        (
            "nativeIosScreenProvenance",
            "sei-4e28eb93-6949-4024-ac9b-452e60dd2e15-v1-qualification0".into(),
        ),
    ]
    .into_iter()
    .map(|(k, v)| (k.into(), v.into()))
    .collect()
}
pub(in crate::ios_screen) fn metadata(
    prepared: &PreparedTake,
    spec: &Spec,
) -> Result<(Recording, Track)> {
    spec.settings.frame_bytes()?;
    let (recording, mut track) = crate::video_worker::metadata(prepared, spec);
    track.kind = Kind::Screen;
    track.settings = tags(prepared);
    Ok((recording, track))
}
fn validate(prepared: &PreparedTake, spec: &Spec, binding: &Binding) -> Result<()> {
    spec.settings.frame_bytes()?;
    let (r, t) = (&binding.recording, &binding.track);
    let s = spec.settings;
    if r.recording_id != prepared.recording_id()
        || r.participant_id != prepared.participant_id()
        || r.room_id != Some(prepared.room_id())
        || r.created_at != prepared.created_at()
        || r.participant_name != spec.participant_name
        || !r.track_ids.contains(&t.track_id)
        || t.kind != Kind::Screen
        || t.codec != Codec::Avc
        || t.label != spec.label
        || t.width != Some(s.width)
        || t.height != Some(s.height)
        || t.frame_rate != Some(f64::from(s.rate_num) / f64::from(s.rate_den))
        || t.bitrate != Some(f64::from(s.bitrate))
        || t.sample_rate.is_some()
        || t.channels.is_some()
        || t.local_start_ms != 0.
        || t.clock != prepared.clock().original()
        || t.settings != tags(prepared)
    {
        return Err(Error::Input);
    }
    Ok(())
}
#[derive(Default)]
pub(in crate::ios_screen) struct Output {
    pub frames: u64,
    pub segments: u32,
    pub bytes: u64,
    pub saved_us: u64,
    pub error: Option<Error>,
}
impl Output {
    /// A successful file drain still lacks acquisition qualification. Never
    /// return Saved, and do not call an explicit presentation duration captured.
    pub(in crate::ios_screen) fn source(&self, track: &Track) -> SourceStatus {
        SourceStatus {
            track_id: track.track_id,
            label: track.label.clone(),
            kind: Kind::Screen,
            state: if self.segments == 0 {
                SourceState::Failed
            } else {
                SourceState::Partial
            },
            saved_seconds: self.saved_us as f64 / 1e6,
            captured_seconds: 0.,
            bytes: self.bytes,
            segments: self.segments,
            error: Some(
                self.error
                    .map_or_else(|| REASON.into(), |e| format!("{REASON} {e}")),
            ),
            warning: None,
        }
    }
}
pub(in crate::ios_screen) struct Store {
    send: Option<SyncSender<Segment>>,
    thread: Option<JoinHandle<Output>>,
    fault: Arc<Mutex<Option<Error>>>,
    lease: Option<CaptureLease>,
}
impl Store {
    pub(in crate::ios_screen) fn spawn(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
    ) -> Result<Self> {
        Self::start(archive, prepared, spec, binding, |_| {})
    }
    fn start(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
        mut progress: impl FnMut(CommitStage) + Send + 'static,
    ) -> Result<Self> {
        validate(&prepared, &spec, &binding)?;
        let lease = archive.capture_lease(&binding.recording)?;
        let (send, receive) = mpsc::sync_channel::<Segment>(1);
        let (ready, prepared_reply) = mpsc::sync_channel(1);
        let fault = Arc::new(Mutex::new(None));
        let worker_fault = fault.clone();
        let thread = std::thread::Builder::new()
            .name("iOS-Screen-Draft-Store".into())
            .spawn(move || {
                let mut writer = Writer {
                    archive,
                    prepared,
                    settings: spec.settings,
                    binding,
                    source: None,
                    config: None,
                    next_sequence: 1,
                    end: None,
                    out: Output::default(),
                };
                let preparation = writer
                    .archive
                    .check_writable()
                    .and_then(|()| {
                        writer
                            .archive
                            .prepare(&writer.binding.recording, &writer.binding.track)
                    })
                    .map_err(Error::Archive);
                let _ = ready.send(preparation);
                if let Err(error) = preparation {
                    writer.out.error = Some(error);
                    return writer.out;
                }
                for segment in receive {
                    if let Err(error) = writer.write(segment, &mut progress) {
                        writer.out.error = Some(error);
                        *worker_fault.lock().unwrap() = Some(error);
                        break;
                    }
                }
                writer.out.error = writer.out.error.or(*worker_fault.lock().unwrap());
                writer.out
            })
            .map_err(|_| Error::Thread)?;
        if let Err(error) = prepared_reply.recv().unwrap_or(Err(Error::Thread)) {
            drop(send);
            let _ = thread.join();
            drop(lease);
            return Err(error);
        }
        Ok(Self {
            send: Some(send),
            thread: Some(thread),
            fault,
            lease: Some(lease),
        })
    }
    /// Nonblocking encoded handoff on the consumer thread. Overflow closes the
    /// producer; the store drains exactly the already accepted bounded prefix.
    pub(in crate::ios_screen) fn push(&mut self, segment: Segment) -> Result<()> {
        if let Some(error) = *self.fault.lock().unwrap() {
            return Err(error);
        }
        match self.send.as_ref().ok_or(Error::State)?.try_send(segment) {
            Ok(()) => Ok(()),
            Err(error) => {
                let error = match error {
                    TrySendError::Full(_) => Error::StorageCapacity,
                    TrySendError::Disconnected(_) => Error::Thread,
                };
                self.fault.lock().unwrap().get_or_insert(error);
                drop(self.send.take());
                Err(error)
            }
        }
    }
    pub(in crate::ios_screen) fn close(&mut self) -> Result<Output> {
        drop(self.send.take());
        let result = self
            .thread
            .take()
            .ok_or(Error::State)?
            .join()
            .map_err(|_| Error::Thread);
        // Even a panicking store must really join before this lease retires.
        drop(self.lease.take());
        result
    }
}
impl Drop for Store {
    fn drop(&mut self) {
        if self.thread.is_some() {
            let _ = self.close();
        }
    }
}
struct Writer {
    archive: Arc<Archive>,
    prepared: PreparedTake,
    settings: Settings,
    binding: Binding,
    source: Option<Uuid>,
    config: Option<Vec<u8>>,
    next_sequence: u64,
    end: Option<u64>,
    out: Output,
}
impl Writer {
    fn write(&mut self, segment: Segment, progress: &mut impl FnMut(CommitStage)) -> Result<()> {
        let p = segment.prepared();
        let expected = &self.prepared;
        if p.token() != expected.token()
            || p.origin() != expected.origin()
            || p.recording_id() != expected.recording_id()
            || p.participant_id() != expected.participant_id()
            || p.room_id() != expected.room_id()
            || p.clock().id != expected.clock().id
            || segment.settings() != self.settings
            || segment.index() != self.out.segments
            || segment.first_sequence() != self.next_sequence
            || self.source.is_some_and(|s| s != segment.source_id())
            || self
                .config
                .as_ref()
                .is_some_and(|c| c.as_slice() != segment.description())
            || self.end.is_some_and(|e| e != segment.start_us())
            || segment.packets().is_empty()
            || !segment.packets()[0].key
            || self.out.segments >= 100_000
        {
            return Err(Error::Input);
        }
        let frames = segment.packets().len() as u64;
        let end = segment
            .start_us()
            .checked_add(segment.duration_us())
            .ok_or(Error::Input)?;
        let next = self.next_sequence.checked_add(frames).ok_or(Error::Input)?;
        let mut writer = self.archive.avc(
            &self.binding.recording,
            &self.binding.track,
            segment.index(),
            segment.start_us(),
            segment.description(),
        )?;
        let (source, config) = (segment.source_id(), segment.description().to_vec());
        for p in segment.into_packets() {
            writer.packet(p.timestamp_us, p.duration_us, p.key, p.bytes.into())?;
        }
        let saved = writer.finish(progress)?;
        self.out.frames += frames;
        self.out.segments += 1;
        self.out.bytes += saved.byte_length;
        self.out.saved_us += saved.media_duration_us;
        self.source = Some(source);
        self.config = Some(config);
        self.next_sequence = next;
        self.end = Some(end);
        Ok(())
    }
}
#[cfg(test)]
mod tests;
