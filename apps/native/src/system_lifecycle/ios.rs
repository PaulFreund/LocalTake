//! UIKit scene notifications are borrowed only on the main thread. Copied
//! blocks retain a bounded Rust gate and a never-reused registry token, never
//! a UI pointer. Exact retained scenes live solely in main-thread storage.
use super::{
    Lifecycle,
    ios_signal::{Callback, Scene, Scenes},
};
use block2::RcBlock;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSObjectProtocol,
};
use objc2_ui_kit::{
    UISceneDidActivateNotification, UISceneDidDisconnectNotification,
    UISceneDidEnterBackgroundNotification, UISceneWillConnectNotification,
    UISceneWillDeactivateNotification, UIWindowScene, UIWindowSceneSessionRoleApplication,
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ptr::NonNull,
    sync::atomic::{AtomicU64, Ordering},
};

type Block = RcBlock<dyn Fn(NonNull<NSNotification>)>;
type Observer = Retained<ProtocolObject<dyn NSObjectProtocol>>;
struct Slot {
    selected: Option<(Retained<UIWindowScene>, Scene)>,
}
thread_local! {
    static SLOTS: RefCell<BTreeMap<u64, Slot>> = const { RefCell::new(BTreeMap::new()) };
}
#[derive(Clone, Copy)]
enum Event {
    Connect,
    Active,
    Inactive,
    Background,
    Disconnect,
}

pub(super) struct Registration {
    scenes: Scenes,
    token: u64,
    center: Retained<NSNotificationCenter>,
    observers: Vec<(Observer, &'static NSNotificationName)>,
    blocks: Vec<Block>,
    _main_thread: MainThreadMarker,
}

fn notify(callback: &Callback, token: u64, event: Event, notification: NonNull<NSNotification>) {
    if MainThreadMarker::new().is_none() {
        // Refuse an unexpected delivery thread without touching any UIKit or
        // thread-local UI state. Old blocks affect only their own retired gate.
        callback.retire();
        return;
    }
    // All Objective-C reads occur before borrowing the Rust registry. Neither
    // reentrant delivery nor releasing a previous scene can borrow it twice.
    let Some(scene) = unsafe { notification.as_ref() }
        .object()
        .and_then(|object| object.downcast::<UIWindowScene>().ok())
    else {
        return;
    };
    if *scene.session().role() != *unsafe { UIWindowSceneSessionRoleApplication } {
        return;
    }
    let release = SLOTS.with(|slots| {
        let mut slots = slots.borrow_mut();
        let Some(slot) = slots.get_mut(&token) else {
            callback.retire();
            return None;
        };
        let exact = slot.selected.as_ref().is_some_and(|(current, _)| {
            std::ptr::eq::<UIWindowScene>(current.as_ref(), scene.as_ref())
        });
        match event {
            Event::Connect => {
                if exact {
                    return None;
                }
                if let Some(id) = callback.connected() {
                    // A successful bind implies no current scene. Ownership is
                    // moved into this slot; no SDK call happens under its borrow.
                    return slot.selected.replace((scene, id));
                }
            }
            Event::Active if exact => callback.active(slot.selected.as_ref().unwrap().1),
            Event::Inactive | Event::Background if exact => {
                callback.inactive(slot.selected.as_ref().unwrap().1)
            }
            Event::Disconnect if exact => {
                callback.disconnected(slot.selected.as_ref().unwrap().1);
                return slot.selected.take();
            }
            _ => {}
        }
        None
    });
    drop(release); // UIKit release is outside every registry borrow.
}

impl Registration {
    pub(super) fn start(signal: Lifecycle) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let main_thread = MainThreadMarker::new()
            .ok_or("iOS-Systemüberwachung muss auf dem Hauptthread starten.")?;
        let token = NEXT
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_add(1))
            .map_err(|_| "iOS-Systemüberwachung: Kennungen erschöpft.")?
            + 1;
        autoreleasepool(|_| {
            let mut registration = Self {
                scenes: Scenes::new(signal),
                token,
                center: NSNotificationCenter::defaultCenter(),
                observers: Vec::with_capacity(5),
                blocks: Vec::with_capacity(5),
                _main_thread: main_thread,
            };
            SLOTS.with(|slots| {
                assert!(
                    slots
                        .borrow_mut()
                        .insert(token, Slot { selected: None })
                        .is_none()
                )
            });
            let events = unsafe {
                [
                    (UISceneWillConnectNotification, Event::Connect),
                    (UISceneDidActivateNotification, Event::Active),
                    (UISceneWillDeactivateNotification, Event::Inactive),
                    (UISceneDidEnterBackgroundNotification, Event::Background),
                    (UISceneDidDisconnectNotification, Event::Disconnect),
                ]
            };
            for (name, event) in events {
                let callback = registration.scenes.callback();
                fn send_sync<T: Send + Sync>() {}
                send_sync::<Callback>();
                let block =
                    RcBlock::new(move |notification| notify(&callback, token, event, notification));
                // nil queue preserves synchronous UIKit delivery. Unexpected
                // threads fail closed before using an Objective-C object.
                let observer = unsafe {
                    registration
                        .center
                        .addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
                };
                registration.blocks.push(block);
                registration.observers.push((observer, name));
            }
            Ok(registration)
        })
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        self.scenes.retire();
        autoreleasepool(|_| {
            for (observer, name) in self.observers.drain(..) {
                unsafe {
                    self.center
                        .removeObserver_name_object(observer.as_ref(), Some(name), None);
                }
            }
            let release = SLOTS.with(|slots| slots.borrow_mut().remove(&self.token));
            drop(release);
        });
    }
}
