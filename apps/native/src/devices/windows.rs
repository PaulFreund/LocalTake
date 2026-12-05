//! Metadata only: no IMMDevice::Activate, IMFActivate::ActivateObject,
//! IAudioClient initialization, source reader or capture stream.
use super::{AudioFormat, Device, Inventory, Kind, MAX_PER_KIND, MAX_TEXT, parse_audio_format};
use ::windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::{
            Audio::{
                DEVICE_STATE_ACTIVE, EDataFlow, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
                PKEY_AudioEngine_DeviceFormat, eCapture, eConsole, eRender,
            },
            MediaFoundation::{
                IMFActivate, IMFAttributes, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
                MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
                MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, MF_VERSION,
                MFCreateAttributes, MFEnumDeviceSources, MFSTARTUP_LITE, MFShutdown, MFStartup,
            },
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize, STGM_READ,
                StructuredStorage::{PROPVARIANT, PropVariantClear},
            },
            Variant::{VT_BLOB, VT_LPWSTR},
        },
        UI::Shell::PropertiesSystem::IPropertyStore,
    },
    core::{GUID, PWSTR},
};
use std::{
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
struct MediaFoundation;
impl Drop for MediaFoundation {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
    }
}
struct ComText(PWSTR);
impl Drop for ComText {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.0.cast())) };
    }
}
struct Property(PROPVARIANT);
impl Drop for Property {
    fn drop(&mut self) {
        let _ = unsafe { PropVariantClear(&mut self.0) };
    }
}
struct Activations {
    ptr: *mut Option<IMFActivate>,
    count: u32,
}
impl Drop for Activations {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // MF owns the allocation; we own every returned COM reference.
            for i in 0..self.count {
                unsafe { ptr::drop_in_place(self.ptr.add(i as usize)) };
            }
            unsafe { CoTaskMemFree(Some(self.ptr.cast())) };
        }
    }
}

fn failed(step: &str, error: ::windows::core::Error) -> String {
    // HRESULT only: a platform error's message may contain a device identifier.
    format!("{step} fehlgeschlagen (0x{:08X}).", error.code().0 as u32)
}

unsafe fn string(pointer: PWSTR) -> Result<String, String> {
    if pointer.is_null() {
        return Err("Leere Gerätezeichenkette.".into());
    }
    // Windows guarantees a terminated string for these property/GetId calls.
    for length in 0..=MAX_TEXT {
        if unsafe { *pointer.0.add(length) } == 0 {
            return String::from_utf16(unsafe { std::slice::from_raw_parts(pointer.0, length) })
                .map_err(|_| "Ungültiger Gerätezeichensatz.".into());
        }
    }
    Err("Gerätezeichenkette zu lang.".into())
}

pub(crate) fn endpoint_id(device: &IMMDevice) -> Result<String, String> {
    let text = ComText(unsafe { device.GetId() }.map_err(|e| failed("Audio-Gerätekennung", e))?);
    unsafe { string(text.0) }
}
pub(crate) fn endpoint_name(device: &IMMDevice) -> Option<String> {
    let properties = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
    friendly_name(&properties).ok()
}

fn friendly_name(properties: &IPropertyStore) -> Result<String, String> {
    let value = Property(
        unsafe { properties.GetValue(&PKEY_Device_FriendlyName) }
            .map_err(|e| failed("Audiogerätename", e))?,
    );
    let inner = unsafe { &value.0.Anonymous.Anonymous };
    if inner.vt != VT_LPWSTR {
        return Err("Audiogerätename nicht verfügbar.".into());
    }
    unsafe { string(inner.Anonymous.pwszVal) }
}

fn audio_format(properties: &IPropertyStore) -> Result<AudioFormat, String> {
    let value = Property(
        unsafe { properties.GetValue(&PKEY_AudioEngine_DeviceFormat) }
            .map_err(|e| failed("Windows-Audioformat", e))?,
    );
    let inner = unsafe { &value.0.Anonymous.Anonymous };
    if inner.vt != VT_BLOB {
        return Err("Windows-Audioformat nicht verfügbar.".into());
    }
    let blob = unsafe { inner.Anonymous.blob };
    if blob.pBlobData.is_null() || !(18..=4096).contains(&blob.cbSize) {
        return Err("Ungültige Windows-Audioformatdaten.".into());
    }
    parse_audio_format(unsafe { std::slice::from_raw_parts(blob.pBlobData, blob.cbSize as usize) })
        .map_err(String::from)
}

fn audio(
    list: &mut Inventory,
    enumerator: &IMMDeviceEnumerator,
    flow: EDataFlow,
    kind: Kind,
    stop: &AtomicBool,
) -> Result<(), String> {
    let collection = unsafe { enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }
        .map_err(|e| failed(kind.label(), e))?;
    let count = unsafe { collection.GetCount() }.map_err(|e| failed("Audiogeräteanzahl", e))?;
    let default = unsafe { enumerator.GetDefaultAudioEndpoint(flow, eConsole) }
        .ok()
        .and_then(|d| endpoint_id(&d).ok());
    if count > 0 && default.is_none() {
        list.issues.push(format!(
            "{}: Windows-Standardgerät nicht bestimmt.",
            kind.label()
        ));
    }
    if count as usize > MAX_PER_KIND {
        list.issues.push(format!(
            "{}: Geräteliste auf {MAX_PER_KIND} Einträge begrenzt.",
            kind.label()
        ));
    }
    for i in 0..count.min(MAX_PER_KIND as u32) {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let result = (|| {
            let device = unsafe { collection.Item(i) }.map_err(|e| failed("Audiogerät", e))?;
            let id = endpoint_id(&device)?;
            let mut entry = Device {
                is_default: default.as_deref() == Some(&id),
                id,
                label: format!("{} {}", kind.label(), i + 1),
                kind,
                audio_format: None,
                issue: None,
            };
            match unsafe { device.OpenPropertyStore(STGM_READ) } {
                Ok(properties) => {
                    let mut issues = Vec::new();
                    match friendly_name(&properties) {
                        Ok(name) => entry.label = name,
                        Err(e) => issues.push(e),
                    }
                    match audio_format(&properties) {
                        Ok(format) => entry.audio_format = Some(format),
                        Err(e) => issues.push(e),
                    }
                    if !issues.is_empty() {
                        entry.issue = Some(issues.join(" "));
                    }
                }
                Err(e) => entry.issue = Some(failed("Audiogeräteeigenschaften", e)),
            }
            list.push(entry).map_err(String::from)
        })();
        if let Err(error) = result {
            list.issues
                .push(format!("{} {}: {error}", kind.label(), i + 1));
        }
    }
    Ok(())
}

fn attribute(source: &IMFActivate, key: &GUID) -> Result<String, String> {
    let length =
        unsafe { source.GetStringLength(key) }.map_err(|e| failed("Kameraeigenschaft", e))?;
    if length == 0 || length as usize > MAX_TEXT {
        return Err("Kameraeigenschaft fehlt oder ist zu lang.".into());
    }
    let mut text = vec![0; length as usize + 1];
    let mut written = 0;
    unsafe { source.GetString(key, &mut text, Some(&mut written)) }
        .map_err(|e| failed("Kameraeigenschaft", e))?;
    if written != length || text[length as usize] != 0 || text[..length as usize].contains(&0) {
        return Err("Ungültige Kameraeigenschaft.".into());
    }
    String::from_utf16(&text[..length as usize]).map_err(|_| "Ungültiger Kamerazeichensatz.".into())
}

fn cameras(list: &mut Inventory, stop: &AtomicBool) -> Result<(), String> {
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }.map_err(|e| failed("Media Foundation", e))?;
    let _mf = MediaFoundation;
    let mut attributes = None;
    unsafe { MFCreateAttributes(&mut attributes, 1) }.map_err(|e| failed("Kameraabfrage", e))?;
    let attributes: IMFAttributes = attributes.ok_or("Kameraabfrage ohne Attribute.")?;
    unsafe {
        attributes.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )
    }
    .map_err(|e| failed("Kamerafilter", e))?;
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let mut sources = Activations {
        ptr: ptr::null_mut(),
        count: 0,
    };
    unsafe { MFEnumDeviceSources(&attributes, &mut sources.ptr, &mut sources.count) }
        .map_err(|e| failed("Kamerageräteliste", e))?;
    if sources.count > 0 && sources.ptr.is_null() {
        return Err("Kamerageräteliste ohne Daten.".into());
    }
    if sources.count as usize > MAX_PER_KIND {
        list.issues.push(format!(
            "Kamera: Geräteliste auf {MAX_PER_KIND} Einträge begrenzt."
        ));
    }
    for i in 0..sources.count.min(MAX_PER_KIND as u32) {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let result = (|| {
            let source = unsafe { &*sources.ptr.add(i as usize) }
                .as_ref()
                .ok_or("Kameraeintrag fehlt.")?;
            let id = attribute(
                source,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
            )?;
            let (label, issue) = match attribute(source, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME) {
                Ok(name) => (name, None),
                Err(e) => (format!("Kamera {}", i + 1), Some(e)),
            };
            list.push(Device {
                id,
                label,
                kind: Kind::Camera,
                is_default: false,
                audio_format: None,
                issue,
            })
            .map_err(String::from)
        })();
        if let Err(error) = result {
            list.issues.push(format!("Kamera {}: {error}", i + 1));
        }
    }
    // sources and attributes drop before the matching MFShutdown.
    Ok(())
}

pub(super) fn query(stop: &AtomicBool, outputs_only: bool) -> Inventory {
    if stop.load(Ordering::Acquire) {
        return Inventory::default();
    }
    if let Err(error) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        return Inventory::failure(failed("COM-Geräteabfrage", error));
    }
    let _apartment = Apartment;
    let mut list = Inventory::default();
    let enumerator: Result<IMMDeviceEnumerator, _> =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) };
    match enumerator {
        Ok(enumerator) => {
            for (flow, kind) in [(eCapture, Kind::Input), (eRender, Kind::Output)] {
                if outputs_only && kind != Kind::Output {
                    continue;
                }
                if stop.load(Ordering::Acquire) {
                    break;
                }
                if let Err(error) = audio(&mut list, &enumerator, flow, kind, stop) {
                    list.issues.push(error);
                }
            }
        }
        Err(error) => list.issues.push(failed("Audiogeräteliste", error)),
    }
    if !outputs_only && !stop.load(Ordering::Acquire) {
        if let Err(error) = cameras(&mut list, stop) {
            list.issues.push(error);
        }
    }
    list.finish();
    list
}
