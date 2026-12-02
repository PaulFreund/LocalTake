use super::*;
fn ntp(seconds: u32, millis: u32) -> u64 {
    (u64::from(seconds) << 32).wrapping_add((u64::from(millis) << 32) / 1000)
}
#[test]
fn sender_wall_clock_converts_from_ntp_to_unix_micros() {
    let at = |seconds: u32, millis: u32| SenderTime {
        link: Uuid::new_v4(),
        cname: [1; 32],
        ntp: ntp(seconds, millis),
    };
    // 2026-12-02T00:00:00Z is Unix 1_796_169_600 (+ 2_208_988_800 NTP offset).
    let unix = at(1_796_169_600 + 2_208_988_800, 500).unix_micros().unwrap();
    assert!((unix - 1_796_169_600_500_000).abs() <= 1);
    assert!(at(1000, 0).unix_micros().is_none());
}
#[test]
fn fractional_audio_positions_keep_nominal_time_through_rtp_and_ntp_wrap() {
    let sender = SenderTime {
        link: Uuid::new_v4(),
        cname: [7; 32],
        ntp: u64::MAX - 1000,
    };
    let first = SampleTime {
        timestamp: u32::MAX - 10,
        fraction: 0.75,
        sender_time: Some(sender),
    };
    let last = first.advance(959. * 1.0007).unwrap();
    assert!(last.timestamp < 1000);
    assert!((last.distance(first).unwrap() - 959. * 1.0007).abs() < 1e-9);
    assert!(
        (last.sender_time.unwrap().difference_us(sender).unwrap() as f64
            - 959. * 1.0007 / 48000. * 1e6)
            .abs()
            <= 1.
    );
    let continuous = first.advance(960.).unwrap().advance(0.37).unwrap();
    assert!((continuous.distance(first).unwrap() - 960.37).abs() < 1e-9);
    assert!((first.distance(continuous).unwrap() + 960.37).abs() < 1e-9);
    let mut foreign = sender;
    foreign.link = Uuid::new_v4();
    assert!(last.sender_time.unwrap().difference_us(foreign).is_none());
    for invalid in [f64::NAN, f64::INFINITY, -0.01, 480001.] {
        assert!(first.advance(invalid).is_none());
        assert!(sender.advance_audio(invalid).is_none());
    }
    for fraction in [f64::NAN, f64::INFINITY, -0.1, 1.] {
        let invalid = SampleTime { fraction, ..first };
        assert!(invalid.advance(1.).is_none() && invalid.distance(first).is_none());
    }
}

#[test]
fn written_audio_preserves_coherent_clock_pairs_and_rejects_mismatched_endpoints() {
    use crate::playback::{Audio, OutputSpan};
    let audio = Audio::available();
    audio.set_enabled(true);
    let source = audio.source(Uuid::new_v4()).unwrap();
    let revision = audio.state().revision;
    let batch = audio.take(revision).unwrap().pop().unwrap();
    let sender = SenderTime {
        link: Uuid::new_v4(),
        cname: [5; 32],
        ntp: ntp(500, 0),
    };
    let first = SampleTime {
        timestamp: u32::MAX - 100,
        fraction: 0.37,
        sender_time: Some(sender),
    };
    let span = OutputSpan {
        peer: batch.peer,
        stream: batch.stream,
        frames: 960,
        first,
        last: first.advance(959. * 0.9993).unwrap(),
        received: Instant::now(),
    };
    audio.written(revision, 960, vec![span.clone()]);
    assert!(
        audio.state().written.is_empty(),
        "an unopened output has no write receipt"
    );
    audio.ready(revision);
    audio.written(revision, 960, vec![span.clone()]);
    let state = audio.state();
    assert_eq!(state.written.len(), 1);
    assert_eq!(state.written[0].span.first, first);
    assert!(state.written[0].accepted >= span.received);
    let position = first.advance(480.).unwrap();
    audio.head(
        revision,
        Some(crate::playback::OutputHead {
            device: Some(crate::playback::DeviceHead {
                clock: crate::playback::DevicePosition {
                    ticks: 240,
                    frequency: 48000,
                    qpc: 1,
                    observed: Instant::now(),
                    uncertainty: Duration::ZERO,
                },
                continuous: true,
                sources: vec![crate::playback::OutputPoint {
                    peer: batch.peer,
                    stream: batch.stream,
                    position: first.advance(240.).unwrap(),
                    received: span.received,
                }],
            }),
            frame: 480,
            queued: 480,
            observed: Instant::now(),
            uncertainty: Duration::ZERO,
            sources: vec![crate::playback::OutputPoint {
                peer: batch.peer,
                stream: batch.stream,
                position,
                received: span.received,
            }],
        }),
    );
    assert_eq!(
        audio.state().head.unwrap().sources[0].position.sender_time,
        position.sender_time
    );
    assert_eq!(
        audio.state().head.unwrap().device.unwrap().sources[0]
            .position
            .sender_time,
        first.advance(240.).unwrap().sender_time
    );
    for kind in 0..3 {
        let mut bad = span.clone();
        match kind {
            0 => bad.last.sender_time = None,
            1 => bad.last.sender_time.as_mut().unwrap().cname = [6; 32],
            _ => bad.last.sender_time = sender.advance_audio(2000.),
        }
        audio.written(revision, 960, vec![bad]);
        assert!(audio.state().written.is_empty(), "invalid pair {kind}");
    }
    audio.written(revision, 960, vec![span]);
    drop(source);
    assert!(audio.state().written.is_empty());
    assert!(audio.state().head.unwrap().sources.is_empty());
    assert!(
        audio
            .state()
            .head
            .unwrap()
            .device
            .unwrap()
            .sources
            .is_empty()
    );
}
fn ready(rate: u32, link: Uuid, ssrc: u32, base: u32, at: Instant) -> Mapper {
    let mut m = Mapper::new(rate, link);
    m.bind(ssrc);
    m.cname(ssrc, b"synthetic common clock");
    m.report(ssrc, ntp(500, 0), base, at);
    assert!(m.map(base, at).is_none(), "one report is provisional");
    m.report(
        ssrc,
        ntp(501, 0),
        base.wrapping_add(rate),
        at + Duration::from_secs(1),
    );
    m
}
#[test]
fn independent_random_rtp_bases_and_rates_map_to_the_same_sender_clock() {
    let at = Instant::now();
    let link = Uuid::new_v4();
    let audio = ready(48_000, link, 1, u32::MAX - 17_000, at);
    let video = ready(90_000, link, 2, 923_173, at);
    let now = at + Duration::from_secs(2);
    let a = audio
        .map((u32::MAX - 17_000).wrapping_add(72_000), now)
        .unwrap();
    let v = video.map(923_173 + 135_000, now).unwrap();
    assert_eq!(a.difference_us(v), Some(0));
    let later = video.map(923_173 + 144_000, now).unwrap();
    assert!((later.difference_us(a).unwrap() - 100_000).abs() <= 1);
    assert!((a.difference_us(later).unwrap() + 100_000).abs() <= 1);
}
#[test]
fn ntp_era_and_rtp_wrap_use_modular_differences_without_wall_clock_conversion() {
    let at = Instant::now();
    let mut m = Mapper::new(48_000, Uuid::new_v4());
    m.bind(7);
    m.cname(7, b"clock");
    let base = u32::MAX - 100;
    m.report(7, ntp(u32::MAX, 500), base, at);
    m.report(
        7,
        ntp(0, 500),
        base.wrapping_add(48_000),
        at + Duration::from_secs(1),
    );
    let before = m
        .map(base.wrapping_add(12_000), at + Duration::from_secs(1))
        .unwrap();
    let after = m
        .map(base.wrapping_add(60_000), at + Duration::from_secs(1))
        .unwrap();
    assert_eq!(after.difference_us(before), Some(1_000_000));
}
#[test]
fn missing_identity_wrong_ssrc_duplicates_and_old_reports_cannot_make_a_clock() {
    let at = Instant::now();
    let mut m = Mapper::new(90_000, Uuid::new_v4());
    m.report(1, ntp(500, 0), 100, at); // unbound
    m.bind(1);
    m.cname(2, b"other");
    m.cname(1, b"");
    m.cname(1, &[1; 256]);
    m.report(2, ntp(500, 0), 100, at);
    m.report(1, ntp(501, 0), 90_100, at);
    m.report(1, ntp(501, 0), 800_000, at); // duplicate
    m.report(1, ntp(500, 0), 900_000, at); // reordered
    assert!(m.map(90_100, at).is_none());
    m.cname(1, b"clock");
    assert!(m.map(90_100, at).is_none()); // identity alone is insufficient
    m.report(1, ntp(502, 0), 180_100, at + Duration::from_secs(1));
    assert!(m.map(180_100, at + Duration::from_secs(1)).is_some());
}
#[test]
fn expiry_clock_steps_rebind_and_cname_changes_require_fresh_consistent_pairs() {
    let at = Instant::now();
    let mut m = ready(48_000, Uuid::new_v4(), 1, 100, at);
    let now = at + Duration::from_secs(2);
    assert!(m.map(48_100, now).is_some());
    assert!(m.map(48_100, at + Duration::from_secs(12)).is_none());
    assert!(m.map(48_100 + 48_000 * 11, now).is_none());
    assert!(m.map(48_100, at).is_none(), "future receipt is not fresh");
    m.report(1, ntp(502, 0), 900_000, now); // RTP clock step
    assert!(m.map(900_000, now).is_none());
    m.report(1, ntp(503, 0), 948_000, now + Duration::from_secs(1));
    assert!(m.map(948_000, now + Duration::from_secs(1)).is_some());
    m.cname(1, b"replacement clock");
    assert!(m.map(948_000, now + Duration::from_secs(1)).is_none());
    m.report(1, ntp(504, 0), 996_000, now + Duration::from_secs(2));
    m.report(1, ntp(505, 0), 1_044_000, now + Duration::from_secs(3));
    assert!(m.map(1_044_000, now + Duration::from_secs(3)).is_some());
    m.report(1, 0, 1_044_000, now + Duration::from_secs(3));
    assert!(m.map(1_044_000, now + Duration::from_secs(3)).is_none());
    m.bind(2);
    m.report(2, ntp(506, 0), 100, now + Duration::from_secs(4));
    m.report(2, ntp(507, 0), 48_100, now + Duration::from_secs(5));
    assert!(m.map(48_100, now + Duration::from_secs(5)).is_none()); // CNAME cleared
}
#[test]
fn unrelated_links_cnames_and_distant_sender_times_are_never_paired() {
    let at = Instant::now();
    let link = Uuid::new_v4();
    let a = ready(48_000, link, 1, 0, at)
        .map(48_000, at + Duration::from_secs(1))
        .unwrap();
    let b = ready(48_000, Uuid::new_v4(), 1, 0, at)
        .map(48_000, at + Duration::from_secs(1))
        .unwrap();
    assert!(a.difference_us(b).is_none());
    let mut c = a;
    c.cname = Sha256::digest(b"different").into();
    assert!(a.difference_us(c).is_none());
    c = a;
    c.ntp = c.ntp.wrapping_add(11 << 32);
    assert!(a.difference_us(c).is_none());
}
#[test]
fn timed_media_and_current_status_are_fenced_by_source_revision_and_shutdown() {
    let at = Instant::now();
    let time = ready(48_000, Uuid::new_v4(), 1, 0, at).map(48_000, at + Duration::from_secs(1));
    let peer = Uuid::new_v4();
    let audio = crate::playback::Audio::available();
    audio.set_enabled(true);
    let source = audio.source(peer).unwrap();
    source.packet_timed(1, 48_000, &[0xf8], time);
    let state = audio.state();
    assert_eq!(state.timing[0].mapped, 1);
    let batch = audio.take(state.revision).unwrap().pop().unwrap();
    assert_eq!(batch.packets[0].sender_time, time);
    audio.set_enabled(false);
    assert!(audio.state().timing[0].latest.is_none());
    audio.set_enabled(true);
    let replacement = audio.source(peer).unwrap();
    source.packet_timed(2, 48_960, &[0xf8], time);
    drop(source);
    assert_eq!(audio.state().timing[0].mapped, 0);
    replacement.packet(3, 49_920, &[0xf8]);
    assert_eq!(audio.state().timing[0].unmapped, 1);
    audio.close();
    assert!(audio.state().timing.is_empty());

    let video = crate::incoming_video::Video::available();
    let source = video.source(peer).unwrap();
    let revision = video.state().revision;
    assert!(source.submit(
        revision,
        crate::incoming_video::Unit {
            timestamp: 90_000,
            key: true,
            received: at,
            sender_time: time,
            bytes: vec![1],
        }
    ));
    assert_eq!(video.state().timing[0].mapped, 1);
    let unit = video.take(revision).unwrap().pop().unwrap().unit.unwrap();
    assert_eq!(unit.sender_time, time);
    video.set_enabled(false);
    assert!(video.state().timing[0].latest.is_none());
    video.close();
    assert!(video.state().timing.is_empty());
}

#[test]
fn decoded_frame_timing_survives_publication_and_cannot_refresh_stale_or_retired_pixels() {
    use crate::incoming_video::{Frame, FrameTiming, Unit, Video};
    let now = Instant::now();
    let time = ready(90_000, Uuid::new_v4(), 1, 0, now).map(90_000, now + Duration::from_secs(1));
    assert!(time.is_some());
    let v = Video::available();
    let peer = Uuid::new_v4();
    let source = v.source(peer).unwrap();
    let revision = v.state().revision;
    assert!(source.submit(
        revision,
        Unit {
            timestamp: 77,
            received: now,
            sender_time: time,
            key: true,
            bytes: vec![1]
        }
    ));
    let batch = v.take(revision).unwrap().pop().unwrap();
    let frame = |received, value| Frame {
        width: 16,
        height: 16,
        rgb: vec![value; 768],
        monochrome: true,
        timing: Some(FrameTiming {
            timestamp: 77,
            received,
            sender_time: time,
        }),
        presentation: None,
    };
    v.publish(peer, batch.stream, revision, batch.epoch, frame(now, 80));
    let original = v.state().rows[0].frame.clone().unwrap();
    assert_eq!(original.timing.unwrap().sender_time, time);
    assert_eq!(original.timing.unwrap().timestamp, 77);
    v.publish(
        peer,
        batch.stream,
        revision,
        batch.epoch,
        frame(now - Duration::from_millis(251), 90),
    );
    assert!(std::sync::Arc::ptr_eq(
        &original,
        v.state().rows[0].frame.as_ref().unwrap()
    ));
    v.publish(
        peer,
        batch.stream,
        revision,
        batch.epoch,
        frame(now + Duration::from_secs(1), 90),
    );
    assert!(std::sync::Arc::ptr_eq(
        &original,
        v.state().rows[0].frame.as_ref().unwrap()
    ));
    source.lost();
    v.publish(
        peer,
        batch.stream,
        revision,
        batch.epoch,
        frame(Instant::now(), 90),
    );
    // Loss freezes the last picture; the stale epoch cannot replace it.
    assert!(std::sync::Arc::ptr_eq(
        &original,
        v.state().rows[0].frame.as_ref().unwrap()
    ));
    let replacement = v.source(peer).unwrap();
    assert!(replacement.submit(
        revision,
        Unit {
            timestamp: 90,
            received: Instant::now(),
            sender_time: time,
            key: true,
            bytes: vec![1]
        }
    ));
    v.publish(
        peer,
        batch.stream,
        revision,
        batch.epoch,
        frame(Instant::now(), 90),
    );
    assert!(v.state().rows[0].frame.is_none());
    v.set_enabled(false);
    assert!(v.state().rows[0].frame.is_none());
    v.close();
    assert!(v.state().rows.is_empty());
}
