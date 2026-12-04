//! Shared native room/session and original storage logic. Capture and playback
//! still require OS adapters; original reception requires a selected archive.
#[cfg(all(feature = "rtc", feature = "originals"))]
mod archive_send_session;
#[cfg(all(feature = "rtc", feature = "originals"))]
mod archive_session;
mod clock;
pub mod diagnostics;
pub mod marker_settings;
mod endpoint;
#[cfg(all(feature = "rtc", feature = "originals"))]
mod export_session;
#[cfg(feature = "rtc")]
pub mod h264_receive;
#[cfg(feature = "rtc")]
pub mod incoming_screen;
#[cfg(all(test, feature = "rtc"))]
mod incoming_screen_transport_tests;
#[cfg(feature = "rtc")]
pub mod incoming_video;
#[cfg(feature = "rtc")]
mod incoming_video_rtp;
mod lifecycle;
#[cfg(feature = "rtc")]
pub mod live;
#[cfg(feature = "rtc")]
pub mod live_audio;
#[cfg(feature = "rtc")]
mod live_audio_rtp;
#[cfg(feature = "rtc")]
mod live_rtp;
#[cfg(all(test, feature = "rtc"))]
mod live_screen_transport_tests;
#[cfg(feature = "rtc")]
pub mod media_clock;
#[cfg(feature = "rtc")]
mod mesh;
#[cfg(all(test, feature = "originals"))]
mod original_catalog_tests;
#[cfg(all(test, feature = "originals"))]
mod original_completion_tests;
#[cfg(feature = "originals")]
mod original_finalization;
#[cfg(feature = "originals")]
mod original_clock_observation;
#[cfg(feature = "originals")]
mod take_markers;
#[cfg(feature = "originals")]
mod original_format;
#[cfg(feature = "originals")]
mod original_media;
#[cfg(feature = "originals-profiling")]
pub mod original_profiling;
#[cfg(feature = "originals")]
pub mod original_sender;
#[cfg(all(test, feature = "originals"))]
mod original_sender_tests;
#[cfg(feature = "originals")]
mod original_session;
#[cfg(all(test, feature = "originals"))]
mod original_session_tests;
#[cfg(all(test, feature = "originals"))]
mod original_tests;
#[cfg(feature = "originals")]
pub mod original_transfer;
#[cfg(all(test, feature = "originals"))]
mod original_transfer_tests;
#[cfg(all(test, feature = "originals"))]
mod original_web_archive_check_tests;
#[cfg(all(test, feature = "originals"))]
mod original_web_catalog_tests;
#[cfg(feature = "originals")]
pub mod original_worker;
#[cfg(all(test, feature = "originals"))]
mod original_worker_tests;
#[cfg(feature = "originals")]
pub mod originals;
#[cfg(feature = "rtc")]
mod outgoing_timing;
#[cfg(feature = "rtc")]
pub mod playback;
#[cfg(feature = "rtc")]
mod playback_rtp;
mod protocol;
mod recorder;
#[cfg(all(feature = "rtc", feature = "originals"))]
pub mod recording;
#[cfg(feature = "rtc")]
mod rtc_runtime;
#[cfg(feature = "rtc")]
mod rtcp_timing;
mod session;
#[cfg(all(feature = "rtc", feature = "originals"))]
mod session_roster;
mod store;

#[cfg(feature = "rtc")]
pub mod rtc;

#[cfg(all(feature = "rtc", feature = "originals"))]
pub use archive_session::ArchiveState;
pub use clock::{ClockMapping, ClockState, SessionClock};
pub use endpoint::{Endpoint, Invitation};
#[cfg(all(feature = "rtc", feature = "originals"))]
pub use export_session::{ExportKind, ExportState};
pub use lifecycle::{Lifecycle, LifecycleState};
#[cfg(all(feature = "rtc", feature = "originals"))]
mod file_job;
#[cfg(all(feature = "rtc", feature = "originals"))]
mod original_repair_session;
#[cfg(all(feature = "rtc", feature = "originals"))]
pub use original_repair_session::{OriginalRepairResult, OriginalRepairState};
#[cfg(all(feature = "rtc", feature = "originals"))]
mod web_archive_check_session;
#[cfg(all(feature = "rtc", feature = "originals"))]
mod web_original_check_session;
pub use protocol::{Credentials, Peer, Quality, RecordingState, RoomState, RoomTake};
pub use recorder::{PreparedTake, RecorderError, RecorderTake, StartedTake, StoppedTake, TakeMarker};
#[cfg(all(feature = "rtc", feature = "originals"))]
pub use session::run_with_lifecycle;
#[cfg(all(feature = "rtc", feature = "originals"))]
pub use session::run_with_media;
#[cfg(all(feature = "rtc", feature = "originals"))]
pub use session::run_with_recorder;
pub use session::{ChatLine, Command, LinkState, Snapshot, run};
pub use store::{RoomCatalog, RoomEntry, SavedRoom, Store};
#[cfg(all(feature = "rtc", feature = "originals"))]
pub use web_archive_check_session::WebArchiveCheckState;
#[cfg(all(feature = "rtc", feature = "originals"))]
pub use web_original_check_session::WebOriginalCheckState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Address,
    Invitation,
    Input,
    Network,
    Rejected,
    Protocol,
    Storage,
    RecordingCompletion,
    ProfileInUse,
    IdentityInUse,
    IdentityConflict,
    MissingRoom,
    NotHost,
    NoActiveTake,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Address => "Serveradresse prüfen: HTTPS, oder HTTP auf diesem Rechner; keine Zugangsdaten im Serverfeld.",
            Self::Invitation => "Vollständigen Einladungslink prüfen. Raum und Einladung müssen zusammengehören.",
            Self::Input => "Name (1–60 Zeichen), Raumname (bis 60 Zeichen) oder Nachricht (1–2000 Zeichen) prüfen.",
            Self::Network => "Koordinationsdienst nicht erreichbar. Gespeicherter Raumzugang bleibt erhalten.",
            Self::Rejected => "Koordinator hat den Zugang oder die Anfrage abgelehnt. Gespeicherten Zugang behalten und Server/Einladung prüfen.",
            Self::Protocol => "Unerwartete Antwort des Koordinators. Raumzugang bleibt erhalten.",
            Self::Storage => "Raumzugang konnte nicht sicher gelesen oder gespeichert werden. Vorhandene Dateien bleiben erhalten.",
            Self::RecordingCompletion => "Gespeicherter Aufnahmeabschluss nicht sicher lesbar. Dieser Raum bleibt geschlossen; Raumzugang und Originaldateien bleiben erhalten.",
            Self::ProfileInUse => "Dieses lokale Profil ist bereits geöffnet. Die andere Instanz zuerst schließen.",
            Self::IdentityInUse => "Diese Raumidentität ist bereits in einem nativen Client auf diesem Rechner geöffnet.",
            Self::IdentityConflict => "Für diesen Raum ist bereits ein anderer Zugang gespeichert. Er wird nicht ersetzt; gespeicherten Raum öffnen.",
            Self::MissingRoom => "Gespeicherter Raum nicht gefunden. Vorhandene Raumzugänge bleiben erhalten.",
            Self::NotHost => "Nur der Gastgeber dieses Raums kann Aufnahmen starten oder beenden.",
            Self::NoActiveTake => "Keine laufende Aufnahme zum Beenden: Der Take wurde bereits beendet oder abgebrochen.",
        })
    }
}
impl std::error::Error for Error {}

fn trimmed(value: &str) -> &str {
    value.trim_matches(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'))
}

fn text(value: &str, max: usize, allow_empty: bool) -> Result<String, Error> {
    let value = trimmed(value);
    if (!allow_empty && value.is_empty()) || value.encode_utf16().count() > max {
        return Err(Error::Input);
    }
    Ok(value.to_owned())
}

#[cfg(test)]
mod tests;
