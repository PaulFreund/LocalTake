//! One Opus packet per 20 ms. Capture positions define the 48-kHz RTP clock.
use crate::live_audio::{Audio, SAMPLES};
use ::rtc::rtp::{header::Header, packet::Packet};
use bytes::Bytes;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use webrtc::{media_stream::track_local::TrackLocal, rtp_transceiver::RtpTransceiver};

/// Longest a ready packet is held to even out the 20 ms cadence. A microphone
/// clock slightly faster than the system clock delivers every packet a little
/// early; an unbounded hold then grew by milliseconds per minute until the
/// 200 ms packet ring overflowed (03.12.). Beyond this the schedule follows the
/// capture clock instead.
const MAX_HOLD: Duration = Duration::from_millis(4);
fn deadline(
    previous: tokio::time::Instant,
    now: tokio::time::Instant,
    continuous: bool,
) -> tokio::time::Instant {
    let due = previous + Duration::from_millis(20);
    if !continuous || now.saturating_duration_since(due) > Duration::from_millis(80) {
        now
    } else {
        due.min(now + MAX_HOLD)
    }
}

pub(crate) async fn send(
    audio: Audio,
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
            c.rtp_codec.mime_type.eq_ignore_ascii_case("audio/opus")
                && c.rtp_codec.clock_rate == 48000
                && c.rtp_codec.channels == 2
        })
        .ok_or(())?;
    let ssrc = *output.ssrcs().await.first().ok_or(())?;
    if ssrc != timing.ssrc {
        return Err(());
    }
    let random = uuid::Uuid::new_v4();
    let mut sequence = u16::from_be_bytes(random.as_bytes()[..2].try_into().unwrap());
    let mut subscription = audio.subscribe();
    let mut previous = None;
    let mut sent = tokio::time::Instant::now();
    loop {
        let frame = tokio::select! {
            frame = subscription.next() => frame.ok_or(())?,
            feedback = output.poll() => { feedback.ok_or(())?; continue; }
        };
        if previous.is_some_and(|(at, _)| frame.at < at) {
            audio.counters.rtp_backward.add(frame.at, 1);
            continue;
        }
        let marker = previous != Some((frame.at, frame.generation));
        let due = deadline(sent, tokio::time::Instant::now(), !marker);
        tokio::time::sleep_until(due).await;
        if !admitted.load(Ordering::Acquire) {
            previous = None;
            continue;
        }
        let late = tokio::time::Instant::now()
            .saturating_duration_since(due)
            .as_micros() as u64;
        if late > 0 {
            audio.counters.rtp_late_us.add(frame.at, late);
        }
        if !audio.current(frame.generation) {
            audio.counters.rtp_retired.add(frame.at, 1);
            continue;
        }
        let packet = Packet {
            header: Header {
                version: 2,
                marker,
                payload_type: codec.payload_type,
                sequence_number: sequence,
                timestamp: timing.timestamp(frame.at),
                ssrc,
                ..Default::default()
            },
            payload: Bytes::copy_from_slice(&frame.bytes),
        };
        sequence = sequence.wrapping_add(1);
        // A blocked live send never stalls control/files or capture.
        let writing = tokio::time::Instant::now();
        let result =
            tokio::time::timeout(Duration::from_millis(80), output.write_rtp(packet)).await;
        audio
            .counters
            .rtp_write_us
            .add(frame.at, writing.elapsed().as_micros() as u64);
        if matches!(result, Ok(Ok(_))) {
            audio.counters.rtp_written.add(frame.at, 1);
            previous = Some((frame.at + SAMPLES as u64, frame.generation));
            // Advance the scheduled time, not write completion: otherwise
            // timer granularity/write cost accumulates into periodic overflow.
            sent = due;
        } else {
            match result {
                Err(_) => audio.counters.rtp_timed_out.add(frame.at, 1),
                _ => audio.counters.rtp_failed.add(frame.at, 1),
            }
            previous = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn write_cost_and_coarse_wakeups_do_not_accumulate_or_replay_a_long_backlog() {
        let origin = tokio::time::Instant::now();
        let mut previous = origin;
        for n in 1..=500 {
            // An 8-ms late wake/write must not lengthen every audio interval.
            let now = previous + Duration::from_millis(28);
            previous = deadline(previous, now, true);
            assert_eq!(previous, origin + Duration::from_millis(n * 20));
        }
        let late = previous + Duration::from_secs(1);
        assert_eq!(deadline(previous, late, true), late);
        assert_eq!(deadline(previous, late, false), late);
    }
    #[test]
    fn a_fast_capture_clock_cannot_build_up_a_growing_send_hold() {
        // Packets arrive every 19.9 ms (0.5 % fast) for ten minutes.
        let origin = tokio::time::Instant::now();
        let mut previous = origin;
        let mut worst = Duration::ZERO;
        for n in 1..=30_000u64 {
            let now = origin + Duration::from_micros(n * 19_900);
            previous = deadline(previous, now, true);
            worst = worst.max(previous.saturating_duration_since(now));
        }
        assert!(worst <= MAX_HOLD, "{worst:?}");
        // Small capture jitter is still evened out on the 20 ms grid.
        let start = tokio::time::Instant::now();
        assert_eq!(
            deadline(start, start + Duration::from_millis(17), true),
            start + Duration::from_millis(20)
        );
    }
}
