//! Explicit local raw-original import. No sensor, network or source cleanup.
use localtake_native_core::originals::Archive;
use std::{path::PathBuf, sync::atomic::AtomicBool};
use uuid::Uuid;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 4 {
        return Err("usage: originals_import SOURCE_ARCHIVE EXISTING_DESTINATION_ARCHIVE RECORDING_ID PARTICIPANT_ID".into());
    }
    let source = PathBuf::from(&args[0]);
    let destination = PathBuf::from(&args[1]);
    if !source.join("local").is_dir() || !destination.is_dir() {
        return Err(
            "select an existing raw-original source archive and destination directory".into(),
        );
    }
    let recording = Uuid::parse_str(args[2].to_str().ok_or("invalid recording UUID")?)?;
    let participant = Uuid::parse_str(args[3].to_str().ok_or("invalid participant UUID")?)?;
    let source = Archive::open(source)?;
    let destination = Archive::open(destination)?;
    let result = destination.import_originals(
        &source,
        recording,
        participant,
        &AtomicBool::new(false),
        |_| {},
    )?;
    serde_json::to_writer(std::io::stdout().lock(), &result)?;
    println!();
    Ok(())
}
