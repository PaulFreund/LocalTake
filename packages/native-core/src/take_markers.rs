//! Take markers in the local original archive (Paul 04.12.): every recording
//! participant stores each marker of its take as `events/<markerId>.json`.
//! The events slot already travels with the transfer to the host and into
//! both exports; readers deduplicate by `markerId` (one copy per participant).
use crate::originals::{Archive, OriginalError as Error, immutable_json, read_json};
use crate::recorder::TakeMarker;
use serde_json::{Value, json};
use uuid::Uuid;

/// The persisted event. `localMs` is this participant's session-clock time of
/// the marker (required for every event); `seconds` is the room-clock offset
/// from the take start, identical for all participants.
pub(crate) fn event(marker: &TakeMarker, recording: Uuid, local_ms: f64) -> Value {
    json!({
        "type": "marker",
        "formatVersion": 1,
        "localMs": local_ms,
        "recordingId": recording,
        "markerId": marker.id,
        "kind": marker.kind,
        "name": marker.name,
        "seconds": marker.seconds,
        "by": marker.by,
    })
}

impl Archive {
    /// Only into an existing participant recording (this process captured the
    /// take). Shared lease: never overtakes finalization, which holds it
    /// exclusively; a busy lease reports an error so the caller retries.
    /// Idempotent: the file name is the marker id and the content is fixed.
    pub(crate) fn record_marker(
        &self,
        recording: Uuid,
        participant: Uuid,
        marker: Uuid,
        event: &Value,
    ) -> Result<(), Error> {
        // Existence first: taking the lease would create the directory.
        self.participant(recording, participant, false)?;
        let _lease = self.recording_lease(recording, participant, false)?;
        let events = self.directory(
            &[
                "local".into(),
                recording.to_string(),
                participant.to_string(),
                "events".into(),
            ],
            true,
        )?;
        let name = format!("{marker}.json");
        match immutable_json(&events, &name, event) {
            Err(Error::Conflict) => {
                let mut existing: Value = read_json(&events.join(name))?;
                let mut proposed = event.clone();
                // A new clock fit can change the local projection of a replay.
                // Keep the first committed event if its room evidence agrees.
                for value in [&mut existing, &mut proposed] {
                    let object = value.as_object_mut().ok_or(Error::Conflict)?;
                    let local = object.remove("localMs").ok_or(Error::Conflict)?;
                    if !local
                        .as_f64()
                        .is_some_and(|time| time.is_finite() && time >= 0.0)
                    {
                        return Err(Error::Conflict);
                    }
                }
                if existing == proposed {
                    Ok(())
                } else {
                    Err(Error::Conflict)
                }
            }
            outcome => outcome,
        }
    }
}

/// Store the take's new markers in this participant's own recording, off the
/// signaling loop. `done` remembers written (or in-flight) markers; a failed
/// write (lease busy during finalization, no local recording) is forgotten
/// again so the next room state retries it.
#[cfg(feature = "rtc")]
pub(crate) fn persist(
    archive: &std::sync::Arc<Archive>,
    take: &crate::RecorderTake,
    participant: Uuid,
    clock: &crate::SessionClock,
    done: &std::sync::Arc<std::sync::Mutex<std::collections::HashSet<Uuid>>>,
) {
    if take.markers.is_empty()
        || !take.participants.contains(&participant)
        || !matches!(take.phase.as_str(), "recording" | "stopping" | "done")
    {
        return;
    }
    let now = clock.now_ms();
    let epoch = clock.state(now).epoch.unwrap_or_default();
    for marker in &take.markers {
        if !done.lock().unwrap_or_else(|e| e.into_inner()).insert(marker.id) {
            continue;
        }
        let local = take
            .start_at
            .and_then(|start| clock.server_to_local(start + marker.seconds * 1000., &epoch, now))
            .unwrap_or(now);
        let value = event(marker, take.id, local);
        let (archive, done, id, recording) = (archive.clone(), done.clone(), marker.id, take.id);
        tokio::task::spawn_blocking(move || {
            if archive.record_marker(recording, participant, id, &value).is_err() {
                done.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
            }
        });
    }
}

/// Markers stored in one participant recording (`<participant>/events`),
/// sorted by time. Unreadable or foreign events are skipped; bounded.
pub(crate) fn read(participant: &std::path::Path) -> Vec<TakeMarker> {
    let events = participant.join("events");
    let Ok(names) = crate::originals::entries(&events, 4096) else {
        return Vec::new();
    };
    let mut markers: Vec<TakeMarker> = names
        .iter()
        .filter(|name| name.ends_with(".json"))
        .filter_map(|name| crate::originals::read_json::<Value>(&events.join(name)).ok())
        .filter(|v| v["type"] == "marker")
        .filter_map(|v| {
            Some(TakeMarker {
                id: v["markerId"].as_str()?.parse().ok()?,
                kind: v["kind"].as_str()?.to_owned(),
                name: v["name"].as_str().unwrap_or_default().to_owned(),
                seconds: v["seconds"].as_f64()?,
                by: v["by"].as_str()?.parse().ok()?,
            })
        })
        .take(500)
        .collect();
    markers.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    markers
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marker_event_is_a_valid_auxiliary_event_and_writes_idempotently() {
        let marker = TakeMarker {
            id: Uuid::new_v4(),
            kind: "A".into(),
            name: "Schnitt".into(),
            seconds: 12.5,
            by: Uuid::new_v4(),
        };
        let recording = Uuid::new_v4();
        let value = event(&marker, recording, 1234.5);
        let bytes = serde_json::to_vec(&value).unwrap();
        // The finalization/transfer check accepts it as an ordinary event.
        crate::original_finalization::auxiliary_data(&bytes, "events", marker.id).unwrap();
        assert_eq!(value["seconds"], 12.5);
        assert_eq!(value["kind"], "A");

        let dir = tempfile::tempdir().unwrap();
        let archive = Archive::open(dir.path()).unwrap();
        let participant = Uuid::new_v4();
        // No recording of this participant: refused, nothing created.
        assert!(archive.record_marker(recording, participant, marker.id, &value).is_err());
        archive.participant(recording, participant, true).unwrap();
        archive
            .record_marker(recording, participant, marker.id, &value)
            .unwrap();
        archive
            .record_marker(recording, participant, marker.id, &value)
            .unwrap();
        let remapped = event(&marker, recording, 1250.0);
        archive
            .record_marker(recording, participant, marker.id, &remapped)
            .unwrap();
        let mut changed = remapped;
        changed["seconds"] = json!(22.5);
        assert!(matches!(
            archive.record_marker(recording, participant, marker.id, &changed),
            Err(Error::Conflict)
        ));
        let path = dir
            .path()
            .join("local")
            .join(recording.to_string())
            .join(participant.to_string())
            .join("events")
            .join(format!("{}.json", marker.id));
        let stored: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(stored, value);
        let read = read(&dir.path().join("local").join(recording.to_string()).join(participant.to_string()));
        assert_eq!(read, vec![marker]);
    }
}
