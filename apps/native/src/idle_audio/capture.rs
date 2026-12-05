//! Split a room-owned PCM stream after device-clock validation. The live
//! encoder gets the original cadence, while the WAV input is take-bound.
use super::super::{
    audio_source::{self, Error, Format, Observer, Result},
    audio_worker::{self, MAX_BLOCK_FRAMES, SampleClock, Settings},
};
use localtake_native_core::{PreparedTake, StartedTake, StoppedTake};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::{Notify, watch};
use uuid::Uuid;

const STOP_WAIT: Duration = Duration::from_millis(300);
const TAIL_MS: u64 = 250;
const MAX_TAIL_BYTES: u64 = 512 * 1024;

#[derive(Default)]
pub(crate) struct Feed {
    state: Mutex<State>,
    changed: Notify,
}
#[derive(Default)]
struct State {
    closed: bool,
    live: Option<Arc<dyn Observer>>,
    recording: Option<Recording>,
}
struct Recording {
    token: Uuid,
    writer: Option<Writer>,
    result: Option<Result<()>>,
}
struct Block {
    at: u64,
    values: Vec<f32>,
    muted: bool,
}
struct Writer {
    start: StartedTake,
    input: audio_worker::Input,
    settings: Settings,
    mute: Option<Arc<AtomicBool>>,
    first: u64,
    missed_start: bool,
    next: Option<u64>,
    sent: Option<u64>,
    clock: Option<SampleClock>,
    cutoff: Option<u64>,
    tail: u64,
    pending: VecDeque<Block>,
}

impl Feed {
    pub(super) fn set_live(&self, observer: Option<Arc<dyn Observer>>) {
        let mut state = self.state.lock().unwrap();
        let old = if state.closed {
            observer
        } else {
            std::mem::replace(&mut state.live, observer)
        };
        drop(state);
        if let Some(old) = old {
            old.close();
        }
    }
    pub(super) fn reserve(
        self: &Arc<Self>,
        plan: &PreparedTake,
        format: Format,
        source: watch::Receiver<audio_source::State>,
        mute: Option<Arc<AtomicBool>>,
    ) -> Option<Original> {
        let mut state = self.state.lock().unwrap();
        if state.closed
            || state.recording.is_some()
            || *source.borrow() != audio_source::State::Running
        {
            return None;
        }
        state.recording = Some(Recording {
            token: plan.token(),
            writer: None,
            result: None,
        });
        Some(Original {
            feed: self.clone(),
            plan: plan.clone(),
            format,
            source,
            mute,
        })
    }
    pub(super) fn reserved(&self) -> bool {
        self.state.lock().unwrap().recording.is_some()
    }
    fn finish(&self, token: Uuid, release: bool) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        let Some(recording) = state.recording.as_mut().filter(|r| r.token == token) else {
            return Ok(());
        };
        let result = if let Some(result) = recording.result {
            result
        } else if let Some(writer) = &mut recording.writer {
            // Close without a group stop preserves the validated tail. A stop
            // that cannot be reached is reported as an incomplete source.
            let result = writer
                .flush(writer.cutoff.unwrap_or(u64::MAX), true)
                .and_then(|_| {
                    if writer.cutoff.is_some() {
                        Err(Error::Timestamp)
                    } else {
                        Ok(())
                    }
                });
            result
        } else {
            Ok(())
        };
        if recording.result.is_none() {
            recording.finish(result);
        }
        if release {
            state.recording.take();
        }
        self.changed.notify_waiters();
        result
    }
}
impl Observer for Feed {
    fn samples(&self, settings: Settings, at: u64, values: &[f32]) {
        let (live, token) = {
            let state = self.state.lock().unwrap();
            (
                state.live.clone(),
                state.recording.as_ref().map(|r| r.token),
            )
        };
        if let Some(live) = live {
            live.samples(settings, at, values);
        }
        let Some(token) = token else {
            return;
        };
        let mut state = self.state.lock().unwrap();
        if let Some(recording) = state
            .recording
            .as_mut()
            .filter(|r| r.token == token && r.result.is_none())
            && let Some(writer) = &mut recording.writer
        {
            match writer.push(settings, at, values) {
                Ok(false) => (),
                result => {
                    if result.is_err() {
                        let _ = writer.flush(writer.cutoff.unwrap_or(u64::MAX), true);
                    }
                    recording.finish(result.map(|_| ()));
                    self.changed.notify_waiters();
                }
            }
        }
    }
    fn close(&self) {
        let mut state = self.state.lock().unwrap();
        state.closed = true;
        let live = state.live.take();
        if let Some(recording) = state.recording.as_mut().filter(|r| r.result.is_none()) {
            if let Some(writer) = &mut recording.writer {
                let _ = writer.flush(writer.cutoff.unwrap_or(u64::MAX), true);
            }
            recording.finish(Err(Error::Unavailable));
        }
        drop(state);
        self.changed.notify_waiters();
        if let Some(live) = live {
            live.close();
        }
    }
}
impl Recording {
    fn finish(&mut self, result: Result<()>) {
        if let (Err(error), Some(writer)) = (result, &self.writer) {
            writer.input.fail(match error {
                Error::Worker(error) => error,
                Error::Input => audio_worker::Error::Input,
                Error::Timestamp => audio_worker::Error::Clock,
                _ => audio_worker::Error::Interrupted,
            });
        }
        self.result = Some(result);
    }
}
impl Writer {
    fn boundary(ms: f64, settings: Settings) -> u64 {
        (ms * f64::from(settings.sample_rate) / 1000.).ceil() as u64
    }
    fn push(&mut self, settings: Settings, at: u64, values: &[f32]) -> Result<bool> {
        let channels = usize::from(self.settings.channels);
        if settings != self.settings
            || values.is_empty()
            || values.len() % channels != 0
            || values.len() / channels > MAX_BLOCK_FRAMES
        {
            return Err(Error::Input);
        }
        let frames = (values.len() / channels) as u64;
        let end = at.checked_add(frames).ok_or(Error::Timestamp)?;
        if end <= self.first {
            return Ok(false);
        }
        let first = self.first.max(at);
        if self.next.is_some_and(|next| next != first) {
            return Err(Error::Timestamp);
        }
        if self.clock.is_none() {
            self.missed_start = first > self.first;
            self.clock = Some(SampleClock::on_room_clock(&self.start, settings, first)?);
        }
        self.next = Some(end);
        let muted = self
            .mute
            .as_ref()
            .is_some_and(|m| m.load(Ordering::Acquire));
        let values = &values[(first - at) as usize * channels..];
        self.pending.push_back(Block {
            at: first,
            values: if muted {
                vec![0.; values.len()]
            } else {
                values.to_vec()
            },
            muted,
        });
        self.flush(
            self.cutoff.unwrap_or_else(|| end.saturating_sub(self.tail)),
            self.cutoff.is_some(),
        )?;
        if self.cutoff.is_some_and(|stop| end >= stop) && self.missed_start {
            return Err(Error::Timestamp);
        }
        Ok(self.cutoff.is_some_and(|stop| end >= stop))
    }
    fn flush(&mut self, until: u64, trim: bool) -> Result<()> {
        let channels = usize::from(self.settings.channels);
        while let Some(block) = self.pending.front() {
            let frames = (block.values.len() / channels) as u64;
            if block.at >= until || !trim && block.at + frames > until {
                break;
            }
            let mut block = self.pending.pop_front().unwrap();
            let frames = frames.min(until - block.at);
            block.values.truncate(frames as usize * channels);
            self.input.samples_with_mute(
                self.clock.as_ref().ok_or(Error::State)?,
                block.at,
                block.values,
                block.muted,
            )?;
            self.sent = Some(block.at + frames);
        }
        Ok(())
    }
}

/// A take owns only its reservation on the room input. The device and live
/// encoder remain with the room. A late stop may trim the retained PCM tail.
pub(crate) struct Original {
    feed: Arc<Feed>,
    plan: PreparedTake,
    format: Format,
    source: watch::Receiver<audio_source::State>,
    mute: Option<Arc<AtomicBool>>,
}
impl Original {
    pub(crate) fn format(&self) -> Format {
        self.format
    }
    pub(crate) fn state(&self) -> audio_source::State {
        *self.source.borrow()
    }
    pub(crate) async fn changed(&mut self) -> bool {
        self.source.changed().await.is_ok()
    }
    pub(crate) fn start(&self, start: StartedTake, input: audio_worker::Input) -> Result<()> {
        let settings = self.format.settings();
        if start.prepared().token() != self.plan.token() || !input.bound_to(&self.plan, settings) {
            return Err(Error::State);
        }
        let mut state = self.feed.state.lock().unwrap();
        let recording = state
            .recording
            .as_mut()
            .filter(|r| r.token == self.plan.token() && r.result.is_none() && r.writer.is_none())
            .ok_or(Error::State)?;
        let first = Writer::boundary(start.local_start_ms(), settings);
        let tail = (u64::from(settings.sample_rate) * TAIL_MS / 1000)
            .min(MAX_TAIL_BYTES / (u64::from(settings.channels) * 4));
        recording.writer = Some(Writer {
            start,
            input,
            settings,
            mute: self.mute.clone(),
            first,
            missed_start: false,
            next: None,
            sent: None,
            clock: None,
            cutoff: None,
            tail,
            pending: VecDeque::new(),
        });
        Ok(())
    }
    pub(crate) fn stop(&self, stop: &StoppedTake) -> Result<()> {
        let mut state = self.feed.state.lock().unwrap();
        let recording = state
            .recording
            .as_mut()
            .filter(|r| r.token == self.plan.token())
            .ok_or(Error::State)?;
        if let Some(result) = recording.result {
            return result;
        }
        let writer = recording.writer.as_mut().ok_or(Error::State)?;
        if stop.started().prepared().token() != self.plan.token()
            || stop.started().local_start_ms() != writer.start.local_start_ms()
            || stop.started().server_start_ms() != writer.start.server_start_ms()
        {
            return Err(Error::State);
        }
        let cutoff = Writer::boundary(stop.local_stop_ms(), writer.settings);
        writer.cutoff = Some(cutoff);
        let result = if writer.sent.is_some_and(|sent| sent > cutoff) {
            Err(Error::Timestamp)
        } else {
            writer.flush(cutoff, true)
        };
        if result.is_err()
            || cutoff == writer.first
            || writer.next.is_some_and(|next| next >= cutoff)
        {
            let result = result.and(if writer.missed_start {
                Err(Error::Timestamp)
            } else {
                Ok(())
            });
            recording.finish(result);
            self.feed.changed.notify_waiters();
            return result;
        }
        result
    }
    pub(crate) fn request_close(&self) {
        let _ = self.feed.finish(self.plan.token(), false);
    }
    pub(crate) async fn close(&mut self) -> Result<()> {
        let token = self.plan.token();
        let wait = async {
            loop {
                let changed = self.feed.changed.notified();
                tokio::pin!(changed);
                changed.as_mut().enable();
                let stopping = self
                    .feed
                    .state
                    .lock()
                    .unwrap()
                    .recording
                    .as_ref()
                    .is_some_and(|r| {
                        r.token == token
                            && r.result.is_none()
                            && r.writer.as_ref().is_some_and(|w| w.cutoff.is_some())
                    });
                if !stopping {
                    break;
                }
                changed.await;
            }
        };
        let _ = tokio::time::timeout(STOP_WAIT, wait).await;
        self.feed.finish(token, true)
    }
}
impl Drop for Original {
    fn drop(&mut self) {
        let _ = self.feed.finish(self.plan.token(), true);
    }
}
