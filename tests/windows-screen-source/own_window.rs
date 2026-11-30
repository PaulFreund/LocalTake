//! Only a new synthetic HWND owned by this fixture. No capture interop here:
//! normal application selection uses the Windows picker; these tests use own-PID interop.
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentProcessId},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::PCWSTR,
};
pub const CHANGE: u32 = WM_APP + 167;
static PAINTS: AtomicU64 = AtomicU64::new(0);
pub fn paints() -> u64 {
    PAINTS.load(Ordering::Relaxed)
}
static TICKS: AtomicU64 = AtomicU64::new(0);
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            CHANGE => {
                TICKS.fetch_add(1, Ordering::Relaxed);
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut p);
                let mem = CreateCompatibleDC(Some(dc));
                let bitmap = CreateCompatibleBitmap(dc, 640, 360);
                assert!(!mem.is_invalid() && !bitmap.is_invalid());
                let old = SelectObject(mem, bitmap.into());
                for (rect, color) in [
                    (
                        RECT {
                            left: 0,
                            top: 0,
                            right: 320,
                            bottom: 180,
                        },
                        0x000000ff,
                    ),
                    (
                        RECT {
                            left: 320,
                            top: 0,
                            right: 640,
                            bottom: 180,
                        },
                        0x0000ff00,
                    ),
                    (
                        RECT {
                            left: 0,
                            top: 180,
                            right: 320,
                            bottom: 360,
                        },
                        0x00ff0000,
                    ),
                    (
                        RECT {
                            left: 320,
                            top: 180,
                            right: 640,
                            bottom: 360,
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
                        if TICKS.load(Ordering::Relaxed) % 2 == 0 {
                            0
                        } else {
                            0xffffff
                        },
                    ),
                ] {
                    let b = CreateSolidBrush(COLORREF(color));
                    assert_ne!(FillRect(mem, &rect, b), 0);
                    let _ = DeleteObject(b.into());
                }
                BitBlt(dc, 0, 0, 640, 360, Some(mem), 0, 0, SRCCOPY).unwrap();
                let _ = GdiFlush();
                let _ = SelectObject(mem, old);
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(mem);
                let _ = EndPaint(hwnd, &p);
                PAINTS.fetch_add(1, Ordering::Relaxed);
                LRESULT(0)
            }
            WM_CLOSE => {
                DestroyWindow(hwnd).unwrap();
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
pub struct OwnWindow {
    pub hwnd: isize,
    pub pid: u32,
    thread: Option<JoinHandle<()>>,
}
impl OwnWindow {
    pub fn create(title: String) -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::spawn(move || unsafe {
            let old = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance = GetModuleHandleW(None).unwrap();
            let name: Vec<u16> = format!("LocalTakePickerTarget{}", uuid::Uuid::new_v4())
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                lpszClassName: PCWSTR(name.as_ptr()),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&class), 0);
            let hwnd = CreateWindowExW(
                WS_EX_APPWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(name.as_ptr()),
                PCWSTR(title.as_ptr()),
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
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            assert!(IsWindowVisible(hwnd).as_bool());
            assert!(UpdateWindow(hwnd).as_bool());
            // No timer: pixels stay static until the explicit own CHANGE message.
            let mut owner = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
            assert_eq!(owner, GetCurrentProcessId());
            tx.send((hwnd.0 as isize, owner)).unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnregisterClassW(PCWSTR(name.as_ptr()), Some(instance.into())).unwrap();
            let _ = SetThreadDpiAwarenessContext(old);
        });
        let (hwnd, pid) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        Self {
            hwnd,
            pid,
            thread: Some(thread),
        }
    }
    pub fn close(&mut self) {
        if let Some(thread) = self.thread.take() {
            unsafe {
                PostMessageW(
                    Some(HWND(self.hwnd as *mut _)),
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                )
                .unwrap();
            }
            thread.join().unwrap();
        }
    }
}
impl Drop for OwnWindow {
    fn drop(&mut self) {
        self.close();
    }
}
