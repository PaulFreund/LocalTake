//! One qualified consumer, one reusable NV12 output. Buffer completion is the
//! timeline; Image PTS remains opaque. No cadence, encoder, permission or file.
use super::super::{
    video_encoder::Settings,
    video_source::{Color, Transfer},
};
use super::{ColorFact, Frame, clock, owner};
use localtake_native_core::Quality;
use std::time::Instant;

// Share production arithmetic with Windows and Mac; never copy the converter.
#[path = "stream/original.rs"]
pub(crate) mod original;
#[path = "../../screen_frame/convert.rs"]
mod pixels;
#[cfg(test)]
#[path = "stream/tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Format,
    Color,
    Alpha,
    Clock,
    Limit,
    Owner(owner::Error),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Format => f.write_str("Android-Screen passt nicht unverändert in das gewählte Originalprofil."),
            Self::Color => f.write_str("Android-Screen benötigt bestätigte sRGB-Bildpuffer; vorgelagerte HDR-Umsetzung bleibt unbekannt."),
            Self::Alpha => f.write_str("Android-Screen enthält nicht deckende Pixel."),
            Self::Clock => f.write_str("Android-Screen-Fertigstellungszeit oder Quellfolge ist nicht bestätigt."),
            Self::Limit => f.write_str("Android-Screen-Konvertierung überschreitet das Speicherbudget."),
            Self::Owner(e) => write!(f,"Android-Screen-Besitzer beendet ({e:?})."),
        }
    }
}
impl std::error::Error for Error {}
pub(crate) type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy)]
pub(crate) struct Profile {
    settings: Settings,
}
impl Profile {
    pub(crate) fn new(width: u32, height: u32, quality: Quality) -> Result<Self> {
        let (long, short, bitrate) = match quality {
            Quality::P720 => (1280, 720, 8_000_000),
            Quality::P1080 => (1920, 1080, 20_000_000),
            Quality::P2160 => (3840, 2160, 50_000_000),
        };
        let settings = Settings {
            width,
            height,
            rate_num: 30,
            rate_den: 1,
            bitrate,
        };
        settings.frame_bytes().map_err(|_| Error::Format)?;
        if width.max(height) > long || width.min(height) > short {
            return Err(Error::Format);
        }
        Ok(Self { settings })
    }
    pub(crate) fn settings(self) -> Settings {
        self.settings
    }
}

/// Exact source facts accompany every output borrow. Consumers must retain
/// these separately from presentation holds and label them as completion time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Timing {
    fact: clock::Fact,
    origin: Instant,
    at_us: u64,
}
impl Timing {
    pub(crate) fn fact(self) -> clock::Fact {
        self.fact
    }
    pub(crate) fn bounds_ns(self) -> (u64, u64, u64) {
        self.fact.relative_ns(self.origin).unwrap()
    }
    pub(crate) fn at_us(self) -> u64 {
        self.at_us
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChromaLocation {
    Center,
}
pub(crate) struct Picture<'a> {
    bytes: &'a [u8],
    settings: Settings,
    timing: Timing,
    color: ColorFact,
}
impl Picture<'_> {
    pub(crate) fn bytes(&self) -> &[u8] {
        self.bytes
    }
    pub(crate) fn settings(&self) -> Settings {
        self.settings
    }
    pub(crate) fn timing(&self) -> Timing {
        self.timing
    }
    pub(crate) fn source_color(&self) -> ColorFact {
        self.color
    }
    pub(crate) fn color(&self) -> Color {
        Color::Bt709Limited(Transfer::Bt709)
    }
    pub(crate) fn chroma_location(&self) -> ChromaLocation {
        ChromaLocation::Center
    }
}

pub(crate) struct Converter {
    profile: Profile,
    origin: Instant,
    bytes: Vec<u8>,
    anchor: Option<clock::Reading>,
    previous: Option<Timing>,
    failed: Option<Error>,
}
impl Converter {
    pub(crate) fn new(profile: Profile, origin: Instant) -> Result<Self> {
        let count = profile.settings.frame_bytes().map_err(|_| Error::Format)?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(count).map_err(|_| Error::Limit)?;
        bytes.resize(count, 0);
        Ok(Self {
            profile,
            origin,
            bytes,
            anchor: None,
            previous: None,
            failed: None,
        })
    }
    pub(crate) fn convert(&mut self, frame: &Frame, now: Instant) -> Result<Picture<'_>> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        #[cfg(all(target_os = "android", debug_assertions))]
        let first = self.previous.is_none();
        let admitted = self.admit(frame, now);
        let (timing, color) = match admitted {
            Ok(v) => v,
            Err(error) => {
                self.failed = Some(error);
                return Err(error);
            }
        };
        #[cfg(all(target_os = "android", debug_assertions))]
        if first {
            self.trace_clock("first-admitted", frame, now);
        }
        Ok(Picture {
            bytes: &self.bytes,
            settings: self.profile.settings,
            timing,
            color,
        })
    }
    fn clock_failure(&self, _stage: &str, _frame: &Frame, _now: Instant) -> Error {
        self.trace_clock(_stage, _frame, _now);
        Error::Clock
    }
    fn trace_clock(&self, _stage: &str, _frame: &Frame, _now: Instant) {
        // At most the first admission and first latched failure per consumer.
        // Numeric clock facts only; no pixels or room credentials.
        #[cfg(all(target_os = "android", debug_assertions))]
        {
            let delta = |a: Instant, b: Instant| {
                a.checked_duration_since(b)
                    .map(|d| d.as_nanos() as i128)
                    .unwrap_or_else(|| -(b.duration_since(a).as_nanos() as i128))
            };
            let age = _frame.ready.map(|f| delta(_now, f.bounds().0));
            let from_origin = _frame.ready.map(|f| {
                let (low, point, high) = f.bounds();
                (
                    delta(low, self.origin),
                    delta(point, self.origin),
                    delta(high, self.origin),
                )
            });
            let text = std::ffi::CString::new(format!(
                "stream-clock stage={_stage} frame_timestamp={} age_ns={age:?} bounds_from_origin_ns={from_origin:?} anchor_matches={} fact={:?} previous={:?} now={_now:?}",
                _frame.timestamp_ns, self.anchor.is_none_or(|a| _frame.ready.is_some_and(|f| a == f.anchor())), _frame.ready, self.previous
            )).expect("numeric clock diagnostic has no NUL");
            // The NDK consumes both C strings during this call.
            unsafe {
                ndk_sys::__android_log_write(
                    ndk_sys::android_LogPriority::ANDROID_LOG_DEBUG.0 as i32,
                    c"LocalTakeScreen".as_ptr(),
                    text.as_ptr(),
                );
            }
        }
    }
    fn admit(&mut self, frame: &Frame, now: Instant) -> Result<(Timing, ColorFact)> {
        if (frame.width, frame.height)
            != (self.profile.settings.width, self.profile.settings.height)
        {
            return Err(Error::Format);
        }
        let color = frame.color.ok_or(Error::Color)?;
        let fact = frame
            .ready
            .ok_or_else(|| self.clock_failure("missing-fact", frame, now))?;
        if fact.raw_image_ns() != frame.timestamp_ns
            || self.anchor.is_some_and(|a| a != fact.anchor())
            || now < fact.observed().after
            || now
                .checked_duration_since(fact.bounds().0)
                .is_none_or(|age| {
                    age.as_nanos() > clock::MAX_AGE_NS as u128 + u128::from(clock::MAX_BRACKET_NS)
                })
        {
            return Err(self.clock_failure("admission", frame, now));
        }
        let (_, point, _) = fact
            .relative_ns(self.origin)
            .map_err(|_| self.clock_failure("origin", frame, now))?;
        let at_us = point / 1000;
        if at_us > 9_007_199_254_740_991
            || self.previous.is_some_and(|p| {
                at_us <= p.at_us
                    || fact.raw_image_ns() <= p.fact.raw_image_ns()
                    || fact.signal_ns() <= p.fact.signal_ns()
                    || fact.observed().before < p.fact.observed().after
            })
        {
            return Err(self.clock_failure("sequence", frame, now));
        }
        pixels::convert(
            frame.width as usize,
            frame.height as usize,
            &frame.bgra,
            &mut self.bytes,
        )
        .map_err(|e| match e {
            pixels::Error::Geometry => Error::Format,
            pixels::Error::Alpha => Error::Alpha,
        })?;
        let timing = Timing {
            fact,
            origin: self.origin,
            at_us,
        };
        self.anchor = Some(fact.anchor());
        self.previous = Some(timing);
        Ok((timing, color))
    }
}

#[cfg(all(target_os = "android", debug_assertions))]
#[derive(Default)]
struct ConversionCost {
    frames: u64,
    max_us: u128,
    returned_at: Option<Instant>,
}
/// The existing Owner retains SDK authority until pause/drain or actual join.
/// This lease requests retirement on error/drop; it never declares it finished.
pub(crate) struct Stream {
    consumer: owner::Consumer,
    converter: Converter,
    failed: Option<Error>,
    #[cfg(all(target_os = "android", debug_assertions))]
    cost: ConversionCost,
}
#[cfg(all(target_os = "android", debug_assertions))]
impl Drop for Stream {
    fn drop(&mut self) {
        // The outer room loop can see the Owner failure before the next read.
        // Emit one numeric lifetime summary even on that early return/unwind.
        // Consumer Drop still requests retirement; this is no cleanup proof.
        super::debug_trace(|| {
            format!(
                "stream-cost-end frames={} max_convert_us={} since_picture_us={:?} read_error={:?} retirement={:?}",
                self.cost.frames,
                self.cost.max_us,
                self.cost.returned_at.map(|at| at.elapsed().as_micros()),
                self.failed,
                self.consumer.retirement()
            )
        });
    }
}
impl Stream {
    pub(crate) fn acquire(
        owner: &owner::Owner,
        profile: Profile,
        origin: Instant,
        ordered: bool,
    ) -> Result<Self> {
        Self::open(owner, profile, origin, ordered, true)
    }
    pub(crate) fn reserve(owner: &owner::Owner, profile: Profile, origin: Instant) -> Result<Self> {
        Self::open(owner, profile, origin, true, false)
    }
    fn open(
        owner: &owner::Owner,
        profile: Profile,
        origin: Instant,
        ordered: bool,
        active: bool,
    ) -> Result<Self> {
        let size = owner
            .wait_prepared(Instant::now())
            .map_err(Error::Owner)?
            .ok_or(Error::Owner(owner::Error::Preparing))?;
        if size != (profile.settings.width, profile.settings.height) {
            return Err(Error::Format);
        }
        let converter = Converter::new(profile, origin)?;
        let delivery = if ordered {
            owner::Delivery::QualifiedOrdered
        } else {
            owner::Delivery::QualifiedLatest
        };
        let consumer = if active {
            owner.acquire(delivery)
        } else {
            owner.reserve(delivery)
        }
        .map_err(Error::Owner)?;
        Ok(Self {
            consumer,
            converter,
            failed: None,
            #[cfg(all(target_os = "android", debug_assertions))]
            cost: ConversionCost::default(),
        })
    }
    pub(crate) fn begin_at(&mut self, start: Instant, deadline: Instant) -> Result<bool> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        self.consumer.begin_at(start, deadline).map_err(|e| {
            let error = Error::Owner(e);
            self.failed = Some(error);
            self.consumer.request_close();
            error
        })
    }
    pub(crate) fn next(&mut self, deadline: Instant) -> Result<Option<Picture<'_>>> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        #[cfg(all(target_os = "android", debug_assertions))]
        let entered_at = Instant::now();
        #[cfg(all(target_os = "android", debug_assertions))]
        let since_picture_us = self
            .cost
            .returned_at
            .map(|at| entered_at.duration_since(at).as_micros());
        let frame = match self.consumer.next(deadline) {
            Ok(Some(frame)) => frame,
            Ok(None) => return Ok(None),
            Err(error) => {
                #[cfg(all(target_os = "android", debug_assertions))]
                super::debug_trace(|| {
                    format!(
                        "stream-cost-failure error={error:?} frames={} max_convert_us={} since_picture_us={since_picture_us:?} wait_us={}",
                        self.cost.frames,
                        self.cost.max_us,
                        entered_at.elapsed().as_micros()
                    )
                });
                let error = Error::Owner(error);
                self.failed = Some(error);
                self.consumer.request_close();
                return Err(error);
            }
        };
        #[cfg(all(target_os = "android", debug_assertions))]
        let convert_at = Instant::now();
        match self.converter.convert(&frame, Instant::now()) {
            Ok(picture) => {
                #[cfg(all(target_os = "android", debug_assertions))]
                {
                    let elapsed_us = convert_at.elapsed().as_micros();
                    self.cost.frames = self.cost.frames.saturating_add(1);
                    self.cost.max_us = self.cost.max_us.max(elapsed_us);
                    self.cost.returned_at = Some(Instant::now());
                    // Three numeric startup samples, then only the first latched
                    // failure. No per-frame logging or extra retained image.
                    if self.cost.frames <= 3 {
                        super::debug_trace(|| {
                            format!(
                                "stream-cost frame={} convert_us={} max_convert_us={} since_picture_us={since_picture_us:?} wait_us={}",
                                self.cost.frames,
                                elapsed_us,
                                self.cost.max_us,
                                convert_at.duration_since(entered_at).as_micros()
                            )
                        });
                    }
                }
                Ok(Some(picture))
            }
            Err(error) => {
                self.failed = Some(error);
                self.consumer.request_close();
                Err(error)
            }
        }
    }
    pub(crate) fn request_close(&self) {
        self.consumer.request_close();
    }
    pub(crate) fn retirement(&self) -> Option<owner::Retirement> {
        self.consumer.retirement()
    }
    pub(crate) fn retired_cleanly(&self) -> bool {
        self.failed.is_none() && self.consumer.retired_cleanly()
    }
    pub(crate) fn wait_retired(&self, deadline: Instant) -> Option<owner::Retirement> {
        self.consumer.wait_retired(deadline)
    }
}
