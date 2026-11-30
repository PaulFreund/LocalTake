//! Original admission is a separate user action after preview retirement.
use super::*;
impl<P: Platform> ScreenUi<P> {
    pub(super) fn native_empty(&self) -> bool {
        self.owner.borrow().is_none()
            && self.construction.borrow().is_none()
            && self.channel.borrow().is_none()
    }
    pub(super) fn authorize(self: &Rc<Self>) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        if self.closing.get()
            || self.retiring.get()
            || self.pausing.get()
            || !self.selected.get()
            || !self.candidate()
            || self.consent.get().is_some()
            || self.lifecycle.is_suspended()
            || app.get_busy()
            || app.get_folder_picker_open()
            || app.get_document_export_active()
            || app.get_microphone_permission_pending()
            || app.get_camera_permission_pending()
        {
            return;
        }
        let revision = self
            .lease
            .borrow()
            .as_ref()
            .map_or(self.next_revision.get(), Lease::revision);
        if Consent::granted(
            revision,
            true,
            app.get_android_screen_sdr_accepted(),
            app.get_android_screen_timing_accepted(),
        )
        .is_err()
        {
            self.status("SDR-Bildpuffer und Fertigstellungszeit zuerst ausdrücklich bestätigen.");
            return;
        }
        let size = self
            .owner
            .borrow()
            .as_ref()
            .and_then(|o| o.wait_prepared(Instant::now()).ok().flatten());
        if size
            .is_none_or(|(w, h)| Profile::new(w, h, localtake_native_core::Quality::P2160).is_err())
        {
            self.status("Android-Bildschirm passt unverändert nicht in das Originalprofil.");
            return;
        }
        if self.lease.borrow().is_none() {
            self.next_revision.set(revision + 1);
        }
        self.consent.set(Some(revision));
        self.clear_image();
        if let Some(consumer) = self.consumer.borrow().as_ref() {
            consumer.request_close();
            self.pausing.set(true);
        }
        self.status("Vorschau wird vor der Originalfreigabe vollständig pausiert …");
        self.poll();
        self.watch();
    }
    pub(super) fn poll_original(self: &Rc<Self>) {
        let finished = self
            .construction
            .borrow()
            .as_ref()
            .is_some_and(JoinHandle::is_finished);
        if finished {
            let job = self.construction.borrow_mut().take().unwrap();
            match job.join() {
                Ok(Ok(channel)) => {
                    // Retain even rejected results until their actual native join.
                    *self.channel.borrow_mut() = Some(channel.clone());
                    let result = self
                        .lease
                        .borrow()
                        .as_ref()
                        .map(|lease| {
                            self.selection
                                .lock()
                                .unwrap()
                                .select_android_screen(lease, &channel)
                        })
                        .unwrap_or_else(|| {
                            Err("Android-Bildschirmfreigabe wurde zurückgenommen.".into())
                        });
                    if let Err(reason) = result {
                        self.retire(reason);
                    } else {
                        self.status(if channel.original_allowed() {
                            "Android-Bildschirm für eine Raumaufnahme bereit. Screen live separat erlauben; es kann bereits vor der Aufnahme senden."
                        } else {
                            "Bildschirm nur für Raum-Live bereit. Keine Originalspur. Für Originale die Quelle vor einem neuen Raum getrennt freigeben."
                        });
                    }
                }
                Ok(Err(reason)) => self.retire(reason.to_string()),
                Err(_) => self.retire(
                    "Android-Bildschirmübergabe fehlgeschlagen. Abschluss wird abgewartet.",
                ),
            }
        }
        let done = self.channel.borrow().as_ref().and_then(Channel::poll_join);
        if let Some(done) = done {
            if !done.actual_producer_thread_joined
                || !done.owner.is_some_and(|c| c.actual_owner_thread_joined)
            {
                self.status(
                    "Android-Bildschirmabschluss nicht bestätigt. Freigabe bleibt gesperrt.",
                );
                return;
            }
            self.channel.borrow_mut().take();
            if let Some(lease) = self.lease.borrow().as_ref() {
                lease.native_joined();
            }
            self.retire(done.end.err().map(|e| e.to_string()).unwrap_or_else(|| {
                "Bildschirmquelle beendet. Android-Freigabe wird vollständig geschlossen …".into()
            }));
        }
        if self.retiring.get() {
            return;
        }
        if let Some(revision) = self.consent.get()
            && self.consumer.borrow().is_none()
            && !self.pausing.get()
        {
            let pending = self.lease.borrow().clone();
            let lease = pending.clone().or_else(|| {
                self.owner
                    .borrow()
                    .as_ref()
                    .map(|o| Lease::new(revision, o.stop_control()))
            });
            let Some(lease) = lease else {
                self.retire("Bildschirmfreigabe nicht mehr verfügbar.");
                return;
            };
            let result = if pending.is_some() {
                self.selection.lock().unwrap().admit_android_screen(&lease)
            } else {
                self.selection
                    .lock()
                    .unwrap()
                    .reserve_android_screen(lease.clone())
            };
            self.consent.set(None);
            match result {
                Ok(()) => {
                    *self.lease.borrow_mut() = Some(lease);
                    self.status("Bildschirm für eine Raumaufnahme freigegeben. Quelle startet erst zur geplanten Aufnahmezeit.");
                    if let Some(app) = self.app.upgrade() {
                        device_ui::render_selection(&app, &self.selection);
                    }
                }
                Err(reason) => {
                    self.retire(reason);
                    return;
                }
            }
        }
        let scope = self
            .lease
            .borrow()
            .as_ref()
            .filter(|l| l.admitted() || self.selection.lock().unwrap().android_live_only_is(l))
            .and_then(|l| l.origin().map(|origin| (l.clone(), origin)));
        if let Some((lease, origin)) = scope
            && self.owner.borrow().is_some()
            && self.construction.borrow().is_none()
            && self.selected.get()
        {
            if lease.closing() || !self.selection.lock().unwrap().android_screen_is(&lease) {
                self.retire("Bildschirmfreigabe nicht mehr aktuell.");
                return;
            }
            if self.consumer.borrow().is_some() {
                self.pause();
                self.status("Lokale Vorschau wird vor der Raumübergabe vollständig pausiert …");
                return;
            }
            if self.pausing.get() {
                return;
            }
            // A failed OS thread spawn must not drop/join Owner on Main. Keep
            // a slot here; only the successfully started job takes that Owner.
            let slot = Arc::new(Mutex::new(self.owner.borrow_mut().take()));
            let work = slot.clone();
            let revision = lease.revision();
            let consent = lease
                .admitted()
                .then(|| Consent::granted(revision, true, true, true).expect("explicit admission"));
            match std::thread::Builder::new()
                .name("localtake-android-screen-handover".into())
                .spawn(move || {
                    let owner = work.lock().unwrap().take().expect("one construction");
                    match consent {
                        Some(consent) => Channel::spawn(owner, origin, consent),
                        None => Channel::spawn_live(owner, origin, revision),
                    }
                }) {
                Ok(job) => *self.construction.borrow_mut() = Some(job),
                Err(_) => {
                    *self.owner.borrow_mut() = slot.lock().unwrap().take();
                    self.retire("Android-Bildschirmübergabe konnte nicht gestartet werden.");
                }
            }
        }
    }
}
