use crate::{Error, text};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Credentials {
    pub room_id: Uuid,
    pub participant_id: Uuid,
    pub token: String,
    pub invite_token: Option<String>,
}
impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("room_id", &self.room_id)
            .field("participant_id", &self.participant_id)
            .field("tokens", &"[redacted]")
            .finish()
    }
}
impl Credentials {
    pub(crate) fn validate(&self) -> Result<(), Error> {
        if self.token.is_empty()
            || self.token.len() > 4096
            || self
                .invite_token
                .as_ref()
                .is_some_and(|t| t.is_empty() || t.len() > 4096)
        {
            return Err(Error::Protocol);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quality {
    #[serde(rename = "720")]
    P720,
    #[serde(rename = "1080")]
    P1080,
    #[serde(rename = "2160")]
    P2160,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Peer {
    pub id: Uuid,
    pub name: String,
    pub role: String,
    pub connected: bool,
    #[serde(default)]
    pub connection_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconnecting: Option<bool>,
    pub ready: bool,
    #[serde(default)]
    pub archive_ready: bool,
    #[serde(default)]
    pub recording: Option<RecordingState>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingState {
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording_id: Option<Uuid>,
}

pub type RoomTake = crate::RecorderTake;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomState {
    pub room_id: Uuid,
    pub name: Option<String>,
    pub peers: Vec<Peer>,
    pub quality: Option<Quality>,
    #[serde(default)]
    pub archive_destination_id: Option<Uuid>,
    #[serde(default)]
    pub take: Option<RoomTake>,
}
impl RoomState {
    pub(crate) fn validate(&self, credentials: &Credentials) -> Result<(), Error> {
        if self.room_id != credentials.room_id
            || self.peers.len() > 32
            || self
                .peers
                .iter()
                .map(|p| p.id)
                .collect::<std::collections::HashSet<_>>()
                .len()
                != self.peers.len()
            || self.peers.iter().filter(|p| p.role == "host").count() > 1
            || self
                .archive_destination_id
                .is_some_and(|id| self.peers.iter().any(|p| p.id == id && p.role != "host"))
            || self
                .take
                .as_ref()
                .is_some_and(|t| t.validate_shape().is_err())
            || self.name.as_ref().is_some_and(|n| n.len() > 400)
            || !self
                .peers
                .iter()
                .any(|p| p.id == credentials.participant_id)
            || self.peers.iter().any(|p| {
                text(&p.name, 60, false).is_err() || !matches!(p.role.as_str(), "host" | "guest")
            })
        {
            return Err(Error::Protocol);
        }
        Ok(())
    }

    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub(crate) fn archive_host(&self, own: Uuid) -> bool {
        self.archive_destination_id == Some(own)
            && self
                .peers
                .iter()
                .any(|p| p.id == own && p.role == "host" && p.connected)
            && self
                .take
                .as_ref()
                .is_none_or(|t| matches!(t.phase.as_str(), "done" | "cancelled"))
    }

    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub(crate) fn archive_source(&self, own: Uuid, source: Uuid) -> bool {
        self.archive_host(own)
            && source != own
            && self.peers.iter().any(|p| {
                p.id == source
                    && p.connected
                    && p.connection_id.is_some()
                    && p.recording.as_ref().is_none_or(|r| {
                        matches!(r.state.as_str(), "saved" | "partial" | "failed" | "idle")
                    })
            })
    }
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub(crate) fn archive_storage(&self, own: Uuid) -> bool {
        self.take
            .as_ref()
            .is_none_or(|t| matches!(t.phase.as_str(), "done" | "cancelled"))
            && self.peers.iter().any(|p| {
                p.id == own
                    && p.connected
                    && p.recording.as_ref().is_none_or(|r| {
                        matches!(r.state.as_str(), "saved" | "partial" | "failed" | "idle")
                    })
            })
    }
    #[cfg(all(feature = "rtc", feature = "originals"))]
    pub(crate) fn archive_target(&self, own: Uuid, destination: Uuid) -> bool {
        self.archive_storage(own)
            && self.archive_destination_id == Some(destination)
            && destination != own
            && self.peers.iter().any(|p| p.id == own && p.role == "guest")
            && self.peers.iter().any(|p| {
                p.id == destination
                    && p.role == "host"
                    && p.connected
                    && p.connection_id.is_some()
                    && p.archive_ready
                    && p.recording.as_ref().is_none_or(|r| {
                        matches!(r.state.as_str(), "saved" | "partial" | "failed" | "idle")
                    })
            })
    }
}

#[derive(Deserialize)]
#[serde(tag = "type")]
pub(crate) enum ServerMessage {
    #[serde(rename = "welcome", rename_all = "camelCase")]
    Welcome {
        participant_id: Uuid,
        server_epoch: String,
        state: RoomState,
        #[serde(default)]
        ice_servers: Vec<serde_json::Value>,
        #[serde(default)]
        ice_transport_policy: String,
        /// Optional coordinator features; "diag" accepts diagnostics reports.
        #[serde(default)]
        features: Vec<String>,
    },
    /// Another participant's diagnostics, relayed to hosts. Parsed leniently
    /// by the session: a malformed report never ends the connection.
    #[serde(rename = "peer.diag")]
    PeerDiag {
        from: Uuid,
        diag: serde_json::Value,
    },
    #[serde(rename = "room.state")]
    State { state: RoomState },
    #[serde(rename = "chat")]
    Chat {
        id: Uuid,
        from: Uuid,
        name: String,
        text: String,
    },
    #[serde(rename = "record.prepare")]
    Prepare { take: RoomTake },
    #[serde(rename = "record.start")]
    Start { take: RoomTake },
    #[serde(rename = "record.stop", rename_all = "camelCase")]
    Stop {
        recording_id: Uuid,
        command_id: Uuid,
        stop_at: Option<f64>,
    },
    #[serde(rename = "clock.reply")]
    ClockReply {
        t1: f64,
        t2: f64,
        t3: f64,
        epoch: String,
    },
    #[serde(rename = "peer.signal", rename_all = "camelCase")]
    Signal {
        from: Uuid,
        connection_id: Option<Uuid>,
        link_id: Option<Uuid>,
        #[serde(default)]
        restart: bool,
        description: Option<serde_json::Value>,
        candidate: Option<serde_json::Value>,
    },
    #[serde(rename = "error")]
    Error {
        code: Option<String>,
        #[serde(rename = "commandId")]
        command_id: Option<Uuid>,
    },
    #[serde(other)]
    Other,
}
