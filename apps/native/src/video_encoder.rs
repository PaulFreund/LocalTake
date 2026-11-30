//! Bounded encoded-video boundary for native adapters. No capture device, file
//! or network is opened here. Windows COM objects never leave their owner thread.
use std::collections::VecDeque;
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android", test))]
#[path = "video_encoder/provenance.rs"]
pub(crate) mod provenance;

#[cfg(target_os = "android")]
pub(crate) mod android;
#[cfg(any(target_os = "android", test))]
#[path = "video_encoder/android_planes.rs"]
mod android_planes;
#[cfg(any(target_os = "macos", target_os = "ios", test))]
#[path = "video_encoder/macos.rs"]
pub(crate) mod macos;
#[cfg(any(
    windows,
    target_os = "macos",
    target_os = "ios",
    target_os = "android",
    test
))]
#[path = "video_encoder/screen_sps.rs"]
mod screen_sps;
#[cfg(windows)]
#[path = "video_encoder/windows.rs"]
pub(crate) mod windows;

#[cfg(target_os = "android")]
pub(crate) use android::Encoder;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) use macos::native::Encoder;
#[cfg(windows)]
pub(crate) use windows::Encoder;

/// Capture Android's exact Activity when needed before spawning an owner.
/// Codec creation and destruction stay exclusively on that owner's thread.
#[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
#[derive(Clone)]
pub(crate) struct Factory {
    #[cfg(target_os = "android")]
    app: slint::android::AndroidApp,
}
#[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
impl Factory {
    pub(crate) fn current() -> Result<Self> {
        Ok(Self {
            #[cfg(target_os = "android")]
            app: super::android_platform::activity().ok_or(Error::State)?,
        })
    }
    pub(crate) fn create(&self, settings: Settings) -> Result<Encoder> {
        #[cfg(any(windows, target_os = "macos", target_os = "ios"))]
        return Encoder::new(settings);
        #[cfg(target_os = "android")]
        return Encoder::new(self.app.clone(), settings);
    }
    pub(crate) fn create_live(&self, settings: Settings) -> Result<Encoder> {
        #[cfg(windows)]
        return Encoder::new(settings);
        // Constrained Baseline for the room (VideoToolbox's Baseline is refused).
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        return Encoder::new_live(settings);
        #[cfg(target_os = "android")]
        return Encoder::new_live(self.app.clone(), settings);
    }
    #[cfg(any(windows, target_os = "android"))]
    pub(crate) fn create_screen_sdr(&self, settings: Settings) -> Result<Encoder> {
        #[cfg(windows)]
        return Encoder::new_screen_sdr(settings);
        #[cfg(target_os = "android")]
        return Encoder::new_screen_sdr(self.app.clone(), settings);
    }
    #[cfg(any(windows, target_os = "android"))]
    pub(crate) fn create_screen_live_sdr(&self, settings: Settings) -> Result<Encoder> {
        #[cfg(windows)]
        return Encoder::new_screen_live_srgb(settings);
        #[cfg(target_os = "android")]
        return Encoder::new_screen_live_sdr(self.app.clone(), settings);
    }
}

pub(crate) const MAX_PACKET: usize = 16 * 1024 * 1024;
pub(crate) const MAX_PENDING: usize = 16;
const MAX_TIME: u64 = 9_007_199_254_740_991;
pub(crate) type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Input,
    Limit,
    State,
    Bitstream,
    Timing,
    Sink,
    AndroidProfile {
        width: u32,
        height: u32,
        fps: u32,
        bitrate: u32,
    },
    Platform(&'static str, i32),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input => {
                f.write_str("Videoformat oder NV12-Bild ungültig oder nicht unterstützt.")
            }
            Self::Limit => {
                f.write_str("Videopuffer oder Encoderfortschritt überschreitet das Budget.")
            }
            Self::State => {
                f.write_str("Videoencoder ist beendet, fehlgeschlagen oder nicht bereit.")
            }
            Self::Bitstream => f.write_str("H.264-Konfiguration oder Datenstrom nicht bestätigt."),
            Self::Timing => f.write_str("Encoderbild fehlt oder seine Zeitbasis stimmt nicht."),
            Self::Sink => f.write_str("Kodiertes Bild konnte nicht übernommen werden."),
            Self::AndroidProfile {
                width,
                height,
                fps,
                bitrate,
            } => write!(
                f,
                "Android unterstützt das gewählte H.264-Baseline-Profil nicht ({width}×{height}, {fps} Bilder/s, {bitrate} bit/s). Andere Aufnahmequalität wählen."
            ),
            Self::Platform(step, code) => {
                write!(f, "{step} fehlgeschlagen (0x{:08X}).", *code as u32)
            }
        }
    }
}
impl std::error::Error for Error {}

/// Tightly packed, progressive NV12 up to UHD/60 in either orientation.
/// These are admission limits, not a claim that every OS codec supports them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Settings {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rate_num: u32,
    pub(crate) rate_den: u32,
    pub(crate) bitrate: u32,
}
impl Settings {
    pub(crate) fn frame_bytes(self) -> Result<usize> {
        // A quarter-turn may exchange the axes without increasing the pixel
        // budget: the long edge stays <=3840 and the short edge <=2160.
        if !(16..=3840).contains(&self.width.max(self.height))
            || !(16..=2160).contains(&self.width.min(self.height))
            || self.width % 2 != 0
            || self.height % 2 != 0
            || self.rate_num == 0
            || !(1..=1001).contains(&self.rate_den)
            || self.rate_num < self.rate_den
            || u64::from(self.rate_num) > 60 * u64::from(self.rate_den)
            || !(100_000..=100_000_000).contains(&self.bitrate)
        {
            return Err(Error::Input);
        }
        Ok(self.width as usize * self.height as usize * 3 / 2)
    }
}

pub(crate) struct Packet {
    pub(crate) timestamp_us: u64,
    pub(crate) duration_us: u32,
    pub(crate) key: bool,
    pub(crate) bytes: Vec<u8>,
}

/// The existing muxer accepts one SPS/PPS and four-byte AVC NAL lengths.
/// Never guess whether an input is AVC or Annex B and never replace an active
/// configuration silently. A changed SPS/PPS needs a new encoder/track epoch.
pub(crate) struct Config {
    sps: Vec<u8>,
    pps: Vec<u8>,
    avcc: Vec<u8>,
}
impl Config {
    pub(crate) fn from_annex_b(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 65536 {
            return Err(Error::Limit);
        }
        let mut sps = None;
        let mut pps = None;
        for nal in nals(bytes)? {
            match nal[0] & 31 {
                7 if sps.is_none() && nal.len() >= 4 => sps = Some(nal),
                8 if pps.is_none() => pps = Some(nal),
                _ => return Err(Error::Bitstream),
            }
        }
        let (sps, pps) = (sps.ok_or(Error::Bitstream)?, pps.ok_or(Error::Bitstream)?);
        if sps[1] != 66 || sps.len() > 65535 || pps.len() > 65535 {
            return Err(Error::Bitstream);
        }
        let mut avcc = vec![1, sps[1], sps[2], sps[3], 0xff, 0xe1];
        avcc.extend((sps.len() as u16).to_be_bytes());
        avcc.extend(sps);
        avcc.push(1);
        avcc.extend((pps.len() as u16).to_be_bytes());
        avcc.extend(pps);
        if avcc.len() > 65536 {
            return Err(Error::Limit);
        }
        Ok(Self {
            sps: sps.to_vec(),
            pps: pps.to_vec(),
            avcc,
        })
    }
    pub(crate) fn description(&self) -> &[u8] {
        &self.avcc
    }
    /// Strict source-derived Screen color/chroma admission. No SPS rewriting;
    /// MediaFormat hints alone are not proof of the actual encoded contract.
    #[cfg(any(target_os = "android", test))]
    fn confirm_screen(&self, settings: Settings) -> Result<()> {
        screen_sps::confirm(&self.sps, settings)
    }
    #[cfg(any(windows, target_os = "android", test))]
    fn signal_screen(&mut self, settings: Settings) -> Result<()> {
        let sps = screen_sps::signal(&self.sps, settings)?;
        // Android's controlled NV12 planes carry the same known conversion.
        // Missing VUI may be signaled; contradictory facts already fail signal.
        // Confirm the advertised SPS before using it, retaining raw SPS for
        // matching/stripping the encoder's unchanged packets.
        #[cfg(target_os = "android")]
        screen_sps::confirm(&sps, settings)?;
        self.screen_description(&sps)
    }
    /// New live pixels were actually converted to sRGB before encoding. This
    /// never relabels an existing BT.709 recording or changes raw codec headers.
    #[cfg(any(windows, test))]
    fn signal_screen_srgb(&mut self, settings: Settings) -> Result<()> {
        let sps = screen_sps::signal_srgb(&self.sps, settings)?;
        screen_sps::confirm_srgb(&sps, settings)?;
        self.screen_description(&sps)
    }
    #[cfg(any(windows, target_os = "android", test))]
    fn screen_description(&mut self, sps: &[u8]) -> Result<()> {
        let mut avcc = self.avcc[..6].to_vec();
        avcc.extend((sps.len() as u16).to_be_bytes());
        avcc.extend_from_slice(sps);
        avcc.push(1);
        avcc.extend((self.pps.len() as u16).to_be_bytes());
        avcc.extend_from_slice(&self.pps);
        if avcc.len() > 65536 {
            return Err(Error::Limit);
        }
        self.avcc = avcc;
        Ok(())
    }
    pub(crate) fn packet(&self, bytes: &[u8]) -> Result<(Vec<u8>, bool)> {
        let mut output = Vec::with_capacity(bytes.len().min(MAX_PACKET));
        let (mut idr, mut vcl) = (false, false);
        for nal in nals(bytes)? {
            match nal[0] & 31 {
                7 if nal == self.sps => continue,
                8 if nal == self.pps => continue,
                1 => vcl = true,
                5 => {
                    vcl = true;
                    idr = true;
                }
                6 | 9 | 10 | 11 | 12 => {}
                _ => return Err(Error::Bitstream),
            }
            if output
                .len()
                .checked_add(4 + nal.len())
                .is_none_or(|n| n > MAX_PACKET)
            {
                return Err(Error::Limit);
            }
            output.extend((nal.len() as u32).to_be_bytes());
            output.extend(nal);
        }
        if !vcl {
            return Err(Error::Bitstream);
        }
        Ok((output, idr))
    }
}

pub(crate) fn nals(bytes: &[u8]) -> Result<Vec<&[u8]>> {
    if bytes.is_empty() || bytes.len() > MAX_PACKET {
        return Err(Error::Limit);
    }
    let mut boundaries = Vec::new();
    let mut at = 0;
    while at + 2 < bytes.len() {
        let size = if bytes.get(at..at + 4) == Some(&[0, 0, 0, 1]) {
            4
        } else if bytes[at..at + 3] == [0, 0, 1] {
            3
        } else {
            at += 1;
            continue;
        };
        if boundaries.len() == 256 {
            return Err(Error::Limit);
        }
        boundaries.push((at, at + size));
        at += size;
    }
    let first = boundaries.first().ok_or(Error::Bitstream)?.0;
    if bytes[..first].iter().any(|b| *b != 0) {
        return Err(Error::Bitstream);
    }
    let mut result = Vec::with_capacity(boundaries.len());
    for (i, &(_, begin)) in boundaries.iter().enumerate() {
        let mut end = boundaries.get(i + 1).map_or(bytes.len(), |b| b.0);
        while end > begin && bytes[end - 1] == 0 {
            end -= 1;
        }
        let nal = &bytes[begin..end];
        if nal.is_empty() || nal[0] & 0x80 != 0 || nal[0] & 31 == 0 {
            return Err(Error::Bitstream);
        }
        result.push(nal);
    }
    Ok(result)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Time {
    pub(crate) timestamp_us: u64,
    pub(crate) duration_us: u32,
}
#[derive(Default)]
pub(crate) struct Timeline {
    pending: VecDeque<Time>,
    end: Option<u64>,
    outputs: u64,
}
impl Timeline {
    pub(crate) fn check(&self, time: Time) -> Result<()> {
        if time.duration_us == 0
            || time.duration_us > 1_000_000
            || time.timestamp_us > MAX_TIME
            || time
                .timestamp_us
                .checked_add(u64::from(time.duration_us))
                .is_none_or(|n| n > MAX_TIME)
            || self.end.is_some_and(|end| end != time.timestamp_us)
        {
            return Err(Error::Timing);
        }
        if self.pending.len() >= MAX_PENDING {
            return Err(Error::Limit);
        }
        Ok(())
    }
    pub(crate) fn accepted(&mut self, time: Time) -> Result<()> {
        self.check(time)?;
        self.end = Some(time.timestamp_us + u64::from(time.duration_us));
        self.pending.push_back(time);
        Ok(())
    }
    pub(crate) fn output(
        &mut self,
        timestamp_hns: i64,
        duration_hns: i64,
        key: bool,
    ) -> Result<Time> {
        let time = *self.pending.front().ok_or(Error::Timing)?;
        if timestamp_hns < 0
            || timestamp_hns as u64 != time.timestamp_us * 10
            || duration_hns <= 0
            || duration_hns as u64 != u64::from(time.duration_us) * 10
            || self.outputs == 0 && !key
        {
            return Err(Error::Timing);
        }
        self.pending.pop_front();
        self.outputs += 1;
        Ok(time)
    }
    pub(crate) fn empty(&self) -> bool {
        self.pending.is_empty()
    }
    /// MediaCodec returns PTS, not duration. Match the exact queued PTS and
    /// retain its admitted duration; never infer duration from callback time.
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn output_us(&mut self, timestamp_us: i64, key: bool) -> Result<Time> {
        let time = *self.pending.front().ok_or(Error::Timing)?;
        if timestamp_us < 0 || timestamp_us as u64 != time.timestamp_us || self.outputs == 0 && !key
        {
            return Err(Error::Timing);
        }
        self.pending.pop_front();
        self.outputs += 1;
        Ok(time)
    }
}

#[cfg(test)]
#[path = "video_encoder/portrait_tests.rs"]
mod portrait_tests;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn android_profile_rejection_reaches_screen_room_with_requested_values() {
        use crate::android_screen_frame::room;
        for (width, height, bitrate) in [(1280, 720, 20_000_000), (720, 1280, 50_000_000)] {
            let error = Error::AndroidProfile {
                width,
                height,
                fps: 30,
                bitrate,
            };
            let displayed =
                room::Error::Writer(crate::video_worker::Error::Encoder(error)).to_string();
            assert_eq!(
                displayed,
                format!(
                    "Android unterstützt das gewählte H.264-Baseline-Profil nicht ({width}×{height}, 30 Bilder/s, {bitrate} bit/s). Andere Aufnahmequalität wählen."
                )
            );
        }
        let operational = room::Error::Writer(crate::video_worker::Error::Encoder(
            Error::Platform("Android-Encoder-JNI", -1),
        ))
        .to_string();
        assert_eq!(
            operational,
            "Android-Encoder-JNI fehlgeschlagen (0xFFFFFFFF)."
        );
    }
    fn header() -> Vec<u8> {
        vec![0, 0, 0, 1, 0x67, 66, 0, 31, 0x80, 0, 0, 1, 0x68, 0xce, 0x80]
    }
    #[test]
    fn annex_b_configuration_and_access_units_become_muxer_avc() {
        let config = Config::from_annex_b(&header()).unwrap();
        assert_eq!(
            config.description(),
            &[
                1, 66, 0, 31, 255, 225, 0, 5, 0x67, 66, 0, 31, 0x80, 1, 0, 3, 0x68, 0xce, 0x80
            ]
        );
        let mut packet = header();
        packet.extend([0, 0, 0, 1, 0x65, 0x80, 0, 0, 0]);
        let (bytes, key) = config.packet(&packet).unwrap();
        assert!(key);
        assert_eq!(bytes, [0, 0, 0, 2, 0x65, 0x80]);
        assert_eq!(
            config.packet(&[0, 0, 1, 0x41, 0x80]).unwrap(),
            (vec![0, 0, 0, 2, 0x41, 0x80], false)
        );
    }
    #[test]
    fn rejects_ambiguous_truncated_changed_and_excessive_bitstreams() {
        let config = Config::from_annex_b(&header()).unwrap();
        for value in [
            vec![],
            vec![1, 2, 3],
            vec![0, 0, 1],
            vec![0, 0, 1, 0, 0, 0, 1, 0x65],
            vec![0, 0, 1, 0xe5, 0x80],
            vec![0, 0, 1, 0x74, 0x80],
            vec![0, 0, 0, 2, 0x65, 0x80],
        ] {
            assert!(config.packet(&value).is_err());
        }
        let mut changed = header();
        changed[7] = 32;
        changed.extend([0, 0, 1, 0x65, 0x80]);
        assert!(config.packet(&changed).is_err());
        let mut duplicate = header();
        duplicate.extend(header());
        assert!(Config::from_annex_b(&duplicate).is_err());
        assert!(config.packet(&[0, 0, 1, 0x06, 0x80]).is_err());
        let too_many = [0, 0, 1, 0x41, 0x80].repeat(257);
        assert!(config.packet(&too_many).is_err());
        assert!(config.packet(&vec![1; MAX_PACKET + 1]).is_err());
        for len in 0..header().len() {
            if len < 13 {
                assert!(Config::from_annex_b(&header()[..len]).is_err());
            }
        }
    }
    #[test]
    fn source_times_survive_vfr_and_reject_reordering_drops_or_false_drain() {
        let mut timeline = Timeline::default();
        let (a, b) = (
            Time {
                timestamp_us: 5_000_000,
                duration_us: 16667,
            },
            Time {
                timestamp_us: 5_016_667,
                duration_us: 50000,
            },
        );
        timeline.accepted(a).unwrap();
        timeline.accepted(b).unwrap();
        assert_eq!(
            timeline.output(50_166_670, 500000, true),
            Err(Error::Timing)
        );
        assert_eq!(
            timeline.output(50_000_000, 166660, true),
            Err(Error::Timing)
        );
        assert_eq!(
            timeline.output(50_000_000, 166670, false),
            Err(Error::Timing)
        );
        assert_eq!(timeline.output(50_000_000, 166670, true), Ok(a));
        assert!(!timeline.empty());
        assert_eq!(timeline.output(50_166_670, 500000, false), Ok(b));
        assert!(timeline.empty());
        assert!(timeline.output(50_166_670, 500000, false).is_err());
        assert!(
            timeline
                .accepted(Time {
                    timestamp_us: 5_100_000,
                    duration_us: 1
                })
                .is_err()
        );
        let mut held = Timeline::default();
        for i in 0..MAX_PENDING {
            held.accepted(Time {
                timestamp_us: i as u64,
                duration_us: 1,
            })
            .unwrap();
        }
        assert_eq!(
            held.check(Time {
                timestamp_us: MAX_PENDING as u64,
                duration_us: 1
            }),
            Err(Error::Limit)
        );
    }
    #[test]
    fn nv12_admission_checks_sizes_rates_and_overflow() {
        let valid = Settings {
            width: 3840,
            height: 2160,
            rate_num: 60000,
            rate_den: 1001,
            bitrate: 40_000_000,
        };
        assert_eq!(valid.frame_bytes().unwrap(), 12_441_600);
        for invalid in [
            Settings {
                width: 3839,
                ..valid
            },
            Settings {
                height: 2162,
                ..valid
            },
            Settings {
                rate_den: 0,
                ..valid
            },
            Settings {
                rate_num: u32::MAX,
                ..valid
            },
            Settings {
                bitrate: 0,
                ..valid
            },
        ] {
            assert!(invalid.frame_bytes().is_err());
        }
        let mut timeline = Timeline::default();
        assert!(
            timeline
                .accepted(Time {
                    timestamp_us: MAX_TIME,
                    duration_us: 1
                })
                .is_err()
        );
    }
    #[test]
    fn android_pts_matches_exact_inputs_and_preserves_variable_durations() {
        let mut timeline = Timeline::default();
        let a = Time {
            timestamp_us: 9_000_000_000_001,
            duration_us: 16667,
        };
        let b = Time {
            timestamp_us: a.timestamp_us + 16667,
            duration_us: 50000,
        };
        timeline.accepted(a).unwrap();
        timeline.accepted(b).unwrap();
        for (pts, key) in [
            (-1, true),
            (b.timestamp_us as i64, true),
            (a.timestamp_us as i64, false),
        ] {
            assert_eq!(timeline.output_us(pts, key), Err(Error::Timing));
        }
        assert_eq!(timeline.output_us(a.timestamp_us as i64, true), Ok(a));
        assert_eq!(
            timeline.output_us(a.timestamp_us as i64, true),
            Err(Error::Timing)
        );
        assert_eq!(timeline.output_us(b.timestamp_us as i64, false), Ok(b));
        assert!(timeline.empty());
        assert_eq!(
            timeline.output_us(b.timestamp_us as i64, false),
            Err(Error::Timing)
        );
    }
}
