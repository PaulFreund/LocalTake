//! Session-owned RTC transport. Encoded camera output needs an enabled adapter;
//! original reception requires a selected archive and current host admission.
use crate::{
    Error, LinkState, RoomState, Snapshot,
    rtc::{self, Event, Link},
};
use ::rtc::{
    media_stream::MediaStreamTrack,
    rtp_transceiver::rtp_sender::{
        RTCPFeedback, RTCRtpCodec, RTCRtpCodecParameters, RTCRtpCodingParameters,
        RTCRtpEncodingParameters, RtpCodecKind,
    },
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{mpsc, watch},
    task::{JoinHandle, JoinSet},
};
use uuid::Uuid;
use webrtc::{
    data_channel::{DataChannel, DataChannelEvent},
    media_stream::track_local::{TrackLocal, static_rtp::TrackLocalStaticRTP},
    peer_connection::{
        MediaEngine, RTCConfiguration, RTCConfigurationBuilder, RTCIceCandidateInit, RTCIceServer,
        RTCIceTransportPolicy, RTCPeerConnectionState, RTCSdpType, RTCSessionDescription,
    },
    rtp_transceiver::RTCRtpTransceiverDirection,
};

#[cfg(not(feature = "originals"))]
const UNAVAILABLE: &str =
    "Native Originalablage noch nicht bereit. Originale beim Absender behalten.";
enum Input {
    Description(RTCSessionDescription, Vec<RTCIceCandidateInit>),
    Candidate(RTCIceCandidateInit),
}
/// Send slots captured for one transport generation. Consent can add a slot
/// later, while pause/replacement keeps its already offered capability.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Capabilities {
    camera: bool,
    screen: bool,
    audio: bool,
}
enum Output {
    Signal(Value),
    State(String),
    Channel(String),
    CameraError,
    ScreenError,
    AudioError,
    Failed,
    #[cfg(feature = "originals")]
    Archive(Uuid, crate::archive_session::Event),
}
struct EventEnvelope {
    peer: Uuid,
    generation: Uuid,
    output: Output,
}
pub(crate) enum Action {
    Signal(Value),
    Rebuild(Uuid),
    #[cfg(feature = "originals")]
    ArchiveUnavailable,
}
struct Remote {
    connection: Uuid,
    generation: Uuid,
    media: Capabilities,
    link: Option<Uuid>,
    retired: HashSet<Uuid>,
    pending: Vec<(Uuid, RTCIceCandidateInit)>,
    sender: mpsc::Sender<Input>,
    stop: watch::Sender<bool>,
    media_admitted: Arc<AtomicBool>,
    task: JoinHandle<()>,
    state: String,
    control: bool,
    files: bool,
    camera_error: String,
    screen_error: String,
    audio_error: String,
    #[cfg(feature = "originals")]
    access: watch::Sender<crate::archive_session::Access>,
    #[cfg(feature = "originals")]
    archive_status: String,
    #[cfg(feature = "originals")]
    archive_progress: Option<(u64, u64)>,
    #[cfg(feature = "originals")]
    archive_done: bool,
}
pub(crate) struct Mesh {
    own: Uuid,
    config: Option<RTCConfiguration>,
    peers: HashMap<Uuid, Remote>,
    events: mpsc::Receiver<EventEnvelope>,
    sender: mpsc::Sender<EventEnvelope>,
    overflow: watch::Receiver<bool>,
    overflow_sender: watch::Sender<bool>,
    state: watch::Sender<Snapshot>,
    camera: crate::live::Camera,
    screen: crate::live::Screen,
    audio: crate::live_audio::Audio,
    playback: crate::playback::Audio,
    video: crate::incoming_video::Video,
    received_screen: crate::incoming_screen::Screen,
    clock: crate::outgoing_timing::Clock,
    local_generation: Option<(String, Uuid)>,
    reconnect_deadline: Option<tokio::time::Instant>,
    #[cfg(feature = "originals")]
    archive: Option<Arc<crate::originals::Archive>>,
    #[cfg(feature = "originals")]
    room: Uuid,
    #[cfg(feature = "originals")]
    receive_from: HashSet<Uuid>,
    #[cfg(feature = "originals")]
    send_to: Option<Uuid>,
}
impl Mesh {
    pub(crate) fn signaling_lost(&mut self) {
        self.reconnect_deadline
            .get_or_insert_with(|| tokio::time::Instant::now() + Duration::from_secs(3));
        for remote in self.peers.values() {
            remote.media_admitted.store(false, Ordering::Release);
            #[cfg(feature = "originals")]
            remote
                .access
                .send_replace(crate::archive_session::Access::new(false));
        }
    }

    pub(crate) fn reconnect_deadline(&self) -> Option<tokio::time::Instant> {
        self.reconnect_deadline
    }

    pub(crate) async fn signaling_restored(&mut self, room: &RoomState, epoch: &str) {
        let next = room
            .peers
            .iter()
            .find(|peer| peer.id == self.own && peer.connected)
            .and_then(|peer| peer.connection_id)
            .map(|connection| (epoch.to_owned(), connection));
        let valid = next.is_some()
            && self.local_generation == next
            && self
                .reconnect_deadline
                .is_some_and(|deadline| tokio::time::Instant::now() < deadline)
            && !*self.overflow.borrow();
        if valid {
            let failed: Vec<_> = self
                .peers
                .iter()
                .filter(|(_, peer)| peer.state != "connected")
                .map(|(id, _)| *id)
                .collect();
            for id in failed {
                self.remove(id).await;
            }
        } else {
            self.close().await;
        }
        self.local_generation = next;
        self.reconnect_deadline = None;
    }
    fn media(&self) -> Capabilities {
        Capabilities {
            camera: self.camera.offered(),
            screen: self.screen.offered(),
            audio: self.audio.offered(),
        }
    }
    /// Called by the existing source-status watches, outside select!. Only a
    /// newly consented send slot changes these monotonic room capabilities.
    pub(crate) async fn refresh_media(&mut self) -> Result<(), Error> {
        let current = self.media();
        let changed: Vec<_> = self
            .peers
            .iter()
            .filter(|(_, remote)| remote.media != current)
            .map(|(id, _)| *id)
            .collect();
        // Signal every affected owner before waiting on any actual file/RTC
        // cleanup. The existing rebuild preserves generations and join gates.
        for id in &changed {
            self.peers[id].stop.send_replace(true);
        }
        for id in changed {
            self.rebuild(id).await?;
        }
        Ok(())
    }
    pub(crate) fn new(
        own: Uuid,
        state: watch::Sender<Snapshot>,
        clock: crate::outgoing_timing::Clock,
    ) -> Self {
        let (sender, events) = mpsc::channel(64);
        let (overflow_sender, overflow) = watch::channel(false);
        Self {
            own,
            config: None,
            peers: HashMap::new(),
            events,
            sender,
            overflow,
            overflow_sender,
            state,
            camera: crate::live::Camera::default(),
            screen: crate::live::Screen::default(),
            audio: crate::live_audio::Audio::default(),
            playback: crate::playback::Audio::default(),
            video: crate::incoming_video::Video::default(),
            received_screen: crate::incoming_screen::Screen::default(),
            clock,
            local_generation: None,
            reconnect_deadline: None,
            #[cfg(feature = "originals")]
            archive: None,
            #[cfg(feature = "originals")]
            room: Uuid::nil(),
            #[cfg(feature = "originals")]
            receive_from: HashSet::new(),
            #[cfg(feature = "originals")]
            send_to: None,
        }
    }
    pub(crate) fn set_camera(&mut self, camera: crate::live::Camera) {
        self.camera = camera;
    }
    pub(crate) fn set_screen(&mut self, screen: crate::live::Screen) {
        self.screen = screen;
    }
    pub(crate) fn set_audio(&mut self, audio: crate::live_audio::Audio) {
        self.audio = audio;
    }
    pub(crate) fn set_playback(&mut self, audio: crate::playback::Audio) {
        self.playback = audio;
    }
    pub(crate) fn set_received_screen(&mut self, screen: crate::incoming_screen::Screen) {
        self.received_screen = screen;
    }
    pub(crate) fn set_video(&mut self, video: crate::incoming_video::Video) {
        self.video = video;
    }
    #[cfg(feature = "originals")]
    pub(crate) fn set_archive(
        &mut self,
        room: Uuid,
        archive: Option<Arc<crate::originals::Archive>>,
    ) {
        self.room = room;
        self.archive = archive;
    }
    #[cfg(feature = "originals")]
    pub(crate) fn archive_ready(&self, room: &RoomState) -> bool {
        self.archive.is_some() && room.room_id == self.room && room.archive_storage(self.own)
    }
    #[cfg(feature = "originals")]
    pub(crate) fn refresh_sender(&self) {
        for remote in self.peers.values() {
            if remote.access.borrow().sending && remote.access.borrow().allowed {
                remote
                    .access
                    .send_replace(crate::archive_session::Access::sender(true));
            }
        }
    }
    #[cfg(feature = "originals")]
    pub(crate) fn disable_archive(&mut self) {
        self.archive = None;
        self.receive_from.clear();
        self.send_to = None;
        for remote in self.peers.values() {
            remote.access.send_if_modified(|access| {
                if access.allowed {
                    *access = crate::archive_session::Access::new(false);
                    true
                } else {
                    false
                }
            });
        }
    }
    pub(crate) fn configure(&mut self, servers: Vec<Value>, policy: &str) -> Result<(), Error> {
        if servers.len() > 16 {
            return Err(Error::Protocol);
        }
        let mut ice_servers = Vec::new();
        for server in servers {
            let urls = match &server["urls"] {
                Value::String(url) => vec![url.clone()],
                Value::Array(urls) if urls.len() <= 16 => urls
                    .iter()
                    .map(|url| url.as_str().map(str::to_owned).ok_or(Error::Protocol))
                    .collect::<Result<Vec<_>, _>>()?,
                _ => return Err(Error::Protocol),
            };
            if urls.is_empty() || urls.iter().any(|url| url.len() > 2048) {
                return Err(Error::Protocol);
            }
            let field = |key: &str| -> Result<String, Error> {
                match server.get(key) {
                    None | Some(Value::Null) => Ok(String::new()),
                    Some(Value::String(s)) if s.len() <= 4096 => Ok(s.clone()),
                    _ => Err(Error::Protocol),
                }
            };
            let server = RTCIceServer {
                urls,
                username: field("username")?,
                credential: field("credential")?,
            };
            server.urls().map_err(|_| Error::Protocol)?;
            ice_servers.push(server);
        }
        let policy = match policy {
            "" | "all" => RTCIceTransportPolicy::All,
            "relay" => RTCIceTransportPolicy::Relay,
            _ => return Err(Error::Protocol),
        };
        self.config = Some(
            RTCConfigurationBuilder::new()
                .with_ice_servers(ice_servers)
                .with_ice_transport_policy(policy)
                .build(),
        );
        Ok(())
    }
    pub(crate) async fn sync(&mut self, room: &RoomState) -> Result<(), Error> {
        let peers = &room.peers;
        for (id, remote) in &self.peers {
            let allowed = peers.iter().any(|peer| {
                peer.id == *id && peer.connected && peer.connection_id == Some(remote.connection)
            });
            remote.media_admitted.store(allowed, Ordering::Release);
        }
        #[cfg(feature = "originals")]
        {
            self.receive_from = peers
                .iter()
                .filter(|p| self.archive_ready(room) && room.archive_source(self.own, p.id))
                .map(|p| p.id)
                .collect();
            self.send_to = peers
                .iter()
                .find(|p| self.archive_ready(room) && room.archive_target(self.own, p.id))
                .map(|p| p.id);
            // Revoke every old admission before awaiting even one retiring
            // driver/I/O owner. Other old links cannot ACK during that wait.
            for (id, remote) in &self.peers {
                let sending = self.send_to == Some(*id);
                let allowed = (self.receive_from.contains(id) || sending)
                    && peers
                        .iter()
                        .any(|p| p.id == *id && p.connection_id == Some(remote.connection));
                remote.access.send_if_modified(|access| {
                    if access.allowed != allowed || access.sending != sending {
                        *access = if sending {
                            crate::archive_session::Access::sender(allowed)
                        } else {
                            crate::archive_session::Access::new(allowed)
                        };
                        true
                    } else {
                        false
                    }
                });
            }
        }
        let mut wanted = HashMap::new();
        for peer in peers.iter().filter(|p| p.id != self.own && p.connected) {
            let connection = peer.connection_id.ok_or(Error::Protocol)?;
            if wanted.insert(peer.id, connection).is_some() {
                return Err(Error::Protocol);
            }
        }
        if wanted.len() > 3 {
            return Err(Error::Protocol);
        }
        for peer in peers
            .iter()
            .filter(|peer| !peer.connected && peer.reconnecting == Some(true))
        {
            if wanted.len() == 3 {
                break;
            }
            if let Some(remote) = self.peers.get(&peer.id)
                && peer.connection_id == Some(remote.connection)
                && remote.state == "connected"
            {
                wanted.insert(peer.id, remote.connection);
            }
        }
        let removed: Vec<_> = self
            .peers
            .iter()
            .filter(|(id, remote)| wanted.get(id) != Some(&remote.connection))
            .map(|(id, _)| *id)
            .collect();
        for id in removed {
            self.remove(id).await;
        }
        for (id, connection) in wanted {
            if !self.peers.contains_key(&id) {
                self.spawn(id, connection, None, HashSet::new(), self.own < id)?;
            }
        }
        self.publish();
        Ok(())
    }
    fn spawn(
        &mut self,
        peer: Uuid,
        connection: Uuid,
        adopted: Option<Uuid>,
        retired: HashSet<Uuid>,
        offerer: bool,
    ) -> Result<(), Error> {
        let config = self.config.clone().ok_or(Error::Protocol)?;
        let generation = Uuid::new_v4();
        let media = self.media();
        let link = adopted.or_else(|| offerer.then(Uuid::new_v4));
        let (sender, input) = mpsc::channel(16);
        let (stop, stopped) = watch::channel(false);
        let media_admitted = Arc::new(AtomicBool::new(true));
        let send_media = media_admitted.clone();
        let lifetime = stop.clone();
        let events = self.sender.clone();
        let overflow = self.overflow_sender.clone();
        let state = self.state.clone();
        let camera = self.camera.clone();
        let screen = self.screen.clone();
        let audio = self.audio.clone();
        let playback = self.playback.clone();
        let video = self.video.clone();
        let received_screen = self.received_screen.clone();
        let clock = self.clock;
        #[cfg(feature = "originals")]
        let (access, admitted) = watch::channel(if self.send_to == Some(peer) {
            crate::archive_session::Access::sender(true)
        } else {
            crate::archive_session::Access::new(self.receive_from.contains(&peer))
        });
        #[cfg(feature = "originals")]
        let archive = self.archive.clone();
        #[cfg(feature = "originals")]
        let context = crate::original_transfer::ReceiveContext {
            room_id: self.room,
            source_id: peer,
            destination_id: self.own,
        };
        let task = tokio::spawn(async move {
            let emit = move |output| {
                if events
                    .try_send(EventEnvelope {
                        peer,
                        generation,
                        output,
                    })
                    .is_err()
                {
                    overflow.send_replace(true);
                    return Err(());
                }
                Ok(())
            };
            transport(
                config,
                link,
                offerer,
                input,
                stopped,
                lifetime,
                state,
                camera,
                screen,
                audio,
                playback,
                video,
                received_screen,
                clock,
                media,
                peer,
                send_media,
                #[cfg(feature = "originals")]
                archive,
                #[cfg(feature = "originals")]
                context,
                #[cfg(feature = "originals")]
                admitted,
                &emit,
            )
            .await;
        });
        self.peers.insert(
            peer,
            Remote {
                connection,
                generation,
                media,
                link,
                retired,
                pending: Vec::new(),
                sender,
                stop,
                media_admitted,
                task,
                state: "connecting".into(),
                control: false,
                files: false,
                camera_error: String::new(),
                screen_error: String::new(),
                audio_error: String::new(),
                #[cfg(feature = "originals")]
                access,
                #[cfg(feature = "originals")]
                archive_status: String::new(),
                #[cfg(feature = "originals")]
                archive_progress: None,
                #[cfg(feature = "originals")]
                archive_done: false,
            },
        );
        Ok(())
    }
    async fn remove(&mut self, peer: Uuid) {
        if let Some(remote) = self.peers.remove(&peer) {
            remote.media_admitted.store(false, Ordering::Release);
            remote.stop.send_replace(true);
            // No abort: the worker owns the driver and all channel workers.
            if remote.task.await.is_err() {
                self.state.send_modify(|s| {
                    s.busy = true;
                    s.error =
                        "RTC-Worker beendet; Abbau unbestätigt. Raumidentität bleibt gesperrt."
                            .into();
                });
                std::future::pending::<()>().await;
            }
        }
    }
    pub(crate) async fn signal(
        &mut self,
        peer: Uuid,
        connection: Option<Uuid>,
        link: Option<Uuid>,
        restart: bool,
        description: Option<Value>,
        candidate: Option<Value>,
    ) -> Result<(), Error> {
        let Some(link) = link else {
            return Ok(());
        };
        let Some(remote) = self.peers.get(&peer) else {
            return Ok(());
        };
        if connection != Some(remote.connection) || remote.retired.contains(&link) {
            return Ok(());
        }
        let description = description
            .map(serde_json::from_value::<RTCSessionDescription>)
            .transpose()
            .map_err(|_| Error::Protocol)?;
        let candidate = candidate
            .filter(|c| !c.is_null())
            .map(serde_json::from_value::<RTCIceCandidateInit>)
            .transpose()
            .map_err(|_| Error::Protocol)?;
        if let Some(c) = &candidate {
            if c.candidate.len() > 4096
                || c.sdp_mid.as_ref().is_some_and(|s| s.len() > 256)
                || c.username_fragment.as_ref().is_some_and(|s| s.len() > 256)
                || c.sdp_mline_index.is_some_and(|n| n > 3)
            {
                return Err(Error::Protocol);
            }
        }
        let offer = description
            .as_ref()
            .is_some_and(|d| d.sdp_type == RTCSdpType::Offer);
        if restart {
            if remote.link != Some(link) {
                return Ok(());
            }
            let connection = remote.connection;
            let mut retired = remote.retired.clone();
            retired.insert(link);
            if retired.len() > 128 {
                return Err(Error::Protocol);
            }
            self.remove(peer).await;
            self.spawn(peer, connection, None, retired, self.own < peer)?;
        } else if offer && remote.link != Some(link) {
            let connection = remote.connection;
            let pending = remote.pending.clone();
            let mut retired = remote.retired.clone();
            if let Some(old) = remote.link {
                retired.insert(old);
            }
            if retired.len() > 128 {
                return Err(Error::Protocol);
            }
            self.remove(peer).await;
            self.spawn(peer, connection, Some(link), retired, false)?;
            let remote = self.peers.get_mut(&peer).unwrap();
            remote.pending = pending.into_iter().filter(|(id, _)| *id == link).collect();
        }
        let remote = self.peers.get_mut(&peer).unwrap();
        if remote.link != Some(link) {
            // ICE may overtake the first offer. Keep a bounded candidate queue;
            // a candidate alone cannot replace or create an active link.
            if remote.link.is_none() && !restart {
                if let Some(candidate) = candidate {
                    if remote.pending.len() >= 128 {
                        return Err(Error::Protocol);
                    }
                    remote.pending.push((link, candidate));
                }
            }
            return Ok(());
        }
        if let Some(description) = description {
            remote
                .sender
                .try_send(Input::Description(
                    description,
                    remote
                        .pending
                        .drain(..)
                        .map(|(_, candidate)| candidate)
                        .collect(),
                ))
                .map_err(|_| Error::Network)?;
        }
        if let Some(candidate) = candidate {
            remote
                .sender
                .try_send(Input::Candidate(candidate))
                .map_err(|_| Error::Network)?;
        }
        self.publish();
        Ok(())
    }
    pub(crate) async fn rebuild(&mut self, peer: Uuid) -> Result<(), Error> {
        let Some(remote) = self.peers.get(&peer) else {
            return Ok(());
        };
        let connection = remote.connection;
        let mut retired = remote.retired.clone();
        if let Some(link) = remote.link {
            retired.insert(link);
        }
        if retired.len() > 128 {
            return Err(Error::Protocol);
        }
        self.remove(peer).await;
        self.spawn(peer, connection, None, retired, self.own < peer)?;
        self.publish();
        Ok(())
    }
    // Cancellation-safe: consume one event and return an action without an
    // async mutation. The socket actor then awaits rebuild outside select!.
    pub(crate) async fn next(&mut self) -> Result<Option<Action>, Error> {
        let envelope = tokio::select! {
            biased;
            _ = self.overflow.wait_for(|value| *value) => return Err(Error::Network),
            event = self.events.recv() => event.ok_or(Error::Network)?,
        };
        let Some(remote) = self.peers.get_mut(&envelope.peer) else {
            return Ok(None);
        };
        if remote.generation != envelope.generation {
            return Ok(None);
        }
        match envelope.output {
            Output::Signal(mut signal) => {
                let Some(link) = remote.link else {
                    return Err(Error::Protocol);
                };
                signal["type"] = json!("peer.signal");
                signal["to"] = json!(envelope.peer);
                signal["linkId"] = json!(link);
                Ok(Some(Action::Signal(signal)))
            }
            Output::State(state) => {
                remote.state = state;
                self.publish();
                Ok(None)
            }
            Output::Channel(label) => {
                if label == rtc::CONTROL {
                    remote.control = true;
                } else {
                    remote.files = true;
                }
                self.publish();
                Ok(None)
            }
            Output::Failed => Ok(Some(Action::Rebuild(envelope.peer))),
            Output::CameraError => {
                remote.camera_error =
                    "Live-Kamera konnte für diesen Teilnehmer nicht gestartet werden.".into();
                self.publish();
                Ok(None)
            }
            Output::AudioError => {
                remote.audio_error = "Live-Audio zu diesem Teilnehmer nicht verfügbar.".into();
                self.publish();
                Ok(None)
            }
            Output::ScreenError => {
                remote.screen_error =
                    "Live-Bildschirm konnte für diesen Teilnehmer nicht gestartet werden.".into();
                self.publish();
                Ok(None)
            }
            #[cfg(feature = "originals")]
            Output::Archive(generation, event) => {
                if generation != remote.access.borrow().generation {
                    return Ok(None);
                }
                match event {
                    crate::archive_session::Event::Status(status) => {
                        remote.archive_status = status;
                        self.publish();
                    }
                    crate::archive_session::Event::Progress(done, total) => {
                        remote.archive_progress = Some((done, total));
                        remote.archive_done = false;
                        self.publish();
                    }
                    crate::archive_session::Event::Done => {
                        remote.archive_progress = remote.archive_progress.map(|(_, t)| (t, t));
                        remote.archive_done = true;
                        self.publish();
                    }
                    crate::archive_session::Event::Received(entry) => self.state.send_modify(|s| {
                        s.archive.entries.retain(|e| {
                            e.recording_id != entry.recording_id
                                || e.participant_id != entry.participant_id
                        });
                        if s.archive.entries.len() < 512 {
                            s.archive.entries.push(entry);
                        }
                    }),
                    crate::archive_session::Event::Unavailable => {
                        return Ok(Some(Action::ArchiveUnavailable));
                    }
                }
                Ok(None)
            }
        }
    }
    fn publish(&self) {
        let mut links: Vec<_> = self
            .peers
            .iter()
            .map(|(id, remote)| LinkState {
                peer_id: *id,
                connection_id: remote.connection,
                link_id: remote.link,
                state: remote.state.clone(),
                control_open: remote.control,
                files_open: remote.files,
                camera_error: remote.camera_error.clone(),
                screen_error: remote.screen_error.clone(),
                audio_error: remote.audio_error.clone(),
                #[cfg(feature = "originals")]
                archive_status: remote.archive_status.clone(),
                #[cfg(feature = "originals")]
                archive_progress: remote.archive_progress,
                #[cfg(feature = "originals")]
                archive_done: remote.archive_done,
            })
            .collect();
        links.sort_by_key(|link| link.peer_id);
        self.state.send_modify(|s| s.links = links);
    }
    pub(crate) async fn close(&mut self) {
        // Signal all peers first, then await each. No callback from this mesh
        // reaches a later socket generation, and no lease is released early.
        for remote in self.peers.values() {
            remote.media_admitted.store(false, Ordering::Release);
            remote.stop.send_replace(true);
        }
        let ids: Vec<_> = self.peers.keys().copied().collect();
        for id in ids {
            self.remove(id).await;
        }
        self.publish();
        self.reconnect_deadline = None;
        self.overflow_sender.send_replace(false);
    }
}

pub(crate) fn outputs(camera: bool, audio: bool, cname: &str) -> [Arc<dyn TrackLocal>; 3] {
    std::array::from_fn(|index| {
        Arc::new(TrackLocalStaticRTP::new(MediaStreamTrack::new(
            cname.into(),
            format!("inactive-{index}"),
            String::new(),
            if index == 0 {
                RtpCodecKind::Audio
            } else {
                RtpCodecKind::Video
            },
            vec![RTCRtpEncodingParameters {
                rtp_coding_parameters: RTCRtpCodingParameters {
                    ssrc: Some(u32::from_be_bytes(
                        Uuid::new_v4().as_bytes()[..4].try_into().unwrap(),
                    )),
                    ..Default::default()
                },
                codec: RTCRtpCodec {
                    mime_type: if index == 0 {
                        "audio/opus"
                    } else if camera {
                        "video/H264"
                    } else {
                        "video/VP8"
                    }
                    .into(),
                    clock_rate: if index == 0 { 48000 } else { 90000 },
                    channels: if index == 0 { 2 } else { 0 },
                    sdp_fmtp_line: if index == 0 && audio {
                        "minptime=10;stereo=0;sprop-stereo=0".into()
                    } else if index > 0 && camera {
                        // Constrained Baseline, level 5.1: with level asymmetry
                        // this is what native receives (live up to 3840x2160
                        // since 25.11.; `h264_receive` enforces the same bound).
                        "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e033"
                            .into()
                    } else {
                        String::new()
                    },
                    rtcp_feedback: if index > 0 && camera {
                        vec![RTCPFeedback {
                            typ: "nack".into(),
                            parameter: "pli".into(),
                        }]
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                },
                ..Default::default()
            }],
        ))) as Arc<dyn TrackLocal>
    })
}

#[allow(clippy::too_many_arguments)]
async fn transport(
    config: RTCConfiguration,
    id: Option<Uuid>,
    offerer: bool,
    mut input: mpsc::Receiver<Input>,
    mut stop: watch::Receiver<bool>,
    lifetime: watch::Sender<bool>,
    state: watch::Sender<Snapshot>,
    camera: crate::live::Camera,
    screen: crate::live::Screen,
    audio: crate::live_audio::Audio,
    playback: crate::playback::Audio,
    video: crate::incoming_video::Video,
    received_screen: crate::incoming_screen::Screen,
    clock: crate::outgoing_timing::Clock,
    media: Capabilities,
    peer: Uuid,
    send_media: Arc<AtomicBool>,
    #[cfg(feature = "originals")] archive: Option<Arc<crate::originals::Archive>>,
    #[cfg(feature = "originals")] context: crate::original_transfer::ReceiveContext,
    #[cfg(feature = "originals")] access: watch::Receiver<crate::archive_session::Access>,
    emit: &(dyn Fn(Output) -> Result<(), ()> + Send + Sync),
) {
    let enabled = media.camera;
    let screen_enabled = media.screen;
    let audio_enabled = media.audio;
    let outputs = outputs(
        enabled || screen_enabled || video.offered() || received_screen.offered(),
        audio_enabled,
        &clock.cname.to_string(),
    );
    // These are the same immutable random offsets used by the RTP writers.
    // Capture positions already refer to this room clock, across takes/retries.
    let audio_timing = if audio_enabled {
        Some(crate::outgoing_timing::Track::new(
            outputs[0].ssrcs().await[0],
            48_000,
        ))
    } else {
        None
    };
    let camera_timing = if enabled {
        Some(crate::outgoing_timing::Track::new(
            outputs[1].ssrcs().await[0],
            90_000,
        ))
    } else {
        None
    };
    let timing = crate::outgoing_timing::Config {
        clock,
        tracks: [audio_timing, camera_timing],
        screen: if screen_enabled {
            Some(crate::outgoing_timing::Track::new(
                outputs[2].ssrcs().await[0],
                90_000,
            ))
        } else {
            None
        },
    };
    let mut media = MediaEngine::default();
    let configured = if enabled
        || screen_enabled
        || audio_enabled
        || playback.offered()
        || video.offered()
        || received_screen.offered()
    {
        let mut result = Ok(());
        for (index, output) in outputs.iter().take(2).enumerate() {
            result = media.register_codec(
                RTCRtpCodecParameters {
                    rtp_codec: output.codings().await[0].codec.clone(),
                    payload_type: if index == 0 { 111 } else { 96 },
                },
                if index == 0 {
                    RtpCodecKind::Audio
                } else {
                    RtpCodecKind::Video
                },
            );
            if result.is_err() {
                break;
            }
        }
        result
    } else {
        media.register_default_codecs()
    };
    if configured.is_err() {
        report_failure(&mut stop, emit).await;
        return;
    }
    let opened = Link::open_with_timing(
        config,
        media,
        outputs.clone(),
        offerer,
        "0.0.0.0:0".parse().unwrap(),
        [
            match (audio_enabled, playback.offered()) {
                (true, true) => RTCRtpTransceiverDirection::Sendrecv,
                (true, false) => RTCRtpTransceiverDirection::Sendonly,
                (false, true) => RTCRtpTransceiverDirection::Recvonly,
                (false, false) => RTCRtpTransceiverDirection::Inactive,
            },
            match (enabled, video.offered()) {
                (true, true) => RTCRtpTransceiverDirection::Sendrecv,
                (true, false) => RTCRtpTransceiverDirection::Sendonly,
                (false, true) => RTCRtpTransceiverDirection::Recvonly,
                (false, false) => RTCRtpTransceiverDirection::Inactive,
            },
            match (screen_enabled, received_screen.offered()) {
                (true, true) => RTCRtpTransceiverDirection::Sendrecv,
                (true, false) => RTCRtpTransceiverDirection::Sendonly,
                (false, true) => RTCRtpTransceiverDirection::Recvonly,
                (false, false) => RTCRtpTransceiverDirection::Inactive,
            },
        ],
        Some(timing),
    )
    .await;
    let Ok(mut link) = opened else {
        report_failure(&mut stop, emit).await;
        return;
    };
    let mut workers = JoinSet::new();
    let mut camera_worker = None;
    let mut camera_started = false;
    let mut screen_worker = None;
    let mut screen_started = false;
    let mut audio_worker = None;
    let mut audio_started = false;
    let mut receiver = None;
    let mut receive_started = false;
    let mut video_receiver = None;
    let mut video_started = false;
    let mut screen_receiver = None;
    let mut screen_receive_started = false;
    let sender_clock_link = Uuid::new_v4();
    let mut labels = HashSet::new();
    let (channel_sender, mut channel_events) = mpsc::channel::<String>(2);
    let mut opened_channels = HashSet::<String>::new();
    #[cfg(feature = "originals")]
    let (files_sender, files_input) = mpsc::channel(8);
    #[cfg(feature = "originals")]
    let files_stopped = stop.clone();
    #[cfg(feature = "originals")]
    let (files_overflow, mut files_overflowed) = watch::channel(false);
    #[cfg(feature = "originals")]
    let mut files_worker = {
        let access = access.clone();
        let (sender, events) = mpsc::channel::<(Uuid, crate::archive_session::Event)>(8);
        // Use an owned task plus a bounded event forwarder, never borrowing
        // transport's emitter across a spawned lifetime.
        let task = tokio::spawn(async move {
            crate::archive_session::receive(
                archive,
                context,
                access,
                files_stopped,
                files_input,
                &move |generation, event| {
                    if sender.try_send((generation, event)).is_err() {
                        files_overflow.send_replace(true);
                    }
                },
            )
            .await;
        });
        (task, events)
    };
    let mut connected = false;
    let mut deadline = Some(tokio::time::Instant::now() + Duration::from_secs(15));
    let result: Result<(), ()> = async {
        if offerer {
            if id.is_none() { return Err(()); }
            emit(Output::Signal(json!({"description":link.offer().await.map_err(|_| ())?})))?;
        }
        loop {
            tokio::select! {
                biased;
                _ = async { let _ = stop.wait_for(|value| *value).await; } => return Ok(()),
                result = async {camera_worker.as_mut().unwrap().await}, if camera_worker.is_some() => {
                    camera_worker = None;
                    if !matches!(result,Ok(Ok(()))) {emit(Output::CameraError)?;}
                }
                result = async {audio_worker.as_mut().unwrap().await}, if audio_worker.is_some() => {
                    audio_worker = None;
                    if !matches!(result,Ok(Ok(()))) {emit(Output::AudioError)?;}
                }
                result = async {screen_worker.as_mut().unwrap().await}, if screen_worker.is_some() => {
                    screen_worker = None;
                    if !matches!(result,Ok(Ok(()))) {emit(Output::ScreenError)?;}
                }
                _ = async {receiver.as_mut().unwrap().await}, if receiver.is_some() => { receiver = None; }
                event = async {
                    #[cfg(feature = "originals")]
                    { tokio::select! {
                        biased;
                        _ = files_overflowed.wait_for(|v| *v) => Err(()),
                        event = files_worker.1.recv() => event.ok_or(()),
                    } }
                    #[cfg(not(feature = "originals"))]
                    { std::future::pending::<Result<(), ()>>().await }
                } => {
                    #[cfg(feature = "originals")]
                    { let (generation, event) = event?; emit(Output::Archive(generation, event))?; }
                    #[cfg(not(feature = "originals"))]
                    let _ = event;
                }
                _ = async { match deadline { Some(at) => tokio::time::sleep_until(at).await, None => std::future::pending::<()>().await } } => return Err(()),
                opened = channel_events.recv(), if !labels.is_empty() => {
                    let label = opened.ok_or(())?;
                    opened_channels.insert(label.clone());
                    if connected && opened_channels.len() == 2 { deadline = None; }
                    emit(Output::Channel(label))?;
                }
                output = workers.join_next(), if !workers.is_empty() => { let _ = output; return Err(()); }
                command = input.recv() => match command {
                    Some(Input::Description(description, pending)) => {
                        for candidate in pending { link.candidate(candidate).await.map_err(|_| ())?; }
                        if let Some(answer) = link.description(description).await.map_err(|_| ())? { emit(Output::Signal(json!({"description":answer})))?; }
                    }
                    Some(Input::Candidate(candidate)) => link.candidate(candidate).await.map_err(|_| ())?,
                    None => return Ok(()),
                },
                event = link.next() => match event.map_err(|_| ())? {
                    Event::Candidate(candidate) => emit(Output::Signal(json!({"candidate":candidate})))?,
                    Event::State(connection) => {
                        if matches!(connection, RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed) { return Err(()); }
                        if connection == RTCPeerConnectionState::Connected {
                            connected = true;
                            if audio_enabled && !audio_started {
                                let slot = link.slots().map_err(|_| ())?[0].clone();
                                audio_worker = Some(tokio::spawn(crate::live_audio_rtp::send(audio.clone(), slot, outputs[0].clone(), timing.tracks[0].ok_or(())?, send_media.clone())));
                                audio_started = true;
                            }
                            if enabled && !camera_started {
                                let slot = link.slots().map_err(|_| ())?[1].clone();
                                let camera = camera.feed();
                                let output = outputs[1].clone();
                                camera_worker = Some(tokio::spawn(crate::live_rtp::send_admitted(camera,slot,output,timing.tracks[1].ok_or(())?, send_media.clone())));
                                camera_started = true;
                            }
                            if screen_enabled && !screen_started {
                                let slot = link.slots().map_err(|_| ())?[2].clone();
                                screen_worker = Some(tokio::spawn(crate::live_rtp::send_admitted(screen.feed(),slot,outputs[2].clone(),timing.screen.ok_or(())?, send_media.clone())));
                                screen_started = true;
                            }
                            if opened_channels.len() == 2 { deadline = None; }
                        } else if connection == RTCPeerConnectionState::Disconnected {
                            connected = false;
                            deadline = Some(tokio::time::Instant::now() + Duration::from_secs(3));
                        }
                        emit(Output::State(connection.to_string()))?;
                    }
                    Event::Channel(channel) => {
                        let label = rtc::check_channel(channel.as_ref()).await.map_err(|_| ())?;
                        if !labels.insert(label.clone()) { return Err(()); }
                        // Channel callbacks use this bounded queue as well.
                        workers.spawn(channel_worker(channel, label, channel_sender.clone(),
                            #[cfg(feature = "originals")] files_sender.clone(),
                            #[cfg(feature = "originals")] access.clone(),
                        ));
                    }
                    Event::Track(track) => {
                        let slot = link.remote_slot(&track).await.map_err(|_| ())?;
                        let kind = track.kind().await;
                        if kind != if slot == rtc::MediaSlot::Audio { RtpCodecKind::Audio } else { RtpCodecKind::Video } { return Err(()); }
                        if slot == rtc::MediaSlot::Audio && playback.offered() && !receive_started {
                            receiver = Some(tokio::spawn(crate::playback_rtp::receive(playback.clone(), peer, sender_clock_link, track)));
                            receive_started = true;
                        } else if slot == rtc::MediaSlot::Camera && video.offered() && !video_started {
                            video_receiver = Some(tokio::spawn(crate::incoming_video_rtp::receive(video.clone(), peer, sender_clock_link, track)));
                            video_started = true;
                        } else if slot == rtc::MediaSlot::Screen && received_screen.offered() && !screen_receive_started {
                            screen_receiver = Some(tokio::spawn(crate::incoming_video_rtp::receive_screen(received_screen.clone(), peer, sender_clock_link, track)));
                            screen_receive_started = true;
                        }
                    }
                }
            }
        }
    }.await;
    lifetime.send_replace(true);
    #[cfg(feature = "originals")]
    {
        // File ownership is not in the abortable channel polling tasks.
        // Preserve the room lease if their owning task panics unexpectedly.
        if (&mut files_worker.0).await.is_err() {
            state.send_modify(|s| {
                s.busy = true;
                s.error =
                    "Original-Worker beendet; Abbau unbestätigt. Raumidentität bleibt gesperrt."
                        .into();
            });
            std::future::pending::<()>().await;
        }
    }
    // Closing a driver is never cancelled by room switching. On an unconfirmed
    // close, retain the worker and its parent's identity lease for diagnosis.
    while link.close().await.is_err() {
        state.send_modify(|s| {
            s.busy = true;
            s.error = "RTC-Abbau nicht bestätigt. Raumidentität bleibt gesperrt.".into();
        });
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    workers.abort_all();
    while workers.join_next().await.is_some() {}
    if let Some(worker) = receiver {
        worker.abort();
        let _ = worker.await;
    }
    if let Some(worker) = camera_worker {
        worker.abort();
        let _ = worker.await;
    }
    if let Some(worker) = screen_worker {
        worker.abort();
        let _ = worker.await;
    }
    if let Some(worker) = audio_worker {
        worker.abort();
        let _ = worker.await;
    }
    if let Some(worker) = screen_receiver {
        worker.abort();
        let _ = worker.await;
    }
    if let Some(worker) = video_receiver {
        worker.abort();
        let _ = worker.await;
    }
    if result.is_err() {
        // Internal file/driver retirement also sets lifetime=true. It must not
        // suppress recovery of a failed link. A retired generation's envelope
        // is ignored by Mesh even if room removal overtakes this notification.
        tokio::time::sleep(Duration::from_secs(1)).await;
        let _ = emit(Output::Failed);
    }
}

async fn report_failure(
    stop: &mut watch::Receiver<bool>,
    emit: &(dyn Fn(Output) -> Result<(), ()> + Send + Sync),
) {
    tokio::select! {
        _ = async { let _ = stop.wait_for(|v| *v).await; } => {},
        _ = tokio::time::sleep(Duration::from_secs(1)) => { let _ = emit(Output::Failed); },
    }
}

async fn channel_worker(
    channel: Arc<dyn DataChannel>,
    label: String,
    opened: mpsc::Sender<String>,
    #[cfg(feature = "originals")] files: mpsc::Sender<crate::archive_session::Incoming>,
    #[cfg(feature = "originals")] access: watch::Receiver<crate::archive_session::Access>,
) -> Result<(), ()> {
    while let Some(event) = channel.poll().await {
        match event {
            DataChannelEvent::OnOpen => {
                opened.try_send(label.clone()).map_err(|_| ())?;
                #[cfg(feature = "originals")]
                {
                    let generation = access.borrow().generation;
                    files
                        .send(crate::archive_session::Incoming {
                            generation,
                            control: (label == rtc::CONTROL).then(|| channel.clone()),
                            files: (label == rtc::FILES).then(|| channel.clone()),
                            input: None,
                        })
                        .await
                        .map_err(|_| ())?;
                }
            }
            DataChannelEvent::OnMessage(message) => {
                rtc::check_message(&label, message.is_string, message.data.len())
                    .map_err(|_| ())?;
                #[cfg(feature = "originals")]
                {
                    let input = if message.is_string {
                        let text = std::str::from_utf8(&message.data).map_err(|_| ())?;
                        rtc::check_text(&label, text).map_err(|_| ())?;
                        if label == rtc::CONTROL {
                            crate::original_worker::Input::Control(text.into())
                        } else {
                            crate::original_worker::Input::Marker(text.into())
                        }
                    } else {
                        crate::original_worker::Input::Bytes(message.data.to_vec())
                    };
                    let generation = access.borrow().generation;
                    files
                        .send(crate::archive_session::Incoming {
                            generation,
                            control: (label == rtc::CONTROL).then(|| channel.clone()),
                            files: None,
                            input: Some(input),
                        })
                        .await
                        .map_err(|_| ())?;
                }
                #[cfg(not(feature = "originals"))]
                if message.is_string {
                    let text = std::str::from_utf8(&message.data).map_err(|_| ())?;
                    rtc::check_text(&label, text).map_err(|_| ())?;
                    if label == rtc::CONTROL {
                        let value: Value = serde_json::from_str(text).map_err(|_| ())?;
                        if value["type"] == "offer" {
                            let id = value["id"]
                                .as_str()
                                .and_then(|id| Uuid::parse_str(id).ok())
                                .ok_or(())?;
                            channel
                                .send_text(
                                    &json!({"type":"cancel","id":id,"reason":UNAVAILABLE})
                                        .to_string(),
                                )
                                .await
                                .map_err(|_| ())?;
                        }
                    }
                } else {
                    return Err(());
                } // no unframed original consumption
            }
            DataChannelEvent::OnClose => return Ok(()),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "mesh_capability_tests.rs"]
mod capability_tests;

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn fixture() -> (
        Mesh,
        Uuid,
        Uuid,
        Uuid,
        mpsc::Receiver<Input>,
        Arc<tokio::sync::Notify>,
        Arc<tokio::sync::Notify>,
    ) {
        let (state, _) = watch::channel(Snapshot::default());
        let mut mesh = Mesh::new(
            Uuid::new_v4(),
            state,
            crate::outgoing_timing::Clock::new(std::time::Instant::now()),
        );
        let peer = Uuid::new_v4();
        let connection = Uuid::new_v4();
        let link = Uuid::new_v4();
        let (sender, receiver) = mpsc::channel(16);
        let (stop, mut stopped) = watch::channel(false);
        let closing = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let (started, gate) = (closing.clone(), release.clone());
        let task = tokio::spawn(async move {
            let _ = stopped.wait_for(|v| *v).await;
            started.notify_one();
            gate.notified().await;
        });
        mesh.peers.insert(
            peer,
            Remote {
                connection,
                generation: Uuid::new_v4(),
                media: Capabilities::default(),
                link: Some(link),
                retired: HashSet::new(),
                pending: Vec::new(),
                sender,
                stop,
                task,
                state: "new".into(),
                media_admitted: Arc::new(AtomicBool::new(true)),
                control: false,
                files: false,
                camera_error: String::new(),
                screen_error: String::new(),
                audio_error: String::new(),
                #[cfg(feature = "originals")]
                access: watch::channel(crate::archive_session::Access::new(false)).0,
                #[cfg(feature = "originals")]
                archive_status: String::new(),
                #[cfg(feature = "originals")]
                archive_progress: None,
                #[cfg(feature = "originals")]
                archive_done: false,
            },
        );
        (mesh, peer, connection, link, receiver, closing, release)
    }
    fn candidate() -> Value {
        json!({"candidate":"candidate:1 1 udp 1 127.0.0.1 5000 typ host","sdpMLineIndex":0})
    }
    #[tokio::test]
    async fn admitted_rtc_generation_survives_signaling_gap_with_media_suspended() {
        let (mut mesh, peer, connection, _, _, _, release) = fixture();
        let own = mesh.own;
        let own_connection = Uuid::new_v4();
        let remote = mesh.peers.get_mut(&peer).unwrap();
        remote.state = "connected".into();
        let original = remote.generation;
        mesh.local_generation = Some(("same-epoch".into(), own_connection));
        mesh.signaling_lost();
        assert!(!mesh.peers[&peer].media_admitted.load(Ordering::Acquire));
        let mut room: RoomState = serde_json::from_value(json!({
            "roomId": Uuid::new_v4(),
            "peers": [
                {"id": own, "role": "host", "name": "Host", "connected": true, "ready": false, "connectionId": own_connection },
                {"id": peer, "role": "guest", "name": "Guest", "connected": false, "ready": false, "connectionId": connection, "reconnecting": true }
            ]
        })).unwrap();
        mesh.signaling_restored(&room, "same-epoch").await;
        mesh.sync(&room).await.unwrap();
        assert_eq!(mesh.peers[&peer].generation, original);
        assert!(!mesh.peers[&peer].media_admitted.load(Ordering::Acquire));
        room.peers[1].connected = true;
        room.peers[1].reconnecting = None;
        mesh.sync(&room).await.unwrap();
        assert_eq!(mesh.peers[&peer].generation, original);
        assert!(mesh.peers[&peer].media_admitted.load(Ordering::Acquire));
        release.notify_one();
        mesh.close().await;
    }
    #[tokio::test]
    async fn retired_link_and_previous_socket_signals_never_reach_a_current_worker() {
        let (mut mesh, peer, connection, link, mut input, _, release) = fixture();
        let retired = Uuid::new_v4();
        mesh.peers.get_mut(&peer).unwrap().retired.insert(retired);
        for (connection, link) in [
            (Some(Uuid::new_v4()), Some(link)),
            (Some(connection), Some(retired)),
            (None, Some(link)),
            (Some(connection), None),
        ] {
            assert_eq!(
                mesh.signal(
                    peer,
                    connection,
                    link,
                    false,
                    Some(json!({"bad":"stale data"})),
                    None
                )
                .await,
                Ok(())
            );
        }
        assert!(input.try_recv().is_err());
        mesh.signal(
            peer,
            Some(connection),
            Some(link),
            false,
            None,
            Some(candidate()),
        )
        .await
        .unwrap();
        assert!(matches!(input.try_recv(), Ok(Input::Candidate(_))));
        release.notify_one();
        mesh.close().await;
    }
    #[tokio::test]
    async fn queued_callbacks_from_a_retired_worker_cannot_signal_or_update_the_ui() {
        let (mut mesh, peer, _, link, _, _, release) = fixture();
        let generation = mesh.peers[&peer].generation;
        for (generation, output) in [
            (
                Uuid::new_v4(),
                Output::Signal(json!({"candidate":candidate()})),
            ),
            (Uuid::new_v4(), Output::Channel(rtc::FILES.into())),
            (generation, Output::Signal(json!({"candidate":candidate()}))),
        ] {
            mesh.sender
                .try_send(EventEnvelope {
                    peer,
                    generation,
                    output,
                })
                .unwrap_or_else(|_| panic!("fixture queue full"));
        }
        assert!(mesh.next().await.unwrap().is_none());
        assert!(mesh.next().await.unwrap().is_none());
        assert!(!mesh.peers[&peer].files);
        let Some(Action::Signal(signal)) = mesh.next().await.unwrap() else {
            panic!("expected current signal");
        };
        assert_eq!(signal["linkId"], json!(link));
        assert_eq!(signal["to"], json!(peer));
        release.notify_one();
        mesh.close().await;
    }
    #[tokio::test]
    async fn early_ice_cannot_adopt_a_link_or_exceed_its_budget() {
        let (mut mesh, peer, connection, link, mut input, _, release) = fixture();
        mesh.peers.get_mut(&peer).unwrap().link = None;
        for _ in 0..128 {
            mesh.signal(
                peer,
                Some(connection),
                Some(link),
                false,
                None,
                Some(candidate()),
            )
            .await
            .unwrap();
        }
        assert_eq!(mesh.peers[&peer].link, None);
        assert!(input.try_recv().is_err());
        assert_eq!(
            mesh.signal(
                peer,
                Some(connection),
                Some(link),
                false,
                None,
                Some(candidate())
            )
            .await,
            Err(Error::Protocol)
        );
        release.notify_one();
        mesh.close().await;
    }
    #[tokio::test]
    async fn identity_lease_outlives_held_transport_cleanup() {
        use crate::{Credentials, Endpoint, SavedRoom, Store};
        let (mut mesh, _, _, _, _, closing, release) = fixture();
        let dir = tempfile::tempdir().unwrap();
        let locks = dir.path().join("locks");
        let store = Store::open(dir.path().join("owner"), &locks).unwrap();
        let other = Store::open(dir.path().join("other"), &locks).unwrap();
        let room = SavedRoom {
            version: 1,
            endpoint: Endpoint::parse("http://localhost:3123").unwrap(),
            name: "synthetic".into(),
            credentials: Credentials {
                room_id: Uuid::new_v4(),
                participant_id: Uuid::new_v4(),
                token: "synthetic".into(),
                invite_token: None,
            },
        };
        let lease = store.lease(&room).unwrap();
        let task = tokio::spawn(async move {
            let _lease = lease;
            mesh.close().await;
        });
        closing.notified().await;
        assert!(!task.is_finished());
        assert!(matches!(other.lease(&room), Err(Error::IdentityInUse)));
        release.notify_one();
        task.await.unwrap();
        assert!(other.lease(&room).is_ok());
    }
    #[test]
    fn coordinator_ice_policy_and_credentials_are_validated_without_logging_them() {
        let (state, _) = watch::channel(Snapshot::default());
        let mut mesh = Mesh::new(
            Uuid::new_v4(),
            state,
            crate::outgoing_timing::Clock::new(std::time::Instant::now()),
        );
        assert!(
            mesh.configure(vec![json!({"urls":"stun:localhost:3478"})], "all")
                .is_ok()
        );
        assert!(mesh.configure(vec![json!({"urls":["turn:localhost:3478"],"username":"synthetic-user","credential":"synthetic-secret"})], "relay").is_ok());
        assert_eq!(mesh.configure(Vec::new(), "unknown"), Err(Error::Protocol));
        assert_eq!(
            mesh.configure(vec![json!({"urls":["turn:localhost:3478"]})], "relay"),
            Err(Error::Protocol)
        );
    }

    #[cfg(feature = "originals")]
    #[tokio::test]
    async fn unchanged_room_state_preserves_admission_and_connection_replacement_revokes_it_before_waiting()
     {
        let (mut mesh, peer, connection, _, _, closing, release) = fixture();
        let root = tempfile::tempdir().unwrap();
        let room_id = Uuid::new_v4();
        mesh.set_archive(
            room_id,
            Some(Arc::new(
                crate::originals::Archive::open(root.path()).unwrap(),
            )),
        );
        let mut room: RoomState = serde_json::from_value(json!({"roomId":room_id,"archiveDestinationId":mesh.own,"peers":[
            {"id":mesh.own,"name":"Host","role":"host","connected":true,"ready":false},
            {"id":peer,"name":"Guest","role":"guest","connected":true,"ready":false,"connectionId":connection}
        ]})).unwrap();
        mesh.sync(&room).await.unwrap();
        let mut observed = mesh.peers[&peer].access.subscribe();
        let generation = observed.borrow_and_update().generation;
        assert!(observed.borrow().allowed);
        mesh.sync(&room).await.unwrap();
        assert_eq!(observed.borrow().generation, generation);
        assert!(
            !observed.has_changed().unwrap(),
            "ordinary room broadcasts must not cancel in-flight I/O"
        );
        room.peers[1].connection_id = Some(Uuid::new_v4());
        let task = tokio::spawn(async move { mesh.sync(&room).await });
        tokio::time::timeout(Duration::from_secs(3), closing.notified())
            .await
            .unwrap();
        assert!(!task.is_finished());
        assert!(!observed.borrow().allowed);
        assert_ne!(observed.borrow().generation, generation);
        release.notify_one();
        // Fixture intentionally has no RTC configuration for a replacement;
        // the real assertion concerns revocation before the old owner ends.
        assert_eq!(task.await.unwrap(), Err(Error::Protocol));
    }
}
