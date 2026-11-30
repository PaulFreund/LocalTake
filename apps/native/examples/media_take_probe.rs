//! Synthetic multi-track writer contract, not WSS, a sensor or real-time proof.
#[path = "../src/audio_worker.rs"]
#[allow(dead_code)]
mod audio_worker;
#[path = "../src/media_take.rs"]
#[allow(dead_code)]
mod media_take;
#[path = "../src/video_encoder.rs"]
#[allow(dead_code)]
mod video_encoder;
#[path = "../src/video_worker.rs"]
#[allow(dead_code)]
mod video_worker;
use localtake_native_core::{
    RecorderTake, SessionClock,
    originals::{Archive, Completion, OriginalError},
};
use serde_json::json;
use std::{path::PathBuf, sync::Arc, time::Duration};
use uuid::Uuid;
async fn probe(root: PathBuf, mode: &str) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    std::fs::create_dir(&root)?;
    let archive = Arc::new(Archive::open(&root)?);
    let mut clock = SessionClock::new();
    clock.welcome("synthetic-multitrack-epoch");
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(3));
        let now = clock.now_ms();
        let t1 = clock.probe(now).unwrap();
        assert!(clock.accept(
            t1,
            now + 500.1,
            now + 500.1,
            now + 0.2,
            "synthetic-multitrack-epoch"
        ));
    }
    std::thread::sleep(Duration::from_millis(1));
    let participant_id = Uuid::new_v4();
    let mut wire: RecorderTake = serde_json::from_value(
        json!({"id":Uuid::new_v4(),"commandId":Uuid::new_v4(),"createdAt":"2026-11-03T12:00:00Z","phase":"preparing","participants":[participant_id],"ready":[]}),
    )?;
    let prepared = clock.prepare_take(Uuid::new_v4(), participant_id, wire.clone())?;
    let settings = video_encoder::Settings {
        width: 320,
        height: 180,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    };
    let a = audio_worker::Settings {
        sample_rate: 44100,
        channels: 2,
    };
    let b = audio_worker::Settings {
        sample_rate: 48000,
        channels: 1,
    };
    let mut take = media_take::Take::prepare(
        archive.clone(),
        prepared.clone(),
        "Synthetic multi-source".into(),
        vec![
            media_take::TrackSpec::Video {
                label: "Synthetic gray".into(),
                settings,
            },
            media_take::TrackSpec::Audio {
                label: "Synthetic stereo 44100".into(),
                settings: a,
            },
            media_take::TrackSpec::Audio {
                label: "Synthetic mono 48000".into(),
                settings: b,
            },
        ],
    )
    .await?;
    assert_eq!(take.recording.track_ids.len(), 3);
    let recording = take.recording.clone();
    let premature = Completion {
        format_version: 1,
        recording_id: recording.recording_id,
        participant_id,
        finished_at: "2026-11-03T12:00:00Z".into(),
        sources: vec![],
        issues: vec![],
        timing: None,
    };
    assert_eq!(
        archive.finish(&recording, &premature).err(),
        Some(OriginalError::Busy)
    );
    let first_us = ((clock.now_ms() + 1000.) * 1000.).ceil() as u64;
    wire.phase = "recording".into();
    wire.ready.push(participant_id);
    wire.start_at = Some(first_us as f64 / 1000. + 500.);
    let start = prepared.start(&wire, &clock)?;
    let mut other = wire.clone();
    other.start_at = other.start_at.map(|s| s + 100.);
    let other_start = prepared.start(&other, &clock)?;
    let inputs = take.inputs();
    let media_take::Input::Video(video) = inputs[0].clone() else {
        unreachable!()
    };
    let media_take::Input::Audio(audio_a) = inputs[1].clone() else {
        unreachable!()
    };
    let media_take::Input::Audio(audio_b) = inputs[2].clone() else {
        unreachable!()
    };
    let seconds = if mode == "early-close" { 3 } else { 6 };
    let frames = if mode == "prepare-only" {
        0
    } else {
        seconds * 30
    };
    let mut audio_info = Vec::new();
    if frames > 0 {
        take.start(start.clone())?;
        assert_eq!(take.start(start.clone()), Err(media_take::Error::State));
        let video_start = start.clone();
        let video_run = async move {
            let mut at_us = first_us;
            for index in 0..frames {
                video.wait_capacity().await?;
                let duration = [33333, 33333, 33334][index % 3];
                let mut bytes = vec![128; settings.frame_bytes()?];
                bytes[..320 * 180].fill(32 + (index % 60) as u8 * 3);
                video.frame(
                    video_start.prepared().origin() + Duration::from_micros(at_us),
                    duration,
                    bytes,
                )?;
                at_us += u64::from(duration);
            }
            Ok::<(), video_worker::Error>(())
        };
        // Independent device counters, rates, channels and sample-clock anchors.
        let mut producers = Vec::new();
        for (index, input, format, device_first) in [
            (0, audio_a, a, 7_000_000u64),
            (1, audio_b, b, 99_000_000u64),
        ] {
            let sample_first =
                (start.local_start_ms() * f64::from(format.sample_rate) / 1000.).ceil() as u64;
            let at_ns =
                (u128::from(sample_first) * 1_000_000_000).div_ceil(u128::from(format.sample_rate));
            let sample_clock = audio_worker::SampleClock::new(
                &start,
                format,
                device_first,
                start.prepared().origin() + Duration::from_nanos(at_ns as u64),
            )?;
            let samples = if index == 0 && ["audio-gap", "audio-reset"].contains(&mode) {
                format.sample_rate as usize
            } else {
                format.sample_rate as usize * seconds
            };
            audio_info.push(json!({"trackId":take.tracks[index+1].track_id,"rate":format.sample_rate,"channels":format.channels,"firstSample":sample_clock.first_sample(),"samples":samples,"deviceFirst":device_first}));
            let failure = if index == 0 {
                mode.to_owned()
            } else {
                String::new()
            };
            let start = start.clone();
            producers.push(async move {
                // Deliberately not a divisor of either two-second segment:
                // exercise rotation in the middle of an interleaved block.
                let block = 4093;
                let mut offset = 0;
                while offset < samples {
                    let count = (samples - offset).min(block);
                    let mut values = Vec::with_capacity(count * usize::from(format.channels));
                    for i in offset..offset + count {
                        let value = (i % 257) as f32 / 256. - 0.5;
                        values.push(value);
                        if format.channels == 2 {
                            values.push(-value * 0.5);
                        }
                    }
                    input.wait_capacity().await?;
                    input.samples(&sample_clock, device_first + offset as u64, values)?;
                    offset += count;
                }
                if failure == "audio-gap" {
                    assert_eq!(
                        input.samples(
                            &sample_clock,
                            device_first + offset as u64 + 1,
                            vec![0.; usize::from(format.channels)]
                        ),
                        Err(audio_worker::Error::Clock)
                    );
                }
                if failure == "audio-reset" {
                    let fresh = audio_worker::SampleClock::new(
                        &start,
                        format,
                        device_first,
                        start.prepared().origin() + Duration::from_nanos(at_ns as u64),
                    )?;
                    assert_eq!(
                        input.samples(
                            &fresh,
                            device_first + offset as u64,
                            vec![0.; usize::from(format.channels)]
                        ),
                        Err(audio_worker::Error::Clock)
                    );
                }
                Ok::<(), audio_worker::Error>(())
            });
        }
        // Even on an assertion/input failure, join all owned producers before
        // returning and retiring the take. No detached Tokio source tasks.
        let video_task = tokio::spawn(video_run);
        let producers = producers.into_iter().map(tokio::spawn).collect::<Vec<_>>();
        let video_result = video_task.await;
        let mut results = Vec::new();
        for producer in producers {
            results.push(producer.await);
        }
        video_result??;
        for result in results {
            result??;
        }
    }
    assert_eq!(
        archive.finish(&recording, &premature).err(),
        Some(OriginalError::Busy)
    );
    let stop = if ["early-close", "prepare-only", "drop"].contains(&mode) {
        None
    } else {
        let s = if mode == "wrong-stop" {
            &other_start
        } else {
            &start
        };
        Some(s.stop(
            recording.recording_id,
            first_us as f64 / 1000. + seconds as f64 * 1000. + 500.,
            &clock,
        )?)
    };
    let report = if mode == "drop" {
        drop(take);
        archive.scan(recording.recording_id, participant_id)?
    } else {
        let report = take.close(stop.clone()).await?;
        let again = take.close(stop).await?;
        assert_eq!(report.complete, again.complete);
        assert_eq!(report.segments, again.segments);
        drop(take);
        report
    };
    assert_eq!(report.complete, mode == "record");
    assert_eq!(report.tracks.len(), 3);
    if frames > 0 {
        assert_eq!(
            report
                .segments
                .iter()
                .filter_map(|s| s.frame_count)
                .sum::<u32>(),
            frames as u32
        );
    }
    drop(archive);
    let reopened = Archive::open(&root)?;
    let fresh = reopened.scan(recording.recording_id, participant_id)?;
    assert_eq!(fresh.complete, report.complete);
    assert_eq!(fresh.segments, report.segments);
    let completion: Completion = serde_json::from_slice(&std::fs::read(
        root.join("local")
            .join(recording.recording_id.to_string())
            .join(participant_id.to_string())
            .join("completion.json"),
    )?)?;
    Ok(
        json!({"mode":mode,"source":"synthetic NV12, F32 and clock replies; accelerated independent pull producers","report":fresh,"completion":completion,"frames":frames,"audio":audio_info,"joined":true,"reopened":true,"prematureCompletionRefused":true,"devicesOpened":false}),
    )
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().ok_or("new synthetic root required")?);
    let mode = args
        .next()
        .unwrap_or_else(|| "record".into())
        .into_string()
        .map_err(|_| "invalid mode")?;
    if args.next().is_some()
        || ![
            "record",
            "audio-gap",
            "audio-reset",
            "early-close",
            "wrong-stop",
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
