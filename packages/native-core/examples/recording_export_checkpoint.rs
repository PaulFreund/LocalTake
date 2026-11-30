//! Synthetic crash fixture: pause at a selected real export callback while
//! the archive/export leases remain owned. The parent must observe and guard
//! this exact process before terminating it. No release gate or normal success.
use localtake_native_core::originals::{Archive, RecordingExportStage};
use std::{
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};
use uuid::Uuid;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(5..=6).contains(&args.len()) {
        return Err("usage: recording_export_checkpoint SOURCE DESTINATION RECORDING_ID PARTICIPANT_ID CHECKPOINT_JSON [MediaPublished|ManifestSynced]".into());
    }
    let stage_name = args
        .get(5)
        .map(|s| s.to_str().ok_or("stage text"))
        .transpose()?
        .unwrap_or("MediaPublished");
    let selected_stage = match stage_name {
        "MediaPublished" => RecordingExportStage::MediaPublished,
        "ManifestSynced" => RecordingExportStage::ManifestSynced,
        _ => return Err("unsupported bounded checkpoint stage".into()),
    };
    let source = PathBuf::from(&args[0]).canonicalize()?;
    let destination = PathBuf::from(&args[1]).canonicalize()?;
    let recording = Uuid::parse_str(args[2].to_str().ok_or("recording UUID")?)?;
    let participant = Uuid::parse_str(args[3].to_str().ok_or("participant UUID")?)?;
    let checkpoint = PathBuf::from(&args[4]);
    let parent = checkpoint
        .parent()
        .ok_or("checkpoint parent")?
        .canonicalize()?;
    let work = std::env::current_dir()?.join("work").canonicalize()?;
    if parent.parent() != Some(work.as_path())
        || !parent
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("export-abort-")
        || source != parent.join("source")
        || destination != parent.join("destination")
        || !source.join("local").is_dir()
        || checkpoint.file_name().unwrap() != "checkpoint.json"
        || checkpoint.exists()
        || std::fs::read_dir(&destination)?.next().is_some()
    {
        return Err("requires a fresh private synthetic work root".into());
    }
    let archive = Archive::open(&source)?;
    let mut reached = 0usize;
    let _ = archive.export_recording(
        recording,
        participant,
        &destination,
        &AtomicBool::new(false),
        |stage| {
            if stage != selected_stage {
                return;
            }
            reached += 1;
            assert_eq!(reached, 1, "stop at the first selected real callback");
            let proof = serde_json::json!({
                "formatVersion": 1, "syntheticOnly": true,
                "stage": stage_name, "checkpointCallbacks": reached,
                "pid": std::process::id(), "executable": std::env::current_exe().unwrap(),
                "source": source, "destination": destination,
                "recordingId": recording, "participantId": participant,
                "holdLimitMs": 30000, "callbackWillNotReturnNormally": true,
                "normalExportReturnOrJoinsNotClaimed": true
            });
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&checkpoint)
                .unwrap();
            serde_json::to_writer_pretty(&mut file, &proof).unwrap();
            file.write_all(b"\n").unwrap();
            file.sync_all().unwrap();
            drop(file);
            let mut stdout = std::io::stdout().lock();
            serde_json::to_writer(&mut stdout, &proof).unwrap();
            stdout.write_all(b"\n").unwrap();
            stdout.flush().unwrap();
            drop(stdout);
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(30) {
                std::thread::sleep(Duration::from_millis(25));
            }
            panic!("parent did not terminate the observed process within the bounded checkpoint");
        },
    )?;
    Err("fixture returned without its expected process interruption".into())
}
