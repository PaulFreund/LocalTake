use crate::screen_capture;
use localtake_native_core::{RecorderTake, SessionClock};
use serde_json::json;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::mpsc,
    thread::JoinHandle,
    time::{Duration, Instant},
};
use uuid::Uuid;
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::{
        Threading::GetCurrentThreadId,
        WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions, RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize,
        },
    },
    UI::WindowsAndMessaging::*,
};
#[path = "own_window.rs"]
mod target;
pub(crate) struct Fixture {
    pub(crate) selected: Option<screen_capture::Selected>,
    thread: Option<JoinHandle<()>>,
    tid: u32,
    hwnd: isize,
    pub(crate) pid: u32,
}
impl Fixture {
    pub(crate) fn create() -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::spawn(move || unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let queue = CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })
            .unwrap();
            let mut window = target::OwnWindow::create(format!(
                "LocalTake Screen source owner {}",
                Uuid::new_v4()
            ));
            let selected =
                screen_capture::Selected::for_own_test_window(HWND(window.hwnd as *mut _)).unwrap();
            tx.send((selected, GetCurrentThreadId(), window.pid, window.hwnd))
                .unwrap();
            let mut msg = MSG::default();
            loop {
                let r = GetMessageW(&mut msg, None, 0, 0);
                assert_ne!(r.0, -1);
                if r.0 == 0 {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let shutdown = queue.ShutdownQueueAsync().unwrap();
            let until = Instant::now() + Duration::from_secs(10);
            while shutdown.Status().unwrap().0 == 0 {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                assert!(
                    Instant::now() < until,
                    "Creation queue shutdown did not complete"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            shutdown.GetResults().unwrap();
            drop(shutdown);
            drop(queue);
            window.close();
            RoUninitialize();
        });
        let (selected, tid, pid, hwnd) = rx.recv_timeout(Duration::from_secs(15)).unwrap();
        Self {
            selected: Some(selected),
            thread: Some(thread),
            tid,
            pid,
            hwnd,
        }
    }
    pub(crate) fn change(&self) {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(HWND(self.hwnd as *mut _), Some(&mut pid));
            assert_eq!(pid, self.pid);
            PostMessageW(
                Some(HWND(self.hwnd as *mut _)),
                target::CHANGE,
                WPARAM(0),
                LPARAM(0),
            )
            .unwrap();
        }
    }
    pub(crate) fn close(&mut self) {
        self.selected.take();
        if let Some(t) = self.thread.take() {
            unsafe {
                PostThreadMessageW(self.tid, WM_QUIT, WPARAM(0), LPARAM(0)).unwrap();
            }
            t.join().unwrap();
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.close();
    }
}
pub(crate) fn write(root: &std::path::Path, name: &str, bytes: &[u8]) {
    let mut f = fs::File::create_new(root.join(name)).unwrap();
    f.write_all(bytes).unwrap();
    f.sync_all().unwrap();
}
pub(crate) fn clock() -> (
    SessionClock,
    RecorderTake,
    localtake_native_core::PreparedTake,
) {
    let mut clock = SessionClock::new();
    assert!(clock.welcome("synthetic-screen-source-epoch"));
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(3));
        let n = clock.now_ms();
        let t1 = clock.probe(n).unwrap();
        assert!(clock.accept(
            t1,
            n + 500.1,
            n + 500.1,
            n + 0.2,
            "synthetic-screen-source-epoch"
        ));
    }
    std::thread::sleep(Duration::from_millis(1));
    let participant = Uuid::new_v4();
    let wire:RecorderTake=serde_json::from_value(json!({"id":Uuid::new_v4(),"commandId":Uuid::new_v4(),"createdAt":"2026-11-08T05:00:00Z","phase":"preparing","participants":[participant],"ready":[]})).unwrap();
    let plan = clock
        .prepare_take(Uuid::new_v4(), participant, wire.clone())
        .unwrap();
    (clock, wire, plan)
}

pub(crate) fn fresh_root() -> PathBuf {
    let root = PathBuf::from(
        std::env::var_os("LOCALTAKE_SCREEN_SOURCE_ROOT").expect("fresh source root required"),
    );
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    let n = root.file_name().unwrap().to_str().unwrap();
    assert!(n.starts_with("screen-source-runtime-") && n.len() == 54);
    fs::create_dir(&root).unwrap();
    root
}
