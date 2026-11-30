//! Explicit local participant export; no network, sensor or original cleanup.
use localtake_native_core::originals::Archive;
use std::{path::PathBuf, sync::atomic::AtomicBool};
use uuid::Uuid;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 4 {
        return Err("usage: recording_export SOURCE_ARCHIVE EXISTING_DESTINATION RECORDING_ID PARTICIPANT_ID".into());
    }
    let source = PathBuf::from(&args[0]);
    if !source.join("local").is_dir() {
        return Err("selected source archive does not exist".into());
    }
    let archive = Archive::open(source)?;
    let result = archive.export_recording(
        Uuid::parse_str(args[2].to_str().ok_or("invalid recording UUID")?)?,
        Uuid::parse_str(args[3].to_str().ok_or("invalid participant UUID")?)?,
        &PathBuf::from(&args[1]),
        &AtomicBool::new(false),
        |_| {},
    )?;
    serde_json::to_writer(std::io::stdout().lock(), &result)?;
    println!();
    Ok(())
}
