use crate::{
    Store,
    file_job::Owned,
    originals::{Archive, OriginalError, Result, WebArchiveCheckStage, WebArchiveFileCheck},
};
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebArchiveCheckState {
    pub running: bool,
    pub cancelling: bool,
    pub status: String,
    pub error: String,
    pub path: Option<[String; 2]>,
    pub catalog_file: String,
    pub result: Option<WebArchiveFileCheck>,
}
impl WebArchiveCheckState {
    pub(crate) fn begin(path: [String; 2], catalog_file: String) -> Self {
        Self {
            running: true,
            status: "Archivdateien werden gegen den gewählten Beleg geprüft …".into(),
            path: Some(path),
            catalog_file,
            ..Default::default()
        }
    }
    pub(crate) fn progress(&mut self, stage: WebArchiveCheckStage) {
        if !self.running || self.cancelling {
            return;
        }
        self.status = match stage {
            WebArchiveCheckStage::CatalogRead => {
                "Beleg gelesen. Inventarfingerprint wird geprüft …"
            }
            WebArchiveCheckStage::InventoryFingerprintVerified => {
                "Inventarfingerprint stimmt überein. Gelistete Dateien werden geprüft …"
            }
            WebArchiveCheckStage::MediaFileVerified => {
                "Mediendateihashes geprüft. Weitere Dateien werden geprüft …"
            }
            WebArchiveCheckStage::MetadataFileVerified => {
                "Kopierte Metadaten geprüft. Weitere Dateien werden geprüft …"
            }
            WebArchiveCheckStage::RecheckingFiles => {
                "Alle gelisteten Dateien werden ein zweites Mal geprüft …"
            }
            WebArchiveCheckStage::CatalogRechecked => {
                "Beleg unverändert. Tatsächliches Ende der Dateiprüfung wird abgewartet …"
            }
        }
        .into();
    }
    pub(crate) fn cancel(&mut self) {
        self.cancelling = true;
        self.status = "Abbruch angefordert. Dateiprüfung wird beendet …".into();
    }
    pub(crate) fn finish(&mut self, result: Result<WebArchiveFileCheck>) {
        self.running = false;
        self.cancelling = false;
        self.result = None;
        self.error.clear();
        match result {
            Ok(result) => {
                self.status="Letzte Dateiprüfung: Gelistete Dateien stimmen mit dem gewählten Beleg überein.".into();
                self.result = Some(result);
            }
            Err(OriginalError::Cancelled) => {
                self.status =
                    "Dateiprüfung abgebrochen. Dateien bleiben unverändert erhalten.".into()
            }
            Err(error) => {
                self.status =
                    "Dateiprüfung nicht bestätigt. Vorhandene Dateien bleiben erhalten.".into();
                self.error=match error {
                OriginalError::Checksum=>"Größe oder Hash einer gelisteten Datei stimmt nicht mit dem Beleg überein.",
                OriginalError::Fingerprint=>"Inventarfingerprint mit dem unterstützten JSON-/Sortierprofil nicht bestätigt. Dateien bleiben erhalten.",
                OriginalError::Conflict=>"Beleg oder Dateien haben sich während der Prüfung geändert.",
                OriginalError::Limit=>"Beleg oder kopierte Metadaten überschreiten das unterstützte Prüfbudget.",
                OriginalError::Unsupported=>"Nur Archivbelege mit lokalen Ausgabedateien können hier geprüft werden.",
                _=>"Beleg oder gelistete Dateien konnten nicht sicher gelesen werden. Bestandsliste aktualisieren.",
            }.into();
            }
        }
    }
}
#[cfg(test)]
#[path = "web_archive_check_session_tests.rs"]
mod tests;
pub(crate) type Job = Owned<WebArchiveFileCheck>;
impl Job {
    pub(crate) fn start_web_check(
        archive: Arc<Archive>,
        profile: Arc<Store>,
        path: [String; 2],
        catalog_file: String,
        recording: Uuid,
        participant: Uuid,
        mut progress: impl FnMut(WebArchiveCheckStage) + Send + 'static,
    ) -> Result<Self> {
        if recording.is_nil() || participant.is_nil() {
            return Err(OriginalError::Invalid);
        }
        Self::spawn(archive, profile, move |archive, cancel| {
            let result =
                archive.check_web_archive_files(&path, &catalog_file, cancel, &mut progress)?;
            if result.recording_id != recording || result.participant_id != participant {
                return Err(OriginalError::Conflict);
            }
            Ok(result)
        })
    }
}
