//! Device-provided stream position and correlated performance-counter time.
use super::{Instant, OutputPoint};
use std::time::Duration;
#[derive(Clone, Copy, Debug)]
pub struct DevicePosition {
    pub ticks: u64,
    pub frequency: u64,
    /// Already in 100-ns units, as returned by IAudioClock (not raw QPC ticks).
    pub qpc: u64,
    pub observed: Instant,
    pub uncertainty: Duration,
}
impl DevicePosition {
    pub fn frame(self) -> Option<(u64, f64)> {
        if self.frequency == 0 {
            return None;
        }
        let scaled = u128::from(self.ticks) * 48_000;
        let frame = u64::try_from(scaled / u128::from(self.frequency)).ok()?;
        let fraction = (scaled % u128::from(self.frequency)) as f64 / self.frequency as f64;
        (fraction < 1.).then_some((frame, fraction))
    }
    pub fn fresh(self, now: Instant) -> bool {
        self.qpc > 0
            && self.frame().is_some()
            && self.uncertainty <= Duration::from_millis(10)
            && now
                .checked_duration_since(self.observed)
                .is_some_and(|age| age <= Duration::from_millis(100))
    }
}
#[derive(Clone, Debug)]
pub struct DeviceHead {
    pub clock: DevicePosition,
    /// False once a possible gap/reset destroys the stream-origin relation.
    pub continuous: bool,
    pub sources: Vec<OutputPoint>,
}
#[cfg(test)]
#[path = "playback_device_tests.rs"]
mod tests;
