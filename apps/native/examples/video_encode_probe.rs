//! Synthetic-only driver for the real Windows MFT and existing original writer.
//! Never opens a media source, user profile or network. Output root must be new.
#[path = "../src/video_encoder.rs"]
#[allow(dead_code)]
mod video_encoder;

#[cfg(windows)]
fn encode(
    root: std::path::PathBuf,
    fixture: serde_json::Value,
    mode: String,
) -> Result<serde_json::Value, Box<dyn std::error::Error + Send + Sync>> {
    use localtake_native_core::originals::{Archive, Recording, Track};
    use serde_json::json;
    use video_encoder::{Error, Packet, Settings, Time, windows::Encoder};
    let recording: Recording = serde_json::from_value(fixture["recording"].clone())?;
    let track: Track = serde_json::from_value(fixture["track"].clone())?;
    let settings = Settings {
        width: 320,
        height: 180,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    };
    if track.width != Some(settings.width)
        || track.height != Some(settings.height)
        || track.frame_rate != Some(30.)
        || track.bitrate != Some(2_000_000.)
    {
        return Err("fixture must match synthetic codec settings".into());
    }
    std::fs::create_dir(&root)?; // Refuse to open an existing/user archive.
    let archive = Archive::open(root)?;
    archive.prepare(&recording, &track)?;
    let mut encoder = Encoder::new(settings)?;
    encoder.prime()?;
    let description_bytes = encoder.description().len();
    let mut writer = archive.avc(&recording, &track, 0, 5_000_000, encoder.description())?;
    let mut frames = Vec::new();
    let mut sink = |packet: Packet| {
        if mode == "sink-error" && frames.len() == 12 {
            return Err(Error::Sink);
        }
        writer
            .packet(
                packet.timestamp_us,
                packet.duration_us,
                packet.key,
                packet.bytes.into(),
            )
            .map_err(|_| Error::Sink)?;
        frames.push(json!({"timestampUs":packet.timestamp_us,"durationUs":packet.duration_us,"key":packet.key}));
        Ok(())
    };
    let mut bytes = vec![128; settings.frame_bytes()?];
    if mode == "invalid-frame" {
        assert_eq!(
            encoder.push(
                &bytes[..1],
                Time {
                    timestamp_us: 5_000_000,
                    duration_us: 33333
                },
                &mut sink
            ),
            Err(Error::Input)
        );
        assert_eq!(
            encoder.push(
                &bytes,
                Time {
                    timestamp_us: 5_000_000,
                    duration_us: 33333
                },
                &mut sink
            ),
            Err(Error::State)
        );
        assert_eq!(encoder.finish(&mut sink), Err(Error::State));
        drop(encoder);
        drop(sink);
        drop(writer);
        let report = archive.scan(recording.recording_id, recording.participant_id)?;
        assert!(report.segments.is_empty() && !report.complete);
        return Ok(json!({"mode":mode,"poisoned":true,"report":report}));
    }
    let mut timestamp = 5_000_000;
    let mut failed = false;
    for index in 0..60 {
        // Changing gray NV12 frames: Y in limited range, neutral U/V. No device.
        bytes[..settings.width as usize * settings.height as usize].fill(32 + index * 3);
        let duration = [33333, 50000, 16667][index as usize % 3];
        let result = encoder.push(
            &bytes,
            Time {
                timestamp_us: timestamp,
                duration_us: duration,
            },
            &mut sink,
        );
        if index == 0 && mode == "encode" {
            assert_eq!(
                encoder.prime(),
                Err(Error::State),
                "an active take must not be flushed by preparation"
            );
        }
        if mode == "sink-error" && result == Err(Error::Sink) {
            assert_eq!(encoder.finish(&mut sink), Err(Error::State));
            assert_eq!(
                encoder.push(
                    &bytes,
                    Time {
                        timestamp_us: timestamp,
                        duration_us: duration
                    },
                    &mut sink
                ),
                Err(Error::State)
            );
            failed = true;
            break;
        }
        result?;
        timestamp += u64::from(duration);
    }
    if mode == "sink-error" {
        if !failed {
            return Err("synthetic sink fault was not reached".into());
        }
        drop(encoder);
        drop(sink);
        drop(writer);
        let report = archive.scan(recording.recording_id, recording.participant_id)?;
        assert!(report.segments.is_empty() && !report.complete);
        return Ok(
            json!({"mode":mode,"poisoned":true,"outputFramesBeforeFault":frames.len(),"report":report}),
        );
    }
    encoder.finish(&mut sink)?;
    assert_eq!(encoder.finish(&mut sink), Err(Error::State));
    assert_eq!(
        encoder.push(
            &bytes,
            Time {
                timestamp_us: timestamp,
                duration_us: 33333
            },
            &mut sink
        ),
        Err(Error::State)
    );
    drop(encoder);
    drop(sink);
    let segment = writer.finish(|_| {})?;
    let report = archive.scan(recording.recording_id, recording.participant_id)?;
    assert_eq!(frames.len(), 60);
    assert_eq!(report.segments.len(), 1);
    assert!(!report.complete); // No capture completion/timing proof is fabricated.
    Ok(
        json!({"mode":mode,"encoder":"Microsoft synchronous H.264 MFT","source":"synthetic NV12","descriptionBytes":description_bytes,"frames":frames,"segment":segment,"report":report}),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    {
        let mut args = std::env::args_os().skip(1);
        let root =
            std::path::PathBuf::from(args.next().ok_or("provide a new disposable output root")?);
        let fixture =
            std::path::PathBuf::from(args.next().ok_or("provide synthetic metadata JSON")?);
        let mode = args
            .next()
            .unwrap_or_else(|| "encode".into())
            .into_string()
            .map_err(|_| "invalid mode")?;
        if args.next().is_some()
            || !["encode", "sink-error", "invalid-frame"].contains(&mode.as_str())
        {
            return Err("invalid arguments".into());
        }
        if std::fs::metadata(&fixture)?.len() > 65536 {
            return Err("fixture too large".into());
        }
        let fixture = serde_json::from_slice(&std::fs::read(fixture)?)?;
        let result = std::thread::Builder::new()
            .name("synthetic-video-encoder".into())
            .spawn(move || encode(root, fixture, mode))?
            .join()
            .map_err(|_| "video encoder worker panicked")?
            .map_err(|e| e.to_string())?;
        println!("{result}");
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Windows encoder adapter unavailable".into())
    }
}
