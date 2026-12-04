//! Actual source/owner/codec/store threads over explicit synthetic SDK and AVC
//! boundaries. This does not open a camera or produce a decodable AVC picture.
use super::*;
use crate::{
    video_source::{self, Color, Source, State, Transfer},
    video_worker::{self, Binding, Spec, Worker, codec::Synthetic},
};
use localtake_native_core::{
    PreparedTake, RecorderTake, SessionClock, StartedTake, StoppedTake,
    originals::{Archive, CaptureWindow, Completion, Recording, SourceState, Track},
};
use std::{
    sync::{Condvar, Mutex, atomic::AtomicUsize},
    thread,
    time::Duration,
};

fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
fn wait(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(
            Instant::now() < end,
            "private iOS original fixture deadline"
        );
        thread::sleep(Duration::from_millis(1));
    }
}
fn plans() -> (PreparedTake, StartedTake, StoppedTake) {
    let mut clock = SessionClock::new();
    clock.welcome("synthetic-ios-original");
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(2));
        let now = clock.now_ms().floor();
        let id = clock.probe(now).unwrap();
        assert!(clock.accept(id, now + 100., now + 100., now, "synthetic-ios-original"));
    }
    let participant = uuid::Uuid::new_v4();
    let mut take = RecorderTake {
        id: uuid::Uuid::new_v4(),
        command_id: uuid::Uuid::new_v4(),
        created_at: "2026-11-11T00:00:00.000Z".into(),
        phase: "preparing".into(),
        participants: vec![participant],
        ready: vec![],
        excluded: Default::default(),
        start_at: None,
        stop_at: None,
        markers: Vec::new(),
    };
    let plan = clock
        .prepare_take(uuid::Uuid::new_v4(), participant, take.clone())
        .unwrap();
    take.phase = "recording".into();
    take.ready.push(participant);
    take.start_at = Some((clock.now_ms() + 350.).ceil());
    let start = plan.start(&take, &clock).unwrap();
    let stop = start
        .stop(take.id, start.server_start_ms() + 100., &clock)
        .unwrap();
    (plan, start, stop)
}
struct Shared {
    callback: Mutex<Option<Callback>>,
    prepares: AtomicUsize,
    starts: AtomicUsize,
    stops: AtomicUsize,
    drains: AtomicUsize,
    stop_entered: AtomicBool,
    hold: (Mutex<bool>, Condvar),
    stop_fault: AtomicBool,
}
impl Default for Shared {
    fn default() -> Self {
        Self {
            callback: Mutex::new(None),
            prepares: 0.into(),
            starts: 0.into(),
            stops: 0.into(),
            drains: 0.into(),
            stop_entered: false.into(),
            hold: (Mutex::new(false), Condvar::new()),
            stop_fault: false.into(),
        }
    }
}
impl Shared {
    fn callback(&self) -> Callback {
        self.callback.lock().unwrap().as_ref().unwrap().clone()
    }
    fn release(&self) {
        *self.hold.0.lock().unwrap() = false;
        self.hold.1.notify_all();
    }
}
struct Fake(Arc<Shared>);
impl Registration for Fake {
    fn prepare(&mut self, id: &str, _: Layout, callback: Callback) -> Result<()> {
        assert_eq!(id, "explicit-ios-original-camera");
        self.0.prepares.fetch_add(1, Ordering::AcqRel);
        *self.0.callback.lock().unwrap() = Some(callback);
        Ok(())
    }
    fn check(&mut self) -> Result<()> {
        Ok(())
    }
    fn start(&mut self) -> Result<()> {
        self.0.starts.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.0.stops.fetch_add(1, Ordering::AcqRel);
        self.0.stop_entered.store(true, Ordering::Release);
        let guard = self.0.hold.0.lock().unwrap();
        let (guard, t) = self
            .0
            .hold
            .1
            .wait_timeout_while(guard, Duration::from_secs(5), |v| *v)
            .unwrap();
        if (t.timed_out() && *guard) || self.0.stop_fault.load(Ordering::Acquire) {
            Err(Error::State)
        } else {
            Ok(())
        }
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.0.drains.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}
fn close(source: &mut Source) -> video_source::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(source.close())
}
fn ended(state: &tokio::sync::watch::Receiver<State>) -> video_source::Result<()> {
    wait(|| matches!(*state.borrow(), State::Ended(_)));
    match *state.borrow() {
        State::Ended(r) => r,
        _ => unreachable!(),
    }
}
struct Fixture {
    root: tempfile::TempDir,
    archive: Arc<Archive>,
    worker: Worker,
    input: video_worker::Input,
    status: tokio::sync::watch::Receiver<video_worker::Status>,
    plan: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    recording: Recording,
    track: Track,
    camera: Camera,
    life: Lifecycle,
    admitted: Arc<AtomicBool>,
    room: Arc<AtomicBool>,
    occupied: Arc<AtomicBool>,
    shared: Arc<Shared>,
    codec: Synthetic,
    source: Option<Source>,
    state: Option<tokio::sync::watch::Receiver<State>>,
}
impl Fixture {
    fn new() -> Self {
        let (plan, start, stop) = plans();
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let spec = Spec {
            participant_name: "Synthetic".into(),
            label: "Camera".into(),
            settings: settings(),
        };
        let (recording, track) = video_worker::ios_camera::metadata(&plan, &spec);
        let codec = Synthetic::default();
        let (worker, input, status) = Worker::spawn_synthetic_ios_camera_track(
            archive.clone(),
            plan.clone(),
            spec,
            Binding {
                recording: recording.clone(),
                track: track.clone(),
            },
            codec.clone(),
        )
        .unwrap();
        wait(|| status.borrow().state == video_worker::State::Prepared);
        let life = Lifecycle::default();
        let admitted = Arc::new(AtomicBool::new(true));
        let camera = Camera::selected_under(
            "explicit-ios-original-camera".into(),
            life.clone(),
            admitted.clone(),
        )
        .unwrap();
        Self {
            root,
            archive,
            worker,
            input,
            status,
            plan,
            start,
            stop,
            recording,
            track,
            camera,
            life,
            admitted,
            room: Arc::new(AtomicBool::new(true)),
            occupied: Arc::new(AtomicBool::new(false)),
            shared: Arc::new(Shared::default()),
            codec,
            source: None,
            state: None,
        }
    }
    fn factory(&self) -> Factory {
        let shared = self.shared.clone();
        self.camera.original_scoped_with(
            self.occupied.clone(),
            move |_| Fake(shared.clone()),
            Some(self.room.clone()),
        )
    }
    fn launch(&mut self) {
        let (source, state) =
            self.factory()(self.plan.clone(), settings(), self.input.clone()).unwrap();
        wait(|| *state.borrow() == State::Prepared);
        assert_eq!(self.shared.starts.load(Ordering::Acquire), 0);
        self.source = Some(source);
        self.state = Some(state);
    }
    fn run(&mut self) {
        self.launch();
        self.input.start(self.start.clone()).unwrap();
        self.source
            .as_ref()
            .unwrap()
            .start(self.start.clone())
            .unwrap();
        wait(|| self.shared.callback().original_running());
    }
    fn at(&self, index: u64) -> u64 {
        (self.start.local_start_ms() * 1_000_000.).round() as u64 + index * 1_000_000_000 / 30
    }
    fn emit(&self, index: u64, copy: impl FnOnce(&mut [u8]) -> Result<Color>) -> Result<bool> {
        let at = self.at(index);
        if let Some(delay) = Duration::from_nanos(at).checked_sub(self.plan.origin().elapsed()) {
            thread::sleep(delay);
        }
        let stamp = macos::original_tests::fact(
            self.plan.origin(),
            at,
            macos::Time {
                value: 60 + index as i64,
                scale: 30,
                flags: 1,
                epoch: 0,
            },
            0,
        );
        let callback = self.shared.callback();
        let result = callback.fill_original(
            stamp,
            macos::Time {
                value: 1,
                scale: 30,
                flags: 1,
                epoch: 0,
            },
            copy,
        );
        if result != Ok(true) {
            eprintln!(
                "ios original synthetic acquisition rejected: index={index} planned_ns={at} now_ns={} lag_ns={} result={result:?} phase={:?} source={:?} writer={:?} starts={} stops={} drains={} encoded={}",
                self.plan.origin().elapsed().as_nanos(),
                self.plan
                    .origin()
                    .elapsed()
                    .as_nanos()
                    .saturating_sub(at as u128),
                callback.diagnostic_phase(),
                self.state.as_ref().map(|s| *s.borrow()),
                *self.status.borrow(),
                self.shared.starts.load(Ordering::Acquire),
                self.shared.stops.load(Ordering::Acquire),
                self.shared.drains.load(Ordering::Acquire),
                self.codec.trace.lock().unwrap().pixels.len()
            );
        }
        result
    }
    fn pictures(&self) {
        for i in 0..3 {
            assert!(
                self.emit(i, |b| {
                    b.fill(10 + i as u8);
                    Ok(Color::Bt709Limited(Transfer::Bt709))
                })
                .unwrap()
            );
        }
        wait(|| self.codec.trace.lock().unwrap().pixels.len() >= 2);
    }
    fn finish(mut self, saved: bool) -> (Vec<Vec<u8>>, video_worker::State) {
        if let Some(mut source) = self.source.take() {
            let result = close(&mut source);
            assert_eq!(result.is_ok(), saved);
        }
        let _ = self.input.stop(self.stop.clone());
        let out = self.worker.close_blocking().unwrap();
        assert_eq!(
            out.source.as_ref().unwrap().state == SourceState::Saved,
            saved,
            "{:?}",
            out.status.error
        );
        assert_eq!(out.status.error.is_none(), saved);
        assert_eq!(self.codec.trace.lock().unwrap().dropped, 1);
        let completion = Completion {
            format_version: 1,
            recording_id: self.recording.recording_id,
            participant_id: self.recording.participant_id,
            finished_at: "2026-11-11T00:00:01.000Z".into(),
            sources: vec![out.source.clone().unwrap()],
            issues: out
                .status
                .error
                .map(|e| vec![e.to_string()])
                .unwrap_or_default(),
            timing: Some(CaptureWindow {
                start_ms: self.start.local_start_ms(),
                stop_ms: self.stop.local_stop_ms(),
            }),
        };
        let before = self.archive.finish(&self.recording, &completion).unwrap();
        assert_eq!(before.complete, saved, "{:?}", before.issues);
        assert_eq!(before.tracks.len(), 1);
        assert_eq!(before.tracks[0].settings, self.track.settings);
        assert_eq!(before.recording.recording_id, self.plan.recording_id());
        assert_eq!(before.recording.participant_id, self.plan.participant_id());
        drop(self.archive);
        let reopened = Archive::open(self.root.path()).unwrap();
        let report = reopened
            .scan(self.recording.recording_id, self.recording.participant_id)
            .unwrap();
        assert_eq!(report.complete, saved);
        assert_eq!(report.segments, before.segments);
        assert_eq!(report.tracks[0].track_id, self.track.track_id);
        assert_eq!(report.tracks[0].clock, self.plan.clock().original());
        let directory = self
            .root
            .path()
            .join("local")
            .join(self.recording.recording_id.to_string())
            .join(self.recording.participant_id.to_string())
            .join("tracks")
            .join(self.track.track_id.to_string())
            .join(self.track.epoch_id.to_string());
        let bytes = report
            .segments
            .iter()
            .map(|segment| std::fs::read(directory.join(&segment.file_name)).unwrap())
            .collect();
        (bytes, out.status.state)
    }
}
fn sei(segments: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut values = vec![];
    for bytes in segments {
        let mut box_at = 0;
        while box_at < bytes.len() {
            let size = u32::from_be_bytes(bytes[box_at..box_at + 4].try_into().unwrap()) as usize;
            assert!(size >= 8 && box_at + size <= bytes.len());
            if &bytes[box_at + 4..box_at + 8] == b"mdat" {
                let mut at = box_at + 8;
                // The pinned mp4 0.14 writer reserves this exact eight-byte
                // wide box inside mdat before its first sample offset.
                assert_eq!(&bytes[at..at + 8], b"\0\0\0\x08wide");
                at += 8;
                while at < box_at + size {
                    let len = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
                    at += 4;
                    let nal = &bytes[at..at + len];
                    if nal[0] & 31 == 6 {
                        let mut rbsp = vec![];
                        let mut zeros = 0;
                        for &byte in &nal[1..] {
                            if zeros >= 2 && byte == 3 {
                                zeros = 0;
                                continue;
                            }
                            rbsp.push(byte);
                            zeros = if byte == 0 { zeros + 1 } else { 0 };
                        }
                        if rbsp[0] == 5 && rbsp[1] == 157 {
                            let payload = rbsp[2..159].to_vec();
                            if payload[..16] == video_worker::macos_camera::UUID {
                                values.push(payload);
                            }
                        }
                    }
                    at += len;
                }
            }
            box_at += size;
        }
    }
    values
}

#[test]
fn original_uses_ios_metadata_and_preserves_three_rational_facts_through_real_store_reopen() {
    let mut f = Fixture::new();
    let first = (f.start.local_start_ms() * 1000.).round() as u64;
    assert!(f.track.settings.contains_key("nativeIosCameraInput"));
    assert!(!f.track.settings.keys().any(|k| k.starts_with("nativeMac")));
    assert!(!format!("{:?}", f.track.settings).contains("explicit-ios-original-camera"));
    f.run();
    f.pictures();
    let shared = f.shared.clone();
    let trace = f.codec.trace.clone();
    let occupied = f.occupied.clone();
    let (segments, state) = f.finish(true);
    assert_eq!(state, video_worker::State::Saved);
    assert!(!occupied.load(Ordering::Acquire));
    assert_eq!(shared.starts.load(Ordering::Acquire), 1);
    assert_eq!(shared.stops.load(Ordering::Acquire), 1);
    assert_eq!(shared.drains.load(Ordering::Acquire), 1);
    assert_eq!(trace.lock().unwrap().pixels, [10, 11, 12]);
    let facts = sei(&segments);
    assert_eq!(facts.len(), 3);
    for (i, p) in facts.iter().enumerate() {
        assert_eq!(
            i64::from_be_bytes(p[17..25].try_into().unwrap()),
            60 + i as i64
        );
        assert_eq!(i32::from_be_bytes(p[25..29].try_into().unwrap()), 30);
        assert_eq!(i64::from_be_bytes(p[41..49].try_into().unwrap()), 1);
        assert_eq!(i32::from_be_bytes(p[49..53].try_into().unwrap()), 30);
        assert_eq!(
            u64::from_be_bytes(p[137..145].try_into().unwrap()),
            i as u64 + 1
        );
        assert_eq!(
            u64::from_be_bytes(p[145..153].try_into().unwrap()),
            first + i as u64 * 1_000_000 / 30
        );
        assert_eq!(u32::from_be_bytes(p[153..157].try_into().unwrap()), 33_333);
    }
}
#[test]
fn original_factory_rejects_revoked_selection_inventory_room_and_short_scene_cycle_before_sdk_work()
{
    for mode in 0..5 {
        let mut f = Fixture::new();
        let factory = f.factory();
        assert_eq!(f.shared.prepares.load(Ordering::Acquire), 0);
        match mode {
            0 => f.camera.revoke(),
            1 => f.admitted.store(false, Ordering::Release),
            2 => f.room.store(false, Ordering::Release),
            3 => {
                f.life.suspend();
                f.life.resume();
            }
            _ => {
                let old = std::mem::replace(
                    &mut f.camera,
                    Camera::selected("explicit-ios-original-camera".into(), f.life.clone())
                        .unwrap(),
                );
                drop(old);
            }
        }
        assert!(matches!(
            factory(f.plan.clone(), settings(), f.input.clone()),
            Err(video_source::Error::Unavailable)
        ));
        assert_eq!(f.shared.prepares.load(Ordering::Acquire), 0);
        assert!(!f.occupied.load(Ordering::Acquire));
    }
}
#[test]
fn original_rejects_foreign_take_settings_and_mac_input_before_camera_preparation() {
    let f = Fixture::new();
    let factory = f.factory();
    let (foreign, _, _) = plans();
    assert!(matches!(
        factory(foreign, settings(), f.input.clone()),
        Err(video_source::Error::Worker(video_worker::Error::Input))
    ));
    let mut wrong = settings();
    wrong.bitrate += 1;
    assert!(matches!(
        factory(f.plan.clone(), wrong, f.input.clone()),
        Err(video_source::Error::Worker(video_worker::Error::Input))
    ));
    let probe = video_worker::macos_camera::tests::InputProbe::new(&f.plan, settings());
    assert!(matches!(
        factory(f.plan.clone(), settings(), probe.input()),
        Err(video_source::Error::Worker(video_worker::Error::Input))
    ));
    assert_eq!(f.shared.prepares.load(Ordering::Acquire), 0);
    assert!(!f.occupied.load(Ordering::Acquire));
}
#[test]
fn prepared_original_revocation_denies_start_and_still_stops_drains_and_joins() {
    let mut f = Fixture::new();
    f.launch();
    f.room.store(false, Ordering::Release);
    f.input.start(f.start.clone()).unwrap();
    f.source.as_ref().unwrap().start(f.start.clone()).unwrap();
    assert_eq!(
        ended(f.state.as_ref().unwrap()),
        Err(video_source::Error::Unavailable)
    );
    let shared = f.shared.clone();
    let occupied = f.occupied.clone();
    let (_, state) = f.finish(false);
    assert_eq!(state, video_worker::State::Failed);
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert_eq!(shared.stops.load(Ordering::Acquire), 1);
    assert_eq!(shared.drains.load(Ordering::Acquire), 1);
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn revocation_during_copy_preserves_only_admitted_original_prefix_and_never_reports_saved() {
    let mut f = Fixture::new();
    f.run();
    f.pictures();
    wait(|| f.status.borrow().frames >= 1);
    let ticket = f.room.clone();
    assert_eq!(
        f.emit(3, |b| {
            b.fill(77);
            ticket.store(false, Ordering::Release);
            Ok(Color::Bt709Limited(Transfer::Bt709))
        }),
        Err(Error::Changed)
    );
    assert!(ended(f.state.as_ref().unwrap()).is_err());
    let trace = f.codec.trace.clone();
    let occupied = f.occupied.clone();
    let (segments, state) = f.finish(false);
    assert_eq!(state, video_worker::State::Partial);
    assert!(!occupied.load(Ordering::Acquire));
    let pixels = trace.lock().unwrap().pixels.clone();
    assert!(pixels.starts_with(&[10, 11]));
    assert!(pixels.len() <= 3);
    assert!(!pixels.contains(&77));
    assert_eq!(sei(&segments).len(), pixels.len());
}
#[test]
fn live_and_original_share_slot_until_actual_original_stop_drain_and_os_join() {
    let mut f = Fixture::new();
    f.launch();
    *f.shared.hold.0.lock().unwrap() = true;
    let mut source = f.source.take().unwrap();
    let closing = thread::spawn(move || close(&mut source));
    wait(|| f.shared.stop_entered.load(Ordering::Acquire));
    assert!(f.occupied.load(Ordering::Acquire));
    let shared = f.shared.clone();
    let live = f.camera.factory_scoped_with(
        settings(),
        f.occupied.clone(),
        move |_| Fake(shared.clone()),
        Some(f.room.clone()),
    );
    let (mut rejected, state) = live(f.plan.origin()).unwrap();
    assert_eq!(ended(&state), Err(video_source::Error::Unavailable));
    assert_eq!(close(&mut rejected), Err(video_source::Error::Unavailable));
    assert_eq!(f.shared.prepares.load(Ordering::Acquire), 1);
    f.shared.release();
    assert_eq!(closing.join().unwrap(), Ok(()));
    assert_eq!(f.shared.drains.load(Ordering::Acquire), 1);
    assert!(!f.occupied.load(Ordering::Acquire));
}
#[test]
fn unconfirmed_original_retirement_quarantines_slot_even_after_choice_replacement() {
    let mut f = Fixture::new();
    f.launch();
    f.shared.stop_fault.store(true, Ordering::Release);
    let mut source = f.source.take().unwrap();
    assert_eq!(close(&mut source), Err(video_source::Error::Thread));
    assert!(f.occupied.load(Ordering::Acquire));
    let mut next = Fixture::new();
    next.occupied = f.occupied.clone();
    let factory = next.factory();
    let (mut rejected, state) = factory(next.plan.clone(), settings(), next.input.clone()).unwrap();
    assert_eq!(ended(&state), Err(video_source::Error::Unavailable));
    assert_eq!(close(&mut rejected), Err(video_source::Error::Unavailable));
    assert_eq!(next.shared.prepares.load(Ordering::Acquire), 0);
    assert_eq!(f.shared.prepares.load(Ordering::Acquire), 1);
    // Failed Stop provides no quiescence proof; the shared owner deliberately
    // retains this exact registration without detaching its delegate.
    assert_eq!(f.shared.drains.load(Ordering::Acquire), 0);
    assert!(f.occupied.load(Ordering::Acquire));
}
#[test]
fn ios_worker_rejects_mac_metadata_and_changed_orientation_without_creating_codec() {
    let f = Fixture::new();
    for mac in [true, false] {
        let spec = Spec {
            participant_name: "Synthetic".into(),
            label: "Camera".into(),
            settings: settings(),
        };
        let (recording, mut track) = if mac {
            video_worker::macos_camera_metadata(&f.plan, &spec)
        } else {
            video_worker::ios_camera::metadata(&f.plan, &spec)
        };
        if !mac {
            track
                .settings
                .insert("nativeIosCameraOrientation".into(), "changed".into());
        }
        let codec = Synthetic::default();
        let trace = codec.trace.clone();
        assert!(matches!(
            Worker::spawn_synthetic_ios_camera_track(
                f.archive.clone(),
                f.plan.clone(),
                spec,
                Binding { recording, track },
                codec
            ),
            Err(video_worker::Error::Input)
        ));
        assert_eq!(trace.lock().unwrap().created, 0);
    }
}
