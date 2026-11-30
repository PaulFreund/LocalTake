//! Nominal picture scheduling from an optional, measured audio-device point.
//! Unknown clocks preserve the independent preview. No wall-clock conversion.
use super::*;
use crate::incoming_video::FrameTiming;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoPlan {
    Present(Option<i64>),
    Wait,
    Drop,
}
impl Audio {
    pub fn video_plan(&self, peer: Uuid, timing: Option<FrameTiming>) -> VideoPlan {
        let inner = self.0.inner.lock().unwrap();
        plan(&inner, peer, timing, Instant::now())
    }
}
fn plan(inner: &Inner, peer: Uuid, timing: Option<FrameTiming>, now: Instant) -> VideoPlan {
    let Some(timing) = timing else {
        return VideoPlan::Present(None);
    };
    if !timing.fresh(now) {
        return VideoPlan::Drop;
    }
    let comparable = (|| {
        let s = &inner.state;
        if !s.enabled || !s.ready || s.closed {
            return None;
        }
        let h = s.head.as_ref()?;
        if h.queued == 0
            || h.uncertainty > Duration::from_millis(10)
            || now.checked_duration_since(h.observed)? > Duration::from_millis(100)
        {
            return None;
        }
        let d = h.device.as_ref()?;
        if !d.continuous || !d.clock.fresh(now) {
            return None;
        }
        let p = d.sources.iter().find(|p| p.peer == peer)?;
        if !p.position.valid()
            || p.received > d.clock.observed
            || now.checked_duration_since(p.received)? > Duration::from_millis(600)
            || !inner
                .streams
                .get(&peer)
                .is_some_and(|s| s.id == p.stream && !s.failed)
        {
            return None;
        }
        timing.sender_time?.difference_us(p.position.sender_time?)
    })();
    match comparable {
        // A 10ms lead band avoids chasing each 20ms render quantum. Late
        // pictures are shown immediately, without increasing their delay.
        Some(us) if us > 10_000 => VideoPlan::Wait,
        value => VideoPlan::Present(value),
    }
}

#[cfg(test)]
#[path = "playback_video_tests.rs"]
mod tests;
