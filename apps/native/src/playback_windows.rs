//! Windows default render endpoint (console role), shared/event mode. The
//! communications role would make Windows duck all other sounds by default.
//! All COM calls and every GetBuffer/ReleaseBuffer pair stay on this thread.
use super::{DevicePosition, Output, PCM, Position, RATE, Result, Signal};
#[path = "playback_clock_windows.rs"]
mod clock;
use ::windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, PROPERTYKEY, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            AUDCLNT_STREAMFLAGS_NOPERSIST, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE,
            EDataFlow, ERole, IAudioClient, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator,
            IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, WAVEFORMATEX,
            eConsole, eRender,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            Threading::{CreateEventW, SetEvent, WaitForMultipleObjects},
        },
    },
    core::{PCWSTR, implement},
};
use std::{
    marker::PhantomData,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

pub(super) struct Event(HANDLE);
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Event {
    pub(super) fn new(manual: bool) -> Result<Self> {
        unsafe { CreateEventW(None, manual, false, PCWSTR::null()) }
            .map(Self)
            .map_err(|_| "Audioausgabeereignis nicht verfügbar.")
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
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
struct DefaultChanged {
    pending: AtomicBool,
    wake: Event,
}
#[implement(IMMNotificationClient)]
struct Listener(Arc<DefaultChanged>);
impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        _: &PCWSTR,
    ) -> ::windows::core::Result<()> {
        if flow == eRender && role == eConsole {
            self.0.pending.store(true, Ordering::Release);
            self.0.wake.signal();
        }
        Ok(())
    }
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> ::windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> ::windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> ::windows::core::Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> ::windows::core::Result<()> {
        Ok(())
    }
}
struct DefaultRoute {
    enumerator: IMMDeviceEnumerator,
    listener: IMMNotificationClient,
    changed: Arc<DefaultChanged>,
    endpoint: String,
}
impl DefaultRoute {
    fn open(enumerator: IMMDeviceEnumerator) -> Result<(IMMDevice, Self)> {
        let changed = Arc::new(DefaultChanged {
            pending: false.into(),
            wake: Event::new(false)?,
        });
        let listener = Listener(changed.clone()).into();
        native(unsafe { enumerator.RegisterEndpointNotificationCallback(&listener) })?;
        let mut route = Self {
            enumerator,
            listener,
            changed,
            endpoint: String::new(),
        };
        // Subscribe first so a default change during startup is observed too.
        let device = route.device()?;
        route.endpoint = Self::endpoint(&device)?;
        Ok((device, route))
    }
    fn device(&self) -> Result<IMMDevice> {
        native(unsafe { self.enumerator.GetDefaultAudioEndpoint(eRender, eConsole) })
    }
    fn endpoint(device: &IMMDevice) -> Result<String> {
        crate::devices::endpoint_id(device).map_err(|_| "Windows-Standardausgang nicht bestimmbar.")
    }
    fn changed(&self, after_error: bool) -> Result<bool> {
        if self.changed.pending.swap(false, Ordering::AcqRel) || after_error {
            return Ok(Self::endpoint(&self.device()?)? != self.endpoint);
        }
        Ok(false)
    }
}
impl Drop for DefaultRoute {
    fn drop(&mut self) {
        let _ = unsafe {
            self.enumerator
                .UnregisterEndpointNotificationCallback(&self.listener)
        };
    }
}
struct Render {
    // Explicit Drop stops/resets first. COM services then drop before event/apartment.
    render: IAudioRenderClient,
    clock: Option<clock::Clock>,
    client: IAudioClient,
    frames: u32,
    /// Fill level kept in the endpoint buffer (see TARGET_MS).
    target: u32,
    submitted: u64,
    position: Option<Position>,
    event: Event,
    signal: Arc<Signal>,
    name: Option<String>,
    default: Option<DefaultRoute>,
    /// The 30 ms fill target needs this output thread on time (MMCSS).
    _pro_audio: crate::mmcss::ProAudio,
    _apartment: Apartment,
}
fn native<T>(v: ::windows::core::Result<T>) -> Result<T> {
    v.map_err(
        |_| "Windows-Audioausgabe fehlgeschlagen. Standardausgabe und Geräteverbindung prüfen.",
    )
}
pub(super) fn open(signal: Arc<Signal>, chosen: Option<String>) -> Result<Box<dyn Output>> {
    native(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok())?;
    let apartment = Apartment(PhantomData);
    let event = Event::new(false)?;
    let enumerator: IMMDeviceEnumerator =
        native(unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) })?;
    // A chosen endpoint never falls back to the default: a missing device
    // reports an error instead of playing somewhere else.
    let (device, default) = match chosen {
        Some(id) => {
            let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
            let device = unsafe { enumerator.GetDevice(PCWSTR(wide.as_ptr())) }.map_err(|_| {
                "Gewählter Audioausgang nicht verfügbar. Geräteliste neu laden oder Standardausgabe wählen."
            })?;
            (device, None)
        }
        None => {
            let (device, route) = DefaultRoute::open(enumerator)?;
            (device, Some(route))
        }
    };
    let name = crate::devices::endpoint_name(&device);
    let client: IAudioClient = native(unsafe { device.Activate(CLSCTX_INPROC_SERVER, None) })?;
    let format = WAVEFORMATEX {
        wFormatTag: 3,
        nChannels: 2,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    native(unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
                | AUDCLNT_STREAMFLAGS_NOPERSIST,
            1_000_000,
            0,
            &format,
            None,
        )
    })?;
    native(unsafe { client.SetEventHandle(event.0) })?;
    let frames = native(unsafe { client.GetBufferSize() })?;
    if frames == 0 || frames as usize > PCM {
        return Err("Windows-Audioausgabepuffer außerhalb des Livebudgets.");
    }
    let target = fill_target(&client, frames);
    let render: IAudioRenderClient = native(unsafe { client.GetService() })?;
    let clock = clock::Clock::open(&client);
    // Prime with explicit output silence up to the fill target only; these
    // are no recording samples.
    native(unsafe { render.GetBuffer(target) })?;
    native(unsafe { render.ReleaseBuffer(target, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) })?;
    if signal.stopped() {
        return Err("Audioausgabe abgebrochen.");
    }
    native(unsafe { client.Start() })?;
    Ok(Box::new(Render {
        render,
        clock,
        client,
        frames,
        target,
        submitted: u64::from(target),
        position: None,
        event,
        signal,
        name,
        default,
        _pro_audio: crate::mmcss::ProAudio::enter(),
        _apartment: apartment,
    }))
}
impl Output for Render {
    fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
    fn default_route_changed(&mut self, after_error: bool) -> Result<bool> {
        self.default
            .as_ref()
            .map_or(Ok(false), |route| route.changed(after_error))
    }
    fn capacity(&mut self) -> Result<Option<usize>> {
        let mut events = [self.signal.event.0, self.event.0, HANDLE::default()];
        let count = if let Some(route) = &self.default {
            events[2] = route.changed.wake.0;
            3
        } else {
            2
        };
        let event = unsafe { WaitForMultipleObjects(&events[..count], false, 2000) };
        if event == WAIT_OBJECT_0 || self.signal.stopped() {
            return Ok(None);
        }
        if count == 3 && event.0 == WAIT_OBJECT_0.0 + 2 {
            return Ok(Some(0));
        }
        if event == WAIT_FAILED || event == WAIT_TIMEOUT || event.0 != WAIT_OBJECT_0.0 + 1 {
            return Err("Windows-Audioausgabe reagiert nicht.");
        }
        let (available, mut position) =
            space(&self.client, self.frames, self.target, self.submitted)?;
        position.device = self.clock.as_ref().and_then(|clock| clock.read());
        self.position = Some(position);
        Ok(Some(available))
    }
    fn write(&mut self, mono: &[f32]) -> Result<()> {
        submit(&self.render, self.frames, &mut self.submitted, mono)
    }
    fn position(&self) -> Option<Position> {
        self.position
    }
}
fn submit(
    render: &IAudioRenderClient,
    limit: u32,
    submitted: &mut u64,
    mono: &[f32],
) -> Result<()> {
    let next = submitted
        .checked_add(mono.len() as u64)
        .ok_or("Audioausgabezähler übergelaufen.")?;
    write(render, limit, mono)?;
    *submitted = next;
    Ok(())
}
/// Live audio fill level: the endpoint buffer stays sized for 100 ms of
/// scheduling slack, but is only kept this full. Filling it completely added
/// a constant 100 ms to every remote voice on Windows (03.12.).
const TARGET_MS: u32 = 30;
/// Three device periods at least (10 ms each on typical shared-mode
/// endpoints), never more than the buffer.
fn fill_target(client: &IAudioClient, frames: u32) -> u32 {
    let mut period = 0i64;
    let periods = native(unsafe { client.GetDevicePeriod(Some(&mut period), None) })
        .ok()
        .and_then(|_| u32::try_from(period).ok())
        .map_or(0, |hns| (u64::from(hns) * 3 * u64::from(RATE) / 10_000_000) as u32);
    (RATE * TARGET_MS / 1000).max(periods).min(frames)
}
fn space(
    client: &IAudioClient,
    frames: u32,
    target: u32,
    submitted: u64,
) -> Result<(usize, Position)> {
    let start = Instant::now();
    let padding = native(unsafe { client.GetCurrentPadding() })?;
    let observed = Instant::now();
    frames
        .checked_sub(padding)
        .ok_or("Windows-Audioausgabepuffer ungültig.")?;
    let available = target.min(frames).saturating_sub(padding);
    Ok((
        available as usize,
        Position {
            device: None,
            submitted,
            queued: padding as usize,
            observed,
            uncertainty: observed.duration_since(start),
        },
    ))
}
fn write(render: &IAudioRenderClient, limit: u32, mono: &[f32]) -> Result<()> {
    if mono.is_empty()
        || mono.len() > limit as usize
        || mono.iter().any(|v| !v.is_finite() || v.abs() > 1.)
    {
        return Err("Audioausgabedaten ungültig.");
    }
    let frames = mono.len() as u32;
    let ptr = native(unsafe { render.GetBuffer(frames) })?;
    struct Buffer<'a>(&'a IAudioRenderClient, u32, bool);
    impl Drop for Buffer<'_> {
        fn drop(&mut self) {
            if !self.2 {
                let _ = unsafe {
                    self.0
                        .ReleaseBuffer(self.1, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)
                };
            }
        }
    }
    let mut guard = Buffer(render, frames, false);
    if ptr.is_null() {
        return Err("Windows-Audioausgabepuffer fehlt.");
    }
    let stereo = unsafe { std::slice::from_raw_parts_mut(ptr.cast::<f32>(), mono.len() * 2) };
    for (out, value) in stereo.chunks_exact_mut(2).zip(mono) {
        out.fill(*value);
    }
    guard.2 = true;
    native(unsafe { render.ReleaseBuffer(frames, 0) })
}
impl Drop for Render {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
        let _ = unsafe { self.client.Reset() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::windows::{
        Win32::Media::Audio::IAudioRenderClient_Impl,
        core::{HRESULT, implement},
    };
    use std::{sync::Mutex, thread::ThreadId};
    #[test]
    fn default_change_notification_wakes_only_the_console_render_owner() {
        use ::windows::Win32::Media::Audio::{eCapture, eCommunications};
        let changed = Arc::new(DefaultChanged {
            pending: false.into(),
            wake: Event::new(false).unwrap(),
        });
        let listener: IMMNotificationClient = Listener(changed.clone()).into();
        unsafe {
            listener
                .OnDefaultDeviceChanged(eCapture, eConsole, PCWSTR::null())
                .unwrap();
            listener
                .OnDefaultDeviceChanged(eRender, eCommunications, PCWSTR::null())
                .unwrap();
        }
        assert!(!changed.pending.load(Ordering::Acquire));
        assert_eq!(
            unsafe { WaitForMultipleObjects(&[changed.wake.0], false, 0) },
            WAIT_TIMEOUT
        );
        unsafe {
            listener
                .OnDefaultDeviceChanged(eRender, eConsole, PCWSTR::null())
                .unwrap();
        }
        assert!(changed.pending.load(Ordering::Acquire));
        assert_eq!(
            unsafe { WaitForMultipleObjects(&[changed.wake.0], false, 0) },
            WAIT_OBJECT_0
        );
    }
    struct State {
        bytes: Mutex<Vec<f32>>,
        borrowed: Mutex<bool>,
        released: Mutex<Vec<(u32, u32)>>,
        thread: ThreadId,
        mode: u8,
    }
    #[implement(IAudioRenderClient)]
    struct Fake(Arc<State>);
    impl IAudioRenderClient_Impl for Fake_Impl {
        fn GetBuffer(&self, frames: u32) -> ::windows::core::Result<*mut u8> {
            assert_eq!(std::thread::current().id(), self.0.thread);
            assert_eq!(frames, 3);
            assert!(!*self.0.borrowed.lock().unwrap());
            if self.0.mode == 1 {
                return Err(::windows::core::Error::from_hresult(HRESULT(
                    0x80004005u32 as i32,
                )));
            }
            *self.0.borrowed.lock().unwrap() = true;
            Ok(if self.0.mode == 2 {
                std::ptr::null_mut()
            } else {
                self.0.bytes.lock().unwrap().as_mut_ptr().cast()
            })
        }
        fn ReleaseBuffer(&self, frames: u32, flags: u32) -> ::windows::core::Result<()> {
            assert_eq!(std::thread::current().id(), self.0.thread);
            assert!(std::mem::replace(
                &mut *self.0.borrowed.lock().unwrap(),
                false
            ));
            self.0.released.lock().unwrap().push((frames, flags));
            if self.0.mode == 3 {
                Err(::windows::core::Error::from_hresult(HRESULT(
                    0x80004005u32 as i32,
                )))
            } else {
                Ok(())
            }
        }
    }
    #[test]
    fn real_com_render_contract_copies_stereo_and_releases_null_or_failed_buffers_once() {
        for mode in 0..4 {
            let state = Arc::new(State {
                bytes: Mutex::new(vec![0.; 6]),
                borrowed: Mutex::new(false),
                released: Mutex::new(vec![]),
                thread: std::thread::current().id(),
                mode,
            });
            let render: IAudioRenderClient = Fake(state.clone()).into();
            let mut submitted = 300;
            let result = submit(&render, 3, &mut submitted, &[0.25, -0.5, 1.]);
            assert_eq!(result.is_ok(), mode == 0);
            assert_eq!(submitted, if mode == 0 { 303 } else { 300 });
            assert!(!*state.borrowed.lock().unwrap());
            assert_eq!(
                *state.released.lock().unwrap(),
                match mode {
                    1 => vec![],
                    2 => vec![(3, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)],
                    _ => vec![(3, 0)],
                }
            );
            if mode == 0 {
                assert_eq!(
                    *state.bytes.lock().unwrap(),
                    [0.25, 0.25, -0.5, -0.5, 1., 1.]
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "playback_padding_tests.rs"]
mod padding_tests;
