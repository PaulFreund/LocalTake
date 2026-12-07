use super::*;
use crate::{
    video_source::macos::managed_test_source::{self as source, Probe},
    video_worker,
};
use localtake_native_core::originals::{Archive, Completion, Recording, Report};
use std::{fs, path::PathBuf, sync::atomic::Ordering, time::Duration};

#[cfg(any(windows, target_os = "macos"))]
#[path = "macos_camera_tests/devices.rs"]
mod devices;

async fn until(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(4), async {
        while !ready() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
struct Fixture {
    // The recorder and writers must retire before temporary fixture storage.
    take: Take,
    probe: Arc<Probe>,
    codec: video_worker::codec::Synthetic,
    plan: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    recording: Recording,
    root: tempfile::TempDir,
    archive: Option<Arc<Archive>>,
    updates: watch::Sender<RecorderSnapshot>,
}
impl Fixture {
    async fn prepared(codec: video_worker::codec::Synthetic, mute: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let (plan, start, stop) = video_source::macos::original_tests::plans(600);
        let probe = Arc::new(Probe::default());
        let spec = Spec::MacCamera {
            device_id: None,
            live_source: None,
            source: probe.factory(),
            settings: source::settings,
            label: "Kamera 1".into(),
            codec: Some(codec.clone()),
        }
        .with_original_mute(Arc::new(std::sync::atomic::AtomicBool::new(mute)));
        let mut take = Take::default();
        take.begin(plan.clone(), Quality::P720, &[spec], None).unwrap();
        let tracks = take.tracks().unwrap().unwrap();
        assert!(matches!(
            &tracks[0],
            media_take::TrackSpec::MacCamera { .. }
        ));
        let worker = media_take::Take::prepare(
            archive.clone(),
            plan.clone(),
            "Synthetic managed camera".into(),
            tracks,
        )
        .await
        .unwrap();
        let recording = worker.recording.clone();
        assert_eq!(worker.tracks[0].clock, plan.clock().original());
        assert_eq!(
            worker.tracks[0].settings["nativeMacCameraInput"],
            video_worker::macos_camera::MARKER
        );
        take.attach(worker, &Default::default(), &Default::default())
            .unwrap();
        until(|| take.prepared()).await;
        assert_eq!(probe.starts.load(Ordering::Acquire), 0);
        assert_eq!(codec.trace.lock().unwrap().created, 1);
        assert_eq!(codec.trace.lock().unwrap().primed, 1);
        assert_eq!(codec.trace.lock().unwrap().finished, 0);
        let (updates, _) = watch::channel(RecorderSnapshot::default());
        Self {
            take,
            probe,
            codec,
            plan,
            start,
            stop,
            recording,
            root,
            archive: Some(archive),
            updates,
        }
    }
    fn base(&self) -> PathBuf {
        self.root
            .path()
            .join("local")
            .join(self.recording.recording_id.to_string())
            .join(self.recording.participant_id.to_string())
    }
    async fn start(&mut self) {
        self.take.start(self.start.clone()).unwrap();
        until(|| self.probe.running()).await;
        assert_eq!(self.probe.starts.load(Ordering::Acquire), 1);
    }
    async fn frames(&self, count: u64) -> Vec<video_worker::macos_camera::Origin> {
        let start = (self.start.local_start_ms() * 1000.).round() as u64;
        let mut facts = Vec::new();
        for n in 0..count {
            let at = start + n * 1_000_000 / 30;
            tokio::time::sleep_until((self.plan.origin() + Duration::from_micros(at)).into()).await;
            facts.push(self.probe.sample(&self.plan, at, n));
            // One-frame source lookahead and one-frame test-codec latency.
            until(|| self.codec.trace.lock().unwrap().pixels.len() >= n as usize).await;
        }
        facts
    }
    async fn finish(&mut self) -> Report {
        self.take
            .finish(&self.updates, Some(self.stop.clone()), String::new(), true)
            .await;
        assert_eq!(self.updates.borrow().phase, Phase::Finished);
        assert_eq!(self.probe.stops.load(Ordering::Acquire), 1);
        assert_eq!(self.probe.drains.load(Ordering::Acquire), 1);
        assert_eq!(self.probe.disposed.load(Ordering::Acquire), 1);
        let trace = self.codec.trace.lock().unwrap();
        assert_eq!(trace.finished, 1);
        assert_eq!(trace.dropped, 1);
        drop(trace);
        self.archive
            .as_ref()
            .unwrap()
            .scan(self.recording.recording_id, self.recording.participant_id)
            .unwrap()
    }
    fn completion(&self) -> Completion {
        serde_json::from_slice(&fs::read(self.base().join("completion.json")).unwrap()).unwrap()
    }
    fn reopen(&mut self) -> Report {
        assert!(self.take.worker.is_none());
        drop(self.archive.take());
        let reopened = Arc::new(Archive::open(self.root.path()).unwrap());
        let report = reopened
            .scan(self.recording.recording_id, self.recording.participant_id)
            .unwrap();
        self.archive = Some(reopened);
        report
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.probe.release_stop();
    }
}

// Read only this fixture's flat MP4 mdat, then its length-delimited AVC NALs.
// The productive exporter independently validates its bounded MP4 index/proofs.
fn media(bytes: &[u8]) -> Vec<u8> {
    let mut at = 0;
    let mut found = None;
    while at < bytes.len() {
        let n = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        assert!(n >= 8 && at + n <= bytes.len());
        if &bytes[at + 4..at + 8] == b"mdat" {
            assert!(found.replace(bytes[at + 8..at + n].to_vec()).is_none());
        }
        at += n;
    }
    let data = found.unwrap();
    // mp4 0.14's own writer reserves a WideBox inside the small mdat.
    assert_eq!(&data[..8], &[0, 0, 0, 8, b'w', b'i', b'd', b'e']);
    data[8..].to_vec()
}
fn payload(nal: &[u8]) -> Vec<u8> {
    assert_eq!(nal[0], 6);
    let mut rbsp = Vec::new();
    let mut zeroes = 0;
    for &b in &nal[1..] {
        if zeroes >= 2 && b == 3 {
            zeroes = 0;
            continue;
        }
        rbsp.push(b);
        zeroes = if b == 0 { zeroes + 1 } else { 0 };
    }
    assert_eq!(&rbsp[..2], &[5, 157]);
    assert_eq!(rbsp.last(), Some(&0x80));
    rbsp[2..rbsp.len() - 1].to_vec()
}
fn expected(origin: video_worker::macos_camera::Origin, duration: u32) -> Vec<u8> {
    let mut b = video_worker::macos_camera::UUID.to_vec();
    b.push(1);
    let r = origin.stamp.relation();
    for t in [
        origin.stamp.source(),
        origin.duration,
        r.source_anchor,
        r.host_anchor,
    ] {
        b.extend(t.value.to_be_bytes());
        b.extend(t.scale.to_be_bytes());
        b.extend(t.flags.to_be_bytes());
        b.extend(t.epoch.to_be_bytes());
    }
    b.extend(r.rate.to_bits().to_be_bytes());
    let (low, high) = origin.stamp.local_bounds_ns();
    b.extend(low.to_be_bytes());
    b.extend(high.to_be_bytes());
    b.extend(origin.sequence.to_be_bytes());
    b.extend(origin.at_us().to_be_bytes());
    b.extend(duration.to_be_bytes());
    b
}
fn originals_and_export(
    f: &mut Fixture,
    report: &Report,
    facts: &[video_worker::macos_camera::Origin],
    muted: bool,
) {
    let mut source_bytes = Vec::new();
    for segment in &report.segments {
        let track = report
            .tracks
            .iter()
            .find(|t| t.track_id == segment.track_id)
            .unwrap();
        let path = f
            .base()
            .join("tracks")
            .join(track.track_id.to_string())
            .join(track.epoch_id.to_string())
            .join(&segment.file_name);
        source_bytes.extend(media(&fs::read(path).unwrap()));
    }
    let mut remaining = source_bytes.as_slice();
    for (n, fact) in facts.iter().enumerate() {
        let length = u32::from_be_bytes(remaining[..4].try_into().unwrap()) as usize;
        let duration = facts
            .get(n + 1)
            .map(|next| (next.at_us() - fact.at_us()) as u32)
            .unwrap_or_else(|| fact.tail_us().unwrap());
        assert_eq!(
            payload(&remaining[4..4 + length]),
            expected(*fact, duration)
        );
        remaining = &remaining[4 + length..];
        assert_eq!(
            &remaining[..7],
            &[
                0,
                0,
                0,
                3,
                0x65,
                if muted { 16 } else { 40 + n as u8 },
                0x80
            ]
        );
        remaining = &remaining[7..];
    }
    assert!(remaining.is_empty());
    let dest = tempfile::tempdir().unwrap();
    let output = f
        .archive
        .as_ref()
        .unwrap()
        .export_video(
            f.recording.recording_id,
            f.recording.participant_id,
            dest.path(),
            &Default::default(),
            |_| {},
        )
        .unwrap();
    assert_eq!(output.timeline.source_complete, report.complete);
    assert_eq!(
        output
            .timeline
            .outputs
            .iter()
            .map(|o| o.frame_count as usize)
            .sum::<usize>(),
        facts.len()
    );
    assert_eq!(
        output.timeline.tracks[0].settings,
        report.tracks[0].settings
    );
    assert_eq!(output.timeline.tracks[0].clock, report.tracks[0].clock);
    let exported: Vec<_> = output
        .timeline
        .outputs
        .iter()
        .flat_map(|o| media(&fs::read(output.directory.join(&o.file)).unwrap()))
        .collect();
    assert_eq!(exported, source_bytes);
    assert_eq!(f.reopen().complete, report.complete);
}

#[tokio::test(flavor = "current_thread")]
async fn explicit_managed_route_saves_ordered_provenance_and_exports_exact_access_units() {
    let mut f = Fixture::prepared(Default::default(), false).await;
    f.start().await;
    let facts = f.frames(30).await;
    let report = f.finish().await;
    assert!(
        report.complete && report.coverage_verified,
        "{:?}",
        report.issues
    );
    assert_eq!(
        f.updates.borrow().status.as_ref().unwrap().state,
        SourceState::Saved
    );
    assert!(f.completion().timing.is_some());
    assert_eq!(f.completion().sources[0].state, SourceState::Saved);
    assert_eq!(f.codec.trace.lock().unwrap().pixels.len(), 30);
    let metadata = fs::read_to_string(f.base().join("recording.json")).unwrap();
    assert!(!metadata.contains("private-synthetic-camera-identifier"));
    originals_and_export(&mut f, &report, &facts, false);
}

#[tokio::test(flavor = "current_thread")]
async fn sdk_loss_keeps_only_the_admitted_prefix_partial_through_reopen_and_export() {
    let mut f = Fixture::prepared(Default::default(), false).await;
    f.start().await;
    let facts = f.frames(4).await;
    until(|| f.codec.trace.lock().unwrap().pixels.len() == 3).await;
    f.probe.lose();
    until(|| f.take.slots[0].provider.as_ref().unwrap().ended().is_some()).await;
    let report = f.finish().await;
    assert!(!report.complete);
    assert_eq!(f.completion().sources[0].state, SourceState::Partial);
    assert!(f.completion().sources[0].error.is_some());
    // The already accepted source lookahead also drains before its fault.
    assert_eq!(f.codec.trace.lock().unwrap().pixels.len(), 4);
    originals_and_export(&mut f, &report, &facts, false);
}

#[tokio::test(flavor = "current_thread")]
async fn codec_push_failure_retires_source_and_cannot_publish_a_successful_take() {
    let codec = video_worker::codec::Synthetic {
        fail_after: Some(2),
        ..Default::default()
    };
    let mut f = Fixture::prepared(codec, false).await;
    f.start().await;
    let facts = f.frames(3).await;
    // A fourth source sample emits the third pending image to the failing codec.
    let at = facts[2].at_us() + 33333;
    tokio::time::sleep_until((f.plan.origin() + Duration::from_micros(at)).into()).await;
    f.probe.sample(&f.plan, at, 3);
    until(|| f.take.slots[0].writer.as_ref().unwrap().ended().is_some()).await;
    // The room loop retires the slot on this writer event before finishing.
    let reason = f.take.slots[0].writer.as_ref().unwrap().ended().unwrap();
    f.take.retire(0, reason);
    let report = f.finish().await;
    assert!(!report.complete);
    assert_eq!(f.completion().sources[0].state, SourceState::Partial);
    assert!(
        f.completion().sources[0]
            .error
            .as_ref()
            .unwrap()
            .contains("Synthetic push")
    );
    originals_and_export(&mut f, &report, &facts[..2], false);
}

#[tokio::test(flavor = "current_thread")]
async fn codec_unwind_keeps_the_first_admitted_picture_time() {
    let codec = video_worker::codec::Synthetic {
        panic_after: Some(2),
        ..Default::default()
    };
    let mut f = Fixture::prepared(codec, false).await;
    let mut writer = f.take.worker.as_ref().unwrap().video_updates(0).unwrap();
    f.start().await;
    let facts = f.frames(3).await;
    let at = facts[2].at_us() + 33333;
    tokio::time::sleep_until((f.plan.origin() + Duration::from_micros(at)).into()).await;
    f.probe.sample(&f.plan, at, 3);
    tokio::time::timeout(Duration::from_secs(5), async {
        while writer.changed().await.is_ok() {}
    })
    .await
    .unwrap();
    assert_eq!(writer.borrow().first_frame_us, Some(facts[0].at_us()));
    f.take
        .finish(&f.updates, Some(f.stop.clone()), String::new(), true)
        .await;
    let report = f.reopen();
    assert!(!report.complete);
    assert_eq!(report.segments.len(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn codec_finish_failure_remains_partial_despite_full_coverage_and_common_stop() {
    let codec = video_worker::codec::Synthetic {
        finish_error: true,
        ..Default::default()
    };
    let mut f = Fixture::prepared(codec, false).await;
    f.start().await;
    let facts = f.frames(30).await;
    let report = f.finish().await;
    assert!(!report.complete && report.coverage_verified);
    assert_eq!(f.completion().sources[0].state, SourceState::Partial);
    assert!(
        f.completion().sources[0]
            .error
            .as_ref()
            .unwrap()
            .contains("Synthetic finish")
    );
    originals_and_export(&mut f, &report, &facts, false);
}

#[tokio::test(flavor = "current_thread")]
async fn cancelled_finish_keeps_source_join_and_writer_barrier_before_completion() {
    let mut f = Fixture::prepared(Default::default(), false).await;
    f.start().await;
    let facts = f.frames(30).await;
    f.probe.hold_stop();
    let end = f
        .take
        .finish(&f.updates, Some(f.stop.clone()), String::new(), true);
    assert!(
        tokio::time::timeout(Duration::from_millis(40), end)
            .await
            .is_err()
    );
    assert_eq!(f.updates.borrow().phase, Phase::Finalizing);
    assert_eq!(f.probe.stops.load(Ordering::Acquire), 1);
    assert_eq!(f.probe.drains.load(Ordering::Acquire), 0);
    assert_eq!(f.codec.trace.lock().unwrap().finished, 0);
    assert!(!f.base().join("completion.json").exists());
    let destination = tempfile::tempdir().unwrap();
    assert!(matches!(
        f.archive.as_ref().unwrap().export_video(
            f.recording.recording_id,
            f.recording.participant_id,
            destination.path(),
            &Default::default(),
            |_| {},
        ),
        Err(localtake_native_core::originals::OriginalError::Busy)
    ));
    f.probe.release_stop();
    let report = f.finish().await;
    assert!(report.complete);
    originals_and_export(&mut f, &report, &facts, false);
}

#[tokio::test(flavor = "current_thread")]
async fn prepared_drop_joins_without_sdk_start_and_records_failed_empty_originals() {
    let mut f = Fixture::prepared(Default::default(), false).await;
    let take = std::mem::take(&mut f.take);
    drop(take);
    assert_eq!(f.probe.starts.load(Ordering::Acquire), 0);
    assert_eq!(f.probe.stops.load(Ordering::Acquire), 1);
    assert_eq!(f.probe.drains.load(Ordering::Acquire), 1);
    assert_eq!(f.probe.disposed.load(Ordering::Acquire), 1);
    assert_eq!(f.codec.trace.lock().unwrap().dropped, 1);
    assert!(!f.reopen().complete);
    assert!(f.reopen().segments.is_empty());
    assert_eq!(f.completion().sources[0].state, SourceState::Failed);
}

#[tokio::test(flavor = "current_thread")]
async fn original_mute_is_explicit_in_status_and_preserves_camera_provenance() {
    let mut f = Fixture::prepared(Default::default(), true).await;
    f.start().await;
    let facts = f.frames(30).await;
    let report = f.finish().await;
    assert!(report.complete);
    assert!(
        f.codec
            .trace
            .lock()
            .unwrap()
            .pixels
            .iter()
            .all(|b| *b == 16)
    );
    assert!(
        f.completion().sources[0]
            .warning
            .as_ref()
            .unwrap()
            .contains("30")
    );
    originals_and_export(&mut f, &report, &facts, true);
}

#[tokio::test(flavor = "current_thread")]
async fn mismatched_plan_is_rejected_before_any_sdk_start() {
    let mut f = Fixture::prepared(Default::default(), false).await;
    let (_, foreign, _) = video_source::macos::original_tests::plans(600);
    assert!(f.take.start(foreign).is_err());
    assert_eq!(f.probe.starts.load(Ordering::Acquire), 0);
    drop(std::mem::take(&mut f.take));
    assert_eq!(f.probe.disposed.load(Ordering::Acquire), 1);
    assert_eq!(f.codec.trace.lock().unwrap().dropped, 1);
    assert!(!f.reopen().complete);
}

#[test]
fn ordinary_video_metadata_cannot_select_the_private_marked_worker_by_label() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (plan, _, _) = video_source::macos::original_tests::plans(600);
    let spec = video_worker::Spec {
        participant_name: "Synthetic".into(),
        label: "Kamera 1".into(),
        settings: source::settings(Quality::P720),
    };
    let (recording, track) = video_worker::metadata(&plan, &spec);
    let codec = video_worker::codec::Synthetic::default();
    let result = video_worker::Worker::spawn_synthetic_macos_camera_track(
        archive,
        plan,
        spec,
        video_worker::Binding { recording, track },
        codec.clone(),
    );
    assert!(matches!(result, Err(video_worker::Error::Input)));
    assert_eq!(codec.trace.lock().unwrap().created, 0);
}
