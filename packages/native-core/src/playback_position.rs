//! A measured application-buffer read position. No DAC clock or extrapolation.
use super::*;
use std::time::Duration;
impl OutputSpan {
    pub fn valid(&self) -> bool {
        if self.frames == 0 || self.frames > 9600 {
            return false;
        }
        let Some(distance) = self.last.distance(self.first) else {
            return false;
        };
        let count = (self.frames - 1) as f64;
        if distance < count * 0.999 - 0.001 || distance > count * 1.001 + 0.001 {
            return false;
        }
        match (self.first.sender_time, self.last.sender_time) {
            (Some(first), Some(last)) => last
                .difference_us(first)
                .is_some_and(|us| (us as f64 - distance / 48_000.0 * 1_000_000.0).abs() <= 25.0),
            (None, None) => true,
            _ => false,
        }
    }
}
#[derive(Clone, Debug)]
pub struct OutputPoint {
    pub peer: Uuid,
    pub stream: Uuid,
    pub position: crate::media_clock::SampleTime,
    pub received: Instant,
}
#[derive(Clone, Debug)]
pub struct OutputHead {
    pub frame: u64,
    pub queued: usize,
    pub observed: Instant,
    pub uncertainty: Duration,
    pub sources: Vec<OutputPoint>,
    pub device: Option<DeviceHead>,
}
impl Audio {
    /// Diagnostic: per peer, how long before the last output observation the
    /// audio then consumed by the output was captured (sender wall clock via
    /// RTCP). Includes sender, network, jitter buffer and app output buffer;
    /// excludes device latency after the read head. Needs synced clocks.
    pub fn audible_delays_us(&self) -> Vec<(Uuid, i64)> {
        let Some(head) = self.0.inner.lock().unwrap().state.head.clone() else {
            return Vec::new();
        };
        let Some(now_unix) = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_micros()).ok())
        else {
            return Vec::new();
        };
        let Some(observed_unix) = Instant::now()
            .checked_duration_since(head.observed)
            .and_then(|age| i64::try_from(age.as_micros()).ok())
            .map(|age| now_unix - age)
        else {
            return Vec::new();
        };
        head.sources
            .iter()
            .filter_map(|p| {
                let sent = p.position.sender_time?.unix_micros()?;
                Some((p.peer, observed_unix - sent))
            })
            .collect()
    }
    /// The output owner publishes an observation of its existing buffer. It
    /// must never relabel the latest write as the currently consumed sample.
    pub fn head(&self, revision: u64, head: Option<OutputHead>) {
        let mut inner = self.0.inner.lock().unwrap();
        let now = Instant::now();
        if !inner.state.enabled
            || !inner.state.ready
            || inner.state.closed
            || inner.state.revision != revision
        {
            return;
        }
        inner.state.head = None;
        let Some(mut head) = head else {
            return;
        };
        if head.queued > 9600
            || head.sources.len() > PEERS
            || head.uncertainty > Duration::from_millis(10)
            || now
                .checked_duration_since(head.observed)
                .is_none_or(|age| age > Duration::from_millis(100))
        {
            return;
        }
        let mut seen = Vec::with_capacity(PEERS);
        let queued = head.queued;
        head.sources.retain(|p| {
            if queued == 0
                || !p.position.valid()
                || seen.contains(&p.peer)
                || p.received > head.observed
                || now
                    .checked_duration_since(p.received)
                    .is_none_or(|age| age > Duration::from_millis(400))
                || !inner
                    .streams
                    .get(&p.peer)
                    .is_some_and(|s| s.id == p.stream && !s.failed)
            {
                return false;
            }
            seen.push(p.peer);
            true
        });
        if let Some(device) = &mut head.device {
            if !device.clock.fresh(now) || device.sources.len() > PEERS {
                head.device = None;
            } else {
                if head.queued == 0
                    || device.clock.frame().is_some_and(|(frame, fraction)| {
                        frame > head.frame
                            || frame == head.frame && fraction > 0.
                            || head.frame.saturating_sub(frame) > 9600
                    })
                {
                    device.continuous = false;
                }
                seen.clear();
                device.sources.retain(|p| {
                    if !device.continuous
                        || !p.position.valid()
                        || seen.contains(&p.peer)
                        || p.received > device.clock.observed
                        || now
                            .checked_duration_since(p.received)
                            .is_none_or(|age| age > Duration::from_millis(600))
                        || !inner
                            .streams
                            .get(&p.peer)
                            .is_some_and(|s| s.id == p.stream && !s.failed)
                    {
                        return false;
                    }
                    seen.push(p.peer);
                    true
                });
            }
        }
        inner.state.head = Some(head);
    }
}
