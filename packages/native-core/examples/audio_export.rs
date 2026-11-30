//! Explicit, local audio-only export entry point. No network or devices.
use localtake_native_core::originals::Archive;
use std::{path::PathBuf, sync::atomic::AtomicBool};
use uuid::Uuid;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 4 {
        return Err(
            "usage: audio_export SOURCE_ARCHIVE EXISTING_DESTINATION RECORDING_ID PARTICIPANT_ID"
                .into(),
        );
    }
    let recording = Uuid::parse_str(args[2].to_str().ok_or("invalid recording ID")?)?;
    let participant = Uuid::parse_str(args[3].to_str().ok_or("invalid participant ID")?)?;
    let source = PathBuf::from(&args[0]);
    if !source.join("local").is_dir() {
        return Err("existing original archive required".into());
    }
    let archive = Archive::open(source)?;
    let result = archive.export_audio(
        recording,
        participant,
        &PathBuf::from(&args[1]),
        &AtomicBool::new(false),
        |_| {},
    )?;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
