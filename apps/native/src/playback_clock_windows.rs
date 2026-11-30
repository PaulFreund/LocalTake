//! One bounded IAudioClock read on the render-owner COM thread. No retries.
use super::{DevicePosition, Instant};
use ::windows::{
    Win32::{
        Media::Audio::{IAudioClient, IAudioClock},
        System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
    },
    core::{HRESULT, Interface},
};
use std::time::Duration;
pub(super) struct Clock {
    clock: IAudioClock,
    frequency: u64,
    qpc_frequency: u64,
}
impl Clock {
    pub(super) fn open(client: &IAudioClient) -> Option<Self> {
        let clock: IAudioClock = unsafe { client.GetService() }.ok()?;
        Self::from_clock(clock)
    }
    fn from_clock(clock: IAudioClock) -> Option<Self> {
        let frequency = unsafe { clock.GetFrequency() }.ok()?;
        let mut qpc = 0;
        unsafe { QueryPerformanceFrequency(&mut qpc) }.ok()?;
        if frequency == 0 || qpc <= 0 {
            return None;
        }
        Some(Self {
            clock,
            frequency,
            qpc_frequency: qpc as u64,
        })
    }
    pub(super) fn read(&self) -> Option<DevicePosition> {
        let before = Instant::now();
        let (mut ticks, mut qpc, mut current) = (0, 0, 0);
        // Preserve S_FALSE: the generated Result<()> wrapper would lose it.
        let hr = unsafe {
            (Interface::vtable(&self.clock).GetPosition)(
                Interface::as_raw(&self.clock),
                &mut ticks,
                &mut qpc,
            )
        };
        unsafe { QueryPerformanceCounter(&mut current) }.ok()?;
        let after = Instant::now();
        if hr != HRESULT(0) || current < 0 {
            return None;
        }
        correlated(
            ticks,
            self.frequency,
            qpc,
            current as u64,
            self.qpc_frequency,
            before,
            after,
        )
    }
}
fn correlated(
    ticks: u64,
    frequency: u64,
    qpc: u64,
    current: u64,
    qpc_frequency: u64,
    before: Instant,
    after: Instant,
) -> Option<DevicePosition> {
    if qpc_frequency == 0 {
        return None;
    }
    let current =
        u64::try_from(u128::from(current) * 10_000_000 / u128::from(qpc_frequency)).ok()?;
    let age = current.checked_sub(qpc)?;
    if age > 1_000_000 {
        return None;
    }
    let observed = after.checked_sub(Duration::from_nanos(age * 100))?;
    let p = DevicePosition {
        ticks,
        frequency,
        qpc,
        observed,
        uncertainty: after.checked_duration_since(before)?,
    };
    p.fresh(after).then_some(p)
}
#[cfg(test)]
#[path = "playback_clock_windows_tests.rs"]
mod tests;
