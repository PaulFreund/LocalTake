//! One bounded camera metadata snapshot, appended to the existing HAL result.
//! No device input/session, authorization request, observer or capture format.
use super::super::{Device, Inventory, Kind, MAX_PER_KIND, MAX_TEXT};
use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Error {
    Cancelled,
    Native,
    Text,
}
impl Error {
    fn message(self) -> &'static str {
        match self {
            Self::Cancelled => "Kameraliste abgebrochen.",
            Self::Native => "AVFoundation-Kamerametadaten nicht vollständig verfügbar.",
            Self::Text => "Kamerametadaten fehlen, sind zu lang oder haben ungültige Zeichen.",
        }
    }
}
#[derive(Clone, Copy)]
enum Field {
    Id,
    Name,
}
// A narrow seam for the same metadata/ownership algorithm on non-Apple tests.
// Device and Text may be retained native objects; neither crosses this worker.
trait Backend {
    type Device;
    type Text;
    fn authorization(&mut self) -> Result<isize, Error>;
    fn discover(&mut self) -> Result<usize, Error>;
    fn device(&mut self, index: usize) -> Result<Self::Device, Error>;
    fn connected(&mut self, device: &Self::Device) -> Result<bool, Error>;
    fn suspended(&mut self, device: &Self::Device) -> Result<bool, Error>;
    fn text(&mut self, device: &Self::Device, field: Field) -> Result<Self::Text, Error>;
    fn length(&mut self, text: &Self::Text) -> Result<usize, Error>;
    fn characters(&mut self, text: &Self::Text, output: &mut [u16]) -> Result<(), Error>;
}
fn external_type<T>(
    mut resolve: impl FnMut(&CStr) -> Result<Option<T>, Error>,
) -> Result<T, Error> {
    for name in [
        c"AVCaptureDeviceTypeExternal",
        c"AVCaptureDeviceTypeExternalUnknown",
    ] {
        if let Some(value) = resolve(name)? {
            return Ok(value);
        }
    }
    Err(Error::Native)
}
struct Reader<'a, B> {
    api: &'a mut B,
    stop: &'a AtomicBool,
}
impl<B: Backend> Reader<'_, B> {
    fn check(&self) -> Result<(), Error> {
        if self.stop.load(Ordering::Acquire) {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
    fn call<T>(&mut self, call: impl FnOnce(&mut B) -> Result<T, Error>) -> Result<T, Error> {
        self.check()?;
        let value = call(self.api);
        self.check()?;
        value
    }
    fn text(&mut self, device: &B::Device, field: Field) -> Result<String, Error> {
        let text = self.call(|api| api.text(device, field))?;
        let length = self.call(|api| api.length(&text))?;
        if !(1..=MAX_TEXT).contains(&length) {
            return Err(Error::Text);
        }
        let mut units = vec![0; length];
        self.call(|api| api.characters(&text, &mut units))?;
        let value = String::from_utf16(&units).map_err(|_| Error::Text)?;
        if value.contains('\0')
            || (matches!(field, Field::Id) && value.chars().any(char::is_control))
        {
            return Err(Error::Text);
        }
        Ok(value)
    }
    fn entry(&mut self, index: usize) -> Result<Option<Device>, Error> {
        let device = self.call(|api| api.device(index))?;
        if !self.call(|api| api.connected(&device))? || self.call(|api| api.suspended(&device))? {
            return Ok(None);
        }
        let id = self.text(&device, Field::Id)?;
        let (label, issue) = match self.text(&device, Field::Name) {
            Ok(name) => (name, None),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(error) => ("Kamera".into(), Some(error.message().into())),
        };
        // A disappearance during metadata reads must not leave a ready-looking
        // row. This is still a snapshot, never an atomic hot-plug guarantee.
        if !self.call(|api| api.connected(&device))? || self.call(|api| api.suspended(&device))? {
            return Ok(None);
        }
        Ok(Some(Device {
            id,
            label,
            kind: Kind::Camera,
            is_default: false,
            audio_format: None,
            issue,
        }))
    }
}
fn issue(list: &mut Inventory, value: &str) {
    if !list.issues.iter().any(|old| old == value) {
        list.issues.push(value.into());
    }
}
fn authorization_message(status: isize) -> &'static str {
    match status {
        0 => "Kamera-Systemfreigabe noch nicht entschieden; keine Freigabe angefragt.",
        1 => "Kamera-Systemfreigabe ist eingeschränkt.",
        2 => "Kamera-Systemfreigabe ist verweigert.",
        3 => {
            "Kamera-Systemfreigabe gemeldet; Aufnahmeformat und Quellenanbindung bleiben unbestätigt."
        }
        _ => "Kamera-Systemfreigabe ist unbekannt.",
    }
}
fn append<B: Backend>(mut audio: Inventory, api: &mut B, stop: &AtomicBool) -> Inventory {
    let mut reader = Reader { api, stop };
    let result = (|| -> Result<Inventory, Error> {
        let authorization = reader.call(Backend::authorization)?;
        let count = reader.call(Backend::discover)?;
        let mut cameras = Inventory::default();
        issue(&mut cameras, authorization_message(authorization));
        issue(
            &mut cameras,
            "Kameraliste: eingebaute Weitwinkel- und externe Kameratypen; weitere Typen und Aufnahmefähigkeit nicht bestätigt.",
        );
        if count > MAX_PER_KIND {
            issue(
                &mut cameras,
                "Zu viele Kameras; Metadatenabfrage auf 128 Einträge begrenzt.",
            );
        }
        for index in 0..count.min(MAX_PER_KIND) {
            match reader.entry(index) {
                Ok(Some(device)) => {
                    if let Err(error) = cameras.push(device) {
                        issue(&mut cameras, error);
                    }
                }
                Ok(None) => (),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(error) => issue(&mut cameras, error.message()),
            }
        }
        if reader.call(Backend::authorization)? != authorization {
            return Err(Error::Native);
        }
        reader.check()?;
        Ok(cameras)
    })();
    if stop.load(Ordering::Acquire) {
        return Inventory::default();
    }
    match result {
        Ok(cameras) => {
            for device in cameras.devices {
                if let Err(error) = audio.push(device) {
                    issue(&mut audio, error);
                }
            }
            for message in cameras.issues {
                issue(&mut audio, &message);
            }
        }
        Err(Error::Cancelled) => return Inventory::default(),
        Err(error) => issue(&mut audio, error.message()),
    }
    if stop.load(Ordering::Acquire) {
        return Inventory::default();
    }
    audio.finish();
    audio
}

#[cfg(target_os = "macos")]
#[path = "cameras/native.rs"]
pub(super) mod native;
#[cfg(test)]
#[path = "cameras/tests.rs"]
mod tests;
