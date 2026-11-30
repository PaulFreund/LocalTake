//! Inert room rendezvous. No SDK calls or Main callbacks under Choices' mutex.
use super::*;
use crate::ios_screen::{Phase, room::Lease};
use localtake_native_core::Lifecycle;
use std::time::Instant;

#[derive(Default)]
pub(super) struct Choice {
    lifecycle: Option<Lifecycle>,
    pub(super) room: Option<Lease>,
    unlock_after_join: bool,
}
impl Choices {
    pub(crate) fn install_ios_screen_service(
        &mut self,
        lifecycle: Lifecycle,
    ) -> Result<(), String> {
        self.editable()?;
        if self.ios_screen.lifecycle.is_some() {
            return Err("Bildschirmbesitzer ist bereits eingerichtet.".into());
        }
        self.ios_screen.lifecycle = Some(lifecycle);
        Ok(())
    }
    pub(crate) fn ios_screen_room(&self) -> Option<Lease> {
        self.ios_screen.room.clone()
    }
    pub(super) fn ios_screen_ready(&self) -> bool {
        self.ios_screen
            .room
            .as_ref()
            .is_none_or(|r| r.ended() && r.original().ended())
    }
    /// Private original attempt, still unregistered in normal UI. It authorizes
    /// only this inert room completion binding; no live feed is enabled here.
    pub(crate) fn authorize_ios_original(&self, room: &Lease) -> Result<(), String> {
        if !self.locked
            || !self.ios_screen.room.as_ref().is_some_and(|r| r.is(room))
            || room.progress() != Phase::Starting
            || !room.original().available()
            || self.active_screen.is_none()
        {
            return Err("Original-Bildschirm benötigt den aktuellen geöffneten Raum.".into());
        }
        #[cfg(windows)]
        if self.screen.is_some() {
            return Err("Nur eine Bildschirmquelle freigeben.".into());
        }
        #[cfg(any(target_os = "macos", test))]
        if self.macos_screen.reserved {
            return Err("Nur eine Bildschirmquelle freigeben.".into());
        }
        #[cfg(any(target_os = "android", test))]
        if self.android_screen.is_some() {
            return Err("Nur eine Bildschirmquelle freigeben.".into());
        }
        Ok(())
    }
    /// Private explicit action; no normal UI callback calls this before real
    /// Apple source/color/extent qualification. One attempt per frozen room.
    pub(crate) fn authorize_ios_screen(&mut self, room: &Lease) -> Result<(), String> {
        if !self.locked
            || !self.ios_screen.room.as_ref().is_some_and(|r| r.is(room))
            || room.progress() != Phase::Starting
            || !room.original().available()
        {
            return Err("Bildschirmfreigabe benötigt den aktuellen geöffneten Raum.".into());
        }
        let screen = self
            .active_screen
            .as_ref()
            .ok_or("Kein aktiver Bildschirmraum.")?;
        // Exactly one screen source, including portable cross-platform tests.
        #[cfg(windows)]
        if self.screen.is_some() {
            return Err("Nur eine Bildschirmquelle freigeben.".into());
        }
        #[cfg(any(target_os = "macos", test))]
        if self.macos_screen.reserved {
            return Err("Nur eine Bildschirmquelle freigeben.".into());
        }
        #[cfg(any(target_os = "android", test))]
        if self.android_screen.is_some() {
            return Err("Nur eine Bildschirmquelle freigeben.".into());
        }
        screen.set_enabled(true);
        self.screen_requested = true;
        Ok(())
    }
    pub(super) fn pause_ios_screen(&self) -> Result<(), String> {
        if !self.locked || !self.screen_requested {
            return Err("Bildschirm erneut im geöffneten Raum ausdrücklich freigeben.".into());
        }
        if let Some(room) = &self.ios_screen.room {
            room.request_close();
        }
        if let Some(screen) = &self.active_screen {
            screen.set_enabled(false);
        }
        Ok(())
    }
    pub(crate) fn finish_ios_screen(&mut self, room: &Lease) {
        if !self.ios_screen.room.as_ref().is_some_and(|r| r.is(room)) {
            return;
        }
        if let Some(screen) = &self.active_screen {
            screen.set_enabled(false);
        }
        self.screen_requested = false;
        if self.ios_screen.unlock_after_join && room.ended() && room.original().ended() {
            self.ios_screen.unlock_after_join = false;
            self.ios_screen.room = None;
            self.locked = false;
        }
    }
    pub(super) fn clear_ios_screen(&mut self) -> Result<(), String> {
        if let Some(room) = &self.ios_screen.room {
            room.request_close();
            if !room.ended() || !room.original().ended() {
                return Err("Bildschirmfreigabe wird vollständig beendet …".into());
            }
        }
        self.ios_screen.room = None;
        self.ios_screen.unlock_after_join = false;
        Ok(())
    }
}
impl Consent {
    pub(crate) fn bind_ios_screen_scope(&mut self, origin: Instant) {
        let mut choices = self.selection.lock().unwrap();
        if self.ios_screen.is_some() {
            return;
        }
        if let (Some(lifecycle), Some(screen)) = (&choices.ios_screen.lifecycle, &self.screen) {
            let room = Lease::new(screen.clone(), origin, lifecycle.clone());
            choices.ios_screen.room = Some(room.clone());
            choices.ios_screen.unlock_after_join = false;
            self.ios_screen = Some(room);
        }
    }
    pub(crate) async fn close_ios_screen(&self) -> crate::ios_screen::Result<()> {
        match &self.ios_screen {
            Some(room) => {
                // Revoke both before waiting for either; source completion is
                // separate from the existing live lease and identity unlock.
                room.request_close();
                let live = room.close().await;
                let original = room.original().close().await;
                live.and(original)
            }
            None => Ok(()),
        }
    }
    pub(super) fn retire_ios_screen(&self, choices: &mut Choices, other_pending: bool) -> bool {
        let Some(room) = &self.ios_screen else {
            return false;
        };
        room.request_close();
        let pending = !room.ended() || !room.original().ended();
        if choices.ios_screen.room.as_ref().is_some_and(|r| r.is(room)) {
            // An exceptionally dropped recorder cannot unlock before Main has
            // joined both owners, or erase another pending playback barrier.
            choices.ios_screen.unlock_after_join = pending && !other_pending;
            if !pending {
                choices.ios_screen.room = None;
            }
        }
        pending
    }
}
