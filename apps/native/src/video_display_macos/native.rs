use super::{Codec, Format, MediaTime, Output, Result, Session, ffi::*, pixels, port, timing};
use crate::{
    video_encoder::macos::{
        delivery,
        native::{Retained, dict_ptr, dictionary},
    },
    video_source::{Color, Transfer},
};
use block2::RcBlock;
use objc2_core_foundation::{CFBoolean, CFNumber, CFType};
use std::{marker::PhantomData, ptr, rc::Rc};

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use crate::preview::metal;

pub(crate) type Decoder = Codec<Native>;
const NV12: u32 = u32::from_be_bytes(*b"420v");
/// A 4K NV12 picture (about 12.5 MB with padding) plus headroom.
const MAX_BUFFER: usize = 16 * 1024 * 1024;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../tests/macos-video-decoder/native_tests.rs"]
mod native_tests;
#[track_caller]
fn status(code: i32) -> Result<()> {
    if code == 0 {
        return Ok(());
    }
    #[cfg(debug_assertions)]
    eprintln!(
        "Apple H.264 decoder OSStatus {code} at {}",
        std::panic::Location::caller()
    );
    Err("Apple-H.264-Dekoder nicht verfügbar oder Format nicht unterstützt.")
}
struct Registration {
    session: Retained,
    format: Retained,
    coded: (u32, u32),
}
impl Drop for Registration {
    fn drop(&mut self) {
        unsafe {
            let _ = VTDecompressionSessionWaitForAsynchronousFrames(self.session.raw());
            VTDecompressionSessionInvalidate(self.session.raw());
        }
        // Fields release the session before its retained format. No callback
        // holds either a Rust registration address or a borrowed format.
    }
}
pub(crate) struct Native {
    registration: Option<Registration>,
    _owner: PhantomData<Rc<()>>,
}
pub(crate) struct Image(Retained);
// SAFETY: A callback retains an immutable CoreVideo image. A single consuming
// owner only reads it under the SDK's read-only lock and releases it once.
unsafe impl Send for Image {}
fn output_block(
    f: impl Fn(i32, u32, Handle, MediaTime, MediaTime) + Send + Sync + 'static,
) -> RcBlock<Handler> {
    RcBlock::new(f)
}
impl Codec<Native> {
    pub(crate) fn new() -> Self {
        Self::with_session(Native {
            registration: None,
            _owner: PhantomData,
        })
    }
}
impl Session for Native {
    type Picture = Image;
    fn start(&mut self, format: &Format) -> Result<()> {
        if self.registration.is_some() {
            return Err("Apple-Dekoder wurde bereits initialisiert.");
        }
        // State "no reordering" so VideoToolbox releases each picture at once:
        // Windows (Media Foundation) live streams carry no bitstream_restriction,
        // and the Mac held their pictures ~417 ms (measured in a room, 02.12.).
        let low_latency = super::super::sps::without_reordering(&format.sps);
        let sps = low_latency.as_deref().unwrap_or(&format.sps);
        let pointers = [sps.as_ptr(), format.pps.as_ptr()];
        let sizes = [sps.len(), format.pps.len()];
        let mut raw_format = ptr::null_mut();
        let code = unsafe {
            CMVideoFormatDescriptionCreateFromH264ParameterSets(
                ptr::null(),
                2,
                pointers.as_ptr(),
                sizes.as_ptr(),
                4,
                &mut raw_format,
            )
        };
        let owned_format = unsafe { Retained::adopt(raw_format) };
        status(code)?;
        let owned_format = owned_format.ok_or("Apple-H.264-Format fehlt.")?;
        let coded = unsafe { CMVideoFormatDescriptionGetDimensions(raw_format) };
        let visible =
            unsafe { CMVideoFormatDescriptionGetPresentationDimensions(raw_format, 0, 1) };
        let coded = (
            u32::try_from(coded.width).map_err(|_| "Apple-H.264-Breite ungültig.")?,
            u32::try_from(coded.height).map_err(|_| "Apple-H.264-Höhe ungültig.")?,
        );
        if coded.0 < format.width
            || coded.1 < format.height
            || coded.0 > port::MAX_WIDTH
            || coded.1 > port::MAX_HEIGHT
            || coded.0 % 2 != 0
            || coded.1 % 2 != 0
            || visible.width != f64::from(format.width)
            || visible.height != f64::from(format.height)
        {
            return Err("Apple-SDK-Format widerspricht der bestätigten SPS.");
        }
        let pixel = CFNumber::new_i32(NV12 as i32);
        let attrs = dictionary(&[(
            unsafe { &*kCVPixelBufferPixelFormatTypeKey },
            pixel.as_ref(),
        )]);
        let spec = dictionary(&[(
            unsafe { &*kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder },
            CFBoolean::new(true).as_ref(),
        )]);
        // The handler form requires no C callback record/refcon at creation.
        let create = |attributes| {
            let mut raw = ptr::null_mut();
            let code = unsafe {
                VTDecompressionSessionCreate(
                    ptr::null(),
                    raw_format,
                    dict_ptr(&spec),
                    attributes,
                    ptr::null(),
                    &mut raw,
                )
            };
            (code, unsafe { Retained::adopt(raw) })
        };
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        let (created, session) = {
            let (code, session) = create(dict_ptr(&metal::pixel_buffer_attributes(&pixel)));
            if code == 0 && session.is_some() {
                (code, session)
            } else {
                if let Some(partial) = session {
                    unsafe { VTDecompressionSessionInvalidate(partial.raw()) };
                }
                create(dict_ptr(&attrs))
            }
        };
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        let (created, session) = create(dict_ptr(&attrs));
        self.registration = session.map(|session| Registration {
            session,
            format: owned_format,
            coded,
        });
        status(created)?;
        let registration = self
            .registration
            .as_ref()
            .ok_or("Apple-Dekodersession fehlt.")?;
        let mut value = ptr::null();
        let copied = unsafe {
            VTSessionCopyProperty(
                registration.session.raw(),
                kVTDecompressionPropertyKey_UsingHardwareAcceleratedVideoDecoder,
                ptr::null(),
                &mut value,
            )
        };
        let value = unsafe { Retained::adopt(value.cast_mut().cast()) };
        status(copied)?;
        if !value.as_ref().is_some_and(|value| {
            unsafe { &*value.raw().cast::<CFType>() }
                .downcast_ref::<CFBoolean>()
                .is_some_and(CFBoolean::as_bool)
        }) {
            return Err("Apple-Hardwaredekoder nicht bestätigt.");
        }
        Ok(())
    }
    fn decode(&mut self, avc: &[u8], token: i64) -> Result<Output<Image>> {
        let registration = self
            .registration
            .as_ref()
            .ok_or("Apple-Dekoderformat fehlt.")?;
        if avc.is_empty() || avc.len() > port::MAX_UNIT {
            return Err("Apple-Dekodereingabe zu groß.");
        }
        let mut raw_data = ptr::null_mut();
        let code = unsafe {
            CMBlockBufferCreateWithMemoryBlock(
                ptr::null(),
                ptr::null_mut(),
                avc.len(),
                ptr::null(),
                ptr::null(),
                0,
                avc.len(),
                1,
                &mut raw_data,
            )
        };
        let data = unsafe { Retained::adopt(raw_data) };
        status(code)?;
        let data = data.ok_or("Apple-H.264-Datenpuffer fehlt.")?;
        status(unsafe {
            CMBlockBufferReplaceDataBytes(avc.as_ptr().cast(), data.raw(), 0, avc.len())
        })?;
        let sample_time = SampleTiming {
            duration: MediaTime::from_hns(timing::STEP),
            pts: MediaTime::from_hns(token),
            dts: MediaTime::default(),
        };
        let mut raw_sample = ptr::null_mut();
        let size = avc.len();
        let code = unsafe {
            CMSampleBufferCreateReady(
                ptr::null(),
                data.raw(),
                registration.format.raw(),
                1,
                1,
                &sample_time,
                1,
                &size,
                &mut raw_sample,
            )
        };
        let sample = unsafe { Retained::adopt(raw_sample) };
        status(code)?;
        let sample = sample.ok_or("Apple-H.264-Sample fehlt.")?;
        let (callback, returned) = delivery();
        let block = output_block(
            move |code: i32, flags: u32, raw: Handle, pts: MediaTime, duration: MediaTime| {
                // Modifiable is permission, not a requirement. Never modify this
                // image; keep dropped/unknown bits visible to shared admission.
                callback.complete(code, flags & !4, || {
                    if raw.is_null() {
                        return Err(crate::video_encoder::Error::Bitstream);
                    }
                    let image = unsafe { Retained::adopt(CFRetain(raw).cast_mut()) }
                        .map(Image)
                        .ok_or(crate::video_encoder::Error::Bitstream)?;
                    Ok(Output {
                        picture: image,
                        pts,
                        duration,
                    })
                });
            },
        );
        let mut flags = 0;
        // Neither asynchronous nor temporal processing is requested. A retained
        // block still owns its data if a native error outlives the owner.
        status(unsafe {
            VTDecompressionSessionDecodeFrameWithOutputHandler(
                registration.session.raw(),
                sample.raw(),
                0,
                &mut flags,
                RcBlock::as_ptr(&block),
            )
        })?;
        if flags & !5 != 0 {
            return Err("Apple-Dekoder hat ein Bild verworfen.");
        }
        status(unsafe {
            VTDecompressionSessionWaitForAsynchronousFrames(registration.session.raw())
        })?;
        returned
            .take()
            .map_err(|_| "Apple-Dekoderausgabe nicht eindeutig bestätigt.")
    }
    fn pixels(&mut self, image: Image, format: &Format) -> Result<port::Frame> {
        let registration = self.registration.as_ref().ok_or("Apple-Dekoder fehlt.")?;
        let raw = image.0.raw();
        let (w, h) = unsafe { (CVPixelBufferGetWidth(raw), CVPixelBufferGetHeight(raw)) };
        if (w, h) != (registration.coded.0 as usize, registration.coded.1 as usize)
            && (w, h) != (format.width as usize, format.height as usize)
        {
            return Err("Apple-Bildgröße passt nicht zum SPS-Ausschnitt.");
        }
        if unsafe { CVPixelBufferGetPixelFormatType(raw) } != NV12
            || unsafe { CVPixelBufferGetPlaneCount(raw) } != 2
            || unsafe { CVPixelBufferGetWidthOfPlane(raw, 0) } != w
            || unsafe { CVPixelBufferGetHeightOfPlane(raw, 0) } != h
            || unsafe { CVPixelBufferGetWidthOfPlane(raw, 1) } != w / 2
            || unsafe { CVPixelBufferGetHeightOfPlane(raw, 1) } != h / 2
        {
            return Err("Apple-Dekoder liefert kein bestätigtes NV12.");
        }
        let (size, ys, uvs) = unsafe {
            (
                CVPixelBufferGetDataSize(raw),
                CVPixelBufferGetBytesPerRowOfPlane(raw, 0),
                CVPixelBufferGetBytesPerRowOfPlane(raw, 1),
            )
        };
        if size > MAX_BUFFER
            || h == 0
            || h % 2 != 0
            || w == 0
            || w % 2 != 0
            || ys < w
            || uvs < w
            || ys > 4096
            || uvs > 4096
        {
            return Err("Apple-NV12-Puffer überschreitet das Empfangslimit.");
        }
        let extent = |stride: usize, rows: usize| stride.checked_mul(rows - 1)?.checked_add(w);
        let (yn, uvn) = (
            extent(ys, h).ok_or("Apple-NV12-Überlauf.")?,
            extent(uvs, h / 2).ok_or("Apple-NV12-Überlauf.")?,
        );
        // Core Video reports zero aggregate bytes for separately backed planes.
        // In that case the checked dimensions and strides still bound each plane.
        if yn + uvn > MAX_BUFFER || (size != 0 && (yn > size || uvn > size)) {
            return Err("Apple-NV12-Bereich nicht bestätigt.");
        }
        let color = color(raw, &format.sps);
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        if format.width >= 48
            && format.height >= 48
            && format.width as usize <= w
            && format.height as usize <= h
            && format.width % 2 == 0
            && format.height % 2 == 0
        {
            let target = crate::video_display::display_target();
            if let Some(frame) = unsafe {
                metal::pixel_buffer(
                    &image.0,
                    (w, h),
                    (format.width, format.height),
                    color,
                    target,
                )
            } {
                return Ok(super::super::h264::display_frame(frame));
            }
        }
        status(unsafe { CVPixelBufferLockBaseAddress(raw, 1) })?;
        struct Lock<'a> {
            image: &'a Retained,
            active: bool,
        }
        impl Drop for Lock<'_> {
            fn drop(&mut self) {
                if self.active {
                    let _ = unsafe { CVPixelBufferUnlockBaseAddress(self.image.raw(), 1) };
                }
            }
        }
        let mut lock = Lock {
            image: &image.0,
            active: true,
        };
        let (y, uv) = unsafe {
            (
                CVPixelBufferGetBaseAddressOfPlane(raw, 0).cast::<u8>(),
                CVPixelBufferGetBaseAddressOfPlane(raw, 1).cast::<u8>(),
            )
        };
        if y.is_null() || uv.is_null() {
            return Err("Apple-NV12-Puffer überschreitet das Empfangslimit.");
        }
        let result = unsafe {
            pixels(
                (format.width, format.height),
                (w as u32, h as u32),
                std::slice::from_raw_parts(y, yn),
                ys,
                std::slice::from_raw_parts(uv, uvn),
                uvs,
                color,
            )
        };
        lock.active = false;
        status(unsafe { CVPixelBufferUnlockBaseAddress(raw, 1) })?;
        result
    }
}
/// Same rule as the Windows receive path (B29): explicit picture facts win;
/// omitted primaries/transfer of an SDR stream mean BT.709. A missing matrix
/// comes from the stream's own SPS, otherwise BT.709 like the Windows decoder.
/// Windows camera live streams carry no color description, so the Mac showed
/// the AMBOSS camera only as luma (black and white, 01.12.). Explicit other
/// facts (BT.2020, HDR transfers, …) stay unsupported (luma only).
pub(crate) fn color(raw: Handle, sps: &[u8]) -> Color {
    fn value(raw: Handle, key: *const objc2_core_foundation::CFString) -> Option<Retained> {
        unsafe {
            Retained::adopt(
                CVBufferCopyAttachment(raw, key, ptr::null_mut())
                    .cast_mut()
                    .cast(),
            )
        }
    }
    fn equal(value: &Retained, wanted: *const objc2_core_foundation::CFString) -> bool {
        unsafe { CFEqual(value.raw(), wanted.cast()) != 0 }
    }
    let stream = super::super::vui::sps(sps);
    if let Some(primaries) = value(raw, unsafe { kCVImageBufferColorPrimariesKey }) {
        let known = unsafe {
            [
                kCVImageBufferColorPrimaries_ITU_R_709_2,
                kCVImageBufferColorPrimaries_SMPTE_C,
                kCVImageBufferColorPrimaries_EBU_3213,
            ]
        };
        if !known.into_iter().any(|wanted| equal(&primaries, wanted)) {
            return Color::Unknown;
        }
    }
    let transfer = match value(raw, unsafe { kCVImageBufferTransferFunctionKey }) {
        Some(t) if equal(&t, unsafe { kCVImageBufferTransferFunction_ITU_R_709_2 }) => {
            Transfer::Bt709
        }
        Some(t) if equal(&t, unsafe { kCVImageBufferTransferFunction_sRGB }) => Transfer::Srgb,
        Some(_) => return Color::Unknown,
        None => match stream {
            Color::Bt709Limited(t)
            | Color::Bt709Full(t)
            | Color::Bt601Limited(t)
            | Color::Bt601Full(t) => t,
            Color::Unknown => Transfer::Bt709,
        },
    };
    let matrix709 = match value(raw, unsafe { kCVImageBufferYCbCrMatrixKey }) {
        Some(m) if equal(&m, unsafe { kCVImageBufferYCbCrMatrix_ITU_R_709_2 }) => true,
        Some(m) if equal(&m, unsafe { kCVImageBufferYCbCrMatrix_ITU_R_601_4 }) => false,
        Some(_) => return Color::Unknown,
        None => !matches!(stream, Color::Bt601Limited(_) | Color::Bt601Full(_)),
    };
    // The session requests video-range NV12 ("420v"); VideoToolbox converts.
    if matrix709 {
        Color::Bt709Limited(transfer)
    } else {
        Color::Bt601Limited(transfer)
    }
}
