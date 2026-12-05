use super::{Config, Error, MAX_PACKET, Packet, Result, Settings, Time, Timeline};
use ::windows::{
    Win32::{
        Foundation::E_NOTIMPL,
        Media::MediaFoundation::*,
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            Variant::VARIANT,
        },
    },
    core::{GUID, Interface},
};
use std::{marker::PhantomData, mem::ManuallyDrop, ptr, rc::Rc};

fn native<T>(step: &'static str, value: ::windows::core::Result<T>) -> Result<T> {
    value.map_err(|e| Error::Platform(step, e.code().0))
}

/// Last field of Encoder: transform and buffers are dropped before MF/COM.
struct Runtime {
    mf: bool,
    _owner: PhantomData<Rc<()>>,
}
impl Runtime {
    fn new() -> Result<Self> {
        native(
            "Encoder-COM",
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok(),
        )?;
        let mut runtime = Self {
            mf: false,
            _owner: PhantomData,
        };
        native("Encoder-Media-Foundation", unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_LITE)
        })?;
        runtime.mf = true;
        Ok(runtime)
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        if self.mf {
            let _ = unsafe { MFShutdown() };
        }
        unsafe { CoUninitialize() };
    }
}

struct Locked<'a> {
    buffer: &'a IMFMediaBuffer,
    pointer: *mut u8,
    capacity: u32,
    length: u32,
    locked: bool,
}
impl<'a> Locked<'a> {
    fn new(buffer: &'a IMFMediaBuffer) -> Result<Self> {
        let mut lock = Self {
            buffer,
            pointer: ptr::null_mut(),
            capacity: 0,
            length: 0,
            locked: false,
        };
        native("Videopuffer sperren", unsafe {
            buffer.Lock(
                &mut lock.pointer,
                Some(&mut lock.capacity),
                Some(&mut lock.length),
            )
        })?;
        lock.locked = true;
        if lock.pointer.is_null() || lock.length > lock.capacity {
            return Err(Error::Limit);
        }
        Ok(lock)
    }
    fn unlock(mut self) -> Result<()> {
        native("Videopuffer freigeben", unsafe { self.buffer.Unlock() })?;
        self.locked = false;
        Ok(())
    }
}
impl Drop for Locked<'_> {
    fn drop(&mut self) {
        if self.locked {
            let _ = unsafe { self.buffer.Unlock() };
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

fn sample_buffer(size: u32, alignment: u32) -> Result<IMFSample> {
    if size == 0
        || size as usize > MAX_PACKET
        || alignment > 4096
        || alignment > 0 && !alignment.is_power_of_two()
    {
        return Err(Error::Limit);
    }
    let buffer = if alignment == 0 {
        native("Videopuffer", unsafe { MFCreateMemoryBuffer(size) })?
    } else {
        native("Ausgerichteter Videopuffer", unsafe {
            MFCreateAlignedMemoryBuffer(size, alignment - 1)
        })?
    };
    let sample = native("Videosample", unsafe { MFCreateSample() })?;
    native("Videosample-Puffer", unsafe { sample.AddBuffer(&buffer) })?;
    Ok(sample)
}

#[derive(Clone, Copy)]
enum ScreenColor {
    Bt709,
    Srgb,
}
impl ScreenColor {
    fn transfer(self) -> u32 {
        match self {
            Self::Bt709 => MFVideoTransFunc_709.0 as u32,
            Self::Srgb => MFVideoTransFunc_sRGB.0 as u32,
        }
    }
}
fn media_type(
    settings: Settings,
    subtype: GUID,
    screen: Option<ScreenColor>,
) -> Result<IMFMediaType> {
    let media = native("Videomedientyp", unsafe { MFCreateMediaType() })?;
    unsafe {
        native(
            "Video-Haupttyp",
            media.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video),
        )?;
        native("Video-Untertyp", media.SetGUID(&MF_MT_SUBTYPE, &subtype))?;
        native(
            "Bildgröße",
            media.SetUINT64(
                &MF_MT_FRAME_SIZE,
                u64::from(settings.width) << 32 | u64::from(settings.height),
            ),
        )?;
        native(
            "Bildratenhinweis",
            media.SetUINT64(
                &MF_MT_FRAME_RATE,
                u64::from(settings.rate_num) << 32 | u64::from(settings.rate_den),
            ),
        )?;
        native(
            "Pixelverhältnis",
            media.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1u64 << 32 | 1),
        )?;
        native(
            "Progressives Video",
            media.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32),
        )?;
        native(
            "NV12-Pegelbereich",
            media.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32),
        )?;
        if let Some(screen) = screen {
            // Originals use BT.709. Windows live explicitly converts its small
            // source-derived tap to sRGB; the attributes describe those pixels.
            native(
                "Screen-Primärfarben",
                media.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32),
            )?;
            native(
                "Screen-Transfer",
                media.SetUINT32(&MF_MT_TRANSFER_FUNCTION, screen.transfer()),
            )?;
            native(
                "Screen-Matrix",
                media.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32),
            )?;
            native(
                "Screen-Chromaposition",
                media.SetUINT32(
                    &MF_MT_VIDEO_CHROMA_SITING,
                    (MFVideoChromaSubsampling_MPEG1.0
                        | MFVideoChromaSubsampling_ProgressiveChroma.0) as u32,
                ),
            )?;
        }
    }
    Ok(media)
}
fn confirm_screen_color(media: &IMFMediaType, screen: ScreenColor) -> Result<()> {
    for (key, expected) in [
        (MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32),
        (MF_MT_TRANSFER_FUNCTION, screen.transfer()),
        (MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32),
        (MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32),
        (
            MF_MT_VIDEO_CHROMA_SITING,
            (MFVideoChromaSubsampling_MPEG1.0 | MFVideoChromaSubsampling_ProgressiveChroma.0)
                as u32,
        ),
    ] {
        if native("Screen-Farbvertrag", unsafe { media.GetUINT32(&key) })? != expected {
            return Err(Error::Input);
        }
    }
    Ok(())
}

/// Synchronous Microsoft H.264 transform; no DXGI/hardware selection or capture.
/// Construct, feed, drain and drop on one owned MTA thread (intentionally !Send).
pub(crate) struct Encoder {
    transform: IMFTransform,
    settings: Settings,
    input_id: u32,
    output_id: u32,
    input_alignment: u32,
    config: Config,
    timeline: Timeline,
    failed: bool,
    drained: bool,
    _runtime: Runtime,
}
impl Encoder {
    pub(crate) fn new(settings: Settings) -> Result<Self> {
        Self::new_for(settings, None)
    }
    pub(crate) fn new_screen_sdr(settings: Settings) -> Result<Self> {
        Self::new_for(settings, Some(ScreenColor::Bt709))
    }
    pub(crate) fn new_screen_live_srgb(settings: Settings) -> Result<Self> {
        // Live H.264 up to level 5.1 (core send check and every native
        // receiver): at most 3840x2160, chosen by the live rate steps.
        if settings.width > 3840 || settings.height > 2160 {
            return Err(Error::Input);
        }
        Self::new_for(settings, Some(ScreenColor::Srgb))
    }
    fn new_for(settings: Settings, screen: Option<ScreenColor>) -> Result<Self> {
        settings.frame_bytes()?;
        let runtime = Runtime::new()?;
        let transform: IMFTransform = native("Microsoft-H.264-Encoder", unsafe {
            CoCreateInstance(&CMSH264EncoderMFT, None, CLSCTX_INPROC_SERVER)
        })?;
        let codec: ICodecAPI = native("H.264-Codecsteuerung", transform.cast())?;
        unsafe {
            native(
                "Encoder-Threadlimit",
                codec.SetValue(&CODECAPI_AVEncNumWorkerThreads, &VARIANT::from(2u32)),
            )?;
            native(
                "Encoder-Latenzmodus",
                codec.SetValue(&CODECAPI_AVLowLatencyMode, &VARIANT::from(true)),
            )?;
            native(
                "B-Frames ausschalten",
                codec.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &VARIANT::from(0u32)),
            )?;
            native(
                "GOP-Größe",
                codec.SetValue(
                    &CODECAPI_AVEncMPVGOPSize,
                    &VARIANT::from(settings.rate_num.div_ceil(settings.rate_den)),
                ),
            )?;
        }
        let (mut inputs, mut outputs) = (0, 0);
        native("Encoderstreams", unsafe {
            transform.GetStreamCount(&mut inputs, &mut outputs)
        })?;
        if inputs != 1 || outputs != 1 {
            return Err(Error::State);
        }
        let (mut input_ids, mut output_ids) = ([0], [0]);
        if let Err(error) = unsafe { transform.GetStreamIDs(&mut input_ids, &mut output_ids) } {
            if error.code() != E_NOTIMPL {
                return Err(Error::Platform("Encoderstream-IDs", error.code().0));
            }
        }
        let (input_id, output_id) = (input_ids[0], output_ids[0]);
        let output = media_type(settings, MFVideoFormat_H264, screen)?;
        unsafe {
            native(
                "H.264-Bitrate",
                output.SetUINT32(&MF_MT_AVG_BITRATE, settings.bitrate),
            )?;
            native(
                "H.264-Baseline",
                output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base.0 as u32),
            )?;
            native(
                "H.264-Ausgabetyp",
                transform.SetOutputType(output_id, &output, 0),
            )?;
        }
        let input = media_type(settings, MFVideoFormat_NV12, screen)?;
        unsafe {
            native(
                "NV12-Zeilenlänge",
                input.SetUINT32(&MF_MT_DEFAULT_STRIDE, settings.width),
            )?;
            native(
                "NV12-Eingabetyp",
                transform.SetInputType(input_id, &input, 0),
            )?;
        }
        let current = native("H.264-Ausgabekonfiguration", unsafe {
            transform.GetOutputCurrentType(output_id)
        })?;
        if let Some(screen) = screen {
            confirm_screen_color(&current, screen)?;
            confirm_screen_color(
                &native("Screen-Eingabekonfiguration", unsafe {
                    transform.GetInputCurrentType(input_id)
                })?,
                screen,
            )?;
        }
        let size = native("SPS-/PPS-Länge", unsafe {
            current.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER)
        })?;
        if size == 0 || size > 65536 {
            return Err(Error::Limit);
        }
        let mut header = vec![0; size as usize];
        let mut written = 0;
        native("SPS/PPS", unsafe {
            current.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut header, Some(&mut written))
        })?;
        if written != size {
            return Err(Error::Bitstream);
        }
        let mut config = Config::from_annex_b(&header)?;
        match screen {
            Some(ScreenColor::Bt709) => config.signal_screen(settings)?,
            Some(ScreenColor::Srgb) => config.signal_screen_srgb(settings)?,
            None => {}
        }
        let mut info = MFT_INPUT_STREAM_INFO::default();
        native("NV12-Pufferanforderung", unsafe {
            transform.GetInputStreamInfo(input_id, &mut info)
        })?;
        if info.cbSize as usize > settings.frame_bytes()? {
            return Err(Error::Limit);
        }
        let started = (|| {
            native("Encoderbeginn", unsafe {
                transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
            })?;
            native("Encoderstreambeginn", unsafe {
                transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
            })
        })();
        if let Err(error) = started {
            let _ = unsafe { transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0) };
            let _ = unsafe { transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0) };
            return Err(error);
        }
        // No fallible operation after moving Runtime: constructor temporaries
        // must release their COM references while MF is still initialized.
        Ok(Self {
            transform,
            settings,
            input_id,
            output_id,
            input_alignment: info.cbAlignment,
            config,
            timeline: Timeline::default(),
            failed: false,
            drained: false,
            _runtime: runtime,
        })
    }
    pub(crate) fn description(&self) -> &[u8] {
        self.config.description()
    }
    /// Exercise delayed codec initialization before recording can be declared
    /// ready. This synthetic picture never reaches an original/live sink. Keep
    /// the transform/runtime alive, discard all input/output and begin a fresh
    /// stream/timeline whose first real picture must be independently decodable.
    pub(crate) fn prime(&mut self) -> Result<()> {
        if self.failed || self.drained || self.timeline.end.is_some() {
            return Err(Error::State);
        }
        let result = (|| {
            let mut bytes = vec![128; self.settings.frame_bytes()?];
            bytes[..self.settings.width as usize * self.settings.height as usize].fill(16);
            let mut produced = 0;
            let mut discard = |_: Packet| {
                produced += 1;
                Ok(())
            };
            self.push(
                &bytes,
                Time {
                    timestamp_us: 0,
                    duration_us: (1_000_000u64 * u64::from(self.settings.rate_den)
                        / u64::from(self.settings.rate_num))
                        as u32,
                },
                &mut discard,
            )?;
            native("Vorbereitungsbild leeren", unsafe {
                self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)
            })?;
            self.output(&mut discard)?;
            if produced != 1 || !self.timeline.empty() {
                return Err(Error::Timing);
            }
            native("Vorbereitungsbild verwerfen", unsafe {
                self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0)
            })?;
            native("Aufnahmestream vorbereiten", unsafe {
                self.transform
                    .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
            })?;
            let codec: ICodecAPI = native("Schlüsselbildsteuerung", self.transform.cast())?;
            native("Erstes Aufnahmebild als Schlüsselbild", unsafe {
                codec.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32))
            })?;
            self.timeline = Timeline::default();
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub(crate) fn push(
        &mut self,
        bytes: &[u8],
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        if self.failed || self.drained {
            return Err(Error::State);
        }
        let result = self.input(bytes, time, sink);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub(crate) fn request_keyframe(&mut self) -> Result<()> {
        if self.failed || self.drained {
            return Err(Error::State);
        }
        let result = self.set_keyframe();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    /// Receiver feedback is best-effort. The periodic IDR can still recover.
    pub(crate) fn request_live_keyframe(&self) -> Result<()> {
        if self.failed || self.drained {
            return Err(Error::State);
        }
        self.set_keyframe()
    }
    fn set_keyframe(&self) -> Result<()> {
        let codec: ICodecAPI = native("H.264-Schlüsselbildsteuerung", self.transform.cast())?;
        native("H.264-Schlüsselbild anfordern", unsafe {
            codec.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32))
        })
    }
    /// Live only: follow the room's congestion estimate while encoding. The
    /// Microsoft H.264 MFT accepts a new mean bitrate between samples; a
    /// refusal leaves the previous rate in place and is not a stream failure.
    pub(crate) fn set_bitrate(&mut self, bitrate: u32) -> Result<()> {
        if self.failed || self.drained {
            return Err(Error::State);
        }
        if bitrate == self.settings.bitrate {
            return Ok(());
        }
        let codec: ICodecAPI = native("H.264-Codecsteuerung", self.transform.cast())?;
        native("H.264-Livebitrate", unsafe {
            codec.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bitrate))
        })?;
        self.settings.bitrate = bitrate;
        Ok(())
    }
    fn input(
        &mut self,
        bytes: &[u8],
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        self.output(sink)?;
        self.timeline.check(time)?;
        if bytes.len() != self.settings.frame_bytes()? {
            return Err(Error::Input);
        }
        let sample = sample_buffer(bytes.len() as u32, self.input_alignment)?;
        let buffer = native("NV12-Puffer", unsafe { sample.GetBufferByIndex(0) })?;
        let lock = Locked::new(&buffer)?;
        if bytes.len() > lock.capacity as usize {
            return Err(Error::Limit);
        }
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), lock.pointer, bytes.len()) };
        lock.unlock()?;
        native("NV12-Länge", unsafe {
            buffer.SetCurrentLength(bytes.len() as u32)
        })?;
        native("NV12-Zeit", unsafe {
            sample.SetSampleTime((time.timestamp_us * 10) as i64)
        })?;
        native("NV12-Dauer", unsafe {
            sample.SetSampleDuration(i64::from(time.duration_us) * 10)
        })?;
        match unsafe { self.transform.ProcessInput(self.input_id, &sample, 0) } {
            Ok(()) => {}
            Err(error) if error.code() == MF_E_NOTACCEPTING => {
                if self.output(sink)? == 0 {
                    return Err(Error::Limit);
                }
                native("Encoder-Eingabewiederholung", unsafe {
                    self.transform.ProcessInput(self.input_id, &sample, 0)
                })?;
            }
            Err(error) => return Err(Error::Platform("Encoder-Eingabe", error.code().0)),
        }
        self.timeline.accepted(time)?;
        self.output(sink)?;
        Ok(())
    }
    fn output(&mut self, sink: &mut impl FnMut(Packet) -> Result<()>) -> Result<usize> {
        let mut produced = 0;
        // NEED_MORE_INPUT ends this synchronous drain; no busy-wait loop.
        for _ in 0..32 {
            let info = native("H.264-Pufferanforderung", unsafe {
                self.transform.GetOutputStreamInfo(self.output_id)
            })?;
            if info.cbSize as usize > MAX_PACKET {
                return Err(Error::Limit);
            }
            let provided = info.dwFlags
                & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32
                    | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0 as u32)
                != 0;
            let sample = if provided {
                None
            } else {
                Some(sample_buffer(info.cbSize, info.cbAlignment)?)
            };
            let mut output = Output(MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: self.output_id,
                pSample: ManuallyDrop::new(sample),
                ..Default::default()
            });
            let mut status = 0;
            let result = unsafe {
                self.transform
                    .ProcessOutput(0, std::slice::from_mut(&mut output.0), &mut status)
            };
            match result {
                Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => {
                    return Ok(produced);
                }
                Err(error) => return Err(Error::Platform("Encoder-Ausgabe", error.code().0)),
                Ok(()) => {}
            }
            if status != 0 || output.0.dwStatus & 0x300 != 0 {
                return Err(Error::State);
            }
            let sample = output.0.pSample.as_ref().ok_or(Error::State)?;
            let timestamp = native("H.264-Zeit", unsafe { sample.GetSampleTime() })?;
            let duration = native("H.264-Dauer", unsafe { sample.GetSampleDuration() })?;
            if let Ok(dts) = unsafe { sample.GetUINT64(&MFSampleExtension_DecodeTimestamp) } {
                if timestamp < 0 || dts != timestamp as u64 {
                    return Err(Error::Timing);
                }
            }
            let length = native("H.264-Länge", unsafe { sample.GetTotalLength() })?;
            if length == 0 || length as usize > MAX_PACKET {
                return Err(Error::Limit);
            }
            let buffer = native("H.264-Puffer", unsafe {
                sample.ConvertToContiguousBuffer()
            })?;
            let lock = Locked::new(&buffer)?;
            if lock.length != length {
                return Err(Error::Bitstream);
            }
            let (bytes, key) = self.config.packet(unsafe {
                std::slice::from_raw_parts(lock.pointer, lock.length as usize)
            })?;
            lock.unlock()?;
            if let Ok(clean) = unsafe { sample.GetUINT32(&MFSampleExtension_CleanPoint) } {
                if (clean != 0) != key {
                    return Err(Error::Bitstream);
                }
            }
            let time = self.timeline.output(timestamp, duration, key)?;
            sink(Packet {
                timestamp_us: time.timestamp_us,
                duration_us: time.duration_us,
                key,
                bytes,
            })?;
            produced += 1;
        }
        Err(Error::Limit)
    }
    pub(crate) fn finish(&mut self, sink: &mut impl FnMut(Packet) -> Result<()>) -> Result<()> {
        if self.failed || self.drained {
            return Err(Error::State);
        }
        let result = (|| {
            native("Encoderstreamende", unsafe {
                self.transform
                    .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, self.input_id as usize)
            })?;
            native("Encoder leeren", unsafe {
                self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)
            })?;
            self.output(sink)?;
            if !self.timeline.empty() {
                return Err(Error::Timing);
            }
            native("Encoderende", unsafe {
                self.transform
                    .ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0)
            })?;
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        } else {
            self.drained = true;
        }
        result
    }
}
impl Drop for Encoder {
    fn drop(&mut self) {
        if !self.drained {
            let _ = unsafe { self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0) };
            let _ = unsafe {
                self.transform
                    .ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0)
            };
        }
    }
}
