//! Explicit Windows selection, BGRA preview and per-frame guarded FP16 SDR input. No default
//! display, durable window IDs, room connection, encoder or recording side effect.
//! Screen-specific recorder/live wiring must retain the native QPC timestamp.
use std::{
    cell::{Cell, RefCell},
    marker::PhantomData,
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows::Win32::UI::Shell::IInitializeWithWindow;
use windows::{
    Graphics::Capture::{GraphicsCaptureItem, GraphicsCapturePicker, GraphicsCaptureSession},
    System::{DispatcherQueue, DispatcherQueueController},
    Win32::{
        Foundation::{E_ABORT, HMODULE, HWND},
        System::{
            LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW},
            WinRT::{
                CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
                DispatcherQueueOptions, RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED,
                RO_INIT_TYPE, RoInitialize, RoUninitialize,
            },
        },
    },
    core::Interface,
};

#[path = "screen_capture/color.rs"]
mod color;
#[path = "screen_capture/windows.rs"]
mod platform;

pub(crate) const MAX_WIDTH: u32 = 3840;
pub(crate) const MAX_HEIGHT: u32 = 2160;
pub(crate) const MAX_BYTES: usize = MAX_WIDTH as usize * MAX_HEIGHT as usize * 4;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Unavailable,
    Size,
    Busy,
    Stopped,
    TargetClosed,
    Resized,
    Timestamp,
    Color,
    Alpha,
    Timeout,
    Thread,
    Dispatcher,
    Native(&'static str, i32),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable => f.write_str("Windows-Bildschirmaufnahme nicht verfügbar."),
            Self::Size => {
                f.write_str("Fenstergröße außerhalb des unterstützten SDR-Bereichs bis 3840×2160.")
            }
            Self::Busy => {
                f.write_str("Diese Bildschirmquelle ist noch besessen. Zuerst vollständig beenden.")
            }
            Self::Stopped => f.write_str("Bildschirmaufnahme beendet."),
            Self::TargetClosed => f.write_str("Das freigegebene Fenster wurde geschlossen."),
            Self::Resized => {
                f.write_str("Die Fenstergröße hat sich geändert. Quelle erneut vorbereiten.")
            }
            Self::Timestamp => f.write_str("Windows-Bildzeit ist nicht monoton bestätigt."),
            Self::Color => f.write_str("Bildschirmbild außerhalb des unterstützten SDR-Farbbereichs. Keine HDR-/Farbumwandlung; Teilbestand prüfen."),
            Self::Alpha => f.write_str("Bildschirmbild enthält Transparenz. Keine stille Alpha-Verwerfung; Teilbestand prüfen."),
            Self::Timeout => {
                f.write_str("Bildschirmbild nicht innerhalb der Wartefrist verfügbar.")
            }
            Self::Thread => f.write_str("Bildschirm-Worker konnte nicht bestätigt beendet werden."),
            Self::Dispatcher => {
                f.write_str("Die Bildschirmauswahl benötigt eine laufende Windows-DispatcherQueue.")
            }
            Self::Native(step, code) => {
                write!(f, "{step} fehlgeschlagen (0x{:08X}).", *code as u32)
            }
        }
    }
}
impl std::error::Error for Error {}
pub(crate) type Result<T> = std::result::Result<T, Error>;
fn native<T>(step: &'static str, value: windows::core::Result<T>) -> Result<T> {
    value.map_err(|e| Error::Native(step, e.code().0))
}
fn retain_runtime() -> Result<()> {
    static RETAINED: OnceLock<Result<()>> = OnceLock::new();
    *RETAINED.get_or_init(|| {
        // WGC's internal shutdown can outlive Close/RoUninitialize. This host
        // reproduced execution in GraphicsCapture.dll_unloaded after cleanup.
        // Retain the activated system module for this process, with no timing
        // sleep. Sessions, pools, frames, callbacks and owner threads still close.
        let mut module = HMODULE::default();
        native("Bildschirm-Laufzeit behalten", unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_PIN,
                windows::core::w!("GraphicsCapture.dll"),
                &mut module,
            )
        })
    })
}
fn selection_queue() -> Result<DispatcherQueue> {
    DispatcherQueue::GetForCurrentThread().map_err(|e| {
        if e.code().0 == 0 {
            Error::Dispatcher
        } else {
            Error::Native("Bildschirm-Dispatcher", e.code().0)
        }
    })
}
struct Apartment(PhantomData<Rc<()>>);
impl Apartment {
    fn new(kind: RO_INIT_TYPE) -> Result<Self> {
        native("Bildschirm-WinRT", unsafe { RoInitialize(kind) })?;
        Ok(Self(PhantomData))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

/// Owned only by the outer UI message-loop owner. Existing framework queues
/// are borrowed; only a controller created here is shut down here.
pub(crate) struct UiQueue {
    controller: Option<DispatcherQueueController>,
    queue: Option<DispatcherQueue>,
    _apartment: Apartment,
}
impl UiQueue {
    pub(crate) fn new() -> Result<Self> {
        let apartment = Apartment::new(RO_INIT_SINGLETHREADED)?;
        let (controller, queue) = match selection_queue() {
            Ok(queue) => (None, queue),
            Err(Error::Dispatcher) => {
                let controller = native("Bildschirm-Dispatcher anlegen", unsafe {
                    CreateDispatcherQueueController(DispatcherQueueOptions {
                        dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
                        threadType: DQTYPE_THREAD_CURRENT,
                        apartmentType: DQTAT_COM_NONE,
                    })
                })?;
                let queue = native("Bildschirm-Dispatcher", controller.DispatcherQueue())?;
                (Some(controller), queue)
            }
            Err(e) => return Err(e),
        };
        Ok(Self {
            controller,
            queue: Some(queue),
            _apartment: apartment,
        })
    }
    pub(crate) async fn shutdown(&mut self) -> Result<()> {
        self.queue.take();
        if let Some(controller) = self.controller.as_ref() {
            let action = native(
                "Bildschirm-Dispatcher beenden",
                controller.ShutdownQueueAsync(),
            )?;
            native("Bildschirm-Dispatcher beenden", action.await)?;
            self.controller.take();
        }
        Ok(())
    }
}
impl Drop for UiQueue {
    fn drop(&mut self) {
        // Exceptional event-loop exit fallback. Normal close awaits shutdown
        // while Slint is still pumping and leaves no controller here.
        self.queue.take();
        if let Some(controller) = self.controller.take()
            && let Ok(action) = controller.ShutdownQueueAsync()
        {
            use windows::Win32::UI::WindowsAndMessaging::*;
            let mut msg = MSG::default();
            while action.Status().is_ok_and(|s| s.0 == 0) {
                unsafe {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            let _ = action.GetResults();
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct PickerCancel(Rc<PickerCancellation>);
#[derive(Default)]
struct PickerCancellation {
    requested: Cell<bool>,
    action: RefCell<Option<Rc<dyn Fn()>>>,
}
impl PickerCancel {
    pub(crate) fn request(&self) {
        self.0.requested.set(true);
        let action = self.0.action.borrow().clone();
        if let Some(action) = action {
            action();
        }
    }
}

fn dimensions(width: i32, height: i32) -> Result<(u32, u32, usize)> {
    let (w, h) = (
        u32::try_from(width).map_err(|_| Error::Size)?,
        u32::try_from(height).map_err(|_| Error::Size)?,
    );
    if w == 0 || h == 0 || w > MAX_WIDTH || h > MAX_HEIGHT {
        return Err(Error::Size);
    }
    let bytes = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or(Error::Size)?;
    if bytes > MAX_BYTES {
        return Err(Error::Size);
    }
    Ok((w, h, bytes))
}

// No Debug/Serialize or constructor from a public window/display identifier.
// The only normal constructor is the explicit secure system picker below.
#[derive(Clone)]
pub(crate) struct Selected {
    item: GraphicsCaptureItem,
    size: (u32, u32),
    lease: Arc<AtomicBool>,
    // The caller owns the controller/message pump on the creation thread and
    // must keep it alive until all selected items and capture owners retire.
    _creation_queue: DispatcherQueue,
}
impl Selected {
    /// Isolated fixture only. Never compiled into the normal selection API.
    #[cfg(test)]
    pub(crate) fn for_own_test_window(hwnd: HWND) -> Result<Self> {
        use windows::Win32::{
            System::{
                Threading::GetCurrentProcessId,
                WinRT::Graphics::Capture::IGraphicsCaptureItemInterop,
            },
            UI::WindowsAndMessaging::GetWindowThreadProcessId,
        };
        let mut pid = 0;
        let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if tid == 0 || pid != unsafe { GetCurrentProcessId() } {
            return Err(Error::Unavailable);
        }
        let factory: IGraphicsCaptureItemInterop = native(
            "Test-Screen-Fabrik",
            windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>(),
        )?;
        Self::new(native("Eigenes Testfenster", unsafe {
            factory.CreateForWindow::<GraphicsCaptureItem>(hwnd)
        })?)
    }
    fn new(item: GraphicsCaptureItem) -> Result<Self> {
        retain_runtime()?;
        let size = native("Bildschirmgröße", item.Size())?;
        let (w, h, _) = dimensions(size.Width, size.Height)?;
        Ok(Self {
            item,
            size: (w, h),
            lease: Arc::new(AtomicBool::new(false)),
            _creation_queue: selection_queue()?,
        })
    }
    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }
    pub(crate) fn busy(&self) -> bool {
        self.lease.load(Ordering::Acquire)
    }
    /// Volatile identity only. A new picker result has a different lease even
    /// if it happens to refer to the same native window; no OS ID is persisted.
    pub(crate) fn same_selection(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.lease, &other.lease)
    }
}
struct Cancel<F: Fn()>(F);
impl<F: Fn()> Drop for Cancel<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Poll only on Slint's UI thread. The borrowed native owner handle and WinRT
/// apartment outlive the asynchronous OS selection; no nested blocking wait.
/// The caller must own and pump a DispatcherQueue on this thread until all
/// selections/captures retire, so the OS can deliver item Closed events.
pub(crate) async fn pick(window: &slint::Window) -> Result<Option<Selected>> {
    pick_cancellable(window, PickerCancel::default()).await
}
pub(crate) async fn pick_cancellable(
    window: &slint::Window,
    cancellation: PickerCancel,
) -> Result<Option<Selected>> {
    if cancellation.0.requested.get() {
        return Ok(None);
    }
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let _apartment = Apartment::new(RO_INIT_SINGLETHREADED)?;
    let _queue = selection_queue()?;
    if !native(
        "Bildschirm-Unterstützung",
        GraphicsCaptureSession::IsSupported(),
    )? {
        return Err(Error::Unavailable);
    }
    let owner = window.window_handle();
    let raw = owner.window_handle().map_err(|_| Error::Unavailable)?;
    let RawWindowHandle::Win32(raw) = raw.as_raw() else {
        return Err(Error::Unavailable);
    };
    let picker = native("Bildschirmauswahl", GraphicsCapturePicker::new())?;
    retain_runtime()?;
    let init: IInitializeWithWindow = native("Bildschirmauswahl-Fenster", picker.cast())?;
    native("Bildschirmauswahl-Fenster", unsafe {
        init.Initialize(HWND(raw.hwnd.get() as *mut _))
    })?;
    let operation = native("Bildschirmauswahl starten", picker.PickSingleItemAsync())?;
    let request = operation.clone();
    *cancellation.0.action.borrow_mut() = Some(Rc::new(move || {
        let _ = request.Cancel();
    }));
    let cancel = operation.clone();
    let clearing = cancellation.clone();
    let _cancel = Cancel(move || {
        clearing.0.action.borrow_mut().take();
        let _ = cancel.Cancel();
        let _ = cancel.Close();
    });
    let result = operation.await;
    if cancellation.0.requested.get() {
        return Ok(None);
    }
    match result {
        Ok(item) => Selected::new(item).map(Some),
        // A cancelled picker may complete with a successful null item, which
        // windows-core 0.62 projects as Error::empty() with code 0, or abort.
        Err(error) if error.code().0 == 0 || error.code() == E_ABORT => Ok(None),
        Err(error) => Err(Error::Native("Bildschirmauswahl", error.code().0)),
    }
}

pub(crate) struct Frame {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Original compositor QPC timestamp in 100 ns units. Arrival time is not
    /// substituted and no recorder/room-clock admission is implied here.
    pub(crate) at_hns: i64,
    /// Tight BGRA8. Preview alone proves no color contract; SdrScRgb16 mode
    /// validates every used FP16 component before producing these SDR bytes.
    pub(crate) bytes: Vec<u8>,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Completion {
    pub(crate) end: Result<()>,
    pub(crate) published: u64,
    pub(crate) overwritten: u64,
    pub(crate) callbacks: u64,
    pub(crate) frame_leases: u64,
    pub(crate) frames_closed: u64,
    pub(crate) frame_close_errors: u64,
    pub(crate) session_closed: bool,
    pub(crate) pool_closed: bool,
    pub(crate) handlers_removed: bool,
    pub(crate) actual_thread_joined: bool,
}
#[derive(Default)]
struct State {
    command_generation: u64,
    stop: bool,
    closed: bool,
    pending: bool,
    ended: Option<Result<()>>,
    joined: Option<Result<Completion>>,
    frame: Option<Frame>,
    published: u64,
    overwritten: u64,
    callbacks: u64,
}
#[derive(Default)]
struct Signal {
    state: Mutex<State>,
    wake: Condvar,
}
impl Signal {
    fn read(&self, generation: Option<u64>, deadline: Option<Instant>) -> Result<Option<Frame>> {
        let mut s = self.lock();
        loop {
            if s.stop {
                return Err(Error::Stopped);
            }
            if let Some(end) = s.ended {
                return Err(end.err().unwrap_or(Error::Stopped));
            }
            if s.closed {
                return Err(Error::TargetClosed);
            }
            if generation.is_some_and(|g| g != s.command_generation) {
                return Ok(None);
            }
            if let Some(frame) = s.frame.take() {
                return Ok(Some(frame));
            }
            s = if let Some(deadline) = deadline {
                let now = Instant::now();
                if now >= deadline {
                    return Err(Error::Timeout);
                }
                self.wake
                    .wait_timeout(s, deadline - now)
                    .unwrap_or_else(|e| e.into_inner())
                    .0
            } else {
                self.wake.wait(s).unwrap_or_else(|e| e.into_inner())
            };
        }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn arrived(&self) {
        let mut s = self.lock();
        if !s.stop && s.ended.is_none() {
            s.pending = true;
            s.callbacks = s.callbacks.saturating_add(1);
            self.wake.notify_all();
        }
    }
    fn closed(&self) {
        let mut s = self.lock();
        s.closed = true;
        self.wake.notify_all();
    }
    fn stop(&self) {
        let mut s = self.lock();
        s.stop = true;
        s.frame = None;
        self.wake.notify_all();
    }
    fn stopped(&self) -> bool {
        self.lock().stop
    }
    fn wait(&self) -> Result<bool> {
        let mut s = self.lock();
        while !s.stop && !s.closed && !s.pending {
            s = self.wake.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        if s.stop {
            return Ok(false);
        }
        if s.closed {
            return Err(Error::TargetClosed);
        }
        s.pending = false;
        Ok(true)
    }
    fn publish(&self, frame: Frame) -> bool {
        let mut s = self.lock();
        if s.stop || s.closed || s.ended.is_some() {
            return false;
        }
        if s.frame.replace(frame).is_some() {
            s.overwritten = s.overwritten.saturating_add(1);
        }
        s.published = s.published.saturating_add(1);
        self.wake.notify_all();
        true
    }
    fn finish(&self, end: Result<()>) {
        let mut s = self.lock();
        s.frame = None;
        s.ended = Some(end);
        self.wake.notify_all();
    }
}
struct Lease(Arc<AtomicBool>);
impl Drop for Lease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
pub(crate) struct Capture {
    signal: Arc<Signal>,
    thread: Option<JoinHandle<Completion>>,
    lease: Option<Lease>,
    completion: Option<Result<Completion>>,
}
#[derive(Clone)]
pub(crate) struct Stop(Arc<Signal>);
impl Stop {
    pub(crate) fn request(&self) {
        self.0.stop();
    }
}
/// Wake a source owner for Start/Stop without stopping the native capture.
/// Snapshot generation before reading commands to avoid a lost wake-up.
#[derive(Clone)]
pub(crate) struct Wake(Arc<Signal>);
impl Wake {
    pub(crate) fn generation(&self) -> u64 {
        self.0.lock().command_generation
    }
    pub(crate) fn request(&self) {
        let mut state = self.0.lock();
        state.command_generation = state.command_generation.wrapping_add(1);
        self.0.wake.notify_all();
    }
}
impl Capture {
    /// Explicit start only. Selection itself opens no capture session. One
    /// selected item may have only one owner until its actual OS thread joins.
    pub(crate) fn start(selected: &Selected) -> Result<Self> {
        Self::start_format(selected, Format::PreviewBgra8)
    }
    pub(crate) fn start_format(selected: &Selected, format: Format) -> Result<Self> {
        selected
            .lease
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Error::Busy)?;
        let lease = Lease(selected.lease.clone());
        let (signal, input) = (Arc::new(Signal::default()), selected.clone());
        let owner = signal.clone();
        let thread = std::thread::Builder::new()
            .name("localtake-screen".into())
            .spawn(move || platform::run(input, owner, format))
            .map_err(|_| Error::Thread)?;
        Ok(Self {
            signal,
            thread: Some(thread),
            lease: Some(lease),
            completion: None,
        })
    }
    pub(crate) fn request_stop(&self) {
        self.signal.stop();
    }
    pub(crate) fn stop_control(&self) -> Stop {
        Stop(self.signal.clone())
    }
    pub(crate) fn wake_control(&self) -> Wake {
        Wake(self.signal.clone())
    }
    pub(crate) fn overwritten(&self) -> u64 {
        self.signal.lock().overwritten
    }
    pub(crate) fn next(&self, timeout: Duration) -> Result<Frame> {
        let deadline = Instant::now().checked_add(timeout).ok_or(Error::Timeout)?;
        self.wait(None, Some(deadline))?.ok_or(Error::Timeout)
    }
    pub(crate) fn next_event(
        &self,
        generation: u64,
        deadline: Option<Instant>,
    ) -> Result<Option<Frame>> {
        self.wait(Some(generation), deadline)
    }
    fn wait(&self, generation: Option<u64>, deadline: Option<Instant>) -> Result<Option<Frame>> {
        self.signal.read(generation, deadline)
    }
    pub(crate) fn join(&mut self) -> Result<Completion> {
        if let Some(result) = self.completion {
            return result;
        }
        self.request_stop();
        let result = self
            .thread
            .take()
            .ok_or(Error::Thread)?
            .join()
            .map(|mut c| {
                c.actual_thread_joined = true;
                c
            })
            .map_err(|_| Error::Thread);
        self.signal.lock().joined = Some(result);
        // Releasing the source before this point would permit an overlapping
        // capture while the previous owner is still closing OS resources.
        self.lease.take();
        self.completion = Some(result);
        result
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Format {
    PreviewBgra8,
    /// Canonical linear scRGB input, every used pixel opaque/in [0,1], then
    /// explicit sRGB 8-bit output. No display snapshot or user color override.
    SdrScRgb16,
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.join();
    }
}

#[cfg(test)]
#[path = "../../../tests/windows-screen-capture/probe.rs"]
mod tests;
#[cfg(test)]
mod command_wait_tests {
    use super::*;
    #[test]
    fn command_before_wait_is_not_lost_and_keeps_the_pending_frame() {
        let signal = Arc::new(Signal::default());
        let wake = Wake(signal.clone());
        let generation = wake.generation();
        signal.publish(Frame {
            width: 1,
            height: 1,
            at_hns: 123,
            bytes: vec![1, 2, 3, 255],
        });
        wake.request();
        assert!(signal.read(Some(generation), None).unwrap().is_none());
        let f = signal.read(Some(wake.generation()), None).unwrap().unwrap();
        assert_eq!((f.at_hns, f.bytes), (123, vec![1, 2, 3, 255]));
    }
    #[test]
    fn command_wakes_an_unbounded_prepared_wait_without_stopping_capture() {
        let signal = Arc::new(Signal::default());
        let wake = Wake(signal.clone());
        let generation = wake.generation();
        let (tx, rx) = std::sync::mpsc::channel();
        let task = std::thread::spawn(move || {
            tx.send(signal.read(Some(generation), None).map(|f| f.is_none()))
                .unwrap();
        });
        wake.request();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), Ok(true));
        task.join().unwrap();
        assert!(!wake.0.stopped());
    }
    #[test]
    fn deadlines_and_native_stop_remain_distinct_from_source_commands() {
        let signal = Arc::new(Signal::default());
        let wake = Wake(signal.clone());
        assert!(matches!(
            signal.read(Some(wake.generation()), Some(Instant::now())),
            Err(Error::Timeout)
        ));
        wake.request();
        signal.stop();
        assert!(matches!(signal.read(Some(0), None), Err(Error::Stopped)));
    }
}
