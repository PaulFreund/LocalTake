//! Actual native room actor + Windows worker. Only this test executable injects
//! a synthetic source. Fresh root and literal loopback coordinator are required.
#[cfg(test)]
#[path = "../src/android_audio_contract.rs"]
#[allow(dead_code)]
mod android_audio_contract;
#[cfg(test)]
#[path = "../src/android_inputs.rs"]
#[allow(dead_code)]
mod android_inputs;
#[path = "../src/audio_filter.rs"]
mod audio_filter;
#[path = "../src/audio_source.rs"]
#[allow(dead_code)]
mod audio_source;
#[path = "../src/audio_worker.rs"]
#[allow(dead_code)]
mod audio_worker;
#[path = "../src/devices.rs"]
#[allow(dead_code)]
mod devices;
#[path = "../src/idle_audio.rs"]
#[allow(dead_code)]
mod idle_audio;
#[path = "../src/idle_screen.rs"]
#[allow(dead_code)]
mod idle_screen;
#[path = "../src/idle_video.rs"]
#[allow(dead_code)]
mod idle_video;
#[path = "../src/live_audio.rs"]
#[allow(dead_code)]
mod live_audio;
#[path = "../src/live_camera.rs"]
#[allow(dead_code)]
mod live_camera;
#[path = "../src/media_recorder.rs"]
#[allow(dead_code)]
mod media_recorder;
#[path = "../src/media_take.rs"]
#[allow(dead_code)]
mod media_take;
#[cfg(windows)]
#[path = "../src/mmcss.rs"]
mod mmcss;
#[path = "../src/opus_encoder.rs"]
#[allow(dead_code)]
mod opus_encoder;
#[path = "../src/preview.rs"]
#[allow(dead_code)]
mod preview;
#[cfg(windows)]
#[path = "../src/screen_cadence.rs"]
#[allow(dead_code)]
mod screen_cadence;
#[cfg(windows)]
#[path = "../src/screen_capture.rs"]
#[allow(dead_code)]
mod screen_capture;
#[cfg(windows)]
#[path = "../src/screen_frame.rs"]
#[allow(dead_code)]
mod screen_frame;
#[cfg(windows)]
#[path = "../src/screen_source.rs"]
#[allow(dead_code)]
mod screen_source;
#[path = "../src/source_choices.rs"]
#[allow(dead_code)]
mod source_choices;
#[path = "../src/video_encoder.rs"]
#[allow(dead_code)]
mod video_encoder;
#[path = "../src/video_source.rs"]
#[allow(dead_code)]
mod video_source;
#[path = "../src/video_worker.rs"]
#[allow(dead_code)]
mod video_worker;
use localtake_native_core::{
    Command, Quality, Snapshot, Store,
    recording::{self, Recorder},
};
use serde_json::Value;
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::{mpsc, watch},
};
use uuid::Uuid;

// Separate test-driver evidence for the first microphone and camera. Counters bracket
// actual provider return, not merely a requested stop or published status.
#[derive(Default)]
struct CaptureOwners {
    active: std::sync::atomic::AtomicUsize,
    maximum: std::sync::atomic::AtomicUsize,
    live_opens: std::sync::atomic::AtomicUsize,
    live_ends: std::sync::atomic::AtomicUsize,
    original_opens: std::sync::atomic::AtomicUsize,
    original_ends: std::sync::atomic::AtomicUsize,
    variant: std::sync::atomic::AtomicBool,
}
struct CaptureOwner(Arc<CaptureOwners>, bool);
impl CaptureOwners {
    fn enter(self: &Arc<Self>, live: bool, variant: bool) -> CaptureOwner {
        use std::sync::atomic::Ordering::SeqCst;
        let n = self.active.fetch_add(1, SeqCst) + 1;
        self.variant.store(variant, SeqCst);
        self.maximum.fetch_max(n, SeqCst);
        (if live {
            &self.live_opens
        } else {
            &self.original_opens
        })
        .fetch_add(1, SeqCst);
        CaptureOwner(self.clone(), live)
    }
    fn snapshot(&self) -> Value {
        use std::sync::atomic::Ordering::SeqCst;
        serde_json::json!({"active":self.active.load(SeqCst),"maximum":self.maximum.load(SeqCst),
            "liveOpens":self.live_opens.load(SeqCst),"liveEnds":self.live_ends.load(SeqCst),
            "originalOpens":self.original_opens.load(SeqCst),"originalEnds":self.original_ends.load(SeqCst),"variant":self.variant.load(SeqCst)})
    }
}
impl Drop for CaptureOwner {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering::SeqCst;
        (if self.1 {
            &self.0.live_ends
        } else {
            &self.0.original_ends
        })
        .fetch_add(1, SeqCst);
        self.0.active.fetch_sub(1, SeqCst);
    }
}

fn synthetic_idle_audio(control: audio_source::Control, tone_hz: u32) -> audio_source::Result<()> {
    let format = audio_format(0);
    if !control.prepared(format)? {
        return Ok(());
    }
    let Some(audio_source::CaptureStart::Live(observer)) = control.wait_capture() else {
        return Ok(());
    };
    let at = std::time::Instant::now();
    let origin = control.plan.origin();
    let room_first = (at.duration_since(origin).as_nanos() * 44100 + 500_000_000) / 1_000_000_000;
    let room_first = u64::try_from(room_first).map_err(|_| audio_source::Error::Timestamp)?;
    let qpc = 12_000_000_000;
    let mut timeline = audio_source::LiveTimeline::new(
        origin,
        format,
        audio_source::Correlation::new(origin, at, qpc, at)?,
        observer,
    )?;
    if !control.running()? {
        return Ok(());
    }
    for index in 0..6000u64 {
        let position = index * 441;
        if !control.wait_until(at + Duration::from_millis((index + 1) * 10)) {
            return Ok(());
        }
        let bytes = (position..position + 441)
            .flat_map(|n| {
                let phase = 2. * std::f64::consts::PI * f64::from(tone_hz) * (room_first + n) as f64
                    / 44100.;
                let v = phase.sin() as f32 * 0.3;
                [v, -v * 0.5].into_iter().flat_map(f32::to_le_bytes)
            })
            .collect::<Vec<_>>();
        timeline.push(
            audio_source::Packet {
                position: 7_000_000 + position,
                qpc_hns: qpc + index * 100_000,
                frames: 441,
                flags: if index == 0 { 1 } else { 0 },
                bytes: Some(&bytes),
            },
            std::time::Instant::now(),
        )?;
    }
    Err(audio_source::Error::Timeout)
}
fn settings(_: Quality) -> video_encoder::Settings {
    video_encoder::Settings {
        width: 320,
        height: 180,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
fn hd_settings(_: Quality) -> video_encoder::Settings {
    media_recorder::quality_settings(Quality::P720)
}
fn synthetic(
    control: video_source::Control,
    watermark: bool,
    variant: bool,
) -> video_source::Result<()> {
    control.prepared();
    let Some(start) = control.wait_start() else {
        return Ok(());
    };
    let mut timeline = video_source::Timeline::new(&start, control.settings)?;
    timeline.set_color(video_source::Color::Bt709Limited(
        video_source::Transfer::Bt709,
    ));
    let mut at_us = (start.local_start_ms() * 1000.).round() as u64;
    for index in 0..600 {
        if !control.wait_until(control.plan.origin() + Duration::from_micros(at_us)) {
            return timeline.finish(&control);
        }
        let mut bytes = vec![
            128;
            control
                .settings
                .frame_bytes()
                .map_err(|_| video_source::Error::Input)?
        ];
        bytes[..control.settings.width as usize * control.settings.height as usize].fill(
            if variant {
                235
            } else {
                32 + (index % 60) as u8 * 3
            },
        );
        if watermark {
            let (w, h) = (
                control.settings.width as usize,
                control.settings.height as usize,
            );
            for y in h * 3 / 4..h {
                for bit in 0..16 {
                    bytes[y * w + bit * w / 16..y * w + (bit + 1) * w / 16]
                        .fill(if index & (1 << bit) != 0 { 208 } else { 32 });
                }
            }
        }
        timeline.push(&control, at_us, bytes)?;
        at_us += [33333, 33333, 33334][index % 3];
    }
    Err(video_source::Error::Timeout)
}
fn synthetic_idle_video(control: video_source::Control, variant: bool) -> video_source::Result<()> {
    if !control.prepared() {
        return Ok(());
    }
    let Some(video_source::CaptureStart::Live(start_us)) = control.wait_capture() else {
        return Ok(());
    };
    let mut timeline = video_source::Timeline::live(start_us, control.settings)?;
    timeline.set_color(video_source::Color::Bt709Limited(
        video_source::Transfer::Bt709,
    ));
    let mut at_us = start_us;
    for index in 0..1800 {
        if !control.wait_until(control.plan.origin() + Duration::from_micros(at_us)) {
            return timeline.finish(&control);
        }
        let mut bytes = vec![
            128;
            control
                .settings
                .frame_bytes()
                .map_err(|_| video_source::Error::Input)?
        ];
        bytes[..control.settings.width as usize * control.settings.height as usize].fill(
            if variant {
                235
            } else {
                32 + (index % 60) as u8 * 3
            },
        );
        let (w, h) = (
            control.settings.width as usize,
            control.settings.height as usize,
        );
        for y in h * 3 / 4..h {
            for bit in 0..16 {
                bytes[y * w + bit * w / 16..y * w + (bit + 1) * w / 16]
                    .fill(if index & (1 << bit) != 0 { 208 } else { 32 });
            }
        }
        timeline.push(&control, at_us, bytes)?;
        at_us += [33333, 33333, 33334][index % 3];
    }
    Err(video_source::Error::Timeout)
}
fn audio_format(index: usize) -> audio_source::Format {
    let (rate, channels, bits, tag) = if index == 0 {
        (44100u32, 2u16, 32u16, 3u16)
    } else {
        (48000, 1, 24, 1)
    };
    let extended = index != 0;
    let mut bytes = vec![0; if extended { 40 } else { 18 }];
    bytes[0..2].copy_from_slice(&(if extended { 0xfffeu16 } else { tag }).to_le_bytes());
    bytes[2..4].copy_from_slice(&channels.to_le_bytes());
    bytes[4..8].copy_from_slice(&rate.to_le_bytes());
    bytes[8..12].copy_from_slice(&(rate * u32::from(channels) * u32::from(bits / 8)).to_le_bytes());
    bytes[12..14].copy_from_slice(&(channels * bits / 8).to_le_bytes());
    bytes[14..16].copy_from_slice(&bits.to_le_bytes());
    if extended {
        bytes[16..18].copy_from_slice(&22u16.to_le_bytes());
        bytes[18..20].copy_from_slice(&bits.to_le_bytes());
        bytes[24..28].copy_from_slice(&1u32.to_le_bytes());
        bytes[28..40].copy_from_slice(&[0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
    }
    audio_source::Format::parse(&bytes).unwrap()
}
fn synthetic_audio(
    control: audio_source::Control,
    index: usize,
    fault: bool,
    held: bool,
    live_tone: bool,
    tone_hz: u32,
) -> audio_source::Result<()> {
    if held {
        control.wait_until(std::time::Instant::now() + Duration::from_secs(3600));
        return Ok(());
    }
    let format = audio_format(index);
    if !control.prepared(format)? {
        return Ok(());
    }
    let Some(start) = control.wait_start() else {
        return Ok(());
    };
    let settings = format.settings();
    let first =
        (start.take.local_start_ms() * f64::from(settings.sample_rate) / 1000.).ceil() as u64;
    let ns = (u128::from(first) * 1_000_000_000).div_ceil(u128::from(settings.sample_rate));
    let at = control.plan.origin() + Duration::from_nanos(ns as u64);
    let qpc = 10_000_000_000 + index as u64 * 3_000_000;
    let device = if index == 0 { 7_000_000 } else { 99_000_000 };
    let mut timeline = audio_source::Timeline::new(
        start.take,
        format,
        audio_source::Correlation::new(control.plan.origin(), at, qpc, at)?,
    )?;
    timeline.observe(start.observer.clone());
    let count = settings.sample_rate / 100;
    if !control.wait_until(at) || !control.running()? {
        return Ok(());
    }
    for packet in 0..6000u64 {
        let position = packet * u64::from(count);
        let hns = (u128::from(position) * 10_000_000 / u128::from(settings.sample_rate)) as u64;
        // A buffer is available only after its whole 10 ms was captured.
        if !control.wait_until(at + Duration::from_nanos(hns * 100) + Duration::from_millis(10)) {
            return Ok(());
        }
        let bytes = (position..position + u64::from(count))
            .flat_map(|n| {
                if index == 0 {
                    let value = if live_tone {
                        (2. * std::f64::consts::PI * f64::from(tone_hz) * n as f64 / 44100.).sin()
                            as f32
                            * 0.3
                    } else {
                        (n % 257) as f32 / 256. - 0.5
                    };
                    [value, -value * 0.5]
                        .into_iter()
                        .flat_map(f32::to_le_bytes)
                        .collect::<Vec<_>>()
                } else {
                    (((n % 257) as i32 - 128) * 32768).to_le_bytes()[..3].to_vec()
                }
            })
            .collect::<Vec<_>>();
        timeline.push(
            &start.samples,
            audio_source::Packet {
                position: device
                    + position
                    + u64::from(fault && position >= u64::from(settings.sample_rate)),
                qpc_hns: qpc + hns,
                frames: count,
                flags: if packet == 0 { 1 } else { 0 },
                bytes: Some(&bytes),
            },
            std::time::Instant::now(),
        )?;
    }
    Err(audio_source::Error::Timeout)
}
async fn probe(
    root: PathBuf,
    server: String,
    layout: String,
    startup: String,
    live: bool,
    live_audio: bool,
    tone_hz: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    if startup == "reopen" {
        if !root.join("profile").is_dir() || !root.join("archive").is_dir() {
            return Err("existing disposable profile and archive required".into());
        }
    } else {
        std::fs::create_dir(&root)?;
        std::fs::create_dir(root.join("archive"))?;
    }
    let store = Arc::new(Store::open(root.join("profile"), root.join("locks"))?);
    let (sender, commands) = mpsc::channel(16);
    let (updates, mut snapshots) = watch::channel(Snapshot::default());
    let preview = preview::Hub::new();
    // The headless probe supplies a preview box in place of the desktop UI.
    let preview_size = settings(Quality::P720);
    preview.set_target(preview_size.width, preview_size.height);
    let recorder_preview = preview.clone();
    let camera = Arc::new(std::sync::Mutex::new(
        None::<localtake_native_core::live::Camera>,
    ));
    let recording_camera = camera.clone();
    let audio = Arc::new(std::sync::Mutex::new(
        None::<localtake_native_core::live_audio::Audio>,
    ));
    let recording_audio = audio.clone();
    let capture_owners = Arc::new(CaptureOwners::default());
    let recording_owners = capture_owners.clone();
    let camera_owners = Arc::new(CaptureOwners::default());
    let recording_camera_owners = camera_owners.clone();
    let prepared_camera = Arc::new(std::sync::Mutex::new(None::<video_source::Control>));
    let recording_prepared_camera = prepared_camera.clone();
    let original_audio_mute = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let original_video_mute = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let recording_audio_mute = original_audio_mute.clone();
    let recording_video_mute = original_video_mute.clone();
    let selected_variant = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let recording_variant = selected_variant.clone();
    type SourceSwitch = Arc<
        std::sync::Mutex<
            Option<(
                watch::Sender<Arc<Vec<media_recorder::Spec>>>,
                Vec<Arc<Vec<media_recorder::Spec>>>,
            )>,
        >,
    >;
    let source_switch: SourceSwitch = Default::default();
    let recording_switch = source_switch.clone();
    let source_readiness = Arc::new(std::sync::Mutex::new(
        None::<watch::Sender<recording::RecorderSnapshot>>,
    ));
    let recording_readiness = source_readiness.clone();
    let resume_capture = std::env::var("LOCALTAKE_PROBE_RESUME_ACTIVE").as_deref() == Ok("1");
    let factory: recording::Factory = Arc::new(move |scope| {
        scope.camera.set_enabled(live);
        scope.audio.set_enabled(live_audio);
        *recording_audio.lock().unwrap() = Some(scope.audio.clone());
        *recording_camera.lock().unwrap() = Some(scope.camera.clone());
        let layout = layout.clone();
        let preview = recorder_preview.clone();
        let capture_owners = recording_owners.clone();
        let camera_owners = recording_camera_owners.clone();
        let prepared_camera = recording_prepared_camera.clone();
        let original_audio_mute = recording_audio_mute.clone();
        let original_video_mute = recording_video_mute.clone();
        let source_switch = recording_switch.clone();
        let selected_variant = recording_variant.clone();
        let source_readiness = recording_readiness.clone();
        let recorder = Recorder::spawn(scope, move |scope, io| {
            *source_readiness.lock().unwrap() = Some(io.updates.clone());
            let mut variants = Vec::new();
            for variant in [false, true] {
                let tone_hz = if variant { tone_hz + 330 } else { tone_hz };
                let mut specs = vec![];
                if !["audio-only", "all-fault", "mic-only-early-fault"].contains(&layout.as_str())
                {
                    let live_owners = camera_owners.clone();
                    let original_owners = camera_owners.clone();
                    let fail_open = layout == "camera-open-fault";
                    let prepared_camera = (layout == "prestart-camera-fault")
                        .then(|| prepared_camera.clone());
                    specs.push(media_recorder::Spec::Video {
                        #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                        device_id: Some("fixture-camera-a".into()),
                        live_source: Some({
                            Arc::new(move |origin| {
                                let owners = live_owners.clone();
                                video_source::Source::spawn_live(
                                    origin,
                                    video_source::live_settings(),
                                    move |control| {
                                        let _owner = owners.enter(true, variant);
                                        synthetic_idle_video(control, variant)
                                    },
                                )
                            }) as video_source::LiveFactory
                        }),
                        source: Arc::new(move |plan, settings, frames| {
                            if fail_open {
                                return Err(video_source::Error::Unavailable);
                            }
                            let owners = original_owners.clone();
                            let prepared_camera = prepared_camera.clone();
                            video_source::Source::spawn(plan, settings, frames, move |control| {
                                let _owner = owners.enter(false, variant);
                                if let Some(prepared_camera) = prepared_camera {
                                    *prepared_camera.lock().unwrap() = Some(control.clone());
                                }
                                synthetic(control, live, variant)
                            })
                        }),
                        settings: if layout == "video-hd" {
                            hd_settings
                        } else {
                            settings
                        },
                        label: "Synthetic room gray NV12".into(),
                    });
                }
                if !matches!(layout.as_str(), "video" | "video-hd") {
                    for index in 0..2 {
                        let fault = layout == "all-fault" || layout == "audio-fault" && index == 0;
                        let held = layout == "prepare-held" && index == 0;
                        let open_error = match (layout.as_str(), index) {
                            ("mic-open-fault" | "mic-only-early-fault", 0) => {
                                Some(audio_source::Error::Unavailable)
                            }
                            ("mic-release-fault", 0) => Some(audio_source::Error::Release(
                                "fixture microphone disposal", -95,
                            )),
                            _ => None,
                        };
                        let format_fault = matches!(
                            (layout.as_str(), index),
                            ("mic-format-fault", 0) | ("mic-only-early-fault", 1)
                        );
                        let original_owners = capture_owners.clone();
                        let live_owners = capture_owners.clone();
                        specs.push(media_recorder::Spec::Audio {
                            #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
                            device_id: Some(format!("fixture-microphone-{index}").into()),
                            live_source: (index == 0 && live_audio).then(|| {
                                Arc::new(move |origin| {
                                    let owners = live_owners.clone();
                                    audio_source::Source::spawn_live(origin, move |control| {
                                        let _owner = owners.enter(true, variant);
                                        synthetic_idle_audio(control, tone_hz)
                                    })
                                }) as audio_source::LiveFactory
                            }),
                            source: Arc::new(move |plan| {
                                if let Some(error) = open_error {
                                    return Err(error);
                                }
                                let owners = original_owners.clone();
                                audio_source::Source::spawn(plan, move |control| {
                                    let _owner = (index == 0).then(|| owners.enter(false, variant));
                                    if format_fault {
                                        return Err(audio_source::Error::Input);
                                    }
                                    synthetic_audio(
                                        control, index, fault, held, live_audio, tone_hz,
                                    )
                                })
                            }),
                            label: format!("Synthetic microphone {}", index + 1),
                        });
                    }
                }
                let specs = specs
                    .into_iter()
                    .map(|spec| {
                        let mute = if matches!(&spec, media_recorder::Spec::Audio { .. }) {
                            original_audio_mute.clone()
                        } else {
                            original_video_mute.clone()
                        };
                        spec.with_original_mute(mute)
                    })
                    .collect::<Vec<_>>();
                variants.push(Arc::new(specs));
            }
            let initial = variants
                [usize::from(selected_variant.load(std::sync::atomic::Ordering::Acquire))]
            .clone();
            let (source_updates, receiver) = watch::channel(initial.clone());
            *source_switch.lock().unwrap() = Some((source_updates, variants));
            media_recorder::run_with_sources(
                scope,
                io,
                (*initial).clone(),
                Some(preview),
                Some(receiver),
            )
        });
        if resume_capture {
            recorder.with_take_resume()
        } else {
            recorder
        }
    });
    let lifecycle = localtake_native_core::Lifecycle::default();
    let actor = tokio::spawn(localtake_native_core::run_with_lifecycle(
        store,
        commands,
        updates,
        factory,
        None,
        lifecycle.clone(),
    ));
    if startup != "reopen" {
        sender
            .send(Command::Archive {
                directory: Some(root.join("archive")),
            })
            .await?;
    }
    if startup == "create" {
        sender
            .send(Command::Create {
                server: server.clone(),
                name: "Synthetic native recorder".into(),
                room_name: "Synthetic recorder room".into(),
            })
            .await?;
    }
    let output_preview = preview.clone();
    let output_audio = audio.clone();
    let output_audio_mute = original_audio_mute.clone();
    let output_video_mute = original_video_mute.clone();
    let output_variant = selected_variant.clone();
    let output_audio_owners = capture_owners.clone();
    let output_camera_owners = camera_owners.clone();
    let (diagnostic_requests, mut diagnostic_events) = mpsc::channel::<()>(4);
    let output = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        let preview_value = |state: preview::State| {
            let frame = state.frame.as_ref();
            serde_json::json!({"event":"preview","enabled":state.enabled,"idleAllowed":state.idle_allowed,"error":state.error,"label":state.label,"active":frame.is_some(),"width":frame.map(|f|f.width),"height":frame.map(|f|f.height),"atUs":frame.map(|f|f.at_us),"payloadBytes":frame.map(|f|f.rgb.len()),"monochrome":frame.map(|f|f.monochrome),"pixel":frame.map(|f|&f.rgb[..3])})
        };
        loop {
            let (value, done) = tokio::select! {
                Some(())=diagnostic_events.recv()=>{
                    let counters=output_audio.lock().unwrap().as_ref().map(|audio|audio.diagnostics());
                    (serde_json::json!({"event":"audioDiagnostics","counters":counters,"captureOwners":output_audio_owners.snapshot(),"cameraOwners":output_camera_owners.snapshot(),"selectedVariant":output_variant.load(std::sync::atomic::Ordering::Acquire),"originalMasks":{"audio":output_audio_mute.load(std::sync::atomic::Ordering::Acquire),"video":output_video_mute.load(std::sync::atomic::Ordering::Acquire)}}),false)
                },
                changed=snapshots.changed()=>if changed.is_ok(){(serde_json::to_value(&*snapshots.borrow_and_update()).unwrap(),false)}else{(preview_value(output_preview.snapshot()),true)},
                _=output_preview.changed()=>(preview_value(output_preview.snapshot()),false),
            };
            let mut line = serde_json::to_vec(&value).unwrap();
            line.push(b'\n');
            stdout.write_all(&line).await?;
            stdout.flush().await?;
            if done {
                break;
            }
        }
        Ok::<_, std::io::Error>(())
    });
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        if line.len() > 4096 {
            return Err("probe command too large".into());
        }
        let value: Value = serde_json::from_str(&line)?;
        let id = |key: &str| -> Result<Uuid, Box<dyn std::error::Error>> {
            Ok(Uuid::parse_str(value[key].as_str().ok_or("missing id")?)?)
        };
        let text = |key: &str| -> Result<String, Box<dyn std::error::Error>> {
            Ok(value[key].as_str().ok_or("missing text")?.into())
        };
        let command = match value["type"].as_str() {
            Some("systemSuspend") => {
                lifecycle.suspend();
                continue;
            }
            Some("systemResume") => {
                lifecycle.resume();
                continue;
            }
            Some("resumeAfterInterruption") => Command::ConfirmLifecycle {
                generation: value["generation"].as_u64().ok_or("generation required")?,
                command: Box::new(Command::Resume { key: text("key")? }),
            },
            Some("sourceUnavailable") => {
                let sender = source_readiness
                    .lock()
                    .unwrap()
                    .clone()
                    .ok_or("no active recorder fixture")?;
                sender.send_modify(|s| {
                    s.source_ready = false;
                    s.reason = "Synthetic source readiness failure".into();
                });
                continue;
            }
            Some("endPreparedCamera") => {
                let control = prepared_camera
                    .lock()
                    .unwrap()
                    .take()
                    .ok_or("no recording camera in the pre-start fixture")?;
                control.stop();
                continue;
            }
            Some("sourceVariant") => {
                let variant = value["variant"]
                    .as_bool()
                    .ok_or("source variant required")?;
                selected_variant.store(variant, std::sync::atomic::Ordering::Release);
                if let Some((sender, variants)) = &*source_switch.lock().unwrap() {
                    sender.send_replace(Arc::new((*variants[usize::from(variant)]).clone()));
                }
                continue;
            }
            Some("replaceSource") => {
                let index = value["index"].as_u64().ok_or("source index required")? as usize;
                let variant = value["variant"].as_bool().ok_or("source variant required")?;
                let mode = value["preparation"].as_str().unwrap_or("ready");
                let failed = mode == "fail";
                let held = mode == "hold";
                let sources = source_switch.lock().unwrap();
                let (sender, _) = sources.as_ref().ok_or("no active recorder fixture")?;
                let mut next = (**sender.borrow()).clone();
                let old = next.get_mut(index).ok_or("source index outside the fixture layout")?;
                #[cfg(windows)]
                let preparation = if held { "-held" } else { "" };
                let tone = if variant { tone_hz + 330 } else { tone_hz };
                *old = match old {
                    media_recorder::Spec::Video { label, live_source, settings, .. } => {
                        let original_owners = camera_owners.clone();
                        let live_owners = camera_owners.clone();
                        media_recorder::Spec::Video {
                            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                            device_id: Some(format!("fixture-camera-{}{preparation}", if variant { "b" } else { "a" }).into()),
                            label: label.clone(),
                            settings: *settings,
                            source: Arc::new(move |plan, settings, frames| {
                                if failed {
                                    return Err(video_source::Error::Unavailable);
                                }
                                let owners = original_owners.clone();
                                video_source::Source::spawn(plan, settings, frames, move |control| {
                                    let _owner = owners.enter(false, variant);
                                    if held {
                                        control.wait_until(std::time::Instant::now() + Duration::from_secs(3600));
                                        return Ok(());
                                    }
                                    synthetic(control, live, variant)
                                })
                            }),
                            live_source: live_source.as_ref().map(|_| Arc::new(move |origin| {
                                let owners = live_owners.clone();
                                video_source::Source::spawn_live(origin, video_source::live_settings(), move |control| {
                                    let _owner = owners.enter(true, variant);
                                    synthetic_idle_video(control, variant)
                                })
                            }) as video_source::LiveFactory),
                        }.with_original_mute(original_video_mute.clone())
                    }
                    media_recorder::Spec::Audio { label, live_source, .. } => {
                        let original_owners = capture_owners.clone();
                        let live_owners = capture_owners.clone();
                        media_recorder::Spec::Audio {
                            #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
                            device_id: Some(format!("fixture-microphone-0{}{preparation}", if variant { "-b" } else { "" }).into()),
                            label: label.clone(),
                            source: Arc::new(move |plan| {
                                if failed {
                                    return Err(audio_source::Error::Timeout);
                                }
                                let owners = original_owners.clone();
                                audio_source::Source::spawn(plan, move |control| {
                                    let _owner = owners.enter(false, variant);
                                    synthetic_audio(control, 0, false, held, live_audio, tone)
                                })
                            }),
                            live_source: live_source.as_ref().map(|_| Arc::new(move |origin| {
                                if failed {
                                    return Err(audio_source::Error::Timeout);
                                }
                                let owners = live_owners.clone();
                                audio_source::Source::spawn_live(origin, move |control| {
                                    let _owner = owners.enter(true, variant);
                                    if held {
                                        control.wait_until(std::time::Instant::now() + Duration::from_secs(3600));
                                        return Ok(());
                                    }
                                    synthetic_idle_audio(control, tone)
                                })
                            }) as audio_source::LiveFactory),
                        }.with_original_mute(original_audio_mute.clone())
                    }
                    _ => return Err("fixture can replace a camera or microphone".into()),
                };
                sender.send_replace(Arc::new(next));
                continue;
            }
            Some("addSource") => {
                let kind = text("kind")?;
                let spec = match kind.as_str() {
                    "camera" => media_recorder::Spec::Video {
                        #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                        device_id: Some("fixture-added-camera".into()),
                        source: Arc::new(|plan, settings, frames| {
                            video_source::Source::spawn(plan, settings, frames, |control| {
                                synthetic(control, false, false)
                            })
                        }),
                        live_source: None,
                        settings,
                        label: "Synthetic added camera".into(),
                    }.with_original_mute(original_video_mute.clone()),
                    "microphone" | "heldMicrophone" | "unavailableMicrophone" => {
                        let held = kind == "heldMicrophone";
                        let unavailable = kind == "unavailableMicrophone";
                        let label = if held { "Synthetic pending microphone" }
                            else if unavailable { "Synthetic unavailable microphone" }
                            else { "Synthetic added microphone" };
                        media_recorder::Spec::Audio {
                            #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
                            device_id: Some(format!("fixture-{kind}").into()),
                            source: Arc::new(move |plan| {
                                if unavailable {
                                    return Err(audio_source::Error::Timeout);
                                }
                                audio_source::Source::spawn(plan, move |control| {
                                    synthetic_audio(control, 0, false, held, false, 440)
                                })
                            }),
                            live_source: None,
                            label: label.into(),
                        }.with_original_mute(original_audio_mute.clone())
                    }
                    _ => return Err("unknown synthetic source".into()),
                };
                let sources = source_switch.lock().unwrap();
                let (sender, _) = sources.as_ref().ok_or("no active recorder fixture")?;
                let mut next = (**sender.borrow()).clone();
                next.push(spec);
                sender.send_replace(Arc::new(next));
                continue;
            }
            Some("removeSource") => {
                let index = value["index"].as_u64().ok_or("source index required")? as usize;
                let sources = source_switch.lock().unwrap();
                let (sender, _) = sources.as_ref().ok_or("no active recorder fixture")?;
                let mut next = (**sender.borrow()).clone();
                if index >= next.len() {
                    return Err("source index outside the fixture layout".into());
                }
                next.remove(index);
                sender.send_replace(Arc::new(next));
                continue;
            }
            Some("originalMute") => {
                original_audio_mute.store(
                    value["audio"].as_bool().ok_or("audio mask required")?,
                    std::sync::atomic::Ordering::Release,
                );
                original_video_mute.store(
                    value["video"].as_bool().ok_or("video mask required")?,
                    std::sync::atomic::Ordering::Release,
                );
                continue;
            }
            Some("audioDiagnostics") => {
                diagnostic_requests.send(()).await?;
                continue;
            }
            Some("liveAudio") => {
                if !live_audio {
                    return Err("audio fixture was not enabled before room connection".into());
                }
                if let Some(audio) = &*audio.lock().unwrap() {
                    audio.set_enabled(value["enabled"].as_bool().ok_or("audio enabled required")?);
                }
                continue;
            }
            Some("live") => {
                if !live {
                    return Err("live fixture was not enabled before room connection".into());
                }
                if let Some(camera) = &*camera.lock().unwrap() {
                    camera.set_enabled(value["enabled"].as_bool().ok_or("live enabled required")?);
                }
                continue;
            }
            Some("preview") => {
                preview.set_enabled(
                    value["enabled"]
                        .as_bool()
                        .ok_or("preview enabled required")?,
                );
                continue;
            }
            Some("idlePreview") => {
                preview.set_idle_allowed(
                    value["enabled"]
                        .as_bool()
                        .ok_or("idle preview enabled required")?,
                );
                continue;
            }
            Some("prepare") => Command::RecordPrepare {
                command_id: id("commandId")?,
            },
            Some("stop") => Command::RecordStop {
                command_id: id("commandId")?,
                recording_id: id("recordingId")?,
            },
            Some("resumeRecording") => Command::RecordResume {
                recording_id: id("recordingId")?,
            },
            Some("chat") => Command::chat(value["text"].as_str().ok_or("missing text")?)?,
            Some("disconnect") => Command::Disconnect,
            Some("reconnect") => Command::Reconnect,
            Some("join") => Command::Join {
                link: text("link")?,
                name: "Synthetic native recorder".into(),
            },
            Some("resume") => Command::Resume { key: text("key")? },
            Some("syncArchive") => Command::SyncArchive,
            Some("create") => Command::Create {
                server: server.clone(),
                name: "Synthetic native recorder".into(),
                room_name: "Synthetic second room".into(),
            },
            Some("shutdown") => {
                break;
            }
            _ => return Err("unknown probe command".into()),
        };
        sender.send(command).await?;
    }
    sender.send(Command::Shutdown).await?;
    drop(sender);
    actor.await?;
    output.await??;
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().ok_or("new disposable root required")?);
    let server = args
        .next()
        .ok_or("loopback origin required")?
        .into_string()
        .map_err(|_| "invalid origin")?;
    let layout = args
        .next()
        .unwrap_or_else(|| "mixed".into())
        .into_string()
        .map_err(|_| "invalid layout")?;
    let startup = args
        .next()
        .unwrap_or_else(|| "create".into())
        .into_string()
        .map_err(|_| "invalid startup")?;
    let (live, live_audio) = match args
        .next()
        .and_then(|arg| arg.into_string().ok())
        .as_deref()
    {
        None => (false, false),
        Some("live") => (true, false),
        Some("live-audio") => (false, true),
        Some("live-av") => (true, true),
        _ => return Err("optional live fixture flag required".into()),
    };
    let tone_hz = match args
        .next()
        .and_then(|arg| arg.into_string().ok())
        .as_deref()
    {
        None | Some("660") => 660,
        Some("6000") if live_audio => 6000,
        _ => return Err("optional synthetic tone must be 660 or 6000 Hz".into()),
    };
    if args.next().is_some()
        || !["create", "manual", "reopen"].contains(&startup.as_str())
        || ![
            "video",
            "video-hd",
            "mixed",
            "audio-only",
            "audio-fault",
            "all-fault",
            "prepare-held",
            "camera-open-fault",
            "prestart-camera-fault",
            "mic-open-fault",
            "mic-format-fault",
            "mic-release-fault",
            "mic-only-early-fault",
        ]
        .contains(&layout.as_str())
        || server
            .strip_prefix("http://127.0.0.1:")
            .and_then(|p| p.parse::<u16>().ok())
            .is_none_or(|p| p == 0)
    {
        return Err("literal loopback origin required".into());
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(probe(
            root, server, layout, startup, live, live_audio, tone_hz,
        ))
}
