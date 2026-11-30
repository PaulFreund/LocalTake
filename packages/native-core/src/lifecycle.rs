//! A bounded, coalesced system interruption signal, independent of UI commands.
use serde::Serialize;
use tokio::sync::watch;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Event {
    pub generation: u64,
    pub suspended: bool,
    pub dialog: bool,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LifecycleState {
    pub generation: u64,
    pub suspended: bool,
    pub dialog: bool,
    /// Only an explicit room-opening command acknowledging this generation can
    /// clear this bit. Resume notifications never reopen a room or a source.
    pub reopen_required: bool,
    /// A room was open when the interruption closed it (notice only).
    pub room_closed: bool,
}
impl LifecycleState {
    pub fn notice(&self) -> &'static str {
        if self.dialog {
            "Systemauswahl geöffnet. Neue Aktionen nach der Rückkehr; der Raum bleibt geöffnet."
        } else if self.suspended && self.generation == 0 {
            "Anwendung noch nicht aktiv. Raum und Medien werden erst nach Aktivierung freigegeben."
        } else if self.suspended && self.room_closed {
            "Systemunterbrechung: Raum und Medien werden geschlossen. Dauerhaft gespeicherte Originale und Raumzugang bleiben erhalten."
        } else if self.suspended {
            // No room was open (e.g. the system permission question in the
            // lobby, TASK-0260): nothing is being closed.
            "Anwendung pausiert. Nach der Rückkehr geht es hier weiter."
        } else if self.reopen_required && self.room_closed {
            "Der Raum wurde durch eine Systemunterbrechung geschlossen. Zum Weitermachen erneut öffnen; eine Aufnahme läuft nicht automatisch weiter."
        } else {
            ""
        }
    }
}

#[derive(Clone)]
pub struct Lifecycle(watch::Sender<Event>);
impl Default for Lifecycle {
    fn default() -> Self {
        Self(watch::channel(Event::default()).0)
    }
}
impl Lifecycle {
    /// Admit no work until the platform has its first active window. Initial
    /// activation is not a recording interruption and requires no acknowledgement.
    pub fn initially_suspended() -> Self {
        Self(
            watch::channel(Event {
                generation: 0,
                suspended: true,
                dialog: false,
            })
            .0,
        )
    }

    pub fn interruption_count(&self) -> u64 {
        self.0.borrow().generation
    }
    pub fn is_suspended(&self) -> bool {
        let state = self.0.borrow();
        state.suspended || state.dialog
    }
    /// Only for the exact app-launched, still-pending system dialog. Block new
    /// work without declaring a background interruption or replacing the room.
    /// Platform media callbacks still revoke capture; Stop/window loss must
    /// escalate with suspend(), even if the dialog has not returned a result.
    pub fn block_for_dialog(&self) {
        self.0.send_if_modified(|state| {
            if state.suspended || state.dialog {
                return false;
            }
            state.dialog = true;
            true
        });
    }
    /// The OS callback only publishes state; no files, queues, or joins here.
    pub fn suspend(&self) {
        self.0.send_if_modified(|state| {
            if state.suspended {
                return false;
            }
            state.suspended = true;
            state.dialog = false;
            state.generation = state.generation.saturating_add(1);
            true
        });
    }
    pub fn resume(&self) {
        self.0.send_if_modified(|state| {
            // Exhaustion fails closed rather than accepting an old confirmation.
            if (!state.suspended && !state.dialog) || state.generation == u64::MAX {
                return false;
            }
            state.suspended = false;
            state.dialog = false;
            true
        });
    }
    pub(crate) fn subscribe(&self) -> watch::Receiver<Event> {
        self.0.subscribe()
    }
}
pub(crate) fn current(events: &Option<watch::Receiver<Event>>) -> Event {
    events.as_ref().map(|s| *s.borrow()).unwrap_or_default()
}
pub(crate) async fn next(events: &mut Option<watch::Receiver<Event>>, seen: Event) -> Event {
    let Some(events) = events else {
        return std::future::pending().await;
    };
    loop {
        let latest = *events.borrow_and_update();
        if latest != seen {
            return latest;
        }
        if events.changed().await.is_err() {
            return std::future::pending().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn lifecycle_latches_quick_suspend_resume_without_a_queue_or_duplicate_cycles() {
        let signal = Lifecycle::default();
        let mut events = Some(signal.subscribe());
        signal.resume();
        signal.suspend();
        signal.suspend();
        signal.resume();
        signal.resume();
        let first = next(&mut events, Event::default()).await;
        assert_eq!(first.generation, 1);
        assert!(!first.suspended);
        assert!(
            tokio::time::timeout(
                std::time::Duration::from_millis(5),
                next(&mut events, first)
            )
            .await
            .is_err()
        );
        signal.suspend();
        assert_eq!(next(&mut events, first).await.generation, 2);
        drop(signal);
        assert!(current(&events).suspended);
    }
    #[test]
    fn lifecycle_generation_exhaustion_cannot_reuse_an_old_confirmation() {
        let signal = Lifecycle::default();
        signal.0.send_replace(Event {
            generation: u64::MAX - 1,
            suspended: false,
            dialog: false,
        });
        signal.suspend();
        signal.resume();
        let state = *signal.0.borrow();
        assert!(state.suspended);
        assert_eq!(state.generation, u64::MAX);
    }
    #[test]
    fn own_dialog_blocks_work_but_real_suspend_still_latches_an_interruption() {
        let signal = Lifecycle::default();
        signal.block_for_dialog();
        assert!(signal.is_suspended());
        assert_eq!(signal.interruption_count(), 0);
        signal.resume();
        assert!(!signal.is_suspended());
        signal.block_for_dialog();
        signal.suspend();
        signal.block_for_dialog(); // A pending dialog cannot undo backgrounding.
        signal.resume();
        assert_eq!(signal.interruption_count(), 1);
        assert!(!signal.is_suspended());
        let initial = Lifecycle::initially_suspended();
        initial.block_for_dialog();
        assert!(initial.is_suspended());
        assert!(!initial.0.borrow().dialog);
    }
}
