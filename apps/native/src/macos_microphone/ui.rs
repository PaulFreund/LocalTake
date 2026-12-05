use super::{Authorization, Backend, Media, NotStarted, requests};
use crate::StudioWindow;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};
mod sources;
pub(super) use sources::Sources;

pub(crate) struct PermissionUi<P: Backend> {
    backend: P,
    requests: requests::Owner,
    keepalive: RefCell<Option<P::KeepAlive>>,
    window: slint::Weak<StudioWindow>,
    sources: Option<Sources>,
}
impl<P: Backend> PermissionUi<P> {
    pub(crate) fn shutdown(&self) {
        if let Some(sources) = &self.sources {
            sources.shutdown();
        }
        self.requests.shutdown();
        self.keepalive.borrow_mut().take();
    }
    fn refresh(&self, app: &StudioWindow) {
        for media in [Media::Microphone, Media::Camera] {
            let Some((snapshot, state)) = self
                .requests
                .snapshot(media, || self.backend.snapshot(media))
            else {
                return;
            };
            if let Some(sources) = &self.sources {
                let granted = snapshot.capture_allowed()
                    && !state.pending
                    && state.process_media.is_none()
                    && !state.process_closed;
                if !granted {
                    match media {
                        Media::Microphone => sources.revoke_inputs(),
                        Media::Camera => sources.revoke_cameras(),
                    }
                }
                match media {
                    Media::Microphone => app.set_microphone_selection_supported(granted),
                    Media::Camera => {
                        app.set_camera_selection_supported(granted && sources.camera_supported())
                    }
                }
            }
            let supported = self
                .sources
                .as_ref()
                .is_some_and(|s| media == Media::Microphone || s.camera_supported());
            Self::render(app, snapshot, state, supported);
        }
        if let Some(sources) = &self.sources {
            sources.render(app);
        }
    }
    fn render(
        app: &StudioWindow,
        snapshot: super::Snapshot,
        state: requests::Status,
        sources: bool,
    ) {
        let media = snapshot.media;
        let pending =
            (state.pending && state.media == Some(media)) || state.process_media == Some(media);
        let busy = state.pending || state.process_media.is_some() || state.process_closed;
        let visible = snapshot.requestable() && !busy;
        let granted = !pending
            && snapshot.policy().is_ok()
            && snapshot.authorization == Authorization::Authorized;
        let mut message = snapshot.message_with_selection(
            pending,
            state.dispatch_failed && state.media == Some(media),
            sources,
        );
        if state.process_closed {
            message.push_str(" Weitere Systemfragen sind in diesem App-Prozess nicht verfügbar.");
        } else if state.process_media.is_some_and(|other| other != media) {
            message.push_str(
                " Bitte zuerst die offene Systemfrage für die andere Quelle beantworten.",
            );
        }
        match media {
            Media::Microphone => {
                app.set_microphone_permission_required(true);
                app.set_microphone_permission_request_label(
                    "macOS-Mikrofonzugriff erlauben".into(),
                );
                app.set_microphone_permission_request_visible(visible);
                app.set_microphone_permission_pending(pending);
                app.set_microphone_permission_granted(granted);
                app.set_microphone_permission_status(message.into());
            }
            Media::Camera => {
                app.set_camera_permission_required(true);
                app.set_camera_permission_request_label("macOS-Kamerazugriff erlauben".into());
                app.set_camera_permission_request_visible(visible);
                app.set_camera_permission_pending(pending);
                app.set_camera_permission_granted(granted);
                app.set_camera_permission_status(message.into());
            }
        }
    }
    fn request(&self, media: Media, app: &StudioWindow) {
        if app.get_busy()
            || app.get_source_choice_locked()
            || app.get_devices_busy()
            || app.get_camera_permission_pending()
            || app.get_microphone_permission_pending()
        {
            return;
        }
        let Some((snapshot, _)) = self
            .requests
            .snapshot(media, || self.backend.snapshot(media))
        else {
            return;
        };
        let Some(callback) = self.requests.begin(media, snapshot) else {
            self.refresh(app);
            return;
        };
        self.refresh(app);
        if !callback.current() {
            callback.not_started();
            return;
        }
        let (reply, window) = (callback.clone(), self.window.clone());
        fn send_sync<T: Send + Sync>() {}
        send_sync::<requests::Callback>();
        send_sync::<slint::Weak<StudioWindow>>();
        let result = self.backend.request(media, move |_granted| {
            reply.notify(|update| {
                window
                    .upgrade_in_event_loop(move |app| {
                        update.apply(|| app.invoke_refresh_microphone_permission());
                    })
                    .map_err(|_| ())
            });
        });
        match result {
            Ok(handle) => {
                // API may invoke a reply inline. There is no RefCell borrow
                // across that API, and the block was owned locally during it.
                if callback.current() {
                    let previous = self.keepalive.borrow_mut().replace(handle);
                    drop(previous);
                }
            }
            Err(NotStarted(message)) => {
                callback.not_started();
                if callback.current()
                    && let Some((_, state)) = self.requests.snapshot(media, || snapshot)
                {
                    if !state.closed {
                        app.set_source_error(message.into());
                        self.refresh(app);
                    }
                }
            }
        }
    }
    fn choose(&self, app: &StudioWindow, media: Media, source: Option<i32>, device: i32) {
        let Some(sources) = &self.sources else {
            return;
        };
        if app.get_busy()
            || (app.get_source_choice_locked() && !sources.room_devices(app))
            || app.get_devices_busy()
            || app.get_screen_handover_pending()
        {
            return;
        }
        let Some((snapshot, state)) = self
            .requests
            .snapshot(media, || self.backend.snapshot(media))
        else {
            return;
        };
        if !snapshot.capture_allowed()
            || state.pending
            || state.process_media.is_some()
            || state.process_closed
        {
            let message = match media {
                Media::Microphone => {
                    sources.revoke_inputs();
                    "Zuerst die aktuelle macOS-Mikrofonfreigabe prüfen."
                }
                Media::Camera => {
                    sources.revoke_cameras();
                    "Zuerst die aktuelle macOS-Kamerafreigabe prüfen."
                }
            };
            app.set_source_error(message.into());
            self.refresh(app);
            return;
        }
        let result = match media {
            Media::Microphone => sources.choose(app, source, device),
            Media::Camera => sources.choose_camera(app, source, device),
        };
        app.set_source_error(result.err().unwrap_or_default().into());
        self.refresh(app);
    }
}
impl<P: Backend> Drop for PermissionUi<P> {
    fn drop(&mut self) {
        if let Some(sources) = &self.sources {
            sources.shutdown();
        }
        self.requests.shutdown();
        self.keepalive.get_mut().take();
    }
}
pub(super) fn bind<P: Backend>(app: &StudioWindow, backend: P) -> Rc<PermissionUi<P>> {
    bind_inner(app, backend, None)
}
pub(super) fn bind_sources<P: Backend>(
    app: &StudioWindow,
    backend: P,
    sources: Sources,
) -> Rc<PermissionUi<P>> {
    bind_inner(app, backend, Some(sources))
}
fn bind_inner<P: Backend>(
    app: &StudioWindow,
    backend: P,
    sources: Option<Sources>,
) -> Rc<PermissionUi<P>> {
    let owner = Rc::new(PermissionUi {
        backend,
        requests: requests::Owner::default(),
        keepalive: RefCell::new(None),
        window: app.as_weak(),
        sources,
    });
    let (weak, window) = (Rc::downgrade(&owner), app.as_weak());
    app.on_refresh_microphone_permission(move || {
        if let (Some(owner), Some(app)) = (weak.upgrade(), window.upgrade()) {
            owner.refresh(&app);
        }
    });
    let (weak, window) = (Rc::downgrade(&owner), app.as_weak());
    app.on_refresh_camera_permission(move || {
        if let (Some(owner), Some(app)) = (weak.upgrade(), window.upgrade()) {
            owner.refresh(&app);
        }
    });
    let (weak, window) = (Rc::downgrade(&owner), app.as_weak());
    app.on_request_microphone_permission(move || {
        if let (Some(owner), Some(app)) = (weak.upgrade(), window.upgrade()) {
            owner.request(Media::Microphone, &app);
        }
    });
    let (weak, window) = (Rc::downgrade(&owner), app.as_weak());
    app.on_request_camera_permission(move || {
        if let (Some(owner), Some(app)) = (weak.upgrade(), window.upgrade()) {
            owner.request(Media::Camera, &app);
        }
    });
    if owner.sources.is_some() {
        let (weak, window) = (Rc::downgrade(&owner), app.as_weak());
        app.on_authorize_microphone(move |index| {
            if let (Some(owner), Some(app)) = (weak.upgrade(), window.upgrade()) {
                owner.choose(&app, Media::Microphone, None, index);
            }
        });
        let (weak, window) = (Rc::downgrade(&owner), app.as_weak());
        app.on_replace_microphone(move |source, device| {
            if let (Some(owner), Some(app)) = (weak.upgrade(), window.upgrade()) {
                owner.choose(&app, Media::Microphone, Some(source), device);
            }
        });
    }
    if owner
        .sources
        .as_ref()
        .is_some_and(Sources::camera_supported)
    {
        let (weak, window) = (Rc::downgrade(&owner), app.as_weak());
        app.on_authorize_camera(move |index| {
            if let (Some(owner), Some(app)) = (weak.upgrade(), window.upgrade()) {
                owner.choose(&app, Media::Camera, None, index);
            }
        });
        let (weak, window) = (Rc::downgrade(&owner), app.as_weak());
        app.on_replace_camera(move |source, device| {
            if let (Some(owner), Some(app)) = (weak.upgrade(), window.upgrade()) {
                owner.choose(&app, Media::Camera, Some(source), device);
            }
        });
    }
    owner.refresh(app);
    owner
}
