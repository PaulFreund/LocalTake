//! Consume one negotiated Opus track. Muted reception still drains the driver;
//! codec/output failures do not retire reliable control or original channels.
use crate::playback::Audio;
use std::sync::Arc;
use uuid::Uuid;
use webrtc::media_stream::track_remote::{TrackRemote, TrackRemoteEvent};

pub(crate) async fn receive(
    audio: Audio,
    peer: Uuid,
    clock_link: Uuid,
    track: Arc<dyn TrackRemote>,
) {
    let mut source = audio.source(peer);
    let mut ssrc = None;
    let mut clock = crate::media_clock::Mapper::new(48_000, clock_link);
    while let Some(event) = track.poll().await {
        match event {
            TrackRemoteEvent::OnRtpPacket(packet) => {
                if source.is_none() {
                    source = audio.source(peer);
                }
                let Some(source) = &source else {
                    return;
                };
                if ssrc.is_none() {
                    let codec = track.codec(packet.header.ssrc).await;
                    if !codec.is_some_and(|c| {
                        c.mime_type.eq_ignore_ascii_case("audio/opus")
                            && c.clock_rate == 48000
                            && c.channels == 2
                    }) {
                        source.failed();
                        return;
                    }
                    ssrc = Some(packet.header.ssrc);
                    clock.bind(packet.header.ssrc);
                }
                if ssrc != Some(packet.header.ssrc) {
                    source.failed();
                    return;
                }
                crate::diagnostics::packet(
                    peer,
                    crate::diagnostics::Kind::Audio,
                    packet.header.sequence_number,
                    packet.payload.len(),
                    false,
                );
                source.packet_timed(
                    packet.header.sequence_number,
                    packet.header.timestamp,
                    &packet.payload,
                    clock.map(packet.header.timestamp, std::time::Instant::now()),
                );
            }
            TrackRemoteEvent::OnRtcpPacket(packets) => {
                crate::rtcp_timing::update(&mut clock, &packets)
            }
            TrackRemoteEvent::OnMute => {
                source.take();
            }
            TrackRemoteEvent::OnError => {
                if let Some(source) = &source {
                    source.failed();
                }
                return;
            }
            TrackRemoteEvent::OnEnding | TrackRemoteEvent::OnEnded => return,
            _ => {}
        }
    }
}
