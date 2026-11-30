//! One owned offline export. Keep the profile and archive until actual I/O end;
//! cancelling a wait neither aborts the thread nor starts another operation.
use crate::{
    Store,
    originals::{
        Archive, AudioExport, ExportStage, OriginalError, OriginalImport, OriginalImportStage,
        PartialOriginalImport, RecordingExport, RecordingExportStage, Result, SessionExport,
        SessionExportStage, SessionExportStatus, VideoExport, WebArchivePublication,
        WebArchivePublishStage, web_archive_path,
    },
};
use serde::Serialize;
#[cfg(test)]
use std::sync::atomic::AtomicBool;
use std::{path::PathBuf, sync::Arc};
#[cfg(test)]
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportKind {
    #[default]
    Audio,
    Video,
    Recording,
    Session,
    WebArchive,
    OriginalsImport,
    PartialOriginalsImport,
}
impl ExportKind {
    fn is_import(self) -> bool {
        matches!(self, Self::OriginalsImport | Self::PartialOriginalsImport)
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Audio => "Audioexport",
            Self::Video => "Videoexport",
            Self::Recording => "Aufnahmeexport",
            Self::Session => "Sitzungsexport",
            Self::WebArchive => "Webarchivexport",
            Self::OriginalsImport => "Originalübernahme",
            Self::PartialOriginalsImport => "Teilübernahme",
        }
    }
    fn files(self) -> &'static str {
        match self {
            Self::Audio => "WAV-Datei(en)",
            Self::Video => "MP4-Datei(en)",
            Self::Recording | Self::Session | Self::WebArchive => "Mediendatei(en)",
            Self::OriginalsImport => "Originaldatei(en)",
            Self::PartialOriginalsImport => "bestätigte Rohdatei(en)",
        }
    }
    fn omitted(self) -> Option<&'static str> {
        match self {
            Self::Audio => Some("Video-/Bildschirmspur(en)"),
            Self::Video => Some("Audiospur(en)"),
            Self::Recording
            | Self::Session
            | Self::WebArchive
            | Self::OriginalsImport
            | Self::PartialOriginalsImport => None,
        }
    }
}

/// The combined API emits its final commit only after media AND metadata.
/// Child timelines never become a combined completion notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    SourceVerified,
    OutputSynced,
    OutputPublished,
    MetadataSynced,
    MetadataPublished,
    RosterSynced,
    RosterPublished,
    ParticipantPublished,
    ManifestSynced,
    ManifestPublished,
    WebCatalogSynced,
    WebCatalogPublished,
    OriginalFileSynced,
    OriginalFilePublished,
    ImportRechecking,
    ImportDestinationVerified,
    ImportReceiptSynced,
    ImportReceiptPublished,
}
impl From<OriginalImportStage> for Progress {
    fn from(stage: OriginalImportStage) -> Self {
        match stage {
            OriginalImportStage::SourceVerified => Self::SourceVerified,
            OriginalImportStage::FileSynced => Self::OriginalFileSynced,
            OriginalImportStage::FilePublished => Self::OriginalFilePublished,
            OriginalImportStage::RecheckingSource => Self::ImportRechecking,
            OriginalImportStage::DestinationVerified => Self::ImportDestinationVerified,
            OriginalImportStage::ReceiptSynced => Self::ImportReceiptSynced,
            OriginalImportStage::ReceiptPublished => Self::ImportReceiptPublished,
        }
    }
}
impl From<ExportStage> for Progress {
    fn from(stage: ExportStage) -> Self {
        match stage {
            ExportStage::SourceVerified => Self::SourceVerified,
            ExportStage::OutputSynced => Self::OutputSynced,
            ExportStage::OutputPublished => Self::OutputPublished,
            ExportStage::TimelineSynced => Self::ManifestSynced,
            ExportStage::TimelinePublished => Self::ManifestPublished,
        }
    }
}
impl From<RecordingExportStage> for Progress {
    fn from(stage: RecordingExportStage) -> Self {
        match stage {
            RecordingExportStage::SourceVerified => Self::SourceVerified,
            RecordingExportStage::MediaSynced => Self::OutputSynced,
            RecordingExportStage::MediaPublished => Self::OutputPublished,
            RecordingExportStage::MetadataSynced => Self::MetadataSynced,
            RecordingExportStage::MetadataPublished => Self::MetadataPublished,
            RecordingExportStage::ManifestSynced => Self::ManifestSynced,
            RecordingExportStage::ManifestPublished => Self::ManifestPublished,
        }
    }
}
impl From<SessionExportStage> for Progress {
    fn from(stage: SessionExportStage) -> Self {
        match stage {
            SessionExportStage::SourceVerified => Self::SourceVerified,
            SessionExportStage::RosterSynced => Self::RosterSynced,
            SessionExportStage::RosterPublished => Self::RosterPublished,
            SessionExportStage::MediaSynced => Self::OutputSynced,
            SessionExportStage::MediaPublished => Self::OutputPublished,
            SessionExportStage::MetadataSynced => Self::MetadataSynced,
            SessionExportStage::MetadataPublished => Self::MetadataPublished,
            SessionExportStage::ParticipantPublished => Self::ParticipantPublished,
            SessionExportStage::ManifestSynced => Self::ManifestSynced,
            SessionExportStage::ManifestPublished => Self::ManifestPublished,
        }
    }
}
impl From<WebArchivePublishStage> for Progress {
    fn from(stage: WebArchivePublishStage) -> Self {
        match stage {
            WebArchivePublishStage::NativeExported => Self::SourceVerified,
            WebArchivePublishStage::MediaPublished => Self::OutputPublished,
            WebArchivePublishStage::MetadataPublished => Self::MetadataPublished,
            WebArchivePublishStage::CatalogSynced => Self::WebCatalogSynced,
            WebArchivePublishStage::CatalogPublished => Self::WebCatalogPublished,
        }
    }
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportState {
    pub kind: ExportKind,
    pub running: bool,
    pub cancelling: bool,
    pub recording_id: Option<Uuid>,
    pub participant_id: Option<Uuid>,
    pub destination: String,
    pub output_directory: String,
    pub outputs_published: usize,
    pub status: String,
    pub detail: String,
    pub error: String,
}
#[derive(Clone, Debug)]
pub(crate) struct Summary {
    pub kind: ExportKind,
    pub directory: PathBuf,
    pub outputs: usize,
    pub bytes: u64,
    pub complete: bool,
    pub issues: usize,
    pub omitted: usize,
    pub metadata_files: usize,
    pub invalid_metadata: usize,
    pub scope_detail: Option<String>,
}
impl From<AudioExport> for Summary {
    fn from(value: AudioExport) -> Self {
        let t = value.timeline;
        Self {
            kind: ExportKind::Audio,
            directory: value.directory,
            outputs: t.outputs.len(),
            // Inventory and RIFF budgets bound the sum well below u64::MAX.
            bytes: t.outputs.iter().map(|o| o.bytes).sum(),
            complete: t.source_complete && t.coverage_verified,
            issues: t.issues.len() + t.warnings.len() + t.uncommitted.len(),
            omitted: t.omitted_tracks.len(),
            metadata_files: 0,
            invalid_metadata: 0,
            scope_detail: None,
        }
    }
}
impl From<VideoExport> for Summary {
    fn from(value: VideoExport) -> Self {
        let t = value.timeline;
        Self {
            kind: ExportKind::Video,
            directory: value.directory,
            outputs: t.outputs.len(),
            bytes: t.outputs.iter().map(|o| o.bytes).sum(),
            complete: t.source_complete && t.coverage_verified,
            issues: t.issues.len() + t.warnings.len() + t.uncommitted.len(),
            omitted: t.omitted_tracks.len(),
            metadata_files: 0,
            invalid_metadata: 0,
            scope_detail: None,
        }
    }
}
impl From<RecordingExport> for Summary {
    fn from(value: RecordingExport) -> Self {
        let m = value.manifest;
        Self {
            kind: ExportKind::Recording,
            directory: value.directory,
            outputs: m.media.len(),
            bytes: m.media.iter().map(|o| o.bytes).sum(),
            complete: m.source_complete,
            issues: m.report.issues.len() + m.report.warnings.len() + m.report.uncommitted.len(),
            omitted: 0,
            metadata_files: m.metadata.len(),
            invalid_metadata: m.metadata.iter().filter(|m| !m.valid).count(),
            scope_detail: None,
        }
    }
}
impl From<SessionExport> for Summary {
    fn from(value: SessionExport) -> Self {
        let m = value.manifest;
        let count = |status| m.participants.iter().filter(|p| p.status == status).count();
        let mut scope = format!(
            "Sitzungsroster übernommen. {} erwartet: {} fehlend, {} ohne Medien, {} partiell, {} vollständig. Zusätzliche Teilnehmer, nicht exportiert: {}.",
            m.participants.len(),
            count(SessionExportStatus::Missing),
            count(SessionExportStatus::Empty),
            count(SessionExportStatus::Partial),
            count(SessionExportStatus::Complete),
            m.additional_participants.len(),
        );
        for p in &m.participants {
            scope.push_str(&format!(
                "\n{} · {}: {}",
                p.name,
                p.id,
                match p.status {
                    SessionExportStatus::Missing => "fehlt",
                    SessionExportStatus::Empty => "ohne bestätigte Medien",
                    SessionExportStatus::Partial => "Teilbestand",
                    SessionExportStatus::Complete => "vollständige Quelle",
                }
            ));
        }
        if !m.additional_participants.is_empty() {
            scope.push_str("\nZusätzliche, nicht exportierte Teilnehmer:");
            for id in &m.additional_participants {
                scope.push_str(&format!("\n{id}"));
            }
        }
        if let Some(e) = &m.clock_evidence {
            scope.push_str(&format!("\nClock-Schätzungen: {} zugeordnete / {} nicht zugeordnete Segmente, {} getrennte Zeitbasen. Keine automatische Ausrichtung/Driftkorrektur; Messfrische und Eingangslatenz ungeprüft.",e.mapped_segments,e.unmapped_segments,e.domains.len()));
        }
        // Reduce the bounded manifest on the actual file thread. No child
        // reports or full media inventories enter the UI snapshot.
        Self {
            kind: ExportKind::Session,
            directory: value.directory,
            outputs: m.participants.iter().map(|p| p.media_files).sum(),
            bytes: m.participants.iter().map(|p| p.media_bytes).sum(),
            complete: m.source_complete,
            issues: 0,
            omitted: m.additional_participants.len(),
            metadata_files: m.participants.iter().map(|p| p.metadata_files).sum(),
            invalid_metadata: m.participants.iter().map(|p| p.invalid_metadata).sum(),
            scope_detail: Some(scope),
        }
    }
}
impl From<WebArchivePublication> for Summary {
    fn from(value: WebArchivePublication) -> Self {
        let c = value.check;
        Self {
            kind: ExportKind::WebArchive,
            directory: value.directory,
            outputs: c.media_files,
            bytes: c.media_bytes,
            complete: value.source_complete,
            issues: 0,
            omitted: 0,
            metadata_files: c.metadata_files,
            invalid_metadata: 0,
            scope_detail: Some(format!(
                "Inventarfingerprint und gelistete Ausgabedateien geprüft.\nAufnahme: {}\nTeilnehmer: {}\nBeleg: {}/{}/metadata/{}\nInventarfingerprint: {}\nBeleg-SHA256: {}\nNative Zwischenkopie: {}\nKeine bestätigte Medienabdeckung, Zustellung oder Originalfreigabe.",
                c.recording_id,
                c.participant_id,
                c.path[0],
                c.path[1],
                c.catalog_file,
                c.declared_inventory_fingerprint,
                c.catalog_sha256,
                value.native_directory.display()
            )),
        }
    }
}
impl From<OriginalImport> for Summary {
    fn from(value: OriginalImport) -> Self {
        let directory = value
            .receipt
            .ancestors()
            .nth(3)
            .expect("import receipt is inside participant metadata/imports")
            .to_path_buf();
        Self {
            kind: ExportKind::OriginalsImport,
            directory,
            outputs: value.original_files,
            bytes: value.original_bytes,
            complete: value.source_complete && value.destination_complete,
            issues: 0,
            omitted: 0,
            metadata_files: value.metadata_files,
            invalid_metadata: 0,
            scope_detail: Some(format!(
                "Vollständige Rohoriginale eines Teilnehmers übernommen.\nAufnahme: {}\nTeilnehmer: {}\n{} Dateien neu kopiert, {} vorhandene Dateien erneut geprüft. {} Medien, {} Metadaten.\nQuelle und Ziel in dieser Prüfung vollständig bestätigt.\nQuellfingerprint: {}\nImportmanifest-SHA256: {}\nImportbeleg: {}\nBeleg-SHA256: {}\nDie Quelle bleibt erhalten. Keine Netzwerkquittung, bestätigte Sitzungsmitgliedschaft oder Originalfreigabe.",
                value.recording_id,
                value.participant_id,
                value.copied_files,
                value.reused_files,
                value.media_files,
                value.metadata_files,
                value.source_fingerprint,
                value.manifest_sha256,
                value.receipt.display(),
                value.receipt_sha256
            )),
        }
    }
}
impl From<PartialOriginalImport> for Summary {
    fn from(value: PartialOriginalImport) -> Self {
        let i = value.originals;
        let directory = i
            .receipt
            .ancestors()
            .nth(3)
            .expect("partial import receipt is inside participant metadata/partial-imports")
            .to_path_buf();
        let mut detail = format!(
            "Bestätigter Ausschnitt eines Teilbestands übernommen.\nAufnahme: {}\nTeilnehmer: {}\n{} Dateien neu kopiert, {} vorhandene Dateien erneut geprüft. {} Medien, {} Metadaten.\nQuelle und Ziel bleiben Teilbestände. Kein Aufnahmeabschluss übernommen. Unbestätigte Reste bleiben in der Quelle.\nQuellfingerprint: {}\nZielfingerprint: {}\nTeilmanifest-SHA256: {}\nTeilbeleg: {}\nBeleg-SHA256: {}\nDie Quelle bleibt erhalten. Keine Netzwerkquittung, bestätigte Sitzungsmitgliedschaft oder Originalfreigabe.",
            i.recording_id,
            i.participant_id,
            i.copied_files,
            i.reused_files,
            i.media_files,
            i.metadata_files,
            i.source_fingerprint,
            value.destination_fingerprint,
            i.manifest_sha256,
            i.receipt.display(),
            i.receipt_sha256
        );
        for (label, notes) in [
            ("Quellhinweise", &value.source_issues),
            ("Quellreste laut Prüfung", &value.source_uncommitted),
            ("Quellwarnungen", &value.source_warnings),
            ("Zielhinweise", &value.destination_issues),
            ("Zielreste laut Prüfung", &value.destination_uncommitted),
            ("Zielwarnungen", &value.destination_warnings),
        ] {
            detail.push_str(&format!("\n{label}: {}", notes.len()));
            for note in notes {
                detail.push_str(&format!("\n{note}"));
            }
        }
        Self {
            kind: ExportKind::PartialOriginalsImport,
            directory,
            outputs: i.original_files,
            bytes: i.original_bytes,
            complete: false,
            issues: value.source_issues.len() + value.destination_issues.len(),
            omitted: 0,
            metadata_files: i.metadata_files,
            invalid_metadata: 0,
            scope_detail: Some(detail),
        }
    }
}
impl ExportState {
    pub(crate) fn begin(
        kind: ExportKind,
        recording: Uuid,
        participant: Option<Uuid>,
        destination: &std::path::Path,
    ) -> Self {
        Self {
            kind,
            running: true,
            recording_id: Some(recording),
            participant_id: participant,
            destination: destination.to_string_lossy().into_owned(),
            status: format!("{}: Originale werden geprüft …", kind.label()),
            ..Self::default()
        }
    }
    pub(crate) fn progress(&mut self, stage: Progress) {
        if !self.running {
            return;
        }
        if matches!(
            stage,
            Progress::OutputPublished | Progress::OriginalFilePublished
        ) {
            self.outputs_published += 1;
        }
        if self.cancelling {
            return;
        }
        self.status = format!(
            "{}: {}",
            self.kind.label(),
            match stage {
                Progress::SourceVerified => "Originale geprüft. Dateien werden geschrieben …",
                Progress::OutputSynced => "Mediendatei geschrieben. Ausgabe wird geprüft …",
                Progress::OutputPublished => "Ausgabe geprüft. Weitere Spuren werden bearbeitet …",
                Progress::MetadataSynced => "Originalmetadaten geschrieben. Kopie wird geprüft …",
                Progress::MetadataPublished =>
                    "Metadatenkopie geprüft. Weitere Dateien werden bearbeitet …",
                Progress::RosterSynced => "Sitzungsroster geschrieben. Kopie wird geprüft …",
                Progress::RosterPublished =>
                    "Sitzungsroster geprüft. Teilnehmer werden bearbeitet …",
                Progress::ParticipantPublished =>
                    "Teilnehmerpaket geprüft. Sitzung wird weiter bearbeitet …",
                Progress::ManifestSynced => "Ausgaben geprüft. Exportabschluss wird gespeichert …",
                Progress::ManifestPublished => {
                    "Exportabschluss gespeichert. Dateiauftrag wird beendet …"
                }
                Progress::WebCatalogSynced =>
                    "Webbeleg geschrieben. Ausgaben und Originale werden erneut geprüft …",
                Progress::WebCatalogPublished =>
                    "Webbeleg gespeichert. Abschließende Dateiprüfung wird abgewartet …",
                Progress::OriginalFileSynced => "Originalkopie geschrieben. Datei wird geprüft …",
                Progress::OriginalFilePublished =>
                    "Originaldatei geprüft. Weitere Dateien werden übernommen …",
                Progress::ImportRechecking =>
                    "Kopien geschrieben. Quelle und Ziel werden erneut geprüft …",
                Progress::ImportDestinationVerified =>
                    "Zielbestand geprüft. Importbeleg wird vorbereitet …",
                Progress::ImportReceiptSynced =>
                    "Importbeleg geschrieben. Quelle und Ziel werden nochmals geprüft …",
                Progress::ImportReceiptPublished =>
                    "Importbeleg gespeichert. Tatsächliches Dateiende wird abgewartet …",
            }
        );
    }
    pub(crate) fn cancel(&mut self) {
        self.cancelling = true;
        self.status = "Abbruch angefordert. Laufende Dateiarbeit wird beendet …".into();
    }
    pub(crate) fn finish(&mut self, result: Result<Summary>) {
        self.running = false;
        self.cancelling = false;
        self.output_directory.clear();
        self.detail.clear();
        self.error.clear();
        match result {
            Ok(s) => {
                self.kind = s.kind;
                self.output_directory = s.directory.to_string_lossy().into_owned();
                self.outputs_published = s.outputs;
                self.status = format!(
                    "{} bestätigt: {} {}, {} {}.",
                    s.kind.label(),
                    s.outputs,
                    s.kind.files(),
                    s.bytes,
                    if s.kind.is_import() {
                        "Originalbytes"
                    } else {
                        "Medienbytes"
                    }
                );
                let coverage = if s.complete {
                    "vollständig bestätigt"
                } else {
                    "als Teilbestand ausgewiesen"
                };
                self.detail = if s.kind.is_import() {
                    s.scope_detail.unwrap_or_default()
                } else if s.kind == ExportKind::WebArchive {
                    format!(
                        "Ein Teilnehmerbestand; Sitzungszugehörigkeit nicht bestätigt. Quellbestand {coverage}. {} Metadatendatei(en) kopiert.\n{}\nOriginale und native Zwischenkopie bleiben erhalten. Geänderte Snapshots am gleichen Ziel werden nicht ersetzt.",
                        s.metadata_files,
                        s.scope_detail.as_deref().unwrap_or_default()
                    )
                } else if let Some(session) = &s.scope_detail {
                    format!(
                        "{session}\nQuellbestand {coverage}. {} Teilnehmermetadatendatei(en) kopiert, davon {} ungültig und als Fehlernachweis erhalten. Keine gemeinsame Schnitt-Timeline oder Originalfreigabe; Originale bleiben erhalten.",
                        s.metadata_files, s.invalid_metadata
                    )
                } else if let Some(omitted) = s.kind.omitted() {
                    format!(
                        "Quellbestand {coverage}. {} Hinweise oder ungesicherte Reste; {} {omitted} ausgelassen. Zusatzdaten sind nicht exportiert. Originale bleiben erhalten.",
                        s.issues, s.omitted
                    )
                } else {
                    format!(
                        "Ein Teilnehmerbestand; Sitzungszugehörigkeit nicht bestätigt. Quellbestand {coverage}. {} Hinweise oder ungesicherte Reste. {} bekannte Originalmetadatendatei(en) kopiert, davon {} ungültig und als Fehlernachweis erhalten. Unfertige Medien und beliebige Zusatzdateien sind nicht enthalten. Keine Originalfreigabe; Originale bleiben erhalten.",
                        s.issues, s.metadata_files, s.invalid_metadata
                    )
                };
            }
            Err(OriginalError::Cancelled) => {
                self.status = format!(
                    "{} abgebrochen. Gesicherte Dateien bleiben erhalten.",
                    self.kind.label()
                );
                self.detail =
                    "Eine Wiederholung prüft bereits geschriebene Ausgaben erneut.".into();
            }
            Err(e) => {
                self.status = format!(
                    "{} nicht bestätigt. Vorhandene Dateien bleiben erhalten.",
                    self.kind.label()
                );
                self.error = match e {
                    OriginalError::Busy if self.kind.is_import() => "Quell- oder Zielablage wird bereits verwendet. Erst nach dem tatsächlichen Ende erneut übernehmen.".into(),
                    OriginalError::Conflict if self.kind.is_import() => "Importkonflikt: Vorhandene Zieldatei, Importbeleg oder Quellbestand stimmt nicht überein. Dateien bleiben erhalten.".into(),
                    OriginalError::Checksum if self.kind.is_import() => "Importkonflikt: Größe oder Hash einer Quell- oder Zieldatei stimmt nicht mit dem Beleg überein. Dateien bleiben erhalten.".into(),
                    OriginalError::Invalid if self.kind == ExportKind::PartialOriginalsImport => "Teilübernahme braucht einen unvollständigen Bestand mit bestätigten Segmenten und gültigen bekannten Metadaten sowie einen getrennten vorhandenen Zielordner. Vollständige Bestände mit Originalübernahme kopieren.".into(),
                    OriginalError::Invalid if self.kind == ExportKind::OriginalsImport => "Vorhandene, getrennte Quell- und Zielablagen und gewählte Aufnahme-/Teilnehmer-ID prüfen. Die Ordner dürfen nicht ineinander liegen.".into(),
                    OriginalError::Busy => "Aufnahme oder gleicher Export wird bereits verwendet.".into(),
                    OriginalError::Conflict => "Exportkonflikt: Eine vorhandene Datei oder der Quellbestand stimmt nicht mehr überein.".into(),
                    OriginalError::Empty if self.kind == ExportKind::Session => "Für diese Sitzung ist kein gültiges gespeichertes Sitzungsroster vorhanden. Bestandsliste aktualisieren.".into(),
                    OriginalError::Empty if self.kind == ExportKind::PartialOriginalsImport => "In diesem Teilbestand wurden keine bestätigten Mediensegmente gefunden. Vorhandene Dateien bleiben erhalten.".into(),
                    OriginalError::Empty => format!("In diesem Bestand wurden keine exportierbaren {}segmente gefunden.", match self.kind { ExportKind::Audio => "Audio", ExportKind::Video => "Video-/Bildschirm", ExportKind::Recording | ExportKind::Session | ExportKind::WebArchive | ExportKind::OriginalsImport | ExportKind::PartialOriginalsImport => "Medien" }),
                    OriginalError::Unsupported if self.kind == ExportKind::WebArchive => "Webarchiv nicht unterstützt: Medienformat oder bekannte Zusatzmetadaten liegen außerhalb des Prüfumfangs. Native Kopien und Originale bleiben erhalten.".into(),
                    OriginalError::Unsupported => "Dieses Videoformat wird noch nicht unterstützt. Der erste Videoexport unterstützt flache AVC-MP4s ohne Bildumsortierung; Details stehen in der nativen Dokumentation.".into(),
                    _ => e.to_string(),
                };
            }
        }
    }
}

pub(crate) type Job = crate::file_job::Owned<Summary>;
impl Job {
    pub(crate) fn start(
        kind: ExportKind,
        archive: Arc<Archive>,
        profile: Arc<Store>,
        recording: Uuid,
        participant: Option<Uuid>,
        destination: PathBuf,
        mut progress: impl FnMut(Progress) + Send + 'static,
    ) -> Result<Self> {
        if recording.is_nil()
            || participant.is_some_and(|id| id.is_nil())
            || (kind == ExportKind::Session) != participant.is_none()
        {
            return Err(OriginalError::Invalid);
        }
        Self::spawn(archive, profile, move |archive, stopped| match kind {
            ExportKind::Audio => archive
                .export_audio(
                    recording,
                    participant.ok_or(OriginalError::Invalid)?,
                    &destination,
                    stopped,
                    |s| progress(s.into()),
                )
                .map(Summary::from),
            ExportKind::Video => archive
                .export_video(
                    recording,
                    participant.ok_or(OriginalError::Invalid)?,
                    &destination,
                    stopped,
                    |s| progress(s.into()),
                )
                .map(Summary::from),
            ExportKind::Recording => archive
                .export_recording(
                    recording,
                    participant.ok_or(OriginalError::Invalid)?,
                    &destination,
                    stopped,
                    |s| progress(s.into()),
                )
                .map(Summary::from),
            ExportKind::Session => archive
                .export_session(recording, &destination, stopped, |s| progress(s.into()))
                .map(Summary::from),
            ExportKind::WebArchive => {
                let participant = participant.ok_or(OriginalError::Invalid)?;
                let r = archive
                    .catalog()?
                    .into_iter()
                    .find(|e| e.recording_id == recording && e.participant_id == participant)
                    .and_then(|e| e.recording)
                    .ok_or(OriginalError::Invalid)?;
                let path = web_archive_path(&r)?;
                archive
                    .export_web_archive(recording, participant, &destination, &path, stopped, |s| {
                        progress(s.into())
                    })
                    .map(Summary::from)
            }
            ExportKind::OriginalsImport => archive
                .import_originals_into(
                    recording,
                    participant.ok_or(OriginalError::Invalid)?,
                    &destination,
                    stopped,
                    |s| progress(s.into()),
                )
                .map(Summary::from),
            ExportKind::PartialOriginalsImport => archive
                .import_partial_originals_into(
                    recording,
                    participant.ok_or(OriginalError::Invalid)?,
                    &destination,
                    stopped,
                    |s| progress(s.into()),
                )
                .map(Summary::from),
        })
    }
}

#[cfg(test)]
#[path = "original_import_ui_worker_tests.rs"]
mod original_import_ui_tests;
#[cfg(test)]
#[path = "partial_import_ui_worker_tests.rs"]
mod partial_import_ui_tests;
#[cfg(test)]
#[path = "export_session_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "web_publication_ui_worker_tests.rs"]
mod web_publication_ui_tests;
