//! Offline roster-bound export; no device, profile or network access.
use localtake_native_core::originals::Archive;
use std::{path::PathBuf, sync::atomic::AtomicBool};
use uuid::Uuid;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 3 {
        return Err(
            "usage: session_export SOURCE_ARCHIVE EXISTING_DESTINATION RECORDING_ID".into(),
        );
    }
    let source = PathBuf::from(&args[0]);
    if !source.join("local").is_dir() {
        return Err(
            "source archive must already contain local originals or a session roster".into(),
        );
    }
    let recording = Uuid::parse_str(args[2].to_str().ok_or("invalid recording ID")?)?;
    let archive = Archive::open(&source)?;
    let result = archive.export_session(
        recording,
        &PathBuf::from(&args[1]),
        &AtomicBool::new(false),
        |_| {},
    )?;
    serde_json::to_writer(std::io::stdout().lock(), &result)?;
    println!();
    Ok(())
}
