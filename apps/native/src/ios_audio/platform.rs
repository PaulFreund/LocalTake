//! Thin AVFAudio17 declarations checked against published objc2-avf-audio0.3.2
//! and the prepared real-SDK header check. Every native read stays on main.
use super::super::devices::{Inventory, Kind, MAX_PER_KIND, MAX_TEXT};
use super::{
    Backend, NotStarted, Permission, Snapshot,
    inventory::{self, Port},
    valid_bundle, valid_purpose,
};
use block2::{Block, RcBlock};
use objc2::{
    MainThreadMarker, extern_class, extern_methods,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, Bool},
};
use objc2_foundation::{NSArray, NSBundle, NSObject, NSString};

extern_class!(
    #[unsafe(super(NSObject))]
    struct AVAudioApplication;
);
impl AVAudioApplication {
    extern_methods!(
        #[unsafe(method(sharedInstance))]
        #[unsafe(method_family=none)]
        unsafe fn sharedInstance() -> Retained<Self>;
        #[unsafe(method(recordPermission))]
        #[unsafe(method_family=none)]
        unsafe fn recordPermission(&self) -> isize;
        #[unsafe(method(requestRecordPermissionWithCompletionHandler:))]
        #[unsafe(method_family=none)]
        unsafe fn requestRecordPermissionWithCompletionHandler(reply: &Block<dyn Fn(Bool)>);
    );
}
extern_class!(
    #[unsafe(super(NSObject))]
    struct AVAudioSession;
);
impl AVAudioSession {
    extern_methods!(
        #[unsafe(method(sharedInstance))]
        #[unsafe(method_family=none)]
        unsafe fn sharedInstance() -> Retained<Self>;
        #[unsafe(method(currentRoute))]
        #[unsafe(method_family=none)]
        unsafe fn currentRoute(&self) -> Retained<AVAudioSessionRouteDescription>;
        #[unsafe(method(availableInputs))]
        #[unsafe(method_family=none)]
        unsafe fn availableInputs(
            &self,
        ) -> Option<Retained<NSArray<AVAudioSessionPortDescription>>>;
    );
}
extern_class!(
    #[unsafe(super(NSObject))]
    struct AVAudioSessionRouteDescription;
);
impl AVAudioSessionRouteDescription {
    extern_methods!(
        #[unsafe(method(inputs))]
        #[unsafe(method_family=none)]
        unsafe fn inputs(&self) -> Retained<NSArray<AVAudioSessionPortDescription>>;
        #[unsafe(method(outputs))]
        #[unsafe(method_family=none)]
        unsafe fn outputs(&self) -> Retained<NSArray<AVAudioSessionPortDescription>>;
    );
}
extern_class!(
    #[unsafe(super(NSObject))]
    struct AVAudioSessionPortDescription;
);
impl AVAudioSessionPortDescription {
    extern_methods!(
        #[unsafe(method(UID))]
        #[unsafe(method_family=none)]
        unsafe fn UID(&self) -> Retained<NSString>;
        #[unsafe(method(portName))]
        #[unsafe(method_family=none)]
        unsafe fn portName(&self) -> Retained<NSString>;
        #[unsafe(method(portType))]
        #[unsafe(method_family=none)]
        unsafe fn portType(&self) -> Retained<NSString>;
    );
}
#[link(name = "AVFAudio", kind = "framework")]
unsafe extern "C" {}

pub(crate) struct Native;
fn text(value: &NSString) -> Option<String> {
    (value.length() <= MAX_TEXT).then(|| value.to_string())
}
fn canonical(value: Option<String>) -> Option<String> {
    std::fs::canonicalize(value?)
        .ok()?
        .to_str()
        .map(str::to_owned)
}
impl Backend for Native {
    type KeepAlive = RcBlock<dyn Fn(Bool)>;
    fn active_inputs(&self, lifecycle: localtake_native_core::Lifecycle) -> Inventory {
        super::session::probe(lifecycle).unwrap_or_else(|error| {
            use super::session::Error;
            Inventory::failure(match error {
                Error::Permission => "Für die Eingangsprüfung zuerst den Mikrofonzugriff erlauben.",
                Error::Busy => "Die Audio-Session ist belegt. Nach Beenden der Audioverwendung erneut prüfen.",
                Error::Interrupted => "Eingangsprüfung unterbrochen. Nach Rückkehr ausdrücklich erneut prüfen.",
                Error::Input | Error::Route => "Die verfügbaren iOS-Eingänge konnten nicht eindeutig gelesen werden. Erneut prüfen.",
                Error::Platform(_) => "iOS konnte die Audio-Session für die Eingangsprüfung nicht vorbereiten.",
                Error::Release(_) => "Die Audio-Session konnte nicht vollständig freigegeben werden. App schließen, bevor du es erneut versuchst.",
            })
        })
    }
    fn snapshot(&self) -> Snapshot {
        let unknown = Snapshot {
            permission: Permission::Unknown,
            bundle: false,
            purpose: false,
        };
        if MainThreadMarker::new().is_none() || AnyClass::get(c"AVAudioApplication").is_none() {
            return unknown;
        }
        autoreleasepool(|_| {
            let bundle = NSBundle::mainBundle();
            let purpose = bundle
                .objectForInfoDictionaryKey(&NSString::from_str("NSMicrophoneUsageDescription"));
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
            let permission = Permission::from_raw(unsafe {
                AVAudioApplication::sharedInstance().recordPermission()
            });
            Snapshot {
                permission,
                bundle: bundled,
                purpose: valid_purpose(purpose.as_deref()),
            }
        })
    }
    fn request(
        &self,
        reply: impl Fn(bool) + Send + Sync + 'static,
    ) -> Result<Self::KeepAlive, NotStarted> {
        let _main = MainThreadMarker::new()
            .ok_or(NotStarted("Die iOS-Systemfrage benötigt den Hauptthread."))?;
        if !self.snapshot().requestable() {
            return Err(NotStarted(
                "Der iOS-Freigabestatus hat sich geändert. Status erneut prüfen.",
            ));
        }
        let block = RcBlock::new(move |granted: Bool| reply(granted.as_bool()));
        // Only Rust Send+Sync callback state is captured. The escaping API may
        // invoke inline/on another thread and retains its own copied block.
        unsafe {
            AVAudioApplication::requestRecordPermissionWithCompletionHandler(&block);
        }
        Ok(block)
    }
    fn inventory(&self) -> Inventory {
        if MainThreadMarker::new().is_none() || AnyClass::get(c"AVAudioSession").is_none() {
            return Inventory::failure(
                "Die iOS-Routenabfrage benötigt den App-Hauptthread und AVFAudio.",
            );
        }
        autoreleasepool(|_| {
            // Deliberately no setCategory, setMode, setActive, preferred input,
            // route override, recorder, audio unit, engine, or permission API.
            let session = unsafe { AVAudioSession::sharedInstance() };
            let route = unsafe { session.currentRoute() };
            let inputs = unsafe { route.inputs() };
            let outputs = unsafe { route.outputs() };
            let available = unsafe { session.availableInputs() };
            let mut ports = Vec::new();
            let mut invalid = false;
            for (array, kind, current) in [
                (Some(inputs.as_ref()), Kind::Input, true),
                (Some(outputs.as_ref()), Kind::Output, true),
                (available.as_deref(), Kind::Input, false),
            ] {
                let Some(array) = array else {
                    continue;
                };
                let count = array.count();
                if count > MAX_PER_KIND {
                    invalid = true;
                    continue;
                }
                for index in 0..count {
                    let port = array.objectAtIndex(index);
                    let (uid, name, port_type) =
                        unsafe { (port.UID(), port.portName(), port.portType()) };
                    match (text(&uid), text(&name), text(&port_type)) {
                        (Some(uid), Some(name), Some(port_type)) => ports.push(Port {
                            kind,
                            uid,
                            name,
                            port_type,
                            current,
                        }),
                        _ => invalid = true,
                    }
                }
            }
            let mut result = inventory::inventory(ports, available.is_none());
            if invalid {
                result.issues.push("Ein iOS-Portarray oder Metadatenfeld überschreitet die Grenze; diese Einträge wurden nicht übernommen.".into());
            }
            result
        })
    }
}
