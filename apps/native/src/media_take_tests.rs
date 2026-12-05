use super::*;
use localtake_native_core::{RecorderTake, SessionClock};
use std::time::Duration;
use uuid::Uuid;

#[path = "media_take_clock_tests.rs"]
mod clock_tests;

#[test]
fn video_preparation_waits_through_cleanup_and_keeps_profile_error() {
    use std::{
        future::Future,
        task::{Context, Poll, Waker},
    };
    let error = video::Error::Encoder(video_encoder::Error::AndroidProfile {
        width: 720,
        height: 1280,
        fps: 30,
        bitrate: 20_000_000,
    });
    let (sender, mut updates) = watch::channel(video::Status::default());
    let mut waiting = Box::pin(wait_video_prepared(&mut updates));
    let mut context = Context::from_waker(Waker::noop());
    assert_eq!(waiting.as_mut().poll(&mut context), Poll::Pending);
    sender.send_replace(video::Status {
        state: video::State::Finalizing,
        ..Default::default()
    });
    assert_eq!(waiting.as_mut().poll(&mut context), Poll::Pending);
    sender.send_replace(video::Status {
        state: video::State::Failed,
        error: Some(error),
        ..Default::default()
    });
    assert_eq!(
        waiting.as_mut().poll(&mut context),
        Poll::Ready(Err(Error::Video(error)))
    );
}

#[test]
fn video_preparation_distinguishes_readiness_terminal_state_and_lost_channel() {
    use std::{
        future::Future,
        task::{Context, Poll, Waker},
    };
    let mut context = Context::from_waker(Waker::noop());
    for state in [
        video::State::Prepared,
        video::State::Saved,
        video::State::Partial,
        video::State::Failed,
    ] {
        let (sender, mut updates) = watch::channel(video::Status {
            state: video::State::Finalizing,
            ..Default::default()
        });
        let mut waiting = Box::pin(wait_video_prepared(&mut updates));
        assert_eq!(waiting.as_mut().poll(&mut context), Poll::Pending);
        sender.send_replace(video::Status {
            state,
            ..Default::default()
        });
        let expected = if state == video::State::Prepared {
            Ok(())
        } else {
            Err(Error::State)
        };
        assert_eq!(waiting.as_mut().poll(&mut context), Poll::Ready(expected));
    }
    let (sender, mut updates) = watch::channel(video::Status {
        state: video::State::Finalizing,
        ..Default::default()
    });
    let mut waiting = Box::pin(wait_video_prepared(&mut updates));
    assert_eq!(waiting.as_mut().poll(&mut context), Poll::Pending);
    drop(sender);
    assert_eq!(
        waiting.as_mut().poll(&mut context),
        Poll::Ready(Err(Error::Thread))
    );
}

pub(crate) fn plans() -> (SessionClock, PreparedTake, StartedTake, StoppedTake) {
    let (clock, plan, wire) = prepared_plan();
    let (start, stop) = start_plan(&clock, &plan, wire);
    (clock, plan, start, stop)
}
pub(crate) fn prepared_plan() -> (SessionClock, PreparedTake, RecorderTake) {
    let mut clock = SessionClock::new();
    clock.welcome("synthetic-multi-tests");
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(2));
        let n = clock.now_ms();
        let t = clock.probe(n).unwrap();
        assert!(clock.accept(t, n + 500.1, n + 500.1, n + 0.2, "synthetic-multi-tests"));
    }
    std::thread::sleep(Duration::from_millis(1));
    let id = Uuid::new_v4();
    let wire: RecorderTake = serde_json::from_value(serde_json::json!({
        "id": Uuid::new_v4(),
        "commandId": Uuid::new_v4(),
        "createdAt": "2026-11-03T12:00:00Z",
        "phase": "preparing",
        "participants": [id],
        "ready": []
    }))
    .unwrap();
    let plan = clock
        .prepare_take(Uuid::new_v4(), id, wire.clone())
        .unwrap();
    (clock, plan, wire)
}
pub(crate) fn start_plan(
    clock: &SessionClock,
    plan: &PreparedTake,
    mut wire: RecorderTake,
) -> (StartedTake, StoppedTake) {
    wire.phase = "recording".into();
    wire.ready.push(plan.participant_id());
    // Fixed-duration synthetic packet fixtures need whole coordinator ticks.
    // A random half-microsecond Start can round differently after +Stop even
    // with drift=1. Production plans and strict endpoint checks stay unchanged.
    wire.start_at = Some((clock.now_ms() + 1500.).ceil());
    let start = plan.start(&wire, clock).unwrap();
    let stop = start
        .stop(plan.recording_id(), wire.start_at.unwrap() + 3000., clock)
        .unwrap();
    (start, stop)
}
fn specs() -> Vec<TrackSpec> {
    vec![
        TrackSpec::Audio {
            label: "A".into(),
            settings: audio::Settings {
                sample_rate: 44100,
                channels: 2,
            },
        },
        TrackSpec::Audio {
            label: "B".into(),
            settings: audio::Settings {
                sample_rate: 48000,
                channels: 1,
            },
        },
    ]
}
#[tokio::test(flavor = "current_thread")]
async fn provider_failure_is_persisted_per_track_while_healthy_track_keeps_a_valid_stop() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, plan, wire) = prepared_plan();
    let mut take = Take::prepare(
        archive,
        plan.clone(),
        "Synthetic provider fault".into(),
        specs(),
    )
    .await
    .unwrap();
    let (start, stop) = start_plan(&clock, &plan, wire);
    take.start(start.clone()).unwrap();
    let formats = [
        audio::Settings {
            sample_rate: 44100,
            channels: 2,
        },
        audio::Settings {
            sample_rate: 48000,
            channels: 1,
        },
    ];
    for (input, format) in take.inputs().into_iter().zip(formats) {
        let Input::Audio(input) = input else {
            unreachable!()
        };
        feed(input, &start, format, 3).await.unwrap();
    }
    take.source_failed(0, "Synthetic device stopped".into());
    let report = take.close(Some(stop)).await.unwrap();
    assert!(!report.complete);
    assert!(report.coverage_verified);
    let statuses = take.statuses();
    assert_eq!(statuses[0].state, SourceState::Partial);
    assert_eq!(statuses[1].state, SourceState::Saved);
    assert_eq!(
        statuses[0].error.as_deref(),
        Some("Synthetic device stopped")
    );
    let completion: Completion = serde_json::from_slice(
        &std::fs::read(
            root.path()
                .join("local")
                .join(take.recording.recording_id.to_string())
                .join(take.recording.participant_id.to_string())
                .join("completion.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(completion.timing.is_some());
    assert_eq!(completion.sources[0].error, statuses[0].error);
    assert_eq!(completion.sources[1].state, SourceState::Saved);
}
#[tokio::test(flavor = "current_thread")]
async fn start_with_a_failed_writer_still_arms_and_saves_the_healthy_track() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, plan, wire) = prepared_plan();
    let mut take = Take::prepare(
        archive,
        plan.clone(),
        "Synthetic pre-start writer fault".into(),
        specs(),
    )
    .await
    .unwrap();
    let (start, stop) = start_plan(&clock, &plan, wire);
    let inputs = take.inputs();
    let [Input::Audio(failed), Input::Audio(healthy)] = inputs.as_slice() else {
        unreachable!()
    };
    failed.fail(audio::Error::Interrupted);
    take.start(start.clone()).unwrap();
    feed(
        healthy.clone(),
        &start,
        audio::Settings {
            sample_rate: 48000,
            channels: 1,
        },
        3,
    )
    .await
    .unwrap();
    let report = take.close(Some(stop)).await.unwrap();
    assert!(!report.complete);
    let statuses = take.statuses();
    assert_eq!(statuses[0].state, SourceState::Failed);
    assert_eq!(
        statuses[0].error,
        Some(audio::Error::Interrupted.to_string())
    );
    assert_eq!(statuses[1].state, SourceState::Saved);
    assert!(
        !report.segments.is_empty()
            && report.segments.iter().all(|s| s.track_id == statuses[1].track_id)
    );
}
#[tokio::test(flavor = "current_thread")]
async fn fresh_coverage_marks_only_the_late_track_partial_in_visible_status() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, plan, wire) = prepared_plan();
    let mut take = Take::prepare(
        archive,
        plan.clone(),
        "Synthetic late audio".into(),
        specs(),
    )
    .await
    .unwrap();
    let (start, stop) = start_plan(&clock, &plan, wire);
    take.start(start.clone()).unwrap();
    let inputs = take.inputs();
    let Input::Audio(late) = inputs[0].clone() else {
        unreachable!()
    };
    let rate = 44100u32;
    let first = ((start.local_start_ms() + 500.) * f64::from(rate) / 1000.).ceil() as u64;
    let ns = (u128::from(first) * 1_000_000_000).div_ceil(u128::from(rate));
    let clock = audio::SampleClock::new(
        &start,
        audio::Settings {
            sample_rate: rate,
            channels: 2,
        },
        10000,
        start.prepared().origin() + Duration::from_nanos(ns as u64),
    )
    .unwrap();
    for packet in 0..250u64 {
        late.wait_capacity().await.unwrap();
        late.samples(&clock, 10000 + packet * 441, vec![0.25; 882])
            .unwrap();
    }
    let Input::Audio(healthy) = inputs[1].clone() else {
        unreachable!()
    };
    feed(
        healthy,
        &start,
        audio::Settings {
            sample_rate: 48000,
            channels: 1,
        },
        3,
    )
    .await
    .unwrap();
    let report = take.close(Some(stop)).await.unwrap();
    assert!(!report.complete);
    assert!(report.coverage_verified);
    let visible = take.statuses();
    assert_eq!(visible[0].state, SourceState::Partial);
    assert_eq!(visible[1].state, SourceState::Saved);
    assert!(
        visible[0]
            .error
            .as_ref()
            .unwrap()
            .contains("Aufnahmezeitraum")
    );
}
async fn feed(
    input: audio::Input,
    start: &StartedTake,
    format: audio::Settings,
    seconds: u32,
) -> audio::Result<()> {
    let sample = (start.local_start_ms() * f64::from(format.sample_rate) / 1000.).ceil() as u64;
    let ns = (u128::from(sample) * 1_000_000_000).div_ceil(u128::from(format.sample_rate));
    let clock = audio::SampleClock::new(
        start,
        format,
        123456,
        start.prepared().origin() + Duration::from_nanos(ns as u64),
    )?;
    for block in 0..seconds * 100 {
        input.wait_capacity().await?;
        input.samples(
            &clock,
            123456 + u64::from(block) * u64::from(format.sample_rate / 100),
            vec![0.25; (format.sample_rate / 100) as usize * usize::from(format.channels)],
        )?;
    }
    Ok(())
}
#[tokio::test(flavor = "current_thread")]
async fn independent_rates_share_one_completion_and_late_input_cannot_reopen() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, plan, wire) = prepared_plan();
    let mut take = Take::prepare(
        archive.clone(),
        plan.clone(),
        "Synthetic audio".into(),
        specs(),
    )
    .await
    .unwrap();
    let (start, stop) = start_plan(&clock, &plan, wire);
    let inputs = take.inputs();
    take.start(start.clone()).unwrap();
    let mut tasks = Vec::new();
    for (input, track) in inputs.iter().cloned().zip(&take.tracks) {
        let Input::Audio(i) = input else {
            unreachable!()
        };
        let format = audio::Settings {
            sample_rate: track.sample_rate.unwrap(),
            channels: track.channels.unwrap(),
        };
        let start = start.clone();
        tasks.push(tokio::spawn(
            async move { feed(i, &start, format, 3).await },
        ));
    }
    let premature = Completion {
        format_version: 1,
        recording_id: take.recording.recording_id,
        participant_id: take.recording.participant_id,
        finished_at: "2026-11-03T12:00:00Z".into(),
        sources: vec![],
        issues: vec![],
        timing: None,
    };
    assert_eq!(
        archive.finish(&take.recording, &premature).err(),
        Some(OriginalError::Busy)
    );
    for task in tasks {
        task.await.unwrap().unwrap();
    }
    let report = take.close(Some(stop.clone())).await.unwrap();
    assert!(report.complete);
    assert_eq!(report.tracks.len(), 2);
    assert_eq!(report.segments.len(), 4);
    let again = take.close(Some(stop)).await.unwrap();
    assert_eq!(again.segments, report.segments);
    assert_eq!(take.start(start), Err(Error::State));
    drop(take);
    drop(archive);
    let reopened = Archive::open(root.path()).unwrap();
    assert!(
        reopened
            .scan(
                report.recording.recording_id,
                report.recording.participant_id
            )
            .unwrap()
            .complete
    );
}
#[tokio::test(flavor = "current_thread")]
async fn cancelled_close_waits_for_last_actual_owner_and_keeps_archive_locked() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, plan, wire) = prepared_plan();
    let mut take = Take::prepare(
        archive.clone(),
        plan.clone(),
        "Synthetic held source".into(),
        specs(),
    )
    .await
    .unwrap();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let failed = take.failed(1, Error::Thread);
    let held = audio::tests::held(
        &plan,
        audio::Settings {
            sample_rate: 48000,
            channels: 1,
        },
        failed,
        archive.clone(),
        gate.clone(),
    );
    let (_, state) = watch::channel(audio::Status {
        state: audio::State::Prepared,
        ..Default::default()
    });
    let old = std::mem::replace(&mut take.workers[1], Worker::Audio(held, state));
    drop(old);
    // Release the artificial worker even if a preceding assertion/feed fails;
    // this guard drops before Take and its mandatory blocking joins.
    struct Release(Arc<(Mutex<bool>, Condvar)>);
    impl Drop for Release {
        fn drop(&mut self) {
            *self.0.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
            self.0.1.notify_all();
        }
    }
    let _release = Release(gate.clone());
    let (start, stop) = start_plan(&clock, &plan, wire);
    // The fake held owner deliberately ignores controls; only its real join
    // releases its Archive reference. The original second WAV worker is joined.
    let Input::Audio(a) = take.inputs()[0].clone() else {
        unreachable!()
    };
    take.started = Some(start.clone());
    a.start(start.clone()).unwrap();
    feed(
        a,
        &start,
        audio::Settings {
            sample_rate: 44100,
            channels: 2,
        },
        3,
    )
    .await
    .unwrap();
    drop(archive);
    assert!(
        tokio::time::timeout(Duration::from_millis(10), take.close(Some(stop.clone())))
            .await
            .is_err()
    );
    assert!(matches!(
        Archive::open(root.path()),
        Err(OriginalError::Busy)
    ));
    let path = root
        .path()
        .join("local")
        .join(take.recording.recording_id.to_string())
        .join(take.recording.participant_id.to_string())
        .join("completion.json");
    assert!(!path.exists());
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    let report = take.close(Some(stop)).await.unwrap();
    assert!(!report.complete);
    assert_eq!(report.segments.len(), 2);
    drop(take);
    assert!(Archive::open(root.path()).is_ok());
}
#[tokio::test(flavor = "current_thread")]
async fn invalid_layout_is_rejected_before_creating_recordings() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (_, plan, _, _) = plans();
    assert_eq!(
        Take::prepare(archive.clone(), plan.clone(), "Synthetic".into(), vec![])
            .await
            .err(),
        Some(Error::Input)
    );
    assert_eq!(
        Take::prepare(
            archive.clone(),
            plan,
            "Synthetic".into(),
            vec![specs()[0].clone(); MAX_TRACKS + 1]
        )
        .await
        .err(),
        Some(Error::Input)
    );
    assert!(archive.catalog().unwrap().is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn preroll_is_trimmed_on_the_sample_boundary_without_padding_or_resampling() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, plan, wire) = prepared_plan();
    let format = audio::Settings {
        sample_rate: 48000,
        channels: 1,
    };
    let mut take = Take::prepare(
        archive.clone(),
        plan.clone(),
        "Synthetic preroll".into(),
        vec![TrackSpec::Audio {
            label: "Preroll".into(),
            settings: format,
        }],
    )
    .await
    .unwrap();
    let (start, _) = start_plan(&clock, &plan, wire);
    let Input::Audio(input) = take.inputs()[0].clone() else {
        unreachable!()
    };
    take.start(start.clone()).unwrap();
    let first = (start.local_start_ms() * 48000. / 1000.).ceil() as u64;
    let preroll = first - 48;
    let ns = (u128::from(preroll) * 1_000_000_000).div_ceil(48000);
    let sample_clock = audio::SampleClock::new(
        &start,
        format,
        5000,
        plan.origin() + Duration::from_nanos(ns as u64),
    )
    .unwrap();
    input
        .samples(
            &sample_clock,
            5000,
            (0..528).map(|n| n as f32 / 1024.).collect(),
        )
        .unwrap();
    let stop = start
        .stop(plan.recording_id(), start.server_start_ms() + 10., &clock)
        .unwrap();
    let report = take.close(Some(stop)).await.unwrap();
    assert!(report.complete);
    assert_eq!(report.segments.len(), 1);
    let s = &report.segments[0];
    assert_eq!(s.sample_start, Some(first));
    assert_eq!(s.sample_count, Some(480));
    let t = &report.tracks[0];
    let bytes = std::fs::read(
        root.path()
            .join("local")
            .join(report.recording.recording_id.to_string())
            .join(report.recording.participant_id.to_string())
            .join("tracks")
            .join(t.track_id.to_string())
            .join(t.epoch_id.to_string())
            .join(&s.file_name),
    )
    .unwrap();
    assert_eq!(bytes.len(), 56 + 480 * 4);
    for n in 0..480 {
        assert_eq!(
            f32::from_le_bytes(bytes[56 + n * 4..60 + n * 4].try_into().unwrap()),
            (n + 48) as f32 / 1024.
        );
    }
}
