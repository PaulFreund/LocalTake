//! Debug-only, bounded metadata for a writer stalled behind admitted audio.
//! No samples, source/room/path identifiers, persistence, or admission decisions.
use super::WritePhase;
use localtake_native_core::originals::CommitStage;
use std::time::Instant;

#[derive(Clone, Copy, Default)]
pub(super) struct Cost {
    pub calls: u64,
    pub total_us: u64,
    pub max_us: u64,
}
#[derive(Clone, Copy, Default)]
pub(super) struct Counters {
    admitted: u64,
    dequeued: u64,
    peak_blocks: usize,
    peak_bytes: usize,
    max_wait_us: u64,
    active: Option<(WritePhase, Instant)>,
    costs: [Cost; 3],
    // Cumulative durations to the three durable publication callbacks. These
    // are nested portions of Seal, not disjoint fsync syscall measurements.
    progress_us: [u64; 3],
    progress_calls: [u64; 3],
}
#[derive(Clone, Copy)]
pub(super) struct Snapshot {
    pub admitted: u64,
    pub dequeued: u64,
    pub blocks: usize,
    pub bytes: usize,
    pub peak_blocks: usize,
    pub peak_bytes: usize,
    pub max_wait_us: u64,
    pub active: &'static str,
    pub active_us: u64,
    pub costs: [Cost; 3],
    pub progress_us: [u64; 3],
    pub progress_calls: [u64; 3],
}
fn micros(start: Instant, now: Instant) -> u64 {
    now.saturating_duration_since(start)
        .as_micros()
        .min(u128::from(u64::MAX)) as u64
}
impl WritePhase {
    fn index(self) -> usize {
        match self {
            Self::Open => 0,
            Self::Samples => 1,
            Self::Seal => 2,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Samples => "samples",
            Self::Seal => "seal",
        }
    }
}
impl Counters {
    pub fn admit(&mut self, frames: usize, blocks: usize, bytes: usize) {
        self.admitted = self.admitted.saturating_add(frames as u64);
        self.peak_blocks = self.peak_blocks.max(blocks);
        self.peak_bytes = self.peak_bytes.max(bytes);
    }
    pub fn dequeue(&mut self, frames: usize, queued_at: Instant, now: Instant) {
        self.dequeued = self.dequeued.saturating_add(frames as u64);
        self.max_wait_us = self.max_wait_us.max(micros(queued_at, now));
    }
    pub fn begin(&mut self, phase: WritePhase, now: Instant) {
        self.active = Some((phase, now));
    }
    pub fn end(&mut self, now: Instant) {
        if let Some((phase, start)) = self.active.take() {
            let elapsed = micros(start, now);
            let cost = &mut self.costs[phase.index()];
            cost.calls = cost.calls.saturating_add(1);
            cost.total_us = cost.total_us.saturating_add(elapsed);
            cost.max_us = cost.max_us.max(elapsed);
        }
    }
    pub fn progress(&mut self, stage: CommitStage, now: Instant) {
        if let Some((WritePhase::Seal, start)) = self.active {
            let index = match stage {
                CommitStage::MediaSynced => 0,
                CommitStage::MediaPublished => 1,
                CommitStage::ReceiptPublished => 2,
            };
            self.progress_us[index] = self.progress_us[index].saturating_add(micros(start, now));
            self.progress_calls[index] = self.progress_calls[index].saturating_add(1);
        }
    }
    pub fn snapshot(&self, blocks: usize, bytes: usize, now: Instant) -> Snapshot {
        let (active, active_us) = self
            .active
            .map(|(phase, start)| (phase.name(), micros(start, now)))
            .unwrap_or(("idle", 0));
        Snapshot {
            admitted: self.admitted,
            dequeued: self.dequeued,
            blocks,
            bytes,
            peak_blocks: self.peak_blocks,
            peak_bytes: self.peak_bytes,
            max_wait_us: self.max_wait_us,
            active,
            active_us,
            costs: self.costs,
            progress_us: self.progress_us,
            progress_calls: self.progress_calls,
        }
    }
}
impl std::fmt::Display for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "admitted={} dequeued={} queueBlocks={} queueBytes={} peakBlocks={} peakBytes={} maxWaitUs={} active={} activeUs={}",
            self.admitted,
            self.dequeued,
            self.blocks,
            self.bytes,
            self.peak_blocks,
            self.peak_bytes,
            self.max_wait_us,
            self.active,
            self.active_us,
        )?;
        for (name, cost) in ["open", "samples", "seal"].iter().zip(self.costs) {
            write!(
                f,
                " {name}Calls={} {name}Us={} {name}MaxUs={}",
                cost.calls, cost.total_us, cost.max_us
            )?;
        }
        for (index, name) in ["mediaSynced", "mediaPublished", "receiptPublished"]
            .iter()
            .enumerate()
        {
            write!(
                f,
                " {name}Calls={} {name}CumulativeUs={}",
                self.progress_calls[index], self.progress_us[index]
            )?;
        }
        Ok(())
    }
}
pub(super) fn log(event: &str, snapshot: &Snapshot) {
    #[cfg(target_os = "android")]
    super::super::android_platform::audio_diagnostic(&format!("writer event={event} {snapshot}"));
    #[cfg(not(target_os = "android"))]
    let _ = (event, snapshot);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn elapsed_phases_and_nested_commit_checkpoints_remain_separate() {
        let t = Instant::now();
        let at = |us| t + Duration::from_micros(us);
        let mut counters = Counters::default();
        counters.admit(1024, 1, 8192);
        counters.dequeue(1024, t, at(100));
        counters.begin(WritePhase::Open, at(100));
        counters.end(at(300));
        counters.begin(WritePhase::Samples, at(300));
        counters.end(at(350));
        counters.begin(WritePhase::Seal, at(350));
        counters.progress(CommitStage::MediaSynced, at(1350));
        counters.progress(CommitStage::MediaPublished, at(2350));
        counters.progress(CommitStage::ReceiptPublished, at(3350));
        let pending = counters.snapshot(0, 0, at(4350));
        assert_eq!((pending.active, pending.active_us), ("seal", 4000));
        assert_eq!(pending.costs[2].calls, 0, "still in progress");
        counters.end(at(5350));
        // Another seal has no callback until it reaches that actual stage.
        counters.begin(WritePhase::Seal, at(6000));
        counters.end(at(7000));
        let snapshot = counters.snapshot(0, 0, at(7000));
        assert_eq!((snapshot.admitted, snapshot.dequeued), (1024, 1024));
        assert_eq!((snapshot.peak_blocks, snapshot.peak_bytes), (1, 8192));
        assert_eq!(snapshot.max_wait_us, 100);
        assert_eq!((snapshot.active, snapshot.active_us), ("idle", 0));
        assert_eq!(
            (snapshot.costs[0].calls, snapshot.costs[0].total_us),
            (1, 200)
        );
        assert_eq!(
            (snapshot.costs[1].calls, snapshot.costs[1].total_us),
            (1, 50)
        );
        assert_eq!(
            (
                snapshot.costs[2].calls,
                snapshot.costs[2].total_us,
                snapshot.costs[2].max_us
            ),
            (2, 6000, 5000)
        );
        assert_eq!(snapshot.progress_calls, [1, 1, 1]);
        assert_eq!(snapshot.progress_us, [1000, 2000, 3000]);
        let line = snapshot.to_string();
        assert!(line.contains("sealCalls=2 sealUs=6000 sealMaxUs=5000"));
        assert!(line.contains("receiptPublishedCalls=1 receiptPublishedCumulativeUs=3000"));
    }
}
