//! A fixed original slot; only the exact Main grant can supply its room source.
use super::super::android_screen_frame::{
    authority::Lease, room::Channel, stream::original::Consent as OriginalConsent,
};
use super::*;
use localtake_native_core::recording;
use std::time::Instant;

pub(super) struct Choice {
    pub(super) lease: Lease,
    pub(super) source: Option<Spec>,
    pub(super) origin: Option<Instant>,
    pub(super) closed: bool,
    pub(super) original_slot: bool,
    prepared: bool,
    shutdown: Option<watch::Receiver<bool>>,
}
impl Choice {
    fn open(&self) -> bool {
        !self.closed
            && self.origin.is_some()
            && self
                .shutdown
                .as_ref()
                .is_none_or(|s| s.has_changed().is_ok() && !*s.borrow())
    }
    fn retired_slot(&self) -> bool {
        !self.closed
            && self.origin.is_some()
            && self.lease.released()
            && self.source.as_ref().is_none_or(|s| {
                matches!(s,
                Spec::AndroidScreen { source, .. } if source.completion().is_some())
            })
    }
}
impl Drop for Choice {
    fn drop(&mut self) {
        self.lease.request_close();
    }
}
impl Choices {
    pub(crate) fn android_screen_live_available(&self) -> bool {
        self.android_screen.as_ref().is_some_and(|c| {
            c.prepared
                && (!c.original_slot || c.lease.admitted())
                && !c.lease.closing()
                && (!self.locked || c.open())
        })
    }
    fn reset_android_screen_live(&mut self) {
        self.screen_requested = false;
        if let Some(Spec::AndroidScreen { source, .. }) =
            self.android_screen.as_ref().and_then(|c| c.source.as_ref())
        {
            source.set_live_allowed(false);
        }
        if let Some(screen) = &self.active_screen {
            screen.set_enabled(false);
        }
    }
    pub(crate) fn retire_android_screen_live(&mut self, lease: &Lease) {
        if self.android_screen_is(lease) {
            self.reset_android_screen_live();
        }
    }
    pub(crate) fn choose_android_screen_live(&mut self, enabled: bool) -> Result<(), String> {
        if !self.android_screen_live_available() {
            self.reset_android_screen_live();
            return Err("Android-Bildschirm zuerst auswählen und Live ausdrücklich freigeben. Im Raum wird keine Originalfreigabe ergänzt.".into());
        }
        self.screen_requested = enabled;
        if let Some(Spec::AndroidScreen { source, .. }) =
            self.android_screen.as_ref().and_then(|c| c.source.as_ref())
        {
            source.set_live_allowed(enabled);
        }
        if let Some(screen) = &self.active_screen {
            screen.set_enabled(enabled);
        }
        Ok(())
    }
    pub(crate) fn reserve_android_screen(&mut self, lease: Lease) -> Result<(), String> {
        OriginalConsent::granted(lease.revision(), true, true, true).map_err(|e| e.to_string())?;
        if !lease.admitted() {
            return Err("Android-Originalfreigabe fehlt.".into());
        }
        self.reserve_android(lease, true)
    }
    pub(crate) fn reserve_android_live(&mut self, lease: Lease) -> Result<(), String> {
        if lease.admitted() || !(1..=9_007_199_254_740_991).contains(&lease.revision()) {
            return Err("Android-Livefreigabe nicht mehr aktuell.".into());
        }
        self.reserve_android(lease, false)
    }
    fn reserve_android(&mut self, lease: Lease, original_slot: bool) -> Result<(), String> {
        self.editable()?;
        if self.android_screen.is_some() || lease.closing() || lease.origin().is_some() {
            return Err("Vorherige Android-Bildschirmfreigabe zuerst vollständig beenden.".into());
        }
        #[cfg(windows)]
        if self.screen.is_some() {
            return Err("Nur eine Bildschirmquelle freigeben.".into());
        }
        #[cfg(any(target_os = "macos", test))]
        if self.macos_screen.reserved {
            return Err("Nur eine Bildschirmquelle freigeben.".into());
        }
        if self.len() >= MAX_TRACKS {
            return Err(format!("Höchstens {MAX_TRACKS} Aufnahmequellen freigeben."));
        }
        self.android_screen = Some(Choice {
            lease,
            source: None,
            origin: None,
            closed: false,
            original_slot,
            prepared: true,
            shutdown: None,
        });
        self.screen_requested = false;
        Ok(())
    }
    /// Keep the consumed source in its fixed layout slot until a fresh source
    /// is ready. Neither a timeout nor exceptional Main exit permits reuse.
    pub(crate) fn android_screen_can_choose(&self) -> bool {
        self.locked
            && self
                .android_screen
                .as_ref()
                .is_some_and(|c| c.open() && c.retired_slot())
    }
    pub(crate) fn begin_android_replacement(&mut self, lease: Lease) -> Result<(), String> {
        if !(1..=9_007_199_254_740_991).contains(&lease.revision()) {
            return Err("Android-Freigaberevision ungültig.".into());
        }
        if !self.locked
            || self
                .android_screen
                .as_ref()
                .is_none_or(|c| !c.retired_slot())
            || lease.closing()
            || lease.admitted()
            || lease.origin().is_some()
        {
            return Err("Vorherige Android-Freigabe und Dienst zuerst vollständig beenden.".into());
        }
        let current = self.android_screen.as_mut().unwrap();
        if !lease.bind(current.origin.unwrap()) {
            return Err("Android-Raum wird geschlossen.".into());
        }
        // Shutdown may change independently while Main posts the OS request.
        // Retain that exact positive attempt for close, then cancel it. Never
        // discard its barrier or panic because the watch changed under lock.
        if !current.open() {
            lease.request_close();
        }
        current.lease = lease;
        current.prepared = false;
        self.reset_android_screen_live();
        Ok(())
    }
    pub(crate) fn android_screen_candidate(&self, lease: &Lease) -> bool {
        self.android_screen.as_ref().is_some_and(|c| {
            c.lease.is(lease)
                && !lease.closing()
                && !c.closed
                && if self.locked {
                    c.original_slot && c.open() && lease.origin() == c.origin
                } else {
                    c.origin.is_none() && c.source.is_none()
                }
        })
    }
    pub(crate) fn admit_android_screen(&mut self, lease: &Lease) -> Result<(), String> {
        if !self.android_screen_candidate(lease) || !lease.admit() {
            return Err("Android-Original benötigt die ausdrückliche Freigabe vor dem Raumöffnen oder einen reservierten Originalplatz.".into());
        }
        self.android_screen.as_mut().unwrap().original_slot = true;
        Ok(())
    }
    pub(crate) fn android_screen_prepared(&mut self, lease: &Lease) {
        if let Some(c) = &mut self.android_screen
            && c.lease.is(lease)
            && !lease.closing()
        {
            c.prepared = true;
        }
    }
    pub(crate) fn android_live_only_is(&self, lease: &Lease) -> bool {
        self.android_screen
            .as_ref()
            .is_some_and(|c| c.lease.is(lease) && !c.original_slot && c.open() && !lease.closing())
    }
    pub(crate) fn android_screen_is(&self, lease: &Lease) -> bool {
        self.android_screen
            .as_ref()
            .is_some_and(|c| c.lease.is(lease))
    }
    pub(crate) fn release_android_screen(&mut self, lease: &Lease) -> Result<(), String> {
        self.editable()?;
        if self.android_screen_is(lease) && lease.released() {
            self.android_screen.take();
        }
        Ok(())
    }
    pub(crate) fn select_android_screen(
        &mut self,
        lease: &Lease,
        channel: &Channel,
    ) -> Result<(), String> {
        let current = self
            .android_screen
            .as_mut()
            .filter(|c| c.lease.is(lease))
            .ok_or("Android-Bildschirmfreigabe nicht mehr aktuell.")?;
        if !self.locked
            || !current.open()
            || current.original_slot != lease.admitted()
            || current.original_slot != channel.original_allowed()
            || lease.closing()
            || lease.origin() != Some(channel.origin())
            || lease.revision() != channel.revision()
            || !channel.available()
            || current.source.as_ref().is_some_and(|s| {
                !matches!(s,
                Spec::AndroidScreen { source, .. } if source.completion().is_some())
            })
        {
            return Err("Android-Bildschirm passt nicht zum geöffneten Raum.".into());
        }
        if let Some(screen) = &self.active_screen {
            channel
                .bind_live(screen.clone(), current.origin.unwrap())
                .map_err(|e| e.to_string())?;
        }
        current.source = Some(Spec::AndroidScreen {
            source: channel.clone(),
            label: "Bildschirm 1".into(),
            #[cfg(test)]
            codec: None,
        });
        channel.set_live_allowed(self.screen_requested);
        if channel.original_allowed()
            && let Some(sender) = &self.active_sources
        {
            sender.send_replace(Arc::new(self.specs()));
        }
        Ok(())
    }
}
impl Consent {
    pub(crate) fn bind_android_scope(&self, origin: Instant) {
        if let Some(choice) = &mut self.selection.lock().unwrap().android_screen
            && !choice.closed
            && choice.origin.is_none()
            && choice.lease.bind(origin)
        {
            choice.origin = Some(origin);
        }
    }
    pub(crate) async fn initial_android_sources(
        &self,
        specs: Vec<Spec>,
        io: &mut recording::Io,
    ) -> Option<Vec<Spec>> {
        let lease = self
            .selection
            .lock()
            .unwrap()
            .android_screen
            .as_mut()
            .map(|c| {
                c.shutdown = Some(io.shutdown.clone());
                (c.lease.clone(), c.original_slot)
            });
        let Some((lease, original_slot)) = lease else {
            return Some(specs);
        };
        if !original_slot {
            return (!*io.shutdown.borrow() && !io.commands.is_closed() && !lease.closing())
                .then_some(specs);
        }
        let mut sources = self.sources.clone();
        loop {
            if *io.shutdown.borrow() || io.commands.is_closed() || lease.closing() {
                return None;
            }
            let current = sources.borrow_and_update().clone();
            if current
                .iter()
                .any(|s| matches!(s, Spec::AndroidScreen { .. }))
            {
                return Some((*current).clone());
            }
            tokio::select! { biased;
                _=io.shutdown.wait_for(|s| *s)=>return None,
                result=sources.changed()=>if result.is_err(){return None;},
                command=io.commands.recv()=>match command {
                    None=>return None,
                    Some(_)=>io.updates.send_modify(|s|s.reason="Android-Bildschirm wird an diesen Raum übergeben.".into()),
                },
                _=lease.wait_closing()=>return None,
            }
        }
    }
    pub(crate) async fn close_android_sources(&self) {
        // Close admission under the same lock used by a pending replacement.
        // Its picker/SDK/service barrier is included even before authorization.
        let choice = {
            let mut choices = self.selection.lock().unwrap();
            if choices.android_screen.is_some() {
                choices.reset_android_screen_live();
            }
            choices.android_screen.as_mut().map(|c| {
                c.closed = true;
                (c.lease.clone(), c.source.clone())
            })
        };
        if let Some((lease, source)) = choice {
            lease.request_close();
            if let Some(Spec::AndroidScreen { source, .. }) = source {
                let _ = source.close_room().await;
            }
            // Normal Main remains alive through the separate Java acknowledgement.
            lease.close().await;
        }
    }
}
#[cfg(test)]
#[path = "android_screen/live_only_tests.rs"]
mod live_only_tests;
