//! First-pick rendezvous on the existing choices watch, no SDK owner.
use super::*;
use crate::{
    macos_screen::room::{Channel, Lease},
    video_encoder::Settings,
};
use localtake_native_core::{Quality, recording};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Choice {
    pub(super) reserved: bool,
    origin: Option<Instant>,
    pub(super) source: Option<Spec>,
    room: Option<Lease>,
    shutdown: Option<watch::Receiver<bool>>,
    updates: Option<watch::Sender<()>>,
}
impl Choice {
    pub(super) fn reset(&mut self) {
        self.origin = None;
        self.shutdown = None;
        if let Some(room) = self.room.take() {
            room.request_close();
        }
        if let Some(Spec::MacScreen { source, .. }) = self.source.take() {
            source.request_close();
        }
        self.notify();
    }
    pub(super) fn clear(&mut self) {
        self.reset();
        self.reserved = false;
    }
    fn notify(&self) {
        if let Some(updates) = &self.updates {
            updates.send_replace(());
        }
    }
}
impl Choices {
    /// Room creation/reset reaches the existing UI bridge through a watch;
    /// no user callback, SDK work or polling runs under the selection mutex.
    pub(crate) fn macos_screen_updates(&mut self) -> watch::Receiver<()> {
        self.macos_screen
            .updates
            .get_or_insert_with(|| watch::channel(()).0)
            .subscribe()
    }
    pub(crate) fn macos_screen_reserved(&self) -> bool {
        self.macos_screen.reserved
    }
    pub(crate) fn macos_screen_channel(&self) -> Option<Channel> {
        match &self.macos_screen.source {
            Some(Spec::MacScreen { source, .. }) => Some(source.clone()),
            _ => None,
        }
    }
    pub(crate) fn release_macos_screen(&mut self) -> Result<(), String> {
        self.editable()?;
        self.macos_screen.clear();
        self.screen_requested = false;
        self.macos_screen.notify();
        Ok(())
    }
    /// Reserves a fixed layout slot only. Actual original permission still
    /// comes from a fresh Main request after this room's origin is available.
    pub(crate) fn reserve_macos_screen(&mut self) -> Result<(), String> {
        self.editable()?;
        #[cfg(any(target_os = "android", test))]
        if self.android_screen.is_some() { return Err("Nur eine Bildschirmquelle freigeben.".into()); }
        #[cfg(windows)]
        if self.screen.is_some() {
            return Err("Nur eine Bildschirmquelle freigeben.".into());
        }
        if !self.macos_screen.reserved && self.len() >= MAX_TRACKS {
            return Err(format!("Höchstens {MAX_TRACKS} Aufnahmequellen freigeben."));
        }
        self.macos_screen.reserved = true;
        self.macos_screen.notify();
        Ok(())
    }
    #[allow(dead_code)]
    pub(crate) fn macos_screen_origin(&self) -> Option<Instant> {
        self.macos_screen.origin
    }
    pub(crate) fn macos_screen_scope(
        &self,
    ) -> Option<(Instant, localtake_native_core::live::Screen)> {
        Some((self.macos_screen.origin?, self.active_screen.clone()?))
    }
    pub(crate) fn bind_macos_room(&mut self, room: &Lease) -> Result<(), String> {
        if self.macos_screen.origin != Some(room.origin()) || !self.locked || room.closing() {
            return Err("Main-Bildschirmbesitzer gehört nicht zum geöffneten Raum.".into());
        }
        if self
            .macos_screen
            .room
            .as_ref()
            .is_some_and(|old| !old.is(room))
        {
            return Err("Main-Bildschirmbesitzer ist bereits gebunden.".into());
        }
        self.macos_screen.room = Some(room.clone());
        if let Some(shutdown) = &self.macos_screen.shutdown {
            room.follow_shutdown(shutdown.clone());
        }
        Ok(())
    }
    pub(crate) fn choose_macos_screen_live(&mut self, enabled: bool) -> Result<(), String> {
        if !self.locked
            || self.macos_screen.origin.is_none()
            || !self.macos_screen.reserved
            || self.macos_screen.room.as_ref().is_none_or(|r| r.closing())
        {
            return Err("Live-Bildschirm benötigt den gebundenen Main-Raumbesitzer.".into());
        }
        let screen = self
            .active_screen
            .as_ref()
            .ok_or("Kein aktiver Bildschirmraum.")?;
        screen.set_enabled(enabled);
        Ok(())
    }
    #[allow(dead_code)]
    pub(crate) fn select_macos_screen(
        &mut self,
        source: Channel,
        settings: fn(Quality) -> Settings,
    ) -> Result<(), String> {
        let origin = self
            .macos_screen
            .origin
            .filter(|_| self.locked && self.macos_screen.reserved)
            .ok_or("Mac-Bildschirm erst für den geöffneten Raum bestätigen.")?;
        // A new Main request cannot replace a still-owned pick/capture/live
        // worker. In particular, reconfirming a consumed Channel never rearms it.
        source.available(origin).map_err(|e| e.to_string())?;
        if let Some(Spec::MacScreen { source, .. }) = &self.macos_screen.source {
            if !source.closed() {
                return Err("Vorherige Bildschirmquelle zuerst vollständig schließen.".into());
            }
        }
        self.macos_screen.source = Some(Spec::MacScreen {
            source,
            settings,
            label: "Bildschirm 1".into(),
            #[cfg(test)]
            codec: None,
        });
        if let Some(sender) = &self.active_sources {
            sender.send_replace(Arc::new(self.specs()));
        }
        self.macos_screen.notify();
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn macos_screen_codec(
        &mut self,
        factory: crate::video_encoder::macos::screen::session_fixture::Factory,
    ) {
        let Some(Spec::MacScreen { codec, .. }) = &mut self.macos_screen.source else {
            panic!("select the explicit screen first")
        };
        *codec = Some(factory);
        self.active_sources
            .as_ref()
            .unwrap()
            .send_replace(Arc::new(self.specs()));
    }
}
impl Consent {
    pub(crate) fn bind_macos_scope(&self, origin: Instant) {
        let mut choices = self.selection.lock().unwrap();
        if choices.macos_screen.reserved {
            choices.macos_screen.origin = Some(origin);
            choices.macos_screen.notify();
        }
    }
    pub(crate) async fn initial_macos_sources(
        &self,
        specs: Vec<Spec>,
        io: &mut recording::Io,
    ) -> Option<Vec<Spec>> {
        {
            let mut choices = self.selection.lock().unwrap();
            if !choices.macos_screen.reserved {
                return Some(specs);
            }
            choices.macos_screen.shutdown = Some(io.shutdown.clone());
            if let Some(room) = &choices.macos_screen.room {
                room.follow_shutdown(io.shutdown.clone());
            }
        }
        let mut sources = self.sources.clone();
        loop {
            if *io.shutdown.borrow() || io.commands.is_closed() {
                return None;
            }
            let current = sources.borrow_and_update().clone();
            if current.iter().any(|s| matches!(s, Spec::MacScreen { .. })) {
                return Some((*current).clone());
            }
            tokio::select! { biased;
                _=io.shutdown.wait_for(|s| *s)=>return None,
                result=sources.changed()=>if result.is_err(){return None;},
                command=io.commands.recv()=>match command {
                    None=>return None,
                    Some(_)=>{io.updates.send_modify(|s|s.reason="Mac-Bildschirm noch nicht bestätigt.".into());},
                },
            }
        }
    }
    pub(crate) async fn close_macos_sources(&self) {
        let (source, room) = {
            let mut choices = self.selection.lock().unwrap();
            // Close admission under the same lock used by selection before
            // waiting. No final pick can sneak past the room's lease barrier.
            choices.macos_screen.origin = None;
            (
                choices.macos_screen.source.clone(),
                choices.macos_screen.room.clone(),
            )
        };
        if let Some(Spec::MacScreen { source, .. }) = &source {
            source.request_close();
        }
        if let Some(room) = &room {
            room.request_close();
        }
        if let Some(Spec::MacScreen { source, .. }) = source {
            let _ = source.close_room().await;
        }
        if let Some(room) = room {
            let _ = room.close().await;
        }
    }
}
