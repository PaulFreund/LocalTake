//! UI-thread selection and preview owner. Screen recording/live is a separate
//! integration; these explicit controls never connect a room or write media.
use super::{
    StudioWindow, screen_capture as input, screen_source::Screen, session_close::SessionClose,
    source_choices::Selection,
};
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

struct Frame {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}
#[derive(Default)]
struct Mailbox {
    stopped: bool,
    frame: Option<Frame>,
}
struct Preview {
    stop: Arc<Mutex<Option<input::Stop>>>,
    stopped: Arc<AtomicBool>,
    mailbox: Arc<Mutex<Mailbox>>,
    thread: Option<JoinHandle<input::Result<input::Completion>>>,
}
impl Preview {
    fn start(selected: &input::Selected) -> input::Result<Self> {
        let selected = selected.clone();
        let stop = Arc::new(Mutex::new(None));
        let stopper = stop.clone();
        let stopped = Arc::new(AtomicBool::new(false));
        let mailbox = Arc::new(Mutex::new(Mailbox::default()));
        let (ending, output) = (stopped.clone(), mailbox.clone());
        let thread = std::thread::Builder::new()
            .name("localtake-screen-preview".into())
            .spawn(move || {
                if ending.load(Ordering::Acquire) {
                    return Err(input::Error::Stopped);
                }
                let mut capture = input::Capture::start(&selected)?;
                *stopper.lock().unwrap() = Some(capture.stop_control());
                let mut rendered = None;
                while !ending.load(Ordering::Acquire) {
                    match capture.next(Duration::from_millis(100)) {
                        Ok(frame) => {
                            if rendered.is_some_and(|at: Instant| {
                                at.elapsed() < Duration::from_millis(100)
                            }) {
                                continue;
                            }
                            // Local preview only (about 10/s, at most full HD, area
                            // averaged so text stays readable). Original BGRA bytes
                            // and source timestamps are not an encoder input.
                            let (width, height, rgb) =
                                shrink_bgra(&frame.bytes, frame.width, frame.height, 1920, 1080);
                            let mut state = output.lock().unwrap();
                            if state.stopped {
                                break;
                            }
                            state.frame = Some(Frame { width, height, rgb });
                            rendered = Some(Instant::now());
                        }
                        Err(input::Error::Timeout) => continue,
                        Err(_) => break,
                    }
                }
                // The actual native capture join and all GPU closes happen off UI.
                let result = capture.join();
                stopper.lock().unwrap().take();
                let mut state = output.lock().unwrap();
                state.stopped = true;
                state.frame = None;
                result
            })
            .map_err(|_| input::Error::Thread)?;
        Ok(Self {
            stop,
            stopped,
            mailbox,
            thread: Some(thread),
        })
    }
    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        if let Some(stop) = self.stop.lock().unwrap().as_ref() {
            stop.request();
        }
        let mut state = self.mailbox.lock().unwrap();
        state.stopped = true;
        state.frame = None;
    }
    fn finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
    fn join(&mut self) -> input::Result<input::Completion> {
        self.stop();
        self.thread
            .take()
            .ok_or(input::Error::Thread)?
            .join()
            .map_err(|_| input::Error::Thread)?
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        if self.thread.is_some() {
            let _ = self.join();
        }
    }
}

#[derive(Clone, Default, Debug)]
pub(crate) struct Evidence {
    pub picking: bool,
    pub closing: bool,
    pub queue_created: bool,
    pub queue_shutdown: bool,
    pub selection_present: bool,
    pub preview_active: bool,
    pub picks_started: u64,
    pub picks_completed: u64,
    pub picks_cancelled: u64,
    pub capture_starts: u64,
    pub capture_joins: u64,
    pub frames_presented: u64,
    pub last_completion: Option<input::Completion>,
    pub session: super::session_close::Evidence,
    pub generation: u64,
    pub recording_ready: bool,
    pub recording_selected: bool,
    pub handover_pending: bool,
    pub handovers_committed: u64,
    pub handovers_cancelled: u64,
}
struct Admitted {
    generation: u64,
    source: Screen,
}
pub(crate) struct ScreenUi {
    app: slint::Weak<StudioWindow>,
    queue: RefCell<Option<input::UiQueue>>,
    selected: RefCell<Option<input::Selected>>,
    picker: RefCell<Option<input::PickerCancel>>,
    preview: RefCell<Option<Preview>>,
    timer: slint::Timer,
    generation: Cell<u64>,
    closing: Cell<bool>,
    closing_started: Cell<bool>,
    evidence: RefCell<Evidence>,
    session: Rc<RefCell<SessionClose>>,
    selection: Selection,
    admitted: RefCell<Option<Admitted>>,
    handover: RefCell<Option<Admitted>>,
    /// Own view of the shared (live) screen; see `live_camera::own_screen`.
    own_timer: slint::Timer,
    own_serial: Cell<u64>,
    own_shown: Cell<bool>,
}
impl ScreenUi {
    /// Shows the latest shared picture while no local check preview runs;
    /// hides it 2 s after the last picture (paused or ended share).
    fn own_tick(&self) {
        if self.closing.get() || self.preview.borrow().is_some() {
            return;
        }
        let Some(app) = self.app.upgrade() else {
            return;
        };
        if let Some(p) = super::live_camera::own_screen::newer(self.own_serial.get()) {
            self.own_serial.set(p.serial);
            if p.at.elapsed() < Duration::from_secs(2) {
                app.set_screen_image(slint::Image::from_rgb8(
                    slint::SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(
                        &p.rgb, p.width, p.height,
                    ),
                ));
                app.set_screen_has_frame(true);
                self.own_shown.set(true);
                return;
            }
        }
        if self.own_shown.get()
            && super::live_camera::own_screen::age().is_none_or(|a| a >= Duration::from_secs(2))
        {
            self.own_shown.set(false);
            self.clear_image();
        }
    }
    #[allow(dead_code)] // Read-only diagnostics for the isolated UI probe.
    pub(crate) fn evidence(&self) -> Evidence {
        let mut e = self.evidence.borrow().clone();
        e.picking = self.picker.borrow().is_some();
        e.closing = self.closing.get();
        e.selection_present = self.selected.borrow().is_some();
        e.preview_active = self.preview.borrow().is_some();
        e.session = self.session.borrow().evidence();
        e.generation = self.generation.get();
        e.recording_ready = self.admission_current();
        e.recording_selected = self.recording_selected();
        e.handover_pending = self.handover.borrow().is_some();
        e
    }
    fn clear_image(&self) {
        if let Some(app) = self.app.upgrade() {
            app.set_screen_has_frame(false);
            app.set_screen_image(slint::Image::default());
        }
    }
    fn render(&self) {
        if let Some(app) = self.app.upgrade() {
            app.set_screen_picking(self.picker.borrow().is_some());
            app.set_screen_selected(self.selected.borrow().is_some());
            app.set_screen_running(self.preview.borrow().is_some());
            app.set_screen_closing(self.closing.get());
            app.set_screen_recording_ready(self.admission_current());
            app.set_screen_recording_selected(self.recording_selected());
            app.set_screen_handover_pending(self.handover.borrow().is_some());
        }
    }
    fn status(&self, message: impl Into<slint::SharedString>) {
        if let Some(app) = self.app.upgrade() {
            app.set_screen_status(message.into());
        }
    }
    fn poll(self: &Rc<Self>) {
        let finished = self
            .preview
            .borrow()
            .as_ref()
            .is_some_and(Preview::finished);
        if finished {
            let mut preview = self.preview.borrow_mut().take().unwrap();
            let result = preview.join();
            self.clear_image();
            self.evidence.borrow_mut().capture_joins += 1;
            match result {
                Ok(c) => {
                    self.evidence.borrow_mut().last_completion = Some(c);
                    if let Err(error) = c.end {
                        self.invalidate_admission();
                        self.selected.borrow_mut().take();
                        self.status(error.to_string());
                    } else {
                        self.status("Bildschirmvorschau beendet.");
                    }
                }
                Err(error) => {
                    self.invalidate_admission();
                    self.selected.borrow_mut().take();
                    self.status(error.to_string());
                }
            }
        } else if !self.closing.get() {
            let frame = self
                .preview
                .borrow()
                .as_ref()
                .and_then(|p| p.mailbox.lock().unwrap().frame.take());
            if let Some(frame) = frame
                && let Some(app) = self.app.upgrade()
            {
                app.set_screen_image(slint::Image::from_rgb8(slint::SharedPixelBuffer::<
                    slint::Rgb8Pixel,
                >::clone_from_slice(
                    &frame.rgb,
                    frame.width,
                    frame.height,
                )));
                app.set_screen_has_frame(true);
                self.evidence.borrow_mut().frames_presented += 1;
                self.status("Lokale Bildschirmvorschau aktiv.");
            }
        }
        if !self.closing.get()
            && self.preview.borrow().is_none()
            && self.handover.borrow().is_some()
        {
            self.commit_handover();
        }
        self.render();
        if self.closing.get() {
            let ready = self.session.borrow_mut().poll();
            if let Some(error) = self.session.borrow().evidence().retirement_error {
                self.status(error);
            }
            if ready && self.picker.borrow().is_none() && self.preview.borrow().is_none() {
                self.finish_close();
            }
        } else if self.picker.borrow().is_none() && self.preview.borrow().is_none() {
            self.timer.stop();
        }
    }
    fn watch(self: &Rc<Self>) {
        if self.timer.running() {
            return;
        }
        let weak = Rc::downgrade(self);
        self.timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                if let Some(owner) = weak.upgrade() {
                    owner.poll();
                }
            },
        );
    }
    fn choose(self: &Rc<Self>) {
        if self.closing.get()
            || self.picker.borrow().is_some()
            || self.preview.borrow().is_some()
            || self.handover.borrow().is_some()
        {
            return;
        }
        let Some(app) = self.app.upgrade() else {
            return;
        };
        if app.get_busy() || app.get_folder_picker_open() || app.get_document_export_active() {
            return;
        }
        if !self.editable_selection() || !self.remove_recording_choice() {
            return;
        }
        self.invalidate_admission();
        if self.queue.borrow().is_none() {
            match input::UiQueue::new() {
                Ok(queue) => {
                    *self.queue.borrow_mut() = Some(queue);
                    self.evidence.borrow_mut().queue_created = true;
                }
                Err(error) => {
                    self.status(error.to_string());
                    return;
                }
            }
        }
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        let cancel = input::PickerCancel::default();
        *self.picker.borrow_mut() = Some(cancel.clone());
        self.evidence.borrow_mut().picks_started += 1;
        self.status("Fenster oder Bildschirm in der Windows-Auswahl wählen.");
        self.render();
        self.watch();
        let owner = self.clone();
        if let Err(error) = slint::spawn_local(async move {
            let result = input::pick_cancellable(app.window(), cancel).await;
            owner.picker.borrow_mut().take();
            owner.evidence.borrow_mut().picks_completed += 1;
            if owner.generation.get() != generation || owner.closing.get() {
                owner.evidence.borrow_mut().picks_cancelled += 1;
                if !owner.closing.get() {
                    owner.status("Bildschirmauswahl abgebrochen.");
                }
            } else {
                match result {
                    Ok(Some(selected)) => {
                        owner.accept_selection(selected);
                    }
                    Ok(None) => {
                        owner.evidence.borrow_mut().picks_cancelled += 1;
                        owner.status("Bildschirmauswahl abgebrochen.");
                    }
                    Err(error) => owner.status(error.to_string()),
                }
            }
            owner.poll();
        }) {
            self.picker.borrow_mut().take();
            self.status(error.to_string());
            self.render();
        }
    }
    fn cancel(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.invalidate_admission();
        if let Some(cancel) = self.picker.borrow().as_ref() {
            cancel.request();
            self.status(if self.closing.get() {
                "Bitte die Windows-Auswahl mit Abbrechen schließen. Danach wird LocalTake beendet."
            } else {
                "Neue Auswahl zurückgenommen. Die Windows-Auswahl mit Abbrechen schließen."
            });
        }
    }
    fn start(self: &Rc<Self>) {
        if self.closing.get()
            || self.picker.borrow().is_some()
            || self.preview.borrow().is_some()
            || self.handover.borrow().is_some()
            || self.recording_selected()
            || self.selection.lock().unwrap().locked()
        {
            return;
        }
        let selected = self.selected.borrow().as_ref().cloned();
        let Some(selected) = selected else {
            return;
        };
        match Preview::start(&selected) {
            Ok(preview) => {
                *self.preview.borrow_mut() = Some(preview);
                self.evidence.borrow_mut().capture_starts += 1;
                self.status("Bildschirmvorschau wird gestartet …");
                self.watch();
            }
            Err(error) => self.status(error.to_string()),
        }
        self.render();
    }
    fn stop(&self) {
        self.clear_image();
        if let Some(preview) = self.preview.borrow().as_ref() {
            preview.stop();
            self.status("Bildschirmvorschau wird beendet …");
        }
    }
    fn clear(&self) {
        if self.closing.get() || self.preview.borrow().is_some() || self.picker.borrow().is_some() {
            return;
        }
        if !self.editable_selection() || !self.remove_recording_choice() {
            return;
        }
        self.generation.set(self.generation.get().wrapping_add(1));
        self.invalidate_admission();
        self.selected.borrow_mut().take();
        self.clear_image();
        self.status("Keine Bildschirmquelle ausgewählt.");
        self.render();
    }
    fn admission_current(&self) -> bool {
        self.admitted.borrow().as_ref().is_some_and(|proof| {
            proof.generation == self.generation.get()
                && self
                    .selected
                    .borrow()
                    .as_ref()
                    .is_some_and(|s| proof.source.is_selection(s))
        })
    }
    fn recording_selected(&self) -> bool {
        self.selected
            .borrow()
            .as_ref()
            .is_some_and(|s| self.selection.lock().unwrap().screen_is(s))
    }
    fn editable_selection(&self) -> bool {
        let (locked, room) = {
            let choices = self.selection.lock().unwrap();
            (choices.locked(), choices.screen_in_room())
        };
        if !locked {
            return true;
        }
        // An open room may change its share between takes; a running take
        // keeps recording its pinned screen until stop. A take without a
        // screen does not block sharing (live now, recorded from the next
        // take; Paul 01.12.).
        if room
            && self
                .app
                .upgrade()
                .is_some_and(|app| app.get_recording_phase() == 0 || !app.get_screen_in_take())
        {
            return true;
        }
        self.status(if room {
            "Während der Aufnahme bleibt die Bildschirmauswahl bis zum Stopp fest. Das Livebild lässt sich pausieren."
        } else {
            "Zum Ändern der Bildschirmfreigabe zuerst den Raum trennen."
        });
        false
    }
    fn invalidate_admission(&self) {
        self.admitted.borrow_mut().take();
        if self.handover.borrow_mut().take().is_some() {
            self.evidence.borrow_mut().handovers_cancelled += 1;
        }
    }
    fn publish_selection(&self) {
        if let Some(app) = self.app.upgrade() {
            super::device_ui::render_selection(&app, &self.selection);
        }
        self.render();
    }
    fn remove_recording_choice(&self) -> bool {
        if self.recording_selected() {
            let result = self.selection.lock().unwrap().set_screen(None);
            if let Err(error) = result {
                self.status(error);
                return false;
            }
            self.publish_selection();
        }
        true
    }
    /// The ordinary picker offers only per-frame guarded FP16 SDR input. It
    /// never asserts a target's static color or opens capture at selection time.
    fn accept_selection(&self, selected: input::Selected) {
        let (w, h) = selected.size();
        *self.selected.borrow_mut() = Some(selected.clone());
        match Screen::guarded_sdr(selected).map_err(|e| e.to_string()).and_then(|source| self.admit_recording(self.generation.get(),source)) {
            Ok(()) => self.status(format!("Bildschirmquelle {w} × {h} ausgewählt. SDR-Aufnahme prüft jedes verwendete Bild; Vorschau ausdrücklich starten.")),
            Err(error) => self.status(error),
        }
    }
    /// Results/policies are pinned to volatile selection identity and generation.
    pub(crate) fn admit_recording(&self, generation: u64, source: Screen) -> Result<(), String> {
        if self.closing.get()
            || self.picker.borrow().is_some()
            || generation != self.generation.get()
            || !self
                .selected
                .borrow()
                .as_ref()
                .is_some_and(|s| source.is_selection(s))
        {
            return Err("Die geprüfte Bildschirmauswahl ist nicht mehr aktuell.".into());
        }
        *self.admitted.borrow_mut() = Some(Admitted { generation, source });
        self.render();
        Ok(())
    }
    fn authorize(self: &Rc<Self>) {
        if self.closing.get()
            || self.picker.borrow().is_some()
            || self.handover.borrow().is_some()
            || self.recording_selected()
        {
            return;
        }
        if !self.editable_selection() {
            return;
        }
        if self.app.upgrade().is_none_or(|app| {
            app.get_busy() || app.get_folder_picker_open() || app.get_document_export_active()
        }) {
            return;
        }
        if !self.admission_current() {
            self.status("Die Farbe dieser Auswahl ist für die Aufnahme noch nicht geprüft.");
            return;
        }
        let admitted = self.admitted.borrow();
        let proof = admitted.as_ref().unwrap();
        *self.handover.borrow_mut() = Some(Admitted {
            generation: proof.generation,
            source: proof.source.clone(),
        });
        drop(admitted);
        self.stop();
        self.status("Bildschirmauswahl wird für die Raumaufnahme freigegeben …");
        self.render();
        // Even a stopped mailbox is not a join. poll commits only after the
        // actual preview handle has been joined and removed.
        self.watch();
        if self.preview.borrow().is_none() {
            self.poll();
        }
    }
    fn commit_handover(&self) {
        assert!(self.preview.borrow().is_none());
        let Some(pending) = self.handover.borrow_mut().take() else {
            return;
        };
        if pending.generation != self.generation.get()
            || !self
                .selected
                .borrow()
                .as_ref()
                .is_some_and(|s| pending.source.is_selection(s))
        {
            self.evidence.borrow_mut().handovers_cancelled += 1;
            return;
        }
        let result = self
            .selection
            .lock()
            .unwrap()
            .set_screen(Some(pending.source));
        match result {
            Ok(()) => {
                self.evidence.borrow_mut().handovers_committed += 1;
                self.status("Bildschirmquelle für die nächste Raumaufnahme freigegeben.");
            }
            Err(error) => {
                self.evidence.borrow_mut().handovers_cancelled += 1;
                self.status(error);
            }
        }
        self.publish_selection();
    }
    fn revoke_recording(&self) {
        if self.closing.get() || !self.editable_selection() {
            return;
        }
        if !self.remove_recording_choice() {
            return;
        }
        let guarded = self
            .admitted
            .borrow()
            .as_ref()
            .is_some_and(|p| p.source.uses_guarded_sdr());
        self.generation.set(self.generation.get().wrapping_add(1));
        self.invalidate_admission();
        // A fresh policy is safe to offer; explicit consent is still required.
        // This does not restore a cancelled handover or start native capture.
        let selected = self.selected.borrow().as_ref().cloned();
        if let Some(selected) = selected.filter(|_| guarded) {
            self.accept_selection(selected);
        }
        self.render();
        self.status(
            "Bildschirmfreigabe zurückgenommen. Die lokale Vorschau kann erneut gestartet werden.",
        );
    }
    /// Keep Slint pumping while the actual OS picker/capture owners retire.
    /// Completion hides this window and quits the loop, after queue shutdown.
    pub(crate) fn request_close(self: &Rc<Self>) {
        self.session.borrow_mut().request();
        if self.closing.replace(true) {
            self.poll();
            return;
        }
        self.cancel();
        self.stop();
        if let Some(app) = self.app.upgrade() {
            app.set_busy(true);
        }
        self.render();
        self.watch();
        self.poll();
    }
    fn finish_close(self: &Rc<Self>) {
        assert!(self.session.borrow().evidence().selections_retired);
        if self.closing_started.replace(true) {
            return;
        }
        self.timer.stop();
        self.invalidate_admission();
        self.selected.borrow_mut().take();
        self.clear_image();
        let mut queue = self.queue.borrow_mut().take();
        let owner = self.clone();
        let result = slint::spawn_local(async move {
            let result = match queue.as_mut() {
                Some(queue) => queue.shutdown().await,
                None => Ok(()),
            };
            match result {
                Ok(()) => {
                    owner.evidence.borrow_mut().queue_shutdown = true;
                    if let Some(app) = owner.app.upgrade() {
                        let _ = app.hide();
                    }
                    let _ = slint::quit_event_loop();
                }
                Err(error) => {
                    owner.status(error.to_string());
                    owner.closing_started.set(false);
                    *owner.queue.borrow_mut() = queue.take();
                }
            }
            drop(queue);
        });
        if let Err(error) = result {
            self.status(error.to_string());
            self.closing_started.set(false);
        }
    }
    /// The ordinary close joins through poll while Slint runs. If the backend
    /// exits exceptionally, retain the queue/selection and pump native messages
    /// until the session still really joins. No source thread is detached.
    pub(crate) fn finish_session(&self) -> Result<(), String> {
        self.session.borrow_mut().request();
        loop {
            if self.session.borrow_mut().poll() {
                return self.session.borrow().result();
            }
            unsafe {
                use windows::Win32::UI::WindowsAndMessaging::*;
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
impl Drop for ScreenUi {
    fn drop(&mut self) {
        if let Some(cancel) = self.picker.get_mut().take() {
            cancel.request();
        }
        if let Some(preview) = self.preview.get_mut().as_ref() {
            preview.stop();
        }
        self.admitted.get_mut().take();
        self.handover.get_mut().take();
        if !self.session.borrow().evidence().attached {
            self.session.borrow_mut().cancel_before_attach();
        }
        let _ = self.finish_session();
        if let Some(mut preview) = self.preview.get_mut().take() {
            let _ = preview.join();
        }
        self.selected.get_mut().take();
        self.queue.get_mut().take();
    }
}
#[allow(dead_code)] // Standalone picker/preview probe.
pub(crate) fn bind(app: &StudioWindow) -> Rc<ScreenUi> {
    bind_with_session(app, Rc::new(RefCell::new(SessionClose::without_session())))
}
#[allow(dead_code)] // Standalone UI/session probe, without shared source choices.
pub(crate) fn bind_with_session(
    app: &StudioWindow,
    session: Rc<RefCell<SessionClose>>,
) -> Rc<ScreenUi> {
    bind_with_sources(app, session, Default::default())
}
pub(crate) fn bind_with_sources(
    app: &StudioWindow,
    session: Rc<RefCell<SessionClose>>,
    selection: Selection,
) -> Rc<ScreenUi> {
    let owner = Rc::new(ScreenUi {
        app: app.as_weak(),
        queue: RefCell::new(None),
        selected: RefCell::new(None),
        picker: RefCell::new(None),
        preview: RefCell::new(None),
        timer: Default::default(),
        generation: Cell::new(0),
        closing: Cell::new(false),
        closing_started: Cell::new(false),
        evidence: RefCell::new(Evidence::default()),
        session,
        selection,
        admitted: RefCell::new(None),
        handover: RefCell::new(None),
        own_timer: Default::default(),
        own_serial: Cell::new(0),
        own_shown: Cell::new(false),
    });
    {
        let weak = Rc::downgrade(&owner);
        owner.own_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                if let Some(owner) = weak.upgrade() {
                    owner.own_tick();
                }
            },
        );
    }
    app.set_screen_supported(true);
    owner.status("Keine Bildschirmquelle ausgewählt.");
    let weak = Rc::downgrade(&owner);
    app.on_choose_screen(move || {
        if let Some(owner) = weak.upgrade() {
            owner.choose();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_cancel_screen_picker(move || {
        if let Some(owner) = weak.upgrade() {
            owner.cancel();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_start_screen_preview(move || {
        if let Some(owner) = weak.upgrade() {
            owner.start();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_stop_screen_preview(move || {
        if let Some(owner) = weak.upgrade() {
            owner.stop();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_clear_screen(move || {
        if let Some(owner) = weak.upgrade() {
            owner.clear();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_authorize_screen(move || {
        if let Some(owner) = weak.upgrade() {
            owner.authorize();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_revoke_screen_recording(move || {
        if let Some(owner) = weak.upgrade() {
            owner.revoke_recording();
        }
    });
    let weak = Rc::downgrade(&owner);
    app.on_screen_selection_changed(move || {
        if let Some(owner) = weak.upgrade() {
            owner.render();
        }
    });
    owner.render();
    owner
}

#[cfg(test)]
#[path = "../../../tests/windows-screen-color/ui_tests.rs"]
mod color_tests;
#[cfg(test)]
#[path = "../../../tests/windows-screen-live/consent_tests.rs"]
pub(crate) mod consent_tests;
#[cfg(test)]
#[path = "../../../tests/windows-screen-handover/ui_tests.rs"]
mod handover_tests;
#[cfg(test)]
#[path = "../../../tests/windows-session-close/ui_tests.rs"]
mod tests;

/// BGRA screen picture to an RGB preview within max_w x max_h, keeping the
/// aspect ratio. Each output pixel averages its whole source area (box filter):
/// point sampling dropped most text lines of a 4K or 1440p screen.
fn shrink_bgra(bytes: &[u8], w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32, Vec<u8>) {
    let (width, height) = if w <= max_w && h <= max_h {
        (w, h)
    } else if u64::from(w) * u64::from(max_h) >= u64::from(h) * u64::from(max_w) {
        (max_w, ((u64::from(h) * u64::from(max_w)) / u64::from(w)).max(1) as u32)
    } else {
        (((u64::from(w) * u64::from(max_h)) / u64::from(h)).max(1) as u32, max_h)
    };
    let columns: Vec<usize> = (0..=width).map(|x| (u64::from(x) * u64::from(w) / u64::from(width)) as usize).collect();
    let (w, width_us) = (w as usize, width as usize);
    let mut sums = vec![0_u32; w * 3];
    let mut rgb = vec![0; width_us * height as usize * 3];
    for y in 0..height as usize {
        let sy = y * h as usize / height as usize;
        let sy_end = ((y + 1) * h as usize / height as usize).max(sy + 1);
        sums.fill(0);
        for row in sy..sy_end {
            let line = &bytes[row * w * 4..(row + 1) * w * 4];
            for (x, px) in line.chunks_exact(4).enumerate() {
                sums[x * 3] += u32::from(px[2]);
                sums[x * 3 + 1] += u32::from(px[1]);
                sums[x * 3 + 2] += u32::from(px[0]);
            }
        }
        for x in 0..width_us {
            let (sx, sx_end) = (columns[x], columns[x + 1].max(columns[x] + 1));
            let count = ((sx_end - sx) * (sy_end - sy)) as u32;
            for c in 0..3 {
                let total: u32 = (sx..sx_end).map(|i| sums[i * 3 + c]).sum();
                rgb[(y * width_us + x) * 3 + c] = ((total + count / 2) / count) as u8;
            }
        }
    }
    (width, height, rgb)
}