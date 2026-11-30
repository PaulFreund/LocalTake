use super::*;
use crate::macos_screen::{controller::Stage, stream::Progress};
use localtake_native_core::live::VideoState;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Idle,
    Queued,
    Picking,
    Preparing,
    Capture,
    Encoded,
    Closing,
    Retained,
    Ended,
}
#[derive(Clone)]
pub(crate) struct Model {
    pub(crate) phase: Phase,
    pub(crate) selected: bool,
    pub(crate) capture_running: bool,
    pub(crate) encoded_output: bool,
    pub(crate) closing: bool,
    pub(crate) can_choose: bool,
    pub(crate) can_cancel: bool,
    pub(crate) enabled: bool,
    pub(crate) allowed: bool,
    pub(crate) recording_ready: bool,
    pub(crate) preview_running: bool,
    pub(crate) status: String,
    pub(crate) error: String,
    pub(crate) profile: Request,
}
fn error(progress: Progress) -> Option<Error> {
    match progress {
        Progress::Retained(error) | Progress::Ended(Err(error)) => Some(error),
        _ => None,
    }
}
pub(crate) fn model(
    snapshot: &Snapshot,
    core: VideoState,
    profile: Request,
    local: Option<Error>,
) -> Model {
    let owner = snapshot.view.owner.as_ref();
    let session = owner.and_then(|o| o.session.as_ref());
    let capture = session.is_some_and(|s| s.source == Progress::Running);
    let encoded = session.is_some_and(|s| s.encoder == Progress::Running && s.stats.packets > 0);
    let phase = if owner.is_some_and(|o| matches!(o.stage, Stage::Session(Progress::Retained(_)))) {
        Phase::Retained
    } else if snapshot.ended && owner.is_none() {
        Phase::Ended
    } else if snapshot.closing
        || owner.is_some_and(|o| matches!(o.stage, Stage::Session(Progress::Closing)))
    {
        Phase::Closing
    } else {
        match owner.map(|o| o.stage) {
            Some(Stage::Queued) => Phase::Queued,
            Some(Stage::Picking) => Phase::Picking,
            Some(Stage::Session(_)) if encoded => Phase::Encoded,
            Some(Stage::Session(_)) if capture => Phase::Capture,
            Some(Stage::Session(_)) => Phase::Preparing,
            Some(Stage::Ended(_)) => Phase::Ended,
            None if snapshot.view.last.is_some() => Phase::Ended,
            None => Phase::Idle,
        }
    };
    let report = owner.or(snapshot.view.last.as_ref());
    let mut errors = Vec::new();
    if let Some(error) = local {
        errors.push(error.to_string());
    }
    if let Some(session) = report.and_then(|o| o.session.as_ref()) {
        if let Some(error) = error(session.source) {
            errors.push(format!("Quelle: {error}"));
        }
        if let Some(error) = error(session.encoder) {
            errors.push(format!("Encoder: {error}"));
        }
        if let Some(error) = session.start_error {
            errors.push(format!("Start: {error}"));
        }
    } else if let Some(Stage::Ended(Err(error))) = report.map(|o| o.stage) {
        if error != Error::Cancelled {
            errors.push(error.to_string());
        }
    }
    if !core.error.is_empty() {
        errors.push(format!("Live-Kern: {}", core.error));
    }
    let status = match phase {
        Phase::Idle => "Keine Mac-Bildschirmquelle ausgewählt.",
        Phase::Queued => "Bildschirmauswahl angefordert.",
        Phase::Picking => "Bitte Fenster oder Bildschirm auswählen.",
        Phase::Preparing => "Bildschirmfreigabe wird vorbereitet …",
        Phase::Capture => "Bildschirmquelle läuft; erste kodierte Livebilder stehen aus.",
        Phase::Encoded => "Livebilder kodiert. Empfang nicht bestätigt.",
        Phase::Closing => "Bildschirmfreigabe wird tatsächlich beendet …",
        Phase::Retained => "Bildschirmabschluss noch nicht bestätigt.",
        Phase::Ended => "Bildschirmfreigabe beendet; bei Bedarf erneut auswählen.",
    }
    .into();
    Model {
        phase,
        selected: session.is_some(),
        capture_running: capture,
        encoded_output: encoded,
        closing: snapshot.closing || matches!(phase, Phase::Closing | Phase::Retained),
        can_choose: core.enabled && !snapshot.closing,
        can_cancel: owner.is_some() || snapshot.view.queued.is_some(),
        enabled: core.enabled,
        allowed: core.allowed,
        recording_ready: false,
        preview_running: false,
        status,
        error: errors.join("\n"),
        profile,
    }
}
