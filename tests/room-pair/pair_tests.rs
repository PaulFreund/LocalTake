//! Two-host room pair (Paul, 26.11.: "automatisierter Test mit PRIDE und
//! AMBOSS"). The normal room actor and native live path (real encoders,
//! WebRTC over the LAN, real decoders) on two real machines, with explicitly
//! synthetic camera/microphone generators and a silent audio sink: no
//! sensor, no speaker, no original take. Started explicitly on each host:
//!   LOCALTAKE_PAIR_ROOT    fresh directory below the current directory
//!   LOCALTAKE_PAIR_ROLE    "host" (creates the room) or "guest" (joins)
//!   LOCALTAKE_PAIR_SERVER  coordinator URL (host)
//!   LOCALTAKE_PAIR_INVITE  invite link (guest; the host writes invite.json)
//! Each side writes result.json with what it decoded from the other side.
//! Opt-in only (Paul 30.11.: "Bitte mit echter Kamera testen"):
//!   LOCALTAKE_PAIR_REAL_CAMERA      label part of a real camera, chosen through
//!                                   the studio's own device path (microphone
//!                                   stays synthetic)
//!   LOCALTAKE_PAIR_RECORD_SECONDS   host: one shared take of that length after
//!                                   the live measurement, original files listed
use super::*;
use crate::{
    audio_source, audio_worker, playback, video_display, video_encoder::Settings, video_source,
};
use localtake_native_core::{Command, Quality, Snapshot, Store, run_with_media};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, AtomicUsize, Ordering},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, watch};

// Per role, so each side can tell the other's picture/tone from its own.
static LUMA: AtomicU32 = AtomicU32::new(60);
static TONE: AtomicU32 = AtomicU32::new(440);
// What this side itself produced/consumed, so a short count on the other side
// can be told apart from a slow generator (e.g. background timer coalescing).
static CAMERA_FRAMES: AtomicUsize = AtomicUsize::new(0);
static OUTPUT_QUANTA: AtomicUsize = AtomicUsize::new(0);
// The other side's first parameter sets and a few access units (Annex B), so
// its color signalling and decoding can be examined and replayed offline.
static RECEIVED: std::sync::Mutex<Vec<(bool, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());
struct Recording(Box<dyn video_display::Decoder>);
impl video_display::Decoder for Recording {
    fn decode(
        &mut self,
        unit: &localtake_native_core::incoming_video::Unit,
        display: bool,
    ) -> video_display::Result<Option<localtake_native_core::incoming_video::Frame>> {
        let mut r = RECEIVED.lock().unwrap();
        if (unit.key || !r.is_empty()) && r.len() < 90 {
            r.push((unit.key, unit.bytes.clone()));
        }
        drop(r);
        self.0.decode(unit, display)
    }
    fn needs_poll(&self) -> bool {
        self.0.needs_poll()
    }
    fn poll(
        &mut self,
        display: bool,
    ) -> video_display::Result<Option<localtake_native_core::incoming_video::Frame>> {
        self.0.poll(display)
    }
}
fn parameter_sets() -> Value {
    let r = RECEIVED.lock().unwrap();
    let Some((_, key)) = r.first() else {
        return Value::Null;
    };
    let mut sets = Vec::new();
    for nal in annex_b(key) {
        if matches!(nal.first().map(|b| b & 31), Some(7 | 8)) {
            sets.push(nal.iter().map(|b| format!("{b:02x}")).collect::<String>());
        }
    }
    json!(sets)
}
fn annex_b(bytes: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        if bytes[i] == 0 && bytes[i + 1] == 0 && bytes[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(n, &s)| {
            let mut end = starts.get(n + 1).map_or(bytes.len(), |&e| e - 3);
            while end > s && bytes[end - 1] == 0 {
                end -= 1;
            }
            &bytes[s..end]
        })
        .collect()
}

fn camera_settings(_: Quality) -> Settings {
    Settings {
        width: 640,
        height: 360,
        rate_num: 15,
        rate_den: 1,
        bitrate: 1_000_000,
    }
}
fn camera(control: video_source::Control) -> video_source::Result<()> {
    if !control.prepared() {
        return Ok(());
    }
    let Some(start) = control.wait_capture() else {
        return Ok(());
    };
    let origin = control.plan.origin();
    let (mut timeline, mut at) = match start {
        video_source::CaptureStart::Recording(start) => (
            video_source::Timeline::new(&start, control.settings)?,
            (start.local_start_ms() * 1000.).round() as u64,
        ),
        video_source::CaptureStart::Live(at) => {
            (video_source::Timeline::live(at, control.settings)?, at)
        }
    };
    timeline.set_color(video_source::Color::Bt709Limited(
        video_source::Transfer::Bt709,
    ));
    let (w, h) = (
        control.settings.width as usize,
        control.settings.height as usize,
    );
    let luma = LUMA.load(Ordering::Acquire) as u8;
    let mut n = 0usize;
    loop {
        if !control.wait_until(origin + Duration::from_micros(at)) {
            break;
        }
        let mut nv12 = vec![128; w * h * 3 / 2];
        nv12[..w * h].fill(luma);
        // A moving bar, so every picture differs and the encoder keeps sending.
        let x0 = (n * 16) % (w - 32);
        for row in nv12[..w * h].chunks_exact_mut(w) {
            row[x0..x0 + 32].fill(235);
        }
        timeline.push(&control, at, nv12)?;
        CAMERA_FRAMES.fetch_add(1, Ordering::AcqRel);
        at += 66_667;
        n += 1;
    }
    timeline.finish(&control)
}
fn microphone(control: audio_source::Control) -> audio_source::Result<()> {
    let settings = audio_worker::Settings {
        sample_rate: 48_000,
        channels: 1,
    };
    let format = audio_source::Format::float(settings)?;
    if !control.prepared(format)? {
        return Ok(());
    }
    let Some(start) = control.wait_capture() else {
        return Ok(());
    };
    if !control.running()? {
        return Ok(());
    }
    let origin = control.plan.origin();
    let anchor = Instant::now();
    let qpc = 1_000_000_000;
    let correlation = audio_source::Correlation::new(origin, anchor, qpc, anchor)?;
    let (mut recording, mut live, samples) = match start {
        audio_source::CaptureStart::Recording(start) => {
            let mut timeline = audio_source::Timeline::new(start.take, format, correlation)?;
            timeline.observe(start.observer);
            (Some(timeline), None, Some(start.samples))
        }
        audio_source::CaptureStart::Live(observer) => (
            None,
            Some(audio_source::LiveTimeline::new(
                origin,
                format,
                correlation,
                observer,
            )?),
            None,
        ),
    };
    let step = TONE.load(Ordering::Acquire) as f32 * std::f32::consts::TAU / 48_000.;
    let mut n = 0u64;
    while control.wait_until(anchor + Duration::from_millis(n * 20)) {
        let values = (0..960)
            .flat_map(|i| (((n * 960 + i) as f32 * step).sin() * 0.1).to_le_bytes())
            .collect::<Vec<_>>();
        let packet = audio_source::Packet {
            position: n * 960,
            qpc_hns: qpc + n * 200_000,
            frames: 960,
            flags: 0,
            bytes: Some(&values),
        };
        if let Some(timeline) = recording.as_mut() {
            timeline.push(samples.as_ref().unwrap(), packet, Instant::now())?;
        } else {
            live.as_mut().unwrap().push(packet, Instant::now())?;
        }
        n += 1;
    }
    Ok(())
}
/// Chosen like the studio does it: the first camera and microphone of their
/// kind carry the live request themselves (the B40 rule), no extra toggle.
fn synthetic_choices() -> Selection {
    let selection: Selection = Default::default();
    {
        let mut c = selection.lock().unwrap();
        let real = std::env::var("LOCALTAKE_PAIR_REAL_CAMERA").ok();
        for kind in [Kind::Camera, Kind::Input] {
            if let (Kind::Camera, Some(name)) = (kind, &real) {
                let inventory =
                    crate::devices::query(&std::sync::atomic::AtomicBool::new(false));
                let device = inventory
                    .devices
                    .iter()
                    .find(|d| d.kind == Kind::Camera && d.label.contains(name.as_str()))
                    .expect("requested real camera is not listed");
                c.add(Kind::Camera, device.id.clone(), device.label.clone())
                    .unwrap();
                continue;
            }
            c.entries.push(Choice {
                                device_slot: None,
                android_camera: None,
                mac_input: None,
                macos_camera: None,
                ios_input: None,
                ios_camera: None,
                id: format!("synthetic-pair-{kind:?}"),
                kind,
                label: format!("Synthetic {kind:?}"),
                spec: if kind == Kind::Camera {
                    Spec::Video {
                        #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                        device_id: None,
                        settings: camera_settings,
                        label: String::new(),
                        source: Arc::new(|plan, settings, input| {
                            video_source::Source::spawn(plan, settings, input, camera)
                        }),
                        live_source: Some(Arc::new(|origin| {
                            video_source::Source::spawn_live(
                                origin,
                                camera_settings(Quality::P720),
                                camera,
                            )
                        })),
                    }
                } else {
                    Spec::Audio {
                        #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                        device_id: None,
                        label: String::new(),
                        source: Arc::new(|plan| audio_source::Source::spawn(plan, microphone)),
                        live_source: Some(Arc::new(|origin| {
                            audio_source::Source::spawn_live(origin, microphone)
                        })),
                    }
                },
            });
            c.chosen_for_room(kind, true);
        }
        assert!(c.live_requested() && c.audio_requested());
    }
    selection
}
struct SilentOutput {
    signal: Arc<playback::Signal>,
    samples: Arc<AtomicUsize>,
    next: Option<Instant>,
}
impl playback::Output for SilentOutput {
    fn capacity(&mut self) -> playback::Result<Option<usize>> {
        // Paced against absolute 20 ms deadlines like a device clock, so a
        // late wake-up does not slow consumption below real time.
        let next = self.next.unwrap_or_else(Instant::now) + Duration::from_millis(20);
        if let Some(wait) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        self.next = Some(next);
        OUTPUT_QUANTA.fetch_add(1, Ordering::AcqRel);
        Ok((!self.signal.stopped()).then_some(960))
    }
    fn write(&mut self, values: &[f32]) -> playback::Result<()> {
        if values.iter().any(|v| v.abs() > 0.001) {
            self.samples.fetch_add(values.len(), Ordering::AcqRel);
        }
        Ok(())
    }
}
struct Pair {
    commands: mpsc::Sender<Command>,
    state: watch::Receiver<Snapshot>,
    task: tokio::task::JoinHandle<()>,
    audio: playback::Controls,
    camera: video_display::Controls,
    samples: Arc<AtomicUsize>,
}
impl Pair {
    fn spawn(root: &Path) -> Self {
        fs::create_dir(root.join("original")).unwrap();
        let store = Arc::new(Store::open(root.join("profile"), root.join("locks")).unwrap());
        let audio = playback::Controls::default();
        let camera = video_display::Controls::default();
        let screen = video_display::ScreenControls::default();
        let samples = Arc::new(AtomicUsize::new(0));
        let count = samples.clone();
        let real = video_display::backend();
        let factory = video_display::attach_screen(
            video_display::attach_with(
                playback::factory_with(
                    audio.clone(),
                    Arc::new(move |signal| {
                        Ok(Box::new(SilentOutput {
                            signal,
                            samples: count.clone(),
                            next: None,
                        }))
                    }),
                ),
                camera.clone(),
                Arc::new(move || Ok(Box::new(Recording(real()?)) as Box<dyn video_display::Decoder>)),
            ),
            screen,
        );
        let (commands, inputs) = mpsc::channel(8);
        let (updates, state) = watch::channel(Snapshot::default());
        let task = tokio::spawn(run_with_media(
            store,
            inputs,
            updates,
            crate::media_recorder::factory(synthetic_choices(), None),
            factory,
        ));
        commands
            .try_send(Command::Archive {
                directory: Some(root.join("original")),
            })
            .unwrap();
        Self {
            commands,
            state,
            task,
            audio,
            camera,
            samples,
        }
    }
    async fn wait(
        &mut self,
        label: &str,
        seconds: u64,
        p: impl Fn(&Snapshot) -> bool,
    ) -> Result<Snapshot, String> {
        tokio::time::timeout(Duration::from_secs(seconds), async {
            loop {
                let s = self.state.borrow_and_update().clone();
                if p(&s) {
                    return Ok(s);
                }
                if self.state.changed().await.is_err() {
                    return Err(format!("{label}: actor ended"));
                }
            }
        })
        .await
        .unwrap_or_else(|_| {
            Err(format!(
                "{label}: {}",
                serde_json::to_string(&*self.state.borrow()).unwrap()
            ))
        })
    }
    fn enable_receive(&self) {
        if self.audio.state().is_some_and(|s| !s.enabled) {
            self.audio.toggle();
        }
        if self.camera.state().is_some_and(|s| !s.enabled) {
            self.camera.toggle();
        }
    }
    /// Watch what actually arrives from the other host for `seconds`.
    async fn measure(&self, peer: uuid::Uuid, seconds: u64) -> Value {
        let start_samples = self.samples.load(Ordering::Acquire);
        let start_frames = CAMERA_FRAMES.load(Ordering::Acquire);
        let start_quanta = OUTPUT_QUANTA.load(Ordering::Acquire);
        let mut stamps = std::collections::BTreeSet::new();
        let (mut size, mut mean, mut errors) = (None, None, Vec::new());
        let (mut rgb, mut mono) = (None, false);
        let begin = Instant::now();
        let end = begin + Duration::from_secs(seconds);
        // Per second: new pictures and audible samples, to locate any gap.
        let mut series = vec![[0usize; 2]; seconds as usize + 1];
        let mut heard = start_samples;
        let (mut first_picture, mut first_audio) = (None, None);
        // Polled densely and summed only for new pictures (strided), so the
        // count is the display's own picture rate, not the polling rate.
        while Instant::now() < end {
            if let Some(state) = self.camera.state() {
                for row in state.rows.iter().filter(|r| r.peer == peer) {
                    if !row.error.is_empty() && !errors.contains(&row.error) {
                        errors.push(row.error.clone());
                    }
                    if let Some(f) = &row.frame {
                        let new = f.timing.is_none_or(|t| stamps.insert(t.timestamp));
                        let second = (begin.elapsed().as_secs() as usize).min(seconds as usize);
                        if new {
                            series[second][0] += 1;
                            first_picture.get_or_insert(begin.elapsed().as_millis());
                        }
                        size = Some((f.width, f.height));
                        if new || mean.is_none() {
                            let (mut sum, mut n) = ([0u64; 3], 0u64);
                            for px in f.rgb.chunks_exact(3).step_by(7) {
                                for c in 0..3 {
                                    sum[c] += u64::from(px[c]);
                                }
                                n += 1;
                            }
                            let n = n.max(1) as f64;
                            mean = Some((sum.iter().sum::<u64>() as f64 / n / 3.).round());
                            rgb = Some(sum.map(|s| (s as f64 / n).round()));
                            mono = f.monochrome;
                        }
                    }
                }
            }
            let now = self.samples.load(Ordering::Acquire);
            if now > heard {
                let second = (begin.elapsed().as_secs() as usize).min(seconds as usize);
                series[second][1] += now - heard;
                first_audio.get_or_insert(begin.elapsed().as_millis());
                heard = now;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let audible = self.samples.load(Ordering::Acquire) - start_samples;
        json!({"seconds":seconds,"distinctPictures":stamps.len(),"displaySize":size,
            "meanRgb":mean,"meanChannels":rgb,"monochrome":mono,"decoderErrors":errors,"audibleSamples":audible,
            "ownCameraFrames":CAMERA_FRAMES.load(Ordering::Acquire) - start_frames,
            "outputQuanta":OUTPUT_QUANTA.load(Ordering::Acquire) - start_quanta,
            "firstPictureMs":first_picture,"firstAudibleMs":first_audio,
            "perSecondPicturesAudible":series})
    }
}

/// One shared take led by this host, like the studio's record button: prepare,
/// record `seconds`, stop, wait for the recorder, then list the written files
/// (relative paths and sizes) and the track metadata of this side.
async fn record(pair: &mut Pair, root: &Path, seconds: u64) -> Value {
    use localtake_native_core::recording::Phase;
    let asked = Instant::now();
    let _ = pair
        .commands
        .send(Command::RecordPrepare {
            command_id: uuid::Uuid::new_v4(),
        })
        .await;
    let recording_id = match pair
        .wait("take recording", 90, |s| {
            s.recorder.phase == Phase::Recording && s.recorder.recording_id.is_some()
        })
        .await
    {
        Ok(s) => s.recorder.recording_id.unwrap(),
        Err(e) => return json!({"error":e}),
    };
    let started_ms = asked.elapsed().as_millis();
    tokio::time::sleep(Duration::from_secs(seconds)).await;
    let _ = pair
        .commands
        .send(Command::RecordStop {
            command_id: uuid::Uuid::new_v4(),
            recording_id,
        })
        .await;
    let stopped = Instant::now();
    let finished = pair
        .wait("take finished", 120, |s| {
            matches!(s.recorder.phase, Phase::Finished | Phase::Idle) && !s.busy
        })
        .await;
    let s = pair.state.borrow().clone();
    let mut files = Vec::new();
    let mut metadata = Vec::new();
    let mut stack = vec![root.join("original")];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if rel.ends_with(".json") && bytes < 65_536 && rel.contains("track") {
                if let Ok(v) = serde_json::from_slice::<Value>(&fs::read(&path).unwrap_or_default()) {
                    metadata.push(json!({"path":rel,"value":v}));
                }
            }
            files.push(json!([rel, bytes]));
        }
    }
    json!({"recordingId":recording_id,"startedAfterMs":started_ms,"seconds":seconds,
        "finishedAfterStopMs":finished.as_ref().ok().map(|_| stopped.elapsed().as_millis()),
        "finishError":finished.err(),"phase":format!("{:?}",s.recorder.phase),
        "status":serde_json::to_value(&s.recorder.status).unwrap(),"reason":s.recorder.reason,
        "files":files,"trackMetadata":metadata})
}

#[test]
#[ignore = "Explicit two-host LAN room pair; synthetic camera/microphone and silent output only."]
fn two_host_room_pair() {
    // The original archive requires an absolute directory.
    let root = std::path::absolute(PathBuf::from(
        std::env::var_os("LOCALTAKE_PAIR_ROOT").expect("fresh root"),
    ))
    .unwrap();
    let host = match std::env::var("LOCALTAKE_PAIR_ROLE").as_deref() {
        Ok("host") => true,
        Ok("guest") => false,
        _ => panic!("LOCALTAKE_PAIR_ROLE host|guest"),
    };
    LUMA.store(if host { 60 } else { 190 }, Ordering::Release);
    TONE.store(if host { 440 } else { 660 }, Ordering::Release);
    fs::create_dir(&root).unwrap();
    let write = |name: &str, v: &Value| {
        fs::write(root.join(name), serde_json::to_vec_pretty(v).unwrap()).unwrap()
    };
    let started = Instant::now();
    let result =
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let mut pair = Pair::spawn(&root);
                let outcome: Result<Value, String> = async {
                pair.wait("archive", 30, |s| s.archive.available && !s.busy)
                    .await?;
                let name = if host { "AMBOSS-Paartest" } else { "PRIDE-Paartest" };
                if host {
                    let server = std::env::var("LOCALTAKE_PAIR_SERVER").expect("server");
                    pair.commands
                        .send(Command::Create {
                            server,
                            name: name.into(),
                            room_name: "Automatischer Paartest".into(),
                        })
                        .await
                        .unwrap();
                    let s = pair
                        .wait("room created", 60, |s| {
                            s.connected && s.clock.synchronized && !s.invite_link.is_empty()
                        })
                        .await?;
                    write("invite.json", &json!({"inviteLink":s.invite_link}));
                } else {
                    let link = std::env::var("LOCALTAKE_PAIR_INVITE").expect("invite");
                    pair.commands
                        .send(Command::Join {
                            link,
                            name: name.into(),
                        })
                        .await
                        .unwrap();
                    pair.wait("room joined", 60, |s| s.connected && s.clock.synchronized)
                        .await?;
                }
                pair.enable_receive();
                let link_seconds = std::env::var("LOCALTAKE_PAIR_LINK_SECONDS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(300);
                // Every change of the link list until linked, with its time.
                let watch_from = Instant::now();
                let mut transitions = Vec::<Value>::new();
                let linked = loop {
                    let s = pair.state.borrow_and_update().clone();
                    let now = serde_json::to_value(&s.links).unwrap();
                    if transitions.last().is_none_or(|t| t["links"] != now) {
                        transitions.push(json!({"ms":watch_from.elapsed().as_millis(),
                            "participants":s.participants.iter().map(|p| json!([p.name,p.connected])).collect::<Vec<_>>(),"links":now}));
                    }
                    if s.links.len() == 1 && s.links[0].control_open {
                        break s;
                    }
                    if watch_from.elapsed() > Duration::from_secs(link_seconds) {
                        write("link-transitions.json", &json!(transitions));
                        return Err("other host linked: timeout".to_string());
                    }
                    let _ = tokio::time::timeout(Duration::from_millis(100), pair.state.changed()).await;
                };
                write("link-transitions.json", &json!(transitions));
                let peer = linked.links[0].peer_id;
                let joined_at = started.elapsed().as_secs_f64();
                // Own live media is reported, not awaited: a side that never
                // starts sending must still say why (and still measure).
                let own = pair
                    .wait("own live media", 15, |s| {
                        s.live_camera.active && s.live_audio.active
                    })
                    .await
                    .is_ok();
                let received = pair.measure(peer, 20).await;
                // Length-prefixed units (u8 key flag, u32 LE length) for offline replay.
                let mut dump = Vec::new();
                for (key, bytes) in RECEIVED.lock().unwrap().iter() {
                    dump.push(u8::from(*key));
                    dump.extend((bytes.len() as u32).to_le_bytes());
                    dump.extend(bytes);
                }
                fs::write(root.join("received-units.bin"), dump).unwrap();
                let take = match std::env::var("LOCALTAKE_PAIR_RECORD_SECONDS")
                    .ok()
                    .and_then(|v| v.parse::<u64>().ok())
                {
                    Some(seconds) if host => Some(record(&mut pair, &root, seconds).await),
                    _ => None,
                };
                let s = pair.state.borrow().clone();
                Ok(json!({"role":if host {"host"} else {"guest"},"linkedAfterSeconds":joined_at,
                    "ownLiveWithin15s":own,
                    "ownLive":{"camera":serde_json::to_value(&s.live_camera).unwrap(),
                        "audio":serde_json::to_value(&s.live_audio).unwrap()},
                    "link":serde_json::to_value(&s.links).unwrap(),
                    "received":received,"parameterSets":parameter_sets(),"take":take}))
            }
            .await;
                // Written before leaving, so a slow shutdown cannot hide it.
                match &outcome {
                    Ok(v) => write("result.json", &json!({"ok":true,"result":v})),
                    Err(e) => write("result.json", &json!({"ok":false,"error":e})),
                }
                // Linger so the other side finishes its own measurement.
                tokio::time::sleep(Duration::from_secs(8)).await;
                let leaving = Instant::now();
                let _ = pair.commands.send(Command::Disconnect).await;
                let closed = pair
                    .wait("room closed", 30, |s| !s.session_open && !s.busy)
                    .await
                    .map(|_| leaving.elapsed().as_millis());
                let stopping = Instant::now();
                let _ = pair.commands.send(Command::Shutdown).await;
                let ended = tokio::time::timeout(Duration::from_secs(15), pair.task)
                    .await
                    .is_ok();
                write("shutdown.json", &json!({"roomClosedMs":closed.as_ref().ok(),
                    "roomCloseError":closed.as_ref().err(),"actorEnded":ended,
                    "shutdownMs":stopping.elapsed().as_millis()}));
                outcome
            });
    if let Err(e) = result {
        panic!("{e}");
    }
}

/// Mac live-encoder trace (26.11.: the Mac's own live camera failed in the pair
/// test). The real VideoToolbox live encoder at the base camera step, fed like
/// the live path (room-clock timestamps, measured spacing), once with and once
/// without live bitrate changes. Records the exact result of every step.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "Explicit macOS VideoToolbox live-encoder trace; synthetic pixels only."]
fn mac_live_encoder_trace() {
    use crate::video_encoder::{Factory, Time};
    let out = PathBuf::from(std::env::var_os("LOCALTAKE_PAIR_TRACE").expect("trace file"));
    let settings = Settings {
        width: 640,
        height: 360,
        rate_num: 15,
        rate_den: 1,
        bitrate: 750_000,
    };
    let run = |changes: bool| -> Value {
        let mut steps = Vec::new();
        let factory = match Factory::current() {
            Ok(f) => f,
            Err(e) => return json!([{"step":"factory","error":e.to_string()}]),
        };
        let mut encoder = match factory.create_live(settings) {
            Ok(e) => e,
            Err(e) => return json!([{"step":"create","error":e.to_string()}]),
        };
        steps.push(json!({"step":"prime","result":encoder.prime().map_err(|e| e.to_string())}));
        steps.push(json!({"step":"description","result":encoder.description().map(|d| d.iter().map(|b| format!("{b:02x}")).collect::<String>()).map_err(|e| e.to_string())}));
        // The same core gate the live path uses before anything is sent.
        let camera = localtake_native_core::live::Camera::default();
        camera.set_enabled(true);
        let revision = camera.capture_revision().unwrap();
        let mut source = encoder
            .description()
            .ok()
            .and_then(|d| camera.source_at_revision(revision, d));
        steps.push(
            json!({"step":"core source","accepted":source.is_some(),"error":camera.state().error}),
        );
        let mut core_error = String::new();
        let mut nal_types = std::collections::BTreeSet::new();
        let bytes = vec![128; settings.frame_bytes().unwrap()];
        let (mut packets, mut keys) = (0u32, 0u32);
        let mut at = 2_000_000u64;
        for i in 0..60u64 {
            let next = at + 66_667 + (i % 3) * 137;
            if changes && (i == 15 || i == 30) {
                let rate = if i == 15 { 1_500_000 } else { 600_000 };
                steps.push(json!({"step":format!("set_bitrate {rate} at {i}"),
                    "result":encoder.set_bitrate(rate).map_err(|e| e.to_string())}));
            }
            let r = encoder.push(
                &bytes,
                Time {
                    timestamp_us: at,
                    duration_us: (next - at) as u32,
                },
                &mut |p| {
                    packets += 1;
                    keys += u32::from(p.key);
                    let mut rest = &p.bytes[..];
                    while rest.len() >= 5 {
                        let n = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
                        nal_types.insert(rest[4] & 31);
                        rest = rest.get(4 + n..).unwrap_or(&[]);
                    }
                    if let Some(s) = source.as_mut() {
                        s.frame_at_revision(revision, p.timestamp_us, p.key, &p.bytes);
                        let e = camera.state().error;
                        if core_error.is_empty() && !e.is_empty() {
                            core_error = format!("packet {packets} key={}: {e}", p.key);
                        }
                    }
                    Ok(())
                },
            );
            if let Err(e) = r {
                steps.push(json!({"step":format!("push {i}"),"error":e.to_string()}));
                break;
            }
            at = next;
        }
        steps.push(json!({"step":"summary","packets":packets,"keys":keys,"nalTypes":nal_types,"coreError":core_error,"coreActive":camera.state().active}));
        Value::Array(steps)
    };
    let trace = json!({"withoutRateChanges":run(false),"withRateChanges":run(true)});
    fs::write(&out, serde_json::to_vec_pretty(&trace).unwrap()).unwrap();
}
