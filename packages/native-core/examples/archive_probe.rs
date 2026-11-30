//! Synthetic-only NDJSON harness for the real native segment/file API. It
//! never opens a device, network connection, user archive or transfer channel.
use base64::{Engine, engine::general_purpose::STANDARD};
use localtake_native_core::originals::*;
use localtake_native_core::{
    original_transfer::{ReceiveContext, ReceiveStage},
    original_worker::{Input as Work, Worker},
};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::HashMap,
    io::{BufRead, Write},
    path::PathBuf,
    sync::Arc,
    sync::atomic::{AtomicUsize, Ordering},
};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Input {
    Init {
        recording: Recording,
        tracks: Vec<Track>,
    },
    #[serde(rename = "audio.begin", rename_all = "camelCase")]
    AudioBegin {
        track_id: Uuid,
        sequence: u32,
        sample_start: u64,
    },
    #[serde(rename = "audio.data")]
    AudioData {
        data: String,
    },
    #[serde(rename = "audio.finish")]
    AudioFinish,
    #[serde(rename = "video.begin", rename_all = "camelCase")]
    VideoBegin {
        track_id: Uuid,
        sequence: u32,
        media_start_us: u64,
        description: String,
    },
    #[serde(rename = "video.packet", rename_all = "camelCase")]
    VideoPacket {
        timestamp_us: u64,
        duration_us: u32,
        key: bool,
        data: String,
    },
    #[serde(rename = "video.finish")]
    VideoFinish,
    #[serde(rename_all = "camelCase")]
    Report {
        recording_id: Option<Uuid>,
        participant_id: Option<Uuid>,
    },
    Catalog,
    #[serde(rename = "web.catalog")]
    WebCatalog,
    #[serde(rename = "web.archive.check", rename_all = "camelCase")]
    WebArchiveCheck {
        path: [String; 2],
        catalog_file: String,
    },
    #[serde(rename = "web.archive.originals.check", rename_all = "camelCase")]
    WebArchiveOriginalsCheck {
        recording_id: Uuid,
        participant_id: Uuid,
        web_directory: PathBuf,
        path: [String; 2],
        catalog_file: String,
    },
    #[serde(rename = "web.archive.export", rename_all = "camelCase")]
    WebArchiveExport {
        recording_id: Uuid,
        participant_id: Uuid,
        destination: PathBuf,
        path: [String; 2],
    },
    Sessions,
    #[serde(rename = "session.remember", rename_all = "camelCase")]
    RememberSession {
        state: localtake_native_core::RoomState,
        own: Uuid,
    },
    #[serde(rename_all = "camelCase")]
    Recover {
        recording_id: Uuid,
        participant_id: Uuid,
    },
    Finish {
        completion: Completion,
    },
    #[serde(rename = "audio.export", rename_all = "camelCase")]
    ExportAudio {
        recording_id: Uuid,
        participant_id: Uuid,
        destination: PathBuf,
    },
    #[serde(rename = "video.export", rename_all = "camelCase")]
    ExportVideo {
        recording_id: Uuid,
        participant_id: Uuid,
        destination: PathBuf,
    },
    #[serde(rename = "recording.export", rename_all = "camelCase")]
    ExportRecording {
        recording_id: Uuid,
        participant_id: Uuid,
        destination: PathBuf,
    },
    #[serde(rename = "session.export", rename_all = "camelCase")]
    ExportSession {
        recording_id: Uuid,
        destination: PathBuf,
    },
    #[serde(rename = "receive.context")]
    ReceiveContext {
        context: ReceiveContext,
    },
    #[serde(rename = "receive.control")]
    ReceiveControl {
        data: String,
    },
    #[serde(rename = "receive.marker")]
    ReceiveMarker {
        data: String,
    },
    #[serde(rename = "receive.bytes")]
    ReceiveBytes {
        data: String,
    },
    #[serde(rename = "receive.advance")]
    ReceiveAdvance,
    Close,
}
fn emit(value: serde_json::Value) {
    println!("{value}");
    let _ = std::io::stdout().flush();
}
fn progress(stage: CommitStage) {
    boundary(match stage {
        CommitStage::MediaSynced => "mediaSynced",
        CommitStage::MediaPublished => "mediaPublished",
        CommitStage::ReceiptPublished => "receiptPublished",
    });
}
fn receive_progress(stage: ReceiveStage) {
    boundary(match stage {
        ReceiveStage::FileSynced => "fileSynced",
        ReceiveStage::FilePublished => "filePublished",
        ReceiveStage::InventoryPublished => "inventoryPublished",
    });
}
fn boundary(stage: &str) {
    static PAUSE_COUNT: AtomicUsize = AtomicUsize::new(0);
    // Deliberately held only in this test executable: the parent terminates its
    // exact owned PID after observing a real on-disk commit boundary.
    let matching = std::env::var("LOCALTAKE_ARCHIVE_PROBE_PAUSE_AT")
        .ok()
        .as_deref()
        == Some(stage);
    let target = std::env::var("LOCALTAKE_ARCHIVE_PROBE_PAUSE_COUNT")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|n| (1..=300_000).contains(n))
        .unwrap_or(1);
    let paused = matching && PAUSE_COUNT.fetch_add(1, Ordering::Relaxed) + 1 >= target;
    emit(json!({"event":"stage","stage":stage,"paused":paused}));
    if paused {
        loop {
            std::thread::park();
        }
    }
}
fn decode(value: &str) -> std::result::Result<Vec<u8>, Box<dyn std::error::Error>> {
    if value.len() > 24 * 1024 * 1024 {
        return Err("probe data budget".into());
    }
    Ok(STANDARD.decode(value).map_err(|_| "invalid probe bytes")?)
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("usage: archive_probe DISPOSABLE_ROOT")?,
    );
    let archive = Arc::new(Archive::open(root)?);
    let mut receiver: Option<Worker> = None;
    let mut recording = None;
    let mut tracks = HashMap::new();
    let mut audio = None;
    let mut video = None;
    emit(json!({"event":"ready"}));
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.len() > 32 * 1024 * 1024 {
            return Err("probe input budget".into());
        }
        let input: Input = serde_json::from_str(&line).map_err(|_| "invalid probe input")?;
        match input {
            Input::Init {
                recording: value,
                tracks: values,
            } => {
                if recording.is_some() || values.is_empty() || values.len() > 16 {
                    return Err("invalid probe initialization".into());
                }
                for track in values {
                    archive.prepare(&value, &track)?;
                    tracks.insert(track.track_id, track);
                }
                recording = Some(value);
                emit(json!({"event":"initialized"}));
            }
            Input::AudioBegin {
                track_id,
                sequence,
                sample_start,
            } => {
                if audio.is_some() {
                    return Err("audio writer already active".into());
                }
                audio = Some(archive.audio(
                    recording.as_ref().ok_or("uninitialized")?,
                    tracks.get(&track_id).ok_or("unknown track")?,
                    sequence,
                    sample_start,
                )?);
                emit(json!({"event":"audio.begin"}));
            }
            Input::AudioData { data } => {
                let bytes = decode(&data)?;
                if bytes.len() % 4 != 0 {
                    return Err("partial float".into());
                }
                let values: Vec<f32> = bytes
                    .chunks_exact(4)
                    .map(|part| f32::from_le_bytes(part.try_into().unwrap()))
                    .collect();
                audio.as_mut().ok_or("no audio writer")?.samples(&values)?;
                emit(json!({"event":"audio.data"}));
            }
            Input::AudioFinish => {
                let receipt = audio.take().ok_or("no audio writer")?.finish(progress)?;
                emit(json!({"event":"committed","segment":receipt}));
            }
            Input::VideoBegin {
                track_id,
                sequence,
                media_start_us,
                description,
            } => {
                if video.is_some() {
                    return Err("video writer already active".into());
                }
                video = Some(archive.avc(
                    recording.as_ref().ok_or("uninitialized")?,
                    tracks.get(&track_id).ok_or("unknown track")?,
                    sequence,
                    media_start_us,
                    &decode(&description)?,
                )?);
                emit(json!({"event":"video.begin"}));
            }
            Input::VideoPacket {
                timestamp_us,
                duration_us,
                key,
                data,
            } => {
                video.as_mut().ok_or("no video writer")?.packet(
                    timestamp_us,
                    duration_us,
                    key,
                    decode(&data)?.into(),
                )?;
                emit(json!({"event":"video.packet"}));
            }
            Input::VideoFinish => {
                let receipt = video.take().ok_or("no video writer")?.finish(progress)?;
                emit(json!({"event":"committed","segment":receipt}));
            }
            Input::Report {
                recording_id,
                participant_id,
            } => {
                let recording_id = recording_id
                    .or_else(|| recording.as_ref().map(|r| r.recording_id))
                    .ok_or("missing recording ID")?;
                let participant_id = participant_id
                    .or_else(|| recording.as_ref().map(|r| r.participant_id))
                    .ok_or("missing participant ID")?;
                emit(json!({"event":"report","report":archive.scan(recording_id,participant_id)?}));
            }
            Input::Catalog => emit(json!({"event":"catalog","entries":archive.catalog()?})),
            Input::WebCatalog => {
                emit(json!({"event":"web.catalog","catalog":archive.web_archives()}))
            }
            Input::WebArchiveCheck { path, catalog_file } => {
                match archive.check_web_archive_files(
                    &path,
                    &catalog_file,
                    &std::sync::atomic::AtomicBool::new(false),
                    |_| {},
                ) {
                    Ok(result) => emit(json!({"event":"web.archive.check","check":result})),
                    Err(error) => {
                        emit(json!({"event":"web.archive.check","error":format!("{error:?}")}))
                    }
                }
            }
            Input::WebArchiveOriginalsCheck {
                recording_id,
                participant_id,
                web_directory,
                path,
                catalog_file,
            } => {
                let result = (|| {
                    let web = Archive::open(&web_directory)?;
                    archive.check_web_archive_originals(
                        recording_id,
                        participant_id,
                        &web,
                        &path,
                        &catalog_file,
                        &std::sync::atomic::AtomicBool::new(false),
                        |stage| {
                            use WebArchiveOriginalCheckStage as S;
                            let stage = match stage {
                                S::ArchiveFiles(_) => return,
                                S::SourceVerified => "webOriginalSourceVerified",
                                S::OriginalFileVerified => "webOriginalFileVerified",
                                S::RecheckingOriginals => "webOriginalRecheckingOriginals",
                                S::RecheckingArchive => "webOriginalRecheckingArchive",
                                S::SourceRechecked => "webOriginalSourceRechecked",
                                S::CatalogBound => "webOriginalCatalogBound",
                            };
                            boundary(stage);
                        },
                    )
                })();
                match result {
                    Ok(result) => {
                        emit(json!({"event":"web.archive.originals.check","check":result}))
                    }
                    Err(error) => emit(
                        json!({"event":"web.archive.originals.check","error":format!("{error:?}")}),
                    ),
                }
            }
            Input::Sessions => emit(json!({"event":"sessions","entries":archive.sessions()?})),
            Input::WebArchiveExport {
                recording_id,
                participant_id,
                destination,
                path,
            } => {
                match archive.export_web_archive(
                    recording_id,
                    participant_id,
                    &destination,
                    &path,
                    &std::sync::atomic::AtomicBool::new(false),
                    |stage| {
                        boundary(match stage {
                            WebArchivePublishStage::NativeExported => "webArchiveNativeExported",
                            WebArchivePublishStage::MediaPublished => "webArchiveMediaPublished",
                            WebArchivePublishStage::MetadataPublished => {
                                "webArchiveMetadataPublished"
                            }
                            WebArchivePublishStage::CatalogSynced => "webArchiveCatalogSynced",
                            WebArchivePublishStage::CatalogPublished => {
                                "webArchiveCatalogPublished"
                            }
                        })
                    },
                ) {
                    Ok(result) => emit(json!({"event":"web.archive.export", "export":result})),
                    Err(error) => {
                        emit(json!({"event":"web.archive.export", "error":format!("{error:?}")}))
                    }
                }
            }
            Input::RememberSession { state, own } => {
                let manifest = archive.remember_session(&state, own, |stage| {
                    boundary(match stage {
                        SessionStage::FileSynced => "sessionFileSynced",
                        SessionStage::Published => "sessionPublished",
                    })
                })?;
                emit(json!({"event":"session.remember","manifest":manifest}));
            }
            Input::ExportAudio {
                recording_id,
                participant_id,
                destination,
            } => {
                let result = archive.export_audio(
                    recording_id,
                    participant_id,
                    &destination,
                    &std::sync::atomic::AtomicBool::new(false),
                    |stage| {
                        boundary(match stage {
                            AudioExportStage::SourceVerified => "audioExportSourceVerified",
                            AudioExportStage::OutputSynced => "audioExportOutputSynced",
                            AudioExportStage::OutputPublished => "audioExportOutputPublished",
                            AudioExportStage::TimelineSynced => "audioExportTimelineSynced",
                            AudioExportStage::TimelinePublished => "audioExportTimelinePublished",
                        })
                    },
                )?;
                emit(json!({"event":"audio.export","export":result}));
            }
            Input::ExportVideo {
                recording_id,
                participant_id,
                destination,
            } => {
                let result = archive.export_video(
                    recording_id,
                    participant_id,
                    &destination,
                    &std::sync::atomic::AtomicBool::new(false),
                    |stage| {
                        boundary(match stage {
                            VideoExportStage::SourceVerified => "videoExportSourceVerified",
                            VideoExportStage::OutputSynced => "videoExportOutputSynced",
                            VideoExportStage::OutputPublished => "videoExportOutputPublished",
                            VideoExportStage::TimelineSynced => "videoExportTimelineSynced",
                            VideoExportStage::TimelinePublished => "videoExportTimelinePublished",
                        });
                    },
                )?;
                emit(json!({"event":"video.export","export":result}));
            }
            Input::ExportRecording {
                recording_id,
                participant_id,
                destination,
            } => {
                let result = archive.export_recording(
                    recording_id,
                    participant_id,
                    &destination,
                    &std::sync::atomic::AtomicBool::new(false),
                    |stage| {
                        boundary(match stage {
                            RecordingExportStage::SourceVerified => "recordingExportSourceVerified",
                            RecordingExportStage::MediaSynced => "recordingExportMediaSynced",
                            RecordingExportStage::MediaPublished => "recordingExportMediaPublished",
                            RecordingExportStage::MetadataSynced => "recordingExportMetadataSynced",
                            RecordingExportStage::MetadataPublished => {
                                "recordingExportMetadataPublished"
                            }
                            RecordingExportStage::ManifestSynced => "recordingExportManifestSynced",
                            RecordingExportStage::ManifestPublished => {
                                "recordingExportManifestPublished"
                            }
                        })
                    },
                )?;
                emit(json!({"event":"recording.export","export":result}));
            }
            Input::ExportSession {
                recording_id,
                destination,
            } => {
                let result = archive.export_session(
                    recording_id,
                    &destination,
                    &std::sync::atomic::AtomicBool::new(false),
                    |stage| {
                        boundary(match stage {
                            SessionExportStage::SourceVerified => "sessionExportSourceVerified",
                            SessionExportStage::RosterSynced => "sessionExportRosterSynced",
                            SessionExportStage::RosterPublished => "sessionExportRosterPublished",
                            SessionExportStage::MediaSynced => "sessionExportMediaSynced",
                            SessionExportStage::MediaPublished => "sessionExportMediaPublished",
                            SessionExportStage::MetadataSynced => "sessionExportMetadataSynced",
                            SessionExportStage::MetadataPublished => {
                                "sessionExportMetadataPublished"
                            }
                            SessionExportStage::ParticipantPublished => {
                                "sessionExportParticipantPublished"
                            }
                            SessionExportStage::ManifestSynced => "sessionExportManifestSynced",
                            SessionExportStage::ManifestPublished => {
                                "sessionExportManifestPublished"
                            }
                        })
                    },
                )?;
                emit(json!({"event":"session.export","export":result}));
            }
            Input::Recover {
                recording_id,
                participant_id,
            } => emit(
                json!({"event":"recovered","recovery":archive.recover(recording_id,participant_id)?}),
            ),
            Input::Finish { completion } => {
                let r = archive
                    .scan(completion.recording_id, completion.participant_id)?
                    .recording;
                let report = archive.finish(&r, &completion)?;
                boundary("completionPublished");
                emit(json!({"event":"finished","report":report}));
            }
            Input::ReceiveContext { context } => {
                if let Some(worker) = receiver.as_mut() {
                    worker.close().await?;
                }
                receiver = Some(Worker::start_with_progress(
                    archive.clone(),
                    context,
                    receive_progress,
                )?);
                emit(json!({"event":"receive.ready"}));
            }
            command @ (Input::ReceiveControl { .. }
            | Input::ReceiveMarker { .. }
            | Input::ReceiveBytes { .. }
            | Input::ReceiveAdvance) => {
                let input = match command {
                    Input::ReceiveControl { data } => Work::Control(data),
                    Input::ReceiveMarker { data } => Work::Marker(data),
                    Input::ReceiveBytes { data } => Work::Bytes(decode(&data)?),
                    Input::ReceiveAdvance => Work::Advance,
                    _ => unreachable!(),
                };
                let reply = receiver
                    .as_ref()
                    .ok_or("no receive worker")?
                    .request(input)
                    .await?;
                emit(json!({"event":"receive","reply":reply}));
            }
            Input::Close => break,
        }
    }
    drop(audio);
    drop(video);
    if let Some(worker) = receiver.as_mut() {
        worker.close().await?;
    }
    drop(receiver);
    drop(archive);
    emit(json!({"event":"closed"}));
    Ok(())
}
