//! Synthetic take lifecycle through the actual owned Windows encoder worker.
//! The clock exchanges below are synthetic too; this is not a sensor/WSS test.
#[path = "../src/video_encoder.rs"]
#[allow(dead_code)]
mod video_encoder;
#[path = "../src/video_worker.rs"]
#[allow(dead_code)]
mod video_worker;

use localtake_native_core::{RecorderTake, SessionClock, originals::Archive};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use uuid::Uuid;
use video_encoder::Settings;
use video_worker::{Error, Spec, State, Worker};

async fn probe(
    root: std::path::PathBuf,
    mode: &str,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    std::fs::create_dir(&root)?; // A new synthetic archive is mandatory.
    let archive = Arc::new(Archive::open(&root)?);
    let mut clock = SessionClock::new();
    assert!(clock.welcome("synthetic-worker-epoch"));
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(3));
        let now = clock.now_ms();
        let t1 = clock.probe(now).ok_or("clock probe unavailable")?;
        assert!(clock.accept(
            t1,
            now + 500.1,
            now + 500.1,
            now + 0.2,
            "synthetic-worker-epoch"
        ));
    }
    std::thread::sleep(Duration::from_millis(1));
    let participant_id = Uuid::new_v4();
    let mut take: RecorderTake = serde_json::from_value(json!({
        "id":Uuid::new_v4(), "commandId":Uuid::new_v4(),
        "createdAt":"2026-11-03T12:00:00.000Z", "phase":"preparing",
        "participants":[participant_id], "ready":[],
    }))?;
    let prepared = clock.prepare_take(Uuid::new_v4(), participant_id, take.clone())?;
    let recording_id = prepared.recording_id();
    let settings = Settings {
        width: 320,
        height: 180,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    };
    let (mut worker, input, mut status) = Worker::spawn(
        archive.clone(),
        prepared.clone(),
        Spec {
            participant_name: "Synthetic owned worker".into(),
            label: "Synthetic gray NV12".into(),
            settings,
        },
    )?;
    tokio::time::timeout(
        Duration::from_secs(20),
        status.wait_for(|s| s.state != State::Preparing),
    )
    .await??;
    if status.borrow().state != State::Prepared {
        return Err(format!("worker preparation failed: {:?}", status.borrow()).into());
    }
    let pending = archive.scan(recording_id, participant_id)?;
    let premature = localtake_native_core::originals::Completion {
        format_version: 1,
        recording_id,
        participant_id,
        finished_at: "2026-11-03T12:00:00Z".into(),
        sources: vec![],
        issues: vec![],
        timing: None,
    };
    assert_eq!(
        archive.finish(&pending.recording, &premature).err(),
        Some(localtake_native_core::originals::OriginalError::Busy)
    );
    // Deliberately accelerated synthetic timestamps, all measured relative to
    // this exact SessionClock origin. No wall-clock capture accuracy is claimed.
    let first_us = ((clock.now_ms() + 1000.) * 1000.).ceil() as u64;
    take.phase = "recording".into();
    take.ready.push(participant_id);
    take.start_at = Some(first_us as f64 / 1000. + 500.);
    let started = prepared.start(&take, &clock)?;
    let mut other_take = take.clone();
    other_take.start_at = other_take.start_at.map(|t| t + 100.);
    let other_start = prepared.start(&other_take, &clock)?;
    input.start(started.clone())?;
    assert_eq!(input.start(started.clone()), Err(Error::State));
    let mut at_us = first_us;
    let mut admitted = 0u64;
    for index in 0..240 {
        if mode == "empty-stop" {
            break;
        }
        if mode == "invalid-frame" && index == 90 {
            assert_eq!(
                input.frame(
                    clock.origin() + Duration::from_micros(at_us),
                    33333,
                    vec![0]
                ),
                Err(Error::Input)
            );
            break;
        }
        let duration = [33333, 50000, 16667][index % 3];
        input.wait_capacity().await?;
        let mut bytes = vec![128; settings.frame_bytes()?];
        bytes[..settings.width as usize * settings.height as usize]
            .fill(32 + (index % 60) as u8 * 3);
        input.frame(
            clock.origin() + Duration::from_micros(at_us),
            duration,
            bytes,
        )?;
        admitted += 1;
        at_us += u64::from(duration);
        if ["early-close", "wrong-stop"].contains(&mode) && index == 89 {
            break;
        }
    }
    if mode == "record" || mode == "empty-stop" {
        let stop = started.stop(recording_id, at_us as f64 / 1000. + 500., &clock)?;
        input.stop(stop.clone())?;
        assert_eq!(input.stop(stop), Err(Error::State));
        assert_eq!(
            input.frame(
                clock.origin() + Duration::from_micros(at_us),
                33333,
                vec![128; settings.frame_bytes()?]
            ),
            Err(Error::State)
        );
    }
    if mode == "wrong-stop" {
        // Same preparation token, different start. It must not be used as the
        // completion window for the start actually accepted by this worker.
        input.stop(other_start.stop(recording_id, at_us as f64 / 1000. + 500., &clock)?)?;
    }
    let outcome = tokio::time::timeout(Duration::from_secs(30), worker.close()).await??;
    let again = worker.close().await?;
    assert_eq!(again.status.state, outcome.status.state);
    let report = outcome
        .report
        .ok_or("worker produced no recoverable metadata")?;
    assert_eq!(report.recording.recording_id, recording_id);
    assert_eq!(report.recording.participant_id, participant_id);
    assert!(
        report
            .tracks
            .iter()
            .all(|t| t.clock.epoch == "synthetic-worker-epoch"
                && t.clock.id == prepared.clock().id
                && t.local_start_ms == 0.)
    );
    assert_eq!(input.start(started), Err(Error::State));
    assert_eq!(
        report
            .segments
            .iter()
            .map(|s| u64::from(s.frame_count.unwrap()))
            .sum::<u64>(),
        admitted
    );
    assert_eq!(outcome.status.frames, admitted);
    if admitted > 0 {
        assert!(
            report.segments.len() >= 2,
            "actual IDR segment rollover missing"
        );
    }
    if mode == "record" {
        assert!(
            report.complete,
            "normal take incomplete: {:?}",
            report.issues
        );
        assert_eq!(outcome.status.state, State::Saved);
        assert_eq!(report.segments.len(), 4);
    } else {
        assert!(!report.complete);
        assert_eq!(
            outcome.status.state,
            if admitted == 0 {
                State::Failed
            } else {
                State::Partial
            }
        );
        assert_eq!(
            outcome.status.error,
            Some(match mode {
                "invalid-frame" => Error::Input,
                "wrong-stop" => Error::State,
                "empty-stop" =>
                    Error::Archive(localtake_native_core::originals::OriginalError::Empty),
                _ => Error::Interrupted,
            })
        );
    }
    let frames = outcome.status.frames;
    let bytes = outcome.status.bytes;
    drop(worker);
    drop(input);
    drop(archive);
    // Reopen only after the worker has really joined and released its owner.
    let reopened = Archive::open(&root)?;
    let recovered = reopened.scan(recording_id, participant_id)?;
    assert_eq!(recovered.complete, report.complete);
    assert_eq!(recovered.segments, report.segments);
    Ok(
        json!({"mode":mode,"source":"synthetic NV12 and synthetic clock exchanges",
        "joined":true,"reopened":true,"frames":frames,"bytes":bytes,"report":report}),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let root = args
        .next()
        .ok_or("provide a new synthetic output root")?
        .into();
    let mode = args
        .next()
        .unwrap_or_else(|| "record".into())
        .into_string()
        .map_err(|_| "invalid mode")?;
    if args.next().is_some()
        || ![
            "record",
            "early-close",
            "invalid-frame",
            "wrong-stop",
            "empty-stop",
        ]
        .contains(&mode.as_str())
    {
        return Err("invalid arguments".into());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    println!("{}", runtime.block_on(probe(root, &mode))?);
    Ok(())
}
