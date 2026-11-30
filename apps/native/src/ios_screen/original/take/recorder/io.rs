//! One already prepared private take on the ordinary room recorder port.
//! Readiness remains false until source/clock qualification. No factory/UI
//! registers this adapter, and a room scope cannot adopt another take's store.
use super::*;
use localtake_native_core::{Quality, recording};

impl Recorder {
    pub(in crate::ios_screen) async fn run(
        self,
        scope: recording::Scope,
        mut io: recording::Io,
        quality: Quality,
    ) {
        let prepared = &self.0.prepared;
        if scope.room_id != prepared.room_id()
            || scope.participant_id != prepared.participant_id()
            || scope.origin != prepared.origin()
            || scope.participant_name != self.0.participant_name
            || !scope
                .archive
                .as_ref()
                .is_some_and(|archive| Arc::ptr_eq(archive, &self.0.archive))
        {
            io.commands.close();
            io.updates.send_replace(RecorderSnapshot {
                reason: "Bildschirmaufnahme gehört nicht zu diesem Raum und seiner Ablage.".into(),
                ..RecorderSnapshot::default()
            });
            // No foreign token/status reaches this room, but its recorder task
            // still owns its profile/identity until the actual draft retires.
            let _ = self.close().await;
            return;
        }
        self.run_io(io, quality).await;
        drop(scope);
    }

    async fn run_io(self, mut io: recording::Io, quality: Quality) {
        let mut updates = self.updates();
        let mut prepared = false;
        let mut closing = false;
        let mut reason = None;
        loop {
            let update = updates.borrow_and_update().clone();
            let phase = update.snapshot.phase;
            let mut snapshot = update.snapshot;
            if let Some(reason) = &reason {
                snapshot.reason.clone_from(reason);
            }
            io.updates.send_replace(snapshot);
            if update.report.is_some() {
                break;
            }
            if !closing && (*io.shutdown.borrow() || matches!(phase, RecorderPhase::Finalizing)) {
                closing = true;
                io.commands.close();
                self.request_close();
            }
            tokio::select! {
                biased;
                _ = io.shutdown.changed(), if !closing => {
                    // Sender loss is also a real retirement request.
                    closing = true;
                    io.commands.close();
                    self.request_close();
                }
                _ = updates.changed() => {}
                input = io.commands.recv(), if !closing => {
                    let accepted = match input {
                        Some(recording::Input::Prepare { plan, quality: proposed }) => {
                            let state = self.0.state.lock().unwrap();
                            let valid = proposed == quality
                                && plan.token() == self.0.prepared.token()
                                && plan.origin() == self.0.prepared.origin()
                                && state.accepted.is_none()
                                && !state.close && !state.ended;
                            prepared |= valid;
                            valid
                        }
                        Some(recording::Input::Start(start)) if prepared => {
                            self.start(start).is_ok()
                        }
                        Some(recording::Input::Stop(stop)) if prepared => {
                            let valid = self.stop(stop).is_ok();
                            closing = true;
                            io.commands.close();
                            valid
                        }
                        Some(recording::Input::Interrupt(message)) => {
                            reason = Some(message.chars().take(190).collect());
                            false
                        }
                        // This private partial-only draft has no qualified
                        // acquisition clock. Optional room metadata cannot
                        // qualify it or turn it into a control failure.
                        Some(recording::Input::Clock(_)) => true,
                        _ => false,
                    };
                    if !accepted {
                        reason.get_or_insert_with(||
                            "Bildschirmauftrag abgebrochen oder nicht mehr gültig.".into());
                        closing = true;
                        io.commands.close();
                        self.request_close();
                    }
                }
            }
        }
    }

    #[cfg(test)]
    pub(in crate::ios_screen) async fn run_test_io(self, io: recording::Io, quality: Quality) {
        // Component tests drive the real bounded Io and genuine core plans.
        // The separate actor test exercises run's actual Scope rejection/lease.
        self.run_io(io, quality).await;
    }
}
