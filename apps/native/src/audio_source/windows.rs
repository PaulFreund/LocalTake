//! Event-driven, shared-mode input on one owned COM thread. No loopback,
//! implicit default device, format conversion by WASAPI or background polling.
use super::{
    CaptureStart, Control, Correlation, Error, Format, LiveTimeline, Packet, Result, Timeline,
    audio_worker,
};
use ::windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Media::Audio::{
            AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, DEVICE_STATE_ACTIVE,
            IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, IMMEndpoint,
            MMDeviceEnumerator, WAVEFORMATEX, eCapture,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize,
            },
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            Threading::{CreateEventW, SetEvent, WaitForMultipleObjects},
        },
    },
    core::{Interface, PCWSTR},
};
use std::{
    marker::PhantomData,
    rc::Rc,
    time::{Duration, Instant},
};

fn native<T>(step: &'static str, value: ::windows::core::Result<T>) -> Result<T> {
    // HRESULT only: Windows error text can contain a private endpoint ID.
    value.map_err(|e| Error::Platform(step, e.code().0))
}
pub(super) struct Event(HANDLE);
// Kernel event handles support cross-thread SetEvent/wait. Arc<Mailbox> keeps
// the handle alive until both the source owner and its provider have returned.
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Event {
    pub(super) fn new(manual: bool) -> Result<Self> {
        native("Audioereignis", unsafe {
            CreateEventW(None, manual, false, PCWSTR::null())
        })
        .map(Self)
    }
    pub(super) fn signal(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }
}
impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}
struct Apartment(PhantomData<Rc<()>>);
impl Apartment {
    fn new() -> Result<Self> {
        native(
            "Audio-COM",
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok(),
        )?;
        Ok(Self(PhantomData))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
struct MixFormat(*mut WAVEFORMATEX);
impl MixFormat {
    fn parse(&self) -> Result<Format> {
        if self.0.is_null() {
            return Err(Error::Input);
        }
        // GetMixFormat owns at least WAVEFORMATEX followed by cbSize bytes.
        // Parse bytes rather than referencing fields of the packed structure.
        let header = unsafe { std::slice::from_raw_parts(self.0.cast::<u8>(), 18) };
        let length = 18 + usize::from(u16::from_le_bytes([header[16], header[17]]));
        if length > 4096 {
            return Err(Error::Input);
        }
        Format::parse(unsafe { std::slice::from_raw_parts(self.0.cast::<u8>(), length) })
    }
}
impl Drop for MixFormat {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) };
    }
}
struct Running<'a> {
    client: &'a IAudioClient,
    started: bool,
}
impl Running<'_> {
    fn stop(&mut self) -> Result<()> {
        if self.started {
            self.started = false;
            native("Mikrofon stoppen", unsafe { self.client.Stop() })?;
        }
        Ok(())
    }
}
impl Drop for Running<'_> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn correlation(origin: Instant) -> Result<Correlation> {
    let mut frequency = 0;
    native("QPC-Frequenz", unsafe {
        QueryPerformanceFrequency(&mut frequency)
    })?;
    let before = Instant::now();
    let mut counter = 0;
    native("Audio-QPC", unsafe {
        QueryPerformanceCounter(&mut counter)
    })?;
    let after = Instant::now();
    if counter <= 0 || frequency <= 0 {
        return Err(Error::Timestamp);
    }
    let hns = u64::try_from(counter as u128 * 10_000_000 / frequency as u128)
        .map_err(|_| Error::Timestamp)?;
    Correlation::new(origin, before, hns, after)
}
fn wait_audio(control: &Control, audio: &Event, timeout_ms: u32) -> Result<bool> {
    let event = unsafe {
        WaitForMultipleObjects(&[control.mailbox.stop_event.0, audio.0], false, timeout_ms)
    };
    if event == WAIT_OBJECT_0 {
        return Ok(false);
    }
    if event.0 == WAIT_OBJECT_0.0 + 1 {
        return Ok(true);
    }
    if event == WAIT_TIMEOUT {
        return Err(Error::Timeout);
    }
    if event == WAIT_FAILED {
        return Err(Error::Platform(
            "Mikrofonereignis abwarten",
            ::windows::core::Error::from_thread().code().0,
        ));
    }
    Err(Error::Input)
}
struct Buffer<'a> {
    capture: &'a IAudioCaptureClient,
    frames: u32,
    released: bool,
}
impl Buffer<'_> {
    fn release(&mut self) -> Result<()> {
        self.released = true;
        native("Audiopaket freigeben", unsafe {
            self.capture.ReleaseBuffer(self.frames)
        })
    }
}
impl Drop for Buffer<'_> {
    fn drop(&mut self) {
        if !self.released {
            let _ = self.release();
        }
    }
}
enum Feed {
    Recording(Timeline, audio_worker::Input),
    Live(LiveTimeline),
}
impl Feed {
    fn push(&mut self, packet: Packet<'_>, now: Instant) -> Result<()> {
        match self {
            Self::Recording(timeline, samples) => timeline.push(samples, packet, now),
            Self::Live(timeline) => timeline.push(packet, now),
        }
    }
}
fn drain(
    capture: &IAudioCaptureClient,
    format: Format,
    buffer_frames: u32,
    feed: &mut Feed,
    now: impl Fn() -> Instant,
) -> Result<u32> {
    let mut total = 0u32;
    // Do not spin forever if a driver never reports an empty endpoint buffer.
    for _ in 0..256 {
        let next = native("Audiopaketgröße", unsafe { capture.GetNextPacketSize() })?;
        if next == 0 {
            return Ok(total);
        }
        if next > buffer_frames {
            return Err(Error::Input);
        }
        format.packet_bytes(next)?;
        let (mut data, mut frames, mut flags, mut position, mut qpc) =
            (std::ptr::null_mut(), 0, 0, 0, 0);
        native("Audiopaket lesen", unsafe {
            capture.GetBuffer(
                &mut data,
                &mut frames,
                &mut flags,
                Some(&mut position),
                Some(&mut qpc),
            )
        })?;
        if frames == 0 {
            return Ok(total);
        }
        let mut buffer = Buffer {
            capture,
            frames,
            released: false,
        };
        let result = (|| {
            if frames > buffer_frames {
                return Err(Error::Input);
            }
            total = total
                .checked_add(frames)
                .filter(|n| *n <= buffer_frames.saturating_mul(2))
                .ok_or(Error::Input)?;
            let length = format.packet_bytes(frames)?;
            let bytes = if flags & super::timeline::SILENT != 0 {
                None
            } else {
                if data.is_null() {
                    return Err(Error::Input);
                }
                Some(unsafe { std::slice::from_raw_parts(data.cast_const(), length) })
            };
            feed.push(
                Packet {
                    position,
                    qpc_hns: qpc,
                    frames,
                    flags,
                    bytes,
                },
                now(),
            )
        })();
        // GetBuffer/ReleaseBuffer always alternate on this same owner thread,
        // including failed conversion/timestamps/queue admission.
        let released = buffer.release();
        result?;
        released?;
    }
    Err(Error::Input)
}

pub(super) fn run(id: &str, control: Control) -> Result<()> {
    let _apartment = Apartment::new()?;
    // Capture periods are ~10 ms; keep this thread on time under load.
    let _pro_audio = crate::mmcss::ProAudio::enter();
    if control.stopped() {
        return Ok(());
    }
    // Event must outlive every IAudioClient/service reference.
    let audio_event = Event::new(false)?;
    let enumerator: IMMDeviceEnumerator = native("Audiogerätezugang", unsafe {
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)
    })?;
    let id = id.encode_utf16().chain([0]).collect::<Vec<_>>();
    let device = native("Freigegebenes Mikrofon öffnen", unsafe {
        enumerator.GetDevice(PCWSTR(id.as_ptr()))
    })?;
    let endpoint: IMMEndpoint = native("Mikrofonrichtung", device.cast())?;
    if native("Mikrofonrichtung", unsafe { endpoint.GetDataFlow() })? != eCapture
        || native("Mikrofonzustand", unsafe { device.GetState() })? != DEVICE_STATE_ACTIVE
    {
        return Err(Error::Unavailable);
    }
    if control.stopped() {
        return Ok(());
    }
    let client: IAudioClient = native("Mikrofon aktivieren", unsafe {
        device.Activate(CLSCTX_INPROC_SERVER, None)
    })?;
    let mix = MixFormat(native("Mikrofon-Mixformat", unsafe {
        client.GetMixFormat()
    })?);
    let format = mix.parse()?;
    if control.stopped() {
        return Ok(());
    }
    // Native engine rate/channels; deliberately no AUTOCONVERTPCM/SRC flags.
    native("Mikrofon vorbereiten", unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            0,
            0,
            mix.0,
            None,
        )
    })?;
    native("Mikrofonereignis binden", unsafe {
        client.SetEventHandle(audio_event.0)
    })?;
    let buffer_frames = native("Mikrofonpuffergröße", unsafe { client.GetBufferSize() })?;
    format.packet_bytes(buffer_frames)?;
    let capture: IAudioCaptureClient =
        native("Mikrofon-Paketleser", unsafe { client.GetService() })?;
    if !control.prepared(format)? {
        return Ok(());
    }
    let Some(start) = control.wait_capture() else {
        return Ok(());
    };
    if let CaptureStart::Recording(start) = &start {
        if !control.wait_until(
            control.plan.origin() + Duration::from_secs_f64(start.take.local_start_ms() / 1000.),
        ) {
            return Ok(());
        }
    }
    let result = (|| {
        let correlation = correlation(control.plan.origin())?;
        let mut feed = match &start {
            CaptureStart::Recording(start) => {
                let mut timeline = Timeline::new(start.take.clone(), format, correlation)?;
                timeline.observe(start.observer.clone());
                Feed::Recording(timeline, start.samples.clone())
            }
            CaptureStart::Live(observer) => Feed::Live(LiveTimeline::new(
                control.plan.origin(),
                format,
                correlation,
                observer.clone(),
            )?),
        };
        if control.stopped() {
            return Ok(());
        }
        native("Mikrofon starten", unsafe { client.Start() })?;
        let mut running = Running {
            client: &client,
            started: true,
        };
        let result = (|| {
            if !control.running()? {
                return Ok(());
            }
            let mut empty = 0;
            while !control.stopped() {
                if !wait_audio(&control, &audio_event, 2000)? {
                    break;
                }
                if drain(&capture, format, buffer_frames, &mut feed, Instant::now)? == 0 {
                    empty += 1;
                    if empty > 64 {
                        return Err(Error::Timeout);
                    }
                } else {
                    empty = 0;
                }
            }
            Ok(())
        })();
        let stopped = running.stop();
        result?;
        stopped?;
        // Stop freezes the stream; retain its already captured tail before the
        // caller seals WAV workers. Bounded by the negotiated endpoint buffer.
        if matches!(feed, Feed::Recording(..)) {
            drain(&capture, format, buffer_frames, &mut feed, Instant::now)?;
        }
        Ok(())
    })();
    if result.is_err() {
        if let CaptureStart::Recording(start) = &start {
            start.samples.fail(audio_worker::Error::Interrupted);
        }
    }
    result
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
