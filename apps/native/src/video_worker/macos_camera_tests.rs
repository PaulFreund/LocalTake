use super::super::{Admission, Error, Frame, Input, Mailbox, Message, Spec, Status};
use super::*;
use localtake_native_core::{PreparedTake, StartedTake};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
pub(crate) struct Picture {
    pub(crate) at: u64,
    pub(crate) duration: u32,
    pub(crate) bytes: Vec<u8>,
    pub(crate) origin: Origin,
}
pub(crate) struct InputProbe(Arc<Mailbox>);
impl InputProbe {
    pub(crate) fn new(plan: &PreparedTake, s: video_encoder::Settings) -> Self {
        let mut m = Mailbox::new(plan, s.frame_bytes().unwrap());
        m.camera_settings = Some(s);
        m.queue.get_mut().unwrap().admission = Admission::Prepared;
        Self(Arc::new(m))
    }
    pub(crate) fn input(&self) -> Input {
        Input {
            mailbox: self.0.clone(),
        }
    }
    pub(crate) fn start(&self, start: StartedTake) {
        self.input().start(start).unwrap();
    }
    pub(crate) fn open(&self) -> bool {
        self.0.queue.lock().unwrap().camera_open
    }
    pub(crate) fn fault(&self) -> Option<Error> {
        self.0.queue.lock().unwrap().fault
    }
    pub(crate) fn pictures(&self) -> Vec<Picture> {
        self.0
            .queue
            .lock()
            .unwrap()
            .messages
            .iter()
            .filter_map(|m| match m {
                Message::Frame(Frame {
                    at_us,
                    duration_us,
                    bytes,
                    camera,
                    ..
                }) => Some(Picture {
                    at: *at_us,
                    duration: *duration_us,
                    bytes: bytes.clone(),
                    origin: camera.unwrap(),
                }),
                _ => None,
            })
            .collect()
    }
}
fn settings() -> video_encoder::Settings {
    video_encoder::Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
fn duration() -> Time {
    Time {
        value: 1,
        scale: 30,
        flags: 1,
        epoch: 0,
    }
}
fn facts(index: u64) -> Origin {
    let origin = Instant::now() - Duration::from_secs(1);
    Origin {
        stamp: crate::video_source::macos::original_tests::fact(
            origin,
            10_000_000 + index * 1_000_000_000 / 30,
            Time {
                value: 60 + index as i64,
                scale: 30,
                flags: 1,
                epoch: 0,
            },
            0,
        ),
        duration: duration(),
        sequence: index + 1,
    }
}
fn packet(at: u64, duration: u32) -> Packet {
    Packet {
        timestamp_us: at,
        duration_us: duration,
        key: true,
        bytes: vec![0, 0, 0, 2, 0x65, 0x80],
    }
}
fn payload(bytes: &[u8]) -> Vec<u8> {
    let n = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
    assert_eq!(bytes[4], 6);
    let mut out = Vec::new();
    let mut zeros = 0;
    for &v in &bytes[5..4 + n] {
        if zeros >= 2 && v == 3 {
            zeros = 0;
            continue;
        }
        out.push(v);
        zeros = if v == 0 { zeros + 1 } else { 0 };
    }
    assert_eq!(out[0], 5);
    assert_eq!(out[1] as usize, out.len() - 3);
    assert_eq!(*out.last().unwrap(), 0x80);
    out[2..out.len() - 1].to_vec()
}
#[test]
fn camera_sei_preserves_rational_pts_duration_relation_bounds_sequence_and_presentation() {
    let o = facts(0);
    let at = o.at_us();
    let d = o.tail_us().unwrap();
    let mut m = Mux::default();
    m.accept(at, d, o).unwrap();
    let p = m.packet(packet(at, d)).unwrap();
    let b = payload(&p.bytes);
    assert_eq!(b, o.payload(at, d));
    assert_eq!(&b[..16], &UUID);
    assert_eq!(b.len(), 157);
    assert_eq!(
        i64::from_be_bytes(b[17..25].try_into().unwrap()),
        o.stamp.source().value
    );
    assert_eq!(i32::from_be_bytes(b[25..29].try_into().unwrap()), 30);
    assert!(p.bytes.ends_with(&[0, 0, 0, 2, 0x65, 0x80]));
    assert!(m.empty());
}
#[test]
fn avfoundation_rounded_pts_and_duration_keep_their_flags_and_qualify_at_30_fps() {
    let origin = Instant::now() - Duration::from_secs(1);
    let rounded = |value, local_ns, sequence| Origin {
        stamp: crate::video_source::macos::original_tests::fact(
            origin,
            local_ns,
            Time { value, scale: 100_000, flags: 3, epoch: 0 },
            0,
        ),
        duration: Time { value: 3334, scale: 100_000, flags: 3, epoch: 0 },
        sequence,
    };
    let first = rounded(61_460_792_621, 10_000_000, 1);
    let next = rounded(61_460_795_955, 43_340_000, 2);
    assert!(first.period(settings()));
    assert!(next.follows(first));
    let mut skipped = rounded(61_460_799_288, 76_670_000, 2);
    assert!(!skipped.follows(first));
    skipped.duration = Time { flags: 7, ..first.duration };
    assert!(!skipped.period(settings()));
    skipped.duration = Time { flags: 3, ..duration() };
    assert!(!skipped.period(settings()));
    let mut mux = Mux::default();
    let elapsed = (next.at_us() - first.at_us()) as u32;
    mux.accept(first.at_us(), elapsed, first).unwrap();
    mux.accept(next.at_us(), next.tail_us().unwrap(), next).unwrap();
    let bytes = payload(&mux.packet(packet(first.at_us(), elapsed)).unwrap().bytes);
    assert_eq!(&bytes[29..33], &3u32.to_be_bytes());
    assert_eq!(&bytes[53..57], &3u32.to_be_bytes());
}
#[test]
fn provenance_preserves_native_prefix_and_rejects_packet_reordering_or_missing_units() {
    let o = facts(0);
    let at = o.at_us();
    let d = o.tail_us().unwrap();
    let mut m = Mux::default();
    m.accept(at, d, o).unwrap();
    let prefix = [0, 0, 0, 2, 9, 0xf0, 0, 0, 0, 4, 6, 0, 0, 0x80];
    let mut p = packet(at, d);
    p.bytes = [prefix.as_slice(), p.bytes.as_slice()].concat();
    let p = m.packet(p).unwrap();
    assert!(p.bytes.starts_with(&prefix));
    assert_eq!(p.bytes[prefix.len() + 4] & 31, 6);
    assert!(m.packet(packet(at, d)).is_err());
    let mut m = Mux::default();
    m.accept(at, d, o).unwrap();
    assert!(m.packet(packet(at + 1, d)).is_err());
    let mut m = Mux::default();
    m.accept(at, d, o).unwrap();
    let mut p = packet(at, d);
    p.bytes = vec![0, 0, 0, 12, 9, 0xf0];
    assert!(matches!(m.packet(p), Err(video_encoder::Error::Bitstream)));
}
#[test]
fn raw_cadence_and_sequence_loss_and_duplicate_projection_cannot_become_contiguous_originals() {
    let a = facts(0);
    let b = facts(1);
    assert!(b.follows(a));
    let mut wrong = b;
    wrong.sequence += 1;
    assert!(!wrong.follows(a));
    assert!(!a.follows(a));
    let mut gap = facts(2);
    gap.sequence = 2;
    assert!(!gap.follows(a));
    let mut m = Mux::default();
    m.accept(a.at_us(), (b.at_us() - a.at_us()) as u32, a)
        .unwrap();
    assert!(m.accept(b.at_us() + 1, 33333, b).is_err());
}
#[test]
fn mux_budget_and_tail_rounding_and_settings_binding_remain_explicit() {
    let mut m = Mux::default();
    let mut end = None;
    for i in 0..16 {
        let o = facts(i);
        let next = facts(i + 1);
        let at = o.at_us();
        let d = (next.at_us() - at) as u32;
        if let Some(end) = end {
            assert_eq!(end, at);
        }
        m.accept(at, d, o).unwrap();
        end = Some(at + u64::from(d));
    }
    let o = facts(16);
    assert!(matches!(
        m.accept(o.at_us(), 33333, o),
        Err(video_encoder::Error::Limit)
    ));
    let o = facts(0);
    assert_eq!(o.tail_us().unwrap(), 33333);
    assert!(o.period(settings()));
    let mut s = settings();
    s.rate_num = 60;
    assert!(!o.period(s));
}
#[test]
fn worker_rejects_missing_or_foreign_camera_facts_and_stop_before_source_join() {
    let (plan, start, stop) = crate::video_source::macos::original_tests::plans(20);
    let p = InputProbe::new(&plan, settings());
    let input = p.input();
    input.bind_macos_camera_source(&plan, settings()).unwrap();
    assert!(input.bind_macos_camera_source(&plan, settings()).is_err());
    p.start(start.clone());
    let (_, _, foreign_stop) = crate::video_source::macos::original_tests::plans(20);
    assert_eq!(input.stop(foreign_stop), Err(Error::State));
    assert_eq!(p.fault(), None);
    assert_eq!(input.stop(stop), Err(Error::State));
    assert_eq!(p.fault(), Some(Error::Interrupted));
    let p = InputProbe::new(&plan, settings());
    p.input()
        .bind_macos_camera_source(&plan, settings())
        .unwrap();
    p.start(start);
    assert_eq!(
        p.input().frame(plan.origin(), 33333, vec![0; 384]),
        Err(Error::Input)
    );
    let (other, _, _) = crate::video_source::macos::original_tests::plans(20);
    let p = InputProbe::new(&plan, settings());
    assert!(
        p.input()
            .validate_macos_camera_binding(&other, settings())
            .is_err()
    );
    assert!(!p.open());
    assert_eq!(p.fault(), None);
}
#[test]
fn sei_keeps_raw_values_above_binary64_integer_precision_exact() {
    let origin = Instant::now() - Duration::from_secs(1);
    let raw = Time {
        value: 9_007_199_254_740_993,
        scale: 30,
        flags: 1,
        epoch: 0,
    };
    let o = Origin {
        stamp: crate::video_source::macos::original_tests::fact(origin, 100_000_000, raw, 17),
        duration: duration(),
        sequence: 42,
    };
    let at = o.at_us();
    let d = o.tail_us().unwrap();
    let mut mux = Mux::default();
    mux.accept(at, d, o).unwrap();
    let p = mux.packet(packet(at, d)).unwrap();
    let b = payload(&p.bytes);
    assert_eq!(
        i64::from_be_bytes(b[17..25].try_into().unwrap()),
        9_007_199_254_740_993
    );
    assert_eq!(b, o.payload(at, d));
}
// Real Source/Control/Pool/Input may feed this helper. Only the codec is a
// container-unit stub; no assertion of decodable H.264 or device capture.
pub(crate) fn persist_prefix(probe: &InputProbe, plan: &PreparedTake) -> bool {
    use localtake_native_core::originals::{
        Archive, CaptureWindow, Completion, SourceState, SourceStatus,
    };
    let pictures = probe.pictures();
    assert!(!pictures.is_empty());
    let root = tempfile::tempdir().unwrap();
    let archive = Archive::open(root.path()).unwrap();
    let spec = Spec {
        participant_name: "Synthetic".into(),
        label: "Synthetic Mac camera".into(),
        settings: settings(),
    };
    let (recording, track) = super::super::macos_camera_metadata(plan, &spec);
    let lease = archive.capture_lease(&recording).unwrap();
    archive.prepare(&recording, &track).unwrap();
    let (updates, _) = tokio::sync::watch::channel(Status::default());
    let mut expected = Vec::new();
    let out = std::thread::scope(|scope| {
        let config = vec![
            1, 0x42, 0xe0, 0x1f, 0xff, 0xe1, 0, 4, 0x67, 0x42, 0xe0, 0x1f, 1, 0, 2, 0x68, 0x80,
        ];
        let mut writer = super::super::store::Owner::spawn(
            scope,
            &archive,
            recording.clone(),
            track.clone(),
            config,
            updates,
        )
        .unwrap();
        let mut mux = Mux::default();
        for pic in &pictures {
            mux.accept(pic.at, pic.duration, pic.origin).unwrap();
            let p = mux.packet(packet(pic.at, pic.duration)).unwrap();
            assert_eq!(payload(&p.bytes), pic.origin.payload(pic.at, pic.duration));
            expected.push(p.bytes.clone());
            writer.push(p).unwrap();
        }
        assert!(mux.empty());
        let out = writer.close().unwrap();
        assert!(out.error.is_none());
        out
    });
    drop(lease);
    assert_eq!(out.frames, pictures.len() as u64);
    assert_eq!(out.segments, 1);
    let partial = probe.fault().is_some();
    let completion = Completion {
        format_version: 1,
        recording_id: recording.recording_id,
        participant_id: recording.participant_id,
        finished_at: "2026-11-09T10:00:00.000Z".into(),
        sources: vec![SourceStatus {
            track_id: track.track_id,
            label: track.label.clone(),
            kind: track.kind,
            state: if partial {
                SourceState::Partial
            } else {
                SourceState::Saved
            },
            saved_seconds: out.saved_us as f64 / 1e6,
            captured_seconds: out.saved_us as f64 / 1e6,
            bytes: out.bytes,
            segments: out.segments,
            error: probe.fault().map(|e| e.to_string()),
            warning: None,
        }],
        issues: probe
            .fault()
            .map(|e| vec![e.to_string()])
            .unwrap_or_default(),
        timing: Some(CaptureWindow {
            start_ms: pictures[0].at as f64 / 1000.,
            stop_ms: (pictures.last().unwrap().at + u64::from(pictures.last().unwrap().duration))
                as f64
                / 1000.,
        }),
    };
    let report = archive.finish(&recording, &completion).unwrap();
    assert_eq!(report.complete, !partial);
    let segment = report.segments[0].clone();
    drop(archive);
    let reopened = Archive::open(root.path()).unwrap();
    let report = reopened
        .scan(recording.recording_id, recording.participant_id)
        .unwrap();
    assert_eq!(report.segments[0], segment);
    assert_eq!(report.complete, !partial);
    let epoch = root
        .path()
        .join("local")
        .join(recording.recording_id.to_string())
        .join(recording.participant_id.to_string())
        .join("tracks")
        .join(track.track_id.to_string())
        .join(track.epoch_id.to_string());
    let bytes = std::fs::read(epoch.join(&segment.file_name)).unwrap();
    let mut end = 0;
    for p in expected {
        let at = bytes[end..].windows(p.len()).position(|b| b == p).unwrap() + end;
        end = at + p.len();
    }
    !partial
}
