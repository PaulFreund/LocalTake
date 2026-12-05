//! Explicit scoped Mac input; generic platform factories remain disabled.
use super::*;
use crate::audio_source::macos_input::{Input, Room};
impl Choices {
    pub(crate) fn set_mac_input(
        &mut self,
        index: Option<usize>,
        input: Input,
        label: String,
    ) -> Result<(), String> {
        self.scoped_device_editable()?;
        if !input.ready() {
            return Err("Mac-Mikrofonwahl ist nicht mehr gültig. Eingang neu auswählen.".into());
        }
        if let Some(index) = index {
            if self
                .entries
                .get(index)
                .is_none_or(|s| s.kind != Kind::Input || s.mac_input.is_none())
            {
                return Err("Nur einen vorhandenen Mikrofoneingang ersetzen.".into());
            }
        } else if self.len() >= MAX_TRACKS {
            return Err(format!("Höchstens {MAX_TRACKS} Aufnahmequellen freigeben."));
        }
        if self
            .entries
            .iter()
            .enumerate()
            .any(|(i, s)| Some(i) != index && s.kind == Kind::Input)
        {
            return Err(
                "Auf macOS zuerst den bisherigen Mikrofoneingang entfernen oder ersetzen.".into(),
            );
        }
        let mut choice = Self::choice(Kind::Input, input.id().to_owned(), label)?;
        choice.device_slot = Some(self.device_slot(Kind::Input, index));
        choice.spec = input.unbound_spec();
        choice.mac_input = Some(input);
        if self.active_sources.is_some() {
            Self::bind_mac_input(&mut choice, &mut self.active_mac_inputs);
        }
        let first = index.is_none();
        if let Some(index) = index {
            self.entries[index] = choice;
        } else {
            self.entries.push(choice);
        }
        self.chosen_for_room(Kind::Input, first);
        self.publish_sources();
        Ok(())
    }
    /// Local lobby level check of the chosen Mac input (see Input::preview_live).
    pub(crate) fn preview_mac_input(&self) -> Option<crate::audio_source::LiveFactory> {
        self.entries
            .iter()
            .find_map(|s| s.mac_input.as_ref())
            .filter(|i| i.ready())
            .map(Input::preview_live)
    }
    pub(crate) fn revoke_mac_inputs(&self) {
        for room in self.active_mac_inputs.iter().filter_map(Weak::upgrade) {
            room.revoke();
        }
        for input in self.entries.iter().filter_map(|s| s.mac_input.as_ref()) {
            input.revoke();
        }
    }
    pub(super) fn mac_inputs_ready(&self) -> bool {
        self.entries
            .iter()
            .filter_map(|s| s.mac_input.as_ref())
            .all(Input::ready)
    }
    pub(super) fn bind_mac_inputs(&mut self) {
        for choice in &mut self.entries {
            Self::bind_mac_input(choice, &mut self.active_mac_inputs);
        }
    }
    fn bind_mac_input(choice: &mut Choice, rooms: &mut Vec<Weak<Room>>) {
        if let Some(input) = &mut choice.mac_input {
            let room = input.bind_for_room();
            rooms.retain(|bound| bound.strong_count() != 0);
            rooms.push(Arc::downgrade(&room));
            choice.spec = room.scoped_spec();
        }
    }
}
