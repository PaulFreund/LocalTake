//! Live diagnostics include the app version, coordinator round trip, send rate
//! and reception from every peer. The session keeps device names in its local
//! snapshot and sends source types and measurements to the coordinator.
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtt_ms: Option<f64>,
    /// Live camera bits actually encoded and sent over the last window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_kbps: Option<u64>,
    /// System wall clock minus the room clock (ms). Two reports' difference
    /// is the two machines' clock difference; the host removes it from
    /// picture delays measured against the sender's wall clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_offset_ms: Option<f64>,
    #[serde(default)]
    pub peers: Vec<Reception>,
}

impl Diagnostics {
    pub(crate) fn for_room(mut self) -> Self {
        self.mic = self.mic.map(|_| "Mikrofon".into());
        self.camera = self.camera.map(|_| "Kamera".into());
        self.output = self.output.map(|_| "Audioausgabe".into());
        self
    }
}

/// What one participant receives from one peer over the last sample window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reception {
    pub id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_kbps: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_fps: Option<f64>,
    /// Lost packets in percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_loss: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_kbps: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_loss: Option<f64>,
    /// Picture delay from capture to display against the sender's wall
    /// clock; negative when the receiver's clock is behind (host corrects).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<i64>,
}

/// Another participant's latest report, as relayed to this host.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerDiagnostics {
    pub id: Uuid,
    pub diagnostics: Diagnostics,
    #[serde(skip)]
    pub received: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Video,
    Audio,
}

#[derive(Default)]
struct Counter {
    last_seq: Option<u16>,
    expected: u64,
    received: u64,
    bytes: u64,
    frames: u64,
    at: Option<Instant>,
}
impl Counter {
    fn packet(&mut self, seq: u16, bytes: usize, marker: bool, now: Instant) {
        match self.last_seq {
            None => {
                self.last_seq = Some(seq);
                self.expected += 1;
            }
            Some(last) => {
                // Forward steps count as expected packets; a reordered or
                // duplicated packet only counts as received.
                let step = seq.wrapping_sub(last) as i16;
                if step > 0 {
                    self.expected += step as u64;
                    self.last_seq = Some(seq);
                }
            }
        }
        self.received += 1;
        self.bytes += bytes as u64;
        if marker {
            self.frames += 1;
        }
        self.at = Some(now);
    }
}

#[derive(Default)]
struct Window {
    counter: Counter,
    from: Option<Instant>,
}

#[derive(Default)]
pub(crate) struct Counters {
    windows: HashMap<(Uuid, Kind), Window>,
    video: HashMap<Uuid, (i64, Instant)>,
}
impl Counters {
    pub(crate) fn packet(&mut self, peer: Uuid, kind: Kind, seq: u16, bytes: usize, marker: bool, now: Instant) {
        let window = self.windows.entry((peer, kind)).or_default();
        window.from.get_or_insert(now);
        window.counter.packet(seq, bytes, marker, now);
    }
    fn picture(&mut self, peer: Uuid, delay_ms: i64, now: Instant) {
        self.video.insert(peer, (delay_ms, now));
    }
    /// Rates since the previous sample; restarts every window. Peers silent
    /// for longer than `stale` are dropped.
    pub(crate) fn sample(&mut self, now: Instant, stale: Duration) -> Vec<Reception> {
        self.windows
            .retain(|_, w| w.counter.at.is_some_and(|at| now.saturating_duration_since(at) < stale));
        self.video
            .retain(|_, (_, at)| now.saturating_duration_since(*at) < stale);
        let mut out: HashMap<Uuid, Reception> = HashMap::new();
        for ((peer, kind), window) in &mut self.windows {
            let seconds = window
                .from
                .map_or(0.0, |from| now.saturating_duration_since(from).as_secs_f64());
            let c = std::mem::take(&mut window.counter);
            window.counter.last_seq = c.last_seq;
            window.counter.at = c.at;
            window.from = Some(now);
            if seconds < 0.2 {
                continue;
            }
            let kbps = (c.bytes as f64 * 8.0 / seconds / 1000.0).round() as u64;
            let loss = if c.expected > 0 {
                (c.expected.saturating_sub(c.received) as f64 * 100.0 / c.expected as f64 * 10.0).round() / 10.0
            } else {
                0.0
            };
            let row = out.entry(*peer).or_insert_with(|| Reception {
                id: *peer,
                ..Reception::default()
            });
            match kind {
                Kind::Video => {
                    row.video_kbps = Some(kbps);
                    row.video_loss = Some(loss);
                    row.video_fps = Some((c.frames as f64 / seconds * 10.0).round() / 10.0);
                }
                Kind::Audio => {
                    row.audio_kbps = Some(kbps);
                    row.audio_loss = Some(loss);
                }
            }
        }
        for (peer, (delay, _)) in &self.video {
            out.entry(*peer)
                .or_insert_with(|| Reception {
                    id: *peer,
                    ..Reception::default()
                })
                .delay_ms = Some(*delay);
        }
        let mut rows: Vec<_> = out.into_values().collect();
        rows.sort_by_key(|r| r.id);
        rows.truncate(16);
        rows
    }
}

#[derive(Default)]
struct Encoded {
    bytes: u64,
    from: Option<Instant>,
}
static ENCODED: LazyLock<Mutex<Encoded>> = LazyLock::new(Mutex::default);
/// The live camera encoder published one picture of this size.
#[cfg_attr(not(feature = "rtc"), allow(dead_code))]
pub(crate) fn encoded(bytes: usize) {
    let mut e = ENCODED.lock().unwrap_or_else(|e| e.into_inner());
    e.from.get_or_insert_with(Instant::now);
    e.bytes += bytes as u64;
}
/// Encoded kbps since the previous call; None without pictures.
fn encoded_kbps(now: Instant) -> Option<u64> {
    let mut e = ENCODED.lock().unwrap_or_else(|e| e.into_inner());
    let from = e.from?;
    let seconds = now.saturating_duration_since(from).as_secs_f64();
    if seconds < 0.2 {
        return None;
    }
    let kbps = (e.bytes as f64 * 8.0 / seconds / 1000.0).round() as u64;
    *e = Encoded {
        bytes: 0,
        from: Some(now),
    };
    // A stopped camera leaves one empty window, then reports nothing.
    if kbps == 0 {
        e.from = None;
    }
    Some(kbps)
}

#[derive(Default)]
struct Local {
    mic: Option<String>,
    camera: Option<String>,
    output: Option<String>,
    version: Option<String>,
    platform: Option<String>,
}

static COUNTERS: LazyLock<Mutex<Counters>> = LazyLock::new(Mutex::default);
static LOCAL: LazyLock<Mutex<Local>> = LazyLock::new(Mutex::default);

fn label(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    (!value.is_empty()).then(|| value.chars().filter(|c| !c.is_control()).take(120).collect())
}

/// The live microphone and camera this participant uses now (None: none).
pub fn set_inputs(mic: Option<&str>, camera: Option<&str>) {
    let mut local = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
    local.mic = label(mic);
    local.camera = label(camera);
}
/// The chosen sound output (None: system default).
pub fn set_output(output: Option<&str>) {
    LOCAL.lock().unwrap_or_else(|e| e.into_inner()).output = label(output);
}
pub fn set_app(version: &str, platform: &str) {
    let mut local = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
    local.version = label(Some(version)).map(|v| v.chars().take(40).collect());
    local.platform = label(Some(platform)).map(|v| v.chars().take(20).collect());
}
/// The video view reports each new peer picture's capture-to-display delay.
pub fn received_picture(peer: Uuid, delay_ms: i64) {
    COUNTERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .picture(peer, delay_ms, Instant::now());
}
#[cfg_attr(not(feature = "rtc"), allow(dead_code))]
pub(crate) fn packet(peer: Uuid, kind: Kind, seq: u16, bytes: usize, marker: bool) {
    COUNTERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .packet(peer, kind, seq, bytes, marker, Instant::now());
}
/// This participant's current report.
#[cfg_attr(not(feature = "rtc"), allow(dead_code))]
pub(crate) fn sample(rtt_ms: Option<f64>, wall_offset_ms: Option<f64>) -> Diagnostics {
    let send_kbps = encoded_kbps(Instant::now());
    let peers = COUNTERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .sample(Instant::now(), Duration::from_secs(10));
    let local = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
    Diagnostics {
        mic: local.mic.clone(),
        camera: local.camera.clone(),
        output: local.output.clone(),
        version: local.version.clone(),
        platform: local.platform.clone(),
        rtt_ms: rtt_ms.map(|r| (r * 10.0).round() / 10.0),
        send_kbps,
        wall_offset_ms: wall_offset_ms.map(|w| w.round()),
        peers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_reports_rates_loss_and_frames_per_window() {
        let mut c = Counters::default();
        let peer = Uuid::new_v4();
        let t0 = Instant::now();
        // 100 video packets with seq 0..110 skipping every 11th (10 lost),
        // 30 frame ends, 1000 bytes each, across one second.
        let mut sent = 0;
        for seq in 0u16..110 {
            if seq % 11 == 5 {
                continue;
            }
            c.packet(peer, Kind::Video, seq, 1000, sent % 3 == 0 && sent < 90, t0);
            sent += 1;
        }
        c.packet(peer, Kind::Audio, 65535, 100, false, t0);
        c.packet(peer, Kind::Audio, 0, 100, false, t0); // wraps forward
        c.packet(peer, Kind::Audio, 65535, 100, false, t0); // reordered/duplicate
        c.picture(peer, 85, t0);
        let rows = c.sample(t0 + Duration::from_secs(1), Duration::from_secs(10));
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.video_kbps, Some(800));
        assert_eq!(row.video_fps, Some(30.0));
        assert_eq!(row.video_loss, Some(9.1));
        assert_eq!(row.audio_loss, Some(0.0));
        assert_eq!(row.audio_kbps, Some(2));
        assert_eq!(row.delay_ms, Some(85));
        // The next window continues the sequence without counting old loss.
        c.packet(peer, Kind::Video, 110, 500, true, t0 + Duration::from_secs(1));
        c.packet(peer, Kind::Video, 112, 500, true, t0 + Duration::from_secs(1));
        let rows = c.sample(t0 + Duration::from_secs(2), Duration::from_secs(10));
        assert_eq!(rows[0].video_loss, Some(33.3));
        assert_eq!(rows[0].video_fps, Some(2.0));
        // Silent peers disappear.
        assert!(c.sample(t0 + Duration::from_secs(30), Duration::from_secs(10)).is_empty());
    }
    #[test]
    fn report_serializes_compactly_and_labels_are_clean() {
        assert_eq!(label(Some("  Mic\u{7}  ")), Some("Mic".into()));
        assert_eq!(label(Some("   ")), None);
        let report = Diagnostics {
            mic: Some("USB".into()),
            peers: vec![Reception {
                id: Uuid::nil(),
                video_kbps: Some(1),
                ..Reception::default()
            }],
            ..Diagnostics::default()
        };
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(
            value,
            serde_json::json!({"mic": "USB", "peers": [{"id": Uuid::nil(), "videoKbps": 1}]})
        );
        let back: Diagnostics = serde_json::from_value(value).unwrap();
        assert_eq!(back, report);
    }
}
