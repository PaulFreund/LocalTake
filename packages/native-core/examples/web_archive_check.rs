//! Offline check of listed Web archive outputs; no devices, network or deletion.
use localtake_native_core::originals::Archive;
use std::{path::PathBuf, sync::atomic::AtomicBool};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 4 {
        return Err(
            "usage: web_archive_check EXISTING_ARCHIVE ROOM TAKE PARTICIPANT.archive.json".into(),
        );
    }
    let root = PathBuf::from(&args[0]);
    if !root.is_dir() {
        return Err("archive directory must already exist".into());
    }
    let path = [
        args[1].to_str().ok_or("invalid room")?.to_owned(),
        args[2].to_str().ok_or("invalid take")?.to_owned(),
    ];
    let a = Archive::open(&root)?;
    let result = a.check_web_archive_files(
        &path,
        args[3].to_str().ok_or("invalid catalog filename")?,
        &AtomicBool::new(false),
        |_| {},
    )?;
    serde_json::to_writer(std::io::stdout().lock(), &result)?;
    println!();
    Ok(())
}
