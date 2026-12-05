//! Volatile, explicit consent. No device opens here; IDs never leave this owner.
use super::{
    audio_source::Microphone,
    devices::Kind,
    media_recorder::{Spec, quality_settings},
    media_take::MAX_TRACKS,
    video_source::Camera,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::watch;
#[cfg(any(target_os = "macos", target_os = "android", target_os = "ios", test))]
use std::sync::Weak;
#[cfg(any(target_os = "ios", test))]
pub(crate) mod ios_camera;
#[cfg(any(target_os = "ios", test))]
mod ios_input;
#[cfg(any(target_os = "ios", test))]
pub(crate) use ios_input::InputChange as IosInputChange;
#[cfg(any(target_os = "ios", test))]
mod ios_playback;
#[cfg(any(target_os = "ios", test))]
mod ios_screen;
#[cfg(any(target_os = "ios", test))]
pub(crate) use ios_playback::factory as ios_playback_factory;
#[cfg(any(target_os = "android", test))]
mod android_camera;
#[cfg(any(target_os = "android", test))]
mod android_screen;
#[cfg(any(target_os = "macos", test))]
mod macos_camera;
#[cfg(any(target_os = "macos", test))]
mod macos_input;
#[cfg(any(target_os = "macos", test))]
mod macos_screen;

pub(crate) type Selection = Arc<Mutex<Choices>>;
struct Choice {
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
    device_slot: Option<usize>,
    #[cfg(any(target_os = "android", test))]
    android_camera: Option<super::android_camera::Camera>,
    #[cfg(any(target_os = "macos", test))]
    mac_input: Option<super::audio_source::macos_input::Input>,
    #[cfg(any(target_os = "macos", test))]
    macos_camera: Option<super::macos_camera::Camera>,
    id: String,
    kind: Kind,
    label: String,
    spec: Spec,
    #[cfg(any(target_os = "ios", test))]
    ios_input: Option<super::ios_audio::scope::Input>,
    #[cfg(any(target_os = "ios", test))]
    ios_camera: Option<ios_camera::Opening>,
}
#[derive(Default)]
pub(crate) struct Choices {
    entries: Vec<Choice>,
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
    next_camera_slot: usize,
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
    next_microphone_slot: usize,
    #[cfg(any(target_os = "macos", test))]
    active_mac_inputs: Vec<Weak<super::audio_source::macos_input::Room>>,
    #[cfg(any(target_os = "macos", test))]
    active_macos_cameras: Vec<Weak<super::macos_camera::Room>>,
    #[cfg(any(target_os = "android", test))]
    active_android_cameras: Vec<Weak<super::android_camera::Room>>,
    #[cfg(any(target_os = "ios", test))]
    active_ios_cameras: Vec<Weak<ios_camera::Room>>,
    #[cfg(any(target_os = "ios", test))]
    active_ios_inputs: Vec<Weak<super::ios_audio::scope::Room>>,
    #[cfg(any(target_os = "android", test))]
    android_screen: Option<android_screen::Choice>,
    #[cfg(any(target_os = "macos", test))]
    macos_screen: macos_screen::Choice,
    #[cfg(windows)]
    screen: Option<super::screen_source::Screen>,
    locked: bool,
    live_requested: bool,
    active_live: Option<localtake_native_core::live::Camera>,
    screen_requested: bool,
    active_screen: Option<localtake_native_core::live::Screen>,
    audio_requested: bool,
    active_audio: Option<localtake_native_core::live_audio::Audio>,
    original_audio_mute: Arc<AtomicBool>,
    original_video_mute: Arc<AtomicBool>,
    active_sources: Option<watch::Sender<Arc<Vec<Spec>>>>,
    /// Device ids chosen for the room's single live camera/microphone slot;
    /// None (or a removed id) means the first of that kind.
    live_camera: Option<String>,
    live_microphone: Option<String>,
    #[cfg(any(target_os = "ios", test))]
    ios_playback: Option<ios_playback::Opening>,
    #[cfg(any(target_os = "ios", test))]
    ios_output: Option<super::ios_audio::scope::Output>,
    #[cfg(any(target_os = "ios", test))]
    active_ios_playback: Option<ios_playback::Bound>,
    #[cfg(any(target_os = "ios", test))]
    active_ios_output: Option<super::ios_audio::scope::Room>,
    #[cfg(any(target_os = "ios", test))]
    ios_screen: ios_screen::Choice,
}
pub(crate) struct Consent {
    #[cfg(any(target_os = "ios", test))]
    ios_output_end: Option<Arc<ios_playback::Grant>>,
    #[cfg(any(target_os = "ios", test))]
    ios_screen: Option<crate::ios_screen::room::Lease>,
    selection: Selection,
    camera: Option<localtake_native_core::live::Camera>,
    screen: Option<localtake_native_core::live::Screen>,
    audio: Option<localtake_native_core::live_audio::Audio>,
    sources: watch::Receiver<Arc<Vec<Spec>>>,
}
impl Consent {
    #[cfg(any(target_os = "ios", test))]
    pub(crate) async fn close_ios_playback(&self) {
        if let Some(grant) = self.ios_output_end.as_ref().filter(|grant| grant.needs_end()) {
            grant.wait_ended().await;
        }
    }
    pub(crate) fn bind_screen(&mut self, screen: localtake_native_core::live::Screen) {
        let mut choices = self.selection.lock().unwrap();
        screen.set_enabled(choices.screen_requested);
        choices.active_screen = Some(screen.clone());
        self.screen = Some(screen);
    }
    pub(crate) fn source_updates(&self) -> watch::Receiver<Arc<Vec<Spec>>> {
        self.sources.clone()
    }
    pub(crate) fn bind_audio(&mut self, audio: localtake_native_core::live_audio::Audio) {
        let mut choices = self.selection.lock().unwrap();
        audio.set_enabled(choices.audio_requested);
        choices.active_audio = Some(audio.clone());
        self.audio = Some(audio);
    }
    pub(crate) fn bind_live(&mut self, camera: localtake_native_core::live::Camera) {
        let mut choices = self.selection.lock().unwrap();
        camera.set_enabled(choices.live_requested());
        choices.active_live = Some(camera.clone());
        self.camera = Some(camera);
    }
}
impl Drop for Consent {
    fn drop(&mut self) {
        // Revoke factories before unlocking/reusing this room's selection.
        // This is Rust-only cancellation, with no native calls under the lock.
        #[cfg(any(target_os = "ios", test))]
        let output_unconfirmed = self.ios_output_end.as_ref().is_some_and(|g| g.needs_end() && !g.ended());
        #[cfg(not(any(target_os = "ios", test)))]
        let output_unconfirmed = false;
        let mut choices = self.selection.lock().unwrap();
        #[cfg(any(target_os = "ios", test))]
        {
            choices.revoke_ios_cameras();
            choices.revoke_ios_inputs();
            choices.revoke_ios_room_playback();
            choices.active_ios_output.take();
        }
        #[cfg(any(target_os = "android", test))]
        {
            choices.revoke_android_cameras();
            choices.active_android_cameras.clear();
        }
        #[cfg(any(target_os = "macos", test))]
        {
            choices.revoke_mac_inputs();
            choices.revoke_macos_cameras();
            choices.active_mac_inputs.clear();
            choices.active_macos_cameras.clear();
        }
        #[cfg(any(target_os = "ios", test))]
        let screen_unconfirmed = self.retire_ios_screen(&mut choices, output_unconfirmed);
        #[cfg(not(any(target_os = "ios", test)))]
        let screen_unconfirmed = false;
        if let Some(camera) = self.camera.take() {
            camera.set_enabled(false);
        }
        choices.active_live = None;
        if let Some(screen) = self.screen.take() {
            screen.set_enabled(false);
        }
        choices.active_screen = None;
        if let Some(audio) = self.audio.take() {
            audio.set_enabled(false);
        }
        choices.active_audio = None;
        choices.active_sources = None;
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        {
            if !choices.has_camera() {
                choices.original_video_mute.store(false, Ordering::Release);
            }
            if !choices.has_microphone() {
                choices.original_audio_mute.store(false, Ordering::Release);
            }
        }
        #[cfg(any(target_os = "android", test))]
        if let Some(choice) = &mut choices.android_screen {
            choice.closed = true;
            choice.lease.request_close();
        }
        #[cfg(any(target_os = "macos", test))]
        choices.macos_screen.reset();
        // An abandoned recorder has no actual output-join receipt.
        choices.locked = output_unconfirmed || screen_unconfirmed;
    }
}
pub(crate) fn freeze(selection: Selection) -> Option<(Vec<Spec>, Consent)> {
    let (specs, sources, ios_audio) = {
        let mut choices = selection.lock().unwrap();
        if choices.locked {
            return None;
        }
        #[cfg(any(target_os = "ios", test))]
        if !choices.ios_screen_ready() {
            return None;
        }
        #[cfg(any(target_os = "android", test))]
        if choices
            .android_screen
            .as_ref()
            .is_some_and(|c| c.lease.closing() || c.lease.origin().is_some())
        {
            return None;
        }
        #[cfg(any(target_os = "android", test))]
        if !choices.android_cameras_ready() {
            return None;
        }
        #[cfg(any(target_os = "macos", test))]
        if !choices.mac_inputs_ready() || !choices.macos_cameras_ready() {
            return None;
        }
        #[cfg(any(target_os = "ios", test))]
        if !choices.ios_cameras_ready() {
            return None;
        }
        choices.locked = true;
        #[cfg(any(target_os = "android", test))]
        choices.bind_android_cameras();
        #[cfg(any(target_os = "macos", test))]
        choices.bind_mac_inputs();
        #[cfg(any(target_os = "macos", test))]
        choices.bind_macos_cameras();
        #[cfg(any(target_os = "ios", test))]
        choices.bind_ios_cameras();
        #[cfg(any(target_os = "ios", test))]
        let ios_audio = {
            let inputs = choices.bind_ios_inputs();
            choices.active_ios_output = choices.ios_output.as_mut().map(|output| output.bind());
            choices.bind_ios_playback(&inputs)
        };
        #[cfg(not(any(target_os = "ios", test)))]
        let ios_audio = ();
        let specs = choices.specs();
        let (sender, sources) = watch::channel(Arc::new(specs.clone()));
        choices.active_sources = Some(sender);
        (specs, sources, ios_audio)
    };
    #[cfg(not(any(target_os = "ios", test)))]
    let _ = ios_audio;
    Some((
        specs,
        Consent {
            #[cfg(any(target_os = "ios", test))]
            ios_output_end: ios_audio,
            #[cfg(any(target_os = "ios", test))]
            ios_screen: None,
            selection,
            camera: None,
            screen: None,
            audio: None,
            sources,
        },
    ))
}
impl Choices {
    pub(crate) fn microphone_at(&self, index: usize) -> bool {
        self.entries
            .get(index)
            .is_some_and(|entry| entry.kind == Kind::Input)
    }
    fn editable(&self) -> Result<(), String> {
        if self.locked {
            Err("Zum Ändern oder Sperren der Quellen zuerst den Raum trennen.".into())
        } else {
            Ok(())
        }
    }
    /// Windows: an open room may change its screen share between takes. The
    /// change is staged like a device replacement; a running take keeps its
    /// own pinned sources (the caller only offers this while no take runs).
    pub(crate) fn screen_in_room(&self) -> bool {
        #[cfg(windows)]
        {
            self.locked && self.active_sources.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
    /// An open room can revise supported camera and microphone choices.
    pub(crate) fn devices_in_room(&self) -> bool {
        cfg!(any(windows, target_os = "macos", target_os = "android"))
            && self.locked
            && self.active_sources.is_some()
    }
    #[cfg(any(target_os = "macos", target_os = "android", target_os = "ios", test))]
    fn scoped_device_editable(&self) -> Result<(), String> {
        if self.active_sources.is_some() {
            Ok(())
        } else {
            self.editable()
        }
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
    fn device_slot(&mut self, kind: Kind, index: Option<usize>) -> usize {
        if let Some(slot) = index.and_then(|i| self.entries.get(i)?.device_slot) {
            return slot;
        }
        let next = match kind {
            Kind::Camera => &mut self.next_camera_slot,
            _ => &mut self.next_microphone_slot,
        };
        *next += 1;
        *next
    }
    fn screen_editable(&self) -> Result<(), String> {
        if self.screen_in_room() {
            Ok(())
        } else {
            self.editable()
        }
    }
    fn publish_sources(&self) {
        if let Some(sender) = &self.active_sources {
            sender.send_replace(Arc::new(self.specs()));
        }
    }
    fn clean_label(label: String) -> String {
        label
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(256)
            .collect()
    }
    fn choice(kind: Kind, id: String, label: String) -> Result<Choice, String> {
        if !matches!(kind, Kind::Camera | Kind::Input) {
            return Err("Nur Kamera oder Mikrofon auswählbar.".into());
        }
        let label = Self::clean_label(label);
        let spec = match kind {
            Kind::Camera => Spec::Video {
                #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                device_id: Some(id.as_str().into()),
                live_source: Some(
                    Camera::selected(id.clone())
                        .map_err(|e| e.to_string())?
                        .live_factory(),
                ),
                source: Camera::selected(id.clone())
                    .map_err(|e| e.to_string())?
                    .factory(),
                settings: quality_settings,
                label: String::new(),
            },
            Kind::Input => Spec::Audio {
                #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                device_id: Some(id.as_str().into()),
                #[cfg(all(target_os = "ios", not(test)))]
                device_id: None,
                live_source: Some(
                    Microphone::selected(id.clone())
                        .map_err(|e| e.to_string())?
                        .live_factory(),
                ),
                source: Microphone::selected(id.clone())
                    .map_err(|e| e.to_string())?
                    .factory(),
                label: String::new(),
            },
            _ => unreachable!(),
        };
        Ok(Choice {
            #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
            device_slot: None,
            #[cfg(any(target_os = "android", test))]
            android_camera: None,
            #[cfg(any(target_os = "macos", test))]
            mac_input: None,
            #[cfg(any(target_os = "macos", test))]
            macos_camera: None,
            #[cfg(any(target_os = "ios", test))]
            ios_input: None,
            #[cfg(any(target_os = "ios", test))]
            ios_camera: None,
            id,
            kind,
            label,
            spec,
        })
    }
    pub(crate) fn add(&mut self, kind: Kind, id: String, label: String) -> Result<(), String> {
        let android_input = cfg!(target_os = "android") && kind == Kind::Input && self.devices_in_room();
        if !self.screen_in_room() && !android_input {
            self.editable()?;
        }
        #[cfg(any(target_os = "android", test))]
        if kind == Kind::Camera && self.entries.iter().any(|e| e.android_camera.is_some()) {
            return Err("Android-Kamera aus der aktuellen Liste erneut auswählen.".into());
        }
        #[cfg(any(target_os = "macos", test))]
        if kind == Kind::Camera
            && self
                .entries
                .iter()
                .any(|entry| entry.macos_camera.is_some())
        {
            return Err("Mac-Kamera aus der aktuellen Liste erneut auswählen.".into());
        }
        #[cfg(any(target_os = "macos", test))]
        if kind == Kind::Input && self.entries.iter().any(|entry| entry.mac_input.is_some()) {
            return Err("Mac-Mikrofon erneut aus der aktuellen Geräteliste auswählen.".into());
        }
        #[cfg(any(target_os = "ios", test))]
        if kind == Kind::Camera && self.entries.iter().any(|entry| entry.ios_camera.is_some()) {
            return Err("iOS-Kamera erneut aus der aktuellen Kameraliste auswählen.".into());
        }
        #[cfg(any(target_os = "ios", test))]
        if kind == Kind::Input && self.ios_output.is_some() {
            return Err("Zuerst die reine Empfangsfreigabe zurücknehmen.".into());
        }
        if self.entries.iter().any(|s| s.id == id && s.kind == kind) {
            return Ok(());
        }
        if self.len() >= MAX_TRACKS {
            return Err(format!("Höchstens {MAX_TRACKS} Aufnahmequellen freigeben."));
        }
        let first = !self.entries.iter().any(|s| s.kind == kind);
        #[cfg_attr(not(any(windows, target_os = "android")), allow(unused_mut))]
        let mut entry = Self::choice(kind, id, label)?;
        #[cfg(any(windows, target_os = "android"))]
        {
            // A new choice never reuses a removed slot while the recorder
            // may still have the older layout pinned.
            entry.device_slot = Some(self.device_slot(kind, None));
        }
        self.entries.push(entry);
        self.chosen_for_room(kind, first);
        self.publish_sources();
        Ok(())
    }
    /// Paul, 25.11.: a chosen camera/microphone is live in the room at once,
    /// already before any take. The first device of a kind therefore carries
    /// the live request itself; a replacement keeps the current choice.
    /// (The pickers used to request live right after authorizing, but on
    /// macOS/iOS/Android the device arrives asynchronously, so that request
    /// found no device and the later arrival reset it: the Mac sent nothing.)
    pub(super) fn chosen_for_room(&mut self, kind: Kind, first: bool) {
        match kind {
            Kind::Camera if first => {
                self.live_requested = true;
                if let Some(camera) = &self.active_live {
                    camera.set_enabled(true);
                }
            }
            Kind::Input if first => {
                self.audio_requested = true;
                if let Some(audio) = &self.active_audio {
                    audio.set_enabled(true);
                }
            }
            _ => {}
        }
    }
    /// Explicit same-kind replacement. The Windows recorder keeps the old
    /// source until a newly selected device delivers valid media.
    pub(crate) fn replace(
        &mut self,
        index: usize,
        kind: Kind,
        id: String,
        label: String,
    ) -> Result<(), String> {
        let old = self
            .entries
            .get(index)
            .ok_or("Aufnahmequelle nicht mehr vorhanden.")?;
        if old.kind != kind {
            return Err("Kamera nur durch Kamera, Mikrofon nur durch Mikrofon ersetzen.".into());
        }
        #[cfg(any(target_os = "android", test))]
        if old.android_camera.is_some() {
            return Err("Android-Kamera aus der aktuellen Liste erneut auswählen.".into());
        }
        #[cfg(any(target_os = "macos", test))]
        if old.macos_camera.is_some() {
            return Err("Mac-Kamera aus der aktuellen Liste erneut auswählen.".into());
        }
        #[cfg(any(target_os = "macos", test))]
        if old.mac_input.is_some() {
            return Err("Mac-Mikrofon erneut aus der aktuellen Geräteliste auswählen.".into());
        }
        #[cfg(any(target_os = "ios", test))]
        if old.ios_camera.is_some() {
            return Err("iOS-Kamera erneut aus der aktuellen Kameraliste auswählen.".into());
        }
        if old.id == id {
            // Explicitly confirming the same selected device is also a retry,
            // including after unplug/replug or a failed preparation/take.
            #[cfg(any(windows, target_os = "android"))]
            self.entries[index].spec.retry_device();
            if let Some(sender) = &self.active_sources {
                sender.send_replace(Arc::new(self.specs()));
            }
            return Ok(());
        }
        if self
            .entries
            .iter()
            .enumerate()
            .any(|(i, s)| i != index && s.kind == kind && s.id == id)
        {
            return Err("Dieses Gerät ist bereits als andere Aufnahmequelle freigegeben.".into());
        }
        let was_live = self.live_id(kind) == Some(self.entries[index].id.as_str());
        let new_id = id.clone();
        #[cfg_attr(not(any(windows, target_os = "android")), allow(unused_mut))]
        let mut entry = Self::choice(kind, id, label)?;
        #[cfg(any(windows, target_os = "android"))]
        {
            entry.device_slot = old.device_slot;
        }
        self.entries[index] = entry;
        // The replacement keeps the row's live role.
        if was_live {
            match kind {
                Kind::Camera => self.live_camera = Some(new_id),
                Kind::Input => self.live_microphone = Some(new_id),
                _ => {}
            }
        }
        if let Some(sender) = &self.active_sources {
            sender.send_replace(Arc::new(self.specs()));
        }
        Ok(())
    }
    pub(crate) fn remove(&mut self, index: usize) -> Result<(), String> {
        #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
        let room_device = self.devices_in_room()
            && self
                .entries
                .get(index)
                .is_some_and(|entry| entry.device_slot.is_some());
        #[cfg(not(any(windows, target_os = "macos", target_os = "android", test)))]
        let room_device = false;
        #[cfg(any(target_os = "ios", test))]
        let room_device = room_device && !self.is_ios_original_camera(index) && !self.is_ios_input(index);
        self.remove_entry(index, room_device)
    }
    fn remove_entry(&mut self, index: usize, room_device: bool) -> Result<(), String> {
        if !room_device {
            self.editable()?;
        }
        #[cfg(any(target_os = "android", test))]
        if index == self.entries.len()
            && let Some(choice) = &self.android_screen
        {
            choice.lease.request_close();
            if !choice.lease.settled() {
                return Err("Android-Bildschirmfreigabe wird vollständig beendet …".into());
            }
            self.android_screen.take();
            return Ok(());
        }
        #[cfg(any(target_os = "macos", test))]
        if index == self.entries.len() {
            self.macos_screen.clear();
        }
        #[cfg(windows)]
        if index == self.entries.len() {
            self.screen.take();
            self.screen_requested = false;
        }
        if let Some(entry) = self.entries.get(index) {
            if room_device && self.live_id(entry.kind) == Some(entry.id.as_str()) {
                match entry.kind {
                    Kind::Camera => {
                        if let Some(live) = &self.active_live {
                            live.set_enabled(false);
                        }
                    }
                    Kind::Input => {
                        if let Some(live) = &self.active_audio {
                            live.set_enabled(false);
                        }
                    }
                    _ => {}
                }
            }
            self.entries.remove(index);
        }
        if !self.has_camera() {
            self.live_requested = false;
            if !room_device {
                self.original_video_mute.store(false, Ordering::Release);
            }
        }
        if !self.has_microphone() {
            self.audio_requested = false;
            if !room_device {
                self.original_audio_mute.store(false, Ordering::Release);
            }
        }
        if room_device {
            self.publish_sources();
        }
        Ok(())
    }
    pub(crate) fn clear(&mut self) -> Result<(), String> {
        self.editable()?;
        #[cfg(any(target_os = "ios", test))]
        self.clear_ios_screen()?;
        #[cfg(any(target_os = "android", test))]
        if let Some(choice) = &self.android_screen {
            choice.lease.request_close();
            if !choice.lease.settled() {
                return Err("Android-Bildschirmfreigabe wird vollständig beendet …".into());
            }
        }
        #[cfg(any(target_os = "android", test))]
        self.android_screen.take();
        #[cfg(any(target_os = "ios", test))]
        self.cancel_ios_playback();
        #[cfg(any(target_os = "ios", test))]
        self.ios_output.take();
        self.entries.clear();
        #[cfg(any(target_os = "macos", test))]
        self.macos_screen.clear();
        #[cfg(windows)]
        self.screen.take();
        self.live_requested = false;
        self.screen_requested = false;
        self.audio_requested = false;
        self.original_audio_mute.store(false, Ordering::Release);
        self.original_video_mute.store(false, Ordering::Release);
        Ok(())
    }
    pub(crate) fn locked(&self) -> bool {
        self.locked
    }
    pub(crate) fn original_muted(&self, kind: Kind) -> bool {
        match kind {
            Kind::Camera => self.original_video_mute.load(Ordering::Acquire),
            Kind::Input => self.original_audio_mute.load(Ordering::Acquire),
            _ => false,
        }
    }
    pub(crate) fn toggle_original_mute(&self, kind: Kind) -> Result<(), String> {
        let gate = match kind {
            Kind::Camera if self.has_camera() => &self.original_video_mute,
            Kind::Input if self.has_microphone() => &self.original_audio_mute,
            _ => return Err("Zuerst eine passende Aufnahmequelle freigeben.".into()),
        };
        gate.fetch_xor(true, Ordering::AcqRel);
        Ok(())
    }
    pub(crate) fn has_camera(&self) -> bool {
        self.entries.iter().any(|s| {
            if s.kind != Kind::Camera {
                return false;
            }
            #[cfg(any(target_os = "android", test))]
            if let Some(camera) = &s.android_camera {
                return camera.current();
            }
            #[cfg(any(target_os = "macos", test))]
            if let Some(camera) = &s.macos_camera {
                return camera.current();
            }
            #[cfg(any(target_os = "ios", test))]
            if let Some(opening) = &s.ios_camera {
                return opening.current();
            }
            true
        })
    }
    pub(crate) fn has_microphone(&self) -> bool {
        self.entries.iter().any(|s| s.kind == Kind::Input)
    }
    pub(crate) fn audio_requested(&self) -> bool {
        self.audio_requested
    }
    pub(crate) fn choose_audio(&mut self, enabled: bool) -> Result<(), String> {
        self.editable()?;
        if enabled && !self.has_microphone() {
            return Err("Zuerst ein Mikrofon freigeben.".into());
        }
        self.audio_requested = enabled;
        Ok(())
    }
    pub(crate) fn toggle_audio(&self) -> Result<(), String> {
        if !self.locked || !self.audio_requested {
            return Err("Live-Audio vor dem Raumöffnen ausdrücklich freigeben.".into());
        }
        let audio = self
            .active_audio
            .as_ref()
            .ok_or("Live-Audio ist für diesen Raum nicht gebunden.")?;
        audio.set_enabled(!audio.state().enabled);
        Ok(())
    }
    pub(crate) fn live_requested(&self) -> bool {
        self.live_requested && self.has_camera()
    }
    pub(crate) fn choose_live(&mut self, enabled: bool) -> Result<(), String> {
        self.editable()?;
        if enabled && !self.has_camera() {
            return Err("Zuerst eine Kamera freigeben.".into());
        }
        self.live_requested = enabled;
        Ok(())
    }
    pub(crate) fn toggle_live(&self) -> Result<(), String> {
        if !self.locked || !self.live_requested {
            return Err("Live-Kamera vor dem Raumöffnen ausdrücklich freigeben.".into());
        }
        let camera = self
            .active_live
            .as_ref()
            .ok_or("Live-Kamera ist für diesen Raum nicht gebunden.")?;
        if !camera.state().enabled && !self.has_camera() {
            return Err(
                "Kamerafreigabe nicht mehr aktuell. Nach dem Trennen erneut wählen.".into(),
            );
        }
        camera.set_enabled(!camera.state().enabled);
        Ok(())
    }
    pub(crate) fn screen_live_requested(&self) -> bool {
        self.screen_requested
    }
    pub(crate) fn screen_live_available(&self) -> bool {
        #[cfg(any(target_os = "android", test))]
        if self.android_screen.is_some() {
            return self.android_screen_live_available();
        }
        #[cfg(windows)]
        {
            self.screen.as_ref().is_some_and(|s| s.uses_guarded_sdr())
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
    pub(crate) fn choose_screen_live(&mut self, enabled: bool) -> Result<(), String> {
        #[cfg(any(target_os = "android", test))]
        if self.android_screen.is_some() {
            return self.choose_android_screen_live(enabled);
        }
        self.screen_editable()?;
        if enabled && !self.screen_live_available() {
            return Err("Zuerst die geprüfte SDR-Screen-Quelle freigeben.".into());
        }
        self.screen_requested = enabled;
        // In an open room this explicit choice starts/stops the live share.
        if self.screen_in_room()
            && let Some(screen) = &self.active_screen
        {
            screen.set_enabled(enabled);
        }
        Ok(())
    }
    pub(crate) fn toggle_screen_live(&self) -> Result<(), String> {
        #[cfg(any(target_os = "ios", test))]
        if self.ios_screen.room.is_some() {
            return self.pause_ios_screen();
        }
        #[cfg(any(target_os = "android", test))]
        if self.android_screen.is_some() && !self.android_screen_live_available() {
            return Err("Android-Bildschirmfreigabe beendet. Erneut auswählen und Live ausdrücklich freigeben.".into());
        }
        if !self.locked || !self.screen_requested {
            return Err("Screen live vor dem Raumöffnen ausdrücklich freigeben.".into());
        }
        let screen = self
            .active_screen
            .as_ref()
            .ok_or("Screen live ist für diesen Raum nicht gebunden.")?;
        screen.set_enabled(!screen.state().enabled);
        Ok(())
    }
    pub(crate) fn pause_live(&self) {
        if let Some(screen) = &self.active_screen {
            screen.set_enabled(false);
        }
        if let Some(camera) = &self.active_live {
            camera.set_enabled(false);
        }
        if let Some(audio) = &self.active_audio {
            audio.set_enabled(false);
        }
    }
    pub(crate) fn len(&self) -> usize {
        #[cfg(not(any(target_os = "macos", test)))]
        let extra = 0;
        #[cfg(any(target_os = "macos", test))]
        let extra = usize::from(self.macos_screen.reserved);
        #[cfg(any(target_os = "android", test))]
        let extra = extra + usize::from(self.android_screen.is_some());
        #[cfg(windows)]
        {
            self.entries.len() + usize::from(self.screen.is_some()) + extra
        }
        #[cfg(not(windows))]
        {
            self.entries.len() + extra
        }
    }
    /// Volatile Screen consent. Normal color admission is still pending;
    /// replacing/removing it requires retirement of the active room.
    #[cfg(windows)]
    pub(crate) fn set_screen(
        &mut self,
        screen: Option<super::screen_source::Screen>,
    ) -> Result<(), String> {
        self.screen_editable()?;
        let room = self.screen_in_room();
        if room && screen.is_none() && self.entries.is_empty() {
            return Err(
                "Ohne Kamera und Mikrofon endet das Teilen erst beim Verlassen des Raums.".into(),
            );
        }
        #[cfg(any(target_os = "macos", test))]
        if screen.is_some() && self.macos_screen.reserved {
            return Err("Nur eine Bildschirmquelle freigeben.".into());
        }
        #[cfg(any(target_os = "android", test))]
        if screen.is_some() && self.android_screen.is_some() {
            return Err("Nur eine Bildschirmquelle freigeben.".into());
        }
        if screen.is_some() && self.screen.is_none() && self.len() >= MAX_TRACKS {
            return Err(format!("Höchstens {MAX_TRACKS} Aufnahmequellen freigeben."));
        }
        self.screen = screen;
        // Every selection/reconfirmation requires a new explicit live decision.
        self.screen_requested = false;
        if room {
            if let Some(live) = &self.active_screen {
                live.set_enabled(false);
            }
            self.publish_sources();
        }
        Ok(())
    }
    #[cfg(windows)]
    pub(crate) fn screen_is(&self, selected: &super::screen_capture::Selected) -> bool {
        self.screen
            .as_ref()
            .is_some_and(|screen| screen.is_selection(selected))
    }
    pub(crate) fn rows(&self) -> Vec<String> {
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut rows: Vec<_> = self
            .entries
            .iter()
            .map(|s| {
                let row = format!("{} · {}", s.kind.label(), s.label);
                #[cfg(any(target_os = "android", test))]
                if s.android_camera
                    .as_ref()
                    .is_some_and(|opening| !opening.current())
                {
                    return format!("{row} · Für den nächsten Raum erneut auswählen");
                }
                #[cfg(any(target_os = "macos", test))]
                if s.macos_camera
                    .as_ref()
                    .is_some_and(|camera| !camera.current())
                {
                    return format!("{row} · Für den nächsten Raum erneut auswählen");
                }
                #[cfg(any(target_os = "ios", test))]
                if s.ios_camera
                    .as_ref()
                    .is_some_and(|opening| !opening.current())
                {
                    return format!("{row} · Kameraliste prüfen und erneut auswählen");
                }
                row
            })
            .collect();
        #[cfg(windows)]
        if self.screen.is_some() {
            rows.push("Bildschirm · Freigegebene Auswahl".into());
        }
        #[cfg(any(target_os = "macos", test))]
        if self.macos_screen.reserved {
            rows.push("Bildschirm · Explizite Mac-Auswahl erforderlich".into());
        }
        #[cfg(any(target_os = "android", test))]
        if let Some(choice) = &self.android_screen {
            rows.push(
                if choice.lease.released() {
                    "Bildschirm · Erneut auswählen"
                } else if choice.lease.closing() {
                    "Bildschirm · Android-Freigabe wird beendet"
                } else if !choice.original_slot {
                    "Bildschirm · Nur Live; keine Originalspur"
                } else if !choice.lease.admitted() {
                    "Bildschirm · Neue Android-Auswahl noch nicht als Original freigegeben"
                } else {
                    "Bildschirm · Android-Original einmalig freigegeben"
                }
                .into(),
            );
        }
        rows
    }
    /// Kind and device id of each chosen camera/microphone, in row order.
    /// Display only: lets the UI mark the chosen entry of a device list.
    /// Full-HD lobby preview of the first chosen camera (Windows only).
    #[cfg(windows)]
    pub(crate) fn preview_camera(&self) -> Option<super::video_source::LiveFactory> {
        let entry = self.entries.iter().find(|s| s.kind == Kind::Camera)?;
        super::video_source::Camera::selected(entry.id.clone())
            .ok()
            .map(|camera| camera.preview_factory())
    }
    pub(crate) fn device_ids(&self) -> Vec<(Kind, String)> {
        self.entries.iter().map(|s| (s.kind, s.id.clone())).collect()
    }
    pub(crate) fn camera_rows(&self) -> Vec<bool> {
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut rows: Vec<_> = self
            .entries
            .iter()
            .map(|s| s.kind == Kind::Camera)
            .collect();
        #[cfg(windows)]
        if self.screen.is_some() {
            rows.push(false);
        }
        #[cfg(any(target_os = "macos", test))]
        if self.macos_screen.reserved {
            rows.push(false);
        }
        #[cfg(any(target_os = "android", test))]
        if self.android_screen.is_some() {
            rows.push(false);
        }
        rows
    }
    /// Friendly names of the live microphone and camera, for the host's
    /// diagnostics view only (never in recordings or room status).
    pub(crate) fn live_labels(&self) -> (Option<String>, Option<String>) {
        let label = |kind| {
            let id = self.live_id(kind)?;
            self.entries
                .iter()
                .find(|e| e.kind == kind && e.id == id)
                .map(|e| e.label.clone())
        };
        (label(Kind::Input), label(Kind::Camera))
    }
    fn live_id(&self, kind: Kind) -> Option<&str> {
        let chosen = match kind {
            Kind::Camera => &self.live_camera,
            Kind::Input => &self.live_microphone,
            _ => return None,
        };
        chosen
            .as_deref()
            .filter(|id| self.entries.iter().any(|e| e.kind == kind && e.id == *id))
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|e| e.kind == kind)
                    .map(|e| e.id.as_str())
            })
    }
    /// Per source row: the generic track label `specs()` gives it ("Kamera 2",
    /// "Mikrofon 1", "Bildschirm 1"), used to find its own-source picture.
    pub(crate) fn track_labels(&self) -> Vec<String> {
        let (mut video, mut audio) = (0, 0);
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut labels: Vec<String> = self
            .entries
            .iter()
            .map(|e| {
                let (kind, next) = match e.kind {
                    Kind::Camera => ("Kamera", &mut video),
                    _ => ("Mikrofon", &mut audio),
                };
                *next += 1;
                #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
                if let Some(slot) = e.device_slot {
                    return format!("{kind} {slot}");
                }
                format!("{kind} {next}")
            })
            .collect();
        #[cfg(windows)]
        if self.screen.is_some() {
            labels.push("Bildschirm 1".into());
        }
        labels
    }
    /// Per source row: whether it is the one sent live (camera/microphone),
    /// or for the screen row whether its live share is requested.
    pub(crate) fn live_rows(&self) -> Vec<bool> {
        let (camera, microphone) = (self.live_id(Kind::Camera), self.live_id(Kind::Input));
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut rows: Vec<bool> = self
            .entries
            .iter()
            .map(|e| match e.kind {
                Kind::Camera => camera == Some(e.id.as_str()),
                Kind::Input => microphone == Some(e.id.as_str()),
                _ => false,
            })
            .collect();
        #[cfg(windows)]
        if self.screen.is_some() {
            rows.push(self.screen_requested);
        }
        rows
    }
    /// Choose which camera/microphone goes live (Paul, 25.11.); the others
    /// are recorded only. In an open room this is staged like a replacement:
    /// live follows at once between takes, a running take keeps its choice.
    pub(crate) fn choose_live_source(&mut self, index: usize) -> Result<(), String> {
        let entry = self
            .entries
            .get(index)
            .ok_or("Aufnahmequelle nicht mehr vorhanden.")?;
        match entry.kind {
            Kind::Camera => self.live_camera = Some(entry.id.clone()),
            Kind::Input => self.live_microphone = Some(entry.id.clone()),
            _ => return Err("Nur Kamera oder Mikrofon live wählbar.".into()),
        }
        if let Some(sender) = &self.active_sources {
            sender.send_replace(Arc::new(self.specs()));
        }
        Ok(())
    }
    pub(crate) fn specs(&self) -> Vec<Spec> {
        let (live_camera, live_microphone) =
            (self.live_id(Kind::Camera), self.live_id(Kind::Input));
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut specs: Vec<_> = self
            .entries
            .iter()
            .zip(self.track_labels())
            .map(|(s, label)| {
                // Generic stable-per-layout labels in metadata/room status. Friendly
                // device names and endpoint IDs stay in the local selection UI.
                match s.spec.clone() {
                    #[cfg(any(target_os = "ios", test))]
                    Spec::IosCamera {
                        device_id,
                        source,
                        live_source,
                        settings,
                        orientation,
                        #[cfg(test)]
                        codec,
                        ..
                    } => Spec::IosCamera {
                        device_id,
                        source,
                        live_source: live_source.filter(|_| live_camera == Some(s.id.as_str())),
                        settings,
                        orientation,
                        label,
                        #[cfg(test)]
                        codec,
                    }
                    .with_original_mute(self.original_video_mute.clone()),
                    #[cfg(any(target_os = "macos", test))]
                    Spec::MacCamera {
                        device_id,
                        source,
                        live_source,
                        settings,
                        #[cfg(test)]
                        codec,
                        ..
                    } => {
                        Spec::MacCamera {
                            device_id,
                            source,
                            // Only the chosen live camera carries a live factory.
                            live_source: live_source
                                .filter(|_| live_camera == Some(s.id.as_str())),
                            settings,
                            label,
                            #[cfg(test)]
                            codec,
                        }
                        .with_original_mute(self.original_video_mute.clone())
                    }
                    Spec::Video {
                        #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                        device_id,
                        source,
                        live_source,
                        settings,
                        ..
                    } => {
                        Spec::Video {
                            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                            device_id,
                            source,
                            // Only the chosen live camera carries a live factory.
                            live_source: live_source
                                .filter(|_| live_camera == Some(s.id.as_str())),
                            settings,
                            label,
                        }
                        .with_original_mute(self.original_video_mute.clone())
                    }
                    Spec::Audio {
                        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
                        device_id,
                        source,
                        live_source,
                        ..
                    } => Spec::Audio {
                        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
                        device_id,
                        source,
                        live_source: live_source.filter(|_| live_microphone == Some(s.id.as_str())),
                        label,
                    }
                    .with_original_mute(self.original_audio_mute.clone()),
                    #[cfg(windows)]
                    Spec::Screen { source, label } => Spec::Screen { source, label },
                    #[cfg(any(target_os = "macos", test))]
                    screen @ Spec::MacScreen { .. } => screen,
                    #[cfg(any(target_os = "android", test))]
                    screen @ Spec::AndroidScreen { .. } => screen,
                }
            })
            .collect();
        #[cfg(windows)]
        if let Some(source) = &self.screen {
            specs.push(Spec::Screen {
                source: source.clone(),
                label: "Bildschirm 1".into(),
            });
        }
        #[cfg(any(target_os = "macos", test))]
        if let Some(spec) = &self.macos_screen.source {
            specs.push(spec.clone());
        }
        #[cfg(any(target_os = "android", test))]
        if let Some(spec) = self
            .android_screen
            .as_ref()
            .filter(|c| c.original_slot)
            .and_then(|c| c.source.as_ref())
        {
            specs.push(spec.clone());
        }
        specs
    }
}
#[cfg(all(test, windows))]
#[path = "../../../tests/windows-screen-live/session_tests.rs"]
mod screen_session_tests;
#[cfg(all(test, any(windows, target_os = "macos")))]
#[path = "../../../tests/room-pair/pair_tests.rs"]
mod room_pair_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn android_display_order_selects_and_replaces_exact_ids_without_persisting_list_labels() {
        let mut list = super::super::devices::Inventory::default();
        for row in [
            "android-input:4015\t15\tSame name",
            "android-input:4021\t21\tSame name",
            "android-input:4018\t18\tSame name",
        ] {
            list.push(super::super::android_inputs::parse(row).unwrap())
                .unwrap();
        }
        super::super::android_inputs::finish(&mut list);
        let selection: Selection = Default::default();
        let (_, empty) = freeze(selection.clone()).unwrap();
        assert!(empty.source_updates().borrow().is_empty());
        drop(empty);
        let first = &list.devices[0];
        selection
            .lock()
            .unwrap()
            .add(first.kind, first.id.clone(), first.label.clone())
            .unwrap();
        let (specs, consent) = freeze(selection.clone()).unwrap();
        assert_eq!(specs[0].label(), "Mikrofon 1");
        let last = &list.devices[2];
        let mut choices = selection.lock().unwrap();
        // The built-in microphone leads the list (TASK-0260: not a tuner/bus).
        assert_eq!(choices.entries[0].id, "android-input:4015");
        choices
            .replace(0, last.kind, last.id.clone(), last.label.clone())
            .unwrap();
        assert_eq!(choices.entries[0].id, "android-input:4018");
        assert!(choices.rows()[0].contains("3 · Telefonie · Same name"));
        assert!(!choices.rows().join("\n").contains("android-input:"));
        assert_eq!(consent.source_updates().borrow()[0].label(), "Mikrofon 1");
        // The chosen microphone is live in the room; there is no camera.
        assert!(choices.audio_requested() && !choices.live_requested());
        assert_eq!(choices.len(), 1);
        assert!(choices.clear().is_err());
        drop(choices);
        drop(consent);
        selection.lock().unwrap().clear().unwrap();
        assert_eq!(selection.lock().unwrap().len(), 0);
    }
    #[test]
    fn source_replacement_preserves_frozen_kinds_live_and_masks_and_publishes_latest_factories() {
        let selection: Selection = Default::default();
        {
            let mut c = selection.lock().unwrap();
            c.add(Kind::Camera, "camera-a".into(), "Camera A".into())
                .unwrap();
            c.add(Kind::Input, "microphone-a".into(), "Microphone A".into())
                .unwrap();
            c.choose_live(true).unwrap();
            c.choose_audio(true).unwrap();
            c.toggle_original_mute(Kind::Input).unwrap();
        }
        let (_, mut consent) = freeze(selection.clone()).unwrap();
        let camera = localtake_native_core::live::Camera::default();
        let audio = localtake_native_core::live_audio::Audio::default();
        consent.bind_live(camera.clone());
        consent.bind_audio(audio.clone());
        let updates = consent.source_updates();
        let pinned = updates.borrow().clone();
        let first_video = match &pinned[0] {
            Spec::Video { source, .. } => source.clone(),
            _ => panic!(),
        };
        let mut c = selection.lock().unwrap();
        c.replace(
            0,
            Kind::Camera,
            "camera-b".into(),
            "B\nprivate label".into(),
        )
        .unwrap();
        c.replace(1, Kind::Input, "microphone-b".into(), "Mic B".into())
            .unwrap();
        assert!(updates.has_changed().unwrap());
        let latest = updates.borrow().clone();
        assert!(!Arc::ptr_eq(&pinned, &latest));
        assert_eq!(pinned.len(), latest.len());
        assert!(matches!(&pinned[0],Spec::Video{source,..} if Arc::ptr_eq(source,&first_video)));
        assert_eq!(
            latest.iter().map(Spec::label).collect::<Vec<_>>(),
            vec!["Kamera 1", "Mikrofon 1"]
        );
        assert!(c.locked());
        assert!(camera.state().enabled && audio.state().enabled);
        assert!(c.original_muted(Kind::Input));
        assert!(!c.rows()[0].contains('\n'));
        assert!(c.clear().is_err());
        assert_eq!(
            c.add(Kind::Input, "android-input:17".into(), "Extra".into()).is_ok(),
            cfg!(any(windows, target_os = "android"))
        );
        drop(c);
        drop(consent);
        assert!(updates.has_changed().is_err());
    }
    #[test]
    fn exactly_one_chosen_camera_and_microphone_carry_live_and_the_choice_is_staged() {
        let live = |specs: &[Spec]| -> Vec<bool> {
            specs
                .iter()
                .map(|s| match s {
                    Spec::Video { live_source, .. } => live_source.is_some(),
                    Spec::Audio { live_source, .. } => live_source.is_some(),
                    _ => false,
                })
                .collect()
        };
        let selection: Selection = Default::default();
        {
            let mut c = selection.lock().unwrap();
            c.add(Kind::Camera, "camera-a".into(), "A".into()).unwrap();
            c.add(Kind::Input, "microphone-a".into(), "M".into()).unwrap();
            c.add(Kind::Camera, "camera-b".into(), "B".into()).unwrap();
            // Default: the first of each kind is live, the rest recorded only.
            assert_eq!(live(&c.specs()), vec![true, true, false]);
            // Row labels match the generic track labels of the specs, which
            // key the recorded-only camera pictures in the own source list.
            assert_eq!(c.track_labels(), vec!["Kamera 1", "Mikrofon 1", "Kamera 2"]);
            assert_eq!(
                c.specs().iter().map(Spec::label).collect::<Vec<_>>(),
                c.track_labels()
            );
            assert_eq!(c.live_rows(), vec![true, true, false]);
            c.choose_live_source(2).unwrap();
            assert_eq!(live(&c.specs()), vec![false, true, true]);
            assert_eq!(c.live_rows(), vec![false, true, true]);
            // Replacing the live camera keeps its live role.
            c.replace(2, Kind::Camera, "camera-c".into(), "C".into())
                .unwrap();
            assert_eq!(c.live_rows(), vec![false, true, true]);
            // Removing it falls back to the first remaining camera.
            c.remove(2).unwrap();
            assert_eq!(c.live_rows(), vec![true, true]);
            assert!(c.choose_live_source(9).is_err());
        }
        // In a room the choice is published for the next take; the layout
        // (kinds and count) stays the same.
        selection
            .lock()
            .unwrap()
            .add(Kind::Camera, "camera-b".into(), "B".into())
            .unwrap();
        let (_, consent) = freeze(selection.clone()).unwrap();
        let updates = consent.source_updates();
        let before = updates.borrow().clone();
        selection.lock().unwrap().choose_live_source(2).unwrap();
        assert!(updates.has_changed().unwrap());
        let after = updates.borrow().clone();
        assert_eq!(live(&before), vec![true, true, false]);
        assert_eq!(live(&after), vec![false, true, true]);
        assert_eq!(before.len(), after.len());
        drop(consent);
    }
    #[cfg(windows)]
    #[test]
    fn open_room_updates_devices_until_only_the_room_remains() {
        let selection: Selection = Default::default();
        selection
            .lock()
            .unwrap()
            .add(Kind::Input, "microphone-a".into(), "Microphone A".into())
            .unwrap();
        assert!(!selection.lock().unwrap().screen_in_room());
        let (_, mut consent) = freeze(selection.clone()).unwrap();
        let screen = localtake_native_core::live::Screen::default();
        consent.bind_screen(screen.clone());
        let audio = localtake_native_core::live_audio::Audio::default();
        consent.bind_audio(audio.clone());
        let updates = consent.source_updates();
        let mut c = selection.lock().unwrap();
        assert!(c.locked() && c.screen_in_room() && c.devices_in_room());
        // A camera added in the room is published immediately and can also
        // be removed by publishing a layout with the remaining devices.
        let microphone = updates.borrow()[0].label().to_owned();
        c.add(Kind::Camera, "camera-a".into(), "Camera A".into())
            .unwrap();
        assert!(updates.has_changed().unwrap());
        assert_eq!(updates.borrow().len(), 2);
        let first_camera = updates.borrow()[1].label().to_owned();
        assert!(c.live_requested());
        assert_eq!(
            c.live_labels(),
            (Some("Microphone A".into()), Some("Camera A".into()))
        );
        c.remove(1).unwrap();
        let remaining = updates.borrow().clone();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].label(), microphone);
        // Ending a share (none here) republishes the same complete layout.
        c.set_screen(None).unwrap();
        assert!(updates.has_changed().unwrap());
        assert_eq!(updates.borrow().len(), 1);
        assert!(!screen.state().enabled);
        // Live share needs an admitted screen, also inside the room.
        assert!(c.choose_screen_live(true).is_err());
        assert!(!screen.state().allowed);
        c.add(Kind::Camera, "camera-b".into(), "Camera B".into())
            .unwrap();
        assert_ne!(updates.borrow()[1].label(), first_camera);
        assert!(audio.state().enabled);
        c.toggle_original_mute(Kind::Input).unwrap();
        c.remove(0).unwrap();
        assert!(!audio.state().enabled);
        assert!(c.original_muted(Kind::Input));
        c.remove(0).unwrap();
        assert!(updates.borrow().is_empty());
        drop(c);
        drop(consent);
        assert!(!selection.lock().unwrap().screen_in_room());
        // A room whose only source is the screen cannot end it to nothing.
        let only_screen: Selection = Default::default();
        only_screen.lock().unwrap().locked = true;
        let (sender, _keep) = watch::channel(Arc::new(Vec::new()));
        only_screen.lock().unwrap().active_sources = Some(sender);
        assert!(only_screen.lock().unwrap().set_screen(None).is_err());
    }
    #[test]
    fn source_replacement_rejects_missing_duplicate_kind_or_invalid_device_without_publishing() {
        let selection: Selection = Default::default();
        {
            let mut c = selection.lock().unwrap();
            for id in ["camera-a", "camera-b"] {
                c.add(Kind::Camera, id.into(), id.into()).unwrap();
            }
        }
        let (_, consent) = freeze(selection.clone()).unwrap();
        let updates = consent.source_updates();
        let before = updates.borrow().clone();
        let mut c = selection.lock().unwrap();
        for (i, kind, id) in [
            (2, Kind::Camera, "new"),
            (0, Kind::Input, "microphone"),
            (0, Kind::Camera, "camera-b"),
            (0, Kind::Camera, ""),
            (0, Kind::Camera, "bad\0id"),
        ] {
            assert!(c.replace(i, kind, id.into(), "Candidate".into()).is_err());
            assert!(Arc::ptr_eq(&before, &updates.borrow()));
        }
        c.replace(0, Kind::Camera, "camera-a".into(), "Same".into())
            .unwrap();
        assert!(!Arc::ptr_eq(&before, &updates.borrow()));
    }
    #[test]
    fn original_masks_are_session_scoped_kind_wide_and_independent_of_frozen_live_consent() {
        let selection: Selection = Default::default();
        {
            let mut c = selection.lock().unwrap();
            assert!(c.toggle_original_mute(Kind::Input).is_err());
            assert!(c.toggle_original_mute(Kind::Camera).is_err());
            c.add(Kind::Camera, "private-cam".into(), "Camera".into())
                .unwrap();
            c.add(Kind::Input, "private-mic".into(), "Mic".into())
                .unwrap();
            c.choose_audio(true).unwrap();
            c.choose_live(true).unwrap();
        }
        let (_, mut consent) = freeze(selection.clone()).unwrap();
        let camera = localtake_native_core::live::Camera::default();
        let audio = localtake_native_core::live_audio::Audio::default();
        consent.bind_live(camera.clone());
        consent.bind_audio(audio.clone());
        {
            let c = selection.lock().unwrap();
            c.toggle_original_mute(Kind::Input).unwrap();
            c.toggle_original_mute(Kind::Camera).unwrap();
            assert!(c.original_muted(Kind::Input) && c.original_muted(Kind::Camera));
            assert!(camera.state().enabled && audio.state().enabled);
            c.pause_live();
            assert!(c.original_muted(Kind::Input) && c.original_muted(Kind::Camera));
        }
        drop(consent);
        let mut c = selection.lock().unwrap();
        assert!(c.original_muted(Kind::Input) && c.original_muted(Kind::Camera));
        c.remove(0).unwrap();
        assert!(!c.original_muted(Kind::Camera));
        assert!(c.original_muted(Kind::Input));
        c.clear().unwrap();
        assert!(!c.original_muted(Kind::Input));
    }
    /// Regression (Paul, 25.11.: PRIDE sent neither picture nor sound). The
    /// first chosen camera/microphone is live without a separate request, so
    /// an asynchronous device arrival can no longer lose it; an explicit
    /// "record only" survives further devices and replacements.
    #[test]
    fn the_first_chosen_camera_and_microphone_are_live_without_a_separate_request() {
        let mut c = Choices::default();
        assert!(!c.live_requested() && !c.audio_requested());
        c.add(Kind::Input, "mic-a".into(), "Mic A".into()).unwrap();
        assert!(c.audio_requested() && !c.live_requested());
        c.add(Kind::Camera, "camera-a".into(), "Camera A".into()).unwrap();
        assert!(c.live_requested());
        // Explicitly record-only: a further camera or a replacement keeps it.
        c.choose_live(false).unwrap();
        c.add(Kind::Camera, "camera-b".into(), "Camera B".into()).unwrap();
        assert!(!c.live_requested());
        c.replace(1, Kind::Camera, "camera-c".into(), "Camera C".into())
            .unwrap();
        assert!(!c.live_requested());
        // Removing every camera retires the request; the next first one is live.
        c.remove(2).unwrap();
        c.remove(1).unwrap();
        c.add(Kind::Camera, "camera-d".into(), "Camera D".into()).unwrap();
        assert!(c.live_requested());
    }
    #[test]
    fn audio_consent_is_separate_explicit_and_retired_with_the_actual_room() {
        let selection: Selection = Default::default();
        {
            let mut c = selection.lock().unwrap();
            assert!(c.choose_audio(true).is_err());
            c.add(Kind::Input, "private-mic".into(), "Mic".into())
                .unwrap();
            c.choose_audio(true).unwrap();
            assert!(!c.live_requested());
        }
        let (_, mut consent) = freeze(selection.clone()).unwrap();
        let audio = localtake_native_core::live_audio::Audio::default();
        consent.bind_audio(audio.clone());
        {
            let mut c = selection.lock().unwrap();
            assert!(c.choose_audio(false).is_err());
            c.toggle_audio().unwrap();
            assert!(!audio.state().enabled);
            c.toggle_audio().unwrap();
            assert!(audio.state().enabled);
            c.pause_live();
            assert!(!audio.state().enabled);
        }
        drop(consent);
        assert!(selection.lock().unwrap().toggle_audio().is_err());
        let mut c = selection.lock().unwrap();
        c.remove(0).unwrap();
        assert!(!c.audio_requested());
    }
    #[test]
    fn live_permission_is_explicit_frozen_and_controls_only_its_actual_bound_room() {
        let selection: Selection = Default::default();
        {
            let mut c = selection.lock().unwrap();
            assert!(!c.live_requested());
            assert!(c.choose_live(true).is_err());
            c.add(Kind::Camera, "private-camera".into(), "Camera".into())
                .unwrap();
            c.choose_live(true).unwrap();
        }
        let (_, mut consent) = freeze(selection.clone()).unwrap();
        let camera = localtake_native_core::live::Camera::default();
        consent.bind_live(camera.clone());
        assert!(camera.state().enabled && camera.state().allowed);
        {
            let mut c = selection.lock().unwrap();
            assert!(c.choose_live(false).is_err());
            c.toggle_live().unwrap();
            assert!(!camera.state().enabled);
            c.toggle_live().unwrap();
            assert!(camera.state().enabled);
        }
        drop(consent);
        assert!(!camera.state().enabled);
        assert!(selection.lock().unwrap().toggle_live().is_err());
        {
            let mut c = selection.lock().unwrap();
            c.remove(0).unwrap();
            assert!(!c.live_requested());
        }
        let other = localtake_native_core::live::Camera::default();
        let (_, mut guard) = freeze(selection.clone()).unwrap();
        guard.bind_live(other.clone());
        assert!(selection.lock().unwrap().toggle_live().is_err());
        assert!(!other.state().allowed);
        drop(guard);
    }
    #[test]
    fn consent_has_no_defaults_deduplicates_bounds_and_snapshots_only_explicit_sources() {
        let mut choices = Choices::default();
        assert!(choices.specs().is_empty());
        assert!(
            choices
                .add(Kind::Output, "output".into(), "Output".into())
                .is_err()
        );
        assert!(
            choices
                .add(Kind::Input, "bad\0id".into(), "Microphone".into())
                .is_err()
        );
        choices
            .add(Kind::Camera, "private-cam".into(), "Friendly camera".into())
            .unwrap();
        choices
            .add(
                Kind::Input,
                "private-mic".into(),
                "Friendly microphone".into(),
            )
            .unwrap();
        choices
            .add(Kind::Input, "private-mic".into(), "Duplicate".into())
            .unwrap();
        assert_eq!(choices.len(), 2);
        let frozen = choices.specs();
        assert!(choices.rows().iter().all(|s| !s.contains("private-")));
        assert_eq!(frozen[0].label(), "Kamera 1");
        assert_eq!(frozen[1].label(), "Mikrofon 1");
        choices.remove(99).unwrap();
        choices.remove(0).unwrap();
        for i in 0..MAX_TRACKS - 1 {
            choices
                .add(Kind::Input, format!("mic-{i}"), "Mic".into())
                .unwrap();
        }
        assert_eq!(choices.len(), MAX_TRACKS);
        assert!(
            choices
                .add(Kind::Camera, "one-too-many".into(), "Cam".into())
                .is_err()
        );
        choices.clear().unwrap();
        assert_eq!(choices.len(), 0);
        assert_eq!(frozen.len(), 2);
    }
    #[test]
    fn actual_room_consent_lock_enforces_the_platforms_source_policy() {
        let selection: Selection = Default::default();
        selection
            .lock()
            .unwrap()
            .add(Kind::Input, "android-input:17".into(), "Mic".into())
            .unwrap();
        let (specs, guard) = freeze(selection.clone()).unwrap();
        assert_eq!(specs.len(), 1);
        assert!(freeze(selection.clone()).is_none());
        {
            let mut choices = selection.lock().unwrap();
            assert!(choices.locked());
            assert!(choices.clear().is_err());
            let removed = choices.remove(0);
            let added = choices.add(Kind::Input, "android-input:18".into(), "Other".into());
            assert_eq!(removed.is_ok(), cfg!(any(windows, target_os = "android")));
            assert_eq!(added.is_ok(), cfg!(any(windows, target_os = "android")));
            assert_eq!(choices.len(), 1);
        }
        drop(guard);
        assert!(!selection.lock().unwrap().locked());
        selection.lock().unwrap().clear().unwrap();
        assert_eq!(selection.lock().unwrap().len(), 0);
        assert_eq!(specs.len(), 1);
    }
}
