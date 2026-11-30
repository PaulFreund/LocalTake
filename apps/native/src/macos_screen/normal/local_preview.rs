use super::*;

impl<P: Platform + 'static> Ui<P> {
    pub(super) fn choose_preview(&self, kind: Kind) -> Result<(), String> {
        let (pump, _, origin, _) = self.current()?;
        let app = self.window.upgrade().ok_or("Oberfläche geschlossen.")?;
        if app.get_macos_screen_take_active() || app.get_busy() {
            return Err("Laufende Aufnahme zuerst regulär beenden.".into());
        }
        let id = pump
            .request_preview(Request::local_preview(kind, origin))
            .map_err(|e| e.to_string())?;
        if let Some(room) = self.room.borrow().as_ref() {
            room.intent.set(Some((id, Mode::Preview)));
        }
        self.clear_preview();
        // This explicit picker action grants only the matching local thumbnail.
        // Cancellation, replacement or scope closure clears this one-use grant.
        self.preview_request.set(Some(id));
        Ok(())
    }
    pub(super) fn stop_local_preview(&self) -> Result<(), String> {
        let target = self.room.borrow().as_ref().and_then(|r| {
            r.intent
                .get()
                .and_then(|(id, mode)| (mode == Mode::Preview).then(|| (r.pump.clone(), id)))
        });
        if let Some((pump, id)) = target {
            pump.cancel(id).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
