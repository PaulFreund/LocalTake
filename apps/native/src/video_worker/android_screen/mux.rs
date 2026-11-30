//! Exact integer source facts in every AVC sample, including held pictures.
use super::*;
struct Pending {
    at: u64,
    duration: u32,
    key: bool,
    payload: Vec<u8>,
}
pub(in super::super) struct Mux {
    guard: Guard,
    pending: VecDeque<Pending>,
    key_at: Option<u64>,
}
fn ns(value: Instant, origin: Instant) -> video_encoder::Result<i64> {
    if let Some(d) = value.checked_duration_since(origin) {
        i64::try_from(d.as_nanos()).map_err(|_| video_encoder::Error::Timing)
    } else {
        let d = origin.duration_since(value);
        i64::try_from(d.as_nanos())
            .ok()
            .and_then(i64::checked_neg)
            .ok_or(video_encoder::Error::Timing)
    }
}
impl Mux {
    pub(in super::super) fn new(config: Config, plan: &PreparedTake) -> Self {
        Self {
            guard: Guard::new(config, plan, None),
            pending: VecDeque::new(),
            key_at: None,
        }
    }
    pub(in super::super) fn accept(
        &mut self,
        at: u64,
        duration: u32,
        p: &Picture,
    ) -> video_encoder::Result<bool> {
        if self.pending.len() >= video_encoder::MAX_PENDING {
            return Err(video_encoder::Error::Limit);
        }
        self.guard
            .accept(&p.image, at, duration)
            .map_err(|_| video_encoder::Error::Timing)?;
        if p.held != (at > p.image.info().timing().at_us()) {
            return Err(video_encoder::Error::Timing);
        }
        let key = self.key_at.is_none_or(|old| at - old >= 2_000_000);
        if key {
            self.key_at = Some(at);
        }
        let image = &p.image;
        let info = image.info();
        let timing = info.timing();
        let fact = timing.fact();
        let anchor = fact.anchor();
        let observed = fact.observed();
        let (low, point, high) = timing.bounds_ns();
        let mut payload = UUID.to_vec();
        payload.push(1);
        payload.push(u8::from(p.held));
        payload.extend(info.sequence().to_be_bytes());
        payload.extend(image.revision().to_be_bytes());
        payload.extend(image.plan().recording_id().as_bytes());
        for n in [
            fact.raw_image_ns(),
            fact.signal_ns(),
            anchor.monotonic_ns,
            ns(anchor.before, self.guard.origin)?,
            ns(anchor.after, self.guard.origin)?,
            observed.monotonic_ns,
            ns(observed.before, self.guard.origin)?,
            ns(observed.after, self.guard.origin)?,
        ] {
            payload.extend(n.to_be_bytes());
        }
        for n in [low, point, high, at] {
            payload.extend(n.to_be_bytes());
        }
        payload.extend(duration.to_be_bytes());
        payload.extend(info.color().api().to_be_bytes());
        payload.extend(info.color().data_space().to_be_bytes());
        payload.extend(image.settings().width.to_be_bytes());
        payload.extend(image.settings().height.to_be_bytes());
        self.pending.push_back(Pending {
            at,
            duration,
            key,
            payload,
        });
        Ok(key)
    }
    pub(in super::super) fn packet(
        &mut self,
        p: video_encoder::Packet,
    ) -> video_encoder::Result<video_encoder::Packet> {
        let e = self
            .pending
            .pop_front()
            .ok_or(video_encoder::Error::Timing)?;
        if p.timestamp_us != e.at || p.duration_us != e.duration || e.key && !p.key {
            return Err(video_encoder::Error::Timing);
        }
        super::super::codec::provenance::insert(p, &e.payload)
    }
    pub(in super::super) fn stop(&self, stop: &StoppedTake) -> video_encoder::Result<()> {
        let end = (stop.local_stop_ms() * 1000.).round();
        if !end.is_finite()
            || !(0. ..=MAX_TIME as f64).contains(&end)
            || self.guard.end != Some(end as u64)
        {
            return Err(video_encoder::Error::Timing);
        }
        Ok(())
    }
    pub(in super::super) fn empty(&self) -> bool {
        self.pending.is_empty()
    }
}
