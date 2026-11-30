//! Android-independent validation for the native input boundary. Device IDs
//! remain volatile, and timestamps describe samples rather than read arrivals.
use super::{
    audio_source::{Error, Format, MAX_PACKET_BYTES, Result},
    audio_worker::Settings,
};

/// Room for brief first-block processing without a permanent delay in reads.
/// The requested capacity is 250 ms rounded to a frame or the one-MiB bound;
/// the actual negotiated capacity must still pass Format::packet_bytes.
pub(crate) fn input_buffer_frames(settings: Settings) -> Result<u32> {
    let format = Format::float(settings)?;
    let memory_limit =
        u32::try_from(MAX_PACKET_BYTES / format.frame_bytes()).map_err(|_| Error::Input)?;
    let frames = settings.sample_rate.div_ceil(4).min(memory_limit);
    format.packet_bytes(frames)?;
    Ok(frames)
}

pub(crate) fn input_id(value: &str) -> Result<i32> {
    let raw = value.strip_prefix("android-input:").ok_or(Error::Input)?;
    let id = raw.parse::<i32>().map_err(|_| Error::Input)?;
    if id <= 0 || raw != id.to_string() {
        return Err(Error::Input);
    }
    Ok(id)
}

pub(crate) fn sample_time_ns(
    first_frame: u64,
    stamp_frame: i64,
    stamp_ns: i64,
    rate: u32,
) -> Result<u64> {
    if stamp_frame < 0 || stamp_ns <= 0 || !(8000..=192000).contains(&rate) {
        return Err(Error::Timestamp);
    }
    let delta = i128::from(first_frame) - i128::from(stamp_frame);
    let ns = i128::from(stamp_ns) + delta * 1_000_000_000 / i128::from(rate);
    u64::try_from(ns)
        .ok()
        .filter(|n| *n > 0)
        .ok_or(Error::Timestamp)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_buffer_covers_startup_stalls_without_exceeding_writer_memory_bounds() {
        assert_eq!(
            input_buffer_frames(Settings {
                sample_rate: 48000,
                channels: 2
            }),
            Ok(12000)
        );
        for rate in [8000u32, 8001, 44100, 48000, 96000, 192000] {
            for channels in 1..=8 {
                let settings = Settings {
                    sample_rate: rate,
                    channels,
                };
                let frames = input_buffer_frames(settings).unwrap();
                let bytes = Format::float(settings)
                    .unwrap()
                    .packet_bytes(frames)
                    .unwrap();
                assert!(bytes <= MAX_PACKET_BYTES);
                assert!(frames <= rate.div_ceil(4));
                // Even the largest admitted format retains over 80 ms, the
                // controlled stall that exposed the 48-ms default-buffer fault.
                assert!(u64::from(frames) * 1000 >= u64::from(rate) * 80);
            }
        }
        assert_eq!(
            input_buffer_frames(Settings {
                sample_rate: 192000,
                channels: 8
            }),
            Ok(32768)
        );
        assert!(
            input_buffer_frames(Settings {
                sample_rate: 0,
                channels: 2
            })
            .is_err()
        );
        assert!(
            input_buffer_frames(Settings {
                sample_rate: 48000,
                channels: 9
            })
            .is_err()
        );
    }
    #[test]
    fn negotiated_float_format_obeys_existing_writer_and_packet_bounds() {
        use super::super::{audio_source::Format, audio_worker::Settings};
        let format = Format::float(Settings {
            sample_rate: 48000,
            channels: 2,
        })
        .unwrap();
        assert_eq!(format.frame_bytes(), 8);
        assert_eq!(format.packet_bytes(1024), Ok(8192));
        assert_eq!(format.packet_bytes(48001), Err(Error::Input));
        for settings in [
            Settings {
                sample_rate: 0,
                channels: 1,
            },
            Settings {
                sample_rate: 48000,
                channels: 9,
            },
        ] {
            assert!(Format::float(settings).is_err());
        }
    }
    #[test]
    fn only_explicit_positive_canonical_input_ids_are_admitted() {
        assert_eq!(input_id("android-input:17"), Ok(17));
        for id in [
            "",
            "17",
            "android-input:0",
            "android-input:-1",
            "android-input:+1",
            "android-input:01",
            "android-input:2147483648",
            "android-output:1",
            "android-input:1\0",
        ] {
            assert_eq!(input_id(id), Err(Error::Input));
        }
    }
    #[test]
    fn frame_time_uses_device_position_in_both_directions_without_arrival_time() {
        assert_eq!(
            sample_time_ns(0, 480, 1_010_000_000, 48000),
            Ok(1_000_000_000)
        );
        assert_eq!(
            sample_time_ns(960, 480, 1_010_000_000, 48000),
            Ok(1_020_000_000)
        );
        assert_eq!(sample_time_ns(0, 0, 1, 48000), Ok(1));
        for args in [
            (0, -1, 1, 48000),
            (0, 0, 0, 48000),
            (0, 0, 1, 0),
            (0, 0, 1, 192001),
            (0, i64::MAX, 1, 48000),
        ] {
            assert_eq!(
                sample_time_ns(args.0, args.1, args.2, args.3),
                Err(Error::Timestamp)
            );
        }
    }
}
