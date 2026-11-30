//! One explicit offline repair in the shared, joined file owner. A segment
//! receipt confirms bytes; recording completeness still comes from scan().
use crate::{
    Store,
    file_job::Owned,
    originals::{Archive, OriginalError, Recovered, RecoveryStage, Result},
};
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginalRepairResult {
    pub recording_id: Uuid,
    pub participant_id: Uuid,
    pub repaired_segments: usize,
    pub verified_segments: usize,
    pub uncommitted_files: usize,
    pub repair_issues: usize,
    pub source_issues: usize,
    pub source_warnings: usize,
    pub source_complete: bool,
    pub coverage_verified: bool,
    // Snapshot size stays bounded even for a long recording or many leftovers.
    pub notes: Vec<String>,
}
impl From<Recovered> for OriginalRepairResult {
    fn from(value: Recovered) -> Self {
        let r = value.report;
        let notes = value
            .recovery
            .issues
            .iter()
            .chain(&r.issues)
            .chain(&r.warnings)
            .take(12)
            .map(|s| s.chars().take(512).collect())
            .collect();
        Self {
            recording_id: r.recording.recording_id,
            participant_id: r.recording.participant_id,
            repaired_segments: value.recovery.repaired,
            verified_segments: r.segments.len(),
            uncommitted_files: r.uncommitted.len(),
            repair_issues: value.recovery.issues.len(),
            source_issues: r.issues.len(),
            source_warnings: r.warnings.len(),
            source_complete: r.complete,
            coverage_verified: r.coverage_verified,
            notes,
        }
    }
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginalRepairState {
    pub running: bool,
    pub cancelling: bool,
    pub recording_id: Option<Uuid>,
    pub participant_id: Option<Uuid>,
    pub status: String,
    pub detail: String,
    pub error: String,
    pub result: Option<OriginalRepairResult>,
}
impl OriginalRepairState {
    pub(crate) fn begin(recording_id: Uuid, participant_id: Uuid) -> Self {
        Self {
            running: true,
            recording_id: Some(recording_id),
            participant_id: Some(participant_id),
            status: "Gesicherte Segmente werden geprüft und wiederhergestellt …".into(),
            ..Default::default()
        }
    }
    pub(crate) fn progress(&mut self, stage: RecoveryStage) {
        if !self.running || self.cancelling {
            return;
        }
        self.status = match stage {
            RecoveryStage::InventoryScanned => {
                "Bestand gelesen. Finalisierte Schreibreste werden geprüft …"
            }
            RecoveryStage::ReceiptRecovered => {
                "Segmentbeleg wiederhergestellt. Weitere Dateien werden geprüft …"
            }
            RecoveryStage::CandidateChecked => {
                "Schreibrest bearbeitet. Weitere Dateien werden geprüft …"
            }
            RecoveryStage::SourceRechecked => {
                "Bestand erneut geprüft. Tatsächliches Ende der Dateiarbeit wird abgewartet …"
            }
        }
        .into();
    }
    pub(crate) fn cancel(&mut self) {
        self.cancelling = true;
        self.status =
            "Abbruch angefordert. Tatsächliches Ende der Dateiarbeit wird abgewartet …".into();
    }
    pub(crate) fn finish(&mut self, result: Result<OriginalRepairResult>) {
        self.running = false;
        self.cancelling = false;
        self.result = None;
        self.detail.clear();
        self.error.clear();
        match result {
            Ok(r) => {
                self.status = if r.source_complete && r.coverage_verified {
                    "Letzte Prüfung: Quellbestand samt vorhandenem Aufnahmeabschluss bestätigt."
                } else {
                    "Letzte Prüfung: Teilbestand. Aufnahmeabschluss oder gesicherte Daten fehlen."
                }
                .into();
                self.detail = format!(
                    "Aufnahme: {}\nTeilnehmer: {}\n{} Segmentbelege wiederhergestellt; {} verifizierte Segmente.\n{} unbestätigte Reste, {} Reparaturhinweise, {} Quellhinweise, {} Warnungen.\nKonfliktdateien und unbestätigte Reste bleiben erhalten. Kein neuer Aufnahmeabschluss, Transferbeleg oder Löschfreigabe erzeugt.",
                    r.recording_id,
                    r.participant_id,
                    r.repaired_segments,
                    r.verified_segments,
                    r.uncommitted_files,
                    r.repair_issues,
                    r.source_issues,
                    r.source_warnings
                );
                for note in &r.notes {
                    self.detail.push_str(&format!("\n{note}"));
                }
                self.result = Some(r);
            }
            Err(OriginalError::Cancelled) => {
                self.status = "Wiederherstellung abgebrochen. Bereits gesicherte Reparaturen bleiben bestehen.".into();
                self.detail = "Bestand erneut prüfen. Vorhandene Originale und unbestätigte Reste bleiben erhalten.".into();
            }
            Err(e) => {
                self.status =
                    "Wiederherstellung nicht bestätigt. Vorhandene Dateien bleiben erhalten."
                        .into();
                self.error = match e {
                    OriginalError::Busy => "Der ausgewählte Bestand wird noch verwendet. Tatsächliches Ende der Aufnahme oder Dateiarbeit abwarten.",
                    OriginalError::Invalid => "Einen lesbaren Originalbestand mit gültiger Aufnahme- und Teilnehmer-ID auswählen.",
                    _ => "Bestand konnte nicht abschließend geprüft werden. Bereits gesicherte Reparaturen bleiben bestehen; Bestandsliste aktualisieren und erneut prüfen.",
                }.into();
            }
        }
    }
}
pub(crate) type Job = Owned<OriginalRepairResult>;
impl Job {
    pub(crate) fn start_original_repair(
        archive: Arc<Archive>,
        profile: Arc<Store>,
        recording: Uuid,
        participant: Uuid,
        progress: impl FnMut(RecoveryStage) + Send + 'static,
    ) -> Result<Self> {
        if recording.is_nil() || participant.is_nil() {
            return Err(OriginalError::Invalid);
        }
        Self::spawn(archive, profile, move |archive, cancel| {
            archive
                .recover_checked(recording, participant, cancel, progress)
                .map(OriginalRepairResult::from)
        })
    }
}

#[cfg(test)]
#[path = "original_repair_session_tests.rs"]
mod tests;
