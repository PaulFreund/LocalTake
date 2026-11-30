use super::*;
use crate::ios_screen::{
    self, Phase,
    frames::{
        self, Chroma, Key, Meta, Orientation, Plan, Tag, Time as NativeTime,
        ordered::{Frame, Port},
        pixels::{Info, Pixel},
    },
    original::{input::Input, owner::Owner, scope::Scope, segments::Draft, worker::Consumer},
    process::{self, fixture as sdk},
};
use crate::video_encoder::{
    Time,
    macos::ios_screen::original::fixture::{Factory, Fake, Gate},
};
use localtake_native_core::{
    Lifecycle, SessionClock, StartedTake, StoppedTake,
    originals::{CaptureWindow, Completion, OriginalError},
};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread::{self, ThreadId},
    time::{Duration, Instant},
};
const RAW: Plan = Plan {
    width: 16,
    height: 32,
};
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 32,
        rate_num: 30_000,
        rate_den: 1001,
        bitrate: 750_000,
    }
}
fn spec() -> Spec {
    Spec {
        participant_name: "Synthetic iOS draft".into(),
        label: "iOS proposed screen".into(),
        settings: settings(),
    }
}
fn binding(p: &PreparedTake) -> Binding {
    let (recording, track) = metadata(p, &spec()).unwrap();
    Binding { recording, track }
}
fn us(ms: f64) -> u64 {
    (ms * 1000.).round() as u64
}
struct Pixels([u8; 768]);
// SAFETY: Immutable owned packed planes live unchanged through read-only unlock.
unsafe impl Pixel for Pixels {
    fn info(&self) -> Info {
        Info {
            format: frames::VIDEO,
            width: 16,
            height: 32,
            planes: 2,
            y_width: 16,
            y_height: 32,
            uv_width: 8,
            uv_height: 16,
            y_stride: 16,
            uv_stride: 16,
            bytes: 768,
        }
    }
    fn lock(&self) -> ios_screen::Result<()> {
        Ok(())
    }
    fn unlock(&self) -> ios_screen::Result<()> {
        Ok(())
    }
    unsafe fn plane(&self, i: usize) -> *const u8 {
        unsafe { self.0.as_ptr().add(if i == 0 { 0 } else { 512 }) }
    }
    fn tag(&self, _: Key) -> Tag {
        Tag::Bt709
    }
    fn chroma(&self) -> Chroma {
        Chroma::Center
    }
}
fn frame(port: &Arc<Port>, n: i64) -> Frame {
    assert_eq!(
        port.submit(
            Meta {
                pts: NativeTime {
                    value: 9_007_199_254_741_115 + n * 1001,
                    scale: 1_000_003,
                    flags: 1,
                    epoch: 0
                },
                duration: NativeTime::default(),
                received: Instant::now(),
                orientation: Orientation::Exif(1)
            },
            &Pixels([64; 768])
        ),
        Ok(true)
    );
    port.take().unwrap()
}
fn chunks(clock: &SessionClock, p: &PreparedTake, start: &StartedTake, count: u64) -> Vec<Segment> {
    let port = Port::new(RAW).unwrap();
    let factory = Factory::default();
    let input = Input::new(p.clone(), settings(), port.source()).unwrap();
    let mut draft = Draft::new(input, start.clone(), factory.create(settings()).unwrap()).unwrap();
    let mut output = Vec::new();
    for n in 0..count {
        let f = frame(&port, n as i64);
        draft
            .frame(
                &f,
                Time {
                    timestamp_us: us(start.local_start_ms()) + n * 100_000,
                    duration_us: 100_000,
                },
                &mut |s| {
                    output.push(s);
                    Ok(())
                },
            )
            .unwrap();
    }
    let stop = start
        .stop(
            p.recording_id(),
            start.server_start_ms() + count as f64 * 100.,
            clock,
        )
        .unwrap();
    draft
        .finish(Ok(()), Some(&stop), &mut |s| {
            output.push(s);
            Ok(())
        })
        .unwrap();
    port.stop();
    assert_eq!(port.completion(), Ok(true));
    output
}
fn base(root: &Path, b: &Binding) -> PathBuf {
    root.join("local")
        .join(b.recording.recording_id.to_string())
        .join(b.recording.participant_id.to_string())
}
fn epoch(root: &Path, b: &Binding) -> PathBuf {
    base(root, b)
        .join("tracks")
        .join(b.track.track_id.to_string())
        .join(b.track.epoch_id.to_string())
}
fn completion(
    b: &Binding,
    out: &Output,
    start: &StartedTake,
    stop: &StoppedTake,
    forged_saved: bool,
) -> Completion {
    let mut source = out.source(&b.track);
    if forged_saved {
        source.state = SourceState::Saved;
        source.error = None;
        source.captured_seconds = source.saved_seconds;
    }
    Completion {
        format_version: 1,
        recording_id: b.recording.recording_id,
        participant_id: b.recording.participant_id,
        finished_at: "2026-11-14T07:00:00Z".into(),
        sources: vec![source],
        issues: vec![],
        timing: Some(CaptureWindow {
            start_ms: start.local_start_ms(),
            stop_ms: stop.local_stop_ms(),
        }),
    }
}
// Independent MP4 sample-table reader. Padding inside mdat is not a sample;
// use stsz, stsc and stco/co64 to compare every complete AVC access unit.
fn boxes(file: &[u8], range: std::ops::Range<usize>) -> Vec<([u8; 4], std::ops::Range<usize>)> {
    let (mut at, mut result) = (range.start, Vec::new());
    while at < range.end {
        let size = u32::from_be_bytes(file[at..at + 4].try_into().unwrap());
        let kind = &file[at + 4..at + 8];
        let (header, size) = match size {
            1 => (
                16,
                u64::from_be_bytes(file[at + 8..at + 16].try_into().unwrap()) as usize,
            ),
            0 => (8, range.end - at),
            n => (8, n as usize),
        };
        assert!(size >= header && at + size <= range.end);
        result.push((kind.try_into().unwrap(), at + header..at + size));
        at += size;
    }
    assert_eq!(at, range.end);
    result
}
fn child(file: &[u8], range: std::ops::Range<usize>, kind: &[u8; 4]) -> std::ops::Range<usize> {
    let matches = boxes(file, range)
        .into_iter()
        .filter(|b| &b.0 == kind)
        .collect::<Vec<_>>();
    assert_eq!(matches.len(), 1);
    matches[0].1.clone()
}
fn word(file: &[u8], at: usize) -> usize {
    u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize
}
fn samples(file: &[u8]) -> Vec<Vec<u8>> {
    let mut range = 0..file.len();
    for kind in [b"moov", b"trak", b"mdia", b"minf", b"stbl"] {
        range = child(file, range, kind);
    }
    let table = child(file, range.clone(), b"stsz");
    assert_eq!(&file[table.start..table.start + 4], &[0; 4]);
    let (fixed, count) = (word(file, table.start + 4), word(file, table.start + 8));
    assert_eq!(table.len(), 12 + if fixed == 0 { count * 4 } else { 0 });
    let sizes = (0..count)
        .map(|i| {
            if fixed == 0 {
                word(file, table.start + 12 + i * 4)
            } else {
                fixed
            }
        })
        .collect::<Vec<_>>();
    let offsets = boxes(file, range.clone())
        .into_iter()
        .find(|b| b.0 == *b"stco" || b.0 == *b"co64")
        .unwrap();
    let width = if offsets.0 == *b"stco" { 4 } else { 8 };
    let chunks = word(file, offsets.1.start + 4);
    assert_eq!(offsets.1.len(), 8 + chunks * width);
    let offsets = (0..chunks)
        .map(|i| {
            let at = offsets.1.start + 8 + i * width;
            if width == 4 {
                word(file, at)
            } else {
                usize::try_from(u64::from_be_bytes(file[at..at + 8].try_into().unwrap())).unwrap()
            }
        })
        .collect::<Vec<_>>();
    let map = child(file, range, b"stsc");
    let entries = word(file, map.start + 4);
    assert_eq!(map.len(), 8 + entries * 12);
    let map = (0..entries)
        .map(|i| {
            let at = map.start + 8 + i * 12;
            assert_eq!(word(file, at + 8), 1);
            (word(file, at), word(file, at + 4))
        })
        .collect::<Vec<_>>();
    assert_eq!(map[0].0, 1);
    assert!(map.windows(2).all(|w| w[0].0 < w[1].0));
    let media = boxes(file, 0..file.len())
        .into_iter()
        .filter(|b| b.0 == *b"mdat")
        .map(|b| b.1)
        .collect::<Vec<_>>();
    let mut result = Vec::new();
    for (i, mut at) in offsets.into_iter().enumerate() {
        let number = map.iter().rev().find(|m| m.0 <= i + 1).unwrap().1;
        assert!(number > 0);
        for _ in 0..number {
            let size = sizes[result.len()];
            assert!(size > 0 && media.iter().any(|r| at >= r.start && at + size <= r.end));
            result.push(file[at..at + size].to_vec());
            at += size;
        }
    }
    assert_eq!(result.len(), count);
    result
}
fn block(gate: &Gate) {
    let mut state = gate.0.lock().unwrap();
    state.0 = true;
    gate.1.notify_all();
    let (state, timeout) = gate
        .1
        .wait_timeout_while(state, Duration::from_secs(5), |s| !s.1)
        .unwrap();
    assert!(!timeout.timed_out() && state.1, "archive commit deadline");
}

#[test]
fn real_mp4_receipts_preserve_all_bound_packets_and_saved_completion_cannot_qualify_draft() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, p, start, _) = crate::media_take::tests::plans();
    let stop = start
        .stop(p.recording_id(), start.server_start_ms() + 3600., &clock)
        .unwrap();
    let b = binding(&p);
    let segments = chunks(&clock, &p, &start, 36);
    let expected = segments
        .iter()
        .map(|s| {
            s.packets()
                .iter()
                .map(|p| p.bytes.clone())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut store = Store::spawn(archive.clone(), p.clone(), spec(), b.clone()).unwrap();
    // A store can run concurrently; wait for each receipt to test bytes rather
    // than intentionally exceeding its single queued-segment admission here.
    for s in segments {
        let index = s.index();
        store.push(s).unwrap();
        sdk::wait(|| {
            archive
                .scan(p.recording_id(), p.participant_id())
                .is_ok_and(|r| r.segments.len() > index as usize)
        });
    }
    let out = store.close().unwrap();
    assert_eq!(out.error, None);
    assert_eq!(out.frames, 36);
    assert_eq!(out.segments, 2);
    assert_eq!(out.saved_us, 3_600_000);
    assert_eq!(out.source(&b.track).state, SourceState::Partial);
    assert_eq!(out.source(&b.track).captured_seconds, 0.);
    let mut report = archive.scan(p.recording_id(), p.participant_id()).unwrap();
    report.segments.sort_by_key(|s| s.sequence);
    assert_eq!(report.segments.len(), 2);
    for (i, s) in report.segments.iter().enumerate() {
        let bytes = std::fs::read(epoch(root.path(), &b).join(&s.file_name)).unwrap();
        assert_eq!(bytes.len() as u64, s.byte_length);
        assert_eq!(samples(&bytes), expected[i]);
        assert_eq!(s.frame_count, Some(if i == 0 { 20 } else { 16 }));
        assert_eq!(s.clock_mapping_id, p.clock().id);
    }
    let report = archive
        .finish(&b.recording, &completion(&b, &out, &start, &stop, true))
        .unwrap();
    assert!(!report.complete);
    assert!(!report.coverage_verified);
    assert!(
        report
            .issues
            .iter()
            .any(|s| s.contains("Aufnahmeuhr nicht qualifiziert"))
    );
    assert_eq!(report.tracks[0].settings["nativeIosScreenDraft"], MARKER);
    assert!(
        !archive
            .scan(p.recording_id(), p.participant_id())
            .unwrap()
            .complete
    );
}

#[test]
fn binding_preflight_preserves_archive_files_and_foreign_same_take_input_cannot_extend_committed_prefix()
 {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, p, start, _) = crate::media_take::tests::plans();
    let b = binding(&p);
    let files = |root: &Path| {
        let mut names = std::fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect::<Vec<_>>();
        names.sort();
        names
    };
    let before = files(root.path());
    for n in 0..4 {
        let mut bad = b.clone();
        match n {
            0 => bad.recording.room_id = Some(Uuid::new_v4()),
            1 => {
                bad.track.settings.remove("nativeIosScreenDraft");
            }
            2 => bad.track.clock.id = Uuid::new_v4(),
            _ => bad.track.kind = Kind::Video,
        };
        assert!(matches!(
            Store::spawn(archive.clone(), p.clone(), spec(), bad),
            Err(Error::Input)
        ));
        assert_eq!(files(root.path()), before);
    }
    let mut first = chunks(&clock, &p, &start, 36);
    let mut foreign = chunks(&clock, &p, &start, 36);
    assert_ne!(first[0].source_id(), foreign[1].source_id());
    let committed = Arc::new(AtomicUsize::new(0));
    let signal = committed.clone();
    let mut store = Store::start(archive.clone(), p.clone(), spec(), b.clone(), move |s| {
        if s == CommitStage::ReceiptPublished {
            signal.fetch_add(1, Ordering::AcqRel);
        }
    })
    .unwrap();
    store.push(first.remove(0)).unwrap();
    sdk::wait(|| committed.load(Ordering::Acquire) == 1);
    store.push(foreign.remove(1)).unwrap();
    let out = store.close().unwrap();
    assert_eq!(out.error, Some(Error::Input));
    assert_eq!(out.segments, 1);
    assert_eq!(
        archive
            .scan(p.recording_id(), p.participant_id())
            .unwrap()
            .segments
            .len(),
        1
    );
}

#[test]
fn one_queued_segment_overflow_drains_only_accepted_prefix_and_holds_capture_lease() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, p, start, stop) = crate::media_take::tests::plans();
    let b = binding(&p);
    let mut segments = chunks(&clock, &p, &start, 61).into_iter();
    let gate = Arc::new(Gate::default());
    let held = gate.clone();
    let mut calls = 0;
    let mut store = Store::start(archive.clone(), p.clone(), spec(), b.clone(), move |s| {
        if s == CommitStage::MediaSynced {
            calls += 1;
            if calls == 1 {
                block(&held);
            }
        }
    })
    .unwrap();
    store.push(segments.next().unwrap()).unwrap();
    sdk::wait(|| gate.entered());
    store.push(segments.next().unwrap()).unwrap();
    assert_eq!(
        store.push(segments.next().unwrap()),
        Err(Error::StorageCapacity)
    );
    assert_eq!(
        store.push(segments.next().unwrap()),
        Err(Error::StorageCapacity)
    );
    assert!(matches!(
        archive.finish(
            &b.recording,
            &completion(&b, &Output::default(), &start, &stop, true)
        ),
        Err(OriginalError::Busy)
    ));
    gate.open();
    let out = store.close().unwrap();
    assert_eq!(out.error, Some(Error::StorageCapacity));
    assert_eq!(out.segments, 2);
    assert_eq!(out.frames, 40);
    assert_eq!(
        archive
            .scan(p.recording_id(), p.participant_id())
            .unwrap()
            .segments
            .len(),
        2
    );
    assert_eq!(out.source(&b.track).state, SourceState::Partial);
}

#[test]
fn actual_store_panic_after_media_publish_joins_and_recovery_keeps_receipts_without_complete() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, p, start, _) = crate::media_take::tests::plans();
    let b = binding(&p);
    let mut segments = chunks(&clock, &p, &start, 36).into_iter();
    let receipts = Arc::new(AtomicUsize::new(0));
    let signal = receipts.clone();
    let mut published = 0;
    let mut store = Store::start(archive.clone(), p.clone(), spec(), b.clone(), move |s| {
        if s == CommitStage::ReceiptPublished {
            signal.fetch_add(1, Ordering::AcqRel);
        }
        if s == CommitStage::MediaPublished {
            published += 1;
            assert_ne!(published, 2, "synthetic post-media crash");
        }
    })
    .unwrap();
    store.push(segments.next().unwrap()).unwrap();
    sdk::wait(|| receipts.load(Ordering::Acquire) == 1);
    store.push(segments.next().unwrap()).unwrap();
    assert!(matches!(store.close(), Err(Error::Thread)));
    let before = archive.scan(p.recording_id(), p.participant_id()).unwrap();
    assert_eq!(before.segments.len(), 1);
    let first = std::fs::read(epoch(root.path(), &b).join(&before.segments[0].file_name)).unwrap();
    archive
        .recover(p.recording_id(), p.participant_id())
        .unwrap();
    let after = archive.scan(p.recording_id(), p.participant_id()).unwrap();
    assert_eq!(after.segments.len(), 2);
    assert_eq!(
        std::fs::read(epoch(root.path(), &b).join(&before.segments[0].file_name)).unwrap(),
        first
    );
    assert!(!after.complete);
    assert!(!after.coverage_verified);
}

#[derive(Default)]
struct Trace {
    threads: Mutex<Vec<ThreadId>>,
    frames: AtomicUsize,
    finished: AtomicUsize,
    drops: AtomicUsize,
    output: Mutex<Option<Output>>,
}
struct Bound {
    draft: Draft<Fake>,
    store: Store,
    start: StartedTake,
    stop: StoppedTake,
    trace: Arc<Trace>,
}
impl Consumer for Bound {
    fn frame(&mut self, f: &Frame) -> ios_screen::Result<()> {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        self.draft.frame(
            f,
            Time {
                timestamp_us: us(self.start.local_start_ms()),
                duration_us: 100_000,
            },
            &mut |s| self.store.push(s).map_err(|_| ios_screen::Error::Platform),
        )?;
        self.trace.frames.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn finish(&mut self, input: ios_screen::Result<()>) -> ios_screen::Result<()> {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        let proposed = self.draft.finish(input, Some(&self.stop), &mut |s| {
            self.store.push(s).map_err(|_| ios_screen::Error::Platform)
        });
        let stored = self.store.close();
        let good = stored.as_ref().is_ok_and(|s| s.error.is_none());
        *self.trace.output.lock().unwrap() = stored.ok();
        self.trace.finished.fetch_add(1, Ordering::AcqRel);
        proposed.and_then(|_| {
            if good {
                Ok(())
            } else {
                Err(ios_screen::Error::Platform)
            }
        })
    }
}
impl Drop for Bound {
    fn drop(&mut self) {
        self.trace
            .threads
            .lock()
            .unwrap()
            .push(thread::current().id());
        self.trace.drops.fetch_add(1, Ordering::AcqRel);
    }
}
fn worker(
    archive: Arc<Archive>,
    gate: Option<Arc<Gate>>,
    panic_store: bool,
) -> (
    Owner<sdk::Fake>,
    Scope,
    Arc<sdk::Control>,
    Factory,
    Arc<Trace>,
    Binding,
    StartedTake,
    StoppedTake,
) {
    let (clock, p, start, _) = crate::media_take::tests::plans();
    let stop = start
        .stop(p.recording_id(), start.server_start_ms() + 100., &clock)
        .unwrap();
    let scope = Scope::new(p.origin(), Lifecycle::default());
    let b = binding(&p);
    let control = Arc::new(sdk::Control::default());
    let factory = Factory::default();
    let trace = Arc::new(Trace::default());
    let (backend, cf, ct, cb, cp, cs, ce) = (
        control.clone(),
        factory.clone(),
        trace.clone(),
        b.clone(),
        p.clone(),
        start.clone(),
        stop.clone(),
    );
    let owner = Owner::start_take_in_process(
        &scope,
        RAW,
        &p,
        settings(),
        move |permit| backend.backend(permit),
        Arc::new(|| {}),
        move |input| {
            ct.threads.lock().unwrap().push(thread::current().id());
            let codec = cf.create(settings()).unwrap();
            let draft = Draft::new(input, cs.clone(), codec)?;
            let store = Store::start(archive, cp, spec(), cb, move |s| {
                if s == CommitStage::ReceiptPublished {
                    assert!(!panic_store, "synthetic store panic before join");
                    if let Some(g) = &gate {
                        block(g);
                    }
                }
            })
            .map_err(|_| ios_screen::Error::Platform)?;
            Ok(Bound {
                draft,
                store,
                start: cs,
                stop: ce,
                trace: ct,
            })
        },
    )
    .unwrap();
    (owner, scope, control, factory, trace, b, start, stop)
}
fn joined(factory: &Factory, trace: &Trace) {
    assert_eq!(trace.frames.load(Ordering::Acquire), 1);
    assert_eq!(trace.finished.load(Ordering::Acquire), 1);
    assert_eq!(trace.drops.load(Ordering::Acquire), 1);
    let ids = trace.threads.lock().unwrap();
    assert_ne!(ids[0], thread::current().id());
    assert!(ids.iter().all(|id| *id == ids[0]));
    let codec = factory.0.lock().unwrap();
    assert_eq!(codec.creates, 1);
    assert_eq!(codec.drops, 1);
    assert!(codec.threads.iter().all(|id| *id == ids[0]));
}
#[test]
fn actual_common_owner_waits_for_real_store_join_after_codec_sdk_and_receipt_publication() {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let gate = Arc::new(Gate::default());
    let (mut owner, scope, control, factory, trace, b, start, stop) =
        worker(archive.clone(), Some(gate.clone()), false);
    control.frame(true);
    sdk::wait(|| trace.frames.load(Ordering::Acquire) == 1);
    scope.request_close();
    sdk::wait(|| {
        owner.poll();
        control.stop_pending() && gate.entered()
    });
    control.stop_ack();
    sdk::wait(|| {
        owner.poll();
        control.drops.load(Ordering::Acquire) == 1
    });
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    assert!(!process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert!(!scope.ended());
    assert_eq!(trace.finished.load(Ordering::Acquire), 0);
    assert!(matches!(
        archive.finish(
            &b.recording,
            &completion(&b, &Output::default(), &start, &stop, true)
        ),
        Err(OriginalError::Busy)
    ));
    gate.open();
    sdk::wait(|| owner.poll() == Phase::Ended(Ok(())));
    joined(&factory, &trace);
    sdk::free();
    let out = trace.output.lock().unwrap();
    let out = out.as_ref().unwrap();
    assert_eq!(out.error, None);
    assert_eq!(out.segments, 1);
    assert_eq!(out.source(&b.track).state, SourceState::Partial);
    let report = archive
        .finish(&b.recording, &completion(&b, out, &start, &stop, true))
        .unwrap();
    assert!(!report.complete);
    assert!(!report.coverage_verified);
}
#[test]
fn actual_common_owner_store_failure_really_joins_but_needs_sdk_reply_and_never_complete() {
    let _serial = sdk::SERIAL.lock().unwrap();
    sdk::free();
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (mut owner, scope, control, factory, trace, b, _, _) = worker(archive.clone(), None, true);
    control.frame(true);
    sdk::wait(|| trace.frames.load(Ordering::Acquire) == 1);
    scope.request_close();
    sdk::wait(|| {
        owner.poll();
        control.stop_pending() && trace.drops.load(Ordering::Acquire) == 1
    });
    assert_eq!(factory.0.lock().unwrap().drops, 1);
    assert!(process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert!(!scope.ended());
    assert!(trace.output.lock().unwrap().is_none());
    control.stop_ack();
    sdk::wait(|| owner.poll() == Phase::Ended(Err(ios_screen::Error::Platform)));
    joined(&factory, &trace);
    sdk::free();
    let report = archive
        .scan(b.recording.recording_id, b.recording.participant_id)
        .unwrap();
    assert!(!report.complete);
    assert!(!report.coverage_verified);
}
