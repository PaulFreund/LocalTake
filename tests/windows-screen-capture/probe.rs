use super::*;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{atomic::AtomicU64, mpsc},
};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{Dwm::DwmFlush, Gdi::*},
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{GetCurrentProcessId, GetCurrentThreadId},
            WinRT::{
                CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
                DispatcherQueueOptions, Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};
static PHASE: AtomicU64 = AtomicU64::new(0);
static PAINTS: AtomicU64 = AtomicU64::new(0);
static PAINT_FAILED: AtomicBool = AtomicBool::new(false);
const RESIZE: u32 = WM_APP + 155;
unsafe extern "system" fn wndproc(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_TIMER => {
                PHASE.fetch_add(1, Ordering::Relaxed);
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut rect = RECT::default();
                if GetClientRect(hwnd, &mut rect).is_err() || dc.is_invalid() {
                    PAINT_FAILED.store(true, Ordering::Release);
                }
                let (w, h) = (rect.right, rect.bottom);
                // Paint one complete synthetic image offscreen. Multiple GDI
                // fills on the visible surface can be captured between fills.
                let draw = CreateCompatibleDC(Some(dc));
                let bitmap = CreateCompatibleBitmap(dc, w, h);
                if draw.is_invalid() || bitmap.is_invalid() {
                    PAINT_FAILED.store(true, Ordering::Release);
                    let _ = DeleteObject(bitmap.into());
                    let _ = DeleteDC(draw);
                    let _ = EndPaint(hwnd, &ps);
                    return LRESULT(0);
                }
                let old = SelectObject(draw, bitmap.into());
                for (r, color) in [
                    (
                        RECT {
                            left: 0,
                            top: 0,
                            right: w / 2,
                            bottom: h / 2,
                        },
                        0x000000ff,
                    ),
                    (
                        RECT {
                            left: w / 2,
                            top: 0,
                            right: w,
                            bottom: h / 2,
                        },
                        0x0000ff00,
                    ),
                    (
                        RECT {
                            left: 0,
                            top: h / 2,
                            right: w / 2,
                            bottom: h,
                        },
                        0x00ff0000,
                    ),
                    (
                        RECT {
                            left: w / 2,
                            top: h / 2,
                            right: w,
                            bottom: h,
                        },
                        0x007f7f7f,
                    ),
                    (
                        RECT {
                            left: 0,
                            top: 0,
                            right: 64,
                            bottom: 64,
                        },
                        if PHASE.load(Ordering::Relaxed) % 2 == 0 {
                            0x00000000
                        } else {
                            0x00ffffff
                        },
                    ),
                ] {
                    let brush = CreateSolidBrush(COLORREF(color));
                    if brush.is_invalid() || FillRect(draw, &r, brush) == 0 {
                        PAINT_FAILED.store(true, Ordering::Release);
                    }
                    let _ = DeleteObject(brush.into());
                }
                if BitBlt(dc, 0, 0, w, h, Some(draw), 0, 0, SRCCOPY).is_err() {
                    PAINT_FAILED.store(true, Ordering::Release);
                }
                let _ = GdiFlush();
                let _ = SelectObject(draw, old);
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(draw);
                let _ = EndPaint(hwnd, &ps);
                PAINTS.fetch_add(1, Ordering::Release);
                LRESULT(0)
            }
            RESIZE => {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    800,
                    450,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
                );
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => LRESULT(0),
            _ => DefWindowProcW(hwnd, message, wp, lp),
        }
    }
}
struct OwnWindow {
    hwnd: HWND,
    selected: Selected,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}
impl OwnWindow {
    fn create() -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::spawn(move || unsafe {
            let _apartment = Apartment::new(RO_INIT_SINGLETHREADED).unwrap();
            let controller = CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })
            .unwrap();
            let old_dpi = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            assert!(!old_dpi.is_invalid());
            let instance = GetModuleHandleW(None).unwrap();
            let name: Vec<u16> = format!("LocalTakeSyntheticScreen{}", uuid::Uuid::new_v4())
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: PCWSTR(name.as_ptr()),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&class), 0);
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                PCWSTR(name.as_ptr()),
                w!("LocalTake own synthetic screen capture"),
                WS_POPUP,
                80,
                80,
                640,
                360,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .unwrap();
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            // A hidden console launch can override the first ShowWindow call
            // through STARTUPINFO. This own surface must actually be visible.
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            assert!(IsWindowVisible(hwnd).as_bool());
            assert!(UpdateWindow(hwnd).as_bool());
            DwmFlush().unwrap();
            assert_ne!(SetTimer(Some(hwnd), 1, 34, None), 0);
            let mut owner = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
            assert_eq!(
                owner,
                GetCurrentProcessId(),
                "Only the newly created own window is admitted"
            );
            let factory: IGraphicsCaptureItemInterop =
                windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                    .unwrap();
            let item = factory
                .CreateForWindow::<GraphicsCaptureItem>(hwnd)
                .unwrap();
            let selected = Selected::new(item).unwrap();
            tx.send((hwnd.0 as isize, selected, GetCurrentThreadId()))
                .unwrap();
            let mut msg = MSG::default();
            loop {
                let result = GetMessageW(&mut msg, None, 0, 0);
                assert_ne!(result.0, -1);
                if result.0 == 0 {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let shutdown = controller.ShutdownQueueAsync().unwrap();
            let until = Instant::now() + Duration::from_secs(5);
            // AsyncStatus::Started is 0; the inferred return type lives in
            // windows-future, not the windows::Foundation projection.
            while shutdown.Status().unwrap().0 == 0 {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                assert!(
                    Instant::now() < until,
                    "Own creation dispatcher did not shut down"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            shutdown.GetResults().unwrap();
            UnregisterClassW(PCWSTR(name.as_ptr()), Some(instance.into())).unwrap();
            let _ = SetThreadDpiAwarenessContext(old_dpi);
        });
        let (raw, selected, thread_id) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let hwnd = HWND(raw as *mut _);
        let mut owner = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
        }
        assert_eq!(
            owner,
            unsafe { GetCurrentProcessId() },
            "Only this test process's new window is admitted"
        );
        Self {
            hwnd,
            selected,
            thread_id,
            thread: Some(thread),
        }
    }
    fn selected(&self) -> Selected {
        let selected = self.selected.clone();
        assert_eq!(selected.size(), (640, 360));
        selected
    }
    fn resize(&self) {
        unsafe { PostMessageW(Some(self.hwnd), RESIZE, WPARAM(0), LPARAM(0)) }.unwrap();
    }
    fn destroy_target(&self) {
        if unsafe { IsWindow(Some(self.hwnd)) }.as_bool() {
            unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
            let until = Instant::now() + Duration::from_secs(5);
            while unsafe { IsWindow(Some(self.hwnd)) }.as_bool() {
                assert!(Instant::now() < until);
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
    fn close(&mut self) {
        if let Some(t) = self.thread.take() {
            self.destroy_target();
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) }.unwrap();
            t.join().unwrap();
        }
    }
}
impl Drop for OwnWindow {
    fn drop(&mut self) {
        self.close();
    }
}
fn pixels(frame: &Frame) -> u8 {
    assert_eq!(
        (frame.width, frame.height, frame.bytes.len()),
        (640, 360, 640 * 360 * 4)
    );
    assert!(frame.at_hns > 0);
    let phase = match &frame.bytes[..4] {
        [0, 0, 0, 255] => 0,
        [255, 255, 255, 255] => 1,
        p => panic!("Synthetic ticker has unexpected BGRA: {p:?}"),
    };
    for y in 0..360 {
        for x in 0..640 {
            let expected = if x < 64 && y < 64 {
                if phase == 0 {
                    [0, 0, 0, 255]
                } else {
                    [255, 255, 255, 255]
                }
            } else if y < 180 {
                if x < 320 {
                    [0, 0, 255, 255]
                } else {
                    [0, 255, 0, 255]
                }
            } else if x < 320 {
                [255, 0, 0, 255]
            } else {
                [127, 127, 127, 255]
            };
            assert_eq!(
                frame.bytes[(y * 640 + x) * 4..(y * 640 + x) * 4 + 4],
                expected,
                "Full synthetic pixel oracle at{x},{y}"
            );
        }
    }
    phase
}
fn cleanup(c: Completion) {
    assert!(
        c.session_closed && c.pool_closed && c.handlers_removed && c.actual_thread_joined,
        "{c:?}"
    );
    assert!(c.frame_leases > 0);
    assert_eq!(c.frame_leases, c.frames_closed);
    assert_eq!(c.frame_close_errors, 0);
}
fn completion(root: &Path, name: &str, c: Completion) {
    save(&root.join(name), (serde_json::to_string_pretty(&serde_json::json!({"completion":format!("{c:?}"),"published":c.published,"overwritten":c.overwritten,"callbacks":c.callbacks,"frameLeases":c.frame_leases,"framesClosed":c.frames_closed,"frameCloseErrors":c.frame_close_errors,"sessionClosed":c.session_closed,"poolClosed":c.pool_closed,"handlersRemoved":c.handlers_removed,"actualThreadJoined":c.actual_thread_joined})).unwrap()+"\n").as_bytes());
}
fn output() -> PathBuf {
    let p = PathBuf::from(
        std::env::var_os("LOCALTAKE_SCREEN_CAPTURE_OUTPUT")
            .expect("Explicit own fixture output required"),
    );
    let p = p.canonicalize().unwrap();
    let work = Path::new("work").canonicalize().unwrap();
    assert_eq!(p.parent(), Some(work.as_path()));
    let name = p.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("screen-capture-runtime-") && name.len() == 55);
    assert!(!p.join("result.json").exists());
    p
}
fn save(p: &Path, bytes: &[u8]) {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)
        .unwrap();
    f.write_all(bytes).unwrap();
    f.sync_all().unwrap();
}

#[test]
fn geometry_and_retired_mailbox() {
    assert_eq!(dimensions(3840, 2160).unwrap().2, MAX_BYTES);
    for (w, h) in [(0, 1), (-1, 1), (3841, 1), (1, 2161)] {
        assert_eq!(dimensions(w, h), Err(Error::Size));
    }
    let signal = Signal::default();
    let frame = || Frame {
        width: 1,
        height: 1,
        at_hns: 1,
        bytes: vec![0; 4],
    };
    assert!(signal.publish(frame()));
    assert!(signal.publish(frame()));
    assert_eq!(signal.lock().overwritten, 1);
    signal.stop();
    assert!(!signal.publish(frame()));
    assert!(signal.lock().frame.is_none());
}

#[test]
#[ignore = "Interactive Windows compositor required; captures only a newly created synthetic own window"]
fn actual_own_window() {
    let root = output();
    let _apartment = Apartment::new(RO_INIT_MULTITHREADED).unwrap();
    assert!(matches!(selection_queue(), Err(Error::Dispatcher)));
    assert!(GraphicsCaptureSession::IsSupported().unwrap());
    let mut window = OwnWindow::create();
    let selected = window.selected();
    let mut capture = Capture::start(&selected).unwrap();
    assert!(matches!(Capture::start(&selected), Err(Error::Busy)));
    let until = Instant::now() + Duration::from_secs(5);
    while capture.signal.lock().published < 3 {
        let state = capture.signal.lock();
        let failed = state.ended.is_some() || state.closed || Instant::now() >= until;
        let diagnostic = serde_json::json!({"published":state.published,"callbacks":state.callbacks,"ended":format!("{:?}",state.ended),"closed":state.closed,"paintCount":PAINTS.load(Ordering::Acquire)});
        drop(state);
        if failed {
            let completion = capture.join();
            save(
                &root.join("capture-failure.json"),
                (serde_json::to_string_pretty(
                    &serde_json::json!({"state":diagnostic,"completion":format!("{completion:?}")}),
                )
                .unwrap()
                    + "\n")
                    .as_bytes(),
            );
            panic!("Capture did not publish pressure fixture: {diagnostic}; {completion:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut frames = Vec::new();
    let mut last = 0;
    for i in 0..4 {
        let f = capture.next(Duration::from_secs(5)).unwrap();
        let phase = pixels(&f);
        assert!(f.at_hns > last);
        last = f.at_hns;
        if i == 0 {
            save(&root.join("frame-0.bgra"), &f.bytes);
        }
        frames.push(serde_json::json!({"width":f.width,"height":f.height,"bytes":f.bytes.len(),"atHns":f.at_hns,"phase":phase,"allPixelsExact":true}));
    }
    capture.request_stop();
    assert!(matches!(capture.next(Duration::ZERO), Err(Error::Stopped)));
    let first = capture.join().unwrap();
    completion(&root, "explicit-stop.json", first);
    cleanup(first);
    assert_eq!(first.end, Ok(()));
    assert!(first.overwritten >= 1);
    assert!(!selected.busy());
    // The same explicit selection is reusable only after actual owner join.
    let dropped = Capture::start(&selected).unwrap();
    pixels(&dropped.next(Duration::from_secs(5)).unwrap());
    let dropped_signal = dropped.signal.clone();
    drop(dropped);
    let dropped_completion = dropped_signal.lock().joined.unwrap().unwrap();
    completion(&root, "owner-drop.json", dropped_completion);
    cleanup(dropped_completion);
    assert_eq!(dropped_completion.end, Ok(()));
    assert!(!selected.busy());
    let mut resized = Capture::start(&selected).unwrap();
    pixels(&resized.next(Duration::from_secs(5)).unwrap());
    window.resize();
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        match resized.next(Duration::from_millis(500)) {
            Err(Error::Resized) => break,
            Ok(f) => {
                pixels(&f);
            }
            Err(Error::Timeout) => {}
            other => panic!("Expected resize retirement, got {:?}", other.err()),
        }
        assert!(Instant::now() < end);
    }
    let resize = resized.join().unwrap();
    completion(&root, "resize.json", resize);
    cleanup(resize);
    assert_eq!(resize.end, Err(Error::Resized));
    assert!(!selected.busy());
    window.close();
    let mut closed_window = OwnWindow::create();
    let closed_selected = closed_window.selected();
    let mut closed = Capture::start(&closed_selected).unwrap();
    pixels(&closed.next(Duration::from_secs(5)).unwrap());
    closed_window.destroy_target();
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        match closed.next(Duration::from_millis(500)) {
            Err(Error::TargetClosed) => break,
            Ok(f) => {
                pixels(&f);
            }
            Err(Error::Timeout) => {}
            other => panic!("Expected target close, got {:?}", other.err()),
        }
        assert!(Instant::now() < end);
    }
    let target_close = closed.join().unwrap();
    completion(&root, "target-close.json", target_close);
    cleanup(target_close);
    assert_eq!(target_close.end, Err(Error::TargetClosed));
    assert!(!closed_selected.busy());
    closed_window.close();
    assert!(!PAINT_FAILED.load(Ordering::Acquire));
    let result = serde_json::json!({"allChecksPassed":true,"ownWindowPidChecked":true,"missingCreationQueueRejected":true,"itemCreatedOnPumpedStaDispatcher":true,"bothCreationQueuesShutdownAndThreadsJoined":true,"graphicsCaptureModuleRetainedForProcess":true,"ownWindowVisibilityChecked":true,"width":640,"height":360,"frames":frames,"frameFile":"frame-0.bgra","published":first.published,"overwritten":first.overwritten,"callbacks":first.callbacks,"firstFrameLeases":first.frame_leases,"firstFramesClosed":first.frames_closed,"firstFrameCloseErrors":first.frame_close_errors,"resizeFrameLeases":resize.frame_leases,"resizeFramesClosed":resize.frames_closed,"targetCloseFrameLeases":target_close.frame_leases,"targetCloseFramesClosed":target_close.frames_closed,"requestedGpuBuffers":2,"maxQueuedCpuFrames":1,"explicitStopJoined":true,"dropJoinedBeforeSelectionReleased":true,"sameSelectionReopenedAfterJoin":true,"resizeRejectedAndJoined":true,"targetCloseRejectedAndJoined":true,"allSessionsPoolsHandlersClosed":true,"normalPickerRun":false,"normalRecorderOrLivePathRun":false,"realDesktopOrSensorCaptured":false,"sourceTimesAreRawQpc100ns":true,"noMediaClockAdmissionClaim":true,"paintCount":PAINTS.load(Ordering::Acquire)});
    save(
        &root.join("result.json"),
        (serde_json::to_string_pretty(&result).unwrap() + "\n").as_bytes(),
    );
}
