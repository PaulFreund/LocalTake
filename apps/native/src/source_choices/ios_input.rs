//! Explicit iOS input choices and the exact room identity of a queued change.
use super::*;
use crate::ios_audio::scope::{Input, Output, Room};

pub(crate) struct InputChange {
    room: watch::Receiver<Arc<Vec<Spec>>>,
    slot: Option<usize>,
    previous_live: Option<(bool, bool)>,
    pub(crate) previous_label: Option<String>,
    pub(crate) keep_output: bool,
}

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
        let choice = self.ios_input_entry(input, label, None)?;
        self.entries.push(choice);
        Ok(())
    }
    fn ios_input_entry(
        &mut self,
        input: Input,
        label: String,
        slot: Option<usize>,
    ) -> Result<Choice, String> {
        let mut choice = Self::choice(Kind::Input, input.input_id().to_owned(), label)?;
        choice.device_slot = Some(slot.unwrap_or_else(|| self.device_slot(Kind::Input, None)));
        choice.spec = input.unbound_spec();
        choice.ios_input = Some(input);
        Ok(choice)
    }
    pub(super) fn is_ios_input(&self, index: usize) -> bool {
        self.entries
            .get(index)
            .is_some_and(|entry| entry.ios_input.is_some())
    }
    pub(crate) fn ios_input_in_room(&self) -> bool {
        self.locked && self.active_sources.is_some()
    }
    pub(crate) fn begin_ios_input_change(
        &mut self,
        index: Option<usize>,
        adding: bool,
    ) -> Result<InputChange, String> {
        let room = self
            .active_sources
            .as_ref()
            .filter(|_| self.locked)
            .ok_or("Die iOS-Audiofreigabe dieses Raums ist beendet.")?
            .subscribe();
        let (slot, previous_live) = if let Some(index) = index {
            if !self.is_ios_input(index) {
                return Err("Nur den vorhandenen iOS-Mikrofoneingang auswählen.".into());
            }
            (
                self.entries[index].device_slot,
                Some((
                    self.audio_requested,
                    self.active_audio
                        .as_ref()
                        .is_some_and(|audio| audio.state().enabled),
                )),
            )
        } else {
            if !adding || self.has_microphone() {
                return Err(
                    "Den vorhandenen Mikrofoneingang ausdrücklich ersetzen oder entfernen.".into(),
                );
            }
            if self.len() >= MAX_TRACKS {
                return Err(format!("Höchstens {MAX_TRACKS} Aufnahmequellen freigeben."));
            }
            (None, None)
        };
        let previous_label = index.map(|index| self.entries[index].label.clone());
        let keep_output = self.pause_ios_room_playback();
        if let Some(index) = index {
            self.remove_entry(index, true)?;
        }
        self.active_ios_output.take();
        self.ios_output.take();
        Ok(InputChange {
            room,
            slot,
            previous_live,
            previous_label,
            keep_output,
        })
    }
    pub(crate) fn ios_input_change_current(&self, change: &InputChange) -> bool {
        self.locked
            && self
                .active_sources
                .as_ref()
                .is_some_and(|sender| sender.subscribe().same_channel(&change.room))
    }
    pub(crate) fn finish_ios_input_change(
        &mut self,
        change: &InputChange,
        input: Option<(Input, String)>,
        output: Option<Output>,
    ) -> Result<(), String> {
        if !self.ios_input_change_current(change)
            || self.has_microphone()
            || self.ios_output.is_some()
        {
            return Err("Die iOS-Audioauswahl gehört nicht mehr zur aktiven Raumfreigabe.".into());
        }
        if let Some((input, label)) = input {
            if self.len() >= MAX_TRACKS {
                return Err(format!("Höchstens {MAX_TRACKS} Aufnahmequellen freigeben."));
            }
            let mut choice = self.ios_input_entry(input, label, change.slot)?;
            let room = Self::bind_ios_input(&mut choice, &mut self.active_ios_inputs).unwrap();
            self.bind_changed_ios_playback(&room, false);
            self.entries.push(choice);
            if let Some((requested, enabled)) = change.previous_live {
                self.audio_requested = requested;
                if let Some(audio) = &self.active_audio {
                    audio.set_enabled(enabled);
                }
            } else {
                self.chosen_for_room(Kind::Input, true);
            }
            self.publish_sources();
        } else if let Some(mut output) = output {
            let room = output.bind();
            self.bind_changed_ios_playback(&room, true);
            self.active_ios_output = Some(room);
            self.ios_output = Some(output);
        }
        Ok(())
    }
    pub(super) fn bind_ios_inputs(&mut self) -> Vec<Arc<Room>> {
        let rooms = &mut self.active_ios_inputs;
        self.entries
            .iter_mut()
            .filter_map(|entry| Self::bind_ios_input(entry, rooms))
            .collect()
    }
    fn bind_ios_input(entry: &mut Choice, rooms: &mut Vec<Weak<Room>>) -> Option<Arc<Room>> {
        let room = entry.ios_input.as_mut()?.bind_for_room();
        entry.spec = room.scoped_spec();
        rooms.retain(|bound| bound.strong_count() != 0);
        rooms.push(Arc::downgrade(&room));
        Some(room)
    }
    pub(super) fn revoke_ios_inputs(&mut self) {
        for room in self
            .active_ios_inputs
            .drain(..)
            .filter_map(|room| room.upgrade())
        {
            room.revoke();
        }
    }
}
