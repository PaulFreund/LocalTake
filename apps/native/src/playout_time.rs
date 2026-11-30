//! Positions of the samples actually selected by the causal output filter.
//! Bounded metadata only; missing clock data never suppresses audio values.
use super::*;
impl Buffer {
    fn point(&self, position: f64) -> Option<SampleTime> {
        let mut start = 0;
        for span in &self.spans {
            if position >= start as f64 && position < (start + span.frames) as f64 {
                return span.clock.advance(position - start as f64);
            }
            start += span.frames;
        }
        None
    }
    pub(super) fn window(&self, count: usize, ratio: f64) -> Option<Window> {
        let lower = self.position.floor() as usize - HISTORY;
        let upper = (self.position + (count - 1) as f64 * ratio).floor() as usize;
        let anchor = self.point(lower as f64)?;
        let mut first = self.point(self.position - RADIUS as f64)?;
        let mut last = self.point(self.position + (count - 1) as f64 * ratio - RADIUS as f64)?;
        let mut start = 0;
        let mut received = None;
        let mut mapped = anchor.sender_time.is_some();
        for span in &self.spans {
            let end = start + span.frames;
            if end > lower && start <= upper {
                let index = start.max(lower);
                let actual = span.clock.advance((index - start) as f64)?;
                let expected = anchor.advance((index - lower) as f64)?;
                if actual.distance(expected)?.abs() > 0.000001 {
                    return None;
                }
                mapped &= match (actual.sender_time, expected.sender_time) {
                    (Some(a), Some(b)) => a.difference_us(b).is_some_and(|us| us.abs() <= 25),
                    _ => false,
                };
                received = Some(received.map_or(span.received, |previous: Instant| {
                    previous.min(span.received)
                }));
            }
            start = end;
            if start > upper {
                break;
            }
        }
        if !mapped {
            first.sender_time = None;
            last.sender_time = None;
        }
        Some(Window {
            first,
            last,
            received: received?,
        })
    }
}
