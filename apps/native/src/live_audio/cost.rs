//! Fixed worker-local debug totals, including nested encode/publication costs.
//! No shared lock, audio values, persistence, admission or pacing decisions.
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Cost {
    pub calls: u64,
    pub ns: u64,
    pub max_ns: u64,
    pub max_call: u64,
    pub first_ns: Option<u64>,
}
#[derive(Debug, Default)]
pub(super) struct Costs {
    pub filter_prepare: Cost,
    pub opus_prepare: Cost,
    pub filter_inclusive: Cost,
    pub opus: Cost,
    pub publish: Cost,
    pub opus_epoch: u64,
    pub opus_epoch_calls: u64,
    pub opus_max_epoch: u64,
    pub opus_max_epoch_call: u64,
}
impl Cost {
    pub fn add(&mut self, elapsed: Duration) {
        let ns = elapsed.as_nanos().min(u128::from(u64::MAX)) as u64;
        if self.calls == 0 {
            self.first_ns = Some(ns);
        }
        self.calls = self.calls.saturating_add(1);
        self.ns = self.ns.saturating_add(ns);
        if self.calls == 1 || ns > self.max_ns {
            self.max_ns = ns;
            self.max_call = self.calls;
        }
    }
}
impl Costs {
    pub fn next_epoch(&mut self) {
        self.opus_epoch = self.opus_epoch.saturating_add(1);
        self.opus_epoch_calls = 0;
    }
    pub fn record_opus(&mut self, elapsed: Duration) {
        let first = self.opus.calls == 0;
        let previous_max = self.opus.max_ns;
        self.opus.add(elapsed);
        self.opus_epoch_calls = self.opus_epoch_calls.saturating_add(1);
        if first || self.opus.max_ns > previous_max {
            self.opus_max_epoch = self.opus_epoch;
            self.opus_max_epoch_call = self.opus_epoch_calls;
        }
    }
}
impl Drop for Costs {
    fn drop(&mut self) {
        #[cfg(all(target_os = "android", debug_assertions))]
        super::super::android_platform::audio_diagnostic(&format!("live costs {self:?}"));
    }
}
