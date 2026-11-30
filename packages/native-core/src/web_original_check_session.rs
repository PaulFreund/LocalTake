use crate::{
    Store,
    file_job::Owned,
    originals::{
        Archive, OriginalError, Result, WebArchiveOriginalCheck, WebArchiveOriginalCheckStage,
    },
};
use serde::Serialize;
use std::{path::PathBuf, sync::Arc};
use uuid::Uuid;

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebOriginalCheckState {
    pub running: bool,
    pub cancelling: bool,
    pub directory: String,
    pub status: String,
    pub error: String,
    pub result: Option<WebArchiveOriginalCheck>,
}
impl WebOriginalCheckState {
    pub(crate) fn begin(directory: &std::path::Path) -> Self {
        Self {
            running: true,
            directory: directory.to_string_lossy().into_owned(),
            status: "Web-Export wird mit den ausgewählten lokalen Originalen abgeglichen …".into(),
            ..Default::default()
        }
    }
    pub(crate) fn progress(&mut self, stage: WebArchiveOriginalCheckStage) {
        if !self.running || self.cancelling {
            return;
        }
        use WebArchiveOriginalCheckStage as S;
        self.status=match stage {
            S::ArchiveFiles(_) => "Web-Beleg, Inventarfingerprint und gelistete Ausgabedateien werden geprüft …",
            S::SourceVerified => "Inventar und vollständige bekannte Originaldateiliste stimmen überein. Rohdateihashes werden geprüft …",
            S::OriginalFileVerified => "Originaldateihash geprüft. Weitere Rohdateien werden geprüft …",
            S::RecheckingOriginals => "Alle bekannten Originaldateien werden ein zweites Mal geprüft …",
            S::RecheckingArchive => "Originaldateihashes stimmen überein. Web-Ausgaben werden erneut geprüft …",
            S::SourceRechecked => "Quellbestand erneut geprüft. Katalogbindung und tatsächliches Ende werden abgewartet …",
            S::CatalogBound => "Katalog unverändert. Tatsächliches Ende des Originalabgleichs wird abgewartet …",
        }.into();
    }
    pub(crate) fn cancel(&mut self) {
        self.cancelling = true;
        self.status =
            "Abbruch angefordert. Tatsächliches Ende des Originalabgleichs wird abgewartet …"
                .into();
    }
    pub(crate) fn finish(&mut self, result: Result<WebArchiveOriginalCheck>) {
        self.running = false;
        self.cancelling = false;
        self.result = None;
        self.error.clear();
        match result {
            Ok(result) => {
                self.status="Letzter Originalabgleich: Gewählter Quellbestand und bekannte Originaldateihashes stimmen mit dem Web-Beleg überein.".into();
                self.result = Some(result);
            }
            Err(OriginalError::Cancelled) => {
                self.status="Originalabgleich abgebrochen. Vorhandene Originale und Web-Dateien bleiben erhalten.".into();
            }
            Err(error) => {
                self.status="Originalabgleich nicht bestätigt. Vorhandene Originale und Web-Dateien bleiben erhalten.".into();
                self.error=match error {
                    OriginalError::Checksum=>"Größe oder Hash einer Original- oder Web-Datei stimmt nicht mit dem Beleg überein.",
                    OriginalError::Fingerprint=>"Web-Inventarfingerprint mit dem unterstützten Profil nicht bestätigt.",
                    OriginalError::Conflict=>"Quellinventar, Originaldateiliste oder Dateien stimmen nicht überein oder wurden während der Prüfung geändert.",
                    OriginalError::Busy=>"Quellbestand oder Web-Archiv ist noch anderweitig geöffnet. Auftrag nach tatsächlichem Ende erneut starten.",
                    OriginalError::Limit=>"Bestand oder Metadaten überschreiten das unterstützte Prüfbudget.",
                    OriginalError::Unsupported=>"Bekannte Zusatzdaten sind leer, ungültig oder außerhalb des Inline-Prüfbudgets.",
                    OriginalError::Empty=>"Keine bestätigten Originalmedien für diesen Bestand vorhanden.",
                    _=>"Gewählten Quellbestand und Web-Pfad im Zielordner prüfen und die Bestandsliste gegebenenfalls aktualisieren.",
                }.into();
            }
        }
    }
}
pub(crate) type Job = Owned<WebArchiveOriginalCheck>;
impl Job {
    pub(crate) fn start_web_original_check(
        archive: Arc<Archive>,
        profile: Arc<Store>,
        recording: Uuid,
        participant: Uuid,
        destination: PathBuf,
        path: [String; 2],
        progress: impl FnMut(WebArchiveOriginalCheckStage) + Send + 'static,
    ) -> Result<Self> {
        if recording.is_nil() || participant.is_nil() || !destination.is_absolute() {
            return Err(OriginalError::Invalid);
        }
        Self::spawn(archive, profile, move |archive, cancel| {
            archive.check_web_archive_originals_at(
                recording,
                participant,
                &destination,
                &path,
                cancel,
                progress,
            )
        })
    }
}
#[cfg(test)]
#[path = "web_original_check_session_tests.rs"]
mod tests;
