//! One room-owned instance of the existing file worker. No media/transfer ACK.
use crate::{
    RoomState, Snapshot, Store,
    original_worker::Worker,
    originals::{Archive, SessionEntry, SessionManifest},
    store::IdentityLease,
};
use std::sync::Arc;
use tokio::sync::watch;
use uuid::Uuid;

pub(crate) struct Roster {
    archive: Option<Arc<Archive>>,
    profile: Arc<Store>,
    identity: Arc<IdentityLease>,
    worker: Option<Worker>,
    last: Option<SessionManifest>,
}
impl Roster {
    pub(crate) fn new(
        archive: Option<Arc<Archive>>,
        profile: Arc<Store>,
        identity: Arc<IdentityLease>,
    ) -> Self {
        Self {
            archive,
            profile,
            identity,
            worker: None,
            last: None,
        }
    }
    pub(crate) async fn observe(
        &mut self,
        room: &RoomState,
        own: Uuid,
        state: &watch::Sender<Snapshot>,
    ) {
        if self.archive.is_none() {
            return;
        }
        let result = async {
            if !crate::original_session::admitted(room, own)? {
                return Ok(None);
            }
            if let (Some(old), Some(take)) = (&self.last, &room.take) {
                if old.room_id == Some(room.room_id)
                    && old.recording_id == take.id
                    && old.started_at == take.created_at
                    && old.participants.len() == take.participants.len()
                    && take
                        .participants
                        .iter()
                        .all(|id| old.participants.iter().any(|p| p.id == *id))
                {
                    return Ok(None);
                }
            }
            if self.worker.is_none() {
                self.worker = Some(Worker::start_room_sessions(
                    self.archive.clone().unwrap(),
                    self.profile.clone(),
                    self.identity.clone(),
                )?);
            }
            self.worker
                .as_ref()
                .unwrap()
                .handle()
                .remember_session(room.clone(), own)
                .await
        }
        .await;
        match result {
            Ok(Some(manifest)) => {
                self.last = Some(manifest.clone());
                state.send_modify(|s| {
                    let entries = &mut s.archive.sessions;
                    if let Some(old) = entries
                        .iter_mut()
                        .find(|e| e.recording_id == manifest.recording_id)
                    {
                        *old = SessionEntry {
                            recording_id: manifest.recording_id,
                            manifest: Some(manifest.clone()),
                            issue: None,
                        };
                    } else if entries.len() < 512 {
                        entries.push(SessionEntry {
                            recording_id: manifest.recording_id,
                            manifest: Some(manifest.clone()),
                            issue: None,
                        });
                        entries.sort_by_key(|e| e.recording_id);
                    }
                    if s.archive.error.starts_with("Sitzungsroster:") {
                        s.archive.error.clear();
                    }
                });
            }
            Err(error) => {
                state.send_modify(|s|s.archive.error=format!("Sitzungsroster: {error} Erwartete Teilnehmer nicht neu gesichert; Originale bleiben erhalten."));
            }
            Ok(None) => {}
        }
    }
    pub(crate) async fn close(&mut self) -> crate::originals::Result<()> {
        if let Some(worker) = &mut self.worker {
            worker.close().await?;
        }
        self.worker.take();
        Ok(())
    }
}
