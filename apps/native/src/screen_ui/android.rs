//! Exact Main grant, explicit preview/original decisions and room rendezvous.
//! Main keeps pumping through native joins and Java's service acknowledgement.
use super::{
    StudioWindow,
    android_screen_frame::{
        self as capture,
        authority::Lease,
        owner::{Consumer, Delivery, Error, Owner},
        preview::thumbnail,
        room::Channel,
        stream::{Profile, original::Consent},
    },
    device_ui,
    session_close::SessionClose,
    source_choices::Selection,
};
use localtake_native_core::Lifecycle;
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};
#[path = "android/live_only.rs"]
mod live_only;
#[path = "android/original.rs"]
mod original;
#[cfg(target_os = "android")]
use super::{android_lifecycle::Event, android_platform};
#[cfg(test)]
#[path = "android/tests.rs"]
mod tests;

#[cfg(target_os = "android")]
thread_local! { static UI: RefCell<std::rc::Weak<ScreenUi<Native>>> = const { RefCell::new(std::rc::Weak::new()) }; }
pub(crate) trait Platform: 'static {
    fn available(&self) -> bool;
    fn request(&self) -> Result<i64, capture::Error>;
    fn status(&self, token: i64) -> Option<i32>;
    fn cancel(&self, token: i64);
    fn claim(&self, token: i64) -> Result<Owner, Error>;
}
#[cfg(target_os = "android")]
pub(crate) struct Native(Option<capture::projection::Access>);
#[cfg(target_os = "android")]
impl Platform for Native {
    fn available(&self) -> bool {
        self.0.is_some() && android_platform::api_level().is_some_and(|api| api >= 34)
    }
    fn request(&self) -> Result<i64, capture::Error> {
        self.0.as_ref().ok_or(capture::Error::Native)?.request()
    }
    fn status(&self, token: i64) -> Option<i32> {
        self.0.as_ref()?.status(token).ok()
    }
    fn cancel(&self, token: i64) {
        if let Some(a) = &self.0 {
            let _ = a.cancel(token);
        }
    }
    fn claim(&self, token: i64) -> Result<Owner, Error> {
        self.0
            .as_ref()
            .ok_or(Error::Capture(capture::Error::Native))?
            .ready(token)
            .map_err(Error::Capture)
            .and_then(Owner::claim)
    }
}
pub(crate) struct ScreenUi<P: Platform> {
    app: slint::Weak<StudioWindow>,
    platform: P,
    request: Cell<i64>,
    owner: RefCell<Option<Owner>>,
    consumer: RefCell<Option<Consumer>>,
    selected: Cell<bool>,
    retiring: Cell<bool>,
    pausing: Cell<bool>,
    closing: Cell<bool>,
    generation: Cell<u64>,
    lifecycle: Lifecycle,
    timer: slint::Timer,
    selection: Selection,
    session: Rc<RefCell<SessionClose>>,
    consent: Cell<Option<u64>>,
    next_revision: Cell<u64>,
    lease: RefCell<Option<Lease>>,
    construction: RefCell<Option<JoinHandle<Result<Channel, capture::room::Error>>>>,
    channel: RefCell<Option<Channel>>,
}
fn error(error: Error) -> String {
    match error {
        Error::Capture(error) => error.to_string(),
        Error::Full => "Bildschirmübergabe überlastet. Quelle erneut auswählen.".into(),
        Error::Generation => "Bildschirmfreigabe nicht mehr verfügbar.".into(),
        Error::Thread => "Bildschirm-Worker vorzeitig beendet. Quelle erneut auswählen.".into(),
        _ => "Bildschirmfreigabe beendet. Quelle erneut auswählen.".into(),
    }
}
impl<P: Platform> ScreenUi<P> {
    fn picker_pending(&self) -> bool {
        self.request.get() > 0
            && !self.closing.get()
            && !self.retiring.get()
            && self.native_empty()
            && self
                .lease
                .borrow()
                .as_ref()
                .is_none_or(|l| !l.admitted() && !l.closing())
            && self.platform.status(self.request.get()) == Some(1)
    }
    fn candidate(&self) -> bool {
        let choices = self.selection.lock().unwrap();
        match self.lease.borrow().as_ref() {
            None => !choices.locked(),
            Some(lease) => !lease.admitted() && choices.android_screen_candidate(lease),
        }
    }
    fn status(&self, message: impl Into<slint::SharedString>) {
        if let Some(app) = self.app.upgrade() {
            app.set_screen_status(message.into());
        }
    }
    fn clear_image(&self) {
        if let Some(app) = self.app.upgrade() {
            app.set_screen_has_frame(false);
            app.set_screen_image(slint::Image::default());
        }
    }
    fn render(&self) {
        if let Some(app) = self.app.upgrade() {
            app.set_screen_selected(self.selected.get());
            app.set_screen_picking(
                self.request.get() > 0 && !self.selected.get() && !self.retiring.get(),
            );
            app.set_screen_running(self.consumer.borrow().is_some() && !self.pausing.get());
            app.set_screen_closing(self.closing.get() || self.retiring.get() || self.pausing.get());
            app.set_screen_recording_ready(
                self.selected.get()
                    && !self.retiring.get()
                    && self.owner.borrow().is_some()
                    && self.candidate()
                    && self.consent.get().is_none(),
            );
            app.set_screen_recording_selected(
                self.lease
                    .borrow()
                    .as_ref()
                    .is_some_and(|l| l.admitted() && !l.closing()),
            );
            let choices = self.selection.lock().unwrap();
            app.set_screen_live_can_request(
                choices.android_screen_live_available()
                    || (self.selected.get()
                        && !self.retiring.get()
                        && !self.closing.get()
                        && self.owner.borrow().is_some()
                        && !choices.locked()
                        && self.lease.borrow().is_none()),
            );
            app.set_screen_live_requested(choices.screen_live_requested());
            app.set_android_screen_room_actions(
                choices.android_screen_can_choose()
                    || self.lease.borrow().as_ref().is_some_and(|l| {
                        (!l.admitted() && choices.android_screen_candidate(l))
                            || choices.android_live_only_is(l)
                    }),
            );
            app.set_screen_handover_pending(
                self.consent.get().is_some()
                    || self.construction.borrow().is_some()
                    || self.retiring.get(),
            );
        }
    }
    fn watch(self: &Rc<Self>) {
        if self.timer.running() {
            return;
        }
        let weak = Rc::downgrade(self);
        self.timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(200),
            move || {
                if let Some(owner) = weak.upgrade() {
                    owner.poll();
                }
            },
        );
    }
    fn choose(self: &Rc<Self>) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        if self.closing.get()
            || self.request.get() != 0
            || self.owner.borrow().is_some()
            || self.construction.borrow().is_some()
            || self.channel.borrow().is_some()
            || self.lifecycle.is_suspended()
            || app.get_busy()
            || app.get_folder_picker_open()
            || app.get_document_export_active()
            || app.get_microphone_permission_pending()
            || app.get_camera_permission_pending()
        {
            return;
        }
        let mut choices = self.selection.lock().unwrap();
        let pending = if choices.locked() {
            if !choices.android_screen_can_choose() {
                return;
            }
            let revision = self.next_revision.get();
            if !(1..=9_007_199_254_740_991).contains(&revision) {
                self.status("Android-Freigaberevision erschöpft. Anwendung schließen.");
                return;
            }
            Some(Lease::pending(revision))
        } else if self.lease.borrow().is_some() {
            return;
        } else {
            None
        };
        self.generation.set(self.lifecycle.interruption_count());
        // Serialize the positive token and its registration with room close.
        // Request only posts the dialog; no SDK open or join occurs here. A
        // refused request never fabricates a Java release acknowledgement.
        let result = self.platform.request();
        if let Ok(token) = result {
            self.request.set(token);
            if let Some(lease) = pending {
                choices
                    .begin_android_replacement(lease.clone())
                    .expect("eligibility and revision checked under the same selection lock");
                self.next_revision.set(lease.revision() + 1);
                *self.lease.borrow_mut() = Some(lease);
            }
        }
        drop(choices);
        match result {
            Ok(token) => {
                self.request.set(token);
                app.set_android_screen_sdr_accepted(false);
                app.set_android_screen_timing_accepted(false);
                self.status(
                    "Bildschirmquelle in der Android-Auswahl wählen. Das startet keine Aufnahme.",
                );
                self.watch();
            }
            Err(_) => {
                self.status("Android-Bildschirmauswahl momentan nicht verfügbar. Andere Freigaben zuerst abschließen.");
            }
        }
        self.render();
    }
    fn retire(self: &Rc<Self>, message: impl Into<slint::SharedString>) {
        let was_retiring = self
            .retiring
            .replace(self.request.get() > 0 || self.owner.borrow().is_some());
        self.selected.set(false);
        if let Some(app) = self.app.upgrade() {
            app.set_android_screen_sdr_accepted(false);
            app.set_android_screen_timing_accepted(false);
        }
        self.consent.set(None);
        if let Some(lease) = self.lease.borrow().as_ref() {
            self.selection
                .lock()
                .unwrap()
                .retire_android_screen_live(lease);
            lease.request_close();
        }
        if let Some(channel) = self.channel.borrow().as_ref() {
            channel.request_close();
        }
        self.clear_image();
        if let Some(consumer) = self.consumer.borrow().as_ref() {
            consumer.request_close();
        }
        if let Some(owner) = self.owner.borrow().as_ref() {
            owner.request_close();
        }
        if !was_retiring {
            let token = self.request.get();
            if token > 0 {
                self.platform.cancel(token);
            }
        }
        self.status(message);
        self.render();
        self.watch();
    }
    fn start(self: &Rc<Self>) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        if self.closing.get()
            || self.retiring.get()
            || self.pausing.get()
            || !self.selected.get()
            || !self.candidate()
            || self.consent.get().is_some()
            || self.consumer.borrow().is_some()
            || self.lifecycle.is_suspended()
            || app.get_busy()
            || app.get_folder_picker_open()
            || app.get_document_export_active()
            || app.get_microphone_permission_pending()
            || app.get_camera_permission_pending()
        {
            return;
        }
        let result = self
            .owner
            .borrow()
            .as_ref()
            .map(|owner| owner.acquire(Delivery::Preview));
        match result {
            Some(Ok(consumer)) => {
                *self.consumer.borrow_mut() = Some(consumer);
                self.status("Lokale Bildschirmvorschau wird gestartet …");
            }
            Some(Err(reason)) => self.retire(error(reason)),
            None => {}
        }
        self.render();
        self.watch();
    }
    fn pause(&self) {
        self.clear_image();
        if let Some(consumer) = self.consumer.borrow().as_ref() {
            consumer.request_close();
            self.pausing.set(true);
            self.status("Bildschirmvorschau wird pausiert …");
        }
        self.render();
    }
    fn poll(self: &Rc<Self>) {
        let locked = self.selection.lock().unwrap().locked();
        let interrupted = self.lifecycle.is_suspended()
            || self.generation.get() != self.lifecycle.interruption_count();
        if !self.retiring.get()
            && (((!self.native_empty()
                || self.lease.borrow().as_ref().is_some_and(Lease::admitted))
                && interrupted)
                || (self.request.get() > 0 && locked && self.lease.borrow().is_none())
                || self.lease.borrow().as_ref().is_some_and(Lease::closing))
        {
            self.retire(
                "Bildschirmfreigabe unterbrochen. Für eine neue Vorschau erneut auswählen.",
            );
        }
        let consumer_retired = self
            .consumer
            .borrow()
            .as_ref()
            .is_some_and(|c| c.retirement().is_some());
        if consumer_retired {
            self.consumer.borrow_mut().take();
            self.pausing.set(false);
            if !self.retiring.get() {
                self.status(
                    "Bildschirmvorschau pausiert. Dieselbe Freigabe kann erneut verwendet werden.",
                );
            }
        }
        self.poll_original();
        let finished = self.owner.borrow().as_ref().is_some_and(Owner::finished);
        if finished {
            let mut owner = self.owner.borrow_mut().take().unwrap();
            let completion = owner.join(); // is_finished was true: UI never waits for native cleanup here
            self.consumer.borrow_mut().take();
            self.pausing.set(false);
            let message = completion.end.err().map(error);
            self.retire(message.unwrap_or_else(|| {
                "Bildschirmfreigabe beendet. Für eine neue Vorschau erneut auswählen.".into()
            }));
        }
        if self.retiring.get() {
            if self.request.get() > 0 {
                let phase = self.platform.status(self.request.get());
                if phase == Some(0) && self.native_empty() {
                    if let Some(lease) = self.lease.borrow().as_ref() {
                        lease.native_joined();
                        lease.service_released();
                    }
                    self.request.set(0);
                    self.retiring.set(false);
                    self.consumer.borrow_mut().take();
                    self.pausing.set(false);
                } else if phase == Some(1) && self.closing.get() {
                    self.status("Bitte die Android-Bildschirmauswahl mit Abbrechen schließen. Danach wird LocalTake beendet.");
                }
            } else if self.native_empty() {
                self.retiring.set(false);
            }
        } else if self.request.get() > 0
            && self.native_empty()
            && self.lease.borrow().as_ref().is_none_or(|l| !l.admitted())
        {
            let token = self.request.get();
            let phase = self.platform.status(token);
            match phase {
                Some(2) if !self.lifecycle.is_suspended()=>{
                    let result=self.platform.claim(token);
                    match result {
                        Ok(owner)=>{
                            if let Some(lease)=self.lease.borrow().as_ref(){lease.attach(owner.stop_control());}
                            self.generation.set(self.lifecycle.interruption_count());*self.owner.borrow_mut()=Some(owner);self.status("Bildschirmfreigabe wird vorbereitet …");
                        }
                        Err(reason)=>self.retire(error(reason)),
                    }
                }
                Some(0)=>{
                    if self.lease.borrow().is_some() { self.retire("Keine Bildschirmfreigabe übernommen. Bei Bedarf bewusst erneut auswählen."); }
                    else { self.request.set(0);self.status("Keine Bildschirmfreigabe übernommen. Bei Bedarf bewusst erneut auswählen."); }
                }
                Some(3|4)|None=>self.retire("Bildschirmfreigabe nicht verfügbar oder widerrufen. Abschluss wird abgewartet."),
                _=>{},
            }
        }
        let released = self
            .lease
            .borrow()
            .as_ref()
            .filter(|l| l.released())
            .cloned();
        let unlocked = !self.selection.lock().unwrap().locked();
        if let Some(lease) = released
            && unlocked
        {
            let _ = self
                .selection
                .lock()
                .unwrap()
                .release_android_screen(&lease);
            self.lease.borrow_mut().take();
            if let Some(app) = self.app.upgrade() {
                device_ui::render_selection(&app, &self.selection);
            }
        }
        if !self.retiring.get() && !self.selected.get() {
            let ready = self
                .owner
                .borrow()
                .as_ref()
                .map(|o| o.wait_prepared(Instant::now()));
            match ready {
                Some(Ok(Some((w, h)))) => {
                    if let Some(lease) = self.lease.borrow().as_ref() {
                        self.selection
                            .lock()
                            .unwrap()
                            .android_screen_prepared(lease);
                    }
                    self.selected.set(true);
                    self.status(format!(
                        "Bildschirmquelle {w} × {h} bereit. Lokale Vorschau ausdrücklich starten."
                    ));
                }
                Some(Err(reason)) => self.retire(error(reason)),
                _ => {}
            }
        }
        if !self.retiring.get() && !self.pausing.get() {
            let frame = self
                .consumer
                .borrow_mut()
                .as_mut()
                .map(|c| c.next(Instant::now()));
            match frame {
                Some(Ok(Some(frame))) => match thumbnail(&frame) {
                    Ok(frame) => {
                        if let Some(app) = self.app.upgrade() {
                            app.set_screen_image(slint::Image::from_rgb8(
                                slint::SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(
                                    &frame.rgb,
                                    frame.width,
                                    frame.height,
                                ),
                            ));
                            app.set_screen_has_frame(true);
                            self.status("Lokale Bildschirmvorschau aktiv.");
                        }
                    }
                    Err(reason) => self.retire(reason.to_string()),
                },
                Some(Err(reason)) => self.retire(error(reason)),
                _ => {}
            }
        }
        self.render();
        if self.closing.get() {
            let session_closed = self.session.borrow_mut().poll();
            if session_closed
                && self.native_empty()
                && self.request.get() == 0
                && self.lease.borrow().is_none()
            {
                self.timer.stop();
                if let Some(app) = self.app.upgrade() {
                    let _ = app.hide();
                }
                let _ = slint::quit_event_loop();
            }
        } else if self.request.get() == 0 && self.native_empty() && self.lease.borrow().is_none() {
            self.timer.stop();
        }
    }
    pub(crate) fn request_close(self: &Rc<Self>) {
        self.session.borrow_mut().request();
        if self.closing.replace(true) {
            self.poll();
            return;
        }
        if let Some(app) = self.app.upgrade() {
            app.set_busy(true);
        }
        self.retire("Bildschirm und Raum werden vollständig beendet …");
        self.poll();
    }
    /// Exceptional/OS destroy fallback, after returning from the event callback.
    /// Native SDK owners join here. Java retains any pending service independently;
    /// waiting for its main-looper callback would deadlock NativeActivity.destroy.
    pub(crate) fn finish_session(&self) -> Result<(), String> {
        self.session.borrow_mut().request();
        if self.request.get() > 0 {
            self.platform.cancel(self.request.get());
        }
        if let Some(lease) = self.lease.borrow().as_ref() {
            self.selection
                .lock()
                .unwrap()
                .retire_android_screen_live(lease);
            lease.request_close();
            lease.main_ended();
        }
        if let Some(channel) = self.channel.borrow().as_ref() {
            channel.request_close();
        }
        if let Some(consumer) = self.consumer.borrow().as_ref() {
            consumer.request_close();
        }
        if let Some(owner) = self.owner.borrow().as_ref() {
            owner.request_close();
        }
        if let Some(mut owner) = self.owner.borrow_mut().take() {
            let _ = owner.join();
        }
        if let Some(job) = self.construction.borrow_mut().take()
            && let Ok(Ok(channel)) = job.join()
        {
            channel.request_close();
            *self.channel.borrow_mut() = Some(channel);
        }
        self.consumer.borrow_mut().take();
        loop {
            let joined = self
                .channel
                .borrow()
                .as_ref()
                .is_some_and(|c| c.poll_join().is_some());
            if joined {
                self.channel.borrow_mut().take();
            }
            if self.native_empty()
                && let Some(lease) = self.lease.borrow().as_ref()
            {
                lease.native_joined();
            }
            let closed = self.session.borrow_mut().poll();
            if closed && self.native_empty() {
                return self.session.borrow().result();
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
impl<P: Platform> Drop for ScreenUi<P> {
    fn drop(&mut self) {
        self.timer.stop();
        if !self.session.borrow().evidence().attached {
            self.session.borrow_mut().cancel_before_attach();
        }
        let _ = self.finish_session();
    }
}
#[cfg(target_os = "android")]
pub(crate) fn picker_pending() -> bool {
    UI.with_borrow(|slot| slot.upgrade().is_some_and(|owner| owner.picker_pending()))
}
#[cfg(target_os = "android")]
pub(crate) fn lifecycle(event: Event) {
    if !matches!(
        event,
        Event::Pause | Event::PickerPause | Event::Stop | Event::TerminateWindow | Event::Destroy
    ) {
        return;
    }
    UI.with_borrow(|slot| {
        if let Some(owner) = slot.upgrade() {
            // An OS picker temporarily pauses the Activity before any SDK owner.
            // Keep that pending request; Java never starts its service until Resume.
            if !owner.native_empty()
                || owner.lease.borrow().as_ref().is_some_and(Lease::admitted)
                || matches!(event, Event::Stop | Event::TerminateWindow | Event::Destroy)
            {
                owner.retire("Bildschirmfreigabe durch Android unterbrochen. Erneut auswählen.");
            }
        }
    });
}
#[cfg(target_os = "android")]
pub(crate) fn bind_with_sources(
    app: &StudioWindow,
    session: Rc<RefCell<SessionClose>>,
    selection: Selection,
    lifecycle: Lifecycle,
) -> Rc<ScreenUi<Native>> {
    let owner = bind_with(
        app,
        session,
        selection,
        lifecycle,
        Native(capture::projection::Access::new().ok()),
    );
    UI.with_borrow_mut(|slot| *slot = Rc::downgrade(&owner));
    owner
}
fn bind_with<P: Platform>(
    app: &StudioWindow,
    session: Rc<RefCell<SessionClose>>,
    selection: Selection,
    lifecycle: Lifecycle,
    platform: P,
) -> Rc<ScreenUi<P>> {
    let available = platform.available();
    let owner = Rc::new(ScreenUi {
        app: app.as_weak(),
        platform,
        request: Cell::new(0),
        owner: RefCell::new(None),
        consumer: RefCell::new(None),
        selected: Cell::new(false),
        retiring: Cell::new(false),
        pausing: Cell::new(false),
        closing: Cell::new(false),
        generation: Cell::new(0),
        lifecycle,
        timer: Default::default(),
        selection,
        session,
        consent: Cell::new(None),
        next_revision: Cell::new(1),
        lease: RefCell::new(None),
        construction: RefCell::new(None),
        channel: RefCell::new(None),
    });
    app.set_screen_supported(available);
    app.set_screen_preview_only(false);
    app.set_android_screen_controls(true);
    app.set_android_screen_sdr_accepted(false);
    app.set_android_screen_timing_accepted(false);
    owner.status("Keine Bildschirmquelle ausgewählt. Vorschau und Originalaufnahme ausdrücklich freigeben. Screen live separat erlauben; im geöffneten Raum auch vor der Aufnahme.");
    let weak = Rc::downgrade(&owner);
    app.on_choose_screen(move || {
        if let Some(o) = weak.upgrade() {
            o.choose();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_cancel_screen_picker(move || {
        if let Some(o) = weak.upgrade() {
            o.retire("Neue Auswahl zurückgenommen. Die Android-Auswahl mit Abbrechen schließen.");
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_start_screen_preview(move || {
        if let Some(o) = weak.upgrade() {
            o.start();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_stop_screen_preview(move || {
        if let Some(o) = weak.upgrade() {
            o.pause();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_clear_screen(move || {
        if let Some(o) = weak.upgrade() {
            let choices = o.selection.lock().unwrap();
            let live_only = o
                .lease
                .borrow()
                .as_ref()
                .is_some_and(|l| choices.android_live_only_is(l));
            let locked = choices.locked();
            drop(choices);
            if !o.candidate() && locked && !live_only {
                return;
            }
            o.retire("Bildschirmfreigabe wird vollständig beendet …");
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_authorize_screen(move || {
        if let Some(o) = weak.upgrade() {
            o.authorize();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_prepare_android_screen_live(move || {
        if let Some(o) = weak.upgrade() {
            o.prepare_live();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_revoke_screen_recording(move || {
        if let Some(o) = weak.upgrade()
            && (o.candidate() || !o.selection.lock().unwrap().locked())
        {
            o.retire("Bildschirmfreigabe wird vollständig beendet …");
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_screen_selection_changed(move || {
        if let Some(o) = weak.upgrade() {
            o.render();
        }
    });
    owner.render();
    owner
}
