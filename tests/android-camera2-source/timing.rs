//! Fixture-only bounded wall/thread-CPU timings, serialized after source join.
use crate::client::android_platform;
use crate::client::android_camera_clock::{admission, Clock, Key};
use jni::objects::JValue;
use slint::android::AndroidApp;
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
pub(crate) struct BindingBench {
    pub(crate) rows: Vec<[u64; 7]>,
    pub(crate) producer_stopped: bool,
    pub(crate) metadata_matched: bool,
    pub(crate) error: Option<super::super::Error>,
}
#[repr(C)]
struct CpuTimespec {
    seconds: std::ffi::c_long,
    nanos: std::ffi::c_long,
}
unsafe extern "C" {
    fn clock_gettime(clock: i32, value: *mut CpuTimespec) -> i32;
}
pub(crate) fn thread_cpu_nanos() -> super::super::Result<u64> {
    // Pinned NDK64 time_t/long timespec; CLOCK_THREAD_CPUTIME_ID=3.
    if std::mem::size_of::<CpuTimespec>() != 16 {
        return Err(super::super::Error::Input);
    }
    let mut value = CpuTimespec {
        seconds: 0,
        nanos: 0,
    };
    // SAFETY: exact writable platform timespec, no pointers retained by libc.
    if unsafe { clock_gettime(3, &mut value) } != 0
        || value.seconds < 0
        || !(0..1_000_000_000).contains(&value.nanos)
    {
        return Err(super::super::Error::Input);
    }
    (value.seconds as u64)
        .checked_mul(1_000_000_000)
        .and_then(|v| v.checked_add(value.nanos as u64))
        .ok_or(super::super::Error::Input)
}

/// CPU reads nest inside the wall span. MAX denotes a missing/nonmonotonic
/// CPU reading, never zero/fabricated success. No absolute clock comparison.
pub(crate) struct Meter {
    wall: Instant,
    cpu: Option<u64>,
}
impl Meter {
    pub(crate) fn new() -> Self {
        let wall = Instant::now();
        Self {
            wall,
            cpu: thread_cpu_nanos().ok(),
        }
    }
    pub(crate) fn finish(&self) -> (u64, u64) {
        let cpu = thread_cpu_nanos().ok();
        let wall = nanos(self.wall.elapsed());
        let cpu = self
            .cpu
            .zip(cpu)
            .and_then(|(a, b)| b.checked_sub(a))
            .unwrap_or(u64::MAX);
        (wall, cpu)
    }
    fn elapsed(&self) -> Duration {
        self.wall.elapsed()
    }
}

pub(crate) struct Boundary {
    values: Cell<[u64; 10]>,
    tick: Cell<Instant>,
}
impl Boundary {
    pub(crate) fn new() -> Self {
        Self {
            values: Cell::new([0; 10]),
            tick: Cell::new(Instant::now()),
        }
    }
    pub(crate) fn reset(&self) {
        self.values.set([0; 10]);
        self.tick.set(Instant::now());
    }
    pub(crate) fn mark(&self, column: usize) {
        let now = Instant::now();
        let mut row = self.values.get();
        row[column] = nanos(now.duration_since(self.tick.get()));
        self.values.set(row);
        self.tick.set(now);
    }
    pub(crate) fn span(&self, column: usize, before: Instant) {
        let mut row = self.values.get();
        row[column] = nanos(before.elapsed());
        self.values.set(row);
    }
    pub(crate) fn snapshot(&self) -> [u64; 10] {
        self.values.get()
    }
}

struct Sample {
    began: Meter,
    last: Meter,
    values: [u64; 13],
    cpu: [u64; 6],
}
pub(crate) struct Trace {
    began: Meter,
    copied_at: Meter,
    format_at: Meter,
    active: Option<Sample>,
    rows: Vec<[u64; 13]>,
    cpu_rows: Vec<[u64; 6]>,
    boundaries: Vec<[u64; 10]>,
    benchmark: Option<BindingBench>,
    attempts: u64,
    opened_ns: u64,
    opened_cpu: u64,
    prepared_ns: u64,
    prepared_cpu: u64,
    format_ns: u64,
    format_cpu: u64,
    joined_ns: u64,
    clock_failure: Option<admission::Failure>,
}
fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}
impl Trace {
    pub(crate) fn new() -> Self {
        Self {
            began: Meter::new(),
            copied_at: Meter::new(),
            format_at: Meter::new(),
            active: None,
            rows: Vec::with_capacity(32),
            cpu_rows: Vec::with_capacity(32),
            boundaries: Vec::with_capacity(32),
            benchmark: None,
            attempts: 0,
            opened_ns: 0,
            opened_cpu: 0,
            prepared_ns: 0,
            prepared_cpu: 0,
            format_ns: 0,
            format_cpu: 0,
            joined_ns: 0,
            clock_failure: None,
        }
    }
    pub(crate) fn opened(&mut self) {
        (self.opened_ns, self.opened_cpu) = self.began.finish();
    }
    pub(crate) fn prepared(&mut self) {
        (self.prepared_ns, self.prepared_cpu) = self.began.finish();
    }
    pub(crate) fn format_started(&mut self) {
        self.format_at = Meter::new();
    }
    pub(crate) fn format_prepared(&mut self) {
        (self.format_ns, self.format_cpu) = self.format_at.finish();
    }
    pub(crate) fn begin(&mut self) {
        self.end();
        self.attempts += 1;
        self.active = Some(Sample {
            began: Meter::new(),
            last: Meter::new(),
            values: [0; 13],
            cpu: [0; 6],
        });
    }
    pub(crate) fn copy_started(&mut self) {
        self.copied_at = Meter::new();
    }
    pub(crate) fn copied(&mut self, at_us: u64, packing_ns: u64, data_space: i32, route: u64) {
        if let Some(s) = &mut self.active {
            s.values[1] = at_us;
            s.values[2] = packing_ns;
            (s.values[3], s.cpu[0]) = self.copied_at.finish();
            s.values[11] = u64::from(data_space as u32);
            s.values[12] = route;
        }
    }
    pub(crate) fn boundary(&mut self, values: [u64; 10]) {
        if self.boundaries.len() < 32 {
            self.boundaries.push(values);
        }
    }
    pub(crate) fn clock_failure(&mut self, before: admission::State, clock: &Clock, key: Key) {
        if self.clock_failure.is_none() {
            self.clock_failure = admission::Failure::capture(before, clock, key);
        }
    }
    pub(crate) fn benchmark(&mut self, value: Option<BindingBench>) {
        self.benchmark = value;
    }
    pub(crate) fn received(&mut self, sequence: u64) {
        if let Some(s) = &mut self.active {
            s.values[0] = sequence;
            (s.values[4], s.cpu[1]) = s.began.finish();
            s.last = Meter::new();
            s.values[10] = 1;
        }
    }
    fn mark(&mut self, column: usize, stage: u64) {
        if let Some(s) = &mut self.active {
            (s.values[column], s.cpu[column - 3]) = s.last.finish();
            s.last = Meter::new();
            s.values[10] = stage;
        }
    }
    pub(crate) fn colored(&mut self) {
        self.mark(5, 2);
    }
    pub(crate) fn rotated(&mut self) {
        self.mark(6, 3);
    }
    pub(crate) fn delivered(&mut self) {
        self.mark(7, 4);
        self.end();
    }
    pub(crate) fn end(&mut self) {
        if let Some(mut s) = self.active.take() {
            (s.values[8], s.cpu[5]) = s.began.finish();
            s.values[9] = self.attempts;
            if self.rows.len() < 32 {
                self.rows.push(s.values);
                self.cpu_rows.push(s.cpu);
            }
        }
    }
    pub(crate) fn joined(&mut self, elapsed: Duration) {
        self.joined_ns = nanos(elapsed);
    }
    pub(crate) fn publish(&self, app: &AndroidApp) -> bool {
        let clock_failure = self.clock_failure.as_ref().map_or_else(|| "null".into(), |f| f.json());
        let cpu_rows = &self.cpu_rows;
        let (opened_cpu, prepared_cpu, format_ns, format_cpu) = (
            self.opened_cpu,
            self.prepared_cpu,
            self.format_ns,
            self.format_cpu,
        );
        let cpu_valid = [opened_cpu, prepared_cpu, format_cpu]
            .into_iter()
            .chain(cpu_rows.iter().flatten().copied())
            .all(|v| v != u64::MAX);
        let benchmark=self.benchmark.as_ref().map(|b|format!("{{\"scope\":\"same actual packet after producer stop; guest native-thread CPU, not physical throughput\",\"capacity\":4,\"iterationsPerPathPerRound\":8,\"producerStopped\":{},\"metadataMatched\":{},\"complete\":{},\"error\":{},\"columns\":\"round,first(checked0,cached1),iterations,checkedWallNs,cachedWallNs,checkedCpuNs,cachedCpuNs\",\"rows\":{:?}}}",b.producer_stopped,b.metadata_matched,b.error.is_none()&&b.rows.len()==4,super::quote(&format!("{:?}",b.error)),b.rows)).unwrap_or_else(||"null".into());
        let mut text = format!(
            "{{\"capacity\":32,\"attempts\":{},\"truncated\":{},\"openReturnNs\":{},\"preparedAfterNs\":{},\"joinNs\":{},\"totalNs\":{},\"clock\":\"Rust Instant duration; not absolute Java/sensor time\",\"columns\":\"sequence,atUs,javaPackingNs,ownedCloneNs,acquireAndReleaseNs,colorNs,rotateNs,deliverObserverNs,iterationNs,attempt,lastCompletedStage(acquired1,color2,rotate3,deliver4),dataSpace,route(direct0,CameraJfifSrgb1)\",\"rows\":{:?},\"cpuClock\":\"CLOCK_THREAD_CPUTIME_ID on source worker; MAX invalid; includes measurement overhead\",\"cpuClockValid\":{cpu_valid},\"cpuColumns\":\"ownedCloneNs,acquireAndReleaseNs,colorNs,rotateNs,deliverObserverNs,iterationNs\",\"cpuRows\":{cpu_rows:?},\"openCpuNs\":{opened_cpu},\"preparedCpuNs\":{prepared_cpu},\"formatPreparationWallNs\":{format_ns},\"formatPreparationCpuNs\":{format_cpu},\"boundaryColumns\":\"callEntryNs,pollNs,primitiveFieldsNs,bufferFieldNs,bufferValidationNs,consumerClosureNs,releaseNs,callExitNs,clockReadNs,clockProjectNs\",\"boundaryRows\":{:?},\"bindingBenchmark\":{benchmark}}}",
            self.attempts,
            self.attempts > self.rows.len() as u64,
            self.opened_ns,
            self.prepared_ns,
            self.joined_ns,
            nanos(self.began.elapsed()),
            self.rows,
            self.boundaries
        );
        // Existing timings stay unchanged; only one bounded state is appended.
        text.pop();
        text.push_str(",\"clockFailureSnapshotCapacity\":1,\"clockFailureSnapshot\":");
        text.push_str(&clock_failure);
        text.push('}');
        android_platform::call_on(app, |e, a| {
            let s = e.new_string(text)?;
            e.call_method(
                a,
                "localTakeCamera2Trace",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&s)],
            )?;
            Ok(())
        })
        .is_some()
    }
}
