//! Offline binding to explicitly selected native originals. No import/deletion.
use localtake_native_core::originals::Archive;
use std::{path::PathBuf, sync::atomic::AtomicBool};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 7 {
        return Err("usage: web_archive_originals_check EXISTING_SOURCE EXISTING_WEB ROOM TAKE PARTICIPANT.archive.json RECORDING_ID PARTICIPANT_ID".into());
    }
    let source = PathBuf::from(&args[0]);
    let web_root = PathBuf::from(&args[1]);
    if !source.is_dir() || !web_root.is_dir() {
        return Err("both archive directories must already exist".into());
    }
    let source = std::fs::canonicalize(source)?;
    let web_root = std::fs::canonicalize(web_root)?;
    let a = Archive::open(&source)?;
    let other = (source != web_root)
        .then(|| Archive::open(&web_root))
        .transpose()?;
    let path = [
        args[2].to_str().ok_or("invalid room")?.to_owned(),
        args[3].to_str().ok_or("invalid take")?.to_owned(),
    ];
    let result = a.check_web_archive_originals(
        args[5].to_str().ok_or("invalid recording ID")?.parse()?,
        args[6].to_str().ok_or("invalid participant ID")?.parse()?,
        other.as_ref().unwrap_or(&a),
        &path,
        args[4].to_str().ok_or("invalid catalog filename")?,
        &AtomicBool::new(false),
        |_| {},
    )?;
    serde_json::to_writer(std::io::stdout().lock(), &result)?;
    println!();
    Ok(())
}
