//! Staged explicit iOS selection. The normal device UI remains gated until its
//! SDK/runtime checks and shared audio-session routing are available.
use super::*;
use crate::ios_audio::scope::{Input, Room};
impl Choices {
    pub(crate) fn add_ios_input(&mut self, input: Input, label: String) -> Result<(), String> {
        self.editable()?;
        if self.ios_output.is_some() {
            return Err("Zuerst die reine Empfangsfreigabe zurücknehmen.".into());
        }
        if self.entries.iter().any(|entry| entry.kind == Kind::Input) {
            return Err("Zuerst den bisherigen Mikrofoneingang entfernen.".into());
        }
        if self.len() >= MAX_TRACKS {
            return Err(format!("Höchstens {MAX_TRACKS} Aufnahmequellen freigeben."));
        }
        let mut choice = Self::choice(Kind::Input, input.input_id().to_owned(), label)?;
        choice.spec = input.unbound_spec();
        choice.ios_input = Some(input);
        self.entries.push(choice);
        Ok(())
    }
    pub(super) fn bind_ios_inputs(&mut self) -> Vec<Room> {
        self.entries
            .iter_mut()
            .filter_map(|entry| {
                let room = entry.ios_input.as_mut()?.bind();
                entry.spec = room.spec();
                Some(room)
            })
            .collect()
    }
}
