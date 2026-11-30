//! iOS17 AVFAudio backend. It has no normal UI/factory caller yet. All session
//! objects/getters/mutations and observer removal remain on the main thread.
use super::{Backend, Error, Event, OutputRoute, Result, Route, Signal};
use crate::ios_audio::Backend as PermissionBackend;
use crate::{
    devices::{Inventory, Kind},
    ios_audio::inventory::{self, Port},
};
use block2::RcBlock;
use objc2::{
    MainThreadMarker, extern_class, extern_methods,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, Bool, ProtocolObject},
};
use objc2_foundation::{
    NSArray, NSNotification, NSNotificationCenter, NSObject, NSObjectProtocol, NSString,
};
use std::{
    ptr::{self, NonNull},
    sync::Arc,
};

extern_class!(
    #[unsafe(super(NSObject))]
    struct AVAudioSession;
);
impl AVAudioSession {
    extern_methods!(
        #[unsafe(method(sharedInstance))]
        #[unsafe(method_family=none)]
        unsafe fn sharedInstance() -> Retained<Self>;
        #[unsafe(method(category))]
        #[unsafe(method_family=none)]
        unsafe fn category(&self) -> Retained<NSString>;
        #[unsafe(method(mode))]
        #[unsafe(method_family=none)]
        unsafe fn mode(&self) -> Retained<NSString>;
        #[unsafe(method(categoryOptions))]
        #[unsafe(method_family=none)]
        unsafe fn categoryOptions(&self) -> usize;
        #[unsafe(method(setCategory:mode:options:error:))]
        #[unsafe(method_family=none)]
        unsafe fn setCategory_mode_options_error(
            &self,
            category: &NSString,
            mode: &NSString,
            options: usize,
            error: *mut *mut NSObject,
        ) -> Bool;
        #[unsafe(method(setActive:withOptions:error:))]
        #[unsafe(method_family=none)]
        unsafe fn setActive_withOptions_error(
            &self,
            active: Bool,
            options: usize,
            error: *mut *mut NSObject,
        ) -> Bool;
        #[unsafe(method(availableInputs))]
        #[unsafe(method_family=none)]
        unsafe fn availableInputs(
            &self,
        ) -> Option<Retained<NSArray<AVAudioSessionPortDescription>>>;
        #[unsafe(method(preferredInput))]
        #[unsafe(method_family=none)]
        unsafe fn preferredInput(&self) -> Option<Retained<AVAudioSessionPortDescription>>;
        #[unsafe(method(setPreferredInput:error:))]
        #[unsafe(method_family=none)]
        unsafe fn setPreferredInput_error(
            &self,
            port: Option<&AVAudioSessionPortDescription>,
            error: *mut *mut NSObject,
        ) -> Bool;
        #[unsafe(method(currentRoute))]
        #[unsafe(method_family=none)]
        unsafe fn currentRoute(&self) -> Retained<AVAudioSessionRouteDescription>;
        #[unsafe(method(sampleRate))]
        #[unsafe(method_family=none)]
        unsafe fn sampleRate(&self) -> f64;
        // Published 0.3.2 binding uses signed NSInteger, not NSUInteger.
        #[unsafe(method(inputNumberOfChannels))]
        #[unsafe(method_family=none)]
        unsafe fn inputNumberOfChannels(&self) -> isize;
        #[unsafe(method(outputNumberOfChannels))]
        #[unsafe(method_family=none)]
        unsafe fn outputNumberOfChannels(&self) -> isize;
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
unsafe extern "C" {
    static AVAudioSessionCategorySoloAmbient: Option<&'static NSString>;
    static AVAudioSessionCategoryRecord: Option<&'static NSString>;
    static AVAudioSessionCategoryPlayAndRecord: Option<&'static NSString>;
    static AVAudioSessionCategoryPlayback: Option<&'static NSString>;
    static AVAudioSessionModeDefault: Option<&'static NSString>;
    static AVAudioSessionModeMeasurement: Option<&'static NSString>;
    static AVAudioSessionRouteChangeNotification: Option<&'static NSString>;
    static AVAudioSessionInterruptionNotification: Option<&'static NSString>;
    static AVAudioSessionMediaServicesWereLostNotification: Option<&'static NSString>;
    static AVAudioSessionMediaServicesWereResetNotification: Option<&'static NSString>;
}
type Block = RcBlock<dyn Fn(NonNull<NSNotification>)>;
type Observer = Retained<ProtocolObject<dyn NSObjectProtocol>>;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Record,
    Duplex,
    Playback,
}
pub(crate) struct Native {
    usage: Use,
    session: Retained<AVAudioSession>,
    signal: Arc<Signal>,
    center: Retained<NSNotificationCenter>,
    observers: Vec<Observer>,
    blocks: Vec<Block>,
    _main: MainThreadMarker,
}
fn native_bool(value: Bool, step: &'static str) -> Result<()> {
    if value.as_bool() {
        Ok(())
    } else {
        Err(Error::Platform(step))
    }
}
fn constant(value: Option<&'static NSString>) -> Result<&'static NSString> {
    value.ok_or(Error::Platform("iOS-Audiokonstante fehlt"))
}
fn uid(port: &AVAudioSessionPortDescription) -> Result<String> {
    let value = unsafe { port.UID() };
    if value.length() == 0 || value.length() > 4096 {
        return Err(Error::Input);
    }
    let value = value.to_string();
    if value.contains('\0') {
        return Err(Error::Input);
    }
    Ok(value)
}
impl Native {
    pub(super) fn duplex(signal: Arc<Signal>) -> Result<Self> {
        Self::with_mode(signal, Use::Duplex)
    }
    pub(super) fn new(signal: Arc<Signal>) -> Result<Self> {
        Self::with_mode(signal, Use::Record)
    }
    pub(super) fn playback(signal: Arc<Signal>) -> Result<Self> {
        Self::with_mode(signal, Use::Playback)
    }
    fn with_mode(signal: Arc<Signal>, usage: Use) -> Result<Self> {
        let main =
            MainThreadMarker::new().ok_or(Error::Platform("iOS-Audio benötigt den Hauptthread"))?;
        if AnyClass::get(c"AVAudioSession").is_none() {
            return Err(Error::Platform("AVAudioSession fehlt"));
        }
        autoreleasepool(|_| {
            let mut owner = Self {
                usage,
                session: unsafe { AVAudioSession::sharedInstance() },
                signal,
                center: NSNotificationCenter::defaultCenter(),
                observers: Vec::with_capacity(4),
                blocks: Vec::with_capacity(4),
                _main: main,
            };
            let names = unsafe {
                [
                    (AVAudioSessionRouteChangeNotification, Event::Route),
                    (AVAudioSessionInterruptionNotification, Event::Interruption),
                    (
                        AVAudioSessionMediaServicesWereLostNotification,
                        Event::MediaLost,
                    ),
                    (
                        AVAudioSessionMediaServicesWereResetNotification,
                        Event::MediaReset,
                    ),
                ]
            };
            for (name, event) in names {
                let name = constant(name)?;
                let signal = owner.signal.clone();
                fn send_sync<T: Send + Sync>() {}
                send_sync::<Signal>();
                // No notification dictionary or native object is read by this
                // block. An OS-owned late copy can only retire its own signal.
                let block =
                    RcBlock::new(move |_notification: NonNull<NSNotification>| signal.event(event));
                let observer = unsafe {
                    owner.center.addObserverForName_object_queue_usingBlock(
                        Some(name),
                        Some(&owner.session),
                        None,
                        &block,
                    )
                };
                owner.observers.push(observer);
                owner.blocks.push(block);
            }
            Ok(owner)
        })
    }
    fn configured(&self) -> Result<bool> {
        unsafe {
            Ok(*self.session.category() == *self.category_name()?
                && *self.session.mode() == *self.mode_name()?
                && self.session.categoryOptions() == 0)
        }
    }
    fn category_name(&self) -> Result<&'static NSString> {
        unsafe {
            constant(match self.usage {
                Use::Duplex => AVAudioSessionCategoryPlayAndRecord,
                Use::Record => AVAudioSessionCategoryRecord,
                Use::Playback => AVAudioSessionCategoryPlayback,
            })
        }
    }
    fn mode_name(&self) -> Result<&'static NSString> {
        unsafe {
            constant(if self.usage == Use::Playback {
                AVAudioSessionModeDefault
            } else {
                AVAudioSessionModeMeasurement
            })
        }
    }
}
impl Backend for Native {
    fn supports_output(&self) -> bool {
        self.usage != Use::Record
    }
    fn output_route(&self) -> Result<OutputRoute> {
        if !self.supports_output() || !self.configured()? {
            return Err(Error::Route);
        }
        let route = unsafe { self.session.currentRoute() };
        let outputs = unsafe { route.outputs() };
        if outputs.count() != 1 {
            return Err(Error::Route);
        }
        Ok(OutputRoute {
            uid: uid(&outputs.objectAtIndex(0))?,
            outputs: 1,
            sample_rate: unsafe { self.session.sampleRate() },
            channels: unsafe { self.session.outputNumberOfChannels() },
            configured: self.configured()?,
        })
    }
    fn authorized(&self) -> bool {
        self.usage != Use::Playback && crate::ios_audio::platform::Native.snapshot().granted()
    }
    fn idle(&self) -> Result<()> {
        let idle = unsafe {
            *self.session.category() == *constant(AVAudioSessionCategorySoloAmbient)?
                && *self.session.mode() == *constant(AVAudioSessionModeDefault)?
                && self.session.categoryOptions() == 0
                && (self.usage == Use::Playback || self.session.preferredInput().is_none())
        };
        if idle { Ok(()) } else { Err(Error::Busy) }
    }
    fn category(&mut self) -> Result<()> {
        unsafe {
            native_bool(
                self.session.setCategory_mode_options_error(
                    self.category_name()?,
                    self.mode_name()?,
                    0,
                    ptr::null_mut(),
                ),
                "iOS-Audiokategorie setzen",
            )
        }
    }
    fn playback_category(&mut self) -> Result<()> {
        if self.usage != Use::Playback {
            return Err(Error::Route);
        }
        self.category()
    }
    fn activate(&mut self) -> Result<()> {
        unsafe {
            native_bool(
                self.session
                    .setActive_withOptions_error(Bool::YES, 0, ptr::null_mut()),
                "iOS-Audio-Session aktivieren",
            )
        }
    }
    fn select(&mut self, selected: &str) -> Result<()> {
        if self.usage == Use::Playback {
            return Err(Error::Input);
        }
        // After category/mode/activation. Never pass nil or an invented port.
        let inputs = unsafe { self.session.availableInputs() }.ok_or(Error::Route)?;
        let count = inputs.count();
        if count == 0 || count > 128 {
            return Err(Error::Route);
        }
        let mut exact = None;
        for index in 0..count {
            let port = inputs.objectAtIndex(index);
            if uid(&port)? == selected {
                if exact.is_some() {
                    return Err(Error::Route);
                }
                exact = Some(port);
            }
        }
        let port = exact.ok_or(Error::Route)?;
        unsafe {
            native_bool(
                self.session
                    .setPreferredInput_error(Some(&port), ptr::null_mut()),
                "iOS-Eingang wählen",
            )
        }
    }
    fn inputs(&self) -> Result<Inventory> {
        if self.usage == Use::Playback {
            return Err(Error::Input);
        }
        autoreleasepool(|_| {
            if !self.configured()? {
                return Err(Error::Route);
            }
            let inputs = unsafe { self.session.availableInputs() }.ok_or(Error::Route)?;
            if inputs.count() > crate::devices::MAX_PER_KIND {
                return Err(Error::Input);
            }
            let mut ports = Vec::with_capacity(inputs.count());
            for index in 0..inputs.count() {
                let port = inputs.objectAtIndex(index);
                let (name, port_type) = unsafe { (port.portName(), port.portType()) };
                if name.length() > 4096 || port_type.length() > 4096 {
                    return Err(Error::Input);
                }
                ports.push(Port {
                    kind: Kind::Input,
                    uid: uid(&port)?,
                    name: name.to_string(),
                    port_type: port_type.to_string(),
                    current: false,
                });
            }
            inventory::available(ports).map_err(|_| Error::Input)
        })
    }
    fn route(&self) -> Result<Route> {
        if self.usage == Use::Playback {
            return Err(Error::Input);
        }
        let route = unsafe { self.session.currentRoute() };
        let inputs = unsafe { route.inputs() };
        if inputs.count() != 1 {
            return Err(Error::Route);
        }
        Ok(Route {
            uid: uid(&inputs.objectAtIndex(0))?,
            inputs: 1,
            sample_rate: unsafe { self.session.sampleRate() },
            channels: unsafe { self.session.inputNumberOfChannels() },
            configured: self.configured()?,
        })
    }
    fn clear_preference(&mut self) -> Result<()> {
        if self.usage == Use::Playback {
            return Err(Error::Input);
        }
        unsafe {
            native_bool(
                self.session.setPreferredInput_error(None, ptr::null_mut()),
                "iOS-Eingangspräferenz löschen",
            )
        }
    }
    fn deactivate(&mut self) -> Result<()> {
        // The notify-others flag is valid only for deactivation.
        unsafe {
            native_bool(
                self.session
                    .setActive_withOptions_error(Bool::NO, 1, ptr::null_mut()),
                "iOS-Audio-Session deaktivieren",
            )
        }
    }
    fn restore_idle(&mut self) -> Result<()> {
        unsafe {
            native_bool(
                self.session.setCategory_mode_options_error(
                    constant(AVAudioSessionCategorySoloAmbient)?,
                    constant(AVAudioSessionModeDefault)?,
                    0,
                    ptr::null_mut(),
                ),
                "iOS-Idlekonfiguration zurücksetzen",
            )
        }
    }
}
impl Drop for Native {
    fn drop(&mut self) {
        self.signal.retire();
        for observer in self.observers.drain(..) {
            unsafe { self.center.removeObserver(observer.as_ref()) };
        }
        // Removal is not a callback join. Copied blocks own only Arc<Signal>.
    }
}
