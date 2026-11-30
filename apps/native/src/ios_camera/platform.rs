//! Main-thread AVFoundation metadata and explicit permission request only.
//! No microphone API, capture input/session, observer, format lock or polling.
use super::{Backend, Inventory, Kind, MAX_PER_KIND, MAX_TEXT, NotStarted, Snapshot};
use crate::{
    devices::Device,
    ios_audio::{valid_bundle, valid_purpose},
};
use block2::{Block, RcBlock};
use objc2::{
    MainThreadMarker, extern_class, extern_methods,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, Bool},
};
use objc2_foundation::{NSArray, NSBundle, NSObject, NSString};
mod orientation;

extern_class!(
    #[unsafe(super(NSObject))]
    struct AVCaptureDevice;
);
extern_class!(
    #[unsafe(super(NSObject))]
    struct AVCaptureDeviceDiscoverySession;
);
impl AVCaptureDevice {
    extern_methods!(
        #[unsafe(method(deviceWithUniqueID:))]
        #[unsafe(method_family=none)]
        unsafe fn deviceWithUniqueID(id: &NSString) -> Option<Retained<Self>>;
        #[unsafe(method(authorizationStatusForMediaType:))]
        #[unsafe(method_family=none)]
        unsafe fn authorizationStatusForMediaType(media: &NSString) -> isize;
        #[unsafe(method(requestAccessForMediaType:completionHandler:))]
        #[unsafe(method_family=none)]
        unsafe fn requestAccessForMediaType_completionHandler(
            media: &NSString,
            reply: &Block<dyn Fn(Bool)>,
        );
        #[unsafe(method(uniqueID))]
        #[unsafe(method_family=none)]
        unsafe fn uniqueID(&self) -> Option<Retained<NSString>>;
        #[unsafe(method(localizedName))]
        #[unsafe(method_family=none)]
        unsafe fn localizedName(&self) -> Option<Retained<NSString>>;
        #[unsafe(method(isConnected))]
        #[unsafe(method_family=none)]
        unsafe fn isConnected(&self) -> Bool;
        #[unsafe(method(hasMediaType:))]
        #[unsafe(method_family=none)]
        unsafe fn hasMediaType(&self, media: &NSString) -> Bool;
    );
}
impl AVCaptureDeviceDiscoverySession {
    extern_methods!(
        #[unsafe(method(discoverySessionWithDeviceTypes:mediaType:position:))]
        #[unsafe(method_family=none)]
        unsafe fn discoverySessionWithDeviceTypes_mediaType_position(
            types: &NSArray<NSString>,
            media: &NSString,
            position: isize,
        ) -> Option<Retained<Self>>;
        #[unsafe(method(devices))]
        #[unsafe(method_family=none)]
        unsafe fn devices(&self) -> Option<Retained<NSArray<AVCaptureDevice>>>;
    );
}
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeVideo: &'static NSString;
    static AVMediaTypeAudio: &'static NSString;
    static AVCaptureDeviceTypeBuiltInWideAngleCamera: &'static NSString;
    static AVCaptureDeviceTypeBuiltInUltraWideCamera: &'static NSString;
    static AVCaptureDeviceTypeBuiltInTelephotoCamera: &'static NSString;
    static AVCaptureDeviceTypeBuiltInTrueDepthCamera: &'static NSString;
    // Existing app/build minimum is iOS17; no older-target strong import.
    static AVCaptureDeviceTypeExternal: &'static NSString;
}
pub(crate) struct Native;
fn text(value: &NSString) -> Option<String> {
    let count = value.length();
    if !(1..=MAX_TEXT).contains(&count) {
        return None;
    }
    let units = (0..count)
        .map(|i| value.characterAtIndex(i))
        .collect::<Vec<_>>();
    let value = String::from_utf16(&units).ok()?;
    (!value.contains('\0')).then_some(value)
}
fn canonical(value: Option<String>) -> Option<String> {
    std::fs::canonicalize(value?)
        .ok()?
        .to_str()
        .map(str::to_owned)
}
fn ready() -> bool {
    MainThreadMarker::new().is_some()
        && AnyClass::get(c"AVCaptureDevice").is_some()
        && AnyClass::get(c"AVCaptureDeviceDiscoverySession").is_some()
}
fn usable(device: &AVCaptureDevice) -> bool {
    unsafe {
        device.isConnected().as_bool()
            && device.hasMediaType(AVMediaTypeVideo).as_bool()
            && !device.hasMediaType(AVMediaTypeAudio).as_bool()
    }
}
impl Backend for Native {
    type KeepAlive = RcBlock<dyn Fn(Bool)>;
    fn orientation(&self, id: &str) -> Result<super::Orientation, String> {
        orientation::sample(self, id)
    }
    fn snapshot(&self) -> Snapshot {
        let unknown = Snapshot {
            authorization: -1,
            bundle: false,
            purpose: false,
        };
        if !ready() {
            return unknown;
        }
        autoreleasepool(|_| {
            let bundle = NSBundle::mainBundle();
            let purpose =
                bundle.objectForInfoDictionaryKey(&NSString::from_str("NSCameraUsageDescription"));
            let purpose = purpose
                .as_ref()
                .and_then(|v| v.downcast_ref::<NSString>())
                .and_then(text);
            let identifier = bundle.bundleIdentifier().as_deref().and_then(text);
            let root = canonical(text(&bundle.bundlePath()));
            let executable = canonical(bundle.executablePath().as_deref().and_then(text));
            let actual = std::env::current_exe()
                .ok()
                .and_then(|p| std::fs::canonicalize(p).ok())
                .and_then(|p| p.to_str().map(str::to_owned));
            let bundled = match (root, executable, actual) {
                (Some(root), Some(exe), Some(actual)) => {
                    valid_bundle(identifier.as_deref(), &root, &exe, &actual)
                }
                _ => false,
            };
            Snapshot {
                authorization: unsafe {
                    AVCaptureDevice::authorizationStatusForMediaType(AVMediaTypeVideo)
                },
                bundle: bundled,
                purpose: valid_purpose(purpose.as_deref()),
            }
        })
    }
    fn request(
        &self,
        reply: impl Fn(bool) + Send + Sync + 'static,
    ) -> Result<Self::KeepAlive, NotStarted> {
        if !ready() || !self.snapshot().requestable() {
            return Err(NotStarted(
                "Kamerafrage benötigt den App-Hauptthread und einen erneut geprüften Freigabestatus.",
            ));
        }
        let block = RcBlock::new(move |granted: Bool| reply(granted.as_bool()));
        unsafe {
            AVCaptureDevice::requestAccessForMediaType_completionHandler(AVMediaTypeVideo, &block);
        }
        Ok(block)
    }
    fn inventory(&self) -> Inventory {
        if !ready() || !self.snapshot().granted() {
            return Inventory::failure(
                "Kamerazugriff zuerst auf dem App-Hauptthread erlauben und erneut prüfen.",
            );
        }
        autoreleasepool(|_| unsafe {
            let types = NSArray::from_slice(&[
                AVCaptureDeviceTypeBuiltInWideAngleCamera,
                AVCaptureDeviceTypeBuiltInUltraWideCamera,
                AVCaptureDeviceTypeBuiltInTelephotoCamera,
                AVCaptureDeviceTypeBuiltInTrueDepthCamera,
                AVCaptureDeviceTypeExternal,
            ]);
            let Some(session) =
                AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
                    &types,
                    AVMediaTypeVideo,
                    0,
                )
            else {
                return Inventory::failure("iOS-Kameraliste nicht verfügbar.");
            };
            let Some(devices) = session.devices() else {
                return Inventory::failure("iOS-Kamerageräte konnten nicht gelesen werden.");
            };
            if devices.count() > MAX_PER_KIND {
                return Inventory::failure("iOS-Kameraliste überschreitet die Metadatengrenze.");
            }
            let mut list = Inventory::default();
            for index in 0..devices.count() {
                let device = devices.objectAtIndex(index);
                if !usable(&device) {
                    continue;
                }
                let Some(id) = device
                    .uniqueID()
                    .as_deref()
                    .and_then(text)
                    .filter(|id| !id.chars().any(char::is_control))
                else {
                    return Inventory::failure(
                        "Kameraidentität konnte nicht eindeutig gelesen werden.",
                    );
                };
                let Some(label) = device
                    .localizedName()
                    .as_deref()
                    .and_then(text)
                    .filter(|s| !s.trim().is_empty())
                else {
                    return Inventory::failure(
                        "Kameraname fehlt oder überschreitet die Metadatengrenze.",
                    );
                };
                if !usable(&device) {
                    continue;
                }
                if let Err(message) = list.push(Device {
                    id,
                    label,
                    kind: Kind::Camera,
                    is_default: false,
                    audio_format: None,
                    issue: None,
                }) {
                    return Inventory::failure(message);
                }
            }
            if !self.snapshot().granted() {
                return Inventory::failure(
                    "Kamerafreigabe während der Liste entzogen. Erneut prüfen.",
                );
            }
            list.issues.push("Weitwinkel-, Ultraweitwinkel-, Tele-, TrueDepth- und externe Kameratypen. Formate und Aufnahmefähigkeit werden erst bei Vorbereitung geprüft. Kein Gerät wurde geöffnet.".into());
            list.finish();
            list
        })
    }
}
