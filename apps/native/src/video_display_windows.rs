//! Synchronous Microsoft software H.264 MFT; COM and all buffers stay on this
//! owner. No DXGI device, hardware selection, capture or disk work.
use super::super::{
    preview,
    video_encoder::{self, Settings},
    video_source::Color,
};
use super::{Result, port};
use ::windows::{
    Win32::{
        Foundation::E_NOTIMPL,
        Media::MediaFoundation::*,
        System::{Com::*, Variant::VARIANT},
    },
    core::Interface,
};
use std::{marker::PhantomData, mem::ManuallyDrop, rc::Rc};
/// A 4K NV12 picture (about 12.5 MB with padding) plus headroom.
const MAX_BUFFER: usize = 16 * 1024 * 1024;
#[path = "video_display_windows_color.rs"]
mod color;
#[track_caller]
fn native<T>(result: ::windows::core::Result<T>) -> Result<T> {
    let caller = std::panic::Location::caller();
    result.map_err(|error| {
        #[cfg(debug_assertions)]
        eprintln!(
            "H.264 decoder OS failure 0x{:08X} at {caller}",
            error.code().0 as u32
        );
        let _ = (error, caller);
        "Windows-H.264-Dekoder nicht verfügbar oder Videoformat nicht unterstützt."
    })
}
struct Runtime(PhantomData<Rc<()>>);
impl Runtime {
    fn new() -> Result<Self> {
        native(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() })?;
        if let Err(error) = native(unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }) {
            unsafe { CoUninitialize() };
            return Err(error);
        }
        Ok(Self(PhantomData))
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}
struct Output(MFT_OUTPUT_DATA_BUFFER);
impl Drop for Output {
    fn drop(&mut self) {
        unsafe {
            ManuallyDrop::drop(&mut self.0.pSample);
            ManuallyDrop::drop(&mut self.0.pEvents);
        }
    }
}
struct Locked<'a>(&'a IMFMediaBuffer);
impl Drop for Locked<'_> {
    fn drop(&mut self) {
        let _ = unsafe { self.0.Unlock() };
    }
}
fn sample(size: u32, alignment: u32) -> Result<IMFSample> {
    if size == 0
        || size as usize > MAX_BUFFER
        || alignment > 4096
        || alignment > 0 && !alignment.is_power_of_two()
    {
        return Err("Videopuffer überschreitet das Empfangslimit.");
    }
    let buffer = native(unsafe {
        if alignment == 0 {
            MFCreateMemoryBuffer(size)
        } else {
            MFCreateAlignedMemoryBuffer(size, alignment - 1)
        }
    })?;
    let sample = native(unsafe { MFCreateSample() })?;
    native(unsafe { sample.AddBuffer(&buffer) })?;
    Ok(sample)
}
#[derive(Clone, Copy)]
struct Format {
    width: u32,
    height: u32,
    visible_width: u32,
    visible_height: u32,
    stride: usize,
    color: Color,
    missing_transfer: Option<color::MissingTransfer>,
    /// Display fallback when the strict rules leave Unknown (see lenient).
    lenient: Color,
}
fn format(media: &IMFMediaType) -> Result<Format> {
    if native(unsafe { media.GetGUID(&MF_MT_SUBTYPE) })? != MFVideoFormat_NV12 {
        return Err("NV12-Ausgabe erforderlich.");
    }
    let size = native(unsafe { media.GetUINT64(&MF_MT_FRAME_SIZE) })?;
    let (width, height) = ((size >> 32) as u32, size as u32);
    if width == 0
        || height == 0
        || width > port::MAX_WIDTH
        || height > port::MAX_HEIGHT
        || width % 2 != 0
        || height % 2 != 0
    {
        return Err("Videoempfang unterstützt höchstens 3840×2160, progressiv.");
    }
    let mut visible_width = width;
    let mut visible_height = height;
    if let Ok(size) = unsafe { media.GetBlobSize(&MF_MT_MINIMUM_DISPLAY_APERTURE) } {
        if size as usize != std::mem::size_of::<MFVideoArea>() {
            return Err("Ungültiger Kameraausschnitt.");
        }
        let mut bytes = vec![0; size as usize];
        native(unsafe { media.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut bytes, None) })?;
        let area = unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast::<MFVideoArea>()) };
        if area.OffsetX.value != 0
            || area.OffsetX.fract != 0
            || area.OffsetY.value != 0
            || area.OffsetY.fract != 0
            || area.Area.cx <= 0
            || area.Area.cy <= 0
        {
            return Err("Verschobener Kameraausschnitt nicht unterstützt.");
        }
        visible_width = area.Area.cx as u32;
        visible_height = area.Area.cy as u32;
        if visible_width > width
            || visible_height > height
            || visible_width % 2 != 0
            || visible_height % 2 != 0
        {
            return Err("Ungültiger Kameraausschnitt.");
        }
    }
    let stride = unsafe { media.GetUINT32(&MF_MT_DEFAULT_STRIDE) }.unwrap_or(width) as usize;
    if stride < width as usize || stride > 4096 {
        return Err("Videozeilenlänge überschreitet das Empfangslimit.");
    }
    let color = Color::from_media_type(media);
    Ok(Format {
        width,
        height,
        visible_width,
        visible_height,
        stride,
        color,
        missing_transfer: color::missing(media),
        lenient: color::lenient(media, Color::Unknown),
    })
}
pub(super) struct Decoder {
    transform: IMFTransform,
    input: u32,
    output: u32,
    format: Option<Format>,
    timing: super::timing::Pending,
    colors: color::Sources,
    _runtime: Runtime,
}
impl Decoder {
    pub(super) fn new() -> Result<Self> {
        let runtime = Runtime::new()?;
        let transform: IMFTransform =
            native(unsafe { CoCreateInstance(&CMSH264DecoderMFT, None, CLSCTX_INPROC_SERVER) })?;
        let codec: ICodecAPI = native(transform.cast())?;
        unsafe {
            // H.264 decoder uses UI4 for low latency (unlike the encoder).
            native(codec.SetValue(&CODECAPI_AVLowLatencyMode, &VARIANT::from(1u32)))?;
            native(codec.SetValue(&CODECAPI_AVDecNumWorkerThreads, &VARIANT::from(2i32)))?;
            let attributes = native(transform.GetAttributes())?;
            native(attributes.SetUINT32(&CODECAPI_AVDecVideoMaxCodedWidth, port::MAX_WIDTH))?;
            native(attributes.SetUINT32(&CODECAPI_AVDecVideoMaxCodedHeight, port::MAX_HEIGHT))?;
        }
        let (mut inputs, mut outputs) = (0, 0);
        native(unsafe { transform.GetStreamCount(&mut inputs, &mut outputs) })?;
        if inputs != 1 || outputs != 1 {
            return Err("Unerwartete H.264-Dekoderstreams.");
        }
        let (mut input, mut output) = ([0], [0]);
        if let Err(error) = unsafe { transform.GetStreamIDs(&mut input, &mut output) } {
            if error.code() != E_NOTIMPL {
                return Err("H.264-Dekoderstream fehlt.");
            }
        }
        Ok(Self {
            transform,
            input: input[0],
            output: output[0],
            format: None,
            timing: super::timing::Pending::default(),
            colors: color::Sources::default(),
            _runtime: runtime,
        })
    }
    fn start(&mut self, width: u32, height: u32) -> Result<()> {
        let media = native(unsafe { MFCreateMediaType() })?;
        unsafe {
            native(media.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video))?;
            native(media.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264))?;
            native(media.SetUINT64(
                &MF_MT_FRAME_SIZE,
                u64::from(width) << 32 | u64::from(height),
            ))?;
            native(media.SetUINT64(&MF_MT_FRAME_RATE, 30u64 << 32 | 1))?;
            native(media.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1u64 << 32 | 1))?;
            native(media.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32))?;
            native(self.transform.SetInputType(self.input, &media, 0))?;
        }
        self.format = Some(output_type(&self.transform, self.output)?);
        unsafe {
            native(
                self.transform
                    .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0),
            )?;
            if native(
                self.transform
                    .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0),
            )
            .is_err()
            {
                let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
                let _ = self
                    .transform
                    .ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
                return Err("H.264-Dekoderstart fehlgeschlagen.");
            }
        }
        Ok(())
    }
    fn drain(&mut self, display: bool) -> Result<Option<port::Frame>> {
        let mut frame = None;
        for _ in 0..8 {
            let info = native(unsafe { self.transform.GetOutputStreamInfo(self.output) })?;
            if info.cbSize as usize > MAX_BUFFER {
                return Err("Dekoderpuffer zu groß.");
            }
            let provided = info.dwFlags
                & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32
                    | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0 as u32)
                != 0;
            let mut out = Output(MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: self.output,
                pSample: ManuallyDrop::new(if provided {
                    None
                } else {
                    Some(sample(info.cbSize, info.cbAlignment)?)
                }),
                ..Default::default()
            });
            let mut status = 0;
            match unsafe {
                self.transform
                    .ProcessOutput(0, std::slice::from_mut(&mut out.0), &mut status)
            } {
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => {
                    return Ok(frame);
                }
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    self.format = Some(output_type(&self.transform, self.output)?);
                    continue;
                }
                result => native(result)?,
            }
            if status != 0 || out.0.dwStatus & 0x300 != 0 {
                return Err("Unerwarteter H.264-Ausgabestatus.");
            }
            let sample = out.0.pSample.as_ref().ok_or("Dekoderbild fehlt.")?;
            let token = unsafe { sample.GetSampleTime() }
                .map_err(|_| "H.264-Ausgabe ohne Zeitzuordnung.")?;
            // Resolve even skipped images, and before copying pixels. The
            // output may belong to an earlier input or to a pre-retry drain.
            let timing = self.timing.output(token)?;
            let source_color = self.colors.output(token)?;
            if display && timing.fresh(std::time::Instant::now()) {
                let mut format = self.format.ok_or("Dekoderformat fehlt.")?;
                format.color = color::resolve(format.color, format.missing_transfer, source_color);
                if format.color == Color::Unknown {
                    // Explicit SPS facts first, then the decoder type leniently.
                    format.color = if source_color != Color::Unknown {
                        source_color
                    } else {
                        format.lenient
                    };
                }
                let mut decoded = pixels(sample, format)?;
                decoded.timing = Some(timing);
                frame = Some(decoded);
            }
        }
        Err("Zu viele H.264-Ausgaben je Eingabebild.")
    }
}
fn output_type(transform: &IMFTransform, output: u32) -> Result<Format> {
    for index in 0..32 {
        let media = native(unsafe { transform.GetOutputAvailableType(output, index) })?;
        if unsafe { media.GetGUID(&MF_MT_SUBTYPE) }.ok() != Some(MFVideoFormat_NV12) {
            continue;
        }
        let format = format(&media)?;
        native(unsafe { transform.SetOutputType(output, &media, 0) })?;
        return Ok(format);
    }
    Err("Keine begrenzte NV12-Dekoderausgabe verfügbar.")
}
fn pixels(sample: &IMFSample, format: Format) -> Result<port::Frame> {
    let buffer = native(unsafe { sample.ConvertToContiguousBuffer() })?;
    let raw;
    let stride;
    if let Ok(two) = buffer.cast::<IMF2DBuffer>() {
        let size = native(unsafe { two.GetContiguousLength() })? as usize;
        let expected = format.width as usize * format.height as usize * 3 / 2;
        if size != expected || size > MAX_BUFFER {
            return Err("Ungültige NV12-Bildlänge.");
        }
        let mut bytes = vec![0; size];
        native(unsafe { two.ContiguousCopyTo(&mut bytes) })?;
        raw = bytes;
        stride = format.width as usize;
    } else {
        let (mut pointer, mut capacity, mut length) = (std::ptr::null_mut(), 0, 0);
        native(unsafe { buffer.Lock(&mut pointer, Some(&mut capacity), Some(&mut length)) })?;
        let _lock = Locked(&buffer);
        let expected = format.stride * format.height as usize * 3 / 2;
        if pointer.is_null()
            || length > capacity
            || length as usize > MAX_BUFFER
            || (length as usize) < expected
        {
            return Err("Ungültiger NV12-Bildpuffer.");
        }
        raw = unsafe { std::slice::from_raw_parts(pointer, expected) }.to_vec();
        stride = format.stride;
    }
    // Strip row padding and the decoder's bottom crop before reusing the
    // explicit-metadata color conversion used by the capture thumbnail.
    let (w, h) = (
        format.visible_width as usize,
        format.visible_height as usize,
    );
    let mut nv12 = Vec::with_capacity(w * h * 3 / 2);
    for y in 0..h {
        nv12.extend(&raw[y * stride..y * stride + w]);
    }
    let uv = stride * format.height as usize;
    for y in 0..h / 2 {
        nv12.extend(&raw[uv + y * stride..uv + y * stride + w]);
    }
    let thumb = preview::thumbnail_within(
        Settings {
            width: w as u32,
            height: h as u32,
            rate_num: 30,
            rate_den: 1,
            bitrate: 100_000,
        },
        format.color,
        &nv12,
        super::display_target(),
    )
    .ok_or("Ungültiges Vorschaubild.")?;
    Ok(port::Frame {
        width: thumb.width,
        height: thumb.height,
        rgb: thumb.rgb,
        monochrome: thumb.monochrome,
        timing: None,
        presentation: None,
    })
}
impl super::Decoder for Decoder {
    fn decode(&mut self, unit: &port::Unit, display: bool) -> Result<Option<port::Frame>> {
        if unit.bytes.is_empty() || unit.bytes.len() > port::MAX_UNIT {
            return Err("Ungültiges H.264-Eingabebild.");
        }
        let mut dimensions = None;
        let mut source_color = self.colors.current();
        // A Constrained Baseline SPS without a reorder bound is completed
        // (see video_display_sps); every other byte is passed on unchanged.
        let mut completed = None;
        let nals = video_encoder::nals(&unit.bytes).map_err(|_| "Ungültige H.264-Startcodes.")?;
        for nal in &nals {
            if nal[0] & 31 == 7 {
                if dimensions.is_some() {
                    return Err("Mehrdeutige H.264-SPS-Farbzuordnung.");
                }
                dimensions = Some(
                    localtake_native_core::h264_receive::dimensions(nal)
                        .map_err(|_| "Kameraformat außerhalb H.264 Baseline bis 3840×2160.")?,
                );
                source_color = color::sps(nal);
                completed = super::sps::without_reordering(nal);
            }
        }
        let input = match completed {
            Some(sps) => {
                let mut bytes = Vec::with_capacity(unit.bytes.len() + 16);
                for nal in &nals {
                    bytes.extend([0, 0, 0, 1]);
                    bytes.extend(if nal[0] & 31 == 7 { &sps[..] } else { nal });
                }
                std::borrow::Cow::Owned(bytes)
            }
            None => std::borrow::Cow::Borrowed(&unit.bytes[..]),
        };
        if input.len() > port::MAX_UNIT {
            return Err("Ungültiges H.264-Eingabebild.");
        }
        if self.format.is_none() {
            let (w, h) = dimensions.ok_or("Erstes Kamerabild benötigt SPS.")?;
            self.start(w, h)?;
        }
        let sample = sample(input.len() as u32, 0)?;
        let buffer = native(unsafe { sample.GetBufferByIndex(0) })?;
        let (mut pointer, mut capacity) = (std::ptr::null_mut(), 0);
        native(unsafe { buffer.Lock(&mut pointer, Some(&mut capacity), None) })?;
        {
            let _lock = Locked(&buffer);
            if pointer.is_null() || capacity < input.len() as u32 {
                return Err("H.264-Eingabepuffer fehlt.");
            }
            unsafe {
                std::ptr::copy_nonoverlapping(input.as_ptr(), pointer, input.len());
            }
        }
        native(unsafe { buffer.SetCurrentLength(input.len() as u32) })?;
        // Unique per-decoder processing token; real source time stays in the
        // bounded association table and is read back from the actual output.
        let token = self.timing.input_time()?;
        native(unsafe { sample.SetSampleTime(token) })?;
        native(unsafe { sample.SetSampleDuration(super::timing::STEP) })?;
        let mut frame = None;
        match unsafe { self.transform.ProcessInput(self.input, &sample, 0) } {
            Err(e) if e.code() == MF_E_NOTACCEPTING => {
                frame = self.drain(display)?;
                native(unsafe { self.transform.ProcessInput(self.input, &sample, 0) })?;
            }
            result => native(result)?,
        }
        self.timing.accepted(token, unit)?;
        self.colors.accepted(token, source_color)?;
        Ok(self.drain(display)?.or(frame))
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            let _ = self
                .transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/windows-web-color/decoder_tests.rs"]
mod color_evidence;
