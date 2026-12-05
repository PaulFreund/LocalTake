//! The owning main thread retains the bridge until actual Source/queue cleanup.
use super::*;
use crate::{
    ios_audio::{bridge, session::Close},
    source_choices::Selection,
};
use localtake_native_core::Lifecycle;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(crate) struct Native {
    lifecycle: Lifecycle,
    owner: RefCell<Option<Rc<bridge::Owner<session::Native>>>>,
    client: RefCell<Option<Client>>,
    closing: Cell<bool>,
    busy: Cell<bool>,
}
impl Native {
    pub(crate) fn new(lifecycle: Lifecycle) -> Rc<Self> {
        Rc::new(Self {
            lifecycle,
            owner: RefCell::new(None),
            client: RefCell::new(None),
            closing: Cell::new(false),
            busy: Cell::new(false),
        })
    }
    /// Record-only entry; the normal iOS selection UI uses choose_duplex.
    /// No native callback executes while the selection mutex is held.
    pub(crate) fn choose(
        &self,
        selection: &Selection,
        uid: String,
        label: String,
    ) -> Result<(), String> {
        self.choose_with(selection, uid, label, false)
    }
    /// Explicit input+output consent entry used by the normal iOS selection UI.
    pub(crate) fn choose_duplex(
        &self,
        selection: &Selection,
        uid: String,
        label: String,
    ) -> Result<(), String> {
        self.choose_with(selection, uid, label, true)
    }
    fn input(&self, uid: String, duplex: bool) -> Result<Input, String> {
        self.check_empty()?;
        let (owner, client) = if duplex {
            bridge::install_duplex(uid, self.lifecycle.clone())
        } else {
            bridge::install(uid, self.lifecycle.clone())
        }
        .map_err(|e| e.to_string())?;
        *self.owner.borrow_mut() = Some(owner);
        *self.client.borrow_mut() = Some(client.clone());
        Ok(Input::new(client))
    }
    pub(crate) fn room_input(&self, uid: String) -> Result<Input, String> {
        self.input(uid, true)
    }
    pub(crate) fn room_output(&self) -> Result<Output, String> {
        self.check_empty()?;
        let (owner, client) =
            bridge::install_playback(self.lifecycle.clone()).map_err(|e| e.to_string())?;
        let output = Output::new(client.clone())?;
        *self.owner.borrow_mut() = Some(owner);
        *self.client.borrow_mut() = Some(client);
        Ok(output)
    }
    fn check_empty(&self) -> Result<(), String> {
        if self.closing.get() || self.lifecycle.is_suspended() {
            return Err(session::Error::Interrupted.to_string());
        }
        if self.busy.get() || self.owner.borrow().is_some() {
            return Err(session::Error::Busy.to_string());
        }
        Ok(())
    }
    pub(crate) fn input_released(&self) -> bool {
        self.client
            .borrow()
            .as_ref()
            .is_none_or(Client::input_released)
    }
    pub(crate) fn room_inputs(&self) -> Result<crate::devices::Inventory, String> {
        if self.closing.get() || self.lifecycle.is_suspended() {
            return Err(session::Error::Interrupted.to_string());
        }
        let playback_only = self
            .client
            .borrow()
            .as_ref()
            .is_some_and(|client| client.input_id().is_empty());
        let owner = self.owner.borrow().clone();
        let existing = owner
            .as_ref()
            .map(|owner| owner.input_inventory())
            .transpose()
            .map_err(|error| {
                if playback_only && error == session::Error::Input {
                    "Bei reiner Wiedergabe zuerst den Raumton stummschalten und dann die Eingänge prüfen.".into()
                } else {
                    error.to_string()
                }
            })?
            .flatten();
        match existing {
            Some(ports) => Ok(ports),
            None => session::probe(self.lifecycle.clone()).map_err(|error| error.to_string()),
        }
    }
    fn choose_with(
        &self,
        selection: &Selection,
        uid: String,
        label: String,
        duplex: bool,
    ) -> Result<(), String> {
        let generation = self.lifecycle.interruption_count();
        if self.closing.get() || self.busy.get() || self.lifecycle.is_suspended() {
            return Err(session::Error::Interrupted.to_string());
        }
        {
            let choices = selection
                .lock()
                .map_err(|_| "Quellenfreigabe nicht verfügbar.")?;
            if choices.locked() || choices.has_microphone() || choices.has_ios_output() {
                return Err(
                    "Zuerst den Raum trennen und bisherigen Mikrofoneingang entfernen.".into(),
                );
            }
        }
        self.retire()?;
        if self.closing.get()
            || self.lifecycle.is_suspended()
            || self.lifecycle.interruption_count() != generation
        {
            return Err(session::Error::Interrupted.to_string());
        }
        let input = self.input(uid, duplex)?;
        // Recheck the current owner after preparation; a failed insertion drops
        // Input and cancels the unused bridge, without native work under mutex.
        let result = selection
            .lock()
            .map_err(|_| "Quellenfreigabe nicht verfügbar.")?
            .add_ios_input(input, label);
        if self.closing.get()
            || self.lifecycle.is_suspended()
            || self.lifecycle.interruption_count() != generation
        {
            // Invalidate this attempt without treating a lifecycle change as
            // application shutdown. A later explicit fresh choice may retry.
            if let Some(client) = self.client.borrow().as_ref() {
                client.revoke();
            }
            return Err(session::Error::Interrupted.to_string());
        }
        result
    }
    /// Explicit receive-only choice, sharing the same registry and owner slot.
    /// Pure Rust construction; activation happens only after the room unmutes.
    pub(crate) fn choose_output(&self, selection: &Selection) -> Result<(), String> {
        let generation = self.lifecycle.interruption_count();
        if self.closing.get() || self.busy.get() || self.lifecycle.is_suspended() {
            return Err(session::Error::Interrupted.to_string());
        }
        {
            let choices = selection
                .lock()
                .map_err(|_| "Quellenfreigabe nicht verfügbar.")?;
            if choices.locked() || choices.has_microphone() || choices.has_ios_output() {
                return Err(
                    "Zuerst den Raum trennen und die bisherige Audiofreigabe zurücknehmen.".into(),
                );
            }
        }
        self.retire()?;
        if self.closing.get()
            || self.lifecycle.is_suspended()
            || self.lifecycle.interruption_count() != generation
        {
            return Err(session::Error::Interrupted.to_string());
        }
        let output = self.room_output()?;
        if self.closing.get()
            || self.lifecycle.is_suspended()
            || self.lifecycle.interruption_count() != generation
        {
            return Err(session::Error::Interrupted.to_string());
        }
        selection
            .lock()
            .map_err(|_| "Quellenfreigabe nicht verfügbar.")?
            .set_ios_output(Some(output))
    }
    pub(crate) fn revoke_input(&self) {
        if let Some(client) = self.client.borrow().as_ref() {
            if !client.input_id().is_empty() {
                client.revoke();
            }
        }
    }
    /// Before SessionClose sends Stop or attempts to join its worker.
    pub(crate) fn cancel(&self) {
        self.closing.set(true);
        self.revoke();
    }
    /// Permission/selection revocation is separate from permanent App close.
    /// A later explicit fresh input may recover after confirmed retirement.
    pub(crate) fn revoke(&self) {
        if let Some(client) = self.client.borrow().as_ref() {
            client.revoke();
        }
    }
    /// Called only on main, outside the selection lock. Pending retains the Rc
    /// and registry; errors stay cached by Sources, never retry native teardown.
    pub(crate) fn retire(&self) -> Result<(), String> {
        if self.try_retire()? {
            Ok(())
        } else {
            Err("Mikrofonquelle oder Queue noch nicht bestätigt beendet.".into())
        }
    }
    pub(crate) fn try_retire(&self) -> Result<bool, String> {
        if self.busy.replace(true) {
            return Ok(false);
        }
        struct Busy<'a>(&'a Cell<bool>);
        impl Drop for Busy<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _busy = Busy(&self.busy);
        let owner = self.owner.borrow().clone();
        let Some(owner) = owner else {
            return Ok(true);
        };
        match owner.close().map_err(|e| e.to_string())? {
            Close::Pending => Ok(false),
            Close::Closed => {
                self.owner.borrow_mut().take();
                self.client.borrow_mut().take();
                Ok(true)
            }
        }
    }
}
impl Drop for Native {
    fn drop(&mut self) {
        self.cancel();
        // A still-pending owner preserves the existing process quarantine.
        let _ = self.retire();
    }
}
