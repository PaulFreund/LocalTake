//! Real loopback ICE/DTLS/SRTP/SRTCP; no devices, codecs or render endpoint.
use super::tests::{PRECISION_SECOND, capture_error_bounds, expected_report_rtp};
use crate::{
    outgoing_timing::{Clock, Config, Track},
    rtc::{Event, Link},
};
use ::rtc::{
    rtcp::{
        sender_report::SenderReport,
        source_description::{SdesType, SourceDescription},
    },
    rtp::{header::Header, packet::Packet},
    rtp_transceiver::rtp_sender::{RTCRtpCodecParameters, RtpCodecKind},
};
use futures_util::FutureExt;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use webrtc::{
    media_stream::{
        track_local::TrackLocal,
        track_remote::{TrackRemote, TrackRemoteEvent},
    },
    peer_connection::{MediaEngine, RTCConfigurationBuilder, RTCPeerConnectionState},
    rtp_transceiver::RTCRtpTransceiverDirection as Direction,
};

async fn media(outputs: &[Arc<dyn TrackLocal>; 3]) -> MediaEngine {
    let mut media = MediaEngine::default();
    for (index, output) in outputs.iter().take(2).enumerate() {
        media
            .register_codec(
                RTCRtpCodecParameters {
                    rtp_codec: output.codings().await[0].codec.clone(),
                    payload_type: if index == 0 { 111 } else { 96 },
                },
                if index == 0 {
                    RtpCodecKind::Audio
                } else {
                    RtpCodecKind::Video
                },
            )
            .unwrap();
    }
    media
}
struct Received {
    mapper: crate::media_clock::Mapper,
    stamp: Option<u32>,
    reports: usize,
    cname: bool,
    recovered_ntp: Option<u64>,
    last_report: Option<(u64, u32)>,
}
impl Received {
    fn event(&mut self, event: TrackRemoteEvent, track: Track, clock: Clock) {
        match event {
            TrackRemoteEvent::OnRtpPacket(packet) => {
                assert_eq!(packet.header.ssrc, track.ssrc);
                self.mapper.bind(packet.header.ssrc);
                self.stamp = Some(packet.header.timestamp);
            }
            TrackRemoteEvent::OnRtcpPacket(packets) => {
                for packet in &packets {
                    if let Some(report) = packet.as_any().downcast_ref::<SenderReport>() {
                        assert_eq!(report.ssrc, track.ssrc);
                        assert_eq!(
                            Some(report.rtp_time),
                            expected_report_rtp(clock, track, report.ntp_time),
                            "exact wire SR pair: rate={}, ntp={}, rtp={}",
                            track.rate,
                            report.ntp_time,
                            report.rtp_time
                        );
                        self.last_report = Some((report.ntp_time, report.rtp_time));
                        // The application tap deliberately removes counters;
                        // their preservation is checked at the actual chain.
                        if let Some(stamp) = self.stamp {
                            let ticks = report.rtp_time.wrapping_sub(stamp) as i32;
                            self.recovered_ntp = Some(report.ntp_time.wrapping_sub(
                                (i128::from(ticks) * PRECISION_SECOND / i128::from(track.rate))
                                    as u64,
                            ));
                        }
                        self.reports += 1;
                    }
                    if let Some(sdes) = packet.as_any().downcast_ref::<SourceDescription>() {
                        self.cname |= sdes.chunks.iter().any(|c| {
                            c.source == track.ssrc
                                && c.items.iter().any(|i| i.sdes_type == SdesType::SdesCname)
                        });
                    }
                }
                crate::rtcp_timing::update(&mut self.mapper, &packets);
            }
            _ => {}
        }
    }
}
#[tokio::test]
async fn sender_reports_cross_srtcp_with_shared_capture_time_in_both_sdp_roles() {
    for offerer in [true, false] {
        let origin = Instant::now();
        let clock = Clock::new(origin);
        let outputs = crate::mesh::outputs(true, true, &clock.cname.to_string());
        let config = Config {
            clock,
            tracks: [
                Some(Track::new(outputs[0].ssrcs().await[0], 48_000)),
                Some(Track::new(outputs[1].ssrcs().await[0], 90_000)),
            ],
            screen: None,
        };
        let remote_outputs = crate::mesh::outputs(true, true, "synthetic-receiver");
        let mut sender = Link::open_with_timing(
            RTCConfigurationBuilder::new().build(),
            media(&outputs).await,
            outputs.clone(),
            offerer,
            "127.0.0.1:0".parse().unwrap(),
            [
                Direction::Sendonly,
                Direction::Sendonly,
                Direction::Inactive,
            ],
            Some(config),
        )
        .await
        .unwrap();
        let mut receiver = Link::open_with_directions(
            RTCConfigurationBuilder::new().build(),
            media(&remote_outputs).await,
            remote_outputs,
            !offerer,
            "127.0.0.1:0".parse().unwrap(),
            [
                Direction::Recvonly,
                Direction::Recvonly,
                Direction::Inactive,
            ],
        )
        .await
        .unwrap();
        let result = std::panic::AssertUnwindSafe(tokio::time::timeout(Duration::from_secs(20), async {
            if offerer {
                let offer = sender.offer().await.unwrap();
                assert!(offer.sdp.contains(&format!("cname:{}", clock.cname)));
                let answer = receiver.description(offer).await.unwrap().unwrap();
                sender.description(answer).await.unwrap();
            } else {
                let offer = receiver.offer().await.unwrap();
                let answer = sender.description(offer).await.unwrap().unwrap();
                assert!(answer.sdp.contains(&format!("cname:{}", clock.cname)));
                receiver.description(answer).await.unwrap();
            }
            let mut connected = [false; 2];
            while !connected.into_iter().all(|v| v) {
                tokio::select! {
                    event = sender.next() => match event.unwrap() { Event::Candidate(c) => receiver.candidate(c).await.unwrap(), Event::State(s) => connected[0] = s == RTCPeerConnectionState::Connected, _ => {} },
                    event = receiver.next() => match event.unwrap() { Event::Candidate(c) => sender.candidate(c).await.unwrap(), Event::State(s) => connected[1] = s == RTCPeerConnectionState::Connected, _ => {} },
                }
            }
            // The same nominal capture instant, deliberately written 180 ms
            // apart. The SR timer fires later without further RTP packets.
            let captured = Instant::now();
            let elapsed = captured.duration_since(origin);
            let mut stamps = [0; 2];
            for (index, rate) in [48_000u32, 90_000].into_iter().enumerate() {
                if index == 1 { tokio::time::sleep(Duration::from_millis(180)).await; }
                let track = config.tracks[index].unwrap();
                stamps[index] = track.timestamp((elapsed.as_nanos() * u128::from(rate) / 1_000_000_000) as u64);
                outputs[index].write_rtp(Packet { header: Header { version: 2, ssrc: track.ssrc, timestamp: stamps[index], sequence_number: 1, payload_type: if index == 0 { 111 } else { 96 }, marker: true, ..Default::default() }, payload: vec![0xf8, 0xff, 0xfe].into() }).await.unwrap();
            }
            let link = uuid::Uuid::new_v4();
            let mut received: [Received; 2] = [48_000, 90_000].map(|rate| Received { mapper: crate::media_clock::Mapper::new(rate, link), stamp: None, reports: 0, cname: false, recovered_ntp: None, last_report: None });
            let mut tracks: [Option<Arc<dyn TrackRemote>>; 2] = [None, None];
            loop {
                tokio::select! {
                    event = sender.next() => { if let Event::Candidate(c) = event.unwrap() { receiver.candidate(c).await.unwrap(); } },
                    event = receiver.next() => match event.unwrap() {
                        Event::Candidate(c) => sender.candidate(c).await.unwrap(),
                        Event::Track(track) => {
                            let kind = track.kind().await;
                            let index = usize::from(kind == RtpCodecKind::Video);
                            assert!(tracks[index].is_none()); tracks[index] = Some(track);
                        }, _ => {}
                    },
                    event = async { tracks[0].as_ref().unwrap().poll().await }, if tracks[0].is_some() => received[0].event(event.unwrap(), config.tracks[0].unwrap(), clock),
                    event = async { tracks[1].as_ref().unwrap().poll().await }, if tracks[1].is_some() => received[1].event(event.unwrap(), config.tracks[1].unwrap(), clock),
                }
                let times = [0, 1].map(|i| received[i].stamp.and_then(|stamp| received[i].mapper.map(stamp, Instant::now())));
                if let [Some(audio), Some(video)] = times {
                    let difference = audio.difference_us(video).unwrap();
                    // Independent capture reference; no per-track SR or packet
                    // write time in the common instant being checked.
                    let expected = clock.ntp_origin.wrapping_add((elapsed.as_nanos() * PRECISION_SECOND as u128 / 1_000_000_000) as u64);
                    let errors = received.each_ref().map(|r| r.recovered_ntp.unwrap().wrapping_sub(expected) as i64);
                    let bounds = [48_000, 90_000].map(|rate| capture_error_bounds(elapsed, rate));
                    let wire_difference = (i128::from(errors[0]) - i128::from(errors[1])) * 1_000_000 / PRECISION_SECOND;
                    let pairs = received.each_ref().map(|r| r.last_report.unwrap());
                    println!("sender-clock precision: offerer={offerer}, capture_ns={}, delta_us={difference}, errors_ntp={errors:?}, bounds_ntp={bounds:?}, report_pairs={pairs:?}", elapsed.as_nanos());
                    assert_eq!(i128::from(difference), wire_difference, "mapper must preserve the independently recovered wire time");
                    for (index, track) in received.iter().enumerate() {
                        assert_eq!(track.stamp, Some(stamps[index]));
                        assert!(track.reports >= 2 && track.cname);
                        let (lower, upper) = bounds[index];
                        let error = i128::from(errors[index]);
                        assert!((lower..=upper).contains(&error), "offerer={offerer}, track={index}, error_ntp={error}, bounds={lower}..={upper}, pair={:?}, capture_ns={}", pairs[index], elapsed.as_nanos());
                    }
                    break;
                }
            }
        })).catch_unwind().await;
        // Await both owned runtimes even after a failed assertion/deadline.
        let sender_closed = sender.close().await;
        let receiver_closed = receiver.close().await;
        sender_closed.unwrap();
        receiver_closed.unwrap();
        let result = match result {
            Ok(result) => result,
            Err(panic) => std::panic::resume_unwind(panic),
        };
        assert!(
            result.is_ok(),
            "loopback sender-clock deadline, offerer={offerer}"
        );
    }
}
