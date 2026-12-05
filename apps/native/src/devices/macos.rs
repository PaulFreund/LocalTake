//! HAL audio and AVFoundation camera metadata. Neither list opens a source or
//! confirms a usable capture format. Native objects stay on the query owner;
//! only bounded, private in-memory identities and display metadata leave it.
use super::{AudioFormat, Device, Inventory, Kind, MAX_PER_KIND, MAX_TEXT, Sample};
use std::{
    ffi::c_void,
    mem::size_of,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

#[path = "macos/ffi.rs"]
mod ffi;
use ffi::{Address, Api, Range, StreamFormat};

#[path = "macos/cameras.rs"]
mod cameras;

const GLOBAL: u32 = u32::from_be_bytes(*b"glob");
const INPUT: u32 = u32::from_be_bytes(*b"inpt");
const OUTPUT: u32 = u32::from_be_bytes(*b"outp");
const DEVICES: u32 = u32::from_be_bytes(*b"dev#");
const DEFAULT_INPUT: u32 = u32::from_be_bytes(*b"dIn ");
const DEFAULT_OUTPUT: u32 = u32::from_be_bytes(*b"dOut");
const ALIVE: u32 = u32::from_be_bytes(*b"livn");
const UID: u32 = u32::from_be_bytes(*b"uid ");
const NAME: u32 = u32::from_be_bytes(*b"lnam");
const STREAMS: u32 = u32::from_be_bytes(*b"stm#");
const VIRTUAL_FORMAT: u32 = u32::from_be_bytes(*b"sfmt");
const BAD_SIZE: i32 = u32::from_be_bytes(*b"!siz") as i32;
const MAX_STREAMS: usize = 32;

fn address(selector: u32, scope: u32) -> Address {
    Address {
        selector,
        scope,
        element: 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Cancelled,
    Status(i32),
    Invalid(&'static str),
}
impl Failure {
    fn message(self, step: &str) -> String {
        match self {
            Self::Cancelled => "Geräteabfrage abgebrochen.".into(),
            Self::Status(status) => {
                format!("{step} fehlgeschlagen (OSStatus 0x{:08X}).", status as u32)
            }
            Self::Invalid(message) => format!("{step}: {message}"),
        }
    }
}

struct Reader<'a> {
    api: &'a Api,
    stop: &'a AtomicBool,
}

impl Reader<'_> {
    fn check(&self) -> Result<(), Failure> {
        if self.stop.load(Ordering::Acquire) {
            Err(Failure::Cancelled)
        } else {
            Ok(())
        }
    }
    // Only initialized, all-bit-pattern-valid scalar/ASBD/pointer storage is
    // passed by the callers below. Native APIs must honor the supplied capacity.
    fn fixed<T>(&self, object: u32, property: Address, value: &mut T) -> Result<(), Failure> {
        self.check()?;
        let mut bytes = size_of::<T>() as u32;
        let status = unsafe {
            (self.api.data)(
                object,
                &property,
                0,
                ptr::null(),
                &mut bytes,
                ptr::from_mut(value).cast(),
            )
        };
        if status != 0 {
            return Err(Failure::Status(status));
        }
        if bytes as usize != size_of::<T>() {
            return Err(Failure::Invalid("Unerwartete Eigenschaftsgröße."));
        }
        Ok(())
    }
    fn scalar(&self, object: u32, selector: u32) -> Result<u32, Failure> {
        let mut value = 0;
        self.fixed(object, address(selector, GLOBAL), &mut value)?;
        self.check()?;
        Ok(value)
    }
    fn ids(&self, object: u32, property: Address, limit: usize) -> Result<Vec<u32>, Failure> {
        // A hot-plug may grow the property between size and data. Retry only
        // that defined error, at most three times, with a fresh bounded size.
        for _ in 0..3 {
            self.check()?;
            let mut bytes = 0;
            let status = unsafe { (self.api.size)(object, &property, 0, ptr::null(), &mut bytes) };
            if status != 0 {
                return Err(Failure::Status(status));
            }
            if bytes as usize % size_of::<u32>() != 0 || bytes as usize / size_of::<u32>() > limit {
                return Err(Failure::Invalid(
                    "Geräte-/Streamliste überschreitet das Budget oder ist beschädigt.",
                ));
            }
            self.check()?;
            if bytes == 0 {
                return Ok(Vec::new());
            }
            let mut ids = vec![0; bytes as usize / size_of::<u32>()];
            let capacity = bytes;
            let status = unsafe {
                (self.api.data)(
                    object,
                    &property,
                    0,
                    ptr::null(),
                    &mut bytes,
                    ids.as_mut_ptr().cast(),
                )
            };
            if status == BAD_SIZE {
                continue;
            }
            if status != 0 {
                return Err(Failure::Status(status));
            }
            self.check()?;
            if bytes > capacity || bytes as usize % size_of::<u32>() != 0 {
                return Err(Failure::Invalid(
                    "Unerwartete Länge der Geräte-/Streamliste.",
                ));
            }
            ids.truncate(bytes as usize / size_of::<u32>());
            if ids.contains(&0) {
                return Err(Failure::Invalid("Leere CoreAudio-Objektkennung."));
            }
            ids.sort_unstable();
            ids.dedup();
            return Ok(ids);
        }
        Err(Failure::Invalid(
            "Geräteliste ändert sich weiterhin; bitte erneut abfragen.",
        ))
    }
    fn text(&self, object: u32, selector: u32) -> Result<String, Failure> {
        self.check()?;
        let mut value: *const c_void = ptr::null();
        let mut bytes = size_of::<*const c_void>() as u32;
        let status = unsafe {
            (self.api.data)(
                object,
                &address(selector, GLOBAL),
                0,
                ptr::null(),
                &mut bytes,
                ptr::from_mut(&mut value).cast(),
            )
        };
        if status != 0 {
            return Err(Failure::Status(status));
        }
        if value.is_null() {
            return Err(Failure::Invalid("Gerätezeichenkette fehlt."));
        }
        // HAL's Name/DeviceUID properties transfer one CF reference. Adopt it
        // before every validation/cancellation branch; release on this thread.
        struct Owned<'a>(*const c_void, &'a Api);
        impl Drop for Owned<'_> {
            fn drop(&mut self) {
                unsafe { (self.1.release)(self.0) };
            }
        }
        let owned = Owned(value, self.api);
        if bytes as usize != size_of::<*const c_void>() {
            return Err(Failure::Invalid("Unerwartete Gerätezeichenkettengröße."));
        }
        self.check()?;
        if unsafe { (self.api.type_id)(owned.0) != (self.api.string_type_id)() } {
            return Err(Failure::Invalid(
                "Gerätezeichenkette hat einen unerwarteten Typ.",
            ));
        }
        let length = unsafe { (self.api.length)(owned.0) };
        if !(1..=MAX_TEXT as isize).contains(&length) {
            return Err(Failure::Invalid(
                "Gerätezeichenkette fehlt oder ist zu lang.",
            ));
        }
        self.check()?;
        let mut characters = vec![0; length as usize];
        unsafe {
            (self.api.characters)(
                owned.0,
                Range {
                    location: 0,
                    length,
                },
                characters.as_mut_ptr(),
            )
        };
        let text = String::from_utf16(&characters)
            .map_err(|_| Failure::Invalid("Ungültiger Gerätezeichensatz."))?;
        self.check()?;
        Ok(text)
    }
    fn format(&self, stream: u32) -> Result<AudioFormat, Failure> {
        let mut raw = StreamFormat::default();
        self.fixed(stream, address(VIRTUAL_FORMAT, GLOBAL), &mut raw)?;
        self.check()?;
        parse_format(raw)
    }
}

fn parse_format(raw: StreamFormat) -> Result<AudioFormat, Failure> {
    let invalid = Failure::Invalid(
        "CoreAudio-Streamformat nicht vollständig darstellbar; Aufnahmeformat nicht bestätigt.",
    );
    // Current virtual LPCM only; no advertised supported-format list, physical
    // device format, multi-stream aggregate or capture negotiation is inferred.
    let float = raw.flags & 1 != 0;
    let signed = raw.flags & 4 != 0;
    let planar = raw.flags & 32 != 0;
    if raw.format != u32::from_be_bytes(*b"lpcm")
        || raw.flags & !(1 | 4 | 8 | 32 | 64) != 0 // No big-endian, high-aligned or unknown flags.
        || raw.flags & 8 == 0
        || !(1..=32).contains(&raw.channels)
        || !raw.sample_rate.is_finite()
        || raw.sample_rate.fract() != 0.0
        || !(8000.0..=384000.0).contains(&raw.sample_rate)
        || raw.frames_per_packet != 1
        || raw.reserved != 0
        || (float && (signed || ![32, 64].contains(&raw.bits)))
        || (!float && (![8, 16, 24, 32, 64].contains(&raw.bits) || (!signed && raw.bits != 8)))
    {
        return Err(invalid);
    }
    let bytes = raw.bits / 8 * if planar { 1 } else { raw.channels };
    if raw.bytes_per_frame != bytes || raw.bytes_per_packet != bytes {
        return Err(invalid);
    }
    Ok(AudioFormat {
        channels: raw.channels as u16,
        sample_rate: raw.sample_rate as u32,
        container_bits: raw.bits as u16,
        valid_bits: raw.bits as u16,
        sample: if float { Sample::Float } else { Sample::Pcm },
    })
}

fn optional<T>(
    result: Result<T, Failure>,
    step: &str,
    issues: &mut Vec<String>,
) -> Result<Option<T>, Failure> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(Failure::Cancelled) => Err(Failure::Cancelled),
        Err(error) => {
            issues.push(error.message(step));
            Ok(None)
        }
    }
}

fn inventory(reader: &Reader<'_>, outputs_only: bool) -> Result<Inventory, Failure> {
    let objects = reader.ids(1, address(DEVICES, GLOBAL), MAX_PER_KIND * 2)?;
    let mut list = Inventory::default();
    let input = if outputs_only {
        None
    } else {
        list.issues.push(
            "Die Liste bestätigt keine Mikrofon-Systemfreigabe oder nutzbare Aufnahmeformate."
                .into(),
        );
        optional(
            reader.scalar(1, DEFAULT_INPUT),
            "Standard-Audioeingang",
            &mut list.issues,
        )?
    };
    let output = optional(
        reader.scalar(1, DEFAULT_OUTPUT),
        "Standard-Audioausgang",
        &mut list.issues,
    )?;
    for object in objects {
        reader.check()?;
        let Some(alive) = optional(
            reader.scalar(object, ALIVE),
            "Audiogerätestatus",
            &mut list.issues,
        )?
        else {
            continue;
        };
        if alive != 1 {
            continue;
        }
        let Some(id) = optional(
            reader.text(object, UID),
            "Audiogerätekennung",
            &mut list.issues,
        )?
        else {
            continue;
        };
        let mut name_issues = Vec::new();
        let name = optional(
            reader.text(object, NAME),
            "Audiogerätename",
            &mut name_issues,
        )?;
        for (kind, scope, default) in [(Kind::Input, INPUT, input), (Kind::Output, OUTPUT, output)]
        {
            if outputs_only && kind != Kind::Output {
                continue;
            }
            reader.check()?;
            let Some(streams) = optional(
                reader.ids(object, address(STREAMS, scope), MAX_STREAMS),
                kind.label(),
                &mut list.issues,
            )?
            else {
                continue;
            };
            if streams.is_empty() {
                continue;
            }
            let mut issues = name_issues.clone();
            let audio_format = if streams.len() == 1 {
                optional(
                    reader.format(streams[0]),
                    "Aktuelles CoreAudio-Streamformat",
                    &mut issues,
                )?
            } else {
                issues.push(
                    "Mehrere CoreAudio-Streams; gemeinsames Aufnahmeformat nicht bestätigt.".into(),
                );
                None
            };
            let entry = Device {
                id: id.clone(),
                label: name.clone().unwrap_or_else(|| kind.label().into()),
                kind,
                is_default: default == Some(object),
                audio_format,
                issue: (!issues.is_empty()).then(|| issues.join(" ")),
            };
            if let Err(message) = list.push(entry) {
                if !list.issues.iter().any(|issue| issue == message) {
                    list.issues.push(message.into());
                }
            }
        }
    }
    reader.check()?;
    list.finish();
    Ok(list)
}

fn query_with(api: &Api, stop: &AtomicBool, outputs_only: bool) -> Inventory {
    let result = inventory(&Reader { api, stop }, outputs_only);
    if stop.load(Ordering::Acquire) {
        return Inventory::default();
    }
    match result {
        Ok(list) => list,
        Err(Failure::Cancelled) => Inventory::default(),
        Err(error) => Inventory::failure(error.message("CoreAudio-Geräteliste")),
    }
}

#[cfg(target_os = "macos")]
pub(super) fn query(stop: &AtomicBool) -> Inventory {
    let audio = query_with(&ffi::API, stop, false);
    cameras::native::query(audio, stop)
}

#[cfg(target_os = "macos")]
pub(super) fn query_outputs(stop: &AtomicBool) -> Inventory {
    query_with(&ffi::API, stop, true)
}

#[cfg(target_os = "macos")]
pub(crate) fn default_output() -> Option<u32> {
    let reader = Reader {
        api: &ffi::API,
        stop: &AtomicBool::new(false),
    };
    reader.scalar(1, DEFAULT_OUTPUT).ok().filter(|id| *id != 0)
}

#[cfg(target_os = "macos")]
pub(crate) fn output_info(object: u32) -> Option<(String, Option<String>)> {
    let reader = Reader {
        api: &ffi::API,
        stop: &AtomicBool::new(false),
    };
    Some((
        reader.text(object, UID).ok()?,
        reader.text(object, NAME).ok(),
    ))
}

#[cfg(test)]
#[path = "macos/tests.rs"]
mod tests;
