//! Experimental transport for the Web client's audio/camera/screen slots and two
//! reliable data channels. No capture, decoding, recording or durable ACK lives
//! here. The native session uses inactive media slots until OS adapters exist;
//! the separate synthetic probe exercises the encoded media path.
use ::rtc::{
    peer_connection::transport::RTCIceCandidateInit, rtp_transceiver::rtp_sender::RtpCodecKind,
};
use std::{fmt, sync::Arc, time::Duration};
use tokio::sync::{mpsc, watch};
use webrtc::{
    data_channel::DataChannel,
    media_stream::{track_local::TrackLocal, track_remote::TrackRemote},
    peer_connection::{
        MediaEngine, PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler,
        RTCConfiguration, RTCPeerConnectionIceEvent, RTCPeerConnectionState, RTCSdpType,
        RTCSessionDescription, Registry, SettingEngineBuilder, register_default_interceptors,
    },
    rtp_transceiver::{RTCRtpTransceiverDirection, RtpTransceiver},
};

pub const CONTROL: &str = "localtake-control";
pub const FILES: &str = "localtake-files";
pub const MAX_CHUNK: usize = 16 * 1024;
// Web String.length counts UTF-16 units; allow up to three UTF-8 bytes per unit.
pub const MAX_CONTROL: usize = 15_000;
pub const MAX_MARKER: usize = 1024;
pub const SEND_BUDGET: usize = 256 * 1024;
const EVENT_BUDGET: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransportError(&'static str);
impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for TransportError {}
type Result<T> = std::result::Result<T, TransportError>;
fn failed(_: webrtc::error::Error) -> TransportError {
    // Library errors can contain SDP, candidate addresses or TURN credentials.
    TransportError("WebRTC transport operation failed")
}

/// Negotiated LocalTake m-line role, independent of remote IDs/labels or arrival order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaSlot {
    Audio,
    Camera,
    Screen,
}

pub enum Event {
    Candidate(RTCIceCandidateInit),
    State(RTCPeerConnectionState),
    Channel(Arc<dyn DataChannel>),
    Track(Arc<dyn TrackRemote>),
}

struct Handler {
    events: mpsc::Sender<Event>,
    overflow: watch::Sender<bool>,
}
impl Handler {
    fn emit(&self, event: Event) {
        // Never block the library's driver in a callback. Losing an ICE or
        // channel event must fail the link, rather than silently hang it.
        if self.events.try_send(event).is_err() {
            self.overflow.send_replace(true);
        }
    }
}
#[async_trait::async_trait]
impl PeerConnectionEventHandler for Handler {
    async fn on_ice_candidate(&self, event: RTCPeerConnectionIceEvent) {
        match event.candidate.to_json() {
            Ok(candidate) => self.emit(Event::Candidate(candidate_for_bundle(candidate))),
            Err(_) => {
                self.overflow.send_replace(true);
            }
        }
    }
    async fn on_connection_state_change(&self, state: RTCPeerConnectionState) {
        self.emit(Event::State(state));
    }
    async fn on_data_channel(&self, channel: Arc<dyn DataChannel>) {
        self.emit(Event::Channel(channel));
    }
    async fn on_track(&self, track: Arc<dyn TrackRemote>) {
        self.emit(Event::Track(track));
    }
}

fn candidate_for_bundle(mut candidate: RTCIceCandidateInit) -> RTCIceCandidateInit {
    // WebRTC.rs 0.21.1 to_json() supplies an empty MID placeholder and m-line 0.
    // Browsers prefer a present MID to the index, then reject the unknown "".
    // Omit the placeholder so the valid first BUNDLE m-line index is used.
    if candidate.sdp_mid.as_deref() == Some("") {
        candidate.sdp_mid = None;
    }
    candidate
}

/// A single LocalTake peer link. The room owner must scope all incoming/outgoing
/// signals to its peer connectionId/linkId, then close and await a retired link.
/// A transport send is NOT a file receipt; the storage layer must supply that.
pub struct Link {
    pc: Arc<dyn PeerConnection>,
    runtime: Arc<crate::rtc_runtime::OwnedRuntime>,
    outputs: [Arc<dyn TrackLocal>; 3],
    slots: [Option<Arc<dyn RtpTransceiver>>; 3],
    events: mpsc::Receiver<Event>,
    overflow: watch::Receiver<bool>,
    pending_candidates: Vec<RTCIceCandidateInit>,
    remote_description: bool,
    closed: bool,
    directions: [RTCRtpTransceiverDirection; 3],
    close_task: Option<tokio::task::JoinHandle<Result<()>>>,
    close_error: Option<TransportError>,
}
impl Link {
    pub async fn open(
        config: RTCConfiguration,
        media: MediaEngine,
        outputs: [Arc<dyn TrackLocal>; 3],
        offerer: bool,
        bind: std::net::SocketAddr,
    ) -> Result<Self> {
        Self::open_with_direction(
            config,
            media,
            outputs,
            offerer,
            bind,
            RTCRtpTransceiverDirection::Sendrecv,
        )
        .await
    }

    /// Inactive slots allow the room/data transport to run without pretending
    /// that a capture or playback adapter exists.
    pub async fn open_with_direction(
        config: RTCConfiguration,
        media: MediaEngine,
        outputs: [Arc<dyn TrackLocal>; 3],
        offerer: bool,
        bind: std::net::SocketAddr,
        direction: RTCRtpTransceiverDirection,
    ) -> Result<Self> {
        Self::open_with_directions(config, media, outputs, offerer, bind, [direction; 3]).await
    }

    /// Audio, camera and screen can be negotiated independently. An adapter
    /// must keep unsupported slots inactive in either SDP role.
    pub async fn open_with_directions(
        config: RTCConfiguration,
        media: MediaEngine,
        outputs: [Arc<dyn TrackLocal>; 3],
        offerer: bool,
        bind: std::net::SocketAddr,
        directions: [RTCRtpTransceiverDirection; 3],
    ) -> Result<Self> {
        Self::open_with_timing(config, media, outputs, offerer, bind, directions, None).await
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn open_with_timing(
        config: RTCConfiguration,
        mut media: MediaEngine,
        outputs: [Arc<dyn TrackLocal>; 3],
        offerer: bool,
        bind: std::net::SocketAddr,
        directions: [RTCRtpTransceiverDirection; 3],
        timing: Option<crate::outgoing_timing::Config>,
    ) -> Result<Self> {
        for (index, track) in outputs.iter().enumerate() {
            if track.kind().await
                != if index == 0 {
                    RtpCodecKind::Audio
                } else {
                    RtpCodecKind::Video
                }
            {
                return Err(TransportError(
                    "Expected audio, camera, screen output order",
                ));
            }
        }
        let (events_tx, events) = mpsc::channel(EVENT_BUDGET);
        let (overflow_tx, overflow) = watch::channel(false);
        let handler = Arc::new(Handler {
            events: events_tx,
            overflow: overflow_tx,
        });
        // The OS media adapter must advertise only codecs it can actually
        // produce/consume. Registering every library codec would overpromise.
        // Live quality follows the connection through the receivers' RTCP
        // reports (loss), see live_rtp. Deliberately no library TWCC sender or
        // send-side estimator: stamping outgoing RTP with transport-wide
        // sequence numbers made browser receivers stop decoding native video
        // after about a second (native-rtc-smoke, 25.11.).
        let mut interceptors = register_default_interceptors(Registry::new(), &mut media)
            .map_err(failed)?
            .with(
                ::rtc::interceptor::Slot::from(14_000),
                crate::rtcp_timing::Tap::default(),
            );
        if let Some(timing) = timing {
            // Write walks toward the wire in reverse slot order. Reports
            // generated at SenderReport (11000) must cross this lower slot.
            interceptors = interceptors.with(
                ::rtc::interceptor::Slot::from(10_500),
                crate::outgoing_timing::Reports::new(timing),
            );
        }
        let runtime = Arc::new(crate::rtc_runtime::OwnedRuntime::new());
        let built = PeerConnectionBuilder::new()
            .with_runtime(runtime.clone())
            .with_configuration(config)
            .with_setting_engine(
                SettingEngineBuilder::new()
                    .with_include_loopback_candidate(bind.ip().is_loopback())
                    .build(),
            )
            .with_media_engine(media)
            .with_interceptor_registry(interceptors)
            .with_handler(handler.clone())
            // No extra reactor threads, no unbounded SCTP application backlog.
            .with_data_channel_send_buffer_limit(SEND_BUDGET)
            .with_udp_addrs(vec![bind])
            .build()
            .await;
        let pc: Arc<dyn PeerConnection> = match built {
            Ok(pc) => Arc::new(pc),
            Err(error) => {
                runtime.idle().await;
                return Err(failed(error));
            }
        };
        let mut link = Self {
            pc,
            runtime,
            outputs,
            slots: [None, None, None],
            events,
            overflow,
            pending_candidates: Vec::new(),
            remote_description: false,
            closed: false,
            directions,
            close_task: None,
            close_error: None,
        };
        if offerer {
            let setup = async {
                for (index, track) in link.outputs.iter().enumerate() {
                    link.slots[index] = Some(
                        link.pc
                            .add_transceiver_from_track(track.clone(), None)
                            .await
                            .map_err(failed)?,
                    );
                    link.slots[index]
                        .as_ref()
                        .unwrap()
                        .set_direction(directions[index])
                        .await
                        .map_err(failed)?;
                }
                for label in [CONTROL, FILES] {
                    let channel = link
                        .pc
                        .create_data_channel(label, None)
                        .await
                        .map_err(failed)?;
                    handler.emit(Event::Channel(channel));
                }
                Ok(())
            }
            .await;
            if let Err(error) = setup {
                // Setup failure still owns a driver. Returning an error must
                // not detach an unconfirmed close and release the room lease.
                while link.close().await.is_err() {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
                return Err(error);
            }
        }
        Ok(link)
    }

    pub fn connection(&self) -> Arc<dyn PeerConnection> {
        self.pc.clone()
    }

    pub fn slots(&self) -> Result<[Arc<dyn RtpTransceiver>; 3]> {
        Ok([
            self.slots[0]
                .clone()
                .ok_or(TransportError("Audio slot unavailable"))?,
            self.slots[1]
                .clone()
                .ok_or(TransportError("Camera slot unavailable"))?,
            self.slots[2]
                .clone()
                .ok_or(TransportError("Screen slot unavailable"))?,
        ])
    }

    /// Resolve the actual receiver track through the stored, MID-ordered slots.
    /// An unknown handle is rejected; track labels and arrival order are untrusted.
    pub async fn remote_slot(&self, track: &Arc<dyn TrackRemote>) -> Result<MediaSlot> {
        for (index, slot) in self.slots()?.iter().enumerate() {
            if let Some(receiver) = slot.receiver().await.map_err(failed)? {
                if Arc::ptr_eq(receiver.track(), track) {
                    return Ok([MediaSlot::Audio, MediaSlot::Camera, MediaSlot::Screen][index]);
                }
            }
        }
        Err(TransportError(
            "Remote track has no negotiated LocalTake slot",
        ))
    }

    pub async fn next(&mut self) -> Result<Event> {
        loop {
            if *self.overflow.borrow_and_update() {
                return Err(TransportError("WebRTC event budget exceeded"));
            }
            tokio::select! {
                event = self.events.recv() => return event.ok_or(TransportError("WebRTC event stream closed")),
                changed = self.overflow.changed() => if changed.is_err() { return Err(TransportError("WebRTC event stream closed")); },
            }
        }
    }

    pub async fn offer(&self) -> Result<RTCSessionDescription> {
        let offer = self.pc.create_offer(None).await.map_err(failed)?;
        self.pc
            .set_local_description(offer.clone())
            .await
            .map_err(failed)?;
        Ok(offer)
    }

    /// Adopts the offered slots on an answerer; adding fresh transceivers here
    /// would create six slots and break the existing browser's media mapping.
    pub async fn description(
        &mut self,
        description: RTCSessionDescription,
    ) -> Result<Option<RTCSessionDescription>> {
        check_description(&description)?;
        let mids = media_mids(&description)?;
        let offer = description.sdp_type == RTCSdpType::Offer;
        self.pc
            .set_remote_description(description)
            .await
            .map_err(failed)?;
        self.remote_description = true;
        if offer {
            let transceivers = self.pc.get_transceivers().await;
            if transceivers.len() != 3 {
                return Err(TransportError("Unexpected remote media slots"));
            }
            // The library's get_transceivers() snapshot does not preserve SDP
            // order. Match the actual m-line MID, never its Vec position.
            for (index, mid) in mids.iter().enumerate() {
                let mut matched = None;
                for slot in &transceivers {
                    if slot.mid().await.map_err(failed)?.as_ref() == Some(mid) {
                        matched = Some(slot.clone());
                        break;
                    }
                }
                let slot = matched.ok_or(TransportError("Offered media MID missing"))?;
                if let Some(sender) = slot.sender().await.map_err(failed)? {
                    sender
                        .replace_track(self.outputs[index].clone())
                        .await
                        .map_err(failed)?;
                } else {
                    // Incoming offers create receiver-only wrappers in 0.21.1.
                    // add_track reuses the first unused compatible offered
                    // transceiver; verify it filled this exact MID's sender.
                    let sender = self
                        .pc
                        .add_track(self.outputs[index].clone())
                        .await
                        .map_err(failed)?;
                    if slot
                        .sender()
                        .await
                        .map_err(failed)?
                        .is_none_or(|s| s.id() != sender.id())
                    {
                        return Err(TransportError(
                            "Output did not reuse the offered media slot",
                        ));
                    }
                }
                slot.set_direction(self.directions[index])
                    .await
                    .map_err(failed)?;
                self.slots[index] = Some(slot);
            }
        } else {
            for (index, slot) in self.slots()?.iter().enumerate() {
                if slot.mid().await.map_err(failed)?.as_ref() != Some(&mids[index]) {
                    return Err(TransportError("Answer changed media MID mapping"));
                }
            }
        }
        for candidate in self.pending_candidates.drain(..) {
            self.pc.add_ice_candidate(candidate).await.map_err(failed)?;
        }
        if offer {
            let answer = self.pc.create_answer(None).await.map_err(failed)?;
            self.pc
                .set_local_description(answer.clone())
                .await
                .map_err(failed)?;
            Ok(Some(answer))
        } else {
            Ok(None)
        }
    }

    pub async fn candidate(&mut self, candidate: RTCIceCandidateInit) -> Result<()> {
        if candidate.candidate.len() > 4096
            || candidate.sdp_mid.as_ref().is_some_and(|s| s.len() > 256)
            || candidate
                .username_fragment
                .as_ref()
                .is_some_and(|s| s.len() > 256)
            || candidate.sdp_mline_index.is_some_and(|n| n > 3)
        {
            return Err(TransportError("Invalid ICE candidate"));
        }
        if self.remote_description {
            self.pc.add_ice_candidate(candidate).await.map_err(failed)
        } else if self.pending_candidates.len() < 128 {
            self.pending_candidates.push(candidate);
            Ok(())
        } else {
            Err(TransportError("Pending ICE candidate budget exceeded"))
        }
    }

    pub async fn close(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        // Stop accepting driver callbacks, release queued channel/track handles,
        // and await library shutdown plus actual destruction of its tasks.
        // TURN releases remain best effort even after local sockets close.
        self.events.close();
        while self.events.try_recv().is_ok() {}
        if let Some(error) = self.close_error {
            return Err(error);
        }
        if self.close_task.is_none() {
            let pc = self.pc.clone();
            let runtime = self.runtime.clone();
            self.close_task = Some(tokio::spawn(async move {
                pc.close()
                    .await
                    .map_err(|_| TransportError("WebRTC driver shutdown not confirmed"))?;
                runtime.idle().await;
                Ok(())
            }));
        }
        // A deadline must not cancel the library close future: it takes the
        // driver handle before awaiting termination. Resume this same task on
        // retry rather than starting a second close that could report success.
        let result =
            tokio::time::timeout(Duration::from_secs(5), self.close_task.as_mut().unwrap())
                .await
                .map_err(|_| TransportError("WebRTC driver shutdown deadline exceeded"))?
                .unwrap_or(Err(TransportError("WebRTC driver shutdown task failed")));
        self.close_task = None;
        if let Err(error) = result {
            self.close_error = Some(error);
            return Err(error);
        }
        self.closed = true;
        self.pending_candidates.clear();
        Ok(())
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        if !self.closed && self.close_task.is_none() && self.close_error.is_none() {
            // Cancellation fallback. Normal room retirement must await close().
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                let pc = self.pc.clone();
                let owned = self.runtime.clone();
                runtime.spawn(async move {
                    let _ = pc.close().await;
                    owned.idle().await;
                });
            }
        }
    }
}

fn check_description(description: &RTCSessionDescription) -> Result<()> {
    let kinds: Vec<_> = description
        .sdp
        .lines()
        .filter_map(|line| {
            line.strip_prefix("m=")
                .and_then(|s| s.split_whitespace().next())
        })
        .collect();
    if description.sdp.len() > 48_000
        || !matches!(description.sdp_type, RTCSdpType::Offer | RTCSdpType::Answer)
        || kinds != ["audio", "video", "video", "application"]
    {
        return Err(TransportError("Unexpected SDP media layout or size"));
    }
    Ok(())
}

fn media_mids(description: &RTCSessionDescription) -> Result<[String; 3]> {
    let mut index = None;
    let mut mids: [Option<String>; 4] = [None, None, None, None];
    for line in description.sdp.lines() {
        if line.starts_with("m=") {
            index = Some(index.map_or(0, |n| n + 1));
        } else if let Some(mid) = line.strip_prefix("a=mid:") {
            let Some(slot) = index.and_then(|n| mids.get_mut(n)) else {
                return Err(TransportError("Unexpected media MID"));
            };
            if slot.is_some()
                || mid.is_empty()
                || mid.len() > 256
                || mid.contains(char::is_whitespace)
            {
                return Err(TransportError("Invalid media MID"));
            }
            *slot = Some(mid.into());
        }
    }
    let [Some(audio), Some(camera), Some(screen), Some(data)] = mids else {
        return Err(TransportError("Missing media MID"));
    };
    let all = [&audio, &camera, &screen, &data];
    if all
        .iter()
        .enumerate()
        .any(|(i, mid)| all[..i].contains(mid))
    {
        return Err(TransportError("Duplicate media MID"));
    }
    Ok([audio, camera, screen])
}

/// Reject foreign/unreliable channels before an application starts a worker.
pub async fn check_channel(channel: &dyn DataChannel) -> Result<String> {
    let label = channel.label().await.map_err(failed)?;
    if !matches!(label.as_str(), CONTROL | FILES)
        || !channel.ordered().await.map_err(failed)?
        || channel.max_retransmits().await.map_err(failed)?.is_some()
        || channel
            .max_packet_life_time()
            .await
            .map_err(failed)?
            .is_some()
        || !channel.protocol().await.map_err(failed)?.is_empty()
    {
        return Err(TransportError("Unexpected data channel"));
    }
    Ok(label)
}

/// Check the byte envelope, then check_text after decoding a text payload.
pub fn check_message(label: &str, is_text: bool, bytes: usize) -> Result<()> {
    if (label == CONTROL && is_text && bytes > 0 && bytes <= MAX_CONTROL * 3)
        || (label == FILES
            && bytes > 0
            && bytes <= if is_text { MAX_MARKER * 3 } else { MAX_CHUNK })
    {
        Ok(())
    } else {
        Err(TransportError("Invalid data channel payload"))
    }
}

pub fn check_text(label: &str, text: &str) -> Result<()> {
    check_message(label, true, text.len())?;
    let limit = if label == CONTROL {
        MAX_CONTROL
    } else {
        MAX_MARKER
    };
    if text.encode_utf16().count() <= limit {
        Ok(())
    } else {
        Err(TransportError("Data channel text exceeds Web UTF-16 limit"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::rtc::{
        media_stream::MediaStreamTrack,
        rtp_transceiver::rtp_sender::{
            RTCRtpCodec, RTCRtpCodingParameters, RTCRtpEncodingParameters,
        },
    };
    use webrtc::{
        media_stream::track_local::static_rtp::TrackLocalStaticRTP,
        peer_connection::RTCConfigurationBuilder,
    };

    fn test_outputs() -> [Arc<dyn TrackLocal>; 3] {
        std::array::from_fn(|index| {
            Arc::new(TrackLocalStaticRTP::new(MediaStreamTrack::new(
                "synthetic-test".into(),
                format!("test-slot-{index}"),
                "test".into(),
                if index == 0 {
                    RtpCodecKind::Audio
                } else {
                    RtpCodecKind::Video
                },
                vec![RTCRtpEncodingParameters {
                    rtp_coding_parameters: RTCRtpCodingParameters {
                        ssrc: Some(index as u32 + 1),
                        ..Default::default()
                    },
                    codec: RTCRtpCodec {
                        mime_type: if index == 0 {
                            "audio/opus"
                        } else {
                            "video/VP8"
                        }
                        .into(),
                        clock_rate: if index == 0 { 48000 } else { 90000 },
                        channels: if index == 0 { 2 } else { 0 },
                        ..Default::default()
                    },
                    ..Default::default()
                }],
            ))) as Arc<dyn TrackLocal>
        })
    }
    #[tokio::test]
    async fn cancelled_close_resumes_the_same_owned_shutdown_task() {
        let mut media = MediaEngine::default();
        media.register_default_codecs().unwrap();
        let mut link = Link::open(
            RTCConfigurationBuilder::new().build(),
            media,
            test_outputs(),
            false,
            "127.0.0.1:0".parse().unwrap(),
        )
        .await
        .unwrap();
        let gate = Arc::new(tokio::sync::Notify::new());
        let release = gate.clone();
        // Model a held library-owned task after pc.close() returns. The link
        // must keep its one close task alive until that task is really gone.
        use webrtc::runtime::Runtime;
        let held = link.runtime.spawn(Box::pin(async move {
            release.notified().await;
        }));
        assert!(
            tokio::time::timeout(Duration::from_millis(10), link.close())
                .await
                .is_err()
        );
        assert!(link.close_task.is_some());
        assert!(!link.closed);
        gate.notify_one();
        link.close().await.unwrap();
        assert!(held.is_finished());
        assert!(link.closed);
        assert!(link.close_task.is_none());
        link.close().await.unwrap();
    }
    #[tokio::test]
    async fn answer_reuses_three_offered_slots_and_creates_the_missing_senders() {
        let mut peers = Vec::new();
        for offerer in [true, false] {
            let mut media = MediaEngine::default();
            media.register_default_codecs().unwrap();
            peers.push(
                Link::open(
                    RTCConfigurationBuilder::new().build(),
                    media,
                    test_outputs(),
                    offerer,
                    "127.0.0.1:0".parse().unwrap(),
                )
                .await
                .unwrap(),
            );
        }
        let offer = peers[0].offer().await.unwrap();
        let answer = peers[1].description(offer).await.unwrap().unwrap();
        peers[0].description(answer).await.unwrap();
        for peer in &mut peers {
            assert_eq!(peer.pc.get_transceivers().await.len(), 3);
            for (index, slot) in peer.slots().unwrap().iter().enumerate() {
                assert_eq!(slot.mid().await.unwrap(), Some(index.to_string()));
                assert_eq!(
                    slot.sender().await.unwrap().unwrap().track().kind().await,
                    if index == 0 {
                        RtpCodecKind::Audio
                    } else {
                        RtpCodecKind::Video
                    }
                );
            }
            peer.close().await.unwrap();
        }
    }
    #[test]
    fn library_candidate_placeholder_uses_the_bundle_index_in_browsers() {
        let candidate = RTCIceCandidateInit {
            candidate: "candidate:1 1 udp 1 127.0.0.1 5000 typ host".into(),
            sdp_mid: Some(String::new()),
            sdp_mline_index: Some(0),
            ..Default::default()
        };
        let candidate = candidate_for_bundle(candidate);
        assert_eq!(candidate.sdp_mid, None);
        assert_eq!(candidate.sdp_mline_index, Some(0));
    }
    #[tokio::test]
    async fn metadata_overflow_fails_instead_of_losing_a_signal() {
        let (tx, mut rx) = mpsc::channel(1);
        let (overflow, observed) = watch::channel(false);
        let handler = Handler {
            events: tx,
            overflow,
        };
        handler.emit(Event::State(RTCPeerConnectionState::New));
        handler.emit(Event::State(RTCPeerConnectionState::Connected));
        assert!(*observed.borrow());
        assert!(matches!(
            rx.recv().await,
            Some(Event::State(RTCPeerConnectionState::New))
        ));
    }
    #[test]
    fn control_and_file_limits_do_not_admit_wrong_or_oversized_payloads() {
        assert!(check_text(CONTROL, &"漢".repeat(MAX_CONTROL)).is_ok());
        assert!(check_text(FILES, &"漢".repeat(MAX_MARKER)).is_ok());
        assert!(check_text(CONTROL, &"🙂".repeat(MAX_CONTROL / 2 + 1)).is_err());
        assert!(check_text(FILES, &"a".repeat(MAX_MARKER + 1)).is_err());
        assert!(check_message(FILES, false, MAX_CHUNK).is_ok());
        assert!(check_message(FILES, true, MAX_MARKER).is_ok());
        for (label, text, bytes) in [
            (CONTROL, true, MAX_CONTROL * 3 + 1),
            (CONTROL, true, 0),
            (FILES, false, MAX_CHUNK + 1),
            (CONTROL, false, 1),
            (FILES, true, MAX_MARKER * 3 + 1),
            (FILES, false, 0),
            ("foreign", false, 1),
        ] {
            assert!(check_message(label, text, bytes).is_err());
        }
    }
    #[test]
    fn remote_layout_cannot_remap_a_camera_to_the_screen_slot() {
        let mut description = RTCSessionDescription::default();
        description.sdp_type = RTCSdpType::Offer;
        description.sdp = "m=audio 9 UDP/TLS/RTP/SAVPF 111\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n".into();
        assert!(check_description(&description).is_ok());
        description.sdp = description.sdp.replacen("m=audio", "m=video", 1);
        assert!(check_description(&description).is_err());
    }
    #[test]
    fn media_mapping_uses_sdp_mids_not_an_unordered_library_snapshot() {
        let mut description = RTCSessionDescription::default();
        description.sdp = "m=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=mid:voice\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\na=mid:camera\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\na=mid:screen\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\na=mid:data\r\n".into();
        assert_eq!(
            media_mids(&description).unwrap(),
            ["voice", "camera", "screen"]
        );
        description.sdp = description.sdp.replace("a=mid:screen", "a=mid:camera");
        assert!(media_mids(&description).is_err());
    }
}
