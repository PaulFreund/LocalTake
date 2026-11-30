//! Normal Mac controls reuse the sole Main Pump and one-use room/original ports.
//! Construction observes Rust state only; every picker needs an explicit action.
use super::{
    Kind, Retirement,
    controller::{Id, Platform, Request, Stage},
    pump::{Pump, Subscription},
    room::{Channel, Lease},
    stream::{Plan, original::OriginalConsent},
};
use crate::{
    StudioWindow, device_ui, media_recorder::quality_settings, session_close::SessionClose,
    source_choices::Selection,
};
use localtake_native_core::{Lifecycle, Quality, live::Screen};
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};
use tokio::sync::watch;
mod close;
mod local_preview;
#[cfg(target_os = "macos")]
mod platform;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Live,
    Original,
    Preview,
}
struct Room<P: Platform + 'static> {
    origin: Instant,
    generation: u64,
    screen: Screen,
    pump: Pump<P>,
    lease: Lease,
    _subscription: Subscription<P>,
    intent: Cell<Option<(Id, Mode)>>,
}
type Factory<P> = Rc<dyn Fn(Instant, Screen) -> (Pump<P>, Lease)>;
pub(crate) struct Ui<P: Platform + 'static> {
    window: slint::Weak<StudioWindow>,
    selection: Selection,
    lifecycle: Lifecycle,
    create: Factory<P>,
    retirement: Retirement,
    room: RefCell<Option<Room<P>>>,
    closed_origin: Cell<Option<Instant>>,
    session: Rc<RefCell<SessionClose>>,
    refreshing: Cell<bool>,
    next_revision: Cell<u64>,
    error: RefCell<String>,
    closing: Cell<bool>,
    complete: Cell<bool>,
    close_timer: slint::Timer,
    preview: Cell<bool>,
    preview_request: Cell<Option<Id>>,
    preview_port: RefCell<Option<(Id, super::source::preview::Preview)>>,
}
pub(crate) fn bind_with<P: Platform + 'static>(
    app: &StudioWindow,
    session: Rc<RefCell<SessionClose>>,
    selection: Selection,
    lifecycle: Lifecycle,
    retirement: Retirement,
    create: impl Fn(Instant, Screen) -> (Pump<P>, Lease) + 'static,
) -> (Rc<Ui<P>>, watch::Receiver<()>) {
    let updates = selection.lock().unwrap().macos_screen_updates();
    let ui = Rc::new(Ui {
        window: app.as_weak(),
        selection,
        lifecycle,
        create: Rc::new(create),
        retirement,
        room: RefCell::new(None),
        closed_origin: Cell::new(None),
        session,
        refreshing: Cell::new(false),
        next_revision: Cell::new(1),
        error: RefCell::new(String::new()),
        closing: Cell::new(false),
        complete: Cell::new(false),
        close_timer: slint::Timer::default(),
        preview: Cell::new(false),
        preview_request: Cell::new(None),
        preview_port: RefCell::new(None),
    });
    let weak = Rc::downgrade(&ui);
    app.on_refresh_macos_screen(move || {
        if let Some(ui) = weak.upgrade() {
            ui.refresh();
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_reserve_macos_screen(move |enabled| {
        if let Some(ui) = weak.upgrade() {
            let result = {
                let mut c = ui.selection.lock().unwrap();
                if enabled {
                    c.reserve_macos_screen()
                } else {
                    c.release_macos_screen()
                }
            };
            ui.finish(result);
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_choose_macos_screen(move |original, window| {
        if let Some(ui) = weak.upgrade() {
            let result = ui.choose(original, if window { Kind::Window } else { Kind::Display });
            ui.finish(result);
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_choose_macos_screen_preview(move |window| {
        if let Some(ui) = weak.upgrade() {
            let result = ui.choose_preview(if window { Kind::Window } else { Kind::Display });
            ui.finish(result);
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_cancel_macos_screen(move || {
        if let Some(ui) = weak.upgrade() {
            let result = ui.cancel();
            ui.finish(result);
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_grant_macos_screen_live(move |enabled| {
        if let Some(ui) = weak.upgrade() {
            let result = ui.live(enabled);
            ui.finish(result);
        }
    });
    let weak = Rc::downgrade(&ui);
    app.on_grant_macos_screen_preview(move |enabled| {
        if let Some(ui) = weak.upgrade() {
            let result = ui.set_preview(enabled);
            ui.finish(result);
        }
    });
    ui.refresh();
    (ui, updates)
}
#[cfg(target_os = "macos")]
pub(crate) fn bind(
    app: &StudioWindow,
    session: Rc<RefCell<SessionClose>>,
    selection: Selection,
    lifecycle: Lifecycle,
) -> (Rc<Ui<super::controller::Native>>, watch::Receiver<()>) {
    let main = objc2::MainThreadMarker::new().expect("Mac screen controls require main");
    let retirement = super::controller::Native::new(main).retirement();
    bind_with(
        app,
        session,
        selection,
        lifecycle,
        retirement,
        move |origin, screen| {
            Pump::for_room(
                super::controller::Controller::new(super::controller::Native::new(main), screen),
                origin,
            )
        },
    )
}
impl<P: Platform + 'static> Ui<P> {
    fn clear_preview(&self) {
        self.preview.set(false);
        self.preview_request.set(None);
        if let Some((_, port)) = self.preview_port.borrow_mut().take() {
            port.set_enabled(false);
        }
        if let Some(app) = self.window.upgrade() {
            app.set_macos_screen_preview(false);
            app.set_macos_screen_preview_available(false);
            app.set_screen_has_frame(false);
            app.set_screen_image(slint::Image::default());
        }
    }
    fn set_preview(&self, enabled: bool) -> Result<(), String> {
        if !enabled {
            self.clear_preview();
            return self.stop_local_preview();
        }
        let (pump, _, _, intent) = self.current()?;
        let (id, _) = intent
            .ok_or("Zuerst eine Bildschirmquelle für Vorschau, Live oder Original wählen.")?;
        let port = pump
            .preview(id)
            .map_err(|e| e.to_string())?
            .ok_or("Die bestätigte Bildschirmquelle ist noch nicht aktiv.")?;
        if !port.set_enabled(true) {
            return Err("Diese Bildschirmquelle ist bereits beendet.".into());
        }
        self.preview.set(true);
        *self.preview_port.borrow_mut() = Some((id, port));
        Ok(())
    }
    fn render_preview(
        &self,
        app: &StudioWindow,
        desired: Option<(Id, super::source::preview::Preview)>,
    ) {
        let grant = self
            .preview_request
            .get()
            .is_some_and(|requested| desired.as_ref().is_some_and(|(id, _)| *id == requested));
        let same = match (&*self.preview_port.borrow(), &desired) {
            (Some((old, a)), Some((id, b))) => old == id && a.same_source(b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.clear_preview();
            *self.preview_port.borrow_mut() = desired;
        }
        if grant {
            self.preview_request.set(None);
            if let Some((_, port)) = self.preview_port.borrow().as_ref() {
                self.preview.set(port.set_enabled(true));
            }
        }
        let available = self.preview_port.borrow().is_some();
        if self.preview.get()
            && let Some((_, port)) = self.preview_port.borrow().as_ref()
        {
            if let Some(image) = port.take() {
                app.set_screen_image(slint::Image::from_rgb8(slint::SharedPixelBuffer::<
                    slint::Rgb8Pixel,
                >::clone_from_slice(
                    &image.rgb,
                    image.width,
                    image.height,
                )));
                app.set_screen_has_frame(true);
            }
        }
        app.set_macos_screen_preview_available(available);
        app.set_macos_screen_preview(self.preview.get());
    }
    #[cfg(test)]
    pub(crate) fn closed_for_test(&self) -> bool {
        self.complete.get()
    }
    fn finish(self: &Rc<Self>, result: Result<(), String>) {
        *self.error.borrow_mut() = result.err().unwrap_or_default();
        self.refresh();
    }
    fn allowed(&self) -> Result<(), String> {
        let app = self.window.upgrade().ok_or("Oberfläche geschlossen.")?;
        if self.closing.get()
            || self.lifecycle.is_suspended()
            || app.get_lifecycle_reopen_required()
            || app.get_application_closing()
            || app.get_folder_picker_open()
            || app.get_document_export_active()
        {
            return Err("Bildschirmfreigabe benötigt einen aktuellen geöffneten Raum.".into());
        }
        Ok(())
    }
    fn current(&self) -> Result<(Pump<P>, Screen, Instant, Option<(Id, Mode)>), String> {
        self.allowed()?;
        let room = self.room.borrow();
        let room = room
            .as_ref()
            .ok_or("Bildschirmspur vor dem Raumöffnen vorsehen und den Raum öffnen.")?;
        if room.lease.closing() || room.generation != self.lifecycle.interruption_count() {
            return Err(
                "Bildschirmfreigabe nach Unterbrechung erneut im geöffneten Raum bestätigen."
                    .into(),
            );
        }
        Ok((
            room.pump.clone(),
            room.screen.clone(),
            room.origin,
            room.intent.get(),
        ))
    }
    fn live(&self, enabled: bool) -> Result<(), String> {
        self.current()?;
        self.selection
            .lock()
            .unwrap()
            .choose_macos_screen_live(enabled)
    }
    fn request(&self, kind: Kind, origin: Instant, original: bool) -> Result<Request, String> {
        let app = self.window.upgrade().ok_or("Oberfläche geschlossen.")?;
        let quality = match app.get_quality_index() {
            0 => Quality::P720,
            2 => Quality::P2160,
            _ => Quality::P1080,
        };
        let settings = if original {
            quality_settings(quality)
        } else {
            crate::video_source::live_settings()
        };
        let request = Request {
            kind,
            origin,
            settings,
            plan: Plan {
                width: settings.width as usize,
                height: settings.height as usize,
                fps: settings.rate_num,
                cursor: true,
            },
        };
        request.validate().map_err(|_| {
            "Mac-Bildschirm unterstützt SDR bis 2160p mit höchstens 60 Bildern/s.".to_owned()
        })?;
        Ok(request)
    }
    fn choose(&self, original: bool, kind: Kind) -> Result<(), String> {
        let (pump, screen, origin, old) = self.current()?;
        let app = self.window.upgrade().ok_or("Oberfläche geschlossen.")?;
        if app.get_macos_screen_take_active() || app.get_busy() {
            return Err("Laufende Aufnahme zuerst regulär beenden.".into());
        }
        let request = self.request(kind, origin, original)?;
        let snapshot = pump.observe().snapshot();
        let (id, mode) = if original {
            if self
                .selection
                .lock()
                .unwrap()
                .macos_screen_channel()
                .is_some_and(|c| !c.closed())
            {
                return Err("Vorherige Originalfreigabe zuerst vollständig beenden.".into());
            }
            let revision = self.next_revision.get();
            let next = revision
                .checked_add(1)
                .ok_or("Keine weitere Originalfreigabe verfügbar.")?;
            self.next_revision.set(next);
            let consent = OriginalConsent::granted(revision, true).map_err(|e| e.to_string())?;
            let (id, channel) = if let Some((from, Mode::Live | Mode::Preview)) =
                old.filter(|(id, _)| snapshot.view.owner.as_ref().is_some_and(|o| o.id == *id))
            {
                pump.handoff_original(from, request, consent)
            } else {
                pump.request_original(request, consent)
            }
            .map_err(|e| e.to_string())?;
            let result = self
                .selection
                .lock()
                .unwrap()
                .select_macos_screen(channel.clone(), quality_settings);
            if let Err(error) = result {
                channel.request_close();
                let _ = pump.cancel(id);
                return Err(error);
            }
            (id, Mode::Original)
        } else {
            if !screen.state().enabled {
                return Err("Liveversand zuerst ausdrücklich für diesen Raum freigeben.".into());
            }
            let id = match old {
                Some((from, Mode::Original)) => pump.resume_live(from, request),
                _ => pump.request(request),
            }
            .map_err(|e| e.to_string())?;
            (id, Mode::Live)
        };
        if let Some(room) = self.room.borrow().as_ref() {
            room.intent.set(Some((id, mode)));
        }
        self.clear_preview();
        Ok(())
    }
    fn cancel(&self) -> Result<(), String> {
        let (pump, _, _, intent) = self.current()?;
        self.clear_preview();
        if let Some((id, _)) = intent {
            pump.cancel(id).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub(crate) fn refresh(self: &Rc<Self>) {
        if self.refreshing.replace(true) {
            return;
        }
        struct Refreshing<'a>(&'a Cell<bool>);
        impl Drop for Refreshing<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _refreshing = Refreshing(&self.refreshing);
        let scope = self.selection.lock().unwrap().macos_screen_scope();
        let old = self
            .room
            .borrow()
            .as_ref()
            .map(|r| (r.origin, r.generation, r.pump.clone(), r.lease.clone()));
        if let Some((origin, generation, pump, lease)) = &old {
            if self.closing.get()
                || self.lifecycle.is_suspended()
                || *generation != self.lifecycle.interruption_count()
                || scope.as_ref().is_none_or(|s| s.0 != *origin)
            {
                pump.shutdown();
            }
            if pump.observe().snapshot().ended && lease.closed() {
                self.closed_origin.set(Some(*origin));
                self.room.borrow_mut().take();
            }
        }
        if self.room.borrow().is_none() && !self.closing.get() && !self.lifecycle.is_suspended() {
            if let Some((origin, screen)) = scope.filter(|s| self.closed_origin.get() != Some(s.0))
            {
                // No SDK work in the factory; the existing Pump starts idle.
                let (pump, lease) = (self.create)(origin, screen.clone());
                let bound = self.selection.lock().unwrap().bind_macos_room(&lease);
                if bound.is_ok() {
                    let weak = Rc::downgrade(self);
                    let subscription = pump.subscribe(move |_| {
                        if let Some(ui) = weak.upgrade() {
                            ui.refresh();
                        }
                    });
                    *self.room.borrow_mut() = Some(Room {
                        origin,
                        generation: self.lifecycle.interruption_count(),
                        screen,
                        pump,
                        lease,
                        _subscription: subscription,
                        intent: Cell::new(None),
                    });
                } else {
                    pump.shutdown();
                    *self.error.borrow_mut() = bound.unwrap_err();
                }
            }
        }
        if let Some(app) = self.window.upgrade() {
            let (reserved, channel) = {
                let c = self.selection.lock().unwrap();
                (c.macos_screen_reserved(), c.macos_screen_channel())
            };
            let room = self.room.borrow().as_ref().map(|r| {
                (
                    r.pump.clone(),
                    r.screen.clone(),
                    r.lease.clone(),
                    r.intent.get(),
                )
            });
            let mut picking = false;
            let mut pending = false;
            let mut active = false;
            let mut live = false;
            let mut preview = None;
            let mut status="Bildschirmspur vor dem Raumöffnen vorsehen. Im Raum jede Auswahl ausdrücklich bestätigen.".to_owned();
            let mut error = self.error.borrow().clone();
            if let Some((pump, screen, lease, intent)) = room {
                let snapshot = pump.observe().snapshot();
                picking = snapshot
                    .view
                    .owner
                    .as_ref()
                    .is_some_and(|o| o.stage == Stage::Picking);
                pending = picking || snapshot.view.queued.is_some();
                active = !snapshot.closing && !lease.closing() && self.allowed().is_ok();
                live = screen.state().enabled;
                if active && let Some((id, mode)) = intent {
                    if mode == Mode::Original || mode == Mode::Preview || live {
                        preview = pump.preview(id).ok().flatten().map(|p| (id, p));
                    }
                }
                let model = super::ui::view_model(
                    &snapshot,
                    screen.state(),
                    Request {
                        kind: Kind::Display,
                        origin: lease.origin(),
                        settings: quality_settings(Quality::P1080),
                        plan: Plan {
                            width: 1920,
                            height: 1080,
                            fps: 30,
                            cursor: true,
                        },
                    },
                    None,
                );
                status = model.status;
                if let Some((id, Mode::Preview)) = intent {
                    if snapshot.view.last.as_ref().is_some_and(|r| r.id == id)
                        && snapshot.view.owner.as_ref().is_none_or(|r| r.id != id)
                    {
                        self.preview_request.set(None);
                        status = "Lokale Bildschirmvorschau beendet. Für eine neue Quelle die Auswahl erneut öffnen.".into();
                    } else if !pending {
                        status = "Nur lokale Bildschirmvorschau. Kein Liveversand und keine Originalaufnahme aus dieser Quelle.".into();
                    }
                }
                if !model.error.is_empty() {
                    if !error.is_empty() {
                        error.push('\n');
                    }
                    error.push_str(&model.error);
                }
                if intent.is_some_and(|(_, m)| m == Mode::Original)
                    && channel.as_ref().is_some_and(Channel::ready)
                    && !pending
                {
                    status="Originalauswahl bestätigt. Host kann die nächste Aufnahme vorbereiten; bei anderer Qualität erneut freigeben.".into();
                }
            }
            app.set_macos_screen_controls(true);
            app.set_screen_supported(false);
            app.set_macos_screen_reserved(reserved);
            app.set_macos_screen_room_ready(active);
            app.set_macos_screen_picking(picking);
            app.set_macos_screen_live(live);
            app.set_screen_handover_pending(pending);
            app.set_screen_closing(self.closing.get());
            app.set_screen_status(status.into());
            app.set_macos_screen_error(error.into());
            self.render_preview(&app, preview);
            // Reuse the existing local row rendering, with no device inventory.
            device_ui::render_selection(&app, &self.selection);
        }
    }
}
/// Existing session thread only. Room creation/reset wakes one coalesced Main
/// callback; no extra worker, permanent timer or copied SDK object is involved.
pub(crate) async fn forward(window: slint::Weak<StudioWindow>, mut updates: watch::Receiver<()>) {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let queued = Arc::new(AtomicBool::new(false));
    while updates.changed().await.is_ok() {
        if queued.swap(true, Ordering::AcqRel) {
            continue;
        }
        let pending = queued.clone();
        if window
            .upgrade_in_event_loop(move |app| {
                pending.store(false, Ordering::Release);
                app.invoke_refresh_macos_screen();
            })
            .is_err()
        {
            break;
        }
    }
}
