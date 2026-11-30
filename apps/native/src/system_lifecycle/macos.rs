use super::{
    Lifecycle,
    notification_signal::{Callback, Notifications, PowerEvent},
};
use block2::RcBlock;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSObjectProtocol,
};
use std::ptr::NonNull;

type PowerBlock = RcBlock<dyn Fn(NonNull<NSNotification>)>;
type Observer = Retained<ProtocolObject<dyn NSObjectProtocol>>;

pub(super) struct Registration {
    notifications: Notifications,
    workspace: Retained<NSWorkspace>,
    center: Retained<NSNotificationCenter>,
    // At most two registrations; constructing Self before adding either entry
    // gives a partial registration the same cleanup path on Rust unwind.
    observers: Vec<(Observer, &'static NSNotificationName)>,
    blocks: [PowerBlock; 2],
    _main_thread: MainThreadMarker,
}

fn block(callback: Callback, event: PowerEvent) -> PowerBlock {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Callback>();
    // Only owned Send+Sync Rust state and a Copy enum enter the copied block.
    // The notification is borrowed by Cocoa for this call and never read/stored.
    RcBlock::new(move |_notification: NonNull<NSNotification>| callback.publish(event))
}

impl Registration {
    pub(super) fn start(signal: Lifecycle) -> Result<Self, String> {
        let main_thread = MainThreadMarker::new()
            .ok_or("macOS-Systemüberwachung muss auf dem Hauptthread starten.")?;
        autoreleasepool(|_| {
            let workspace = NSWorkspace::sharedWorkspace();
            let center = workspace.notificationCenter();
            let notifications = Notifications::new(signal);
            let blocks = [
                block(notifications.callback(), PowerEvent::Sleep),
                block(notifications.callback(), PowerEvent::Wake),
            ];
            let mut registration = Self {
                notifications,
                workspace,
                center,
                observers: Vec::with_capacity(2),
                blocks,
                _main_thread: main_thread,
            };
            // SAFETY: Public AppKit notification-name constants. We retain the
            // shared workspace sender, its actual center, blocks and tokens.
            // nil queue runs synchronously on the posting thread; the sendable
            // block only publishes Lifecycle state. It never touches AppKit/UI.
            for (index, name) in unsafe {
                [
                    NSWorkspaceWillSleepNotification,
                    NSWorkspaceDidWakeNotification,
                ]
            }
            .into_iter()
            .enumerate()
            {
                let observer = unsafe {
                    registration
                        .center
                        .addObserverForName_object_queue_usingBlock(
                            Some(name),
                            Some(&registration.workspace),
                            None,
                            &registration.blocks[index],
                        )
                };
                registration.observers.push((observer, name));
            }
            Ok(registration)
        })
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        // Stop new admission BEFORE removal/release. Do not assume Cocoa removal
        // joins an already entered block: that block retains its own Rust Arc.
        // Monitor is scoped around launch_with, including the session/device
        // joins. No automatic room/source reopen occurs on wake.
        self.notifications.retire();
        autoreleasepool(|_| {
            for (observer, name) in self.observers.drain(..) {
                // SAFETY: Exact token/name/sender used at registration, all
                // retained here; only this registration's entries are removed.
                unsafe {
                    self.center.removeObserver_name_object(
                        observer.as_ref(),
                        Some(name),
                        Some(&self.workspace),
                    );
                }
            }
        });
    }
}
