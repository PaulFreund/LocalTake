//! Keep exact acquisition facts separate from explicit presentation intervals.
use super::*;
use crate::macos_screen::stream::{Info, Plan};
use std::time::Instant;
struct Pending {
    at: u64,
    duration: u32,
    payload: Vec<u8>,
}
pub(in crate::video_worker) struct Mux {
    config: Config,
    token: Uuid,
    origin: Instant,
    pending: VecDeque<Pending>,
    previous: Option<Info>,
    previous_image: Weak<OriginalCopy>,
    plan: Option<Plan>,
    end: Option<u64>,
}
impl Mux {
    pub(in crate::video_worker) fn new(config: Config, prepared: &PreparedTake) -> Self {
        Self {
            config,
            token: prepared.token(),
            origin: prepared.origin(),
            pending: VecDeque::new(),
            previous: None,
            previous_image: Weak::new(),
            plan: None,
            end: None,
        }
    }
    pub(in crate::video_worker) fn accept(
        &mut self,
        at: u64,
        duration: u32,
        picture: &Picture,
    ) -> video_encoder::Result<()> {
        let image = &picture.image;
        let info = image.info();
        if image.settings() != self.config.settings
            || image.revision() != self.config.revision
            || image.take() != self.token
            || image.origin() != self.origin
            || at < info.presentation_us()
            || picture.held != (at > info.presentation_us())
            || picture.held
                && (duration > 500_000 || !self.previous_image.ptr_eq(&Arc::downgrade(image)))
            || !(1..=1_000_000).contains(&duration)
            || at
                .checked_add(u64::from(duration))
                .is_none_or(|n| n > 9_007_199_254_740_991)
            || self.end.is_some_and(|end| end != at)
            || self.plan.is_some_and(|p| p != image.plan())
            || self
                .previous
                .as_ref()
                .map_or(picture.held || info.sequence() != 1, |p| {
                    if picture.held {
                        p.sequence() != info.sequence()
                    } else {
                        p.sequence().checked_add(1) != Some(info.sequence())
                            || info.follows(p).is_err()
                    }
                })
        {
            return Err(video_encoder::Error::Timing);
        }
        if self.pending.len() >= video_encoder::MAX_PENDING {
            return Err(video_encoder::Error::Limit);
        }
        let meta = info.meta();
        let stamp = info.timing();
        let relation = stamp.relation();
        let mut payload = UUID.to_vec();
        payload.push(2);
        for t in [
            meta.pts,
            meta.duration,
            relation.source_anchor,
            relation.host_anchor,
        ] {
            payload.extend(t.value.to_be_bytes());
            payload.extend(t.scale.to_be_bytes());
            payload.extend(t.flags.to_be_bytes());
            payload.extend(t.epoch.to_be_bytes());
        }
        payload.extend(relation.rate.to_bits().to_be_bytes());
        let (low, high) = stamp.local_bounds_ns();
        payload.extend(low.to_be_bytes());
        payload.extend(high.to_be_bytes());
        payload.extend(info.sequence().to_be_bytes());
        payload.push(u8::from(meta.display_time.is_some()));
        payload.extend(meta.display_time.unwrap_or(0).to_be_bytes());
        payload.extend(image.revision().to_be_bytes());
        payload.extend(at.to_be_bytes());
        payload.extend(duration.to_be_bytes());
        let plan = image.plan();
        payload.extend((plan.width as u32).to_be_bytes());
        payload.extend((plan.height as u32).to_be_bytes());
        payload.extend(plan.fps.to_be_bytes());
        payload.push(u8::from(plan.cursor));
        // Raw source is sRGB; output color/chroma are qualified independently.
        payload.push(1);
        // v2 appends the presentation kind; preceding raw facts retain offsets.
        payload.push(u8::from(picture.held));
        self.pending.push_back(Pending {
            at,
            duration,
            payload,
        });
        self.previous = Some(info.clone());
        self.previous_image = Arc::downgrade(image);
        self.plan = Some(plan);
        self.end = Some(at + u64::from(duration));
        Ok(())
    }
    pub(in crate::video_worker) fn packet(
        &mut self,
        packet: video_encoder::Packet,
    ) -> video_encoder::Result<video_encoder::Packet> {
        let p = self
            .pending
            .pop_front()
            .ok_or(video_encoder::Error::Timing)?;
        if packet.timestamp_us != p.at || packet.duration_us != p.duration {
            return Err(video_encoder::Error::Timing);
        }
        super::super::codec::provenance::insert(packet, &p.payload)
    }
    pub(in crate::video_worker) fn stop(&self, stop: &StoppedTake) -> video_encoder::Result<()> {
        let us = (stop.local_stop_ms() * 1000.).round();
        if !us.is_finite()
            || !(0. ..=9_007_199_254_740_991.).contains(&us)
            || self.end != Some(us as u64)
        {
            return Err(video_encoder::Error::Timing);
        }
        Ok(())
    }
    pub(in crate::video_worker) fn empty(&self) -> bool {
        self.pending.is_empty()
    }
}
