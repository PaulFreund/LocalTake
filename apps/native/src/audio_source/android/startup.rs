//! Fixed Android-debug startup marks, emitted once on the input owner at exit.
//! Elapsed wall time includes scheduling; it does not change capture decisions.
use std::time::Instant;

#[derive(Debug, Default)]
pub(super) struct Phases {
    pub opened: Option<u64>,
    pub prepared: Option<u64>,
    pub commanded: Option<u64>,
    pub scheduled: Option<u64>,
    pub validated: Option<u64>,
    pub correlated: Option<u64>,
    pub fed: Option<u64>,
    pub requesting: Option<u64>,
    pub requested: Option<u64>,
    pub started: Option<u64>,
    pub stamped: Option<u64>,
    pub running: Option<u64>,
    pub buffered: Option<u64>,
    pub reading: Option<u64>,
    pub read: Option<u64>,
}
pub(super) struct Trace {
    origin: Instant,
    recording: bool,
    pub phases: Phases,
}
impl Trace {
    pub fn new(recording: bool) -> Self {
        Self {
            origin: Instant::now(),
            recording,
            phases: Phases::default(),
        }
    }
    pub fn mark(&mut self, field: impl FnOnce(&mut Phases) -> &mut Option<u64>) {
        let ns = self.origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        *field(&mut self.phases) = Some(ns);
    }
}
impl Drop for Trace {
    fn drop(&mut self) {
        super::android_platform::audio_diagnostic(&format!(
            "source startup recording={} total_ns={} phases={:?}",
            self.recording,
            self.origin.elapsed().as_nanos(),
            self.phases
        ));
    }
}
