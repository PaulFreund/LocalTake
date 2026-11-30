//! Synthetic provider through the production source lifecycle, packet validator,
//! WAV workers and shared finalizer. No endpoint activation, WSS or real-time proof.
#[path = "../src/audio_source.rs"]
#[allow(dead_code)]
mod audio_source;
#[path = "../src/audio_worker.rs"]
#[allow(dead_code)]
mod audio_worker;
#[path = "../src/devices.rs"]
#[allow(dead_code)]
mod devices;
#[path = "../src/media_take.rs"]
#[allow(dead_code)]
mod media_take;
#[path = "../src/video_encoder.rs"]
#[allow(dead_code)]
mod video_encoder;
#[path = "../src/video_worker.rs"]
#[allow(dead_code)]
mod video_worker;
use audio_source::{Correlation, Format, Packet, Source, State, Timeline};
use localtake_native_core::{
    PreparedTake, RecorderTake, SessionClock,
    originals::{Archive, Completion, OriginalError},
};
use serde_json::json;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::watch;
use uuid::Uuid;

fn format(rate: u32, channels: u16, tag: u16, bits: u16) -> Format {
    let extended = tag == 1 && bits > 16;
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
        bytes[24..28].copy_from_slice(&u32::from(tag).to_le_bytes());
        bytes[28..40].copy_from_slice(&[0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
    }
    Format::parse(&bytes).unwrap()
}
#[derive(Default)]
struct Stats {
    first_sample: u64,
    frames: u64,
    silent: Vec<(u64, u64)>,
    error: Option<String>,
}
fn synthetic(
    plan: PreparedTake,
    format: Format,
    index: usize,
    mode: String,
    stats: Arc<Mutex<Stats>>,
    handle: tokio::runtime::Handle,
) -> Result<(Source, watch::Receiver<State>, watch::Receiver<bool>), audio_source::Error> {
    let (done, observation) = watch::channel(false);
    let (source, updates) = Source::spawn(plan, move |control| {
        if !control.prepared(format)? {
            return Ok(());
        }
        let Some(start) = control.wait_start() else {
            return Ok(());
        };
        if !control.running()? {
            return Ok(());
        }
        let settings = format.settings();
        let first_sample =
            (start.take.local_start_ms() * f64::from(settings.sample_rate) / 1000.).ceil() as u64;
        let ns =
            (u128::from(first_sample) * 1_000_000_000).div_ceil(u128::from(settings.sample_rate));
        let at = control.plan.origin() + Duration::from_nanos(ns as u64);
        let qpc = 10_000_000_000 + index as u64 * 3_000_000;
        let device_first = if index == 0 { 7_000_000 } else { 99_000_000 };
        stats.lock().unwrap().first_sample = first_sample;
        let mut timeline = Timeline::new(
            start.take,
            format,
            Correlation::new(control.plan.origin(), at, qpc, at)?,
        )?;
        let frames =
            u64::from(settings.sample_rate) * if mode == "shutdown" { 12 } else { 30 } / 10;
        let result = (|| -> audio_source::Result<()> {
            let mut cursor = 0u64;
            while cursor < frames {
                // Fixture-only pull backpressure; the WASAPI adapter never waits
                // for a slow writer. It fails explicitly on a full input queue.
                handle.block_on(start.samples.wait_capacity())?;
                let count = 4093u64.min(frames - cursor);
                let silent = mode == "silent"
                    && index == 0
                    && cursor >= u64::from(settings.sample_rate)
                    && cursor < u64::from(settings.sample_rate) * 2;
                let faulty = index == 0 && cursor >= u64::from(settings.sample_rate);
                let flags = if mode == "timestamp-error" && faulty {
                    4
                } else if silent {
                    2
                } else if cursor == 0 {
                    1
                } else {
                    0
                };
                let bytes = if index == 0 {
                    (cursor..cursor + count)
                        .flat_map(|n| {
                            let value = (n % 257) as f32 / 256. - 0.5;
                            [value, -value * 0.5].into_iter().flat_map(f32::to_le_bytes)
                        })
                        .collect::<Vec<_>>()
                } else {
                    (cursor..cursor + count)
                        .flat_map(|n| {
                            let value = ((n % 257) as i32 - 128) * 32768;
                            value.to_le_bytes()[..3].to_vec()
                        })
                        .collect::<Vec<_>>()
                };
                let offset_hns =
                    (u128::from(cursor) * 10_000_000 / u128::from(settings.sample_rate)) as u64;
                timeline.push(
                    &start.samples,
                    Packet {
                        position: device_first + cursor + u64::from(mode == "packet-gap" && faulty),
                        qpc_hns: qpc + offset_hns,
                        frames: count as u32,
                        flags,
                        bytes: if silent { None } else { Some(&bytes) },
                    },
                    at + Duration::from_nanos(offset_hns * 100),
                )?;
                if silent {
                    stats.lock().unwrap().silent.push((cursor, cursor + count));
                }
                cursor += count;
                stats.lock().unwrap().frames = cursor;
            }
            Ok(())
        })();
        if let Err(error) = result {
            stats.lock().unwrap().error = Some(error.to_string());
            done.send_replace(true);
            return Err(error);
        }
        done.send_replace(true);
        control.wait_until(std::time::Instant::now() + Duration::from_secs(3600));
        Ok(())
    })?;
    Ok((source, updates, observation))
}
async fn probe(root: PathBuf, mode: &str) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    std::fs::create_dir(&root)?;
    let archive = Arc::new(Archive::open(&root)?);
    let mut clock = SessionClock::new();
    clock.welcome("synthetic-audio-source");
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(2));
        let n = clock.now_ms();
        let t = clock.probe(n).unwrap();
        assert!(clock.accept(t, n + 500.1, n + 500.1, n + 0.2, "synthetic-audio-source"));
    }
    std::thread::sleep(Duration::from_millis(1));
    let participant = Uuid::new_v4();
    let mut wire: RecorderTake = serde_json::from_value(
        json!({"id":Uuid::new_v4(),"commandId":Uuid::new_v4(),"createdAt":"2026-11-03T12:00:00Z","phase":"preparing","participants":[participant],"ready":[]}),
    )?;
    let plan = clock.prepare_take(Uuid::new_v4(), participant, wire.clone())?;
    // Declare the take first: on any fixture error every source drops/joins
    // before the take can finalize or release the archive owner.
    let mut take: media_take::Take;
    let mut sources = Vec::new();
    let mut progress = Vec::new();
    let mut statuses = Vec::new();
    let mut statistics = Vec::new();
    let mut formats = Vec::new();
    for (index, requested) in [format(44100, 2, 3, 32), format(48000, 1, 1, 24)]
        .into_iter()
        .enumerate()
    {
        let stats = Arc::new(Mutex::new(Stats::default()));
        let (source, mut state, done) = synthetic(
            plan.clone(),
            requested,
            index,
            mode.into(),
            stats.clone(),
            tokio::runtime::Handle::current(),
        )?;
        let State::Prepared(actual) = *tokio::time::timeout(
            Duration::from_secs(5),
            state.wait_for(|s| *s != State::Preparing),
        )
        .await??
        else {
            return Err("synthetic provider not prepared".into());
        };
        assert_eq!(requested, actual);
        formats.push(actual);
        sources.push(source);
        progress.push(done);
        statuses.push(state);
        statistics.push(stats);
    }
    take = media_take::Take::prepare(
        archive.clone(),
        plan.clone(),
        "Synthetic microphone pipeline".into(),
        formats
            .iter()
            .enumerate()
            .map(|(index, f)| media_take::TrackSpec::Audio {
                label: format!("Synthetic {}", index + 1),
                settings: f.settings(),
            })
            .collect(),
    )
    .await?;
    let recording = take.recording.clone();
    let tracks = take.tracks.clone();
    let premature = Completion {
        format_version: 1,
        recording_id: recording.recording_id,
        participant_id: participant,
        finished_at: "2026-11-03T12:00:00Z".into(),
        sources: vec![],
        issues: vec![],
        timing: None,
    };
    assert_eq!(
        archive.finish(&recording, &premature).err(),
        Some(OriginalError::Busy)
    );
    wire.phase = "recording".into();
    wire.ready.push(participant);
    wire.start_at = Some(clock.now_ms() + 1500.);
    let start = plan.start(&wire, &clock)?;
    if mode != "prepare-only" {
        take.start(start.clone())?;
        for (source, input) in sources.iter().zip(take.inputs()) {
            let media_take::Input::Audio(input) = input else {
                unreachable!()
            };
            source.start(start.clone(), input)?;
        }
        for done in &mut progress {
            tokio::time::timeout(Duration::from_secs(15), done.wait_for(|v| *v)).await??;
        }
    }
    assert_eq!(
        archive.finish(&recording, &premature).err(),
        Some(OriginalError::Busy)
    );
    // All sources are signalled before awaiting any join.
    for source in &sources {
        source.request_close();
    }
    let mut errors = Vec::new();
    if mode == "drop" {
        drop(sources);
    } else {
        for source in &mut sources {
            let result = source.close().await;
            errors.push(result.err().map(|e| e.to_string()));
            assert_eq!(source.close().await, result);
        }
        drop(sources);
    }
    assert!(
        statuses
            .iter()
            .all(|s| matches!(*s.borrow(), State::Ended(_)))
    );
    let stopped = if ["prepare-only", "shutdown", "drop"].contains(&mode) {
        None
    } else {
        Some(start.stop(
            recording.recording_id,
            wire.start_at.unwrap() + 3000.,
            &clock,
        )?)
    };
    let report = if mode == "drop" {
        drop(take);
        archive.scan(recording.recording_id, participant)?
    } else {
        let report = take.close(stopped.clone()).await?;
        let again = take.close(stopped).await?;
        assert_eq!(report.segments, again.segments);
        assert_eq!(report.complete, again.complete);
        drop(take);
        report
    };
    drop(archive);
    let reopened = Archive::open(&root)?;
    let fresh = reopened.scan(recording.recording_id, participant)?;
    assert_eq!(report.segments, fresh.segments);
    assert_eq!(report.complete, fresh.complete);
    let completion: Completion = serde_json::from_slice(&std::fs::read(
        root.join("local")
            .join(recording.recording_id.to_string())
            .join(participant.to_string())
            .join("completion.json"),
    )?)?;
    let audio = tracks.iter().zip(formats).zip(statistics).map(|((track, format), stats)| {
        let stats = stats.lock().unwrap();
        json!({"trackId":track.track_id,"rate":format.settings().sample_rate,"channels":format.settings().channels,"firstSample":stats.first_sample,"frames":stats.frames,"silentRanges":stats.silent,"error":stats.error})
    }).collect::<Vec<_>>();
    Ok(
        json!({"mode":mode,"source":"synthetic F32 stereo/PCM24 mono packets, sample counters and QPC; accelerated pull fixture","report":fresh,"completion":completion,"audio":audio,"sourceErrors":errors,"joined":true,"reopened":true,"prematureCompletionRefused":true,"devicesOpened":false,"roomDispatchTested":false,"realTimeTested":false}),
    )
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().ok_or("new synthetic root required")?);
    let mode = args
        .next()
        .ok_or("synthetic mode required")?
        .into_string()
        .map_err(|_| "invalid mode")?;
    if args.next().is_some()
        || ![
            "record",
            "packet-gap",
            "timestamp-error",
            "silent",
            "shutdown",
            "prepare-only",
            "drop",
        ]
        .contains(&mode.as_str())
    {
        return Err("invalid arguments".into());
    }
    println!(
        "{}",
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(probe(root, &mode))?
    );
    Ok(())
}
