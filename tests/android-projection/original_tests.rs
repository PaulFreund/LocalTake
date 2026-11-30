//! Fake SDK/clock/codec edges, actual Reader, Owner, NV12, writer/store, take
//! finalizer and hash-checked Archive. Stub AVC VCL is not decodable video.
#[path = "room_tests.rs"]
mod room_tests;
#[path = "schedule.rs"]
mod schedule;
use super::*;
use crate::{
    android_screen_frame as capture, media_take,
    video_worker::{self, android_screen as writer},
};
use capture::{
    clock::{Clock, Reading},
    stream::{
        Profile,
        original::{Consent, OriginalCopy, Originals, delivery::Delivery},
    },
};
use localtake_native_core::{
    PreparedTake, StartedTake, StoppedTake,
    originals::{Archive, Kind, Report, SourceState},
};
use schedule::Schedule;
const MONO: i64 = 11_000_000_000_000_001;
const IMAGE: i64 = 9_007_199_254_740_993;
fn profile() -> Profile {
    Profile::new(16, 16, localtake_native_core::Quality::P720).unwrap()
}
fn consent(revision: u64) -> Consent {
    Consent::granted(revision, true, true, true).unwrap()
}
struct Timed {
    inner: Fake,
    clock: Clock,
    origin: Instant,
    first: u64,
}
impl Device for Timed {
    fn size(&self) -> (u32, u32) {
        self.inner.size()
    }
    fn check(&mut self) -> capture::Result<()> {
        self.inner.check()
    }
    fn start(&mut self) -> capture::Result<()> {
        self.inner.start()
    }
    fn start_qualified(&mut self) -> capture::Result<()> {
        self.inner.call("qualified");
        self.inner.start()
    }
    fn pause(&mut self) -> capture::Result<()> {
        self.inner.pause()
    }
    fn next(&mut self, t: u32) -> capture::Result<Option<Frame>> {
        self.inner.next(t)
    }
    fn next_qualified(&mut self, t: u32) -> capture::Result<Option<Frame>> {
        let mut f = self.inner.next(t)?;
        if let Some(f) = &mut f {
            let first = self
                .inner
                .h
                .0
                .0
                .lock()
                .unwrap()
                .qualified_first
                .unwrap_or(self.first);
            let at = (first + (f.timestamp_ns - IMAGE) as u64 * 250_000) * 1000 + 123;
            let now = Instant::now();
            let ns = now.duration_since(self.origin).as_nanos() as i64;
            f.ready = Some(self.clock.project(
                f.timestamp_ns,
                MONO + at as i64,
                Reading {
                    before: now,
                    monotonic_ns: MONO + ns + 10,
                    after: now + Duration::from_nanos(20),
                },
            )?);
        }
        Ok(f)
    }
}
fn owner(h: &Harness, plan: &PreparedTake, first: u64) -> Owner {
    let h = h.clone();
    let origin = plan.origin();
    let owner = Owner::spawn(move || {
        Ok(Timed {
            inner: Fake::new(h),
            clock: Clock::new(Reading {
                before: origin,
                monotonic_ns: MONO,
                after: origin + Duration::from_nanos(20),
            })?,
            origin,
            first,
        })
    })
    .unwrap();
    assert_eq!(owner.wait_prepared(deadline()).unwrap(), Some((16, 16)));
    owner
}
fn emit(h: &Harness, originals: &mut Originals, first: u64, index: u64) -> Arc<OriginalCopy> {
    let at = originals.plan().origin() + Duration::from_micros(first + index * 250_000 + 2_000);
    if let Some(left) = at.checked_duration_since(Instant::now()) {
        std::thread::sleep(left);
    }
    h.push(IMAGE + index as i64);
    originals.next(deadline()).unwrap().unwrap()
}
struct Recording {
    take: media_take::Take,
    input: video_worker::Input,
    codec: video_worker::codec::Synthetic,
    archive: Arc<Archive>,
    root: tempfile::TempDir,
    plan: PreparedTake,
    start: StartedTake,
    stop: StoppedTake,
}
impl Recording {
    async fn new(span: u64) -> Self {
        Self::with_prepared_delay(span, Duration::ZERO).await
    }
    async fn with_prepared_delay(span: u64, delay: Duration) -> Self {
        let schedule = Schedule::new();
        let plan = schedule.plan.clone();
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let codec = video_worker::codec::Synthetic::default();
        let mut take = media_take::Take::prepare(
            archive.clone(),
            plan.clone(),
            "Synthetic Android screen".into(),
            vec![media_take::TrackSpec::AndroidScreen {
                label: "Synthetic delivered SDR buffer".into(),
                settings: profile().settings(),
                revision: 7,
                codec: Some(codec.clone()),
            }],
        )
        .await
        .unwrap();
        // Preparation must finish before the host schedules Start. Delaying it
        // explicitly must not require a larger production or test deadline.
        tokio::time::sleep(delay).await;
        let (start, stop) = schedule.start(span);
        let input = match take.inputs().remove(0) {
            media_take::Input::AndroidScreen(i) => i,
            _ => panic!("wrong track route"),
        };
        take.start(start.clone()).unwrap();
        Self {
            take,
            input,
            codec,
            archive,
            root,
            plan,
            start,
            stop,
        }
    }
    fn first(&self) -> u64 {
        (self.start.local_start_ms() * 1000.).round() as u64 + 1000
    }
    fn end(&self) -> u64 {
        (self.stop.local_stop_ms() * 1000.).round() as u64
    }
    async fn close(&mut self) -> Report {
        self.take.close(Some(self.stop.clone())).await.unwrap()
    }
    fn bytes(&self, report: &Report) -> Vec<u8> {
        let track = &report.tracks[0];
        let base = self
            .root
            .path()
            .join("local")
            .join(self.plan.recording_id().to_string())
            .join(self.plan.participant_id().to_string())
            .join("tracks")
            .join(track.track_id.to_string())
            .join(track.epoch_id.to_string());
        report
            .segments
            .iter()
            .flat_map(|s| std::fs::read(base.join(&s.file_name)).unwrap())
            .collect()
    }
}
fn runtime(f: impl std::future::Future<Output = ()>) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(f)
}
fn payloads(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for at in 0..bytes.len().saturating_sub(5) {
        let n = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        if !(20..=300).contains(&n) || at + 4 + n > bytes.len() || bytes[at + 4] != 6 {
            continue;
        }
        let mut rbsp = Vec::new();
        let mut zeros = 0;
        for &b in &bytes[at + 5..at + 4 + n] {
            if zeros == 2 && b == 3 {
                zeros = 0;
                continue;
            }
            rbsp.push(b);
            zeros = if b == 0 { zeros + 1 } else { 0 };
        }
        if rbsp.len() >= 3
            && rbsp[0] == 5
            && usize::from(rbsp[1]) + 3 == rbsp.len()
            && rbsp.last() == Some(&0x80)
            && rbsp[2..].starts_with(&writer::UUID)
        {
            out.push(rbsp[2..rbsp.len() - 1].to_vec());
        }
    }
    out
}
fn u64_at(p: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(p[at..at + 8].try_into().unwrap())
}
#[test]
fn explicit_original_sdr_and_completion_consent_and_exact_profile_are_required() {
    for (record, sdr, time) in [
        (false, true, true),
        (true, false, true),
        (true, true, false),
    ] {
        assert!(Consent::granted(7, record, sdr, time).is_err());
    }
    assert!(Consent::granted(0, true, true, true).is_err());
    assert!(Consent::granted(u64::MAX, true, true, true).is_err());
    let (plan, start, _) = crate::video_source::macos::original_tests::plans(1000);
    let input = writer::fixture_input(&plan, profile().settings(), 7);
    let h = Harness::new();
    let mut owner = owner(&h, &plan, 1000);
    assert!(
        input
            .android_screen_originals(&owner, profile(), plan.clone(), consent(8))
            .is_err()
    );
    let (other, _, _) = crate::video_source::macos::original_tests::plans(1000);
    assert!(
        input
            .android_screen_originals(&owner, profile(), other, consent(7))
            .is_err()
    );
    let preview = owner.acquire(DeliveryMode::Preview).unwrap();
    release(&preview);
    let (mut originals, mut source) = input
        .android_screen_originals(&owner, profile(), plan.clone(), consent(7))
        .unwrap();
    assert!(matches!(
        owner.acquire(DeliveryMode::Preview),
        Err(Error::Busy)
    ));
    source.start(&mut originals, start).unwrap();
    assert!(
        originals
            .next(Instant::now() + Duration::from_millis(5))
            .unwrap()
            .is_none()
    );
    h.edit(|s| assert!(!s.calls.contains(&"qualified")));
    drop(source);
    originals.request_close();
    assert_eq!(originals.wait_retired(deadline()), Some(Retirement::Paused));
    h.edit(|s| assert!(!s.calls.contains(&"qualified")));
    assert_eq!(joined(&mut owner).end, Ok(()));
}
use super::Delivery as DeliveryMode;
#[test]
fn actual_video_worker_rejects_a_start_that_expired_during_test_setup() {
    runtime(async {
        let schedule = Schedule::new();
        // The former fixture scheduled here, before durable preparation.
        let (start, stop) = schedule.start(700);
        let root = tempfile::tempdir().unwrap();
        let archive = Arc::new(Archive::open(root.path()).unwrap());
        let mut take = media_take::Take::prepare(
            archive,
            schedule.plan.clone(),
            "Synthetic delayed preparation".into(),
            vec![media_take::TrackSpec::AndroidScreen {
                label: "Synthetic SDR".into(),
                settings: profile().settings(),
                revision: 7,
                codec: Some(Default::default()),
            }],
        )
        .await
        .unwrap();
        let mut updates = take.video_updates(0).unwrap();
        let input = match take.inputs().remove(0) {
            media_take::Input::AndroidScreen(input) => input,
            _ => panic!("wrong track route"),
        };
        let expired = schedule.plan.origin()
            + Duration::from_micros((start.local_start_ms() * 1000.).round() as u64)
            + Duration::from_millis(300);
        if let Some(left) = expired.checked_duration_since(Instant::now()) {
            tokio::time::sleep(left).await;
        }
        take.start(start.clone()).unwrap();
        input.start(start).unwrap();
        let failed = tokio::time::timeout(
            Duration::from_secs(5),
            updates.wait_for(|s| s.state == video_worker::State::Failed),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(failed.error, Some(video_worker::Error::State));
        drop(failed);
        let report = take.close(Some(stop)).await.unwrap();
        assert!(!report.complete);
        assert!(report.segments.is_empty());
        assert_eq!(take.statuses()[0].state, SourceState::Failed);
    });
}
#[test]
fn static_originals_persist_exact_ns_and_distinguish_every_held_interval() {
    runtime(async {
        let mut r = Recording::with_prepared_delay(2600, Duration::from_millis(1300)).await;
        let h = Harness::new();
        let mut owner = owner(&h, &r.plan, r.first());
        let _unblock = Unblock(h.clone());
        let (mut originals, mut source) = r
            .input
            .android_screen_originals(&owner, profile(), r.plan.clone(), consent(7))
            .unwrap();
        source.start(&mut originals, r.start.clone()).unwrap();
        let image = emit(&h, &mut originals, r.first(), 0);
        assert_eq!(image.info().timing().fact().raw_image_ns(), IMAGE);
        let first = image.info().timing().at_us();
        let mut delivery =
            Delivery::new((r.start.local_start_ms() * 1000.).round() as u64).unwrap();
        delivery.frame(image.clone(), None, &mut source).unwrap();
        assert_eq!(delivery.deadline_us(), Some(first + 600_000));
        delivery
            .advance(first + 2_600_000, Some(r.end()), &mut source)
            .unwrap();
        delivery.finish(r.end(), &mut source).unwrap();
        h.edit(|s| s.pause_gate = true);
        originals.request_close();
        h.called("pause", 1);
        assert_eq!(originals.wait_retired(short()), None);
        assert!(!originals.retired_cleanly());
        h.edit(|s| s.pause_gate = false);
        assert_eq!(originals.wait_retired(deadline()), Some(Retirement::Paused));
        source.finish(&originals, r.stop.clone()).unwrap();
        let report = r.close().await;
        assert!(report.complete, "{:?}", report.issues);
        assert_eq!(r.take.statuses()[0].state, SourceState::Saved);
        assert_eq!(report.tracks[0].kind, Kind::Screen);
        assert_eq!(
            report.tracks[0].settings["nativeAndroidScreenImageTime"],
            "producer-specific-ns-uncorrelated"
        );
        let packets = payloads(&r.bytes(&report));
        assert_eq!(packets.len(), 6);
        for (i, p) in packets.iter().enumerate() {
            assert_eq!(p.len(), 166);
            assert_eq!(p[16], 1);
            assert_eq!(p[17], u8::from(i > 0));
            assert_eq!(u64_at(p, 18), 1);
            assert_eq!(u64_at(p, 26), 7);
            assert_eq!(&p[34..50], r.plan.recording_id().as_bytes());
            assert_ne!(&p[34..50], r.plan.token().as_bytes());
            assert_eq!(u64_at(p, 50), IMAGE as u64);
            assert_eq!(u64_at(p, 58), MONO as u64 + first * 1000 + 123);
            assert_eq!(u64_at(p, 114), first * 1000 + 123);
            assert_eq!(u64_at(p, 122), first * 1000 + 133);
            assert_eq!(u64_at(p, 130), first * 1000 + 143);
            assert_eq!(u64_at(p, 138), first + i as u64 * 500_000);
            assert_eq!(&p[50..138], &packets[0][50..138]);
        }
        assert_eq!(r.codec.trace.lock().unwrap().dropped, 1);
        assert_eq!(joined(&mut owner).end, Ok(()));
        assert!(
            r.archive
                .scan(
                    report.recording.recording_id,
                    report.recording.participant_id
                )
                .is_ok()
        );
    });
}
#[test]
fn changed_images_keep_ordinals_and_static_holds_reuse_the_same_source() {
    runtime(async {
        let mut r = Recording::new(1000).await;
        let h = Harness::new();
        let mut owner = owner(&h, &r.plan, r.first());
        let _unblock = Unblock(h.clone());
        let (mut originals, mut source) = r
            .input
            .android_screen_originals(&owner, profile(), r.plan.clone(), consent(7))
            .unwrap();
        source.start(&mut originals, r.start.clone()).unwrap();
        let mut d = Delivery::new((r.start.local_start_ms() * 1000.).round() as u64).unwrap();
        d.frame(emit(&h, &mut originals, r.first(), 0), None, &mut source)
            .unwrap();
        d.frame(
            emit(&h, &mut originals, r.first(), 1),
            Some(r.end()),
            &mut source,
        )
        .unwrap();
        d.finish(r.end(), &mut source).unwrap();
        originals.request_close();
        assert!(originals.wait_retired(deadline()).is_some());
        source.finish(&originals, r.stop.clone()).unwrap();
        let report = r.close().await;
        assert!(report.complete, "{:?}", report.issues);
        let p = payloads(&r.bytes(&report));
        assert_eq!(p.len(), 3);
        assert_eq!(
            p.iter().map(|x| (u64_at(x, 18), x[17])).collect::<Vec<_>>(),
            vec![(1, 0), (2, 0), (2, 1)]
        );
        assert_eq!(u64_at(&p[1], 50), IMAGE as u64 + 1);
        assert_eq!(&p[1][50..138], &p[2][50..138]);
        assert_eq!(joined(&mut owner).end, Ok(()));
    });
}
#[test]
fn failed_native_retirement_keeps_a_partial_archive_instead_of_a_success() {
    runtime(async {
        let mut r = Recording::new(700).await;
        let h = Harness::new();
        let mut owner = owner(&h, &r.plan, r.first());
        let _unblock = Unblock(h.clone());
        let (mut originals, mut source) = r
            .input
            .android_screen_originals(&owner, profile(), r.plan.clone(), consent(7))
            .unwrap();
        source.start(&mut originals, r.start.clone()).unwrap();
        let mut d = Delivery::new((r.start.local_start_ms() * 1000.).round() as u64).unwrap();
        d.frame(emit(&h, &mut originals, r.first(), 0), None, &mut source)
            .unwrap();
        d.finish(r.end(), &mut source).unwrap();
        r.codec.wait_for_frames(1);
        h.edit(|s| s.pause_error = Some(capture::Error::Native));
        originals.request_close();
        assert_eq!(
            originals.wait_retired(deadline()),
            Some(Retirement::OwnerEnded)
        );
        assert!(!originals.retired_cleanly());
        assert!(source.finish(&originals, r.stop.clone()).is_err());
        let report = r.close().await;
        assert!(!report.complete);
        assert!(!report.segments.is_empty());
        assert_eq!(r.take.statuses()[0].state, SourceState::Partial);
        assert!(!report.issues.is_empty());
        assert!(joined(&mut owner).end.is_err());
    });
}
#[test]
fn bounded_holds_do_not_bypass_the_existing_sixteen_frame_queue() {
    let (plan, start, _) = crate::video_source::macos::original_tests::plans(1000);
    let first = (start.local_start_ms() * 1000.).round() as u64 + 1000;
    let input = writer::fixture_input(&plan, profile().settings(), 7);
    let h = Harness::new();
    let mut owner = owner(&h, &plan, first);
    let _unblock = Unblock(h.clone());
    let (mut originals, mut source) = input
        .android_screen_originals(&owner, profile(), plan.clone(), consent(7))
        .unwrap();
    source.start(&mut originals, start).unwrap();
    let image = emit(&h, &mut originals, first, 0);
    for i in 0..16 {
        source
            .present(image.clone(), first + i * 500_000, 500_000)
            .unwrap();
    }
    assert_eq!(writer::fixture_counters(&input), (16, 16 * 384, None));
    assert_eq!(
        source.present(image, first + 16 * 500_000, 500_000),
        Err(video_worker::Error::Capacity)
    );
    assert_eq!(
        writer::fixture_counters(&input),
        (16, 16 * 384, Some(video_worker::Error::Capacity))
    );
    drop(source);
    originals.request_close();
    assert!(originals.wait_retired(deadline()).is_some());
    assert_eq!(joined(&mut owner).end, Ok(()));
}
#[test]
fn late_stop_and_reversed_presentation_time_are_terminal() {
    let (plan, start, _) = crate::video_source::macos::original_tests::plans(1000);
    let first = (start.local_start_ms() * 1000.).round() as u64 + 1000;
    let input = writer::fixture_input(&plan, profile().settings(), 7);
    let h = Harness::new();
    let mut owner = owner(&h, &plan, first);
    let _unblock = Unblock(h.clone());
    let (mut originals, mut source) = input
        .android_screen_originals(&owner, profile(), plan.clone(), consent(7))
        .unwrap();
    source.start(&mut originals, start).unwrap();
    let mut d = Delivery::new(first - 1000).unwrap();
    d.frame(emit(&h, &mut originals, first, 0), None, &mut source)
        .unwrap();
    d.advance(first + 600_000, None, &mut source).unwrap();
    assert_eq!(
        d.finish(first + 400_000, &mut source),
        Err(video_worker::Error::Input)
    );
    assert_eq!(
        d.advance(first + 1, None, &mut source),
        Err(video_worker::Error::Input)
    );
    assert_eq!(
        writer::fixture_counters(&input).2,
        Some(video_worker::Error::Input)
    );
    drop(source);
    originals.request_close();
    assert!(originals.wait_retired(deadline()).is_some());
    assert_eq!(joined(&mut owner).end, Ok(()));
}
