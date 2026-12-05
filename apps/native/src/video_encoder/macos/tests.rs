use super::*;
#[path = "portrait_tests.rs"]
mod portrait_tests;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 100_000,
    }
}
fn time(at: u64, duration: u32) -> Time {
    Time {
        timestamp_us: at,
        duration_us: duration,
    }
}
fn frame() -> Vec<u8> {
    vec![128; settings().frame_bytes().unwrap()]
}
#[derive(Default)]
struct State {
    inputs: Vec<(Time, bool, Vec<u8>)>,
    resets: usize,
    completes: usize,
    last: Option<u64>,
    fail_encode: Option<Error>,
    fail_reset: bool,
    fail_complete: bool,
    mutate: Option<fn(&mut Encoded)>,
    threads: Vec<std::thread::ThreadId>,
    drops: usize,
    close_gate: Option<Arc<(Mutex<bool>, Condvar)>>,
    close_started: Option<std::sync::mpsc::Sender<()>>,
}
struct Fake(Arc<Mutex<State>>);
impl Session for Fake {
    fn encode(&mut self, bytes: &[u8], t: Time, key: bool) -> Result<Encoded> {
        let mut s = self.0.lock().unwrap();
        s.threads.push(std::thread::current().id());
        if let Some(error) = s.fail_encode {
            return Err(error);
        }
        if s.last.is_some_and(|last| t.timestamp_us <= last) {
            return Err(Error::Timing);
        }
        s.last = Some(t.timestamp_us);
        s.inputs.push((t, key, bytes.to_vec()));
        let mut encoded = Encoded {
            pts: MediaTime::from_us(t.timestamp_us),
            duration: MediaTime::from_us(u64::from(t.duration_us)),
            dts: MediaTime::default(),
            width: 16,
            height: 16,
            sps: vec![0x67, 66, 0, 31, 0x80],
            pps: vec![0x68, 0xce, 0x80],
            nal_width: 4,
            avc: vec![
                0,
                0,
                0,
                2,
                if key { 0x65 } else { 0x41 },
                0x80 + (s.inputs.len() as u8 % 16),
            ],
        };
        if let Some(mutate) = s.mutate {
            mutate(&mut encoded);
        }
        Ok(encoded)
    }
    fn complete(&mut self) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        s.threads.push(std::thread::current().id());
        s.completes += 1;
        if s.fail_complete {
            Err(Error::Platform("synthetic complete", -22))
        } else {
            Ok(())
        }
    }
    fn reset(&mut self) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        s.threads.push(std::thread::current().id());
        s.resets += 1;
        if s.fail_reset {
            return Err(Error::Platform("synthetic recreate", -23));
        }
        s.last = None;
        Ok(())
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        let (gate, started) = {
            let mut s = self.0.lock().unwrap();
            s.threads.push(std::thread::current().id());
            s.drops += 1;
            (s.close_gate.clone(), s.close_started.take())
        };
        if let Some(started) = started {
            let _ = started.send(());
        }
        if let Some(gate) = gate {
            let mut open = gate.0.lock().unwrap();
            while !*open {
                open = gate.1.wait(open).unwrap();
            }
        }
    }
}
fn codec() -> (Codec<Fake>, Arc<Mutex<State>>) {
    let state = Arc::new(Mutex::new(State::default()));
    (
        Codec::with_session(settings(), Fake(state.clone())).unwrap(),
        state,
    )
}
struct Release(Arc<(Mutex<bool>, Condvar)>);
impl Drop for Release {
    fn drop(&mut self) {
        *self.0.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.0.1.notify_all();
    }
}

#[test]
fn cm_time_layout_and_exact_microseconds_reject_rounding_invalid_epoch_and_overflow() {
    assert_eq!(std::mem::size_of::<MediaTime>(), 24);
    assert_eq!(std::mem::offset_of!(MediaTime, epoch), 16);
    assert_eq!(
        MediaTime {
            value: 3,
            scale: 2,
            flags: 1,
            epoch: 0
        }
        .us(),
        Ok(1_500_000)
    );
    for t in [
        MediaTime::default(),
        MediaTime {
            flags: 3,
            ..MediaTime::from_us(1)
        },
        MediaTime {
            flags: 17,
            ..MediaTime::from_us(1)
        },
        MediaTime {
            value: -1,
            ..MediaTime::from_us(1)
        },
        MediaTime {
            scale: 0,
            ..MediaTime::from_us(1)
        },
        MediaTime {
            epoch: 1,
            ..MediaTime::from_us(1)
        },
        MediaTime {
            value: 1,
            scale: 3,
            flags: 1,
            epoch: 0,
        },
        MediaTime {
            value: i64::MAX,
            scale: 1,
            flags: 1,
            epoch: 0,
        },
    ] {
        assert_eq!(t.us(), Err(Error::Timing));
    }
}
#[test]
fn padded_nv12_planes_copy_exact_payload_and_reject_both_extents_before_any_write() {
    let source: Vec<u8> = (0..384).map(|n| n as u8).collect();
    let (mut y, mut uv) = (vec![0xaa; 20 * 16], vec![0xbb; 24 * 8]);
    copy_nv12(settings(), &source, &mut y, 20, &mut uv, 24).unwrap();
    for row in 0..16 {
        assert_eq!(
            &y[row * 20..row * 20 + 16],
            &source[row * 16..row * 16 + 16]
        );
        assert!(y[row * 20 + 16..(row + 1) * 20].iter().all(|n| *n == 0xaa));
    }
    for row in 0..8 {
        assert_eq!(
            &uv[row * 24..row * 24 + 16],
            &source[256 + row * 16..256 + (row + 1) * 16]
        );
        assert!(uv[row * 24 + 16..(row + 1) * 24].iter().all(|n| *n == 0xbb));
    }
    for (ys, us, yl, ul, sl) in [
        (15, 16, 256, 128, 384),
        (16, 16, 255, 128, 384),
        (16, 16, 256, 127, 384),
        (16, usize::MAX, 256, 128, 384),
        (16, 16, 256, 128, 383),
    ] {
        let (mut y, mut uv) = (vec![0xaa; yl], vec![0xbb; ul]);
        let before = (y.clone(), uv.clone());
        assert!(copy_nv12(settings(), &source[..sl], &mut y, ys, &mut uv, us).is_err());
        assert_eq!((y, uv), before);
    }
}
#[test]
fn avc_lengths_are_explicit_bounded_and_never_guessed_as_start_codes() {
    assert_eq!(
        annex_b(&[0, 0, 0, 2, 0x65, 0x80]).unwrap(),
        [0, 0, 0, 1, 0x65, 0x80]
    );
    for bytes in [
        vec![],
        vec![0, 0, 0],
        vec![0, 0, 0, 0],
        vec![0, 0, 0, 3, 0x65, 0x80],
        vec![255, 255, 255, 255, 0x65],
        vec![0, 0, 1, 0x65, 0x80],
        vec![0, 0, 0, 2, 0x65, 0x80, 1],
    ] {
        assert!(annex_b(&bytes).is_err());
    }
    assert!(annex_b(&[0, 0, 0, 1, 0x41].repeat(257)).is_err());
    assert!(annex_b(&vec![1; MAX_PACKET + 1]).is_err());
}
#[test]
fn prime_discards_probe_recreates_session_and_first_real_zero_pts_is_forced_idr() {
    let (mut c, s) = codec();
    assert!(c.description().is_err());
    assert_eq!(
        c.push(&frame(), time(0, 33333), &mut |_| panic!("unprimed sink")),
        Err(Error::State)
    );
    c.prime().unwrap();
    assert!(!c.description().unwrap().is_empty());
    {
        let s = s.lock().unwrap();
        assert_eq!(s.resets, 1);
        assert_eq!(s.inputs.len(), 1);
        assert!(s.inputs[0].1);
        assert!(s.inputs[0].2[..256].iter().all(|n| *n == 16));
        assert!(s.inputs[0].2[256..].iter().all(|n| *n == 128));
    }
    let mut packets = Vec::new();
    for t in [time(0, 33333), time(33333, 50001), time(83334, 16667)] {
        c.push(&frame(), t, &mut |p| {
            packets.push(p);
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(
        packets
            .iter()
            .map(|p| (p.timestamp_us, p.duration_us, p.key))
            .collect::<Vec<_>>(),
        [
            (0, 33333, true),
            (33333, 50001, false),
            (83334, 16667, false)
        ]
    );
    assert!(packets.iter().all(|p| p.bytes.len() == 6));
    c.finish(&mut |_| panic!("no pending tail")).unwrap();
    assert_eq!(s.lock().unwrap().drops, 1);
    assert_eq!(
        c.push(&frame(), time(100001, 1), &mut |_| Ok(())),
        Err(Error::State)
    );
    assert_eq!(c.finish(&mut |_| Ok(())), Err(Error::State));
    assert_eq!(c.prime(), Err(Error::State));
}
#[test]
fn prime_encode_complete_and_recreate_failures_never_publish_a_description() {
    for mode in 0..3 {
        let (mut c, s) = codec();
        {
            let mut s = s.lock().unwrap();
            match mode {
                0 => s.fail_encode = Some(Error::Platform("synthetic encode", -21)),
                1 => s.fail_complete = true,
                _ => s.fail_reset = true,
            };
        }
        assert!(c.prime().is_err());
        assert!(c.description().is_err());
        assert_eq!(c.prime(), Err(Error::State));
        assert_eq!(
            c.push(&frame(), time(0, 33333), &mut |_| panic!("failed probe")),
            Err(Error::State)
        );
        drop(c);
        assert_eq!(s.lock().unwrap().drops, 1);
    }
}
#[test]
fn changed_format_parameter_sets_nal_width_and_nonbaseline_never_reach_sink() {
    let faults: [fn(&mut Encoded); 6] = [
        |p| p.width = 18,
        |p| p.height = 18,
        |p| p.sps[3] = 32,
        |p| p.pps[1] ^= 1,
        |p| p.nal_width = 2,
        |p| p.sps[1] = 100,
    ];
    for fault in faults {
        let (mut c, s) = codec();
        c.prime().unwrap();
        s.lock().unwrap().mutate = Some(fault);
        assert!(
            c.push(&frame(), time(0, 33333), &mut |_| panic!("changed format"))
                .is_err()
        );
        assert!(c.description().is_err());
        assert_eq!(c.finish(&mut |_| Ok(())), Err(Error::State));
    }
}
#[test]
fn wrong_pts_duration_dts_or_missing_first_idr_fail_without_repairing_time() {
    let faults: [fn(&mut Encoded); 5] = [
        |p| p.pts.value += 1,
        |p| p.duration.value += 1,
        |p| p.dts = MediaTime::from_us(1),
        |p| p.pts.flags = 3,
        |p| p.avc[4] = 0x41,
    ];
    for fault in faults {
        let (mut c, s) = codec();
        c.prime().unwrap();
        s.lock().unwrap().mutate = Some(fault);
        assert_eq!(
            c.push(&frame(), time(0, 33333), &mut |_| panic!("bad time/key")),
            Err(Error::Timing)
        );
    }
}
#[test]
fn invalid_nv12_or_discontinuous_time_is_rejected_before_native_submission() {
    for mode in 0..2 {
        let (mut c, s) = codec();
        c.prime().unwrap();
        c.push(&frame(), time(0, 33333), &mut |_| Ok(())).unwrap();
        let before = s.lock().unwrap().inputs.len();
        let result = if mode == 0 {
            c.push(&frame()[..383], time(33333, 1), &mut |_| {
                panic!("bad bytes")
            })
        } else {
            c.push(&frame(), time(33334, 1), &mut |_| panic!("gap"))
        };
        assert_eq!(
            result,
            Err(if mode == 0 {
                Error::Input
            } else {
                Error::Timing
            })
        );
        assert_eq!(s.lock().unwrap().inputs.len(), before);
    }
}
#[test]
fn sink_failure_is_sticky_and_encoder_error_does_not_invent_an_output() {
    let (mut c, s) = codec();
    c.prime().unwrap();
    let mut count = 0;
    assert_eq!(
        c.push(&frame(), time(0, 33333), &mut |_| {
            count += 1;
            Err(Error::Sink)
        }),
        Err(Error::Sink)
    );
    assert_eq!(
        c.push(&frame(), time(33333, 1), &mut |_| {
            count += 1;
            Ok(())
        }),
        Err(Error::State)
    );
    assert_eq!(count, 1);
    let (mut c, s2) = codec();
    c.prime().unwrap();
    s2.lock().unwrap().fail_encode = Some(Error::Platform("synthetic encode", -24));
    assert_eq!(
        c.push(&frame(), time(0, 33333), &mut |_| panic!("native error")),
        Err(Error::Platform("synthetic encode", -24))
    );
    drop(c);
    assert_eq!(s2.lock().unwrap().drops, 1);
    assert_eq!(s.lock().unwrap().inputs.len(), 2);
}
#[test]
fn callback_status_drops_unknown_flags_missing_and_duplicate_samples_fail_closed() {
    for (code, flags, expected) in [
        (0, 2, Error::Bitstream),
        (0, 4, Error::Bitstream),
        (
            -123,
            0,
            Error::Platform("VideoToolbox-Ausgabecallback", -123),
        ),
    ] {
        let (callback, returned) = delivery::<u8>();
        callback.complete(code, flags, || panic!("must not retain rejected sample"));
        assert_eq!(returned.take(), Err(expected));
    }
    let (_, returned) = delivery::<u8>();
    assert_eq!(returned.take(), Err(Error::Timing));
    let (callback, returned) = delivery::<u8>();
    callback.complete(0, 0, || Err(Error::Bitstream));
    assert_eq!(returned.take(), Err(Error::Bitstream));
    let (callback, returned) = delivery::<u8>();
    callback.complete(0, 1, || Ok(7));
    callback.complete(0, 0, || panic!("duplicate retain"));
    assert_eq!(returned.take(), Err(Error::Bitstream));
}
#[test]
fn asynchronous_callback_is_owned_joined_and_old_delivery_cannot_touch_a_new_frame() {
    let (old, old_result) = delivery::<u8>();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let release = Release(gate.clone());
    let held = gate.clone();
    let cb = old.clone();
    let thread = std::thread::spawn(move || {
        let mut open = held.0.lock().unwrap();
        while !*open {
            open = held.1.wait(open).unwrap();
        }
        drop(open);
        cb.complete(0, 0, || panic!("closed old frame must not retain"));
    });
    drop(old_result);
    let (new, new_result) = delivery();
    new.complete(0, 1, || Ok(9));
    drop(release);
    thread.join().unwrap();
    assert_eq!(new_result.take(), Ok(9));
    old.complete(-333, 2, || panic!("closed"));
    let (callback, returned) = delivery();
    let t = std::thread::spawn(move || callback.complete(0, 1, || Ok(11)));
    t.join().unwrap();
    assert_eq!(returned.take(), Ok(11));
}
#[test]
fn closed_delivery_releases_retained_value_once_without_borrowing_owner_or_sink() {
    struct Value(Arc<std::sync::atomic::AtomicUsize>);
    impl Drop for Value {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::AcqRel);
        }
    }
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (callback, returned) = delivery();
    callback.complete(0, 0, || Ok(Value(count.clone())));
    drop(returned);
    drop(callback);
    assert_eq!(count.load(Ordering::Acquire), 1);
}
#[test]
fn actual_owner_join_waits_for_held_codec_destruction_on_its_own_thread() {
    let state = Arc::new(Mutex::new(State::default()));
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let release = Release(gate.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    {
        let mut s = state.lock().unwrap();
        s.close_gate = Some(gate);
        s.close_started = Some(tx);
    }
    let s = state.clone();
    let owner = std::thread::spawn(move || {
        let id = std::thread::current().id();
        let mut c = Codec::with_session(settings(), Fake(s)).unwrap();
        c.prime().unwrap();
        c.push(&frame(), time(0, 33333), &mut |_| Ok(())).unwrap();
        drop(c);
        id
    });
    let started = rx.recv_timeout(Duration::from_secs(3));
    let held = !owner.is_finished();
    drop(release);
    let id = owner.join().unwrap();
    assert!(started.is_ok() && held);
    let s = state.lock().unwrap();
    assert_eq!(s.drops, 1);
    assert!(s.threads.iter().all(|t| *t == id));
}
#[test]
fn final_complete_error_prevents_success_and_drop_still_releases_session() {
    let (mut c, s) = codec();
    c.prime().unwrap();
    c.push(&frame(), time(0, 33333), &mut |_| Ok(())).unwrap();
    s.lock().unwrap().fail_complete = true;
    assert_eq!(
        c.finish(&mut |_| panic!("no packet fabricated")),
        Err(Error::Platform("synthetic complete", -22))
    );
    assert_eq!(s.lock().unwrap().drops, 0);
    drop(c);
    assert_eq!(s.lock().unwrap().drops, 1);
}
#[test]
fn encoded_vfr_packets_enter_the_existing_durable_mp4_archive_without_probe_data() {
    use localtake_native_core::originals::{
        Archive, Clock, Codec as MediaCodec, Kind, Recording, Track,
    };
    use uuid::Uuid;
    let root = tempfile::tempdir().unwrap();
    let archive = Archive::open(root.path()).unwrap();
    let track_id = Uuid::new_v4();
    let recording = Recording {
        format_version: 1,
        recording_id: Uuid::new_v4(),
        participant_id: Uuid::new_v4(),
        participant_name: "Synthetic".into(),
        created_at: "2026-11-09T00:00:00.000Z".into(),
        app_version: "native-test".into(),
        track_ids: vec![track_id],
        track_windows: Vec::new(),
        room_id: Some(Uuid::new_v4()),
        session_name: Some("Synthetic encoder".into()),
        session_started_at: Some("2026-11-09T00:00:00.000Z".into()),
        purpose: Some("recording".into()),
    };
    let track = Track {
        format_version: 1,
        track_id,
        epoch_id: Uuid::new_v4(),
        label: "Synthetic NV12".into(),
        kind: Kind::Video,
        codec: MediaCodec::Avc,
        width: Some(16),
        height: Some(16),
        frame_rate: Some(30.0),
        bitrate: Some(100_000.0),
        sample_rate: None,
        channels: None,
        local_start_ms: 0.0,
        clock: Clock {
            id: Uuid::new_v4(),
            epoch: "synthetic-encoder".into(),
            local_ms: 0.0,
            offset_ms: 0.0,
            drift: 1.0,
            uncertainty_ms: 0.1,
            samples: 8,
        },
        settings: Default::default(),
    };
    let (mut c, _) = codec();
    c.prime().unwrap();
    let mut writer = archive
        .avc(&recording, &track, 0, 0, c.description().unwrap())
        .unwrap();
    let mut packets = Vec::new();
    for t in [time(0, 33333), time(33333, 50001), time(83334, 16667)] {
        c.push(&frame(), t, &mut |p| {
            writer
                .packet(p.timestamp_us, p.duration_us, p.key, p.bytes.clone().into())
                .map_err(|_| Error::Sink)?;
            packets.push(p.bytes);
            Ok(())
        })
        .unwrap();
    }
    c.finish(&mut |_| panic!("no hidden tail")).unwrap();
    let segment = writer.finish(|_| {}).unwrap();
    assert_eq!(segment.frame_count, Some(3));
    assert_eq!(segment.media_duration_us, 100001);
    let scanned = archive
        .scan(recording.recording_id, recording.participant_id)
        .unwrap();
    assert_eq!(scanned.segments.len(), 1);
    assert_eq!(
        scanned.issues,
        ["Kein gültiger Aufnahmeabschluss: gesicherter Teilbestand."]
    );
    assert!(!scanned.complete);
    assert!(scanned.uncommitted.is_empty());
    let file = root
        .path()
        .join("local")
        .join(recording.recording_id.to_string())
        .join(recording.participant_id.to_string())
        .join("tracks")
        .join(track_id.to_string())
        .join(track.epoch_id.to_string())
        .join(segment.file_name);
    let bytes = std::fs::read(file).unwrap();
    for packet in packets {
        assert!(bytes.windows(packet.len()).any(|b| b == packet));
    }
}
