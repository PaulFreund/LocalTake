use super::{media_take, screen_cadence, screen_capture, screen_frame, video_worker};
use localtake_native_core::{Quality, RecorderTake, SessionClock, originals::Archive};
use serde_json::json;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool, mpsc},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use uuid::Uuid;
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    Media::MediaFoundation::MFGetSystemTime,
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
struct Fixture {
    selected: Option<screen_capture::Selected>,
    thread: Option<JoinHandle<()>>,
    tid: u32,
    hwnd: isize,
    pid: u32,
}
impl Fixture {
    fn create() -> Self {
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
                "LocalTake static Screen cadence {}",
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
    fn change(&self) {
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
    fn close(&mut self) {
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
fn write(root: &std::path::Path, name: &str, bytes: &[u8]) {
    let mut f = fs::File::create_new(root.join(name)).unwrap();
    f.write_all(bytes).unwrap();
    f.sync_all().unwrap();
}
fn clock() -> (
    SessionClock,
    RecorderTake,
    localtake_native_core::PreparedTake,
) {
    let mut clock = SessionClock::new();
    assert!(clock.welcome("synthetic-screen-cadence-epoch"));
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(3));
        let n = clock.now_ms();
        let t1 = clock.probe(n).unwrap();
        assert!(clock.accept(
            t1,
            n + 500.1,
            n + 500.1,
            n + 0.2,
            "synthetic-screen-cadence-epoch"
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

#[test]
#[ignore = "Actual own static window, clocked holds, live durable segments and real Windows encoder. Fresh root required."]
fn own_static_window_holds_and_durable_segments() {
    let root = PathBuf::from(
        std::env::var_os("LOCALTAKE_SCREEN_CADENCE_ROOT").expect("fresh root required"),
    );
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    let name = root.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("screen-cadence-runtime-") && name.len() == 55);
    fs::create_dir(&root).unwrap();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(run(root));
}
async fn run(root: PathBuf) {
    use screen_cadence::Cadence;
    let mut fixture = Fixture::create();
    let profile = screen_frame::Profile::new(640, 360, Quality::P720).unwrap();
    let (clock, mut wire, plan) = clock();
    let archive = Arc::new(Archive::open(root.join("archive")).unwrap());
    let mut take = media_take::Take::prepare(
        archive.clone(),
        plan.clone(),
        "Synthetic static Screen".into(),
        vec![media_take::TrackSpec::Screen {
            label: "Bildschirm 1".into(),
            settings: profile.settings(),
        }],
    )
    .await
    .unwrap();
    let before = Instant::now();
    let qpc = unsafe { MFGetSystemTime() };
    let after = Instant::now();
    let mut bridge = screen_frame::Bridge::new(profile, plan.origin(), before, qpc, after).unwrap();
    let mut capture = screen_capture::Capture::start(fixture.selected.as_ref().unwrap()).unwrap();
    let first = capture.next(Duration::from_secs(3)).unwrap();
    let first = bridge
        .frame(
            &first,
            Instant::now(),
            screen_frame::Color::OpaqueSdrSrgb709,
        )
        .unwrap();
    let start_us = ((clock.now_ms() + 400.) * 1000.).ceil() as u64;
    let stop_us = start_us + 13_250_001;
    let mut cadence = Cadence::new(start_us, profile.settings()).unwrap();
    let mut sources = std::collections::HashMap::new();
    let mut content = Vec::<Vec<u8>>::new();
    let mut source_proof = Vec::new();
    fn accept(
        frame: screen_frame::Frame,
        cadence: &mut Cadence,
        sources: &mut std::collections::HashMap<i64, (u64, usize)>,
        content: &mut Vec<Vec<u8>>,
        proof: &mut Vec<serde_json::Value>,
        root: &std::path::Path,
    ) {
        let index = content
            .iter()
            .position(|p| *p == frame.nv12)
            .unwrap_or_else(|| {
                let index = content.len();
                write(root, &format!("source-{index}.nv12"), &frame.nv12);
                content.push(frame.nv12.clone());
                index
            });
        sources.insert(frame.qpc_100ns, (frame.local_us, index));
        proof.push(json!({"qpc100ns":frame.qpc_100ns,"sourceUs":frame.local_us,"content":index}));
        cadence.push(frame).unwrap();
    }
    accept(
        first,
        &mut cadence,
        &mut sources,
        &mut content,
        &mut source_proof,
        &root,
    );
    cadence.stop(stop_us).unwrap();
    wire.phase = "recording".into();
    wire.ready = vec![plan.participant_id()];
    wire.start_at = Some(start_us as f64 / 1000. + 500.);
    let start = plan.start(&wire, &clock).unwrap();
    let stop = start
        .stop(plan.recording_id(), stop_us as f64 / 1000. + 500., &clock)
        .unwrap();
    take.start(start).unwrap();
    let media_take::Input::Video(input) = take.inputs()[0].clone() else {
        panic!("Screen input missing")
    };
    let change_at = start_us + 4_250_000;
    let checkpoint_at = start_us + 7_000_000;
    let mut changed = false;
    let mut checkpoint = None;
    let mut proof = Vec::new();
    let mut timeout_count = 0;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        assert!(
            Instant::now() < deadline,
            "own static cadence deadline exceeded"
        );
        let now = plan.origin().elapsed().as_micros() as u64;
        if !changed && now >= change_at {
            fixture.change();
            changed = true;
        }
        if checkpoint.is_none() && now >= checkpoint_at {
            let r = archive
                .scan(plan.recording_id(), plan.participant_id())
                .unwrap();
            assert!(r.segments.len() >= 2, "No durable progress before Stop");
            checkpoint = Some(
                json!({"atUs":now,"segments":r.segments.len(),"complete":r.complete,"mediaDurationUs":r.segments.iter().map(|s|s.media_duration_us).sum::<u64>()}),
            );
        }
        while let Some(p) = cadence.next(now).unwrap() {
            let (source_us, index) = sources[&p.origin.qpc_100ns];
            assert_eq!(p.origin.source_us, source_us);
            assert_eq!(p.bytes.as_ref(), content[index]);
            proof.push(json!({"atUs":p.at_us,"durationUs":p.duration_us,"kind":if p.origin.kind==video_worker::screen::Kind::Captured{"captured"}else{"held"},"qpc100ns":p.origin.qpc_100ns,"sourceUs":p.origin.source_us,"content":index}));
            input
                .screen_frame(
                    plan.origin() + Duration::from_micros(p.at_us),
                    p.duration_us,
                    p.bytes.to_vec(),
                    p.origin,
                )
                .unwrap();
        }
        if cadence.finished() {
            break;
        }
        let mut next = cadence.next_deadline_us().unwrap_or(stop_us + 100_000);
        if !changed {
            next = next.min(change_at);
        }
        if checkpoint.is_none() {
            next = next.min(checkpoint_at);
        }
        let wait = Duration::from_micros(next.saturating_sub(now).clamp(1, 500_000));
        match capture.next(wait) {
            Ok(raw) => {
                let frame = bridge
                    .frame(&raw, Instant::now(), screen_frame::Color::OpaqueSdrSrgb709)
                    .unwrap();
                if frame.local_us < stop_us {
                    accept(
                        frame,
                        &mut cadence,
                        &mut sources,
                        &mut content,
                        &mut source_proof,
                        &root,
                    );
                }
            }
            Err(screen_capture::Error::Timeout) => {
                timeout_count += 1;
            }
            other => panic!("Unexpected own input result: {:?}", other.err()),
        }
    }
    let joined = capture.join().unwrap();
    assert!(
        joined.actual_thread_joined
            && joined.end.is_ok()
            && joined.session_closed
            && joined.pool_closed
            && joined.handlers_removed
    );
    assert_eq!(joined.frame_leases, joined.frames_closed);
    assert_eq!(joined.frame_close_errors, 0);
    let report = take.close(Some(stop)).await.unwrap();
    assert!(report.complete);
    assert!(report.segments.len() >= 6);
    assert_eq!(
        report
            .segments
            .iter()
            .map(|s| s.media_duration_us)
            .sum::<u64>(),
        13_250_001
    );
    assert!(
        report
            .segments
            .iter()
            .all(|s| s.media_duration_us <= 4_000_000)
    );
    assert_eq!(
        report
            .segments
            .iter()
            .map(|s| s.frame_count.unwrap() as usize)
            .sum::<usize>(),
        proof.len()
    );
    assert!(proof.iter().any(|p| p["kind"] == "held"));
    assert!(timeout_count > 0);
    assert_eq!(content.len(), 2);
    // A new owner must wait for every old owner to retire; do not bypass the
    // production archive's process/file lock to test a reopen.
    drop(input);
    drop(take);
    drop(archive);
    let archive = Archive::open(root.join("archive")).unwrap();
    let reopened = archive
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    assert!(reopened.complete);
    assert_eq!(reopened.segments, report.segments);
    fs::create_dir(root.join("video-export")).unwrap();
    let export = archive
        .export_video(
            plan.recording_id(),
            plan.participant_id(),
            &root.join("video-export"),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert!(export.timeline.source_complete && export.timeline.coverage_verified);
    let pid = fixture.pid;
    let paints = target::paints();
    fixture.close();
    write(&root,"result.json",&serde_json::to_vec_pretty(&json!({"ownProcessId":std::process::id(),"targetProcessId":pid,"startUs":start_us,"stopUs":stop_us,"durationUs":13_250_001,"anchor":{"qpc100ns":qpc,"beforeUs":before.duration_since(plan.origin()).as_micros(),"afterUs":after.duration_since(plan.origin()).as_micros()},"sources":source_proof,"contents":content.len(),"pictures":proof,"liveCheckpoint":checkpoint,"captureTimeoutsWereIdle":timeout_count,"paints":paints,"capture":{"published":joined.published,"overwritten":joined.overwritten,"frameLeases":joined.frame_leases,"framesClosed":joined.frames_closed,"closeErrors":joined.frame_close_errors,"sessionClosed":joined.session_closed,"poolClosed":joined.pool_closed,"handlersRemoved":joined.handlers_removed,"actualThreadJoined":joined.actual_thread_joined},"archiveComplete":report.complete,"reopenedComplete":reopened.complete,"segments":report.segments,"videoExport":export,"creationQueueShutdown":true,"targetThreadJoined":true,"syntheticRoomClock":true,"normalScreenRecorderLiveEnabled":false,"presentationHoldsAreNotNewSourceFrames":true})).unwrap());
}
