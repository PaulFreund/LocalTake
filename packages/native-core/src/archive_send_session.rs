//! One source pass per current target/admission. Reconnect or explicit rescan
//! rediscovers source inventories; idle links do not keep rehashing the disk.
use crate::{
    archive_session::{
        Access, Channels, Event, Incoming, Progress, during_io, live, offered_total, send,
        while_live,
    },
    original_sender::{Frame, Input, Output, SendContext},
    original_transfer::ReceiveContext,
    original_worker::{Input as ReceiveInput, Worker},
    originals::{Archive, OriginalError as Error, Result},
};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run(
    archive: Arc<Archive>,
    receive_context: ReceiveContext,
    generation: Uuid,
    access: &mut watch::Receiver<Access>,
    stop: &mut watch::Receiver<bool>,
    incoming: &mut mpsc::Receiver<Incoming>,
    channels: &mut Channels,
    emit: &(dyn Fn(Uuid, Event) + Send + Sync),
) {
    let context = SendContext {
        room_id: receive_context.room_id,
        source_id: receive_context.destination_id,
        destination_id: receive_context.source_id,
    };
    let mut worker = match Worker::start_sender(archive, context) {
        Ok(worker) => worker,
        Err(error) => {
            emit(generation, Event::Status(error.to_string()));
            return;
        }
    };
    let mut active = None;
    let result = transfer(
        &worker,
        generation,
        &mut active,
        access,
        stop,
        incoming,
        channels,
        emit,
    )
    .await;
    if let Err(error) = result {
        emit(generation, Event::Status(error.to_string()));
        if error == Error::Storage {
            emit(generation, Event::Unavailable);
        }
        if let (Some(id), Some(control)) = (active, &channels.control) {
            let _ = send(
                control,
                &json!({"type":"cancel","id":id,"reason":error.to_string()}),
                access,
                stop,
                generation,
            )
            .await;
        }
    }
    if worker.close().await.is_err() {
        emit(generation, Event::Unavailable);
        emit(
            generation,
            Event::Status(
                "Original-Lesearbeit unerwartet beendet. Kein Zielbeleg bestätigt.".into(),
            ),
        );
    }
}

#[allow(clippy::too_many_arguments)]
async fn transfer(
    worker: &Worker,
    generation: Uuid,
    active: &mut Option<Uuid>,
    access: &mut watch::Receiver<Access>,
    stop: &mut watch::Receiver<bool>,
    incoming: &mut mpsc::Receiver<Incoming>,
    channels: &mut Channels,
    emit: &(dyn Fn(Uuid, Event) + Send + Sync),
) -> Result<()> {
    while channels.control.is_none() || channels.files.is_none() {
        let message = while_live(access, stop, generation, async {
            incoming.recv().await.ok_or(Error::Cancelled)
        })
        .await?;
        channels.observe(&message);
    }
    let Output::Recordings(recordings) = during_io(
        access,
        stop,
        generation,
        worker.send_request(Input::Discover),
    )
    .await?
    else {
        return Err(Error::Invalid);
    };
    let mut issues = false;
    for recording in recordings {
        let started = during_io(
            access,
            stop,
            generation,
            worker.send_request(Input::Start(recording)),
        )
        .await;
        match started {
            Ok(Output::Started(None)) => continue,
            Ok(Output::Started(Some(id))) => *active = Some(id),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(Error::Storage) => return Err(Error::Storage),
            Err(error) => {
                issues = true;
                emit(
                    generation,
                    Event::Status(format!("Bestand {recording}: {error}")),
                );
                continue;
            }
            _ => return Err(Error::Invalid),
        }
        emit(
            generation,
            Event::Status("Eigene Originale werden zum Host übertragen …".into()),
        );
        let mut next = true;
        let mut progress: Option<Progress> = None;
        loop {
            let message = if next {
                match incoming.try_recv() {
                    Ok(message) => Some(message),
                    Err(mpsc::error::TryRecvError::Empty) => None,
                    Err(_) => return Err(Error::Cancelled),
                }
            } else {
                Some(
                    while_live(access, stop, generation, async {
                        incoming.recv().await.ok_or(Error::Cancelled)
                    })
                    .await?,
                )
            };
            let output = if let Some(message) = message {
                channels.observe(&message);
                if message.generation != generation {
                    continue;
                }
                match message.input {
                    Some(ReceiveInput::Control(text)) => {
                        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                            if value["type"] == "offer" {
                                if let Some(id) =
                                    value["id"].as_str().and_then(|s| Uuid::parse_str(s).ok())
                                {
                                    send(channels.control.as_ref().ok_or(Error::Cancelled)?,&json!({"type":"cancel","id":id,"reason":crate::archive_session::UNAVAILABLE}),access,stop,generation).await?;
                                    continue;
                                }
                            }
                        }
                        during_io(
                            access,
                            stop,
                            generation,
                            worker.send_request(Input::Control(text)),
                        )
                        .await?
                    }
                    None => continue,
                    _ => return Err(Error::Invalid),
                }
            } else {
                during_io(access, stop, generation, worker.send_request(Input::Next)).await?
            };
            match output {
                Output::Frame(Some(frame)) => {
                    let control = channels.control.as_ref().ok_or(Error::Cancelled)?;
                    let files = channels.files.as_ref().ok_or(Error::Cancelled)?;
                    match frame {
                        Frame::Control(text) => {
                            if let Some(total) = offered_total(&text) {
                                let (started, event) = Progress::start(total);
                                progress = Some(started);
                                emit(generation, event);
                            }
                            while_live(access, stop, generation, async {
                                control.send_text(&text).await.map_err(|_| Error::Cancelled)
                            })
                            .await?;
                        }
                        Frame::Marker(text) => {
                            while_live(access, stop, generation, async {
                                files.send_text(&text).await.map_err(|_| Error::Cancelled)
                            })
                            .await?;
                        }
                        Frame::Bytes(bytes) => {
                            let length = bytes.len();
                            while_live(access, stop, generation, async {
                                files
                                    .send(bytes::BytesMut::from(bytes.as_slice()))
                                    .await
                                    .map_err(|_| Error::Cancelled)
                            })
                            .await?;
                            if let Some(event) =
                                progress.as_mut().and_then(|p| p.add(length as u64))
                            {
                                emit(generation, event);
                            }
                            while_live(access, stop, generation, async {
                                tokio::time::sleep(Duration::from_secs_f64(
                                    length as f64 / 2_000_000.0,
                                ))
                                .await;
                                Ok(())
                            })
                            .await?;
                        }
                    }
                    next = true;
                }
                Output::Frame(None) => next = false,
                Output::Idle => next = true,
                Output::Completed(_) => {
                    *active = None;
                    emit(generation,Event::Status("Hostbestand bestätigt, Zielbeleg gespeichert. Eigene Originale bleiben erhalten.".into()));
                    emit(generation, Event::Done);
                    break;
                }
                Output::Cancelled => return Err(Error::Cancelled),
                _ => return Err(Error::Invalid),
            }
            if !live(access, stop, generation) {
                return Err(Error::Cancelled);
            }
        }
    }
    emit(generation,Event::Status(if issues { "Einige Bestände konnten nicht übertragen werden. Originale bleiben erhalten; Übertragung erneut prüfen." } else { "Keine ausstehenden eigenen Bestände für diesen Host. Eigene Originale bleiben erhalten." }.into()));
    Ok(())
}
