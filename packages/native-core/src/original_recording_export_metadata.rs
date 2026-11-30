//! Known original metadata only. Preserve malformed/empty auxiliary evidence
//! byte-for-byte; it never becomes validated timing merely by being copied.
use super::*;
use crate::{original_sender::source_path, original_transfer::Entry};
use std::collections::BTreeSet;
pub(super) const AUX_LIMIT: u64 = 1_000_000;

fn bounded_depth(value: &serde_json::Value, remaining: usize) -> bool {
    match value {
        serde_json::Value::Array(values) => {
            remaining > 0 && values.iter().all(|v| bounded_depth(v, remaining - 1))
        }
        serde_json::Value::Object(values) => {
            remaining > 0 && values.values().all(|v| bounded_depth(v, remaining - 1))
        }
        _ => true,
    }
}
pub(super) fn decode(
    full: &Path,
    path: &str,
    recording: &Recording,
    expected: &(u64, String),
    cancel: &AtomicBool,
) -> Result<Option<StructuredMetadata>> {
    output::check(cancel)?;
    let data = read_json_bytes(full)?;
    if (data.len() as u64, format!("{:x}", Sha256::digest(&data))) != *expected {
        return Err(Error::Conflict);
    }
    let parsed = if path == "completion.json" {
        serde_json::from_slice::<Completion>(&data)
            .map_err(|_| Error::Invalid)
            .and_then(|c| {
                c.validate(recording)?;
                Ok(StructuredMetadata::Completion(c))
            })
    } else {
        let (category, name) = path.split_once('/').ok_or(Error::Invalid)?;
        crate::original_finalization::auxiliary_data(
            &data,
            category,
            Uuid::parse_str(name.trim_end_matches(".json")).map_err(|_| Error::Invalid)?,
        )
    };
    output::check(cancel)?;
    Ok(parsed
        .ok()
        .filter(|p| !matches!(p, StructuredMetadata::Event(event) if !bounded_depth(event, 64))))
}

fn source(a: &Archive, r: &Recording, path: &str) -> Result<PathBuf> {
    // Reuse the transfer namespace allowlist. Only path validation is needed
    // here: zero-length completion/auxiliary files are preserved as evidence.
    source_path(
        a,
        r,
        &Entry {
            path: path.into(),
            bytes: 1,
            hash: "0".repeat(64),
        },
    )
}
pub(super) fn plan(a: &Archive, report: &Report, cancel: &AtomicBool) -> Result<Vec<MetadataCopy>> {
    let r = &report.recording;
    let base = a.participant(r.recording_id, r.participant_id, false)?;
    let mut paths = BTreeSet::from(["recording.json".to_owned()]);
    for track in &report.tracks {
        paths.insert(format!("tracks/{}/track.json", track.track_id));
        paths.insert(format!(
            "tracks/{}/{}/epoch.json",
            track.track_id, track.epoch_id
        ));
    }
    for s in &report.segments {
        paths.insert(format!(
            "tracks/{}/{}/{}",
            s.track_id,
            s.epoch_id,
            s.receipt_name()
        ));
    }
    if base
        .join("completion.json")
        .try_exists()
        .map_err(|_| Error::Storage)?
    {
        paths.insert("completion.json".into());
    }
    for category in ["clocks", "events"] {
        let parent = base.join(category);
        if !parent.try_exists().map_err(|_| Error::Storage)? {
            continue;
        }
        ordinary(&parent, true)?;
        for name in entries(&parent, 4096)? {
            if name
                .strip_suffix(".json")
                .and_then(|s| Uuid::parse_str(s).ok().filter(|id| id.to_string() == s))
                .is_some()
            {
                paths.insert(format!("{category}/{name}"));
            }
        }
    }
    let mut result = Vec::new();
    let mut budget = 0u64;
    for path in paths {
        output::check(cancel)?;
        let full = source(a, r, &path)?;
        ordinary(&full, false)?;
        let aux = path.starts_with("clocks/") || path.starts_with("events/");
        let (bytes, sha256) = output::hash(&mut io(File::open(&full))?, AUX_LIMIT, cancel)?;
        let interpreted = aux || path == "completion.json";
        let parsed = if interpreted && bytes <= MAX_JSON as u64 {
            decode(&full, &path, r, &(bytes, sha256.clone()), cancel)?
        } else {
            None
        };
        // Mandatory identity/receipt metadata was checked by scan(). Parsed
        // auxiliary values are bound to the same raw bytes as their file proof.
        let valid = !interpreted || parsed.is_some();
        let entry = MetadataCopy { path: path.clone(), output: ExportFile {file: format!("metadata/{:x}.json", Sha256::digest(path.as_bytes())), bytes, sha256}, valid, parsed, issue: (!valid).then(|| "JSON ungültig oder außerhalb des Inline-Prüfbudgets (64 KiB, 64 Ebenen); unverändert als Fehlernachweis kopiert.".into()) };
        budget = budget
            .checked_add(output::encode(&entry, std::io::sink())?.0 + 1)
            .ok_or(Error::Limit)?;
        if budget > output::METADATA / 2 || result.len() >= 100_000 {
            return Err(Error::Limit);
        }
        result.push(entry);
    }
    Ok(result)
}
pub(super) fn copy(
    a: &Archive,
    r: &Recording,
    entry: &MetadataCopy,
    directory: &Path,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(RecordingExportStage),
) -> Result<()> {
    let full = source(a, r, &entry.path)?;
    ordinary(&full, false)?;
    let mut file = io(File::open(&full))?;
    let parent = directory.join("metadata");
    ordinary(&parent, true)?;
    let mut temporary = output::temporary(&parent)?;
    let mut hash = Sha256::new();
    let mut bytes = 0u64;
    let mut buffer = [0; 64 * 1024];
    loop {
        output::check(cancel)?;
        let n = io(file.read(&mut buffer))?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > entry.output.bytes {
            return Err(Error::Conflict);
        }
        hash.update(&buffer[..n]);
        io(temporary.write_all(&buffer[..n]))?;
    }
    let expected = (entry.output.bytes, entry.output.sha256.clone());
    if (bytes, format!("{:x}", hash.finalize())) != expected {
        return Err(Error::Conflict);
    }
    io(temporary.as_file().sync_all())?;
    if output::hash(temporary.as_file_mut(), AUX_LIMIT, cancel)? != expected {
        return Err(Error::Checksum);
    }
    progress(RecordingExportStage::MetadataSynced);
    let name = entry
        .output
        .file
        .strip_prefix("metadata/")
        .ok_or(Error::Invalid)?;
    output::publish(temporary, &parent, name, &expected, AUX_LIMIT, cancel)?;
    progress(RecordingExportStage::MetadataPublished);
    Ok(())
}
