//! Ordered original ingress on the existing capture. This is no writer and
//! grants no recording readiness; archive/codec integration remains private.
use super::{
    ChromaLocation, Error, Frame, Info, LiveConverter, LiveFrame, Progress, Reader, Result,
};
use crate::{video_encoder::Settings, video_source::Color};
mod copy;
pub(crate) use copy::OriginalCopy;

/// Explicit original-recording permission, separate from live-sharing consent.
/// The explicit caller supplies a fresh revision for this one-take permission.
pub(crate) struct OriginalConsent(u64);
impl OriginalConsent {
    pub(crate) fn revision(&self) -> u64 {
        self.0
    }
    pub(crate) fn granted(revision: u64, record_original: bool) -> Result<Self> {
        if revision == 0 || !record_original {
            return Err(Error::State);
        }
        Ok(Self(revision))
    }
}

/// Sole FIFO consumer. No Clone, raw-byte constructor or latest-frame fallback.
pub(crate) struct Originals {
    reader: Reader,
    converter: LiveConverter,
    consent: OriginalConsent,
    pending: Option<Frame>,
    sequence: u64,
    failed: Option<Error>,
    take: Option<uuid::Uuid>,
}
impl Reader {
    #[cfg(test)]
    pub(crate) fn originals(
        &self,
        settings: Settings,
        consent: OriginalConsent,
    ) -> Result<Originals> {
        self.originals_inner(settings, consent, None)
    }
    pub(crate) fn originals_for(
        &self,
        plan: &localtake_native_core::PreparedTake,
        settings: Settings,
        consent: OriginalConsent,
    ) -> Result<Originals> {
        if self.0.pool.origin() != Some(plan.origin()) {
            return Err(Error::Time);
        }
        self.originals_inner(settings, consent, Some(plan.token()))
    }
    fn originals_inner(
        &self,
        settings: Settings,
        consent: OriginalConsent,
        take: Option<uuid::Uuid>,
    ) -> Result<Originals> {
        // Validate before changing admission. Same converter and exact profile;
        // no new conversion, downscaling or quality fallback is introduced.
        let converter = LiveConverter::new(self.0.pool.plan(), settings)?;
        let life = self.0.life.lock().map_err(|_| Error::State)?;
        if life.progress() != Progress::Prepared || !life.needs_timing {
            return Err(Error::State);
        }
        let notice = self.0.notice.lock().map_err(|_| Error::State)?;
        if notice.is_some() || self.0.retired.load(std::sync::atomic::Ordering::Acquire) {
            return Err(Error::State);
        }
        self.0.pool.arm_originals()?;
        drop(notice);
        drop(life);
        Ok(Originals {
            reader: self.clone(),
            converter,
            consent,
            pending: None,
            sequence: 0,
            failed: None,
            take,
        })
    }
}
impl Originals {
    // Called once by the original worker after its terminal Loss, never by the
    // SDK callback. No paths, room credentials, pixels or SDK handles are logged.
    pub(in crate::macos_screen) fn report_loss(&self) {
        use std::io::Write;
        let pool = &self.reader.0.pool;
        let reason = pool
            .loss_reason()
            .map_or("unclassified", super::loss::Reason::label);
        let plan = pool.plan();
        let _ = writeln!(
            std::io::stderr(),
            "macos-screen original loss: reason={reason} last_sequence={} dropped={} width={} height={} fps={}",
            self.sequence,
            pool.dropped(),
            plan.width,
            plan.height,
            plan.fps
        );
    }
    pub(crate) fn progress(&self) -> Progress {
        self.reader.progress()
    }
    pub(crate) fn subscribe(&self, wake: super::Wake) -> Result<()> {
        let mut notice = self.reader.0.notice.lock().map_err(|_| Error::State)?;
        if notice.is_some()
            || self
                .reader
                .0
                .retired
                .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err(Error::State);
        }
        *notice = Some(wake);
        Ok(())
    }
    pub(crate) fn stop(&self) {
        self.reader.stop();
    }
    pub(crate) fn fail(&self, error: Error) {
        self.reader.fail(error);
    }
    pub(crate) fn take(&mut self) -> Result<Option<OriginalFrame<'_>>> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        drop(self.reader.0.life.lock().map_err(|_| Error::State)?);
        // Drain already accepted pictures before reporting native loss. Stop,
        // failed retirement and actual SDK destruction do not erase this FIFO.
        self.pending = self.reader.0.pool.take_original()?;
        let Some(frame) = &self.pending else {
            let fault = self.reader.0.life.lock().map_err(|_| Error::State)?.fault;
            if let Some(error) = self.reader.0.pool.loss().or(fault) {
                self.failed = Some(error);
                return Err(error);
            }
            return Ok(None);
        };
        if self.sequence.checked_add(1) != Some(frame.sequence()) {
            self.reader
                .0
                .pool
                .note_loss(super::loss::Reason::SequenceGap);
            self.failed = Some(Error::Loss);
            self.reader.fail(Error::Loss);
            return Err(Error::Loss);
        }
        let picture = match self.converter.convert(frame) {
            Ok(picture) => picture,
            Err(error) => {
                self.failed = Some(error);
                self.reader.fail(error);
                return Err(error);
            }
        };
        self.sequence = frame.sequence();
        Ok(Some(OriginalFrame {
            picture,
            revision: self.consent.0,
            take: self.take,
        }))
    }
}
impl Drop for Originals {
    fn drop(&mut self) {
        self.reader.stop();
        // Permanent SDK guards retain Shared. Release abandoned payloads now;
        // an in-flight copy sees abandoned and cannot refill that retained Arc.
        self.reader.0.pool.abandon_originals();
    }
}

/// Qualified ordered NV12 with the original BGRA metadata/clock proof intact.
/// It certifies one copied picture, not durable storage or a complete take.
pub(crate) struct OriginalFrame<'a> {
    picture: LiveFrame<'a>,
    revision: u64,
    take: Option<uuid::Uuid>,
}
impl OriginalFrame<'_> {
    /// Borrow the same already qualified conversion for a separately consented
    /// bounded live sink. This grants no new original/capture identity.
    pub(in crate::macos_screen) fn live_view(&self) -> &LiveFrame<'_> {
        &self.picture
    }
    pub(crate) fn bytes(&self) -> &[u8] {
        self.picture.bytes()
    }
    pub(crate) fn settings(&self) -> Settings {
        self.picture.settings()
    }
    pub(crate) fn color(&self) -> Color {
        self.picture.color()
    }
    pub(crate) fn chroma_location(&self) -> ChromaLocation {
        self.picture.chroma_location()
    }
    pub(crate) fn info(&self) -> Info {
        Info::from_frame(&self.picture)
    }
    pub(crate) fn consent_revision(&self) -> u64 {
        self.revision
    }
}
