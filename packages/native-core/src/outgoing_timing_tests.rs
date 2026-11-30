use super::*;
use ::rtc::{
    interceptor::{AttributedPacket, Registry, SenderReportBuilder, Slot},
    rtcp::{receiver_report::ReceiverReport, reception_report::ReceptionReport},
    rtp::{header::Header, packet::Packet as RtpPacket},
};

pub(super) const PRECISION_SECOND: i128 = 1 << 32;

/// Independent wire oracle for this fixture's nanosecond room clock. Recover
/// the report instant from NTP, then require its exact integer RTP position.
/// A whole-tick error is rejected even when it fits a time-error envelope.
pub(super) fn expected_report_rtp(clock: Clock, track: Track, ntp: u64) -> Option<u32> {
    let elapsed = u128::from(ntp.wrapping_sub(clock.ntp_origin));
    let second = PRECISION_SECOND as u128;
    if elapsed > 30 * second {
        return None;
    }
    let nanos = (elapsed * 1_000_000_000).div_ceil(second);
    if nanos * second / 1_000_000_000 != elapsed {
        return None;
    }
    Some(
        track
            .base
            .wrapping_add((nanos * u128::from(track.rate) / 1_000_000_000) as u32),
    )
}

/// Error relative to the common capture instant, in NTP 32.32 ticks. If c is
/// the fractional capture RTP tick and s the fractional report RTP tick,
/// mapping has error (s-c)/rate. 0 <= s < 1; c is known exactly here.
/// Two NTP LSBs cover both duration floors and signed division rounding.
pub(super) fn capture_error_bounds(capture: Duration, rate: u32) -> (i128, i128) {
    assert!(matches!(rate, 48_000 | 90_000));
    let fraction = (capture.as_nanos() * u128::from(rate) % 1_000_000_000) as i128;
    let denominator = 1_000_000_000 * i128::from(rate);
    let ceil = |n: i128| (n + denominator - 1) / denominator;
    (
        -ceil(fraction * PRECISION_SECOND) - 2,
        ceil((1_000_000_000 - fraction) * PRECISION_SECOND) + 2,
    )
}

fn config() -> Config {
    Config {
        clock: Clock {
            origin: Instant::now(),
            ntp_origin: 0xffff_fffe_8000_0000,
            cname: Uuid::new_v4(),
        },
        tracks: [
            Some(Track {
                ssrc: 17,
                rate: 48_000,
                base: u32::MAX - 100,
            }),
            Some(Track {
                ssrc: 29,
                rate: 90_000,
                base: 83,
            }),
        ],
        screen: None,
    }
}
fn tagged(now: Instant, packet: Packet) -> TaggedPacket {
    TaggedPacket {
        now,
        transport: Default::default(),
        message: AttributedPacket::new(packet),
    }
}
fn info(track: Track) -> StreamInfo {
    StreamInfo {
        ssrc: track.ssrc,
        clock_rate: track.rate,
        ..Default::default()
    }
}
fn rtp(track: Track, position: u64, sequence: u16, bytes: usize) -> Packet {
    Packet::Rtp(RtpPacket {
        header: Header {
            ssrc: track.ssrc,
            timestamp: track.timestamp(position),
            sequence_number: sequence,
            ..Default::default()
        },
        payload: vec![7; bytes].into(),
    })
}
#[test]
fn third_screen_report_uses_its_bound_ssrc_and_does_not_rewrite_camera() {
    let mut config = config();
    let screen = Track {
        ssrc: 43,
        rate: 90_000,
        base: u32::MAX - 10,
    };
    config.screen = Some(screen);
    let mut reports = Reports::new(config);
    reports.bind_local_stream(&info(screen));
    let original = SenderReport {
        ssrc: config.tracks[1].unwrap().ssrc,
        ntp_time: 3,
        rtp_time: 4,
        ..Default::default()
    };
    let mut packets: Vec<Box<dyn ::rtc::rtcp::Packet>> = vec![
        Box::new(SenderReport {
            ssrc: screen.ssrc,
            ntp_time: 1,
            rtp_time: 2,
            ..Default::default()
        }),
        Box::new(original.clone()),
    ];
    let now = config.clock.origin + Duration::from_nanos(2_123_456_789);
    reports.correct(&mut packets, now);
    let actual = packets[0].as_any().downcast_ref::<SenderReport>().unwrap();
    let expected = config.clock.pair(screen, now).unwrap();
    assert_eq!((actual.ntp_time, actual.rtp_time), expected);
    assert_eq!(
        expected_report_rtp(config.clock, screen, actual.ntp_time),
        Some(actual.rtp_time)
    );
    let camera = packets[1].as_any().downcast_ref::<SenderReport>().unwrap();
    assert_eq!(
        (camera.ntp_time, camera.rtp_time),
        (original.ntp_time, original.rtp_time)
    );
    let description = packets[2]
        .as_any()
        .downcast_ref::<SourceDescription>()
        .unwrap();
    assert_eq!(description.chunks.len(), 1);
    assert_eq!(description.chunks[0].source, screen.ssrc);
    reports.unbind_local_stream(&info(screen));
    let prior = actual.clone();
    let mut packets: Vec<Box<dyn ::rtc::rtcp::Packet>> = vec![Box::new(prior.clone())];
    reports.correct(&mut packets, now + Duration::from_secs(2));
    let unbound = packets[0].as_any().downcast_ref::<SenderReport>().unwrap();
    assert_eq!(
        (unbound.ntp_time, unbound.rtp_time),
        (prior.ntp_time, prior.rtp_time)
    );
}
#[test]
fn fixed_point_capture_clock_handles_fractions_random_offsets_rtp_wrap_and_ntp_era() {
    let config = config();
    for duration in [
        Duration::ZERO,
        Duration::from_nanos(123_456_789),
        Duration::from_millis(1500),
        Duration::from_secs(100_000),
    ] {
        for track in config.tracks.into_iter().flatten() {
            let (ntp, rtp) = config
                .clock
                .pair(track, config.clock.origin + duration)
                .unwrap();
            // Independent integer oracle, no floats or per-packet wall clock.
            let fraction =
                (u128::from(duration.subsec_nanos()) * (1u128 << 32) / 1_000_000_000) as u64;
            assert_eq!(
                ntp,
                config
                    .clock
                    .ntp_origin
                    .wrapping_add((duration.as_secs() << 32) | fraction)
            );
            let ticks = (duration.as_secs() * u64::from(track.rate)
                + u64::from(duration.subsec_nanos()) * u64::from(track.rate) / 1_000_000_000)
                as u32;
            assert_eq!(rtp, track.base.wrapping_add(ticks));
        }
    }
    assert_eq!(
        config
            .clock
            .pair(
                config.tracks[0].unwrap(),
                config.clock.origin + Duration::from_millis(1500)
            )
            .unwrap()
            .0,
        0
    );
    assert!(
        config
            .clock
            .pair(
                config.tracks[0].unwrap(),
                config.clock.origin - Duration::from_millis(1)
            )
            .is_none()
    );
}

#[test]
fn independent_report_phases_can_exceed_25us_with_the_same_capture_instant() {
    let config = config();
    let captured = config.clock.origin + Duration::from_nanos(20_834);
    let link = Uuid::new_v4();
    let times = config.tracks.map(|track| {
        let track = track.unwrap();
        let mut mapper = crate::media_clock::Mapper::new(track.rate, link);
        mapper.bind(track.ssrc);
        mapper.cname(track.ssrc, b"same-capture-clock");
        // A nanosecond before the next audio tick, exactly on a video tick.
        // Reports are independent. Neither packet write time nor a device is
        // involved; exercise the actual sender pair and receiver mapper.
        let phase = if track.rate == 48_000 { 20_833 } else { 0 };
        for second in [1, 2] {
            let reported =
                config.clock.origin + Duration::from_secs(second) + Duration::from_nanos(phase);
            let (ntp, rtp) = config.clock.pair(track, reported).unwrap();
            mapper.report(track.ssrc, ntp, rtp, reported);
        }
        let ticks = (20_834u64 * u64::from(track.rate) / 1_000_000_000) as u32;
        mapper
            .map(
                track.timestamp(u64::from(ticks)),
                captured + Duration::from_secs(3),
            )
            .unwrap()
    });
    let delta = times[0].difference_us(times[1]).unwrap();
    assert_eq!(delta, 30, "quantized A/V difference in whole microseconds");
    println!(
        "deterministic sender-clock counterexample: capture_ns=20834, audio_report_phase_ns=20833, video_report_phase_ns=0, delta_us={delta}"
    );
}

#[test]
fn capture_phase_bounds_cover_independent_report_rounding_and_exclude_write_skew() {
    let config = config();
    let phases = [0, 1, 5_555, 11_110, 11_111, 20_832, 20_833, 166_666];
    let mut checked = 0;
    for nanos in (0..166_667).step_by(137) {
        let capture = Duration::from_nanos(nanos);
        let expected = config
            .clock
            .ntp_origin
            .wrapping_add((u128::from(nanos) * PRECISION_SECOND as u128 / 1_000_000_000) as u64);
        for track in config.tracks.into_iter().flatten() {
            let (lower, upper) = capture_error_bounds(capture, track.rate);
            let captured_rtp = track.timestamp(nanos * u64::from(track.rate) / 1_000_000_000);
            for phase in phases {
                let report_time =
                    config.clock.origin + Duration::from_secs(2) + Duration::from_nanos(phase);
                let (ntp, rtp) = config.clock.pair(track, report_time).unwrap();
                assert_eq!(expected_report_rtp(config.clock, track, ntp), Some(rtp));
                let ticks = i128::from(captured_rtp.wrapping_sub(rtp) as i32);
                let recovered =
                    ntp.wrapping_add((ticks * PRECISION_SECOND / i128::from(track.rate)) as u64);
                let error = i128::from(recovered.wrapping_sub(expected) as i64);
                assert!(
                    (lower..=upper).contains(&error),
                    "capture_ns={nanos}, report_phase_ns={phase}, rate={}, error_ntp={error}, bounds={lower}..={upper}",
                    track.rate
                );
                // The observed 40/220-ms write-clock defect must remain far
                // outside the derived envelope, in either direction.
                for skew_ms in [-220, -40, 40, 220] {
                    let corrupt = error + skew_ms * PRECISION_SECOND / 1000;
                    assert!(!(lower..=upper).contains(&corrupt));
                }
                checked += 1;
            }
        }
    }
    println!(
        "sender-clock phase grid: {checked} exact pairs/bounds, four rejected write-clock skews each"
    );
}

#[test]
fn exact_wire_oracle_rejects_single_tick_wrong_clock_and_non_grid_pairs() {
    let config = config();
    for track in config.tracks.into_iter().flatten() {
        let now = config.clock.origin + Duration::from_nanos(2_123_456_789);
        let (ntp, rtp) = config.clock.pair(track, now).unwrap();
        assert_eq!(expected_report_rtp(config.clock, track, ntp), Some(rtp));
        for wrong in [rtp.wrapping_sub(1), rtp.wrapping_add(1)] {
            assert_ne!(expected_report_rtp(config.clock, track, ntp), Some(wrong));
        }
        assert_eq!(
            expected_report_rtp(config.clock, track, ntp.wrapping_add(1)),
            None
        );
        for delay in [40u64, 220] {
            let write_rtp = rtp.wrapping_add((delay * u64::from(track.rate) / 1000) as u32);
            assert_ne!(
                expected_report_rtp(config.clock, track, ntp),
                Some(write_rtp)
            );
            let wrong_clock = ntp.wrapping_add((delay << 32) / 1000);
            assert_ne!(
                expected_report_rtp(config.clock, track, wrong_clock),
                Some(rtp)
            );
        }
    }
}

#[test]
fn generated_reports_use_capture_time_despite_different_audio_and_video_write_delays() {
    let config = config();
    let captured = config.clock.origin + Duration::from_secs(3);
    let now = captured + Duration::from_millis(1500);
    for corrected in [false, true] {
        let mut registry =
            Registry::new().with(Slot::SenderReport, SenderReportBuilder::new().build());
        if corrected {
            registry = registry.with(Slot::from(10_500), Reports::new(config));
        }
        let mut chain = registry.build();
        assert!(chain.poll_timeout().is_none());
        for (index, delay) in [40u64, 220].into_iter().enumerate() {
            let track = config.tracks[index].unwrap();
            chain.bind_local_stream(&info(track));
            chain
                .handle_write(tagged(
                    captured + Duration::from_millis(delay),
                    rtp(track, u64::from(track.rate) * 3, 1, 31 + index),
                ))
                .unwrap();
            assert!(matches!(
                chain.poll_write().unwrap().message.packet,
                Packet::Rtp(_)
            ));
        }
        chain.handle_timeout(now).unwrap();
        let mut reports = 0;
        while let Some(message) = chain.poll_write() {
            let Packet::Rtcp(packets) = message.message.packet else {
                panic!("expected SR");
            };
            let report = packets[0].as_any().downcast_ref::<SenderReport>().unwrap();
            let index = usize::from(report.ssrc == 29);
            let track = config.tracks[index].unwrap();
            let expected = track.timestamp(u64::from(track.rate) * 9 / 2);
            if corrected {
                assert_eq!(report.rtp_time, expected);
                assert_eq!(report.ntp_time, 3u64 << 32);
                let sdes = packets[1]
                    .as_any()
                    .downcast_ref::<SourceDescription>()
                    .unwrap();
                assert_eq!(sdes.chunks.len(), 1);
                assert_eq!(sdes.chunks[0].source, track.ssrc);
                assert_eq!(
                    sdes.chunks[0].items[0].text.as_ref(),
                    config.clock.cname.to_string().as_bytes()
                );
            } else {
                // The unmodified library uses write time. Demonstrate the
                // specific 40/220-ms offset rather than merely testing a setter.
                assert_eq!(expected.wrapping_sub(report.rtp_time), [1920, 19800][index]);
                assert_eq!(packets.len(), 1);
            }
            assert_eq!(
                (report.packet_count, report.octet_count),
                (1, 31 + index as u32)
            );
            reports += 1;
        }
        assert_eq!(reports, 2);
        assert_eq!(chain.poll_timeout(), Some(now + Duration::from_secs(1)));
    }
}

#[test]
fn only_bound_matching_local_ssrcs_are_corrected_and_other_report_fields_survive() {
    let config = config();
    let mut reports = Reports::new(config);
    let audio = config.tracks[0].unwrap();
    let foreign = SenderReport {
        ssrc: 99,
        ntp_time: 101,
        rtp_time: 102,
        ..Default::default()
    };
    let original = SenderReport {
        ssrc: audio.ssrc,
        ntp_time: 1,
        rtp_time: 2,
        packet_count: u32::MAX,
        octet_count: 700,
        reports: vec![ReceptionReport {
            ssrc: 123,
            fraction_lost: 7,
            ..Default::default()
        }],
        profile_extensions: vec![8, 9, 10, 11].into(),
    };
    let now = config.clock.origin + Duration::from_secs(2);
    for bind in [false, true] {
        if bind {
            reports.bind_local_stream(&info(audio));
        }
        let mut packets: Vec<Box<dyn ::rtc::rtcp::Packet>> = vec![
            Box::new(original.clone()),
            Box::new(foreign.clone()),
            Box::new(ReceiverReport::default()),
        ];
        reports.correct(&mut packets, now);
        let got = packets[0].as_any().downcast_ref::<SenderReport>().unwrap();
        assert_eq!((got.packet_count, got.octet_count), (u32::MAX, 700));
        assert_eq!(got.reports, original.reports);
        assert_eq!(got.profile_extensions, original.profile_extensions);
        assert_eq!(
            packets[1].as_any().downcast_ref::<SenderReport>().unwrap(),
            &foreign
        );
        assert!(packets[2].as_any().is::<ReceiverReport>());
        assert_eq!(packets.len(), if bind { 4 } else { 3 });
        assert_eq!(got.rtp_time != 2, bind);
    }
    reports.unbind_local_stream(&info(audio));
    let mut packets: Vec<Box<dyn ::rtc::rtcp::Packet>> = vec![Box::new(original.clone())];
    reports.correct(&mut packets, now);
    assert_eq!(packets.len(), 1);
    assert_eq!(
        packets[0].as_any().downcast_ref::<SenderReport>().unwrap(),
        &original
    );
    let mut wrong = info(audio);
    wrong.clock_rate = 90_000;
    reports.bind_local_stream(&wrong);
    reports.correct(&mut packets, now);
    assert_eq!(packets.len(), 1);
    reports.bind_local_stream(&info(audio));
    reports.correct(&mut packets, now);
    assert_eq!(packets.len(), 2);
}

#[test]
fn cname_is_shared_across_media_and_links_without_duplicating_existing_chunks() {
    let config = config();
    let mut reports = Reports::new(config);
    for track in config.tracks.into_iter().flatten() {
        reports.bind_local_stream(&info(track));
    }
    let mut packets: Vec<Box<dyn ::rtc::rtcp::Packet>> = config
        .tracks
        .into_iter()
        .flatten()
        .map(|t| {
            Box::new(SenderReport {
                ssrc: t.ssrc,
                ..Default::default()
            }) as Box<dyn ::rtc::rtcp::Packet>
        })
        .collect();
    packets.push(Box::new(SourceDescription {
        chunks: vec![SourceDescriptionChunk {
            source: 17,
            items: vec![
                SourceDescriptionItem {
                    sdes_type: SdesType::SdesCname,
                    text: b"old".as_slice().into(),
                },
                SourceDescriptionItem {
                    sdes_type: SdesType::SdesTool,
                    text: b"keep".as_slice().into(),
                },
            ],
        }],
    }));
    reports.correct(&mut packets, config.clock.origin + Duration::from_secs(1));
    assert_eq!(packets.len(), 4);
    reports.correct(&mut packets, config.clock.origin + Duration::from_secs(2));
    assert_eq!(packets.len(), 4);
    let mut sources = Vec::new();
    for packet in &packets {
        if let Some(sdes) = packet.as_any().downcast_ref::<SourceDescription>() {
            for chunk in &sdes.chunks {
                let names: Vec<_> = chunk
                    .items
                    .iter()
                    .filter(|i| i.sdes_type == SdesType::SdesCname)
                    .collect();
                assert_eq!(names.len(), 1);
                assert_eq!(
                    names[0].text.as_ref(),
                    config.clock.cname.to_string().as_bytes()
                );
                sources.push(chunk.source);
            }
        }
    }
    sources.sort();
    assert_eq!(sources, [17, 29]);
    assert_eq!(
        packets[2]
            .as_any()
            .downcast_ref::<SourceDescription>()
            .unwrap()
            .chunks[0]
            .items[0]
            .text
            .as_ref(),
        b"keep"
    );
    let same_room = Config {
        clock: config.clock,
        tracks: [Some(Track::new(40, 48_000)), None],
        screen: None,
    };
    let later = config.clock.origin + Duration::from_secs(7);
    assert_eq!(
        same_room
            .clock
            .pair(same_room.tracks[0].unwrap(), later)
            .unwrap()
            .0,
        config
            .clock
            .pair(config.tracks[1].unwrap(), later)
            .unwrap()
            .0
    );
    assert_ne!(Clock::new(Instant::now()).cname, config.clock.cname);
    let mut room = crate::SessionClock::new();
    let before_retry = room.sender_clock;
    room.welcome("first-coordinator");
    room.disconnected();
    room.welcome("replacement-coordinator");
    assert_eq!(before_retry.cname, room.sender_clock.cname);
    let now = Instant::now();
    assert_eq!(
        before_retry.pair(config.tracks[0].unwrap(), now),
        room.sender_clock.pair(config.tracks[0].unwrap(), now)
    );
    assert_ne!(
        crate::SessionClock::new().sender_clock.cname,
        room.sender_clock.cname
    );
}

#[test]
fn rtp_inbound_control_attributes_and_queues_keep_their_existing_bounds() {
    let config = config();
    let mut reports = Reports::new(config);
    let packet = rtp(config.tracks[0].unwrap(), 123, 1, 12);
    reports
        .handle_write(tagged(config.clock.origin, packet.clone()))
        .unwrap();
    assert_eq!(reports.poll_write().unwrap().message.packet, packet);
    let mut carrier = tagged(config.clock.origin, Packet::Rtcp(vec![]));
    carrier
        .message
        .add(::rtc::interceptor::Attribute::DeliverToApplication);
    reports.handle_read(carrier).unwrap();
    let carrier = reports.poll_read().unwrap();
    assert!(
        carrier
            .message
            .has(&::rtc::interceptor::Attribute::DeliverToApplication)
    );
    assert!(matches!(carrier.message.packet, Packet::Rtcp(p) if p.is_empty()));
    for _ in 0..8 {
        reports
            .handle_write(tagged(config.clock.origin, packet.clone()))
            .unwrap();
        reports
            .handle_read(tagged(config.clock.origin, packet.clone()))
            .unwrap();
    }
    assert!(
        reports
            .handle_write(tagged(config.clock.origin, packet.clone()))
            .is_err()
    );
    assert!(
        reports
            .handle_read(tagged(config.clock.origin, packet))
            .is_err()
    );
    for _ in 0..8 {
        assert!(reports.poll_write().is_some());
        assert!(reports.poll_read().is_some());
    }
    assert!(reports.poll_write().is_none());
    assert!(reports.poll_read().is_none());
}
