//! Synthetic PCM edge, actual fixed SourcePlan/Recorder/Store/Archive.
use super::*;
use localtake_native_core::originals::{Archive, Kind, Report};
use std::time::{Duration, Instant};
pub(crate) fn audio(stop_ms: f64) -> Spec {
    Spec::Audio {
        #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
        device_id: None,
        label: "Synthetic independent microphone".into(),
        live_source: None,
        source: Arc::new(move |plan| {
            audio_source::Source::spawn(plan, move |control| {
                let format = audio_source::Format::parse(&[
                    3, 0, 1, 0, 128, 187, 0, 0, 0, 238, 2, 0, 4, 0, 32, 0, 0, 0,
                ])
                .unwrap();
                control.prepared(format)?;
                let Some(start) = control.wait_start() else {
                    return Ok(());
                };
                let at = start.take.prepared().origin()
                    + Duration::from_secs_f64(start.take.local_start_ms() / 1000.);
                if !control.wait_until(at) {
                    return Ok(());
                }
                control.running()?;
                let clock =
                    crate::audio_worker::SampleClock::new(&start.take, format.settings(), 0, at)
                        .unwrap();
                let end = (stop_ms * 48.).round() as u64;
                let count = end.checked_sub(clock.first_sample()).unwrap();
                let mut position = 0;
                while position < count {
                    if !control.wait_until(at + Duration::from_secs_f64(position as f64 / 48000.)) {
                        return Ok(());
                    }
                    let n = (count - position).min(480);
                    start
                        .samples
                        .samples(&clock, position, vec![0.125; n as usize])
                        .unwrap();
                    position += n;
                }
                control.wait_until(Instant::now() + Duration::from_secs(60));
                Ok(())
            })
        }),
    }
}
pub(crate) async fn record(
    plan: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    specs: Vec<Spec>,
    changes: watch::Receiver<Arc<Vec<Spec>>>,
) -> Report {
    let mut sources = SourcePlan::new(specs, Some(changes)).unwrap();
    let specs = sources.pin().unwrap();
    assert_eq!(specs.len(), 1);
    assert!(matches!(&specs[0], Spec::Audio { .. }));
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let mut take = Take::default();
    take.begin(plan.clone(), Quality::P720, &specs, None).unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while take.tracks().unwrap().is_none() {
            changed(&mut take.slots).await;
        }
    })
    .await
    .unwrap();
    let worker = media_take::Take::prepare(
        archive.clone(),
        plan.clone(),
        "Synthetic audio with independent Screen Live".into(),
        take.tracks().unwrap().unwrap(),
    )
    .await
    .unwrap();
    take.attach(worker, &Default::default(), &Default::default())
        .unwrap();
    assert!(take.prepared());
    take.start(start).unwrap();
    tokio::time::sleep_until(
        (plan.origin() + Duration::from_secs_f64(stop.local_stop_ms() / 1000.)).into(),
    )
    .await;
    let (updates, _) = watch::channel(RecorderSnapshot::default());
    take.finish(&updates, Some(stop), String::new(), true).await;
    assert_eq!(updates.borrow().phase, Phase::Finished);
    let report = archive
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    assert!(report.complete, "{:?}", report.issues);
    assert_eq!(report.tracks.len(), 1);
    assert_eq!(report.tracks[0].kind, Kind::Audio);
    assert!(!report.segments.is_empty());
    drop(take);
    drop(archive);
    let reopened = Archive::open(root.path()).unwrap();
    let checked = reopened
        .scan(plan.recording_id(), plan.participant_id())
        .unwrap();
    assert!(checked.complete);
    checked
}
