//! Register the user's explicit Live choice without Original consent or track.
use super::*;
impl<P: Platform> ScreenUi<P> {
    pub(super) fn prepare_live(self: &Rc<Self>) {
        if self.lease.borrow().is_some() {
            return;
        }
        let Some(app) = self.app.upgrade() else {
            return;
        };
        if self.closing.get()
            || self.retiring.get()
            || self.pausing.get()
            || !self.selected.get()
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
        let revision = self.next_revision.get();
        if !(1..=9_007_199_254_740_991).contains(&revision) {
            return;
        }
        let native = self.owner.borrow();
        let Some(owner) = native.as_ref() else {
            return;
        };
        if owner.wait_prepared(Instant::now()).ok().flatten().is_none() {
            return;
        }
        let lease = Lease::pending(revision);
        lease.attach(owner.stop_control());
        let result = self
            .selection
            .lock()
            .unwrap()
            .reserve_android_live(lease.clone());
        match result {
            Ok(()) => {
                self.next_revision.set(revision + 1);
                *self.lease.borrow_mut() = Some(lease);
                self.status("Bildschirm nur für Live im Raum ausgewählt. Keine Originalspur freigegeben. Originale bei Bedarf vor dem Raumöffnen getrennt freigeben.");
                self.watch();
            }
            Err(reason) => self.status(reason),
        }
    }
}
