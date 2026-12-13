//! Explicit input-list admission for the iOS selection UI. Only Rust
//! identities cross this owner; native retirement always runs outside Choices.
#[cfg(any(target_os = "ios", test))]
use super::super::source_choices::IosInputChange;
use super::super::{
    devices::{Inventory, Kind, MAX_PER_KIND, MAX_TEXT},
    source_choices::Selection,
};
#[cfg(any(target_os = "ios", test))]
use super::scope::{Input, Output};
use localtake_native_core::Lifecycle;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(crate) trait Owner: 'static {
    fn choose(&self, selection: &Selection, uid: String, label: String) -> Result<(), String>;
    fn choose_output(&self, _selection: &Selection) -> Result<(), String> {
        Err("Reiner Audioempfang ist hier nicht verfügbar.".into())
    }
    /// Microphone policy changes must not revoke a receive-only choice.
    fn revoke_input(&self) {
        self.revoke();
    }
    /// Rust-only cancellation, including outstanding input/output requests.
    fn revoke(&self);
    /// Main-thread teardown; Pending/error must retain the original owner.
    fn retire(&self) -> Result<(), String>;
    #[cfg(any(target_os = "ios", test))]
    fn room_devices_supported(&self) -> bool {
        false
    }
    #[cfg(any(target_os = "ios", test))]
    fn room_inputs(&self) -> Result<Inventory, String> {
        Err("iOS-Eingangsliste im Raum nicht verfügbar.".into())
    }
    #[cfg(any(target_os = "ios", test))]
    fn retire_room_audio(&self) -> Result<bool, String> {
        Err("iOS-Audiowechsel im Raum nicht verfügbar.".into())
    }
    #[cfg(any(target_os = "ios", test))]
    fn room_input(&self, _uid: String) -> Result<Input, String> {
        Err("iOS-Mikrofonfreigabe im Raum nicht verfügbar.".into())
    }
    #[cfg(any(target_os = "ios", test))]
    fn room_output(&self) -> Result<Output, String> {
        Err("iOS-Ausgabefreigabe im Raum nicht verfügbar.".into())
    }
}

#[cfg(any(target_os = "ios", test))]
struct Pending {
    room: IosInputChange,
    generation: u64,
    device: Option<(String, String)>,
}
pub(crate) struct Choices {
    selection: Selection,
    owner: Rc<dyn Owner>,
    lifecycle: Lifecycle,
    generation: Cell<Option<u64>>,
    inputs: RefCell<Vec<(String, String)>>,
    busy: Cell<bool>,
    closed: Cell<bool>,
    #[cfg(any(target_os = "ios", test))]
    pending: RefCell<Option<Pending>>,
}
struct Busy<'a>(&'a Cell<bool>);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}
impl Choices {
    pub(crate) fn new(
        selection: Selection,
        owner: Rc<dyn Owner>,
        lifecycle: Lifecycle,
    ) -> Rc<Self> {
        Rc::new(Self {
            selection,
            owner,
            lifecycle,
            generation: Cell::new(None),
            inputs: RefCell::default(),
            busy: Cell::new(false),
            closed: Cell::new(false),
            #[cfg(any(target_os = "ios", test))]
            pending: RefCell::default(),
        })
    }
    pub(crate) fn render(&self, app: &super::super::StudioWindow) {
        super::super::device_ui::render_selection(app, &self.selection);
    }
    fn enter(&self) -> Result<Busy<'_>, String> {
        if self.closed.get() || self.busy.replace(true) {
            return Err("iOS-Eingangsauswahl ist geschlossen oder wird gerade geändert.".into());
        }
        Ok(Busy(&self.busy))
    }
    fn epoch(&self, generation: u64) -> bool {
        !self.closed.get()
            && generation != u64::MAX
            && !self.lifecycle.is_suspended()
            && self.lifecycle.interruption_count() == generation
    }
    pub(crate) fn current(&self) -> bool {
        !self.busy.get()
            && self.generation.get().is_some_and(|n| self.epoch(n))
            && !self.inputs.borrow().is_empty()
    }
    pub(crate) fn stale(&self) -> bool {
        self.generation.get().is_some_and(|n| !self.epoch(n))
    }
    /// Called only after an explicit successful active-input query, fresh
    /// permission reads and the same lifecycle epoch on both sides of it.
    pub(crate) fn publish(&self, list: &Inventory, generation: u64) {
        self.generation.set(None);
        self.inputs.borrow_mut().clear();
        if self.busy.get() || !self.epoch(generation) {
            return;
        }
        let inputs: Vec<_> = list
            .devices
            .iter()
            .filter(|d| d.kind == Kind::Input)
            .collect();
        if inputs.len() > MAX_PER_KIND
            || inputs.iter().enumerate().any(|(i, d)| {
                d.id.is_empty()
                    || d.id.contains('\0')
                    || d.id.encode_utf16().count() > MAX_TEXT
                    || inputs[..i].iter().any(|old| old.id == d.id)
            })
        {
            return;
        }
        *self.inputs.borrow_mut() = inputs
            .into_iter()
            .map(|d| (d.id.clone(), d.label.clone()))
            .collect();
        self.generation.set(Some(generation));
    }
    fn candidate(&self, index: i32) -> Result<(u64, String, String), String> {
        let generation = self
            .generation
            .get()
            .filter(|n| self.epoch(*n))
            .ok_or("Verfügbare iOS-Eingänge zuerst ausdrücklich erneut prüfen.")?;
        let (uid, label) = usize::try_from(index)
            .ok()
            .and_then(|i| self.inputs.borrow().get(i).cloned())
            .ok_or("Gewählter iOS-Eingang ist nicht mehr in der geprüften Liste.")?;
        Ok((generation, uid, label))
    }
    fn editable(&self) -> Result<(), String> {
        if self
            .selection
            .lock()
            .map_err(|_| "Quellenfreigabe nicht verfügbar.")?
            .locked()
        {
            Err("Zum Ändern der iOS-Eingänge zuerst den Raum trennen.".into())
        } else {
            Ok(())
        }
    }
    /// Permission/lifecycle loss must revoke even an active room. No SDK calls
    /// here and no application-closing latch: a later fresh choice may recover.
    pub(crate) fn invalidate(&self) {
        self.generation.set(None);
        self.inputs.borrow_mut().clear();
        #[cfg(any(target_os = "ios", test))]
        self.pending.borrow_mut().take();
        self.owner.revoke_input();
        if let Ok(mut choices) = self.selection.lock() {
            if !choices.locked() {
                for index in (0..choices.len()).rev() {
                    if choices.microphone_at(index) {
                        let _ = choices.remove(index);
                    }
                }
            }
        }
    }
    pub(crate) fn reset(&self) -> Result<(), String> {
        let _busy = self.enter()?;
        self.editable()?;
        self.selection
            .lock()
            .map_err(|_| "Quellenfreigabe nicht verfügbar.")?
            .clear()?;
        self.invalidate();
        self.owner.retire()
    }
    fn install(&self, generation: u64, uid: String, label: String) -> Result<(), String> {
        if !self.epoch(generation) {
            self.invalidate();
            return Err("iOS-Eingangsprüfung unterbrochen.".into());
        }
        let result = self.owner.choose(&self.selection, uid, label);
        if result.is_err() || !self.epoch(generation) {
            self.invalidate();
            // Keep a pending/failed owner with its cached close result. There
            // is no automatic retry, replacement session or fallback device.
            let cleanup = self.owner.retire();
            return Err(result
                .err()
                .or_else(|| cleanup.err())
                .unwrap_or_else(|| "iOS-Eingangsauswahl unterbrochen. Erneut prüfen.".into()));
        }
        Ok(())
    }
    pub(crate) fn choose(&self, index: i32) -> Result<(), String> {
        let _busy = self.enter()?;
        let (generation, uid, label) = self.candidate(index)?;
        self.editable()?;
        let output = self.has_output();
        {
            let choices = self
                .selection
                .lock()
                .map_err(|_| "Quellenfreigabe nicht verfügbar.")?;
            if choices.has_microphone() || output {
                return Err("Bisherige Audiofreigabe ausdrücklich entfernen oder ersetzen.".into());
            }
        }
        self.owner.retire()?;
        self.install(generation, uid, label)
    }
    pub(crate) fn has_output(&self) -> bool {
        #[cfg(any(target_os = "ios", test))]
        {
            self.selection
                .lock()
                .is_ok_and(|choices| choices.has_ios_output())
        }
        #[cfg(not(any(target_os = "ios", test)))]
        {
            false
        }
    }
    /// No microphone snapshot, list query or SDK action belongs to this path.
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn choose_output(&self, enabled: bool) -> Result<(), String> {
        let _busy = self.enter()?;
        self.editable()?;
        let generation = self.lifecycle.interruption_count();
        if !self.epoch(generation) {
            return Err("Audiofreigabe unterbrochen.".into());
        }
        if !enabled {
            if !self.has_output() {
                return Ok(());
            }
            self.selection
                .lock()
                .map_err(|_| "Quellenfreigabe nicht verfügbar.")?
                .set_ios_output(None)?;
            self.owner.revoke();
            return self.owner.retire();
        }
        {
            let mut choices = self
                .selection
                .lock()
                .map_err(|_| "Quellenfreigabe nicht verfügbar.")?;
            if choices.has_microphone() || choices.ios_output_selected() {
                return Err("Zuerst die bisherige Audiofreigabe zurücknehmen.".into());
            }
            // A new click after the old room ended is a fresh explicit choice.
            // Its old used token must never authorize this opening.
            if choices.has_ios_output() {
                choices.set_ios_output(None)?;
            }
        }
        self.owner.retire()?;
        let result = self.owner.choose_output(&self.selection);
        if result.is_err() || !self.epoch(generation) {
            let _ = self
                .selection
                .lock()
                .map_err(|_| "Quellenfreigabe nicht verfügbar.")?
                .set_ios_output(None);
            self.owner.revoke();
            let cleanup = self.owner.retire();
            return Err(result
                .err()
                .or_else(|| cleanup.err())
                .unwrap_or_else(|| "Audiofreigabe unterbrochen.".into()));
        }
        Ok(())
    }
    #[cfg(not(any(target_os = "ios", test)))]
    pub(crate) fn choose_output(&self, _enabled: bool) -> Result<(), String> {
        Err("Reiner iOS-Audioempfang ist auf dieser Plattform nicht verfügbar.".into())
    }
    pub(crate) fn replace(&self, source: i32, device: i32) -> Result<(), String> {
        let _busy = self.enter()?;
        let (generation, uid, label) = self.candidate(device)?;
        self.editable()?;
        let index = usize::try_from(source).map_err(|_| "Aufnahmequelle nicht mehr vorhanden.")?;
        {
            let mut choices = self
                .selection
                .lock()
                .map_err(|_| "Quellenfreigabe nicht verfügbar.")?;
            if !choices.microphone_at(index) {
                return Err("Nur einen vorhandenen Mikrofoneingang ersetzen.".into());
            }
            choices.remove(index)?;
        }
        self.owner.revoke();
        self.owner.retire()?;
        self.install(generation, uid, label)
    }
    pub(crate) fn remove(&self, index: i32) -> Result<(), String> {
        let _busy = self.enter()?;
        self.editable()?;
        let index = usize::try_from(index).map_err(|_| "Aufnahmequelle nicht mehr vorhanden.")?;
        let input = {
            let mut choices = self
                .selection
                .lock()
                .map_err(|_| "Quellenfreigabe nicht verfügbar.")?;
            let input = choices.microphone_at(index);
            choices.remove(index)?;
            input
        };
        if input {
            self.owner.revoke();
            self.owner.retire()?;
        }
        Ok(())
    }
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn room_devices_supported(&self) -> bool {
        self.owner.room_devices_supported()
    }
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn room_editable(&self) -> bool {
        self.room_devices_supported()
            && !self.busy.get()
            && self.pending.borrow().is_none()
            && self
                .selection
                .lock()
                .is_ok_and(|choices| choices.ios_input_in_room())
    }
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn room_inputs(&self) -> Result<Inventory, String> {
        if !self.room_editable() {
            return Err("iOS-Eingangsauswahl wird gerade geändert.".into());
        }
        let _busy = self.enter()?;
        self.owner.room_inputs()
    }
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn stage_room_input(
        &self,
        source: Option<i32>,
        device: Option<i32>,
    ) -> Result<(), String> {
        if !self.room_editable() {
            return Err("iOS-Eingangsauswahl wird gerade geändert.".into());
        }
        let _busy = self.enter()?;
        let generation = self.lifecycle.interruption_count();
        if !self.epoch(generation) {
            return Err("iOS-Audiofreigabe unterbrochen.".into());
        }
        let source = source
            .map(usize::try_from)
            .transpose()
            .map_err(|_| "Aufnahmequelle nicht mehr vorhanden.")?;
        let device = device
            .map(|index| self.candidate(index).map(|(_, uid, label)| (uid, label)))
            .transpose()?;
        let room = self
            .selection
            .lock()
            .map_err(|_| "Quellenfreigabe nicht verfügbar.")?
            .begin_ios_input_change(source, device.is_some())?;
        *self.pending.borrow_mut() = Some(Pending {
            room,
            generation,
            device,
        });
        Ok(())
    }
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn room_change_pending(&self) -> bool {
        self.pending.borrow().is_some()
    }
    #[cfg(any(target_os = "ios", test))]
    fn pending_current(&self, pending: &Pending) -> bool {
        self.epoch(pending.generation)
            && (pending.device.is_none() || self.generation.get() == Some(pending.generation))
            && self
                .selection
                .lock()
                .is_ok_and(|choices| choices.ios_input_change_current(&pending.room))
    }
    /// Main-thread polling holds no selection or pending-state lock through
    /// native code. Finished means both old input and output have actually joined.
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn advance_room_change(&self, permitted: impl Fn() -> bool) -> Result<bool, String> {
        let _busy = self.enter()?;
        let Some(pending) = self.pending.borrow_mut().take() else {
            return Ok(true);
        };
        if !self.pending_current(&pending) {
            return Err("iOS-Audiowechsel unterbrochen. Eingänge erneut prüfen.".into());
        }
        if !self.owner.retire_room_audio()? {
            if self.pending_current(&pending) {
                self.pending.borrow_mut().replace(pending);
                return Ok(false);
            }
            return Err("iOS-Audiowechsel unterbrochen. Eingänge erneut prüfen.".into());
        }
        if (pending.device.is_some() && !permitted()) || !self.pending_current(&pending) {
            return Err("iOS-Audiowechsel unterbrochen. Eingänge erneut prüfen.".into());
        }
        let (input, output) = if let Some((uid, label)) = &pending.device {
            let input = self.owner.room_input(uid.clone()).map_err(|error| {
                if let Some(previous) = &pending.room.previous_label {
                    format!(
                        "{error} Mikrofoneingang fehlt. „{previous}“ im Eingangsmenü erneut wählen."
                    )
                } else {
                    error
                }
            })?;
            (Some((input, label.clone())), None)
        } else if pending.room.keep_output {
            (None, Some(self.owner.room_output()?))
        } else {
            (None, None)
        };
        if (input.is_some() && !permitted()) || !self.pending_current(&pending) {
            self.owner.revoke();
            return Err("iOS-Audiowechsel unterbrochen. Eingänge erneut prüfen.".into());
        }
        let result = self
            .selection
            .lock()
            .map_err(|_| "Quellenfreigabe nicht verfügbar.")?
            .finish_ios_input_change(&pending.room, input, output);
        if result.is_err() {
            self.owner.revoke();
        }
        result.map(|()| true)
    }
    pub(crate) fn shutdown(&self) {
        let output = self.has_output();
        self.closed.set(true);
        self.invalidate();
        if output {
            self.owner.revoke();
        }
        // SessionClose owns native retirement after the actual worker joins.
    }
}

#[cfg(target_os = "ios")]
impl Owner for super::scope::Native {
    fn room_devices_supported(&self) -> bool {
        true
    }
    fn room_inputs(&self) -> Result<Inventory, String> {
        super::scope::Native::room_inputs(self)
    }
    fn retire_room_audio(&self) -> Result<bool, String> {
        if self.input_released() {
            self.try_retire()
        } else {
            Ok(false)
        }
    }
    fn room_input(&self, uid: String) -> Result<Input, String> {
        super::scope::Native::room_input(self, uid)
    }
    fn room_output(&self) -> Result<Output, String> {
        super::scope::Native::room_output(self)
    }
    fn choose_output(&self, selection: &Selection) -> Result<(), String> {
        super::scope::Native::choose_output(self, selection)
    }
    fn revoke_input(&self) {
        super::scope::Native::revoke_input(self);
    }
    fn choose(&self, selection: &Selection, uid: String, label: String) -> Result<(), String> {
        self.choose_duplex(selection, uid, label)
    }
    fn revoke(&self) {
        super::scope::Native::revoke(self);
    }
    fn retire(&self) -> Result<(), String> {
        super::scope::Native::retire(self)
    }
}

#[cfg(test)]
#[path = "selection/room_tests.rs"]
mod room_tests;
#[cfg(test)]
mod tests;
