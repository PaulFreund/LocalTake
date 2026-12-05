use crate::{h264_receive::Assembler, incoming_video::Video};
use ::rtc::rtcp::payload_feedbacks::picture_loss_indication::PictureLossIndication;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;
use webrtc::media_stream::track_remote::{TrackRemote, TrackRemoteEvent};

const PLI_INTERVAL: Duration = Duration::from_millis(250);

pub(crate) async fn receive(
    video: Video,
    peer: Uuid,
    clock_link: Uuid,
    track: Arc<dyn TrackRemote>,
) {
    receive_role(
        video,
        peer,
        clock_link,
        track,
        false,
        #[cfg(test)]
        None,
    )
    .await
}
pub(crate) async fn receive_screen(
    screen: crate::incoming_screen::Screen,
    peer: Uuid,
    clock_link: Uuid,
    track: Arc<dyn TrackRemote>,
) {
    receive_role(
        screen.feed(),
        peer,
        clock_link,
        track,
        true,
        #[cfg(test)]
        None,
    )
    .await
}
pub(crate) async fn receive_role(
    video: Video,
    peer: Uuid,
    clock_link: Uuid,
    track: Arc<dyn TrackRemote>,
    screen: bool,
    #[cfg(test)] mut drop_packet: Option<
        &mut (dyn FnMut(&::rtc::rtp::packet::Packet) -> bool + Send),
    >,
) {
    let mut source = video.source(peer);
    let mut assembler = Assembler::new();
    let mut ssrc = None;
    let mut clock = crate::media_clock::Mapper::new(90_000, clock_link);
    let mut revision = None;
    let mut last_pli: Option<Instant> = None;
    let mut supports_pli = false;
    while let Some(event) = track.poll().await {
        match event {
            TrackRemoteEvent::OnRtpPacket(packet) => {
                #[cfg(test)]
                if drop_packet.as_mut().is_some_and(|drop| drop(&packet)) {
                    continue;
                }
                if source.is_none() {
                    source = video.source(peer);
                }
                let Some(source) = &source else {
                    return;
                };
                if ssrc.is_none() {
                    let codec = track.codec(packet.header.ssrc).await.filter(|c| {
                        c.mime_type.eq_ignore_ascii_case("video/H264")
                            && c.clock_rate == 90000
                            && c.sdp_fmtp_line
                                .split(';')
                                .any(|p| p.trim() == "packetization-mode=1")
                    });
                    let Some(codec) = codec else {
                        source.failed(if screen {
                            "Screen-Format nicht unterstützt: H.264 Baseline erforderlich."
                        } else {
                            "Kameraformat nicht unterstützt: H.264 Baseline erforderlich."
                        });
                        return;
                    };
                    supports_pli = codec
                        .rtcp_feedback
                        .iter()
                        .any(|feedback| feedback.typ == "nack" && feedback.parameter == "pli");
                    ssrc = Some(packet.header.ssrc);
                    clock.bind(packet.header.ssrc);
                }
                if ssrc != Some(packet.header.ssrc) {
                    source.failed(if screen {
                        "Screen-Quelle hat unerwartet gewechselt."
                    } else {
                        "Kameraquelle hat unerwartet gewechselt."
                    });
                    return;
                }
                if !screen {
                    crate::diagnostics::packet(
                        peer,
                        crate::diagnostics::Kind::Video,
                        packet.header.sequence_number,
                        packet.payload.len(),
                        packet.header.marker,
                    );
                }
                let active = source.active();
                if revision != active {
                    assembler = Assembler::new();
                    revision = active;
                    last_pli = None;
                }
                let Some(revision) = active else {
                    continue;
                };
                if source.waiting() && !assembler.waiting() {
                    assembler.reset();
                }
                let needs_keyframe = match assembler.push(
                    packet.header.sequence_number,
                    packet.header.timestamp,
                    packet.header.marker,
                    &packet.payload,
                ) {
                    Ok(Some(mut unit)) => {
                        let key = unit.key;
                        unit.sender_time = clock.map(unit.timestamp, Instant::now());
                        if !source.submit(revision, unit) {
                            assembler.reset();
                            source.lost();
                            true
                        } else {
                            if key {
                                last_pli = None;
                            }
                            false
                        }
                    }
                    Ok(None) => {
                        if assembler.waiting() && !source.waiting() {
                            source.lost();
                        }
                        // SPS/PPS and the first fragments of an intact IDR
                        // leave the assembler waiting until its final packet.
                        packet.header.marker && assembler.waiting()
                    }
                    Err(()) => {
                        source.lost();
                        true
                    }
                };
                if supports_pli
                    && needs_keyframe
                    && last_pli.is_none_or(|last| last.elapsed() >= PLI_INTERVAL)
                {
                    last_pli = Some(Instant::now());
                    // Feedback is bounded in frequency; room/link cancellation
                    // aborts and awaits this reader even if the driver stalls.
                    let _ = tokio::time::timeout(
                        Duration::from_millis(250),
                        track.write_rtcp(vec![Box::new(PictureLossIndication {
                            sender_ssrc: 0,
                            media_ssrc: packet.header.ssrc,
                        })]),
                    )
                    .await;
                }
            }
            TrackRemoteEvent::OnRtcpPacket(packets) => {
                crate::rtcp_timing::update(&mut clock, &packets)
            }
            TrackRemoteEvent::OnMute => {
                source.take();
                assembler = Assembler::new();
                revision = None;
            }
            TrackRemoteEvent::OnError => {
                if let Some(source) = &source {
                    source.failed(if screen {
                        "Screen-Empfang unterbrochen."
                    } else {
                        "Kameraempfang unterbrochen."
                    });
                }
                return;
            }
            TrackRemoteEvent::OnEnding | TrackRemoteEvent::OnEnded => return,
            _ => {}
        }
    }
}
