//! Joined original-file owner. Only encoded pictures cross this boundary;
//! capture and codec never wait for storage capacity. Accepted pictures drain
//! in order; overflow/storage failure remains an explicit partial recording.
use super::super::video_encoder::{self, Packet};
use super::{Error, Result, State, Status};
use localtake_native_core::originals::{Archive, AvcSegment, Recording, Track};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread::{Scope, ScopedJoinHandle},
};
use tokio::sync::watch;

const MAX_PICTURES: usize = 120;
const MAX_BYTES: usize = 16 * 1024 * 1024;
#[derive(Default)]
struct Queue {
    packets: VecDeque<Packet>,
    bytes: usize,
    closed: bool,
    error: Option<Error>,
}
#[derive(Default)]
struct Mailbox {
    queue: Mutex<Queue>,
    wake: Condvar,
    captured_us: AtomicU64,
}
impl Mailbox {
    fn push(&self, packet: Packet) -> Result<()> {
        let mut q = self.queue.lock().unwrap();
        if q.closed {
            return Err(q.error.unwrap_or(Error::State));
        }
        let error = if packet.bytes.is_empty() {
            Some(Error::Input)
        } else if q.packets.len() >= MAX_PICTURES || packet.bytes.len() > MAX_BYTES - q.bytes {
            Some(Error::StorageCapacity)
        } else {
            None
        };
        if let Some(e) = error {
            q.error = Some(e);
            q.closed = true;
            self.wake.notify_all();
            return Err(e);
        }
        q.bytes += packet.bytes.len();
        q.packets.push_back(packet);
        self.wake.notify_one();
        Ok(())
    }
    fn next(&self) -> std::result::Result<Option<Packet>, Error> {
        let mut q = self.queue.lock().unwrap();
        loop {
            if let Some(p) = q.packets.pop_front() {
                q.bytes -= p.bytes.len();
                return Ok(Some(p));
            }
            if q.closed {
                return q.error.map_or(Ok(None), Err);
            }
            q = self.wake.wait(q).unwrap();
        }
    }
    fn close(&self) {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.closed = true;
        self.wake.notify_all();
    }
    fn abort(&self, e: Error) {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.closed = true;
        q.error.get_or_insert(e);
        q.packets.clear();
        q.bytes = 0;
        self.wake.notify_all();
    }
}
#[derive(Default)]
pub(super) struct Output {
    pub(super) frames: u64,
    pub(super) segments: u32,
    pub(super) bytes: u64,
    pub(super) saved_us: u64,
    pub(super) error: Option<Error>,
}
pub(super) struct Owner<'scope> {
    mailbox: Arc<Mailbox>,
    thread: Option<ScopedJoinHandle<'scope, Output>>,
}
impl<'scope> Owner<'scope> {
    pub(super) fn spawn<'env>(
        scope: &'scope Scope<'scope, 'env>,
        archive: &'env Archive,
        recording: Recording,
        track: Track,
        config: Vec<u8>,
        updates: watch::Sender<Status>,
    ) -> Result<Self> {
        Self::start(scope, move |mailbox| {
            run(archive, recording, track, config, &mailbox, &updates)
        })
    }
    fn start<'env>(
        scope: &'scope Scope<'scope, 'env>,
        run: impl FnOnce(Arc<Mailbox>) -> Output + Send + 'scope,
    ) -> Result<Self> {
        let mailbox = Arc::new(Mailbox::default());
        let worker = mailbox.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-video-store".into())
            .spawn_scoped(scope, move || {
                struct Retire(Arc<Mailbox>);
                impl Drop for Retire {
                    fn drop(&mut self) {
                        if std::thread::panicking() {
                            self.0.abort(Error::Thread);
                        } else {
                            self.0.close();
                        }
                    }
                }
                let _retire = Retire(worker.clone());
                run(worker)
            })
            .map_err(|_| Error::Thread)?;
        Ok(Self {
            mailbox,
            thread: Some(thread),
        })
    }
    pub(super) fn push(&self, packet: Packet) -> Result<()> {
        self.mailbox.push(packet)
    }
    pub(super) fn captured(&self, us: u64) {
        self.mailbox.captured_us.store(us, Ordering::Release);
    }
    pub(super) fn close(&mut self) -> Result<Output> {
        self.mailbox.close();
        self.thread
            .take()
            .ok_or(Error::State)?
            .join()
            .map_err(|_| Error::Thread)
    }
}
impl Drop for Owner<'_> {
    fn drop(&mut self) {
        self.mailbox.close();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
fn run(
    archive: &Archive,
    recording: Recording,
    track: Track,
    config: Vec<u8>,
    mailbox: &Mailbox,
    updates: &watch::Sender<Status>,
) -> Output {
    struct Sink<'a> {
        archive: &'a Archive,
        recording: &'a Recording,
        track: &'a Track,
        config: Vec<u8>,
        writer: Option<AvcSegment<'a>>,
        start: u64,
        out: Output,
    }
    impl Sink<'_> {
        fn seal(&mut self) -> Result<()> {
            if let Some(w) = self.writer.take() {
                let s = w.finish(|_| {})?;
                self.out.segments += 1;
                self.out.bytes += s.byte_length;
                self.out.saved_us += s.media_duration_us;
            }
            Ok(())
        }
        fn packet(&mut self, p: Packet) -> Result<()> {
            if p.key
                && self.writer.is_some()
                && p.timestamp_us.checked_sub(self.start).ok_or(Error::Input)? >= 2_000_000
            {
                self.seal()?;
            }
            if self.writer.is_none() {
                if !p.key {
                    return Err(Error::Encoder(video_encoder::Error::Bitstream));
                }
                self.start = p.timestamp_us;
                self.writer = Some(self.archive.avc(
                    self.recording,
                    self.track,
                    self.out.segments,
                    self.start,
                    &self.config,
                )?);
            }
            self.writer.as_mut().unwrap().packet(
                p.timestamp_us,
                p.duration_us,
                p.key,
                p.bytes.into(),
            )?;
            self.out.frames += 1;
            Ok(())
        }
        fn publish(&self, mailbox: &Mailbox, updates: &watch::Sender<Status>) {
            updates.send_modify(|s| {
                s.frames = self.out.frames;
                s.segments = self.out.segments;
                s.bytes = self.out.bytes;
                s.saved_us = self.out.saved_us;
                s.captured_us = mailbox.captured_us.load(Ordering::Acquire);
                if self.out.frames > 0 && matches!(s.state, State::Prepared | State::Armed) {
                    s.state = State::Recording;
                }
                if let Some(e) = self.out.error {
                    s.error = Some(e);
                    s.state = if self.out.segments > 0 {
                        State::Partial
                    } else {
                        State::Failed
                    };
                }
            });
        }
    }
    let mut sink = Sink {
        archive,
        recording: &recording,
        track: &track,
        config,
        writer: None,
        start: 0,
        out: Output::default(),
    };
    loop {
        match mailbox.next() {
            Ok(Some(p)) => {
                let segments = sink.out.segments;
                if let Err(e) = sink.packet(p) {
                    sink.out.error = Some(e);
                    mailbox.abort(e);
                    break;
                }
                if sink.out.frames == 1 || sink.out.segments != segments {
                    sink.publish(mailbox, updates);
                }
            }
            Ok(None) => break,
            Err(e) => {
                sink.out.error = Some(e);
                break;
            }
        }
    }
    if let Err(e) = sink.seal() {
        sink.out.error.get_or_insert(e);
    }
    sink.publish(mailbox, updates);
    sink.out
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
