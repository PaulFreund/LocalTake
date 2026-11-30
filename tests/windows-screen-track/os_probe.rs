use super::{media_take, screen_capture, screen_frame, video_worker};
use localtake_native_core::{
    Quality, RecorderTake, SessionClock,
    originals::{Archive, Kind},
};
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

#[path = "../windows-screen-picker/own_window.rs"]
mod target;
struct Fixture {
    selected: Option<screen_capture::Selected>,
    thread: Option<JoinHandle<()>>,
    tid: u32,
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
                "LocalTake synthetic Screen track {}",
                Uuid::new_v4()
            ));
            let selected =
                screen_capture::Selected::for_own_test_window(HWND(window.hwnd as *mut _)).unwrap();
            tx.send((selected, GetCurrentThreadId(), window.pid))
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
        let (selected, tid, pid) = rx.recv_timeout(Duration::from_secs(15)).unwrap();
        Self {
            selected: Some(selected),
            thread: Some(thread),
            tid,
            pid,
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
    assert!(clock.welcome("synthetic-screen-track-epoch"));
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(3));
        let n = clock.now_ms();
        let t1 = clock.probe(n).unwrap();
        assert!(clock.accept(
            t1,
            n + 500.1,
            n + 500.1,
            n + 0.2,
            "synthetic-screen-track-epoch"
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
#[ignore = "Creates/captures only a new own synthetic window; requires interactive Windows. Explicit fresh root required."]
fn own_compositor_screen_original() {
    let root = PathBuf::from(
        std::env::var_os("LOCALTAKE_SCREEN_TRACK_ROOT").expect("fresh root required"),
    );
    let cwd = std::env::current_dir().unwrap();
    let parent = fs::canonicalize(root.parent().unwrap()).unwrap();
    assert_eq!(parent, fs::canonicalize(cwd.join("work")).unwrap());
    let name = root.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("screen-track-runtime-") && name.len() == 53);
    fs::create_dir(&root).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let mut fixture=Fixture::create();let profile=screen_frame::Profile::new(640,360,Quality::P720).unwrap();
        let (clock,mut wire,plan)=clock();let archive=Arc::new(Archive::open(&root.join("archive")).unwrap());
        let spec=video_worker::Spec{participant_name:"Synthetic Screen track".into(),label:"Bildschirm 1".into(),settings:profile.settings()};
        let (recording,screen)=video_worker::screen_metadata(&plan,&spec).unwrap();
        assert_eq!(screen.kind,Kind::Screen);
        assert!(matches!(video_worker::Worker::spawn_track(archive.clone(),plan.clone(),spec,video_worker::Binding{recording,track:screen}),Err(video_worker::Error::Input)));
        let spec=video_worker::Spec{participant_name:"Synthetic Screen track".into(),label:"Bildschirm 1".into(),settings:profile.settings()};
        let (recording,camera)=video_worker::metadata(&plan,&spec);
        assert_eq!(camera.kind,Kind::Video);
        assert!(matches!(video_worker::Worker::spawn_screen_track(archive.clone(),plan.clone(),spec,video_worker::Binding{recording,track:camera}),Err(video_worker::Error::Input)));
        let mut take=media_take::Take::prepare(archive.clone(),plan.clone(),"Synthetic Screen track".into(),vec![media_take::TrackSpec::Screen{label:"Bildschirm 1".into(),settings:profile.settings()}]).await.unwrap();
        assert_eq!(take.tracks.len(),1);assert_eq!(take.tracks[0].kind,Kind::Screen);
        let track=take.tracks[0].clone();let recording=take.recording.clone();
        let media_take::Input::Video(input)=take.inputs()[0].clone() else{panic!("screen encoder input missing")};
        let start_us=((clock.now_ms()+150.)*1000.).ceil() as u64;
        wire.phase="recording".into();wire.ready=vec![plan.participant_id()];wire.start_at=Some(start_us as f64/1000.+500.);
        let start=plan.start(&wire,&clock).unwrap();take.start(start.clone()).unwrap();
        let before=Instant::now();let qpc=unsafe{MFGetSystemTime()};let after=Instant::now();
        let mut bridge=screen_frame::Bridge::new(profile,plan.origin(),before,qpc,after).unwrap();
        let mut capture=screen_capture::Capture::start(fixture.selected.as_ref().unwrap()).unwrap();
        let mut pending:Option<screen_frame::Frame>=None;let mut proof=Vec::new();let mut raw_saved=false;
        let deadline=Instant::now()+Duration::from_secs(15);let end_us;
        loop {
            assert!(Instant::now()<deadline,"measured source interval unavailable");
            let raw=capture.next(Duration::from_secs(2)).unwrap();
            let frame=bridge.frame(&raw,Instant::now(),screen_frame::Color::OpaqueSdrSrgb709).unwrap();
            if frame.local_us<start_us {continue;}
            if !raw_saved {write(&root,"source.bgra",&raw.bytes);write(&root,"converted.nv12",&frame.nv12);raw_saved=true;}
            if let Some(previous)=pending.take() {
                let duration=u32::try_from(frame.local_us-previous.local_us).unwrap();assert!((1..=1_000_000).contains(&duration),"Screen cadence writer policy still pending for >1s gaps");
                input.wait_capacity().await.unwrap();
                proof.push(json!({"qpc100ns":previous.qpc_100ns,"localUs":previous.local_us,"durationUs":duration}));
                input.screen_frame(plan.origin()+Duration::from_micros(previous.local_us),duration,previous.nv12,video_worker::screen::Origin{kind:video_worker::screen::Kind::Captured,qpc_100ns:previous.qpc_100ns,source_us:previous.local_us}).unwrap();
                if proof.len()==12 {end_us=frame.local_us;break;}
            }
            pending=Some(frame);
        }
        let joined=capture.join().unwrap();assert!(joined.actual_thread_joined);assert!(joined.end.is_ok());
        assert_eq!(joined.frame_leases,joined.frames_closed);assert_eq!(joined.frame_close_errors,0);
        let stop=start.stop(plan.recording_id(),end_us as f64/1000.+500.,&clock).unwrap();
        let report=take.close(Some(stop)).await.unwrap();
        assert_eq!(report.tracks.len(),1);assert_eq!(report.tracks[0].kind,Kind::Screen);
        assert!(!report.segments.is_empty());assert!(take.statuses().iter().all(|s|s.kind==Kind::Screen&&s.error.is_none()));
        let frame_count:u32=report.segments.iter().map(|s|s.frame_count.unwrap()).sum();assert_eq!(frame_count,12);
        assert_eq!(report.segments[0].media_start_us,proof[0]["localUs"].as_u64().unwrap());
        fs::create_dir(root.join("video-export")).unwrap();
        let export=archive.export_video(recording.recording_id,recording.participant_id,&root.join("video-export"),&AtomicBool::new(false),|_|{}).unwrap();
        let pid=fixture.pid;fixture.close();
        write(&root,"result.json",&serde_json::to_vec_pretty(&json!({"ownProcessId":std::process::id(),"targetProcessId":pid,"geometry":[640,360],"originalPixels":true,"previewUsed":false,"sourceColor":"known own SDR sRGB GDI fixture only","anchor":{"qpc100ns":qpc,"beforeUs":before.duration_since(plan.origin()).as_micros(),"afterUs":after.duration_since(plan.origin()).as_micros()},"pictures":proof,"endUs":end_us,"encodedPictures":frame_count,"screenTrack":track,"sourceStatuses":take.statuses(),"archiveComplete":report.complete,"segments":report.segments,"videoExport":export,"capture":{"actualThreadJoined":joined.actual_thread_joined,"frameLeases":joined.frame_leases,"framesClosed":joined.frames_closed,"closeErrors":joined.frame_close_errors,"sessionClosed":joined.session_closed,"poolClosed":joined.pool_closed,"handlersRemoved":joined.handlers_removed},"creationQueueShutdown":true,"targetThreadJoined":true,"syntheticRoomClock":true,"normalUiRecordingEnabled":false,"staticCadenceWriterPolicyStillPending":true})).unwrap());
    });
}
