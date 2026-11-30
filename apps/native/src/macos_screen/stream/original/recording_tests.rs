//! Synthetic typed ingress through the actual joined video/store/archive owners.
//! The independent SPS fixture has structural VCL, not decodable H.264.
#[path = "recording_tests/static_tests.rs"]
mod static_tests;
#[path = "recording_tests/uhd_tests.rs"]
mod uhd_tests;
use super::*;
use crate::video_encoder::macos::screen::session_fixture::Factory;
use crate::video_worker::{
    self as worker, Binding, Input, Spec, State, Status, Worker, macos_screen,
};
use localtake_native_core::{
    PreparedTake, StartedTake, StoppedTake,
    originals::{Archive, CaptureWindow, Completion, Kind, Recording, Report, SourceState, Track},
};

fn wait(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < end, "synthetic screen writer deadline");
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn fixture(plan: &PreparedTake, s: Settings, revision: u64) -> (Arc<Shared>, Originals) {
    let shared = Shared::timed_at(
        99,
        Plan {
            width: s.width as usize,
            height: s.height as usize,
            fps: s.rate_num,
            cursor: true,
        },
        plan.origin(),
    );
    let originals = Reader(shared.clone())
        .originals_for(plan, s, OriginalConsent::granted(revision, true).unwrap())
        .unwrap();
    start(&shared);
    (shared, originals)
}
fn emit(shared: &Arc<Shared>, plan: &PreparedTake, at: u64, index: u64) {
    let before = plan.origin() + Duration::from_micros(at);
    let raw = time(9_007_199_254_740_993 + index as i64, 1000);
    let stamp = clock::project(
        plan.origin(),
        raw,
        Observation {
            status: 0,
            before,
            host: time(100_000_000 + at as i64, 1_000_000),
            after: before + Duration::from_nanos(100),
            relation: Relation {
                rate: 1.,
                source_anchor: raw,
                host_anchor: time(100_000_000 + at as i64, 1_000_000),
            },
            checked: before + Duration::from_nanos(100),
        },
    )
    .unwrap();
    let meta = Meta {
        pts: raw,
        duration: Time {
            value: -9,
            scale: 0,
            flags: 16,
            epoch: 8,
        },
        display_time: Some(9_007_199_254_740_993 + index),
        color: RawColor::Srgb,
    };
    assert_eq!(
        shared.pool.fill_timed(meta, stamp, |bytes| {
            for p in bytes.chunks_exact_mut(4) {
                p.copy_from_slice(&[10 + index as u8, 20, 30, 255]);
            }
            Ok(())
        }),
        Ok(true)
    );
}
struct Harness {
    // Join owners before dropping the archive and temporary directory.
    worker: Worker,
    input: Input,
    status: tokio::sync::watch::Receiver<Status>,
    archive: Arc<Archive>,
    root: tempfile::TempDir,
    plan: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
    recording: Recording,
    track: Track,
    factory: Factory,
}
impl Harness {
    fn new(s: Settings) -> Self {
        Self::with_span(s, 1000)
    }
    fn with_span(s: Settings, span: u64) -> Self {
        let (plan, start, stop) =
            crate::video_source::macos::original_tests::plans_with_span(1000, span);
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let spec = Spec {
            participant_name: "Synthetic".into(),
            label: "Synthetic Mac screen".into(),
            settings: s,
        };
        let (recording, track) = macos_screen::metadata(&plan, &spec, 7).unwrap();
        let factory = Factory::new(s);
        let (worker, input, status) = Worker::spawn_test_macos_screen_track(
            archive.clone(),
            plan.clone(),
            spec,
            Binding {
                recording: recording.clone(),
                track: track.clone(),
            },
            7,
            factory.clone(),
        )
        .unwrap();
        wait(|| status.borrow().state == State::Prepared);
        Self {
            worker,
            input,
            status,
            archive,
            root,
            plan,
            start,
            stop,
            recording,
            track,
            factory,
        }
    }
    fn source(&self, s: Settings) -> macos_screen::Source {
        let source = self
            .input
            .bind_macos_screen_source(&self.plan, s, 7)
            .unwrap();
        self.input.start(self.start.clone()).unwrap();
        source
    }
    fn first(&self) -> u64 {
        (self.start.local_start_ms() * 1000.).round() as u64
    }
    fn end(&self) -> u64 {
        (self.stop.local_stop_ms() * 1000.).round() as u64
    }
    fn finish(&mut self, saved: bool, frames: u64) -> Report {
        let out = self.worker.close_blocking().unwrap();
        assert_eq!(
            out.status.state,
            if saved { State::Saved } else { State::Partial }
        );
        assert_eq!(out.status.frames, frames);
        assert!(
            out.report.is_none(),
            "managed worker cannot publish the owner's completion"
        );
        let source = out.source.unwrap();
        assert_eq!(source.kind, Kind::Screen);
        assert_eq!(
            source.state,
            if saved {
                SourceState::Saved
            } else {
                SourceState::Partial
            }
        );
        assert!(source.warning.is_none());
        assert_eq!(self.factory.drops(), 1);
        let threads = self.factory.threads();
        assert!(
            threads
                .iter()
                .all(|t| *t == threads[0] && *t != std::thread::current().id())
        );
        let report = self
            .archive
            .finish(
                &self.recording,
                &Completion {
                    format_version: 1,
                    recording_id: self.recording.recording_id,
                    participant_id: self.recording.participant_id,
                    finished_at: "2026-11-09T12:00:00.000Z".into(),
                    sources: vec![source],
                    issues: out
                        .status
                        .error
                        .map(|e| vec![e.to_string()])
                        .unwrap_or_default(),
                    timing: Some(CaptureWindow {
                        start_ms: self.start.local_start_ms(),
                        stop_ms: self.stop.local_stop_ms(),
                    }),
                },
            )
            .unwrap();
        assert_eq!(report.complete, saved, "{:?}", report.issues);
        assert_eq!(report.tracks[0].kind, Kind::Screen);
        report
    }
    fn segment_bytes(&self, report: &Report) -> Vec<u8> {
        let base = self
            .root
            .path()
            .join("local")
            .join(self.recording.recording_id.to_string())
            .join(self.recording.participant_id.to_string())
            .join("tracks")
            .join(self.track.track_id.to_string())
            .join(self.track.epoch_id.to_string());
        report
            .segments
            .iter()
            .flat_map(|s| std::fs::read(base.join(&s.file_name)).unwrap())
            .collect()
    }
}
#[track_caller]
fn send(
    shared: &Arc<Shared>,
    originals: &mut Originals,
    plan: &PreparedTake,
    source: &mut macos_screen::Source,
    at: u64,
    index: u64,
    duration: u32,
) {
    emit(shared, plan, at, index);
    let f = originals.take().unwrap().unwrap();
    source.frame(&f, duration).unwrap_or_else(|error| {
        panic!(
            "synthetic writer frame: at={at}, index={index}, duration={duration}, presentation={}, sequence={}: {error:?}",
            f.info().presentation_us(), f.info().sequence()
        )
    });
}
fn payloads(mp4: &[u8]) -> Vec<Vec<u8>> {
    // Read top-level ISO box sizes, then the AVC lengths inside each mdat.
    let mut result = Vec::new();
    let mut at = 0;
    while at < mp4.len() {
        let len = u32::from_be_bytes(mp4[at..at + 4].try_into().unwrap()) as usize;
        assert!(len >= 8 && at + len <= mp4.len());
        if &mp4[at + 4..at + 8] == b"mdat" {
            let mut n = at + 8;
            // mp4 0.14 reserves an eight-byte wide header inside mdat.
            assert_eq!(&mp4[n..n + 8], &[0, 0, 0, 8, b'w', b'i', b'd', b'e']);
            n += 8;
            while n < at + len {
                let size = u32::from_be_bytes(mp4[n..n + 4].try_into().unwrap()) as usize;
                assert!(size > 0 && n + 4 + size <= at + len);
                if mp4[n + 4] & 31 == 6 {
                    let mut rbsp = Vec::new();
                    let mut zeros = 0;
                    for &v in &mp4[n + 5..n + 4 + size] {
                        if zeros >= 2 && v == 3 {
                            zeros = 0;
                            continue;
                        }
                        rbsp.push(v);
                        zeros = if v == 0 { zeros + 1 } else { 0 };
                    }
                    if rbsp.len() == 192
                        && rbsp[..2] == [5, 189]
                        && rbsp[2..18] == macos_screen::UUID
                    {
                        assert_eq!(rbsp[191], 0x80);
                        result.push(rbsp[2..191].to_vec());
                    }
                }
                n += 4 + size;
            }
        }
        at += len;
    }
    result
}
#[test]
fn original_copy_requires_take_and_the_exact_room_origin_before_admission() {
    let (plan, _, _) = crate::video_source::macos::original_tests::plans(1000);
    let shared = shared();
    assert!(matches!(
        Reader(shared.clone()).originals_for(
            &plan,
            settings(),
            OriginalConsent::granted(7, true).unwrap()
        ),
        Err(Error::Time)
    ));
    assert!(!shared.pool.ordered());
    let mut unbound = original(&shared);
    start(&shared);
    push(&shared, 0).unwrap();
    assert!(OriginalCopy::new(&unbound.take().unwrap().unwrap()).is_err());
    let (shared, mut originals) = fixture(&plan, settings(), 7);
    emit(&shared, &plan, 1_000_000, 0);
    let copy = OriginalCopy::new(&originals.take().unwrap().unwrap()).unwrap();
    drop(originals);
    drop(shared);
    assert_eq!(copy.take(), plan.token());
    assert_eq!(copy.origin(), plan.origin());
    assert_eq!(copy.revision(), 7);
    assert_eq!(copy.bytes().len(), 384);
    assert_eq!(copy.info().meta().display_time, Some(9_007_199_254_740_993));
    assert!(copy.plan().cursor);
}
#[test]
fn original_writer_saves_vfr_screen_and_exact_raw_facts_then_reopens_hashed_archive() {
    let mut h = Harness::new(settings());
    let mut source = h.source(settings());
    let (shared, mut originals) = fixture(&h.plan, settings(), 7);
    let first = h.first();
    let durations = [333_333, 333_333, (h.end() - first - 666_666) as u32];
    let mut at = first;
    for (i, d) in durations.into_iter().enumerate() {
        send(
            &shared,
            &mut originals,
            &h.plan,
            &mut source,
            at,
            i as u64,
            d,
        );
        at += u64::from(d);
    }
    source.source_done();
    h.input.stop(h.stop.clone()).unwrap();
    let report = h.finish(true, 3);
    let bytes = h.segment_bytes(&report);
    let payloads = payloads(&bytes);
    assert_eq!(payloads.len(), 3);
    for (i, b) in payloads.iter().enumerate() {
        assert_eq!(b[16], 2);
        assert_eq!(
            i64::from_be_bytes(b[17..25].try_into().unwrap()),
            9_007_199_254_740_993 + i as i64
        );
        assert_eq!(i32::from_be_bytes(b[25..29].try_into().unwrap()), 1000);
        assert_eq!(i64::from_be_bytes(b[41..49].try_into().unwrap()), -9);
        assert_eq!(i32::from_be_bytes(b[49..53].try_into().unwrap()), 0);
        assert_eq!(u32::from_be_bytes(b[53..57].try_into().unwrap()), 16);
        assert_eq!(i64::from_be_bytes(b[57..65].try_into().unwrap()), 8);
        let at = first + i as u64 * 333_333;
        assert_eq!(
            u64::from_be_bytes(b[121..129].try_into().unwrap()),
            at * 1000
        );
        assert_eq!(
            u64::from_be_bytes(b[129..137].try_into().unwrap()),
            at * 1000 + 100
        );
        assert_eq!(
            u64::from_be_bytes(b[137..145].try_into().unwrap()),
            i as u64 + 1
        );
        assert_eq!(b[145], 1);
        assert_eq!(
            u64::from_be_bytes(b[146..154].try_into().unwrap()),
            9_007_199_254_740_993 + i as u64
        );
        assert_eq!(u64::from_be_bytes(b[154..162].try_into().unwrap()), 7);
        assert_eq!(u64::from_be_bytes(b[162..170].try_into().unwrap()), at);
        assert_eq!(
            u32::from_be_bytes(b[170..174].try_into().unwrap()),
            durations[i]
        );
        assert_eq!(&b[174..], &[0, 0, 0, 16, 0, 0, 0, 16, 0, 0, 0, 30, 1, 1, 0]);
    }
    let inputs = h.factory.inputs();
    assert_eq!(inputs.len(), 4); // prime, then three originals
    for (i, d) in durations.into_iter().enumerate() {
        assert_eq!(inputs[i + 1].0.timestamp_us, first + i as u64 * 333_333);
        assert_eq!(inputs[i + 1].0.duration_us, d);
        assert_eq!(inputs[i + 1].2.len(), 384);
    }
    let Harness {
        worker,
        archive,
        root,
        recording,
        ..
    } = h;
    drop(worker);
    drop(archive);
    let reopened = Archive::open(root.path()).unwrap();
    let again = reopened
        .scan(recording.recording_id, recording.participant_id)
        .unwrap();
    assert!(again.complete);
    assert_eq!(again.segments, report.segments);
}
#[test]
fn writer_requires_unique_correct_profile_revision_and_rejects_original_mask() {
    let h = Harness::new(settings());
    assert!(h.input.start(h.start.clone()).is_err());
    let mut wrong = settings();
    wrong.bitrate += 1;
    assert!(h.input.bind_macos_screen_source(&h.plan, wrong, 7).is_err());
    assert!(
        h.input
            .bind_macos_screen_source(&h.plan, settings(), 8)
            .is_err()
    );
    assert!(
        h.input
            .bind_original_mute(Arc::new(std::sync::atomic::AtomicBool::new(false)))
            .is_err()
    );
    let source = h
        .input
        .bind_macos_screen_source(&h.plan, settings(), 7)
        .unwrap();
    assert!(
        h.input
            .bind_macos_screen_source(&h.plan, settings(), 7)
            .is_err()
    );
    source.source_done();
}
#[test]
fn raw_bytes_cannot_enter_typed_screen_writer() {
    let h = Harness::new(settings());
    let source = h.source(settings());
    assert_eq!(
        h.input.frame(
            h.plan.origin() + Duration::from_micros(h.first()),
            33333,
            vec![0; 384]
        ),
        Err(worker::Error::Input)
    );
    source.source_done();
}
#[test]
fn foreign_take_cannot_extend_a_saved_prefix() {
    let mut h = Harness::new(settings());
    let mut source = h.source(settings());
    let (shared, mut originals) = fixture(&h.plan, settings(), 7);
    send(
        &shared,
        &mut originals,
        &h.plan,
        &mut source,
        h.first(),
        0,
        33333,
    );
    let (foreign, _, _) = crate::video_source::macos::original_tests::plans(1000);
    let (other, mut original) = fixture(&foreign, settings(), 7);
    emit(&other, &foreign, h.first() + 33333, 1);
    assert_eq!(
        source.frame(&original.take().unwrap().unwrap(), 33333),
        Err(worker::Error::Input)
    );
    source.source_done();
    h.finish(false, 1);
}
#[test]
fn duplicate_original_cannot_be_written_twice() {
    let mut h = Harness::new(settings());
    let mut source = h.source(settings());
    let (shared, mut originals) = fixture(&h.plan, settings(), 7);
    emit(&shared, &h.plan, h.first(), 0);
    let frame = originals.take().unwrap().unwrap();
    source.frame(&frame, 33333).unwrap();
    assert_eq!(source.frame(&frame, 33333), Err(worker::Error::Input));
    source.source_done();
    h.finish(false, 1);
}
#[test]
fn skipped_ordinal_and_a_different_capture_pool_cannot_extend_a_prefix() {
    for different_pool in [false, true] {
        let mut h = Harness::new(settings());
        let mut source = h.source(settings());
        let (shared, mut originals) = fixture(&h.plan, settings(), 7);
        send(
            &shared,
            &mut originals,
            &h.plan,
            &mut source,
            h.first(),
            0,
            33333,
        );
        if different_pool {
            let (other, mut other_originals) = fixture(&h.plan, settings(), 7);
            emit(&other, &h.plan, h.first(), 0);
            drop(other_originals.take().unwrap().unwrap());
            emit(&other, &h.plan, h.first() + 33333, 1);
            assert_eq!(
                source.frame(&other_originals.take().unwrap().unwrap(), 33333),
                Err(worker::Error::Input)
            );
        } else {
            emit(&shared, &h.plan, h.first() + 33333, 1);
            drop(originals.take().unwrap().unwrap());
            emit(&shared, &h.plan, h.first() + 66666, 2);
            assert_eq!(
                source.frame(&originals.take().unwrap().unwrap(), 33333),
                Err(worker::Error::Input)
            );
        }
        source.source_done();
        h.finish(false, 1);
    }
}
#[test]
fn explicit_presentation_hole_preserves_only_the_contiguous_prefix() {
    let mut h = Harness::new(settings());
    let mut source = h.source(settings());
    let (shared, mut originals) = fixture(&h.plan, settings(), 7);
    send(
        &shared,
        &mut originals,
        &h.plan,
        &mut source,
        h.first(),
        0,
        33333,
    );
    // This negative case requires a real encoded prefix. Admission alone can
    // still be queued when the next invalid input faults the writer.
    wait(|| h.status.borrow().frames == 1);
    emit(&shared, &h.plan, h.first() + 33334, 1);
    assert_eq!(
        source.frame(&originals.take().unwrap().unwrap(), 33333),
        Err(worker::Error::Input)
    );
    source.source_done();
    h.finish(false, 1);
}
#[test]
fn producer_drop_preserves_a_partial_prefix_and_real_codec_retirement() {
    let mut h = Harness::new(settings());
    let mut source = h.source(settings());
    let (shared, mut originals) = fixture(&h.plan, settings(), 7);
    send(
        &shared,
        &mut originals,
        &h.plan,
        &mut source,
        h.first(),
        0,
        33333,
    );
    drop(source);
    let report = h.finish(false, 1);
    assert!(!report.complete);
}
#[test]
fn stop_before_source_done_is_rejected_and_final_hold_must_end_at_actual_stop() {
    for early in [false, true] {
        let mut h = Harness::new(settings());
        let mut source = h.source(settings());
        let (shared, mut originals) = fixture(&h.plan, settings(), 7);
        send(
            &shared,
            &mut originals,
            &h.plan,
            &mut source,
            h.first(),
            0,
            33333,
        );
        if early {
            assert_eq!(h.input.stop(h.stop.clone()), Err(worker::Error::State));
            source.source_done();
        } else {
            source.source_done();
            h.input.stop(h.stop.clone()).unwrap();
        }
        h.finish(false, 1);
    }
}
fn pressure(s: Settings, queued: u64) {
    let mut h = Harness::new(s);
    let block = h.factory.block_encode(2);
    let mut source = h.source(s);
    let (shared, mut originals) = fixture(&h.plan, s, 7);
    send(
        &shared,
        &mut originals,
        &h.plan,
        &mut source,
        h.first(),
        0,
        33333,
    );
    wait(|| block.entered());
    for i in 1..=queued {
        send(
            &shared,
            &mut originals,
            &h.plan,
            &mut source,
            h.first() + i * 33333,
            i,
            33333,
        );
    }
    emit(
        &shared,
        &h.plan,
        h.first() + (queued + 1) * 33333,
        queued + 1,
    );
    assert_eq!(
        source.frame(&originals.take().unwrap().unwrap(), 33333),
        Err(worker::Error::Capacity)
    );
    source.source_done();
    block.open();
    h.finish(false, queued + 1);
}
#[test]
fn held_encoder_bounds_original_queue_to_sixteen_actual_pictures() {
    pressure(settings(), 16);
}
#[test]
fn held_encoder_counts_owned_nv12_against_sixteen_mib() {
    let mut s = settings();
    s.width = 1920;
    s.height = 1080;
    pressure(s, 5);
}
#[test]
fn codec_failure_preserves_already_encoded_screen_prefix() {
    for finish_error in [false, true] {
        // Separately rounded endpoints can make a nominal1s window1000001us.
        // Keep this codec-fault case strictly inside the unchanged frame bound.
        let mut h = Harness::with_span(settings(), 750);
        let mut source = h.source(settings());
        let (shared, mut originals) = fixture(&h.plan, settings(), 7);
        let duration = if finish_error {
            (h.end() - h.first()) as u32
        } else {
            33333
        };
        assert!((1..=1_000_000).contains(&duration));
        send(
            &shared,
            &mut originals,
            &h.plan,
            &mut source,
            h.first(),
            0,
            duration,
        );
        wait(|| h.factory.inputs().len() == 2);
        if finish_error {
            h.factory.fail_finish();
            source.source_done();
            h.input.stop(h.stop.clone()).unwrap();
        } else {
            h.factory.fail_encode();
            send(
                &shared,
                &mut originals,
                &h.plan,
                &mut source,
                h.first() + 33333,
                1,
                33333,
            );
            source.source_done();
        }
        h.finish(false, 1);
    }
}
#[test]
fn blocked_codec_destructor_holds_real_join_and_archive_lease() {
    // This case tests ownership, not the exact maximum frame duration.
    // Separately rounded endpoints of a nominal1s window may be1000001us.
    let mut h = Harness::with_span(settings(), 750);
    let block = h.factory.block_drop();
    let mut source = h.source(settings());
    let (shared, mut originals) = fixture(&h.plan, settings(), 7);
    let duration = (h.end() - h.first()) as u32;
    assert!((1..=1_000_000).contains(&duration));
    send(
        &shared,
        &mut originals,
        &h.plan,
        &mut source,
        h.first(),
        0,
        duration,
    );
    source.source_done();
    h.input.stop(h.stop.clone()).unwrap();
    let completion = Completion {
        format_version: 1,
        recording_id: h.recording.recording_id,
        participant_id: h.recording.participant_id,
        finished_at: "2026-11-09T12:00:00.000Z".into(),
        sources: vec![],
        issues: vec![],
        timing: Some(CaptureWindow {
            start_ms: h.start.local_start_ms(),
            stop_ms: h.stop.local_stop_ms(),
        }),
    };
    std::thread::scope(|scope| {
        // Release even if any assertion panics, before scope waits for joins.
        let block = block;
        let join = scope.spawn(|| h.worker.close_blocking());
        wait(|| block.entered());
        assert!(!join.is_finished());
        assert!(matches!(
            h.archive.finish(&h.recording, &completion),
            Err(localtake_native_core::originals::OriginalError::Busy)
        ));
        block.open();
        assert_eq!(join.join().unwrap().unwrap().status.state, State::Saved);
    });
    h.finish(true, 1);
}
