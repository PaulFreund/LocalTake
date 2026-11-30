//! RFC 6184 non-interleaved single NAL/FU-A output. Packet construction is
//! incremental: one <=1200-byte RTP payload, never a full packet batch.
use crate::live::{self, Frame, Video};
use ::rtc::{
    rtp::{header::Header, packet::Packet},
    rtp_transceiver::rtp_sender::RtpCodecKind,
};
use ::rtc::rtcp::receiver_report::ReceiverReport;
use bytes::Bytes;
use std::{sync::Arc, time::Duration};
use webrtc::{
    media_stream::track_local::{TrackLocal, TrackLocalEvent},
    rtp_transceiver::RtpTransceiver,
};

const PAYLOAD: usize = 1200;
/// Link rate estimate (bits/s for the whole connection): start, floor and
/// ceiling. The start covers the previous fixed live rates; without a loss
/// report nothing is reported and the encoder keeps its profile rate.
const LINK_INITIAL_BPS: f64 = 3_000_000.0;
const LINK_MIN_BPS: f64 = 150_000.0;
const LINK_MAX_BPS: f64 = 20_000_000.0;

struct Payloads<'a> {
    nals: Vec<&'a [u8]>,
    nal: usize,
    offset: usize,
}
impl<'a> Payloads<'a> {
    fn new(frame: &'a Frame) -> Self {
        let mut nals = Vec::with_capacity(130);
        if frame.key {
            nals.push(frame.config.sps.as_slice());
            nals.push(frame.config.pps.as_slice());
        }
        nals.extend(live::nals(&frame.bytes));
        Self {
            nals,
            nal: 0,
            offset: 0,
        }
    }
}
impl Iterator for Payloads<'_> {
    type Item = (Bytes, bool);
    fn next(&mut self) -> Option<Self::Item> {
        let nal = *self.nals.get(self.nal)?;
        let payload = if nal.len() <= PAYLOAD {
            self.nal += 1;
            Bytes::copy_from_slice(nal)
        } else {
            let start = self.offset == 0;
            if start {
                self.offset = 1;
            }
            let end = (self.offset + PAYLOAD - 2).min(nal.len());
            let last = end == nal.len();
            let mut bytes = Vec::with_capacity(2 + end - self.offset);
            bytes.push((nal[0] & 0xe0) | 28);
            bytes.push((nal[0] & 31) | if start { 0x80 } else { 0 } | if last { 0x40 } else { 0 });
            bytes.extend(&nal[self.offset..end]);
            self.offset = end;
            if last {
                self.nal += 1;
                self.offset = 0;
            }
            bytes.into()
        };
        Some((payload, self.nal == self.nals.len()))
    }
}

pub(crate) async fn send(
    video: Video,
    slot: Arc<dyn RtpTransceiver>,
    output: Arc<dyn TrackLocal>,
    timing: crate::outgoing_timing::Track,
) -> Result<(), ()> {
    let sender = slot.sender().await.map_err(|_| ())?.ok_or(())?;
    let params = sender.get_parameters().await.map_err(|_| ())?;
    let codec = params
        .rtp_parameters
        .codecs
        .iter()
        .find(|c| {
            c.rtp_codec.mime_type.eq_ignore_ascii_case("video/H264")
                && c.rtp_codec.clock_rate == 90_000
                && c.rtp_codec
                    .sdp_fmtp_line
                    .split(';')
                    .any(|p| p.trim() == "packetization-mode=1")
        })
        .ok_or(())?;
    if output.kind().await != RtpCodecKind::Video {
        return Err(());
    }
    let ssrc = *output.ssrcs().await.first().ok_or(())?;
    if ssrc != timing.ssrc {
        return Err(());
    }
    let random = uuid::Uuid::new_v4();
    let mut sequence = u16::from_be_bytes(random.as_bytes()[..2].try_into().unwrap());
    let mut subscription = video.subscribe();
    let mut last_us = None;
    // This link's rate estimate reaches the shared encoder through the feed
    // and is withdrawn with the link. Paul, 25.11.: stable live, down on a
    // bad link, up on a good one. The receiver's RTCP loss reports drive the
    // documented GCC loss controller (draft-ietf-rmcat-gcc-02 §5.5): below
    // 2 % loss the rate probes upward (+5 %), above 10 % it backs off in
    // proportion, in between it holds.
    struct Withdraw(Video, uuid::Uuid);
    impl Drop for Withdraw {
        fn drop(&mut self) {
            self.0.forget_target(self.1);
        }
    }
    let link = Withdraw(video.clone(), uuid::Uuid::new_v4());
    let mut loss = ::rtc::interceptor::LossController::new(
        LINK_INITIAL_BPS,
        LINK_MIN_BPS,
        LINK_MAX_BPS,
    );
    loop {
        let frame = tokio::select! {
            feedback = output.poll() => {
                // Drain the library's bounded RTCP event queue. Periodic IDRs
                // remain the recovery mechanism; no second encoder/control
                // thread or on-demand keyframe request is introduced here.
                let packets = match feedback {
                    Some(TrackLocalEvent::OnRtcpPacket(packets)) => packets,
                    Some(_) => continue,
                    None => return Err(()),
                };
                for report in packets.iter().filter_map(|p| p.as_any().downcast_ref::<ReceiverReport>()) {
                    for block in report.reports.iter().filter(|b| b.ssrc == ssrc) {
                        let target = loss.update(
                            std::time::Instant::now(),
                            usize::from(block.fraction_lost),
                            256,
                        );
                        video.report_target(link.1, target as u64);
                    }
                }
                continue;
            }
            frame = subscription.next() => frame.ok_or(())?,
        };
        if last_us.is_some_and(|last| frame.at_us <= last) {
            // A fresh take has the same room clock, but a malformed adapter may
            // regress. Never feed a backward RTP timestamp into the decoder.
            subscription.reset();
            continue;
        }
        last_us = Some(frame.at_us);
        let timestamp = timing.timestamp(((u128::from(frame.at_us) * 90_000) / 1_000_000) as u64);
        let send = async {
            for (payload, marker) in Payloads::new(&frame) {
                if !video.current(frame.generation) {
                    return Err(());
                }
                let packet = Packet {
                    header: Header {
                        version: 2,
                        marker,
                        payload_type: codec.payload_type,
                        sequence_number: sequence,
                        timestamp,
                        ssrc,
                        ..Default::default()
                    },
                    payload,
                };
                sequence = sequence.wrapping_add(1);
                output.write_rtp(packet).await.map_err(|_| ())?;
            }
            Ok::<_, ()>(())
        };
        if !matches!(
            tokio::time::timeout(Duration::from_millis(250), send).await,
            Ok(Ok(()))
        ) {
            // An incomplete picture is disposable. Keep the control/files link
            // and wait for a subsequent IDR; no feedback reaches the original.
            subscription.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragments_reassemble_without_a_packet_batch_and_mark_only_picture_end() {
        let mut nal = vec![0x65];
        nal.extend((0..3000).map(|n| (n % 251) as u8));
        let mut bytes = (nal.len() as u32).to_be_bytes().to_vec();
        bytes.extend(&nal);
        let frame = Frame {
            generation: 1,
            serial: 1,
            at_us: 1,
            key: true,
            config: Arc::new(live::Config {
                sps: vec![0x67, 66, 0xe0, 31],
                pps: vec![0x68, 1],
            }),
            bytes,
        };
        let payloads: Vec<_> = Payloads::new(&frame).collect();
        assert_eq!(payloads.len(), 5);
        assert_eq!(payloads[0].0.as_ref(), frame.config.sps);
        assert_eq!(payloads[1].0.as_ref(), frame.config.pps);
        let mut restored = vec![(payloads[2].0[0] & 0xe0) | (payloads[2].0[1] & 31)];
        for (index, (payload, marker)) in payloads.iter().enumerate() {
            assert!(payload.len() <= PAYLOAD);
            assert_eq!(*marker, index == 4);
            if index >= 2 {
                assert_eq!(payload[0] & 31, 28);
                assert_eq!(payload[1] & 0x80 != 0, index == 2);
                assert_eq!(payload[1] & 0x40 != 0, index == 4);
                assert_eq!(payload[1] & 0x20, 0);
                restored.extend(&payload[2..]);
            }
        }
        assert_eq!(restored, nal);
    }
}
