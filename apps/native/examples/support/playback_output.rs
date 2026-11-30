//! Paced in-memory render sink shared by room probes. Never opens an endpoint.
use super::frontend::playback::{self, Output, Signal};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Metrics {
    opens: u64,
    closes: u64,
    writes: u64,
    frames: u64,
    tone: u64,
    bad: u64,
    invalid: u64,
    amplitude: f64,
    errors: u64,
    phase: String,
    phases: BTreeMap<String, [u64; 4]>,
}
impl Metrics {
    pub fn mark(&mut self, phase: &str) -> Result<(), &'static str> {
        if phase.is_empty()
            || phase.len() > 40
            || !phase
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || self.phases.len() >= 32 && !self.phases.contains_key(phase)
        {
            return Err("invalid or excessive phase marker");
        }
        self.phase = phase.into();
        self.phases.entry(self.phase.clone()).or_default();
        Ok(())
    }
    pub fn value(&self) -> Value {
        let phases: BTreeMap<_, _> = self.phases.iter().map(|(name, n)| (name, json!({"writes":n[0],"toneWindows":n[1],"badToneWindows":n[2],"silentWindows":n[3]}))).collect();
        json!({"opens":self.opens,"closes":self.closes,"writes":self.writes,"frames":self.frames,"toneWindows":self.tone,"badToneWindows":self.bad,"invalidValues":self.invalid,"lastAmplitude":self.amplitude,"silentWindows":self.writes-self.tone-self.bad,"errors":self.errors,"phase":self.phase,"phases":phases})
    }
}
struct Synthetic {
    signal: Arc<Signal>,
    fail: Arc<AtomicBool>,
    metrics: Arc<Mutex<Metrics>>,
    due: Instant,
    submitted: u64,
    consumed: u64,
    position: Option<playback::Position>,
}
impl Output for Synthetic {
    fn capacity(&mut self) -> playback::Result<Option<usize>> {
        self.due += Duration::from_millis(20);
        if self.due.elapsed() > Duration::from_millis(80) {
            self.due = Instant::now();
        }
        std::thread::sleep(self.due.saturating_duration_since(Instant::now()));
        if self.fail.swap(false, Ordering::AcqRel) {
            self.metrics.lock().unwrap().errors += 1;
            return Err("synthetic output failure");
        }
        // Six synthetic quanta including priming; a nominal 44.1-kHz clock
        // trails the client reader by 480 client frames. No physical device.
        self.consumed = (self.consumed + 960).min(self.submitted);
        self.position = Some(playback::Position {
            device: Some(playback::DevicePosition {
                ticks: (self.consumed - 480) * 441 / 480,
                frequency: 44_100,
                qpc: self.consumed / 960 * 200_000,
                observed: Instant::now(),
                uncertainty: Duration::ZERO,
            }),
            submitted: self.submitted,
            queued: (self.submitted - self.consumed) as usize,
            observed: Instant::now(),
            uncertainty: Duration::ZERO,
        });
        Ok((!self.signal.stopped()).then_some(960))
    }
    fn write(&mut self, samples: &[f32]) -> playback::Result<()> {
        let submitted = self
            .submitted
            .checked_add(samples.len() as u64)
            .ok_or("synthetic counter overflow")?;
        let mut m = self.metrics.lock().unwrap();
        let before = (m.tone, m.bad);
        m.writes += 1;
        m.frames += samples.len() as u64;
        m.invalid += samples
            .iter()
            .filter(|v| !v.is_finite() || v.abs() > 1.)
            .count() as u64;
        if samples.iter().any(|v| v.abs() > 0.01) {
            let (mut ss, mut cc, mut sc, mut ys, mut yc) = (0., 0., 0., 0., 0.);
            for (n, value) in samples.iter().enumerate() {
                let angle = 2. * std::f64::consts::PI * 440. * n as f64 / 48000.;
                let (s, c) = angle.sin_cos();
                ss += s * s;
                cc += c * c;
                sc += s * c;
                ys += f64::from(*value) * s;
                yc += f64::from(*value) * c;
            }
            let det = ss * cc - sc * sc;
            let (a, b) = ((ys * cc - yc * sc) / det, (yc * ss - ys * sc) / det);
            let amplitude = a.hypot(b);
            let rms = (samples
                .iter()
                .enumerate()
                .map(|(n, v)| {
                    let angle = 2. * std::f64::consts::PI * 440. * n as f64 / 48000.;
                    (f64::from(*v) - a * angle.sin() - b * angle.cos()).powi(2)
                })
                .sum::<f64>()
                / samples.len() as f64)
                .sqrt();
            if amplitude > 0.06 && amplitude < 0.10 && rms < 0.004 {
                m.tone += 1;
                m.amplitude = amplitude;
            } else {
                m.bad += 1;
            }
        }
        let kind = if m.tone > before.0 {
            1
        } else if m.bad > before.1 {
            2
        } else {
            3
        };
        let phase = m.phase.clone();
        let counts = m.phases.entry(phase).or_default();
        counts[0] += 1;
        counts[kind] += 1;
        self.submitted = submitted;
        Ok(())
    }
    fn position(&self) -> Option<playback::Position> {
        self.position
    }
}
impl Drop for Synthetic {
    fn drop(&mut self) {
        self.metrics.lock().unwrap().closes += 1;
    }
}
pub fn backend(metrics: Arc<Mutex<Metrics>>, fail: Arc<AtomicBool>) -> playback::Backend {
    Arc::new(move |signal| {
        metrics.lock().unwrap().opens += 1;
        Ok(Box::new(Synthetic {
            signal,
            fail: fail.clone(),
            metrics: metrics.clone(),
            due: Instant::now(),
            submitted: 5760,
            consumed: 0,
            position: None,
        }))
    })
}
pub fn head(state: &localtake_native_core::playback::State) -> serde_json::Value {
    json!(state.head.as_ref().map(|h|json!({"clientFrame":h.frame,"queued":h.queued,"ageMs":h.observed.elapsed().as_millis(),"uncertaintyUs":h.uncertainty.as_micros(),
        "device":h.device.as_ref().map(|d|json!({"continuous":d.continuous,"ageMs":d.clock.observed.elapsed().as_millis(),"uncertaintyUs":d.clock.uncertainty.as_micros(),"lagFrames":d.clock.frame().map(|(frame,fraction)|h.frame as f64-frame as f64-fraction),
            "sources":d.sources.iter().map(|p|json!({"hasTime":p.position.sender_time.is_some(),"inputAgeMs":p.received.elapsed().as_millis(),"clientAheadUs":h.sources.iter().find(|c|c.peer==p.peer&&c.stream==p.stream).and_then(|c|c.position.sender_time.zip(p.position.sender_time)).and_then(|(c,d)|c.difference_us(d))})).collect::<Vec<_>>()})),
        "sources":h.sources.iter().map(|p|json!({"hasTime":p.position.sender_time.is_some(),"inputAgeMs":p.received.elapsed().as_millis(),
            "writtenAheadUs":state.written.iter().find(|w|w.span.peer==p.peer&&w.span.stream==p.stream).and_then(|w|w.span.last.sender_time.zip(p.position.sender_time)).and_then(|(w,p)|w.difference_us(p))
        })).collect::<Vec<_>>()})))
}
/// Small, redacted receipt: no raw NTP, CNAME, peer or stream identifiers.
pub fn written(state: &localtake_native_core::playback::State) -> serde_json::Value {
    serde_json::json!(state.written.iter().map(|w| serde_json::json!({
        "frames":w.span.frames,
        "hasTime":w.span.first.sender_time.is_some() && w.span.last.sender_time.is_some(),
        "sourceSamples":w.span.last.distance(w.span.first),
        "durationUs":w.span.last.sender_time.zip(w.span.first.sender_time).and_then(|(a,b)|a.difference_us(b)),
        "acceptedAgeMs":w.accepted.elapsed().as_millis(),
    })).collect::<Vec<_>>())
}
