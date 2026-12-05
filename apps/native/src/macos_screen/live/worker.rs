use super::{
    Codec, Error, Frame, Presentation, Result, Session, Shared,
    policy::{self, Action, Kind},
};
use crate::video_encoder::Time;
use localtake_native_core::live::Source;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};
struct Encoding<S: Session> {
    codec: Codec<S>,
    source: Source,
}
struct Owner<S: Session, F> {
    encoding: Option<Encoding<S>>,
    pending: Option<Frame>,
    factory: F,
    restarted_without_output: bool,
}
impl<S: Session, F: FnMut() -> Result<Codec<S>>> Owner<S, F> {
    fn retire(&mut self, shared: &Shared) -> Result<()> {
        if let Some(mut e) = self.encoding.take() {
            e.source.stopper().close();
            shared.lock().stop = None;
            let result = e
                .codec
                .finish(&mut |_| Err(crate::video_encoder::Error::State))
                .map_err(Error::Codec);
            if let Err(error) = result {
                shared.fail(error);
            }
            // Native destruction (and any blocking invalidation) stays here,
            // after live publication was already retired, before a replacement.
            drop(e);
            result?;
        }
        Ok(())
    }
    fn prepare(&mut self, shared: &Shared) -> Result<bool> {
        if self.encoding.is_some() {
            return Ok(true);
        }
        if shared.lock().closed || !shared.current() {
            return Ok(false);
        }
        let mut codec = (self.factory)()?;
        codec.prime().map_err(|error| {
            let error = Error::Codec(error);
            shared.fail(error);
            error
        })?;
        let description = codec.description().map_err(|error| {
            let error = Error::Codec(error);
            shared.fail(error);
            error
        })?;
        let Some(source) = shared
            .screen
            .source_at_revision(shared.revision, description)
        else {
            if shared.current() {
                return Err(Error::Codec(crate::video_encoder::Error::Bitstream));
            }
            return Ok(false);
        };
        let mut q = shared.lock();
        if q.closed || !shared.current() {
            drop(q);
            source.stopper().close();
            return Ok(false);
        }
        q.stop = Some(source.stopper());
        q.stats.epochs = q.stats.epochs.saturating_add(1);
        drop(q);
        self.encoding = Some(Encoding { codec, source });
        Ok(true)
    }
    fn emit(&mut self, shared: &Shared, duration: u32) -> Result<()> {
        // Same admission rule as the source worker: close prevents a new
        // admission; an encode admitted before close may finish on this thread.
        if shared.lock().closed || !shared.current() {
            return Ok(());
        }
        if !self.prepare(shared)? {
            return Ok(());
        }
        let pending = self.pending.as_ref().ok_or(Error::State)?;
        let info = pending.image.info().ok_or(Error::State)?;
        let facts = Presentation {
            kind: pending.kind,
            at_us: pending.at,
            capture_us: info.presentation_us(),
            duration_us: duration,
            meta: info.meta(),
            timing: info.timing(),
            sequence: info.sequence(),
        };
        let encoding = self.encoding.as_mut().ok_or(Error::State)?;
        let recover = encoding.source.take_keyframe_request(shared.revision);
        encoding
            .codec
            .push_copy(
                &pending.image,
                Time {
                    timestamp_us: pending.at,
                    duration_us: duration,
                },
                recover,
                &mut |packet| {
                    if shared.lock().closed || !shared.current() {
                        return Ok(());
                    }
                    encoding.source.frame_at_revision(
                        shared.revision,
                        packet.timestamp_us,
                        packet.key,
                        &packet.bytes,
                    );
                    if !shared.screen.state().error.is_empty() {
                        return Err(crate::video_encoder::Error::Bitstream);
                    }
                    let mut q = shared.lock();
                    if !q.closed && shared.current() {
                        self.restarted_without_output = false;
                        q.running = true;
                        q.stats.packets = q.stats.packets.saturating_add(1);
                        if facts.kind == Kind::Held {
                            q.stats.held = q.stats.held.saturating_add(1);
                        }
                        q.stats.last = Some(facts);
                    }
                    Ok(())
                },
            )
            .map_err(Error::Codec)
    }
    fn work(&mut self, shared: &Shared) -> Result<()> {
        loop {
            if shared.lock().closed || !shared.current() {
                break;
            }
            let deadline = self
                .pending
                .as_ref()
                .map(|p| policy::deadline(p.at, p.kind))
                .transpose()?;
            let mut next = shared.event(deadline)?;
            if shared.lock().closed || !shared.current() {
                break;
            }
            if self.pending.is_none() {
                self.pending = next;
                if self.pending.is_some() && !self.prepare(shared)? {
                    break;
                }
                continue;
            }
            loop {
                let pending = self.pending.as_ref().ok_or(Error::State)?;
                match policy::choose(
                    pending.at,
                    pending.kind,
                    shared.now()?,
                    next.as_ref().map(|f| f.at),
                )? {
                    Action::Wait => break,
                    Action::SkipNext => {
                        if let Some(frame) = next.take() {
                            shared.recycle(frame.image);
                        }
                        break;
                    }
                    Action::Reset(at) => {
                        // A codec too slow to produce any output must not
                        // repeatedly create sessions after each slow warm-up.
                        if self.restarted_without_output {
                            return Err(Error::Timeout);
                        }
                        self.restarted_without_output = true;
                        self.retire(shared)?;
                        if let Some(frame) = next.take() {
                            let previous = self.pending.replace(frame).ok_or(Error::State)?;
                            shared.recycle(previous.image);
                        }
                        let pending = self.pending.as_mut().ok_or(Error::State)?;
                        pending.at = at;
                        pending.kind =
                            if pending.image.info().ok_or(Error::State)?.presentation_us() == at {
                                Kind::Captured
                            } else {
                                Kind::Held
                            };
                        let mut q = shared.lock();
                        q.stats.gap_resets = q.stats.gap_resets.saturating_add(1);
                        drop(q);
                        if !self.prepare(shared)? {
                            break;
                        }
                        break;
                    }
                    Action::Emit(duration) => {
                        self.emit(shared, duration)?;
                        let pending = self.pending.as_mut().ok_or(Error::State)?;
                        pending.at = pending
                            .at
                            .checked_add(u64::from(duration))
                            .ok_or(Error::Time)?;
                        pending.kind = Kind::Held;
                        if next.as_ref().is_some_and(|f| f.at == pending.at) {
                            let previous = self
                                .pending
                                .replace(next.take().ok_or(Error::State)?)
                                .ok_or(Error::State)?;
                            shared.recycle(previous.image);
                            break;
                        }
                        if next.is_none() {
                            break;
                        }
                    }
                }
            }
        }
        self.retire(shared)
    }
}
pub(super) fn run<S: Session, F: FnMut() -> Result<Codec<S>>>(
    shared: Arc<Shared>,
    factory: F,
) -> Result<()> {
    let mut owner = Owner {
        encoding: None,
        pending: None,
        factory,
        restarted_without_output: false,
    };
    let result =
        catch_unwind(AssertUnwindSafe(|| owner.work(&shared))).unwrap_or(Err(Error::Worker));
    if let Err(error) = result {
        shared.fail(error);
    }
    shared.close();
    // Keep the first recorded encode/finish error if destruction later panics.
    let dropped = catch_unwind(AssertUnwindSafe(|| drop(owner))).map_err(|_| Error::Worker);
    if let Err(error) = dropped {
        shared.fail(error);
    }
    result.and(dropped)
}
