//! Test-only NDJSON adapter. The JS fixture relays signaling through an owned
//! coordinator; this program never opens a microphone, camera or user archive.
use ::rtc::{
    media_stream::MediaStreamTrack,
    rtcp::payload_feedbacks::picture_loss_indication::PictureLossIndication,
    rtp_transceiver::rtp_sender::{
        RTCPFeedback, RTCRtpCodec, RTCRtpCodecParameters, RTCRtpCodingParameters,
        RTCRtpEncodingParameters, RtpCodecKind,
    },
};
use base64::{Engine, engine::general_purpose::STANDARD};
use bytes::BytesMut;
use localtake_native_core::rtc::{self, Event, Link};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    error::Error,
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    sync::Mutex,
    task::JoinSet,
    time::MissedTickBehavior,
};
use uuid::Uuid;
use webrtc::{
    data_channel::{DataChannel, DataChannelEvent},
    media_stream::{
        track_local::{TrackLocal, static_rtp::TrackLocalStaticRTP},
        track_remote::{TrackRemote, TrackRemoteEvent},
    },
    peer_connection::{
        MediaEngine, RTCConfigurationBuilder, RTCIceCandidateInit, RTCSessionDescription,
    },
    rtp_transceiver::RtpTransceiver,
};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Input {
    Init {
        offerer: bool,
        codec: String,
    },
    Signal {
        description: Option<RTCSessionDescription>,
        candidate: Option<RTCIceCandidateInit>,
    },
    Send {
        label: String,
        text: Option<String>,
        data: Option<String>,
    },
    Close,
}
fn emit(value: serde_json::Value) {
    println!("{value}");
}
fn outputs(codec: &str) -> [Arc<dyn TrackLocal>; 3] {
    std::array::from_fn(|index| {
        let kind = if index == 0 {
            RtpCodecKind::Audio
        } else {
            RtpCodecKind::Video
        };
        let codec = RTCRtpCodec {
            mime_type: if index == 0 {
                "audio/opus"
            } else if codec == "H264" {
                "video/H264"
            } else {
                "video/VP8"
            }
            .into(),
            clock_rate: if index == 0 { 48_000 } else { 90_000 },
            channels: if index == 0 { 2 } else { 0 },
            sdp_fmtp_line: if index > 0 && codec == "H264" {
                "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e033"
            } else {
                ""
            }
            .into(),
            rtcp_feedback: vec![],
        };
        let random = Uuid::new_v4();
        Arc::new(TrackLocalStaticRTP::new(MediaStreamTrack::new(
            "synthetic-native-reflection".into(),
            format!("probe-slot-{index}"),
            format!("Probe {index}"),
            kind,
            vec![RTCRtpEncodingParameters {
                rtp_coding_parameters: RTCRtpCodingParameters {
                    ssrc: Some(u32::from_be_bytes(
                        random.as_bytes()[..4].try_into().unwrap(),
                    )),
                    ..Default::default()
                },
                codec,
                ..Default::default()
            }],
        ))) as Arc<dyn TrackLocal>
    })
}

async fn reflect(
    track: Arc<dyn TrackRemote>,
    slots: [Arc<dyn RtpTransceiver>; 3],
    outputs: [Arc<dyn TrackLocal>; 3],
    counts: Arc<Mutex<serde_json::Value>>,
) -> Result<()> {
    let mut target = None;
    let mut feedback = tokio::time::interval(Duration::from_secs(1));
    feedback.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut source_ssrc = 0;
    let mut index = 0;
    let mut payload_type = 0;
    let mut output_ssrc = 0;
    loop {
        tokio::select! {
            event = track.poll() => match event {
                Some(TrackRemoteEvent::OnOpen(init)) => {
                    source_ssrc = init.ssrc;
                    let mut found = None;
                    for (slot, transceiver) in slots.iter().enumerate() {
                        if transceiver.receiver().await?.is_some_and(|r| r.id() == init.receiver_id) { found = Some(slot); break; }
                    }
                    index = found.ok_or("Remote media receiver has no slot")?;
                    let output = outputs.get(index).ok_or("Unexpected fourth media slot")?.clone();
                    let codec = track.codec(source_ssrc).await.ok_or("Missing negotiated codec")?;
                    let sender = slots[index].sender().await?.ok_or("Missing negotiated sender")?;
                    let parameters = sender.get_parameters().await?;
                    payload_type = parameters.rtp_parameters.codecs.iter().find(|c| c.rtp_codec.mime_type.eq_ignore_ascii_case(&codec.mime_type)).ok_or("Missing outgoing payload type")?.payload_type;
                    output_ssrc = *output.ssrcs().await.first().ok_or("Missing outgoing SSRC")?;
                    counts.lock().await[index] = json!({"slot":index,"codec":codec.mime_type,"clockRate":codec.clock_rate,"packets":0,"bytes":0,"frames":0});
                    target = Some(output);
                },
                Some(TrackRemoteEvent::OnRtpPacket(mut packet)) => {
                    let Some(output) = &target else { return Err("Media arrived before track mapping".into()); };
                    {
                        let mut report = counts.lock().await;
                        let slot = &mut report[index];
                        slot["packets"] = json!(slot["packets"].as_u64().unwrap()+1);
                        slot["bytes"] = json!(slot["bytes"].as_u64().unwrap()+packet.payload.len() as u64);
                        if packet.header.marker { slot["frames"] = json!(slot["frames"].as_u64().unwrap()+1); }
                    }
                    // MID, transport-wide sequence numbers and SSRC belong to the
                    // outgoing link. Preserve only the encoded payload/time/sequence.
                    packet.header.ssrc = output_ssrc;
                    packet.header.payload_type = payload_type;
                    packet.header.extensions.clear();
                    packet.header.extension = false;
                    output.write_rtp(packet).await?;
                },
                Some(TrackRemoteEvent::OnEnded) | None => return Ok(()),
                _ => {},
            },
            _ = feedback.tick(), if target.is_some() && index > 0 => {
                track.write_rtcp(vec![Box::new(PictureLossIndication {sender_ssrc:0,media_ssrc:source_ssrc})]).await?;
            }
        }
    }
}

async fn echo(channel: Arc<dyn DataChannel>, label: String) -> Result<()> {
    while let Some(event) = channel.poll().await {
        match event {
            DataChannelEvent::OnOpen => {
                emit(json!({"event":"channel","label":label,"state":"open"}))
            }
            DataChannelEvent::OnClose => return Ok(()),
            DataChannelEvent::OnMessage(message) => {
                rtc::check_message(&label, message.is_string, message.data.len())?;
                if message.is_string {
                    rtc::check_text(&label, std::str::from_utf8(&message.data)?)?;
                    channel
                        .send_text(std::str::from_utf8(&message.data)?)
                        .await?;
                } else {
                    channel.send(BytesMut::from(message.data.as_ref())).await?;
                }
                emit(
                    json!({"event":"echo","label":label,"bytes":message.data.len(),"sha256":format!("{:x}",Sha256::digest(&message.data))}),
                );
            }
            _ => {}
        }
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let first = lines.next_line().await?.ok_or("Missing init")?;
    let Input::Init { offerer, codec } = serde_json::from_str(&first)? else {
        return Err("Expected init".into());
    };
    if !matches!(codec.as_str(), "VP8" | "H264") {
        return Err("Unsupported synthetic probe codec".into());
    }
    let outputs = outputs(&codec);
    let mut media = MediaEngine::default();
    for (index, output) in outputs.iter().take(2).enumerate() {
        let mut codec = output.codings().await[0].codec.clone();
        if index > 0 {
            codec.rtcp_feedback = vec![
                RTCPFeedback {
                    typ: "nack".into(),
                    parameter: "".into(),
                },
                RTCPFeedback {
                    typ: "nack".into(),
                    parameter: "pli".into(),
                },
            ];
        }
        media.register_codec(
            RTCRtpCodecParameters {
                rtp_codec: codec,
                payload_type: if index == 0 { 111 } else { 96 },
            },
            if index == 0 {
                RtpCodecKind::Audio
            } else {
                RtpCodecKind::Video
            },
        )?;
    }
    // No public STUN/TURN. Bind like a native peer: on this Windows host UDP
    // between a 127.0.0.1-only socket and the browser's local-interface socket
    // fails with ENETUNREACH/EADDRNOTAVAIL. Signaling remains loopback-only.
    let mut link = Link::open(
        RTCConfigurationBuilder::new().build(),
        media,
        outputs.clone(),
        offerer,
        "0.0.0.0:0".parse()?,
    )
    .await?;
    let mut tasks: JoinSet<Result<()>> = JoinSet::new();
    let mut channels = HashMap::<String, Arc<dyn DataChannel>>::new();
    let mut tracks = HashSet::new();
    let counts = Arc::new(Mutex::new(json!([null, null, null])));
    let mut report = tokio::time::interval(Duration::from_secs(1));
    report.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let result: Result<()> = async {
        if offerer { emit(json!({"event":"signal","description":link.offer().await?})); }
        loop {
            tokio::select! {
                event = link.next() => match event? {
                    Event::Candidate(candidate) => emit(json!({"event":"signal","candidate":candidate})),
                    Event::State(state) => emit(json!({"event":"state","state":state.to_string()})),
                    Event::Channel(channel) => {
                        let label = rtc::check_channel(channel.as_ref()).await?;
                        if channels.insert(label.clone(),channel.clone()).is_some() { return Err("Duplicate data channel".into()); }
                        tasks.spawn(echo(channel,label));
                    },
                    Event::Track(track) => {
                        if tracks.len() >= 3 || !tracks.insert(track.track_id().await) { return Err("Duplicate or excess remote track".into()); }
                        tasks.spawn(reflect(track,link.slots()?,outputs.clone(),counts.clone()));
                    }
                },
                line = lines.next_line() => {
                    let Some(line) = line? else { break; };
                    if line.len() > 64*1024 { return Err("Input too large".into()); }
                    match serde_json::from_str::<Input>(&line)? {
                        Input::Signal{description:Some(description),candidate:None} => if let Some(answer) = link.description(description).await? { emit(json!({"event":"signal","description":answer})); },
                        Input::Signal{description:None,candidate:Some(candidate)} => link.candidate(candidate).await?,
                        Input::Send{label,text,data} => {
                            let channel = channels.get(&label).ok_or("Channel not open")?;
                            match (text,data) {
                                (Some(text),None) => {rtc::check_text(&label,&text)?;channel.send_text(&text).await?;},
                                (None,Some(data)) => {let data=STANDARD.decode(data)?;rtc::check_message(&label,false,data.len())?;channel.send(BytesMut::from(data.as_slice())).await?;},
                                _ => return Err("Expected one payload".into()),
                            }
                            emit(json!({"event":"sent","label":label}));
                        },
                        Input::Close => break,
                        _ => return Err("Invalid command".into()),
                    }
                },
                task = tasks.join_next(), if !tasks.is_empty() => {task.ok_or("Missing task")???;},
                _ = report.tick() => emit(json!({"event":"media","slots":*counts.lock().await})),
            }
        }
        Ok(())
    }.await;
    if let Err(error) = &result {
        let reason = error
            .downcast_ref::<rtc::TransportError>()
            .map(|e| e.to_string())
            .unwrap_or_else(|| "Owned media/channel task failed".into());
        emit(json!({"event":"error","reason":reason}));
    }
    let shutdown = link.close().await;
    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
    emit(json!({"event":"closed","workers":0,"driverClosed":shutdown.is_ok()}));
    // Test driver gets errors, but no SDP/ICE/TURN data in stderr.
    if result.is_err() || shutdown.is_err() {
        return Err("Synthetic WebRTC probe failed".into());
    }
    Ok(())
}
