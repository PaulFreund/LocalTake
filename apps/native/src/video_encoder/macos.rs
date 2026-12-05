//! Narrow VideoToolbox adapter. No source, permission, file or transport opens
//! here. One submitted frame completes before the owner admits the next one.
use super::{Config, Error, MAX_PACKET, Packet, Result, Settings, Time, Timeline};
use crossbeam_channel::{Receiver, Sender, bounded};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicI32, Ordering},
};

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "macos/ffi.rs"]
pub(crate) mod ffi;
#[cfg(any(target_os = "ios", test))]
#[path = "macos/hardware_keys.rs"]
mod hardware_keys;
#[cfg(any(target_os = "ios", test))]
#[path = "macos/ios_screen.rs"]
pub(crate) mod ios_screen;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "macos/native.rs"]
pub(crate) mod native;
#[cfg(any(target_os = "macos", test))]
#[path = "macos/screen.rs"]
pub(crate) mod screen;
#[cfg(test)]
#[path = "macos/tests.rs"]
mod tests;

/// CMTime uses exact rational values. Reject rounded, indefinite and other
/// epochs rather than manufacturing microsecond timestamps or durations.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MediaTime {
    value: i64,
    scale: i32,
    flags: u32,
    epoch: i64,
}
impl MediaTime {
    pub(crate) fn from_hns(value: i64) -> Self {
        Self {
            value,
            scale: 10_000_000,
            flags: 1,
            epoch: 0,
        }
    }
    pub(crate) fn hns(self) -> Result<i64> {
        if self.flags != 1 || self.epoch != 0 || self.scale <= 0 || self.value < 0 {
            return Err(Error::Timing);
        }
        let n = i128::from(self.value) * 10_000_000;
        if n % i128::from(self.scale) != 0 {
            return Err(Error::Timing);
        }
        i64::try_from(n / i128::from(self.scale)).map_err(|_| Error::Timing)
    }
    fn from_us(value: u64) -> Self {
        Self {
            value: value as i64,
            scale: 1_000_000,
            flags: 1,
            epoch: 0,
        }
    }
    fn us(self) -> Result<u64> {
        if self.flags != 1 || self.epoch != 0 || self.scale <= 0 || self.value < 0 {
            return Err(Error::Timing);
        }
        let n = i128::from(self.value) * 1_000_000;
        if n % i128::from(self.scale) != 0 {
            return Err(Error::Timing);
        }
        u64::try_from(n / i128::from(self.scale))
            .ok()
            .filter(|n| *n <= super::MAX_TIME)
            .ok_or(Error::Timing)
    }
}

/// Per-frame block-owned delivery. An old block retains only its old channel;
/// it never borrows the encoder, frame, sink or any later generation's state.
pub(crate) struct Delivery<T> {
    tx: Sender<T>,
    seen: AtomicBool,
    closed: AtomicBool,
    fault: AtomicI32,
}
pub(crate) struct Returned<T> {
    state: Arc<Delivery<T>>,
    rx: Receiver<T>,
}
pub(crate) fn delivery<T>() -> (Arc<Delivery<T>>, Returned<T>) {
    let (tx, rx) = bounded(1);
    let state = Arc::new(Delivery {
        tx,
        seen: AtomicBool::new(false),
        closed: AtomicBool::new(false),
        fault: AtomicI32::new(0),
    });
    (state.clone(), Returned { state, rx })
}
impl<T> Delivery<T> {
    pub(crate) fn complete(&self, status: i32, flags: u32, retain: impl FnOnce() -> Result<T>) {
        if self.closed.load(Ordering::Acquire) {
            return;
        }
        if self
            .seen
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            self.fault.store(1, Ordering::Release);
            return;
        }
        if status != 0 {
            self.fault.store(status, Ordering::Release);
            return;
        }
        // Only the documented Asynchronous bit is allowed; dropped or unknown
        // flags cannot be reported as an accepted encoded picture.
        if flags & !1 != 0 {
            self.fault.store(1, Ordering::Release);
            return;
        }
        match retain() {
            Ok(value) if !self.closed.load(Ordering::Acquire) => {
                if self.tx.try_send(value).is_err() {
                    self.fault.store(1, Ordering::Release);
                }
            }
            Ok(_) => {}
            Err(_) => self.fault.store(1, Ordering::Release),
        }
    }
}
impl<T> Returned<T> {
    pub(crate) fn take(self) -> Result<T> {
        self.state.closed.store(true, Ordering::Release);
        let fault = self.state.fault.load(Ordering::Acquire);
        if fault != 0 {
            return Err(if fault == 1 {
                Error::Bitstream
            } else {
                Error::Platform("VideoToolbox-Ausgabecallback", fault)
            });
        }
        self.rx.try_recv().map_err(|_| Error::Timing)
    }
}
impl<T> Drop for Returned<T> {
    fn drop(&mut self) {
        self.state.closed.store(true, Ordering::Release);
    }
}

pub(crate) struct Encoded {
    pts: MediaTime,
    duration: MediaTime,
    dts: MediaTime,
    width: u32,
    height: u32,
    sps: Vec<u8>,
    pps: Vec<u8>,
    nal_width: i32,
    avc: Vec<u8>,
}

/// Four-byte AVC lengths are explicit, never guessed from payload prefixes.
/// Route the bounded Annex B representation through the existing validator.
fn annex_b(avc: &[u8]) -> Result<Vec<u8>> {
    if avc.is_empty() || avc.len() > MAX_PACKET {
        return Err(Error::Limit);
    }
    let mut output = Vec::with_capacity(avc.len());
    let (mut at, mut count) = (0usize, 0);
    while at < avc.len() {
        let size = avc.get(at..at + 4).ok_or(Error::Bitstream)?;
        let n = u32::from_be_bytes(size.try_into().map_err(|_| Error::Bitstream)?) as usize;
        at += 4;
        let end = at
            .checked_add(n)
            .filter(|end| *end <= avc.len())
            .ok_or(Error::Bitstream)?;
        if n == 0 || count == 256 {
            return Err(Error::Bitstream);
        }
        output.extend_from_slice(&[0, 0, 0, 1]);
        output.extend_from_slice(&avc[at..end]);
        at = end;
        count += 1;
    }
    Ok(output)
}

/// Validate both strided NV12 planes before the first write. The native owner
/// obtains these regions only while its own CVPixelBuffer is locked for write.
fn copy_nv12(
    settings: Settings,
    source: &[u8],
    y: &mut [u8],
    y_stride: usize,
    uv: &mut [u8],
    uv_stride: usize,
) -> Result<()> {
    let size = settings.frame_bytes()?;
    let (width, height) = (settings.width as usize, settings.height as usize);
    let extent = |stride: usize, rows: usize| {
        if stride < width || stride > width + 4096 {
            return None;
        }
        stride
            .checked_mul(rows.saturating_sub(1))?
            .checked_add(width)
    };
    if source.len() != size
        || extent(y_stride, height).is_none_or(|n| n > y.len())
        || extent(uv_stride, height / 2).is_none_or(|n| n > uv.len())
    {
        return Err(Error::Input);
    }
    for row in 0..height {
        y[row * y_stride..row * y_stride + width]
            .copy_from_slice(&source[row * width..(row + 1) * width]);
    }
    let chroma = &source[width * height..];
    for row in 0..height / 2 {
        uv[row * uv_stride..row * uv_stride + width]
            .copy_from_slice(&chroma[row * width..(row + 1) * width]);
    }
    Ok(())
}

pub(crate) trait Session {
    fn encode(&mut self, bytes: &[u8], time: Time, key: bool) -> Result<Encoded>;
    fn complete(&mut self) -> Result<()>;
    /// Tear down the warm-up session first, then create a clean one. Otherwise
    /// a first real PTS of zero would repeat the probe's PTS in the same session.
    fn reset(&mut self) -> Result<()>;
}
enum Keyframe {
    Automatic,
    Preferred,
    Required,
}
pub(crate) struct Codec<S: Session> {
    session: Option<S>,
    settings: Settings,
    config: Option<Config>,
    timeline: Timeline,
    primed: bool,
    failed: bool,
    drained: bool,
    screen: bool,
}
impl<S: Session> Codec<S> {
    fn with_session(settings: Settings, session: S) -> Result<Self> {
        settings.frame_bytes()?;
        Ok(Self {
            session: Some(session),
            settings,
            config: None,
            timeline: Timeline::default(),
            primed: false,
            failed: false,
            drained: false,
            screen: false,
        })
    }
    pub(crate) fn description(&self) -> Result<&[u8]> {
        if self.failed || !self.primed {
            return Err(Error::State);
        }
        self.config
            .as_ref()
            .map(Config::description)
            .ok_or(Error::State)
    }
    fn guarded<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let result = f(self);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub(crate) fn prime(&mut self) -> Result<()> {
        if self.failed || self.primed || self.drained {
            return Err(Error::State);
        }
        self.guarded(|this| {
            let mut pixels = vec![128; this.settings.frame_bytes()?];
            pixels[..this.settings.width as usize * this.settings.height as usize].fill(16);
            this.encode(
                &pixels,
                Time {
                    timestamp_us: 0,
                    duration_us: (1_000_000u64 * u64::from(this.settings.rate_den)
                        / u64::from(this.settings.rate_num))
                        as u32,
                },
            )?;
            this.session.as_mut().ok_or(Error::State)?.complete()?;
            this.session.as_mut().ok_or(Error::State)?.reset()?;
            this.timeline = Timeline::default();
            this.primed = true;
            Ok(())
        })
    }
    fn encode(&mut self, bytes: &[u8], time: Time) -> Result<Packet> {
        self.encode_key(bytes, time, Keyframe::Automatic)
    }
    fn encode_key(&mut self, bytes: &[u8], time: Time, request: Keyframe) -> Result<Packet> {
        self.timeline.check(time)?;
        if bytes.len() != self.settings.frame_bytes()? {
            return Err(Error::Input);
        }
        let first = self.timeline.outputs == 0;
        let out = self.session.as_mut().ok_or(Error::State)?.encode(
            bytes,
            time,
            first || !matches!(request, Keyframe::Automatic),
        )?;
        if out.width != self.settings.width
            || out.height != self.settings.height
            || out.nal_width != 4
            || out.sps.len() > 65535
            || out.pps.len() > 65535
            || out.sps.len() + out.pps.len() + 8 > 65536
        {
            return Err(Error::Bitstream);
        }
        if self.screen {
            // Examine the actual encoder SPS for every picture, including the
            // discarded probe. No metadata rewrite or missing-field default.
            super::screen_sps::confirm(&out.sps, self.settings)?;
        }
        let mut header = Vec::with_capacity((out.sps.len() + out.pps.len() + 8).min(65536));
        header.extend_from_slice(&[0, 0, 0, 1]);
        header.extend_from_slice(&out.sps);
        header.extend_from_slice(&[0, 0, 0, 1]);
        header.extend_from_slice(&out.pps);
        let config = Config::from_annex_b(&header)?;
        if self
            .config
            .as_ref()
            .is_some_and(|expected| expected.description() != config.description())
        {
            return Err(Error::Bitstream);
        }
        let (bytes, key) = config.packet(&annex_b(&out.avc)?)?;
        if matches!(request, Keyframe::Required) && !key {
            return Err(Error::Bitstream);
        }
        if out.pts.us()? != time.timestamp_us
            || out.duration.us()? != u64::from(time.duration_us)
            || out.dts != MediaTime::default() && out.dts.us()? != time.timestamp_us
        {
            return Err(Error::Timing);
        }
        self.timeline.accepted(time)?;
        let accepted = self.timeline.output(
            (time.timestamp_us * 10) as i64,
            i64::from(time.duration_us) * 10,
            key,
        )?;
        if self.config.is_none() {
            self.config = Some(config);
        }
        Ok(Packet {
            timestamp_us: accepted.timestamp_us,
            duration_us: accepted.duration_us,
            key,
            bytes,
        })
    }
    pub(crate) fn push(
        &mut self,
        bytes: &[u8],
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        self.push_frame(bytes, time, Keyframe::Automatic, sink)
    }
    pub(super) fn push_key(
        &mut self,
        bytes: &[u8],
        time: Time,
        requested: bool,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        let request = if requested {
            Keyframe::Required
        } else {
            Keyframe::Automatic
        };
        self.push_frame(bytes, time, request, sink)
    }
    /// A recovery request is a hint. Keep delivering valid frames when
    /// VideoToolbox declines it and let the next IDR recover the receiver.
    pub(crate) fn push_live(
        &mut self,
        bytes: &[u8],
        time: Time,
        requested: bool,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        let request = if requested {
            Keyframe::Preferred
        } else {
            Keyframe::Automatic
        };
        self.push_frame(bytes, time, request, sink)
    }
    fn push_frame(
        &mut self,
        bytes: &[u8],
        time: Time,
        request: Keyframe,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        if self.failed || !self.primed || self.drained {
            return Err(Error::State);
        }
        self.guarded(|this| {
            let packet = this.encode_key(bytes, time, request)?;
            sink(packet)
        })
    }
    pub(crate) fn finish(&mut self, _: &mut impl FnMut(Packet) -> Result<()>) -> Result<()> {
        if self.failed || !self.primed || self.drained {
            return Err(Error::State);
        }
        self.guarded(|this| {
            this.session.as_mut().ok_or(Error::State)?.complete()?;
            if !this.timeline.empty() {
                return Err(Error::Timing);
            }
            drop(this.session.take());
            this.drained = true;
            Ok(())
        })
    }
}

#[cfg(test)]
mod decoder_clock_tests {
    use super::*;
    #[test]
    fn original_key_request_requires_actual_idr_and_latches_failure() {
        struct IgnoresKey {
            sps: Vec<u8>,
            pps: Vec<u8>,
        }
        impl Session for IgnoresKey {
            fn encode(&mut self, _: &[u8], t: Time, _: bool) -> Result<Encoded> {
                Ok(Encoded {
                    pts: MediaTime::from_us(t.timestamp_us),
                    duration: MediaTime::from_us(u64::from(t.duration_us)),
                    dts: MediaTime::default(),
                    width: 16,
                    height: 16,
                    sps: self.sps.clone(),
                    pps: self.pps.clone(),
                    nal_width: 4,
                    avc: vec![
                        0,
                        0,
                        0,
                        2,
                        if t.timestamp_us == 0 { 0x65 } else { 0x41 },
                        0x80,
                    ],
                })
            }
            fn complete(&mut self) -> Result<()> {
                Ok(())
            }
            fn reset(&mut self) -> Result<()> {
                Ok(())
            }
        }
        let settings = Settings {
            width: 16,
            height: 16,
            rate_num: 30,
            rate_den: 1,
            bitrate: 1_000_000,
        };
        let avcc = screen::session_fixture::Factory::new(settings).avcc();
        let n = u16::from_be_bytes(avcc[6..8].try_into().unwrap()) as usize;
        let p = 8 + n + 1;
        let m = u16::from_be_bytes(avcc[p..p + 2].try_into().unwrap()) as usize;
        let mut codec = Codec::with_session(
            settings,
            IgnoresKey {
                sps: avcc[8..8 + n].to_vec(),
                pps: avcc[p + 2..p + 2 + m].to_vec(),
            },
        )
        .unwrap();
        codec.screen = true;
        codec.prime().unwrap();
        let bytes = vec![128; settings.frame_bytes().unwrap()];
        let mut delivered = 0;
        codec
            .push_key(
                &bytes,
                Time {
                    timestamp_us: 0,
                    duration_us: 500_000,
                },
                true,
                &mut |_| {
                    delivered += 1;
                    Ok(())
                },
            )
            .unwrap();
        codec
            .push_live(
                &bytes,
                Time {
                    timestamp_us: 500_000,
                    duration_us: 500_000,
                },
                true,
                &mut |packet| {
                    assert!(!packet.key);
                    delivered += 1;
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(
            codec.push_key(
                &bytes,
                Time {
                    timestamp_us: 1_000_000,
                    duration_us: 500_000
                },
                true,
                &mut |_| {
                    delivered += 1;
                    Ok(())
                }
            ),
            Err(Error::Bitstream)
        );
        assert_eq!(delivered, 2);
        assert_eq!(codec.finish(&mut |_| Ok(())), Err(Error::State));
    }
    #[test]
    fn processing_tokens_remain_exact_in_hns_without_microsecond_rounding() {
        for token in [0, 333_333, 666_666, i64::MAX] {
            assert_eq!(MediaTime::from_hns(token).hns(), Ok(token));
        }
        assert_eq!(
            MediaTime {
                value: 3,
                scale: 2,
                flags: 1,
                epoch: 0
            }
            .hns(),
            Ok(15_000_000)
        );
        for value in [
            MediaTime::default(),
            MediaTime::from_hns(-1),
            MediaTime {
                flags: 3,
                ..MediaTime::from_hns(1)
            },
            MediaTime {
                epoch: 1,
                ..MediaTime::from_hns(1)
            },
            MediaTime {
                value: 1,
                scale: 3,
                flags: 1,
                epoch: 0,
            },
            MediaTime {
                value: i64::MAX,
                scale: 1,
                flags: 1,
                epoch: 0,
            },
        ] {
            assert_eq!(value.hns(), Err(Error::Timing));
        }
    }
}
