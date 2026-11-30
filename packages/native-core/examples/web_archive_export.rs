//! Explicit local Web archive publication; no capture, network or retirement.
use localtake_native_core::originals::Archive;
use std::{path::PathBuf, sync::atomic::AtomicBool};
use uuid::Uuid;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 6 {
        return Err("usage: web_archive_export SOURCE_ARCHIVE EXISTING_WEB_ROOT ROOM TAKE RECORDING_ID PARTICIPANT_ID".into());
    }
    let source = PathBuf::from(&args[0]);
    if !source.join("local").is_dir() {
        return Err("selected source archive does not exist".into());
    }
    let archive = Archive::open(source)?;
    let path = [
        args[2].to_str().ok_or("invalid room directory")?.to_owned(),
        args[3].to_str().ok_or("invalid take directory")?.to_owned(),
    ];
    let result = archive.export_web_archive(
        Uuid::parse_str(args[4].to_str().ok_or("invalid recording UUID")?)?,
        Uuid::parse_str(args[5].to_str().ok_or("invalid participant UUID")?)?,
        &PathBuf::from(&args[1]),
        &path,
        &AtomicBool::new(false),
        |_| {},
    )?;
    serde_json::to_writer(std::io::stdout().lock(), &result)?;
    println!();
    Ok(())
}
