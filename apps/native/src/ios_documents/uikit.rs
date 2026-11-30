//! Main-thread-only UIKit copy picker. External result URLs are never opened,
//! persisted, converted to paths or reused as archive/export destinations.
use super::{Completion, Outcome, Presenter};
use block2::RcBlock;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::{
    UIDocumentPickerDelegate, UIDocumentPickerViewController, UISceneActivationState, UIView,
    UIViewController, UIWindow, UIWindowScene,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::{Rc, Weak},
};

struct Slot {
    id: u64,
    picker: Retained<OwnedPicker>,
    _window: Retained<UIWindow>,
    _scene: Retained<UIWindowScene>,
    _handle: slint::WindowHandle,
    done: Completion,
    reported: Option<Outcome>,
    dismissed: bool,
}
struct Bridge {
    next: Cell<u64>,
    active: RefCell<Option<Slot>>,
}
struct Picker(Rc<Bridge>);
struct Ivars {
    bridge: Weak<Bridge>,
    id: u64,
}

// UIDocumentPickerViewController's normal initialization, loading and delegate
// remain in UIKit. The subclass only observes its own completed disappearance.
define_class!(
    #[unsafe(super = UIDocumentPickerViewController)]
    #[thread_kind = MainThreadOnly]
    #[name = "LocalTakeDocumentCopyPicker"]
    #[ivars = Ivars]
    struct OwnedPicker;
    unsafe impl NSObjectProtocol for OwnedPicker {}
    impl OwnedPicker {
        #[unsafe(method(viewDidDisappear:))]
        fn did_disappear(&self, animated: bool) {
            unsafe { let _: () = msg_send![super(self), viewDidDisappear:animated]; }
            // Being covered or backgrounded is not a completed dismissal.
            if self.presentingViewController().is_none() || self.isBeingDismissed() {
                if let Some(bridge) = self.ivars().bridge.upgrade() { bridge.disappeared(self.ivars().id); }
            }
        }
    }
    unsafe impl UIDocumentPickerDelegate for OwnedPicker {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn picked(&self, picker: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            // Exactly one input document; do not access even a returned URL.
            let outcome = if urls.count() == 1 { Outcome::Copied } else { Outcome::Failed };
            self.report(picker, outcome);
        }
        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled(&self, picker: &UIDocumentPickerViewController) { self.report(picker, Outcome::Cancelled); }
    }
);

impl OwnedPicker {
    fn new(
        main: MainThreadMarker,
        bridge: &Rc<Bridge>,
        id: u64,
        urls: &NSArray<NSURL>,
    ) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(Ivars {
            bridge: Rc::downgrade(bridge),
            id,
        });
        // Use the designated export initializer, always copying the source.
        unsafe { msg_send![super(this), initForExportingURLs:urls, asCopy:true] }
    }
    fn report(&self, picker: &UIDocumentPickerViewController, outcome: Outcome) {
        if let Some(bridge) = self.ivars().bridge.upgrade() {
            let exact = bridge.active.borrow().as_ref().is_some_and(|s| {
                let owned: &UIDocumentPickerViewController = &s.picker;
                s.id == self.ivars().id && std::ptr::eq(owned, picker)
            });
            if exact {
                bridge.dismiss(self.ivars().id, outcome);
            }
        }
    }
}
impl Bridge {
    fn retire(&self, id: u64) {
        let slot = {
            let mut active = self.active.borrow_mut();
            if active
                .as_ref()
                .is_none_or(|s| s.id != id || !s.dismissed || s.reported.is_none())
            {
                return;
            }
            active.take().unwrap()
        };
        // No RefCell borrow across UIKit calls, callbacks or native releases.
        slot.picker.setDelegate(None);
        (slot.done)(slot.reported.unwrap());
    }
    fn disappeared(&self, id: u64) {
        {
            let mut active = self.active.borrow_mut();
            let Some(slot) = active.as_mut().filter(|s| s.id == id) else {
                return;
            };
            slot.dismissed = true;
        }
        // A disappearance alone is not evidence of copy completion. Keep the
        // real source file until a delegate result/cancel AND dismissal exist.
        self.retire(id);
    }
    fn dismiss(self: &Rc<Self>, id: u64, outcome: Outcome) {
        let picker = {
            let mut active = self.active.borrow_mut();
            let Some(slot) = active
                .as_mut()
                .filter(|s| s.id == id && s.reported.is_none())
            else {
                return;
            };
            slot.reported = Some(outcome);
            slot.picker.clone()
        };
        if picker.presentingViewController().is_none() && !picker.isBeingPresented() {
            self.disappeared(id);
            return;
        }
        let weak = Rc::downgrade(self);
        let finished = RcBlock::new(move || {
            if let Some(bridge) = weak.upgrade() {
                bridge.disappeared(id);
            }
        });
        // Only this owned picker is dismissed. The view disappearance override
        // also covers UIKit's own dismissal racing this completion block.
        picker.dismissViewControllerAnimated_completion(false, Some(&finished));
    }
}

pub(super) fn picker() -> Rc<dyn Presenter> {
    Rc::new(Picker(Rc::new(Bridge {
        next: Cell::new(0),
        active: RefCell::default(),
    })))
}
impl Presenter for Picker {
    fn present(&self, window: &slint::Window, path: &Path, done: Completion) -> Result<(), ()> {
        let main = MainThreadMarker::new().ok_or(())?;
        if self.0.active.borrow().is_some() {
            return Err(());
        }
        autoreleasepool(|_| {
            let handle = window.window_handle();
            let raw = handle.window_handle().map_err(|_| ())?;
            let RawWindowHandle::UiKit(raw) = raw.as_raw() else {
                return Err(());
            };
            // Slint's persistent handle owns this exact rendering view.
            let view = unsafe { raw.ui_view.cast::<UIView>().as_ref() }.retain();
            let native = view.window().ok_or(())?;
            let scene = native.windowScene().ok_or(())?;
            if scene.activationState() != UISceneActivationState::ForegroundActive {
                return Err(());
            }
            let parent = native.rootViewController().ok_or(())?;
            if parent.presentedViewController().is_some()
                || parent.isBeingPresented()
                || parent.isBeingDismissed()
            {
                return Err(());
            }
            let id = self.0.next.get().checked_add(1).ok_or(())?;
            self.0.next.set(id);
            let url = NSURL::fileURLWithPath_isDirectory(
                &NSString::from_str(path.to_str().ok_or(())?),
                false,
            );
            let urls = NSArray::from_retained_slice(&[url]);
            let picker = OwnedPicker::new(main, &self.0, id, &urls);
            picker.setDelegate(Some(ProtocolObject::from_ref(&*picker)));
            picker.setAllowsMultipleSelection(false);
            // Keep UIKit's explicit Cancel; a swipe must not evade its result.
            picker.setModalInPresentation(true);
            *self.0.active.borrow_mut() = Some(Slot {
                id,
                picker: picker.clone(),
                _window: native,
                _scene: scene,
                _handle: handle,
                done,
                reported: None,
                dismissed: false,
            });
            parent.presentViewController_animated_completion(&picker, false, None);
            let exact = parent.presentedViewController().is_some_and(|presented| {
                let owned: &UIViewController = &picker;
                std::ptr::eq(owned, presented.as_ref())
            });
            if !exact {
                self.0.dismiss(id, Outcome::Failed);
            }
            Ok(())
        })
    }
    fn cancel(&self) {
        let id = self.0.active.borrow().as_ref().map(|s| s.id);
        if let Some(id) = id {
            self.0.dismiss(id, Outcome::Cancelled);
        }
    }
}
