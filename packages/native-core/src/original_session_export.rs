//! A roster-bound snapshot of expected participants. It is not a synchronized
//! edit, a transfer acknowledgement or permission to remove any original.
use super::export_io as output;
use super::*;
use OriginalError as Error;
use std::{collections::BTreeSet, sync::atomic::AtomicBool};
#[path = "original_session_clock_evidence.rs"]
mod clock_evidence;
pub use clock_evidence::{
    ClockDomain, ClockEstimate, ClockEvidenceIssue, ClockEvidencePolicy, ClockObservationRef,
    LocalInterval, SegmentClockEvidence, SessionClockEvidence,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionExportStage {
    SourceVerified,
    RosterSynced,
    RosterPublished,
    MediaSynced,
    MediaPublished,
    MetadataSynced,
    MetadataPublished,
    ParticipantPublished,
    ManifestSynced,
    ManifestPublished,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionExportStatus {
    Missing,
    Empty,
    Partial,
    Complete,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionExportParticipant {
    pub id: Uuid,
    pub name: String,
    pub role: String,
    pub status: SessionExportStatus,
    pub package: Option<ExportFile>,
    pub media_files: usize,
    pub media_bytes: u64,
    pub metadata_files: usize,
    pub invalid_metadata: usize,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionExportManifest {
    pub format_version: u8,
    pub scope: String,
    pub fingerprint: String,
    pub recording_id: Uuid,
    pub roster: ExportFile,
    pub participants: Vec<SessionExportParticipant>,
    pub additional_participants: Vec<Uuid>,
    pub source_complete: bool,
    pub roster_verified: bool,
    pub timeline_aligned: bool,
    pub uncommitted_copied: bool,
    pub retirement_allowed: bool,
    pub membership_policy: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock_evidence: Option<SessionClockEvidence>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionExport {
    pub directory: PathBuf,
    pub manifest: SessionExportManifest,
}
fn read_roster(a: &Archive, id: Uuid) -> Result<(SessionManifest, Vec<u8>)> {
    // Read one bounded byte snapshot; parse and fingerprint those same bytes.
    let base = a.directory(&["local".into(), id.to_string()], false)?;
    let path = base.join("session.json");
    ordinary(&path, false)?;
    let mut bytes = Vec::new();
    io(io(File::open(path))?
        .take((MAX_JSON + 1) as u64)
        .read_to_end(&mut bytes))?;
    if bytes.len() > MAX_JSON {
        return Err(Error::Limit);
    }
    let manifest: SessionManifest = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
    manifest.validate()?;
    if manifest.recording_id != id {
        return Err(Error::Conflict);
    }
    Ok((manifest, bytes))
}
fn inventory(a: &Archive, id: Uuid) -> Result<BTreeSet<Uuid>> {
    let base = a.directory(&["local".into(), id.to_string()], false)?;
    let mut ids = BTreeSet::new();
    for name in entries(&base, 128)? {
        let Ok(id) = Uuid::parse_str(&name) else {
            continue;
        };
        if id.is_nil() || id.to_string() != name {
            return Err(Error::Invalid);
        }
        ordinary(&base.join(name), true)?;
        ids.insert(id);
        if ids.len() > 32 {
            return Err(Error::Limit);
        }
    }
    Ok(ids)
}
fn directory(parent: &Path, name: &str) -> Result<PathBuf> {
    ordinary(parent, true)?;
    let path = parent.join(name);
    match fs::create_dir(&path) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(_) => return Err(Error::Storage),
    }
    ordinary(&path, true)?;
    sync_directory(parent)?;
    Ok(path)
}
fn lease(base: &Path, name: &str) -> Result<File> {
    ordinary(base, true)?;
    let path = base.join(name);
    if path.try_exists().map_err(|_| Error::Storage)? {
        ordinary(&path, false)?;
    }
    let file = io(OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path))?;
    file.try_lock().map_err(|_| Error::Busy)?;
    Ok(file)
}
fn stage(progress: &mut impl FnMut(SessionExportStage), stage: RecordingExportStage) {
    match stage {
        RecordingExportStage::MediaSynced => progress(SessionExportStage::MediaSynced),
        RecordingExportStage::MediaPublished => progress(SessionExportStage::MediaPublished),
        RecordingExportStage::MetadataSynced => progress(SessionExportStage::MetadataSynced),
        RecordingExportStage::MetadataPublished => progress(SessionExportStage::MetadataPublished),
        _ => (), // A participant's marker is not the session's final commit.
    }
}
impl Archive {
    /// Export a fresh roster-bound snapshot. This blocking call holds the roster
    /// and all existing expected participant leases until actual return. Missing
    /// participants are explicit; additional IDs are listed but not exported.
    /// Invalid participant identity/metadata fails closed without replacing it.
    pub fn export_session(
        &self,
        recording: Uuid,
        destination: &Path,
        cancel: &AtomicBool,
        mut progress: impl FnMut(SessionExportStage),
    ) -> Result<SessionExport> {
        output::check(cancel)?;
        self.session(recording)?.ok_or(Error::Empty)?;
        let base = self.directory(&["local".into(), recording.to_string()], false)?;
        let _roster_lease = lease(&base, "session-roster.lock")?;
        let (roster, raw) = read_roster(self, recording)?;
        let ids = inventory(self, recording)?;
        let expected: BTreeSet<_> = roster.participants.iter().map(|p| p.id).collect();
        let additional_participants: Vec<_> = ids.difference(&expected).copied().collect();
        let mut leases = Vec::new();
        for id in ids.intersection(&expected) {
            output::check(cancel)?;
            self.participant(recording, *id, false)?;
            leases.push(self.recording_lease(recording, *id, true)?);
        }
        let mut plans = Vec::new();
        let mut fingerprints = Vec::new();
        let mut budget = 0u64;
        for id in &expected {
            output::check(cancel)?;
            let plan = if ids.contains(id) {
                let report = self.scan(recording, *id)?;
                if report
                    .recording
                    .room_id
                    .zip(roster.room_id)
                    .is_some_and(|(a, b)| a != b)
                {
                    return Err(Error::Conflict);
                }
                let plan = recording_export::plan(self, report, cancel)?;
                budget = budget.checked_add(plan.bytes).ok_or(Error::Limit)?;
                if budget > output::METADATA {
                    return Err(Error::Limit);
                }
                Some(plan)
            } else {
                None
            };
            fingerprints.push((*id, plan.as_ref().map(|p| p.fingerprint.clone())));
            plans.push((*id, plan));
        }
        let clock_evidence = clock_evidence::plan(
            plans
                .iter()
                .filter_map(|(_, p)| p.as_ref().map(|p| (&p.report, p.copies.as_slice()))),
            cancel,
        )?;
        budget = budget
            .checked_add(output::encode(&clock_evidence, std::io::sink())?.0)
            .ok_or(Error::Limit)?;
        if budget > output::METADATA {
            return Err(Error::Limit);
        }
        let roster_file = ExportFile {
            file: "session.json".into(),
            bytes: raw.len() as u64,
            sha256: format!("{:x}", Sha256::digest(&raw)),
        };
        let fingerprint = output::encode(
            &(
                "localtake-session-export-v2",
                &roster_file,
                &fingerprints,
                &additional_participants,
            ),
            std::io::sink(),
        )?
        .1;
        ordinary(destination, true)?;
        let destination = io(fs::canonicalize(destination))?;
        if destination.starts_with(&self.root) {
            return Err(Error::Invalid);
        }
        progress(SessionExportStage::SourceVerified);
        output::check(cancel)?;
        let directory = directory(&destination, &format!("session-{fingerprint}"))?;
        let _target = lease(&directory, "export.lock")?;
        let mut copy = output::temporary(&directory)?;
        io(copy.write_all(&raw))?;
        io(copy.as_file().sync_all())?;
        let expected_raw = (roster_file.bytes, roster_file.sha256.clone());
        if output::hash(copy.as_file_mut(), MAX_JSON as u64, cancel)? != expected_raw {
            return Err(Error::Checksum);
        }
        progress(SessionExportStage::RosterSynced);
        output::publish(
            copy,
            &directory,
            "session.json",
            &expected_raw,
            MAX_JSON as u64,
            cancel,
        )?;
        progress(SessionExportStage::RosterPublished);
        let mut children = Vec::new();
        let mut participants = Vec::new();
        for (id, plan) in plans {
            output::check(cancel)?;
            let peer = roster
                .participants
                .iter()
                .find(|p| p.id == id)
                .ok_or(Error::Invalid)?;
            let mut member = SessionExportParticipant {
                id,
                name: peer.name.clone(),
                role: peer.role.clone(),
                status: SessionExportStatus::Missing,
                package: None,
                media_files: 0,
                media_bytes: 0,
                metadata_files: 0,
                invalid_metadata: 0,
            };
            if let Some(plan) = plan {
                let child =
                    self.export_recording_snapshot(plan, &directory, cancel, true, |s| {
                        stage(&mut progress, s)
                    })?;
                let name = child
                    .directory
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or(Error::Invalid)?;
                let (bytes, sha256) = output::encode(&child.manifest, std::io::sink())?;
                member.package = Some(ExportFile {
                    file: format!("{name}/recording-export.json"),
                    bytes,
                    sha256,
                });
                member.media_files = child.manifest.media.len();
                member.media_bytes = child
                    .manifest
                    .media
                    .iter()
                    .try_fold(0u64, |n, f| n.checked_add(f.bytes).ok_or(Error::Limit))?;
                member.metadata_files = child.manifest.metadata.len();
                member.invalid_metadata =
                    child.manifest.metadata.iter().filter(|m| !m.valid).count();
                member.status = if member.media_files == 0 {
                    SessionExportStatus::Empty
                } else if child.manifest.source_complete {
                    SessionExportStatus::Complete
                } else {
                    SessionExportStatus::Partial
                };
                children.push(child);
                progress(SessionExportStage::ParticipantPublished);
            }
            participants.push(member);
        }
        output::check(cancel)?;
        if read_roster(self, recording)?.1 != raw || inventory(self, recording)? != ids {
            return Err(Error::Conflict);
        }
        for (id, fingerprint) in &fingerprints {
            if let Some(fingerprint) = fingerprint {
                let current = recording_export::plan(self, self.scan(recording, *id)?, cancel)?;
                if &current.fingerprint != fingerprint {
                    return Err(Error::Conflict);
                }
            }
        }
        // Rehash every child output AND its marker after the last participant;
        // an earlier valid marker alone is never a current integrity proof.
        for child in &children {
            recording_export::verify_package(child, cancel)?;
        }
        ordinary(&directory.join("session.json"), false)?;
        if output::hash(
            &mut io(File::open(directory.join("session.json")))?,
            MAX_JSON as u64,
            cancel,
        )? != expected_raw
        {
            return Err(Error::Conflict);
        }
        let manifest = SessionExportManifest {
            format_version: 2, scope: "session".into(), fingerprint, recording_id: recording,
            roster: roster_file,
            source_complete: additional_participants.is_empty() && participants.iter().all(|p| p.status == SessionExportStatus::Complete),
            participants, additional_participants, roster_verified: true,
            timeline_aligned: false, uncommitted_copied: false, retirement_allowed: false,
            membership_policy: "Frozen local host roster; fresh expected-ID mapping only, no cryptographic membership or delivery receipt. Additional IDs are listed, not exported. Estimated segment clock intervals retain separate stored coordinator epochs; no automatic edit, freshness/latency proof or applied drift correction.".into(),
            clock_evidence: Some(clock_evidence),
        };
        let mut marker = output::temporary(&directory)?;
        let expected = output::encode(&manifest, marker.as_file_mut())?;
        io(marker.as_file().sync_all())?;
        if output::hash(marker.as_file_mut(), output::METADATA, cancel)? != expected {
            return Err(Error::Checksum);
        }
        progress(SessionExportStage::ManifestSynced);
        output::check(cancel)?;
        output::publish(
            marker,
            &directory,
            "session-export.json",
            &expected,
            output::METADATA,
            &AtomicBool::new(false),
        )?;
        progress(SessionExportStage::ManifestPublished);
        Ok(SessionExport {
            directory,
            manifest,
        })
    }
}

#[cfg(test)]
#[path = "original_session_clock_tests.rs"]
mod clock_tests;
#[cfg(test)]
#[path = "original_session_export_tests.rs"]
mod tests;
