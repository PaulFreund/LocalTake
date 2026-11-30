//! Opt-in, synthetic process-boundary integration fixture. The controller must
//! verify the exact child lifetime before killing it; no production fault hook.
use super::*;
use crate::original_tests::{audio, epoch, fixture as audio_fixture, video_fixture};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Instant,
};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    recording: Recording,
    track: Track,
    baseline: Segment,
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> T {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn save(path: &Path, value: &impl Serialize) {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .unwrap();
    serde_json::to_writer_pretty(&mut file, value).unwrap();
    file.write_all(b"\n").unwrap();
    file.sync_all().unwrap();
}

fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(base: &Path, root: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            assert!(
                !fs::symlink_metadata(&path)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
            if path.is_dir() {
                walk(base, &path, out);
            } else if path.extension().is_none_or(|e| e != "lock") {
                assert!(fs::metadata(&path).unwrap().len() < 16 * 1024 * 1024);
                out.insert(
                    path.strip_prefix(base).unwrap().to_owned(),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn video_input() -> (Track, Vec<u8>, Vec<(u32, bool, bytes::Bytes)>) {
    let file = File::open("tests/fixtures/h264-2s.mp4").unwrap();
    let mut reader =
        mp4::Mp4Reader::read_header(file.try_clone().unwrap(), file.metadata().unwrap().len())
            .unwrap();
    assert_eq!(reader.tracks().len(), 1);
    let media = reader.tracks().get(&1).unwrap();
    assert_eq!(
        (media.width(), media.height(), media.sample_count()),
        (320, 180, 20)
    );
    let sps = media.sequence_parameter_set().unwrap();
    let pps = media.picture_parameter_set().unwrap();
    let mut config = vec![1, sps[1], sps[2], sps[3], 0xff, 0xe1];
    config.extend((sps.len() as u16).to_be_bytes());
    config.extend(sps);
    config.push(1);
    config.extend((pps.len() as u16).to_be_bytes());
    config.extend(pps);
    let timescale = media.timescale();
    let (_, mut track, _) = video_fixture();
    track.frame_rate = Some(10.0);
    let mut samples = Vec::new();
    for n in 1..=20 {
        let sample = reader.read_sample(1, n).unwrap().unwrap();
        assert_eq!(sample.rendering_offset, 0);
        let duration =
            u32::try_from(u64::from(sample.duration) * 1_000_000 / u64::from(timescale)).unwrap();
        samples.push((duration, sample.is_sync, sample.bytes));
    }
    (track, config, samples)
}

fn checkpoint(root: &Path, stage: &str, f: &Fixture, archive: &Archive) -> ! {
    save(
        &root.join("checkpoint.json"),
        &json!({
            "pid":std::process::id(), "executable":std::env::current_exe().unwrap(),
            "root":root, "stage":stage, "recordingId":f.recording.recording_id,
            "participantId":f.recording.participant_id, "trackId":f.track.track_id,
            "scan":archive.scan(f.recording.recording_id,f.recording.participant_id).unwrap(),
            "holdLimitMs":60000, "syntheticOnly":true, "callbackReturnsNormally":false,
            "normalShutdownClaimed":false
        }),
    );
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("controller did not stop the observed child within its bounded hold");
}

fn capture(root: &Path, kind: &str, selected: &str) {
    assert!(!root.join("source").exists());
    fs::create_dir(root.join("source")).unwrap();
    let archive = Archive::open(root.join("source")).unwrap();
    let (mut recording, mut track) = audio_fixture();
    let (video, config, packets) = video_input();
    if kind != "audio" {
        track = video;
        if kind == "screen" {
            track.kind = Kind::Screen;
        }
        recording.track_ids = vec![track.track_id];
    }
    let pcm: Vec<f32> = (0..4800)
        .flat_map(|n| [((n % 101) as f32 - 50.0) / 100.0, -0.25])
        .collect();
    let baseline = if kind == "audio" {
        audio(&archive, &recording, &track, 0, 0, &pcm).unwrap()
    } else {
        let mut writer = archive.avc(&recording, &track, 0, 0, &config).unwrap();
        let mut at = 0;
        for (duration, key, bytes) in &packets {
            writer.packet(at, *duration, *key, bytes.clone()).unwrap();
            at += u64::from(*duration);
        }
        writer.finish(|_| {}).unwrap()
    };
    let f = Fixture {
        recording,
        track,
        baseline,
    };
    save(&root.join("fixture.json"), &f);
    let pause = |stage: CommitStage| {
        let name = match stage {
            CommitStage::MediaSynced => "mediaSynced",
            CommitStage::MediaPublished => "mediaPublished",
            CommitStage::ReceiptPublished => "receiptPublished",
        };
        if name == selected {
            checkpoint(root, name, &f, &archive);
        }
    };
    if kind == "audio" {
        let mut writer = archive.audio(&f.recording, &f.track, 1, 4800).unwrap();
        writer.samples(&pcm).unwrap();
        if selected == "unfinalized" {
            let dir = epoch(&root.join("source"), &f.recording, &f.track);
            let path = fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| {
                    p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with(".uncommitted-")
                        && p.extension().is_some_and(|e| e == "wav")
                })
                .unwrap();
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)
                .unwrap()
                .sync_all()
                .unwrap();
            checkpoint(root, selected, &f, &archive);
        }
        writer.finish(pause).unwrap();
    } else {
        let mut writer = archive
            .avc(&f.recording, &f.track, 1, 2_000_000, &config)
            .unwrap();
        let mut at = 2_000_000;
        for (duration, key, bytes) in packets {
            writer.packet(at, duration, key, bytes).unwrap();
            at += u64::from(duration);
        }
        writer.finish(pause).unwrap();
    }
    panic!("expected an externally interrupted callback");
}

fn export(a: &Archive, f: &Fixture, destination: &Path) -> RecordingExport {
    let result = a
        .export_recording(
            f.recording.recording_id,
            f.recording.participant_id,
            destination,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert!(
        !result.manifest.source_complete
            && !result.manifest.retirement_allowed
            && !result.manifest.session_membership_verified
            && !result.manifest.uncommitted_copied
    );
    assert_eq!(result.manifest.media.len(), 1);
    let before = files(&result.directory);
    let times: Vec<_> = before
        .keys()
        .map(|p| {
            fs::metadata(result.directory.join(p))
                .unwrap()
                .modified()
                .unwrap()
        })
        .collect();
    let repeat = a
        .export_recording(
            f.recording.recording_id,
            f.recording.participant_id,
            destination,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert_eq!(result.directory, repeat.directory);
    assert_eq!(files(&repeat.directory), before);
    for (p, time) in before.keys().zip(times) {
        assert_eq!(
            fs::metadata(repeat.directory.join(p))
                .unwrap()
                .modified()
                .unwrap(),
            time
        );
    }
    result
}

fn recover(root: &Path, selected: &str, negative: &str, reopen: bool) {
    let f: Fixture = read(&root.join("fixture.json"));
    let source = root.join("source");
    let archive = Arc::new(Archive::open(&source).unwrap());
    let baseline_path = epoch(&source, &f.recording, &f.track).join(&f.baseline.file_name);
    let baseline_bytes = fs::read(&baseline_path).unwrap();
    let before = archive
        .scan(f.recording.recording_id, f.recording.participant_id)
        .unwrap();
    assert!(!before.complete);
    assert!(before.segments.contains(&f.baseline));
    if !reopen {
        assert_eq!(
            before.segments.len(),
            if selected == "receiptPublished" { 2 } else { 1 }
        );
    }
    let raw_before = files(&source);
    let recovery = archive
        .recover(f.recording.recording_id, f.recording.participant_id)
        .unwrap();
    let finalized = selected != "unfinalized" && negative == "none";
    assert_eq!(
        recovery.repaired,
        usize::from(!reopen && finalized && selected != "receiptPublished")
    );
    assert_eq!(recovery.issues.is_empty(), negative == "none");
    let report = archive
        .scan(f.recording.recording_id, f.recording.participant_id)
        .unwrap();
    assert_eq!(report.segments.len(), if finalized { 2 } else { 1 });
    assert!(!report.complete && !report.coverage_verified);
    assert!(report.segments.contains(&f.baseline));
    assert_eq!(fs::read(&baseline_path).unwrap(), baseline_bytes);
    assert!(
        !source
            .join("local")
            .join(f.recording.recording_id.to_string())
            .join(f.recording.participant_id.to_string())
            .join("completion.json")
            .exists()
    );
    // Verified media may be promoted from its temporary name; only normal
    // recovery may retire its identical journal/link. Every other byte stays.
    for (path, bytes) in &raw_before {
        if source.join(path).exists() {
            assert_eq!(&fs::read(source.join(path)).unwrap(), bytes);
        } else {
            assert!(
                finalized
                    && path
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with(".uncommitted-")
            );
        }
    }
    if !finalized {
        assert_eq!(files(&source), raw_before);
        assert!(!report.uncommitted.is_empty());
    }
    let once = files(&source);
    assert_eq!(
        archive
            .recover(f.recording.recording_id, f.recording.participant_id)
            .unwrap()
            .repaired,
        0
    );
    assert_eq!(files(&source), once);
    let own_export = export(&archive, &f, &root.join("export"));
    let context: SendContext = SendContext {
        room_id: f.recording.room_id.unwrap(),
        source_id: f.recording.participant_id,
        destination_id: read::<Value>(&root.join("config.json"))["destinationId"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap(),
    };
    let destination = Arc::new(Archive::open(root.join("received")).unwrap());
    let mut sender = Sender::new(archive.clone(), context).unwrap();
    let mut receiver = Receiver::new(
        destination.clone(),
        ReceiveContext {
            room_id: context.room_id,
            source_id: context.source_id,
            destination_id: context.destination_id,
        },
    )
    .unwrap();
    let mut offered = 0;
    if !reopen {
        let (_, entries) = begin(&mut sender, &f.recording, Some(&mut receiver));
        assert!(entries.iter().all(|e| !e.path.contains(".uncommitted-")
            && !e.path.contains(".sequence-")
            && !e.path.ends_with(".pending.json")));
        offered = entries.len();
        assert_eq!(
            finish(&mut sender, &mut receiver, true).unwrap(),
            (offered, 0)
        );
    }
    assert!(matches!(
        sender
            .work(Input::Start(f.recording.recording_id), |_| {})
            .unwrap(),
        Output::Started(None)
    ));
    let received = destination
        .scan(f.recording.recording_id, f.recording.participant_id)
        .unwrap();
    assert_eq!(received.segments, report.segments);
    assert!(!received.complete);
    let received_export = export(&destination, &f, &root.join("received-export"));
    // Source-only uncommitted evidence changes the report fingerprint and
    // export path. The receiver must contain the exact same verified media.
    assert_eq!(
        received_export
            .manifest
            .media
            .iter()
            .map(|m| (m.bytes, &m.sha256))
            .collect::<Vec<_>>(),
        own_export
            .manifest
            .media
            .iter()
            .map(|m| (m.bytes, &m.sha256))
            .collect::<Vec<_>>()
    );
    let raw_after = files(&source);
    for (path, bytes) in &once {
        assert_eq!(raw_after.get(path), Some(bytes));
    }
    // The sole allowed addition is the normal target-specific transfer receipt.
    assert!(
        raw_after
            .keys()
            .filter(|p| !once.contains_key(*p))
            .all(|p| p
                .to_string_lossy()
                .replace('\\', "/")
                .contains("/metadata/transfers/"))
    );
    save(
        &root.join(if reopen {
            "reopen-proof.json"
        } else {
            "recovery-proof.json"
        }),
        &json!({
            "pid":std::process::id(), "stage":selected, "negative":negative,
            "before":before, "recovery":recovery, "report":report, "received":received,
            "offeredFiles":offered, "normalEndAcks":usize::from(!reopen),
            "sourceExport":own_export, "receivedExport":received_export,
            "baselineBytesPreserved":true, "repeatBytesAndTimesPreserved":true,
            "completionInvented":false, "freshProcessReopen":reopen
        }),
    );
    drop(sender);
    drop(receiver);
    drop(destination);
    drop(archive);
    let again = Archive::open(&source).unwrap();
    assert_eq!(
        again
            .scan(f.recording.recording_id, f.recording.participant_id)
            .unwrap()
            .segments,
        report.segments
    );
    drop(again);
    save(
        &root.join(if reopen {
            "reopen-returned.json"
        } else {
            "recovery-returned.json"
        }),
        &json!({"pid":std::process::id(),"archiveOwnersDropped":true,"archiveReopenedAfterOwnersDropped":true}),
    );
}

#[test]
#[ignore = "requires an isolated synthetic root and an exact owned-process controller"]
fn native_segment_commit_process_stage() {
    assert_eq!(
        std::env::var("LOCALTAKE_SEGMENT_CRASH_SYNTHETIC").as_deref(),
        Ok("true")
    );
    let root = PathBuf::from(std::env::var_os("LOCALTAKE_SEGMENT_CRASH_ROOT").unwrap())
        .canonicalize()
        .unwrap();
    let work = std::env::current_dir()
        .unwrap()
        .join("work")
        .canonicalize()
        .unwrap();
    assert_eq!(root.parent(), Some(work.as_path()));
    assert!(
        root.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("native-segment-crash-case-")
    );
    let config: Value = read(&root.join("config.json"));
    let stage = config["stage"].as_str().unwrap();
    let kind = config["kind"].as_str().unwrap();
    let negative = config["negative"].as_str().unwrap();
    assert!(
        [
            "mediaSynced",
            "mediaPublished",
            "receiptPublished",
            "unfinalized"
        ]
        .contains(&stage)
    );
    assert!(["audio", "video", "screen"].contains(&kind));
    assert!(["none", "corrupt", "collision"].contains(&negative));
    match std::env::var("LOCALTAKE_SEGMENT_CRASH_PHASE")
        .unwrap()
        .as_str()
    {
        "capture" => capture(&root, kind, stage),
        "recover" => recover(&root, stage, negative, false),
        "reopen" => recover(&root, stage, negative, true),
        _ => panic!("unknown explicit fixture phase"),
    }
}
