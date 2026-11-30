//! Explicit one-take ordered originals. One bounded NV12 copy per measured
//! image; presentation holds share that same immutable acquisition.
use super::{
    ChromaLocation, Color, ColorFact, Error, Picture, Profile, Result, Settings, Stream, Timing,
    owner,
};
use localtake_native_core::{PreparedTake, StartedTake};
use std::{
    sync::{Arc, Weak},
    time::{Duration, Instant},
};
#[path = "original/delivery.rs"]
pub(crate) mod delivery;

pub(crate) struct Consent(u64);
impl Consent {
    pub(crate) fn granted(
        revision: u64,
        record: bool,
        rendered_sdr: bool,
        completion_timeline: bool,
    ) -> Result<Self> {
        if revision == 0
            || revision > 9_007_199_254_740_991
            || !record
            || !rendered_sdr
            || !completion_timeline
        {
            return Err(Error::Format);
        }
        Ok(Self(revision))
    }
    pub(crate) fn revision(&self) -> u64 {
        self.0
    }
}
#[derive(Clone)]
pub(crate) struct Info {
    sequence: u64,
    timing: Timing,
    color: ColorFact,
    key: Weak<()>,
}
impl Info {
    pub(crate) fn sequence(&self) -> u64 {
        self.sequence
    }
    pub(crate) fn timing(&self) -> Timing {
        self.timing
    }
    pub(crate) fn color(&self) -> ColorFact {
        self.color
    }
    pub(crate) fn key(&self) -> Weak<()> {
        self.key.clone()
    }
    pub(crate) fn same_source(&self, other: &Self) -> bool {
        self.key.ptr_eq(&other.key)
    }
    pub(crate) fn follows(&self, old: &Self) -> bool {
        let a = self.timing.fact();
        let b = old.timing.fact();
        self.same_source(old)
            && old.sequence.checked_add(1) == Some(self.sequence)
            && self.timing.origin == old.timing.origin
            && self.timing.at_us() > old.timing.at_us()
            && a.anchor() == b.anchor()
            && a.raw_image_ns() > b.raw_image_ns()
            && a.signal_ns() > b.signal_ns()
            && a.observed().before >= b.observed().after
    }
}
pub(crate) struct OriginalCopy {
    bytes: Vec<u8>,
    settings: Settings,
    info: Info,
    plan: PreparedTake,
    revision: u64,
}
impl OriginalCopy {
    fn new(
        p: &Picture<'_>,
        plan: &PreparedTake,
        revision: u64,
        sequence: u64,
        key: &Arc<()>,
    ) -> Result<Arc<Self>> {
        if p.timing.origin != plan.origin() || revision == 0 || sequence == 0 {
            return Err(Error::Clock);
        }
        let count = p.settings.frame_bytes().map_err(|_| Error::Format)?;
        #[cfg(all(target_os = "android", debug_assertions))]
        let copy_at = (sequence <= 3).then(Instant::now);
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(count).map_err(|_| Error::Limit)?;
        bytes.extend_from_slice(p.bytes());
        #[cfg(all(target_os = "android", debug_assertions))]
        if let Some(at) = copy_at {
            super::super::debug_trace(|| {
                format!(
                    "original-copy sequence={sequence} bytes={} copy_us={}",
                    bytes.len(),
                    at.elapsed().as_micros()
                )
            });
        }
        Ok(Arc::new(Self {
            bytes,
            settings: p.settings,
            info: Info {
                sequence,
                timing: p.timing,
                color: p.color,
                key: Arc::downgrade(key),
            },
            plan: plan.clone(),
            revision,
        }))
    }
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub(crate) fn settings(&self) -> Settings {
        self.settings
    }
    pub(crate) fn info(&self) -> &Info {
        &self.info
    }
    pub(crate) fn plan(&self) -> &PreparedTake {
        &self.plan
    }
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }
    pub(crate) fn color(&self) -> Color {
        Color::Bt709Limited(super::Transfer::Bt709)
    }
    pub(crate) fn chroma_location(&self) -> ChromaLocation {
        ChromaLocation::Center
    }
}
pub(crate) struct Originals {
    stream: Stream,
    plan: PreparedTake,
    consent: Consent,
    key: Arc<()>,
    sequence: u64,
    armed: Option<(StartedTake, Instant)>,
    active: bool,
    failed: Option<Error>,
}
impl Originals {
    pub(crate) fn acquire(
        owner: &owner::Owner,
        profile: Profile,
        plan: PreparedTake,
        consent: Consent,
    ) -> Result<Self> {
        if plan.origin() > Instant::now() {
            return Err(Error::Clock);
        }
        let stream = Stream::reserve(owner, profile, plan.origin())?;
        Ok(Self {
            stream,
            plan,
            consent,
            key: Arc::new(()),
            sequence: 0,
            armed: None,
            active: false,
            failed: None,
        })
    }
    pub(crate) fn plan(&self) -> &PreparedTake {
        &self.plan
    }
    pub(crate) fn revision(&self) -> u64 {
        self.consent.0
    }
    pub(crate) fn key(&self) -> Weak<()> {
        Arc::downgrade(&self.key)
    }
    pub(crate) fn arm(&mut self, start: StartedTake) -> Result<()> {
        if self.failed.is_some()
            || self.armed.is_some()
            || start.prepared().token() != self.plan.token()
            || start.prepared().origin() != self.plan.origin()
        {
            return Err(Error::Clock);
        }
        let us = (start.local_start_ms() * 1000.).round();
        if !us.is_finite() || !(0. ..=9_007_199_254_740_991.).contains(&us) {
            return Err(Error::Clock);
        }
        let at = self
            .plan
            .origin()
            .checked_add(Duration::from_micros(us as u64))
            .ok_or(Error::Clock)?;
        self.armed = Some((start, at));
        Ok(())
    }
    pub(crate) fn started_as(&self, start: &StartedTake) -> bool {
        self.active
            && self.armed.as_ref().is_some_and(|(s, _)| {
                s.prepared().token() == start.prepared().token()
                    && s.prepared().origin() == start.prepared().origin()
                    && s.local_start_ms() == start.local_start_ms()
                    && s.server_start_ms() == start.server_start_ms()
            })
    }
    pub(crate) fn next(&mut self, deadline: Instant) -> Result<Option<Arc<OriginalCopy>>> {
        if let Some(e) = self.failed {
            return Err(e);
        }
        let result = (|| {
            if !self.active {
                let at = self.armed.as_ref().ok_or(Error::Clock)?.1;
                if !self.stream.begin_at(at, deadline)? {
                    return Ok(None);
                }
                self.active = true;
            }
            let Some(p) = self.stream.next(deadline)? else {
                return Ok(None);
            };
            let sequence = self.sequence.checked_add(1).ok_or(Error::Limit)?;
            let image = OriginalCopy::new(&p, &self.plan, self.consent.0, sequence, &self.key)?;
            self.sequence = sequence;
            Ok(Some(image))
        })();
        if let Err(e) = result {
            self.failed = Some(e);
            self.stream.request_close();
        }
        result
    }
    pub(crate) fn request_close(&self) {
        self.stream.request_close();
    }
    pub(crate) fn retirement(&self) -> Option<owner::Retirement> {
        self.stream.retirement()
    }
    pub(crate) fn retired_cleanly(&self) -> bool {
        self.failed.is_none() && self.stream.retired_cleanly()
    }
    pub(crate) fn wait_retired(&self, deadline: Instant) -> Option<owner::Retirement> {
        self.stream.wait_retired(deadline)
    }
}
