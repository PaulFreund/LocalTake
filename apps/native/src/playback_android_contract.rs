//! Bounded API26 blocking-write boundary, independent of Android linkage.
use super::{Position, Result, Signal};
use std::time::{Duration, Instant};

pub(super) const QUANTUM: usize = 960;
pub(super) const WAIT_NS: i64 = 20_000_000;
const WRITE_LIMIT: Duration = Duration::from_millis(100);

pub(super) fn write_all(
    mono: &[f32],
    submitted: &mut u64,
    signal: &Signal,
    mut write: impl FnMut(&[f32], i64) -> i32,
) -> Result<()> {
    if mono.is_empty()
        || mono.len() > QUANTUM
        || mono.iter().any(|v| !v.is_finite() || v.abs() > 1.)
        || submitted.checked_add(mono.len() as u64).is_none()
    {
        return Err("Android-Audioausgabedaten ungültig.");
    }
    let mut stereo = [0f32; QUANTUM * 2];
    for (frame, sample) in stereo.chunks_exact_mut(2).zip(mono) {
        frame.fill(*sample);
    }
    let began = Instant::now();
    let mut offset = 0;
    while offset < mono.len() {
        if signal.stopped() {
            return Err("Android-Audioausgabe abgebrochen.");
        }
        let remaining = WRITE_LIMIT
            .checked_sub(began.elapsed())
            .filter(|v| !v.is_zero())
            .ok_or("Android-Audioausgabe reagiert nicht.")?;
        let wait = remaining.as_nanos().min(WAIT_NS as u128) as i64;
        let count = write(&stereo[offset * 2..mono.len() * 2], wait);
        if count < 0 {
            return Err(
                "Android-Audioausgabe fehlgeschlagen. Ausgang prüfen und bewusst erneut einschalten.",
            );
        }
        if count as usize > mono.len() - offset {
            return Err("Android-Audioausgabe meldet ungültige Framezahl.");
        }
        offset += count as usize;
        *submitted += count as u64;
        // Native timeout may return zero. Do not spin if a driver returns early;
        // this wait is also woken by mute/room shutdown, without touching AAudio.
        if count == 0 {
            signal.wait(Duration::from_millis(1).min(remaining));
        }
    }
    Ok(())
}

pub(super) fn position(
    submitted: u64,
    written: i64,
    read: i64,
    buffer: usize,
    observed: Instant,
    uncertainty: Duration,
    xrun_changed: bool,
) -> Option<Position> {
    let written = u64::try_from(written).ok()?;
    let read = u64::try_from(read).ok()?;
    let queued = written.checked_sub(read)?;
    (written == submitted && queued <= buffer as u64 && buffer <= super::PCM && !xrun_changed)
        .then_some(Position {
            device: None,
            submitted,
            queued: queued as usize,
            observed,
            uncertainty,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_writes_preserve_stereo_frames_and_only_count_accepted_prefix() {
        let signal = Signal::new().unwrap();
        let mono = [0.25, -0.5, 0.75, 0.];
        let mut submitted = 11;
        let mut received = vec![];
        let mut calls = 0;
        write_all(&mono, &mut submitted, &signal, |samples, wait| {
            assert!(wait > 0 && wait <= WAIT_NS);
            let n = [1, 0, 2, 1][calls];
            calls += 1;
            received.extend_from_slice(&samples[..n * 2]);
            n as i32
        })
        .unwrap();
        assert_eq!(received, [0.25, 0.25, -0.5, -0.5, 0.75, 0.75, 0., 0.]);
        assert_eq!(submitted, 15);
        for fail in [-899, 10] {
            let mut calls = 0;
            let mut submitted = 11;
            assert!(
                write_all(&mono, &mut submitted, &signal, |_, _| {
                    calls += 1;
                    if calls == 1 { 2 } else { fail }
                })
                .is_err()
            );
            assert_eq!(submitted, 13);
            assert_eq!(calls, 2);
        }
    }
    #[test]
    fn cancellation_invalid_input_and_zero_progress_do_not_publish_a_full_quantum() {
        for mono in [vec![], vec![f32::NAN], vec![1.1], vec![0.; QUANTUM + 1]] {
            let signal = Signal::new().unwrap();
            let mut submitted = 9;
            assert!(
                write_all(&mono, &mut submitted, &signal, |_, _| panic!(
                    "invalid PCM reached native output"
                ))
                .is_err()
            );
            assert_eq!(submitted, 9);
        }
        let signal = Signal::new().unwrap();
        let mut submitted = 0;
        let mut calls = 0;
        assert!(
            write_all(&[0.25; 4], &mut submitted, &signal, |_, _| {
                calls += 1;
                signal.stop();
                1
            })
            .is_err()
        );
        assert_eq!(calls, 1);
        assert_eq!(submitted, 1);
        let signal = Signal::new().unwrap();
        let mut submitted = 0;
        let mut calls = 0;
        assert!(
            write_all(&[0.25; 4], &mut submitted, &signal, |_, _| {
                calls += 1;
                0
            })
            .is_err()
        );
        assert_eq!(submitted, 0);
        assert!(calls < 200, "zero-return driver must not spin");
    }
    #[test]
    fn queue_head_requires_matching_native_counts_and_no_underflow_or_xrun() {
        let now = Instant::now();
        let read = |written, read, buffer, xrun| {
            position(200, written, read, buffer, now, Duration::ZERO, xrun)
        };
        let p = read(200, 120, 100, false).unwrap();
        assert_eq!(p.queued, 80);
        assert_eq!(p.submitted, 200);
        assert!(p.device.is_none());
        for (w, r, b, x) in [
            (199, 120, 100, false),
            (200, -1, 100, false),
            (-1, 0, 100, false),
            (200, 201, 100, false),
            (200, 0, 100, false),
            (200, 120, 100, true),
            (200, 120, super::super::PCM + 1, false),
        ] {
            assert!(read(w, r, b, x).is_none());
        }
    }
}
