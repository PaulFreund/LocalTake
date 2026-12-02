//! Correlated four-timestamp room-clock estimates. This does not measure camera,
//! microphone, codec or playout latency, and never changes the system clock.
use serde::Serialize;
use std::{collections::VecDeque, time::Instant};
use uuid::Uuid;

const MAX_PENDING: usize = 8;
const MAX_SAMPLES: usize = 120;
const MAX_RTT_MS: f64 = 5000.;
const MAX_AGE_MS: f64 = 15000.;
/// Largest accepted mapping uncertainty for a synchronized room clock.
const SYNC_BUDGET_MS: f64 = 50.;
/// Clock age after which the session re-measures in a short burst so the
/// room stays synchronized without a visible interruption.
pub(crate) const REFRESH_AGE_MS: f64 = 8000.;
const SAMPLE_WINDOW_MS: f64 = 120000.;
const MAX_TIME: f64 = 9_007_199_254_740_991.;

#[derive(Clone, Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockState {
    pub epoch: Option<String>,
    pub samples: u32,
    pub uncertainty_ms: Option<f64>,
    pub rtt_ms: Option<f64>,
    pub age_ms: Option<f64>,
    pub synchronized: bool,
}

/// Mapping to the actual current server epoch. A different coordinator epoch
/// requires new measurements; no old epoch is silently relabelled as the new one.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockMapping {
    pub id: Uuid,
    pub epoch: String,
    pub local_ms: f64,
    pub offset_ms: f64,
    pub drift: f64,
    pub uncertainty_ms: f64,
    pub samples: u64,
}
impl ClockMapping {
    #[cfg(feature = "originals")]
    pub fn original(&self) -> crate::originals::Clock {
        crate::originals::Clock {
            id: self.id,
            epoch: self.epoch.clone(),
            local_ms: self.local_ms,
            offset_ms: self.offset_ms,
            drift: self.drift,
            uncertainty_ms: self.uncertainty_ms,
            samples: self.samples,
        }
    }
}

struct Pending {
    wire: u64,
    sent: f64,
}
struct Sample {
    local: f64,
    offset: f64,
    rtt: f64,
    received: f64,
    connection: Uuid,
}

/// One monotonic local origin for an open room, retained across socket retries.
/// OS media workers must use this origin rather than inventing another clock.
pub struct SessionClock {
    origin: Instant,
    #[cfg(feature = "rtc")]
    pub(crate) sender_clock: crate::outgoing_timing::Clock,
    epoch: Option<String>,
    connected: bool,
    connection: Uuid,
    replied: bool,
    last_wire: Option<u64>,
    pending: VecDeque<Pending>,
    samples: VecDeque<Sample>,
    model: Option<ClockMapping>,
    last_reply: Option<f64>,
    min_rtt: Option<f64>,
}
impl Default for SessionClock {
    fn default() -> Self {
        Self::new()
    }
}
impl SessionClock {
    pub fn new() -> Self {
        let origin = Instant::now();
        Self {
            origin,
            #[cfg(feature = "rtc")]
            sender_clock: crate::outgoing_timing::Clock::new(origin),
            epoch: None,
            connected: false,
            connection: Uuid::new_v4(),
            replied: false,
            last_wire: None,
            pending: VecDeque::new(),
            samples: VecDeque::new(),
            model: None,
            last_reply: None,
            min_rtt: None,
        }
    }
    pub fn origin(&self) -> Instant {
        self.origin
    }
    pub fn now_ms(&self) -> f64 {
        self.origin.elapsed().as_secs_f64() * 1000.
    }
    /// Feed only the epoch of an authenticated coordinator welcome.
    pub fn welcome(&mut self, epoch: &str) -> bool {
        if epoch.is_empty() || epoch.len() > 100 || epoch.chars().any(char::is_control) {
            return false;
        }
        self.disconnected();
        if self.epoch.as_deref() != Some(epoch) {
            self.epoch = Some(epoch.into());
            self.samples.clear();
            self.model = None;
            self.last_reply = None;
            self.min_rtt = None;
        }
        self.connection = Uuid::new_v4();
        self.connected = true;
        true
    }
    pub fn disconnected(&mut self) {
        self.connected = false;
        self.replied = false;
        self.pending.clear();
    }
    /// Register a probe at a timestamp from this clock's monotonic origin.
    pub fn probe(&mut self, now: f64) -> Option<f64> {
        if !self.connected || !local_time(now) {
            return None;
        }
        self.pending
            .retain(|p| now >= p.sent && now - p.sent <= MAX_RTT_MS);
        // An integer echo avoids JSON float-roundtrip ambiguity. Keep the actual
        // high-resolution send time locally; the coordinator only echoes t1.
        let wire = now.floor() as u64;
        if self.last_wire.is_some_and(|last| wire <= last) {
            return None;
        }
        if self.pending.len() == MAX_PENDING {
            self.pending.pop_front();
        }
        self.pending.push_back(Pending { wire, sent: now });
        self.last_wire = Some(wire);
        Some(wire as f64)
    }
    /// Correlate an authenticated coordinator echo; timestamp reception before
    /// parsing or other work. Supplied local times must share `origin()`.
    pub fn accept(&mut self, t1: f64, t2: f64, t3: f64, received: f64, epoch: &str) -> bool {
        if !self.connected
            || self.epoch.as_deref() != Some(epoch)
            || !local_time(t1)
            || t1.fract() != 0.
            || ![t2, t3, received].into_iter().all(local_time)
            || t3 < t2
        {
            return false;
        }
        let Some(index) = self.pending.iter().position(|p| p.wire == t1 as u64) else {
            return false;
        };
        let sent = self.pending[index].sent;
        let rtt = received - sent - (t3 - t2);
        if received < sent || received - sent > MAX_RTT_MS || !(0.0..=MAX_RTT_MS).contains(&rtt) {
            return false;
        }
        let offset = ((t2 - sent) + (t3 - received)) / 2.;
        let local = sent + (received - sent) / 2.;
        if !offset.is_finite() {
            return false;
        }
        self.pending.remove(index);
        self.samples
            .retain(|s| received >= s.local && received - s.local <= SAMPLE_WINDOW_MS);
        if self.samples.len() == MAX_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample {
            local,
            offset,
            rtt,
            received,
            connection: self.connection,
        });
        self.fit();
        true
    }
    fn fit(&mut self) {
        let min_rtt = self
            .samples
            .iter()
            .map(|s| s.rtt)
            .fold(f64::INFINITY, f64::min);
        let selected = self
            .samples
            .iter()
            .filter(|s| s.rtt <= min_rtt + 10.)
            .collect::<Vec<_>>();
        let count = selected.len() as f64;
        let x = selected.iter().map(|s| s.local).sum::<f64>() / count;
        let y = selected.iter().map(|s| s.offset).sum::<f64>() / count;
        let denominator = selected.iter().map(|s| (s.local - x).powi(2)).sum::<f64>();
        let first = selected
            .iter()
            .map(|s| s.local)
            .fold(f64::INFINITY, f64::min);
        let last = selected
            .iter()
            .map(|s| s.local)
            .fold(f64::NEG_INFINITY, f64::max);
        let slope = if last - first >= 30000. && denominator > 0. {
            selected
                .iter()
                .map(|s| (s.local - x) * (s.offset - y))
                .sum::<f64>()
                / denominator
        } else {
            0.
        };
        let slope = if slope.abs() <= 0.001 { slope } else { 0. };
        let residual = selected
            .iter()
            .map(|s| (s.offset - (y + slope * (s.local - x))).abs())
            .fold(0., f64::max);
        let model = ClockMapping {
            id: Uuid::new_v4(),
            epoch: self.epoch.clone().unwrap(),
            // Keep the stored reference on an actually selected measurement;
            // a filtered slow reply may update neither age nor this anchor.
            local_ms: last,
            offset_ms: y + slope * (last - x),
            drift: 1. + slope,
            uncertainty_ms: min_rtt / 2. + residual,
            samples: selected.len() as u64,
        };
        // A reply confirms the calibration when it is selected, or when its own
        // error bound (half its RTT) is within the sync budget and its offset
        // agrees with the model within both bounds. On a jittery Wi-Fi path the
        // fastest replies are rare; without this the clock went stale every
        // ~15 s and the room flickered "Raumzeit wird abgeglichen" (Paul,
        // 02.12.). A truly slow or contradicting reply still freshens nothing,
        // and a reconnected socket still needs such a reply of its own.
        let confirms = |s: &Sample| {
            s.rtt <= min_rtt + 10.
                || (s.rtt / 2. <= SYNC_BUDGET_MS
                    && (s.offset - (model.offset_ms + slope * (s.local - last))).abs()
                        <= s.rtt / 2. + model.uncertainty_ms)
        };
        self.last_reply = self
            .samples
            .iter()
            .filter(|s| confirms(s))
            .map(|s| s.received)
            .max_by(f64::total_cmp);
        self.replied = self
            .samples
            .iter()
            .any(|s| s.connection == self.connection && confirms(s));
        self.model = Some(model);
        self.min_rtt = Some(min_rtt);
    }
    pub fn state(&self, now: f64) -> ClockState {
        let age = self
            .last_reply
            .filter(|last| local_time(now) && now >= *last)
            .map(|last| now - last);
        ClockState {
            epoch: self.epoch.clone(),
            samples: self.model.as_ref().map_or(0, |m| m.samples as u32),
            uncertainty_ms: self.model.as_ref().map(|m| m.uncertainty_ms),
            rtt_ms: self.min_rtt,
            age_ms: age,
            synchronized: self.connected
                && self.replied
                && age.is_some_and(|age| age <= MAX_AGE_MS)
                && self
                    .model
                    .as_ref()
                    .is_some_and(|m| m.samples >= 3 && m.uncertainty_ms <= SYNC_BUDGET_MS),
        }
    }
    /// No identity fallback when unsynchronized, stale or in another epoch.
    pub fn mapping(&self, now: f64) -> Option<ClockMapping> {
        self.state(now)
            .synchronized
            .then(|| self.model.clone())
            .flatten()
    }
    pub fn server_to_local(&self, server: f64, epoch: &str, now: f64) -> Option<f64> {
        if !local_time(server) {
            return None;
        }
        let m = self.mapping(now)?;
        if m.epoch != epoch {
            return None;
        }
        let local = m.local_ms + (server - m.local_ms - m.offset_ms) / m.drift;
        (local.is_finite() && local.abs() <= MAX_TIME).then_some(local)
    }
}
fn local_time(time: f64) -> bool {
    time.is_finite() && (0.0..=MAX_TIME).contains(&time)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn exchange(clock: &mut SessionClock, start: f64, offset: f64, slope: f64, delay: f64) {
        let wire = clock.probe(start).unwrap();
        let server = (start + delay) * (1. + slope) + offset;
        let epoch = clock.epoch.clone().unwrap();
        assert!(clock.accept(wire, server, server, start + delay * 2., &epoch));
    }
    #[test]
    fn correlated_fractional_timestamps_map_the_server_without_wire_quantization_error() {
        let mut clock = SessionClock::new();
        assert!(clock.mapping(0.).is_none());
        assert!(clock.welcome("epoch-a"));
        for now in [123.456, 273.456, 423.456] {
            exchange(&mut clock, now, 200., 0., 2.);
        }
        let state = clock.state(430.);
        assert!(state.synchronized);
        assert_eq!(state.samples, 3);
        assert!((clock.server_to_local(1200., "epoch-a", 430.).unwrap() - 1000.).abs() < 1e-8);
        assert!(clock.server_to_local(1200., "epoch-b", 430.).is_none());
        let model = clock.mapping(430.).unwrap();
        assert_eq!(model.id, clock.mapping(440.).unwrap().id);
        #[cfg(feature = "originals")]
        {
            let stored = model.original();
            assert_eq!(stored.epoch, "epoch-a");
            assert_eq!(stored.samples, 3);
        }
    }
    #[test]
    fn rejects_unsolicited_replayed_invalid_and_cross_epoch_replies_without_consuming_valid_probe()
    {
        let mut clock = SessionClock::new();
        clock.welcome("epoch-a");
        let wire = clock.probe(10.25).unwrap();
        for (t1, t2, t3, t4, epoch) in [
            (wire, 20., 20., 14., "epoch-b"),
            (wire + 1., 20., 20., 14., "epoch-a"),
            (wire, 21., 20., 14., "epoch-a"),
            (wire, f64::NAN, 20., 14., "epoch-a"),
            (wire, 20., 20., 9., "epoch-a"),
            (wire, 20., 20., 6000., "epoch-a"),
        ] {
            assert!(!clock.accept(t1, t2, t3, t4, epoch));
        }
        assert!(clock.accept(wire, 20., 20., 14., "epoch-a"));
        assert!(!clock.accept(wire, 20., 20., 14., "epoch-a"));
        assert_eq!(clock.state(14.).samples, 1);
        assert!(clock.probe(10.5).is_none());
    }
    #[test]
    fn drift_needs_a_span_and_high_rtt_outliers_do_not_steer_it() {
        let mut clock = SessionClock::new();
        clock.welcome("epoch-a");
        for now in [100., 30100., 60100.] {
            exchange(&mut clock, now, 50., 0.00005, 2.);
        }
        exchange(&mut clock, 70100., 400., 0., 40.);
        let model = clock.mapping(70200.).unwrap();
        assert_eq!(model.samples, 3);
        assert!((model.drift - 1.00005).abs() < 1e-10);
        assert!(
            (clock
                .server_to_local(80000. * 1.00005 + 50., "epoch-a", 70200.)
                .unwrap()
                - 80000.)
                .abs()
                < 1e-6
        );
    }
    #[test]
    fn reconnect_needs_a_new_correlated_reply_and_new_epoch_discards_the_old_model() {
        let mut clock = SessionClock::new();
        clock.welcome("epoch-a");
        for now in [10., 160., 310.] {
            exchange(&mut clock, now, 200., 0., 2.);
        }
        let old = clock.mapping(320.).unwrap();
        let late = clock.probe(330.).unwrap();
        clock.disconnected();
        assert!(clock.mapping(340.).is_none());
        clock.welcome("epoch-a");
        assert!(clock.mapping(340.).is_none());
        assert!(!clock.accept(late, 532., 532., 334., "epoch-a"));
        exchange(&mut clock, 350., 200., 0., 2.);
        assert!(clock.mapping(360.).is_some());
        clock.welcome("epoch-b");
        assert!(clock.mapping(360.).is_none());
        assert_eq!(clock.state(360.).samples, 0);
        for now in [400., 550., 700.] {
            exchange(&mut clock, now, 10., 0., 2.);
        }
        let new = clock.mapping(710.).unwrap();
        assert_ne!(old.id, new.id);
        assert_eq!(new.epoch, "epoch-b");
    }
    #[test]
    fn stale_inaccurate_and_large_drift_estimates_never_become_a_usable_schedule() {
        let mut clock = SessionClock::new();
        clock.welcome("epoch-a");
        for now in [10., 160., 310.] {
            exchange(&mut clock, now, 0., 0., 100.);
        }
        assert!(!clock.state(600.).synchronized);
        assert!(clock.server_to_local(1000., "epoch-a", 600.).is_none());
        let mut drifting = SessionClock::new();
        drifting.welcome("epoch-a");
        for now in [10., 30010., 60010.] {
            exchange(&mut drifting, now, 0., 0.01, 2.);
        }
        assert_eq!(drifting.model.as_ref().unwrap().drift, 1.);
        assert!(drifting.mapping(60100.).is_none());
        let mut valid = SessionClock::new();
        valid.welcome("epoch-a");
        for now in [10., 160., 310.] {
            exchange(&mut valid, now, 0., 0., 2.);
        }
        assert!(valid.mapping(320.).is_some());
        assert!(valid.mapping(15315.).is_none());
        assert!(valid.mapping(f64::NAN).is_none());
    }
    #[test]
    fn slow_outliers_cannot_freshen_old_measurements_or_rearm_a_reconnected_socket() {
        let mut clock = SessionClock::new();
        clock.welcome("epoch-a");
        for now in [10., 160., 310.] {
            exchange(&mut clock, now, 200., 0., 2.);
        }
        assert!(clock.mapping(320.).is_some());
        clock.disconnected();
        clock.welcome("epoch-a");
        exchange(&mut clock, 400., 200., 0., 100.);
        assert!(clock.mapping(610.).is_none());
        exchange(&mut clock, 700., 200., 0., 2.);
        assert!(clock.mapping(710.).is_some());
        exchange(&mut clock, 20000., 200., 0., 100.);
        assert!(clock.mapping(20210.).is_none());
        assert!(clock.state(20210.).age_ms.unwrap() > MAX_AGE_MS);
    }
    #[test]
    fn consistent_jittery_replies_keep_the_clock_synchronized_but_contradicting_ones_do_not() {
        let mut clock = SessionClock::new();
        clock.welcome("epoch-a");
        for now in [10., 160., 310.] {
            exchange(&mut clock, now, 200., 0., 2.);
        }
        let model = clock.mapping(320.).unwrap();
        // Wi-Fi jitter: 60 ms RTT replies that agree with the model keep it
        // fresh without moving its anchor or offset.
        for now in [10000., 20000., 30000.] {
            exchange(&mut clock, now, 200., 0., 30.);
        }
        let kept = clock.mapping(30100.).unwrap();
        assert_eq!((kept.local_ms, kept.offset_ms), (model.local_ms, model.offset_ms));
        // A reply that contradicts the model by more than both bounds cannot.
        exchange(&mut clock, 40000., 400., 0., 30.);
        assert!(clock.mapping(46100.).is_none());
        // Neither can a reconnected socket be rearmed by such a reply.
        clock.disconnected();
        clock.welcome("epoch-a");
        exchange(&mut clock, 46200., 400., 0., 30.);
        assert!(clock.mapping(46300.).is_none());
        exchange(&mut clock, 46400., 200., 0., 30.);
        assert!(clock.mapping(46500.).is_some());
    }
    #[test]
    fn stored_clock_reference_keeps_the_selected_probe_when_a_later_reply_is_excluded() {
        let mut clock = SessionClock::new();
        clock.welcome("epoch-a");
        for now in [10., 160., 310.] {
            exchange(&mut clock, now, 200., 0., 2.);
        }
        let before = clock.mapping(320.).unwrap();
        assert_eq!(before.local_ms, 312.);
        exchange(&mut clock, 4000., 200., 0., 500.);
        let after = clock.mapping(5001.).unwrap();
        assert_eq!(after.local_ms, before.local_ms);
        assert_eq!(after.offset_ms, 200.);
        assert_eq!(clock.server_to_local(6200., "epoch-a", 5001.), Some(6000.));
    }
    #[test]
    fn pending_samples_and_old_history_are_bounded() {
        let mut clock = SessionClock::new();
        clock.welcome("epoch-a");
        for now in 0..200 {
            clock.probe(now as f64 * 2.);
        }
        assert_eq!(clock.pending.len(), MAX_PENDING);
        clock.probe(6000.);
        assert_eq!(clock.pending.len(), 1);
        for now in 0..200 {
            exchange(&mut clock, 10000. + now as f64 * 150., 30., 0., 2.);
        }
        assert_eq!(clock.samples.len(), MAX_SAMPLES);
        exchange(&mut clock, 200000., 30., 0., 2.);
        assert_eq!(clock.samples.len(), 1);
        assert!(clock.mapping(200010.).is_none());
    }
}
