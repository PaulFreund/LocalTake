//! A borrowed Android RGBA Image becomes one bounded, owned BGRA frame. No
//! projection grant, scaling, encoder or UI here. Optional acquire-fence facts
//! carry a separate bounded render-completion clock; never overwrite Image PTS.
//! Image timestamps retain their source's unspecified timebase, in nanoseconds.
use super::android_camera_contract::with_release;

pub(crate) const RGBA_8888: i32 = 1;
pub(crate) const DATASPACE_SRGB: i32 = 142_671_872;
pub(crate) const MAX_LONG_EDGE: usize = 3840;
pub(crate) const MAX_SHORT_EDGE: usize = 2160;
pub(crate) const MAX_PIXELS: usize = MAX_LONG_EDGE * MAX_SHORT_EDGE;
pub(crate) const MAX_ROW_BYTES: usize = 16 * 1024;
pub(crate) const MAX_PLANE_BYTES: usize = 36 * 1024 * 1024;

// The same rectangle budget in either orientation, never a 3840x3840 square.
// Storage may include odd cropped-away pixels; visible geometry must be even.
fn storage_fits(width: usize, height: usize) -> bool {
    width > 0
        && height > 0
        && width.max(height) <= MAX_LONG_EDGE
        && width.min(height) <= MAX_SHORT_EDGE
        && width * height <= MAX_PIXELS
}
pub(crate) fn supported_geometry(width: usize, height: usize) -> bool {
    width >= 16 && height >= 16 && width % 2 == 0 && height % 2 == 0 && storage_fits(width, height)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Geometry,
    Format,
    Color,
    Alpha,
    Bounds,
    Timestamp,
    Clock,
    Native,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Geometry => {
                "Android-Screen benötigt unveränderte gerade Bildmaße ab 16×16 bis 3840×2160 im Querformat oder 2160×3840 im Hochformat."
            }
            Self::Format => "Android-Screen liefert kein bestätigtes RGBA8-Bild.",
            Self::Color => {
                "Android-Screen benötigt bestätigtes SDR-sRGB pro Bild (Android 13 oder neuer)."
            }
            Self::Alpha => "Android-Screen enthält nicht deckende Pixel.",
            Self::Bounds => "Android-Screen überschreitet den bestätigten Bildpuffer.",
            Self::Timestamp => "Android-Screen liefert keine streng steigende positive Quellzeit.",
            Self::Clock => "Android-Screen besitzt keine bestätigte monotone Bild-Fertigstellungszeit.",
            Self::Native => "Android-Screen-Bildzugriff oder Bildfreigabe fehlgeschlagen.",
        })
    }
}
impl std::error::Error for Error {}
pub(crate) type Result<T> = std::result::Result<T, Error>;

/// Call only for a bounded first admission/failure, never on a frame loop.
/// The closure is not evaluated in release builds or on other platforms.
fn debug_trace(_message: impl FnOnce() -> String) {
    #[cfg(all(target_os = "android", debug_assertions))]
    if let Ok(message) = std::ffi::CString::new(_message()) {
        unsafe {
            ndk_sys::__android_log_write(
                ndk_sys::android_LogPriority::ANDROID_LOG_DEBUG.0 as i32,
                c"LocalTakeScreen".as_ptr(),
                message.as_ptr(),
            );
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Metadata {
    pub(crate) api: u32,
    pub(crate) format: i32,
    pub(crate) data_space: i32,
    pub(crate) timestamp_ns: i64,
    pub(crate) storage: (usize, usize),
    /// Left, top, right, bottom, using the Image's pixel coordinates.
    pub(crate) crop: (usize, usize, usize, usize),
    pub(crate) row: usize,
    pub(crate) pixel: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Original source value, never replaced by acquisition/copy arrival time.
    /// This is neither QPC nor a room/Instant timestamp.
    pub(crate) timestamp_ns: i64,
    /// Optional render-completion fact, distinct from the producer's PTS.
    pub(crate) ready: Option<clock::Fact>,
    /// Constructed only after this Image's format/dataspace/alpha checks.
    pub(crate) color: Option<ColorFact>,
    /// Exact visible pixels: BGRA8, opaque, full-range sRGB/BT.709 primaries.
    pub(crate) bgra: Vec<u8>,
}

/// Describes the delivered buffer, not the original display/content gamut.
/// Android may have converted HDR upstream; this never asserts its absence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColorFact {
    api: u32,
    data_space: i32,
}
impl ColorFact {
    pub(crate) fn api(self) -> u32 {
        self.api
    }
    pub(crate) fn data_space(self) -> i32 {
        self.data_space
    }
}

/// One source's fixed geometry and monotonic sequence. Any failure is terminal;
/// a later valid-looking image cannot resume the old source silently.
pub(crate) struct Reader {
    expected: (u32, u32),
    last_ns: Option<i64>,
    failed: Option<Error>,
}
impl Reader {
    pub(crate) fn new(expected: (u32, u32)) -> Result<Self> {
        let (w, h) = (expected.0 as usize, expected.1 as usize);
        if !supported_geometry(w, h) {
            return Err(Error::Geometry);
        }
        Ok(Self {
            expected,
            last_ns: None,
            failed: None,
        })
    }
    fn fail<T>(&mut self, error: Error) -> Result<T> {
        let first = *self.failed.get_or_insert(error);
        Err(first)
    }
    fn with_image<C>(
        &mut self,
        context: &mut C,
        read: impl FnOnce(&mut Self, &mut C) -> Result<Frame>,
        close: impl FnOnce(&mut C) -> Result<()>,
    ) -> Result<Frame> {
        let result = with_release(context, |c| read(self, c), close);
        match result {
            Ok(frame) => Ok(frame),
            Err(error) => self.fail(error),
        }
    }
    pub(crate) fn read(&mut self, meta: Metadata, bytes: &[u8]) -> Result<Frame> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let result = copy(self.expected, self.last_ns, meta, bytes);
        match result {
            Ok(frame) => {
                self.last_ns = Some(frame.timestamp_ns);
                Ok(frame)
            }
            Err(error) => self.fail(error),
        }
    }
}

fn copy(expected: (u32, u32), last_ns: Option<i64>, meta: Metadata, bytes: &[u8]) -> Result<Frame> {
    if meta.format != RGBA_8888 || meta.pixel != 4 {
        return Err(Error::Format);
    }
    // No inferred sRGB from 8-bit storage, default Surface settings or a
    // missing dataspace. HDR/P3/linear/extended variants are not this contract.
    if meta.api < 33 || meta.data_space != DATASPACE_SRGB {
        return Err(Error::Color);
    }
    if meta.timestamp_ns <= 0 || last_ns.is_some_and(|old| meta.timestamp_ns <= old) {
        return Err(Error::Timestamp);
    }
    let (sw, sh) = meta.storage;
    let (left, top, right, bottom) = meta.crop;
    let (w, h) = (expected.0 as usize, expected.1 as usize);
    if !storage_fits(sw, sh)
        || right > sw
        || bottom > sh
        || right.checked_sub(left) != Some(w)
        || bottom.checked_sub(top) != Some(h)
    {
        return Err(Error::Geometry);
    }
    if meta.row < sw * 4 || meta.row > MAX_ROW_BYTES || bytes.len() > MAX_PLANE_BYTES {
        return Err(Error::Bounds);
    }
    let end = (bottom - 1)
        .checked_mul(meta.row)
        .and_then(|at| right.checked_mul(4).and_then(|n| at.checked_add(n)))
        .ok_or(Error::Bounds)?;
    if end > bytes.len() {
        return Err(Error::Bounds);
    }
    // Validate all visible alpha before allocating output. Cropped-away pixels
    // and row padding have no bearing on the visible frame's alpha contract.
    for y in top..bottom {
        let row = &bytes[y * meta.row + left * 4..y * meta.row + right * 4];
        if row.chunks_exact(4).any(|p| p[3] != 255) {
            return Err(Error::Alpha);
        }
    }
    let mut bgra = Vec::with_capacity(w * h * 4);
    for y in top..bottom {
        let row = &bytes[y * meta.row + left * 4..y * meta.row + right * 4];
        for p in row.chunks_exact(4) {
            bgra.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    Ok(Frame {
        width: expected.0,
        height: expected.1,
        timestamp_ns: meta.timestamp_ns,
        ready: None,
        color: Some(ColorFact {
            api: meta.api,
            data_space: meta.data_space,
        }),
        bgra,
    })
}

#[path = "android_frame/clock.rs"]
pub(crate) mod clock;
#[cfg(target_os = "android")]
#[path = "android_frame/jni.rs"]
mod native;
#[cfg(target_os = "android")]
#[path = "android_frame/projection.rs"]
pub(crate) mod projection;

#[path = "android_frame/authority.rs"]
pub(crate) mod authority;
#[path = "android_frame/owner.rs"]
pub(crate) mod owner;
#[path = "android_frame/room.rs"]
pub(crate) mod room;

#[path = "android_frame/preview.rs"]
pub(crate) mod preview;
#[path = "android_frame/stream.rs"]
pub(crate) mod stream;
#[cfg(test)]
#[path = "../../../../tests/android-screen-frame/frame_tests.rs"]
mod tests;
