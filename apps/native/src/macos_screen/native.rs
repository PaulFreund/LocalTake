//! Main-thread picker/filter ownership; callbacks may arrive on any SDK thread.
//! Only one retained filter is queued to main. No stream is constructed here.
use super::{Availability, Error, Gate, Kind, MAX_GUARDS, Pending, Registry, Result, Retirement};
#[path = "ffi.rs"]
mod ffi;
use dispatch2::DispatchQueue;
use ffi::*;
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject, AnyProtocol, Bool, Sel},
};
use objc2_foundation::{NSObject, NSObjectProtocol};
use std::{
    cell::RefCell,
    ffi::CStr,
    marker::PhantomData,
    mem::ManuallyDrop,
    ptr,
    rc::Rc,
    sync::{Arc, OnceLock},
};

fn style(kind: Kind) -> isize {
    kind.style()
}
fn mode(kind: Kind) -> usize {
    kind.mode()
}
fn responds(object: &AnyObject, name: &CStr) -> bool {
    let answer: Bool = unsafe { msg_send![object, respondsToSelector: Sel::register(name)] };
    answer.as_bool()
}
pub(super) fn framework() -> Result<usize> {
    static LOADED: OnceLock<Result<usize>> = OnceLock::new();
    let loaded = LOADED.get_or_init(|| {
        // RTLD_LAZY=1 checked against the real SDK by the ABI fixture. Never
        // unload a library containing observer implementations/runtime classes.
        let library = unsafe {
            dlopen(
                c"/System/Library/Frameworks/ScreenCaptureKit.framework/ScreenCaptureKit".as_ptr(),
                1,
            )
        };
        if library.is_null() {
            Err(Error::Unavailable)
        } else {
            Ok(library as usize)
        }
    });
    loaded.as_ref().copied().map_err(|e| *e)
}
fn version() -> Result<u32> {
    let class = AnyClass::get(c"NSProcessInfo").ok_or(Error::Unavailable)?;
    let process: Retained<AnyObject> = unsafe { msg_send![class, processInfo] };
    let version: OSVersion = unsafe { msg_send![&process, operatingSystemVersion] };
    if version.minor < 0 || version.patch < 0 {
        return Err(Error::Unavailable);
    }
    u32::try_from(version.major).map_err(|_| Error::Unavailable)
}
struct Ivars {
    gate: Arc<Gate<()>>,
    // Access only on main; delegate guards themselves are never destroyed.
    selected: RefCell<Option<Retained<SCContentFilter>>>,
}
define_class!(
    #[unsafe(super(NSObject))]
    #[name = "LocalTakeScreenPickerObserver"]
    #[ivars=Ivars]
    struct Observer;
    unsafe impl NSObjectProtocol for Observer {}
    // objc2 checks each protocol block before registering later inherent
    // methods. Keep the SDK callbacks in the protocol they implement.
    unsafe impl SCContentSharingPickerObserver for Observer {
        #[unsafe(method(contentSharingPicker:didUpdateWithFilter:forStream:))]
        unsafe fn selected(
            &self,
            picker: &AnyObject,
            filter: *mut SCContentFilter,
            stream: *mut AnyObject,
        ) {
            let gate = self.ivars().gate.clone();
            let callback = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let Some(delivery) =
                    gate.delivery(ptr::from_ref(picker) as usize, !stream.is_null())
                else {
                    return;
                };
                let Some(filter) = (unsafe { Retained::retain(filter) }) else {
                    gate.fail(Error::Changed);
                    delivery.run(|| {});
                    return;
                };
                // Transfer one +1 retain to main, not a Send implementation
                // for SCContentFilter. No filter method or release happens on
                // the SDK thread after this move. The stable observer guard
                // survives remove/Drop and queued delivery, even at UI shutdown.
                let raw = Retained::into_raw(filter) as usize;
                let observer = ptr::from_ref(self) as usize;
                let queued = gate.clone();
                DispatchQueue::main().exec_async(move || {
                    delivery.run(move || {
                        let filter =
                            unsafe { Retained::from_raw(raw as *mut SCContentFilter) }.unwrap();
                        let delivered =
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                autoreleasepool(|_| {
                                    if MainThreadMarker::new().is_none() {
                                        queued.fail(Error::Thread);
                                        return;
                                    }
                                    if !queued.delivering() {
                                        return;
                                    }
                                    if unsafe { filter.style() } != style(queued.kind) {
                                        queued.fail(Error::Changed);
                                        return;
                                    }
                                    let observer = unsafe { &*(observer as *const Observer) };
                                    *observer.ivars().selected.borrow_mut() = Some(filter);
                                    if !queued.complete(Ok(())) {
                                        observer.ivars().selected.borrow_mut().take();
                                    }
                                })
                            }));
                        if delivered.is_err() {
                            queued.fail(Error::State);
                        }
                    })
                });
            }));
            if callback.is_err() {
                gate.fail(Error::State);
            }
        }
        #[unsafe(method(contentSharingPicker:didCancelForStream:))]
        fn cancelled(&self, picker: &AnyObject, stream: *mut AnyObject) {
            let gate = &self.ivars().gate;
            if gate.claim(ptr::from_ref(picker) as usize, !stream.is_null()) {
                gate.fail(Error::Cancelled);
            }
        }
        #[unsafe(method(contentSharingPickerStartDidFailWithError:))]
        fn failed(&self, _error: *mut AnyObject) {
            self.ivars().gate.fail(Error::Platform);
        }
    }
);
#[cfg(test)]
mod protocol_tests {
    use super::*;
    use objc2::ClassType;

    #[test]
    fn picker_observer_registers_required_system_callbacks() {
        crate::macos_screen::protocol_test_sdk::load();
        framework().expect("load the real ScreenCaptureKit runtime");
        assert!(AnyProtocol::get(c"SCContentSharingPickerObserver").is_some());
        // Class registration performs objc2's real required-protocol checks.
        // No picker, capture source or permission request is constructed.
        let class = Observer::class();
        for selector in [
            c"contentSharingPicker:didCancelForStream:",
            c"contentSharingPicker:didUpdateWithFilter:forStream:",
            c"contentSharingPickerStartDidFailWithError:",
        ] {
            assert!(class.instance_method(Sel::register(selector)).is_some());
        }
    }
}
impl Observer {
    fn new(gate: Arc<Gate<()>>) -> Retained<Self> {
        let object = Self::alloc().set_ivars(Ivars {
            gate,
            selected: RefCell::new(None),
        });
        unsafe { msg_send![super(object), init] }
    }
}
thread_local! {
    // SDK removeObserver is not proof of quiescence. Permanent, bounded,
    // never-reused guards also survive main-thread TLS teardown. Completed
    // guards retain no selected filter; only the tiny closed request remains.
    static GUARDS:RefCell<Vec<ManuallyDrop<Retained<Observer>>>>=const{RefCell::new(Vec::new())};
}
struct Session {
    picker: Retained<SCContentSharingPicker>,
    observer: Retained<Observer>,
    previous: Retained<SCContentSharingPickerConfiguration>,
    installed: Retained<SCContentSharingPickerConfiguration>,
    registered: bool,
    configured: bool,
    activated: bool,
    pending: Pending<()>,
    _main: PhantomData<Rc<()>>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.pending.gate.close();
        // Close admission first. Queued filters now release on main without
        // entering a later request. Never treat observer removal as a join.
        unsafe {
            if self.registered {
                self.picker.removeObserver(&self.observer);
            }
            if self.activated {
                self.picker.setActive(Bool::NO);
            }
            if self.configured {
                let current = self.picker.defaultConfiguration();
                // Leave a foreign configuration change intact. The singleton
                // copies on set, so compare our held installed getter object.
                if ptr::eq(&*current, &*self.installed) {
                    self.picker.setDefaultConfiguration(&self.previous);
                }
            }
        }
        self.observer.ivars().selected.borrow_mut().take();
        // Pending releases the process admission only after SDK retirement.
    }
}
pub(crate) struct Picker(Option<Session>);
fn registry() -> &'static Arc<Registry> {
    static REGISTRY: OnceLock<Arc<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(|| Arc::new(Registry::default()))
}
pub(crate) struct Selection {
    filter: Retained<SCContentFilter>,
    session: Session,
}
impl Selection {
    pub(crate) fn kind(&self) -> Kind {
        self.session.pending.gate.kind
    }
    /// Borrow on the UI owner only. A future stream must retain this entire
    /// selection lease through actual stream stop/removal/drain, not copy IDs.
    pub(crate) fn filter(&self) -> &SCContentFilter {
        &self.filter
    }
}
impl Picker {
    pub(crate) fn retirement() -> Retirement {
        registry().retirement()
    }
    /// Private explicit action; never called by normal UI, startup or resume.
    pub(crate) fn present(kind: Kind, _main: MainThreadMarker) -> Result<Self> {
        autoreleasepool(|_| Self::present_on_main(kind))
    }
    fn present_on_main(kind: Kind) -> Result<Self> {
        let major = version()?;
        if major < 14 {
            return Err(Error::Unavailable);
        }
        framework()?;
        let class = AnyClass::get(c"SCContentSharingPicker").ok_or(Error::Unavailable)?;
        let config_class =
            AnyClass::get(c"SCContentSharingPickerConfiguration").ok_or(Error::Unavailable)?;
        let filter_class = AnyClass::get(c"SCContentFilter").ok_or(Error::Unavailable)?;
        let protocol = AnyProtocol::get(c"SCContentSharingPickerObserver").is_some();
        let shared: Bool =
            unsafe { msg_send![class, respondsToSelector: Sel::register(c"sharedPicker")] };
        if !shared.as_bool() {
            return Err(Error::Unavailable);
        }
        let picker: Retained<SCContentSharingPicker> = unsafe { msg_send![class, sharedPicker] };
        let configuration: Retained<SCContentSharingPickerConfiguration> =
            unsafe { msg_send![config_class, new] };
        let selectors = [
            c"isActive",
            c"setActive:",
            c"defaultConfiguration",
            c"setDefaultConfiguration:",
            c"addObserver:",
            c"removeObserver:",
            c"presentPickerUsingContentStyle:",
        ]
        .into_iter()
        .all(|name| responds(&picker, name))
            && [
                c"setAllowedPickerModes:",
                c"allowedPickerModes",
                c"setAllowsChangingSelectedContent:",
                c"allowsChangingSelectedContent",
            ]
            .into_iter()
            .all(|name| responds(&configuration, name))
            && unsafe {
                let supports: Bool =
                    msg_send![filter_class, instancesRespondToSelector: Sel::register(c"style")];
                supports.as_bool()
            };
        let pending = registry().begin(
            Availability {
                major,
                framework: true,
                classes: true,
                protocol,
                selectors,
                main_thread: MainThreadMarker::new().is_some(),
            },
            kind,
            ptr::from_ref(&*picker) as usize,
            unsafe { picker.isActive().as_bool() },
        )?;
        let observer = Observer::new(pending.gate.clone());
        GUARDS.with(|guards| {
            let mut guards = guards.borrow_mut();
            if guards.len() >= MAX_GUARDS {
                return Err(Error::Limit);
            }
            guards.push(ManuallyDrop::new(observer.clone()));
            Ok(())
        })?;
        let previous = unsafe { picker.defaultConfiguration() };
        // Copy the application's existing defaults so exclusions survive.
        let configuration: Retained<SCContentSharingPickerConfiguration> =
            unsafe { msg_send![&previous, copy] };
        unsafe {
            configuration.setAllowedPickerModes(mode(kind));
            configuration.setAllowsChangingSelectedContent(Bool::NO);
        }
        if unsafe { configuration.allowedPickerModes() } != mode(kind)
            || unsafe { configuration.allowsChangingSelectedContent().as_bool() }
        {
            return Err(Error::Changed);
        }
        let mut session = Session {
            picker,
            observer,
            previous,
            installed: configuration.clone(),
            registered: false,
            configured: false,
            activated: false,
            pending,
            _main: PhantomData,
        };
        unsafe {
            session.picker.setDefaultConfiguration(&configuration);
            session.configured = true;
            session.installed = session.picker.defaultConfiguration();
            session.registered = true;
            session.picker.addObserver(&session.observer);
            session.activated = true;
            session.picker.setActive(Bool::YES);
            session.picker.presentPickerUsingContentStyle(style(kind));
        }
        Ok(Self(Some(session)))
    }
    pub(crate) fn take(&mut self) -> Result<Option<Selection>> {
        let session = self.0.as_ref().ok_or(Error::State)?;
        if session.pending.gate.take()?.is_none() {
            return Ok(None);
        }
        let filter = session
            .observer
            .ivars()
            .selected
            .borrow_mut()
            .take()
            .ok_or(Error::Changed)?;
        // Keep the active picker/observer and process lease with the selected
        // filter. Deactivating the picker must not precede future stream use.
        Ok(Some(Selection {
            filter,
            session: self.0.take().unwrap(),
        }))
    }
    pub(crate) fn close(&mut self) {
        self.0.take();
    }
}
