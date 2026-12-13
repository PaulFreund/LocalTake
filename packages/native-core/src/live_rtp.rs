//! RFC 6184 non-interleaved single NAL/FU-A output. Packet construction is
//! incremental: one <=1200-byte RTP payload, never a full packet batch.
use crate::live::{self, Frame, Video};
use ::rtc::{
    rtcp::{
        payload_feedbacks::picture_loss_indication::PictureLossIndication,
        receiver_report::ReceiverReport,
    },
    rtp::{header::Header, packet::Packet},
    rtp_transceiver::rtp_sender::RtpCodecKind,
};
use bytes::Bytes;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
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

/// Loss-based link rate (GCC loss controller, draft-ietf-rmcat-gcc-02 §5.5,
/// with a recovery band). Paul 04.12.: a guest stayed "sehr verpixelt" and
/// never recovered. The library controller holds between 2 and 10 % loss, so
/// after one drop a Wi-Fi link with steady 2-6 % loss kept its low rate for
/// good. Here: below 3 % climb 8 % per report, up to 6 % probe 2 %, above
/// 10 % back off in proportion; 6-10 % holds.
struct LinkRate {
    target: f64,
    average: Option<f64>,
    last_change: Option<std::time::Instant>,
}
impl LinkRate {
    const CLIMB_BELOW: f64 = 0.03;
    const PROBE_BELOW: f64 = 0.06;
    const BACK_OFF_ABOVE: f64 = 0.10;
    const INTERVAL: Duration = Duration::from_millis(200);
    fn new() -> Self {
        Self {
            target: LINK_INITIAL_BPS,
            average: None,
            last_change: None,
        }
    }
    /// One receiver report block: `fraction_lost` of 256.
    fn update(&mut self, now: std::time::Instant, fraction_lost: u8) -> f64 {
        let sample = f64::from(fraction_lost) / 256.0;
        let average = self.average.map_or(sample, |a| 0.8 * a + 0.2 * sample);
        self.average = Some(average);
        if self
            .last_change
            .is_some_and(|last| now.saturating_duration_since(last) < Self::INTERVAL)
        {
            return self.target;
        }
        let factor = if average.max(sample) < Self::CLIMB_BELOW {
            1.08
        } else if average.min(sample) > Self::BACK_OFF_ABOVE {
            1.0 - 0.5 * average
        } else if average < Self::PROBE_BELOW && sample < Self::BACK_OFF_ABOVE {
            1.02
        } else {
            return self.target;
        };
        self.target = (self.target * factor).clamp(LINK_MIN_BPS, LINK_MAX_BPS);
        self.last_change = Some(now);
        self.target
    }
}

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

struct SentPublication {
    generation: u64,
    first_ticks: u64,
    last_ticks: u64,
}
impl SentPublication {
    fn contains(&self, timing: crate::outgoing_timing::Track, timestamp: u32) -> bool {
        // RTP timestamps wrap while the underlying room clock stays monotonic.
        let age = u64::from(timing.timestamp(self.last_ticks).wrapping_sub(timestamp));
        age <= self.last_ticks - self.first_ticks
    }
}

#[cfg(test)]
pub(crate) async fn send(
    video: Video,
    slot: Arc<dyn RtpTransceiver>,
    output: Arc<dyn TrackLocal>,
    timing: crate::outgoing_timing::Track,
) -> Result<(), ()> {
    send_admitted(video, slot, output, timing, Arc::new(AtomicBool::new(true))).await
}

pub(crate) async fn send_admitted(
    video: Video,
    slot: Arc<dyn RtpTransceiver>,
    output: Arc<dyn TrackLocal>,
    timing: crate::outgoing_timing::Track,
    admitted: Arc<AtomicBool>,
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
    let mut last_ticks = None;
    let mut sent: Option<SentPublication> = None;
    let accepts_pli = codec.rtp_codec.rtcp_feedback.iter().any(|feedback| {
        feedback.typ == "nack" && feedback.parameter == "pli"
    });
    // This link's rate estimate reaches the shared encoder through the feed
    // and is withdrawn with the link. Paul, 25.11.: stable live, down on a
    // bad link, up on a good one. The receiver's RTCP loss reports drive
    // `LinkRate` (GCC loss controller with a recovery band, see there).
    struct Withdraw(Video, uuid::Uuid);
    impl Drop for Withdraw {
        fn drop(&mut self) {
            self.0.forget_target(self.1);
        }
    }
    let link = Withdraw(video.clone(), uuid::Uuid::new_v4());
    let mut loss = LinkRate::new();
    let mut interrupted = false;
    loop {
        let frame = tokio::select! {
            feedback = output.poll() => {
                // Qualified feedback must refer to the current publication. A
                // plain PLI can still ask for recovery of the negotiated stream.
                let packets = match feedback {
                    Some(TrackLocalEvent::OnRtcpPacket(packets)) => packets,
                    Some(_) => continue,
                    None => return Err(()),
                };
                for (index, packet) in packets.iter().enumerate() {
                    if let Some(report) = packet.as_any().downcast_ref::<ReceiverReport>() {
                        for block in report.reports.iter().filter(|b| b.ssrc == ssrc) {
                            let target = loss.update(std::time::Instant::now(), block.fraction_lost);
                            video.report_target(link.1, target as u64);
                        }
                    } else if accepts_pli
                        && let Some(sent) = &sent
                        && let Some(pli) = packet.as_any().downcast_ref::<PictureLossIndication>()
                        && pli.media_ssrc == ssrc
                        && crate::rtcp_timing::picture_loss_timestamp(pli, packets.get(index + 1).map(Box::as_ref))
                            .is_none_or(|timestamp| sent.contains(timing, timestamp))
                    {
                        video.request_keyframe(sent.generation);
                    }
                }
                continue;
            }
            frame = subscription.next() => frame.ok_or(())?,
        };
        if !admitted.load(Ordering::Acquire) {
            interrupted = true;
            continue;
        }
        if interrupted && !frame.key {
            video.request_keyframe(frame.generation);
            subscription.reset();
            continue;
        }
        interrupted = false;
        let ticks = ((u128::from(frame.at_us) * 90_000) / 1_000_000) as u64;
        if last_ticks.is_some_and(|last| ticks <= last) {
            // A fresh take has the same room clock, but a malformed adapter may
            // regress. Never feed a backward RTP timestamp into the decoder.
            subscription.reset();
            continue;
        }
        last_ticks = Some(ticks);
        let timestamp = timing.timestamp(ticks);
        let send = async {
            for (payload, marker) in Payloads::new(&frame) {
                if !admitted.load(Ordering::Acquire) || !video.current(frame.generation) {
                    interrupted = true;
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
                match &mut sent {
                    Some(sent) if sent.generation == frame.generation => sent.last_ticks = ticks,
                    _ => sent = Some(SentPublication {
                        generation: frame.generation,
                        first_ticks: ticks,
                        last_ticks: ticks,
                    }),
                }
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
    fn reported_timestamps_stay_within_the_publication_after_rtp_wrap() {
        let timing = crate::outgoing_timing::Track::new(1, 90_000);
        let rollover = u64::from(u32::MAX.wrapping_sub(timing.timestamp(0))) + 1;
        let sent = SentPublication {
            generation: 2,
            first_ticks: rollover + 10,
            last_ticks: rollover + 40,
        };
        assert!(!sent.contains(timing, timing.timestamp(rollover - 10)));
        assert!(!sent.contains(timing, timing.timestamp(rollover + 9)));
        assert!(sent.contains(timing, timing.timestamp(sent.first_ticks)));
        assert!(sent.contains(timing, timing.timestamp(sent.last_ticks)));
        assert!(!sent.contains(timing, timing.timestamp(sent.last_ticks + 1)));
    }
    #[test]
    fn link_rate_recovers_on_moderate_loss_and_backs_off_on_heavy_loss() {
        let t0 = std::time::Instant::now();
        let at = |i: u64| t0 + Duration::from_secs(i);
        let mut rate = LinkRate::new();
        // Heavy loss (50 %) brings the rate down hard.
        for i in 0..10 {
            rate.update(at(i), 128);
        }
        let low = rate.target;
        assert!(low < 500_000.0, "{low}");
        // Steady 4 % Wi-Fi loss afterwards: the old controller held for good;
        // this one keeps probing upward once the average has settled.
        for i in 10..130 {
            rate.update(at(i), 10);
        }
        assert!(rate.target > low * 4.0, "{} vs {low}", rate.target);
        // A clean link climbs fast to the ceiling.
        for i in 130..250 {
            rate.update(at(i), 0);
        }
        assert_eq!(rate.target, LINK_MAX_BPS);
        // 8 % loss holds; changes are at most one per interval.
        let mut held = LinkRate::new();
        for i in 0..30 {
            held.update(at(i), 20);
        }
        assert_eq!(held.target, LINK_INITIAL_BPS);
        let mut quick = LinkRate::new();
        quick.update(t0, 0);
        quick.update(t0 + Duration::from_millis(50), 0);
        assert_eq!(quick.target, LINK_INITIAL_BPS * 1.08);
    }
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
