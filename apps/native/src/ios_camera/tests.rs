use super::*;
use crate::devices::Device;
use slint::{
    Model,
    platform::{
        EventLoopProxy, Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::sync::{Mutex, OnceLock};
#[path = "automatic_tests.rs"]
mod automatic_tests;
#[path = "original_tests.rs"]
mod original_tests;
#[path = "portrait_tests.rs"]
mod portrait_tests;
#[path = "room_tests.rs"]
mod room_tests;

type Reply = Arc<dyn Fn(bool) + Send + Sync>;
type Event = Box<dyn FnOnce() + Send>;
#[derive(Default)]
struct Queue(Mutex<Vec<Event>>, AtomicBool);
impl Queue {
    fn run(&self) {
        let events = std::mem::take(&mut *self.0.lock().unwrap());
        for event in events {
            event();
        }
    }
}
struct Proxy(Arc<Queue>);
impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
        Ok(())
    }
    fn invoke_from_event_loop(&self, event: Event) -> Result<(), slint::EventLoopError> {
        if !self.0.1.load(Ordering::Acquire) {
            return Err(slint::EventLoopError::EventLoopTerminated);
        }
        self.0.0.lock().unwrap().push(event);
        Ok(())
    }
}
struct Software(Arc<Queue>);
impl Platform for Software {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        // Slint's public global dispatcher is registered once per process.
        // Tests share its bounded serial queue; each window still belongs to
        // its fresh software-only main thread and drains on that exact thread.
        static REGISTERED: AtomicBool = AtomicBool::new(false);
        (!REGISTERED.swap(true, Ordering::AcqRel))
            .then(|| Box::new(Proxy(self.0.clone())) as Box<dyn EventLoopProxy>)
    }
}
fn headless(test: impl FnOnce(Arc<Queue>) + Send + 'static) {
    static MAIN: Mutex<()> = Mutex::new(());
    let _main = MAIN.lock().unwrap_or_else(|e| e.into_inner());
    std::thread::spawn(move || {
        static QUEUE: OnceLock<Arc<Queue>> = OnceLock::new();
        let queue = QUEUE.get_or_init(|| Arc::new(Queue::default())).clone();
        assert!(queue.0.lock().unwrap().is_empty());
        queue.1.store(true, Ordering::Release);
        struct Active(Arc<Queue>);
        impl Drop for Active {
            fn drop(&mut self) {
                self.0.1.store(false, Ordering::Release);
            }
        }
        let _active = Active(queue.clone());
        slint::platform::set_platform(Box::new(Software(queue.clone()))).unwrap();
        test(queue.clone());
        assert!(queue.0.lock().unwrap().is_empty());
    })
    .join()
    .unwrap();
}
struct Fake {
    snapshot: Cell<Snapshot>,
    reads: Cell<usize>,
    queries: Cell<usize>,
    asks: Cell<usize>,
    dropped: Rc<Cell<usize>>,
    reply: RefCell<Option<Reply>>,
    list: RefCell<Inventory>,
    query_hook: RefCell<Option<Box<dyn Fn()>>>,
    snapshot_hook: RefCell<Option<Box<dyn Fn()>>>,
    request_hook: RefCell<Option<Box<dyn Fn()>>>,
    not_started: Cell<bool>,
}
struct Keep(Rc<Cell<usize>>);
impl Drop for Keep {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}
impl Backend for Rc<Fake> {
    type KeepAlive = Keep;
    fn snapshot(&self) -> Snapshot {
        self.reads.set(self.reads.get() + 1);
        let hook = self.snapshot_hook.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }
        self.snapshot.get()
    }
    fn request(&self, reply: impl Fn(bool) + Send + Sync + 'static) -> Result<Keep, NotStarted> {
        self.asks.set(self.asks.get() + 1);
        if self.not_started.get() {
            return Err(NotStarted("synthetic not dispatched"));
        }
        *self.reply.borrow_mut() = Some(Arc::new(reply));
        let hook = self.request_hook.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }
        Ok(Keep(self.dropped.clone()))
    }
    fn inventory(&self) -> Inventory {
        self.queries.set(self.queries.get() + 1);
        let hook = self.query_hook.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }
        std::mem::take(&mut *self.list.borrow_mut())
    }
}
fn granted() -> Snapshot {
    Snapshot {
        authorization: 3,
        bundle: true,
        purpose: true,
    }
}
fn list(ids: &[&str]) -> Inventory {
    Inventory {
        devices: ids
            .iter()
            .enumerate()
            .map(|(i, id)| Device {
                id: (*id).into(),
                label: format!("Kamera {i}"),
                kind: Kind::Camera,
                is_default: false,
                audio_format: None,
                issue: None,
            })
            .collect(),
        issues: vec![],
    }
}
fn setup() -> (
    StudioWindow,
    Rc<Ui<Rc<Fake>>>,
    Rc<Fake>,
    Lifecycle,
    requests::Owner,
) {
    let app = StudioWindow::new().unwrap();
    let life = Lifecycle::default();
    let fake = Rc::new(Fake {
        snapshot: Cell::new(granted()),
        reads: Cell::new(0),
        queries: Cell::new(0),
        asks: Cell::new(0),
        dropped: Rc::new(Cell::new(0)),
        reply: RefCell::default(),
        list: RefCell::new(list(&["private-camera-a", "private-camera-b"])),
        query_hook: RefCell::default(),
        snapshot_hook: RefCell::default(),
        request_hook: RefCell::default(),
        not_started: Cell::new(false),
    });
    let (owner, other) = requests::Owner::test_pair();
    let ui = bind_inner(&app, life.clone(), fake.clone(), owner);
    (app, ui, fake, life, other)
}
#[test]
fn camera_authorization_requires_exact_bundle_purpose_and_video_status() {
    for authorization in [-1, 0, 1, 2, 3, 4, isize::MAX] {
        for bundle in [false, true] {
            for purpose in [false, true] {
                let s = Snapshot {
                    authorization,
                    bundle,
                    purpose,
                };
                assert_eq!(s.requestable(), bundle && purpose && authorization == 0);
                assert_eq!(s.granted(), bundle && purpose && authorization == 3);
            }
        }
    }
}
#[test]
fn binding_is_inert_and_no_ungranted_query_or_unlisted_index_can_choose() {
    headless(|_| {
        let (app, ui, fake, _, _) = setup();
        assert_eq!(fake.reads.get(), 0);
        assert_eq!(fake.asks.get(), 0);
        assert_eq!(fake.queries.get(), 0);
        assert!(!app.get_camera_selection_supported());
        for index in [-1, 0, 1, i32::MAX] {
            assert!(ui.select(index).is_err());
        }
        fake.snapshot.set(Snapshot {
            authorization: 0,
            ..granted()
        });
        app.invoke_query_ios_cameras();
        assert_eq!(fake.queries.get(), 0);
        assert_eq!(fake.asks.get(), 0);
        assert!(app.get_camera_permission_request_visible());
    });
}
#[test]
fn exact_queried_order_selects_inert_choice_and_requery_revokes_old_catalog() {
    headless(|_| {
        let (app, ui, fake, _, _) = setup();
        app.invoke_query_ios_cameras();
        let (old, label) = ui.select(1).unwrap();
        assert!(old.current());
        assert_eq!(label, "Kamera 1");
        for row in app.get_ios_camera_rows().iter() {
            assert!(!row.contains("private-camera"));
        }
        assert_eq!(fake.queries.get(), 1);
        assert_eq!(fake.asks.get(), 0);
        *fake.list.borrow_mut() = list(&["private-camera-b"]);
        app.invoke_query_ios_cameras();
        assert!(!old.current());
        assert!(ui.select(1).is_err());
        let (new, _) = ui.select(0).unwrap();
        assert!(new.current());
        assert!(!old.current());
        assert!(!app.get_camera_selection_supported());
    });
}
#[test]
fn permission_loss_during_query_never_publishes_an_admitted_list() {
    headless(|_| {
        let (app, ui, fake, _, _) = setup();
        let weak = Rc::downgrade(&fake);
        *fake.query_hook.borrow_mut() = Some(Box::new(move || {
            weak.upgrade().unwrap().snapshot.set(Snapshot {
                authorization: 2,
                ..granted()
            })
        }));
        app.invoke_query_ios_cameras();
        assert!(ui.catalog.borrow().is_none());
        assert!(ui.select(0).is_err());
        assert_eq!(app.get_ios_camera_rows().row_count(), 0);
        assert!(!app.get_devices_busy());
    });
}
#[test]
fn fast_scene_cycle_during_query_requires_an_entire_new_query() {
    headless(|_| {
        let (app, ui, fake, life, _) = setup();
        *fake.query_hook.borrow_mut() = Some(Box::new(move || {
            life.suspend();
            life.resume();
        }));
        app.invoke_query_ios_cameras();
        assert!(ui.catalog.borrow().is_none());
        assert!(ui.select(0).is_err());
        *fake.list.borrow_mut() = list(&["private-camera-a"]);
        app.invoke_query_ios_cameras();
        assert!(ui.select(0).unwrap().0.current());
    });
}
#[test]
fn ambiguous_oversized_and_wrong_kind_metadata_never_become_choices() {
    headless(|_| {
        let (app, ui, fake, _, _) = setup();
        let mut cases = vec![
            list(&["x", "x"]),
            list(&[""]),
            list(&["x\0y"]),
            list(&["x\ny"]),
            list(&[&"😀".repeat(2049)]),
        ];
        let mut bad = list(&["x"]);
        bad.devices[0].kind = Kind::Input;
        cases.push(bad);
        let mut bad = list(&["x"]);
        bad.devices[0].label = " \t".into();
        cases.push(bad);
        let mut bad = list(&["x"]);
        bad.devices[0].label = "bad\0name".into();
        cases.push(bad);
        let mut bad = list(&["x"]);
        bad.devices[0].label = "😀".repeat(2049);
        cases.push(bad);
        let ids = (0..=MAX_PER_KIND)
            .map(|i| format!("cam-{i}"))
            .collect::<Vec<_>>();
        cases.push(list(&ids.iter().map(String::as_str).collect::<Vec<_>>()));
        for bad in cases {
            *fake.list.borrow_mut() = bad;
            app.invoke_query_ios_cameras();
            assert!(ui.catalog.borrow().is_none());
            assert!(ui.select(0).is_err());
        }
        assert_eq!(fake.asks.get(), 0);
    });
}
#[test]
fn permission_refresh_revokes_issued_choices_and_regrant_cannot_revive_them() {
    headless(|_| {
        let (app, ui, fake, _, _) = setup();
        app.invoke_query_ios_cameras();
        let (old, _) = ui.select(0).unwrap();
        fake.snapshot.set(Snapshot {
            authorization: 2,
            ..granted()
        });
        app.invoke_refresh_camera_permission();
        assert!(!old.current());
        fake.snapshot.set(granted());
        app.invoke_refresh_camera_permission();
        assert!(ui.select(0).is_err());
        *fake.list.borrow_mut() = list(&["private-camera-a"]);
        app.invoke_query_ios_cameras();
        assert!(ui.select(0).unwrap().0.current());
        assert!(!old.current());
    });
}
#[test]
fn scene_change_shutdown_and_drop_revoke_every_issued_choice() {
    headless(|_| {
        let (app, ui, fake, life, _) = setup();
        app.invoke_query_ios_cameras();
        let (old, _) = ui.select(0).unwrap();
        life.suspend();
        life.resume();
        assert!(!old.current());
        app.invoke_refresh_camera_permission();
        assert!(ui.select(0).is_err());
        *fake.list.borrow_mut() = list(&["private-camera-a"]);
        app.invoke_query_ios_cameras();
        let (new, _) = ui.select(0).unwrap();
        ui.shutdown();
        assert!(!new.current());
        let reads = fake.reads.get();
        app.invoke_refresh_camera_permission();
        app.invoke_query_ios_cameras();
        app.invoke_request_camera_permission();
        assert_eq!(fake.reads.get(), reads);
        let (app, ui, _, _, _) = setup();
        app.invoke_query_ios_cameras();
        let (choice, _) = ui.select(0).unwrap();
        drop(ui);
        assert!(!choice.current());
    });
}
#[test]
fn background_duplicate_permission_boolean_never_substitutes_for_os_status() {
    headless(|queue| {
        let (app, ui, fake, _, _) = setup();
        fake.snapshot.set(Snapshot {
            authorization: 0,
            ..granted()
        });
        app.invoke_refresh_camera_permission();
        app.invoke_request_camera_permission();
        assert_eq!(fake.asks.get(), 1);
        assert!(app.get_camera_permission_pending());
        let reply = fake.reply.borrow().as_ref().unwrap().clone();
        std::thread::spawn(move || {
            reply(true);
            reply(true);
        })
        .join()
        .unwrap();
        assert_eq!(queue.0.lock().unwrap().len(), 1);
        assert!(ui.requests.status().pending);
        fake.snapshot.set(Snapshot {
            authorization: 2,
            ..granted()
        });
        queue.run();
        assert!(!app.get_camera_permission_granted());
        assert!(!app.get_camera_permission_pending());
        assert_eq!(fake.queries.get(), 0);
        ui.shutdown();
        assert_eq!(fake.dropped.get(), 1);
    });
}
#[test]
fn closing_question_retains_shared_microphone_slot_until_actual_old_reply() {
    headless(|queue| {
        let (app, ui, fake, _, microphone) = setup();
        fake.snapshot.set(Snapshot {
            authorization: 0,
            ..granted()
        });
        app.invoke_request_camera_permission();
        let reply = fake.reply.borrow().as_ref().unwrap().clone();
        ui.shutdown();
        let audio = crate::ios_audio::Snapshot {
            bundle: true,
            purpose: true,
            permission: crate::ios_audio::Permission::Undetermined,
        };
        assert!(microphone.begin(audio).is_none());
        let reads = fake.reads.get();
        reply(true);
        assert!(queue.0.lock().unwrap().is_empty());
        assert_eq!(fake.reads.get(), reads);
        let current = microphone.begin(audio).unwrap();
        reply(true);
        assert!(microphone.status().process_busy);
        current.not_started();
    });
}
#[test]
fn busy_or_suspended_ui_rejects_forced_request_query_and_selection_callbacks() {
    headless(|_| {
        let (app, ui, fake, life, _) = setup();
        let flags: [fn(&StudioWindow, bool); 11] = [
            StudioWindow::set_connected,
            StudioWindow::set_busy,
            StudioWindow::set_source_choice_locked,
            StudioWindow::set_devices_busy,
            StudioWindow::set_screen_handover_pending,
            StudioWindow::set_export_running,
            StudioWindow::set_folder_picker_open,
            StudioWindow::set_document_export_active,
            StudioWindow::set_microphone_permission_pending,
            StudioWindow::set_camera_permission_pending,
            |_, _| {},
        ];
        for (i, set) in flags.into_iter().enumerate() {
            if i == 10 {
                life.suspend();
            } else {
                set(&app, true);
            }
            let reads = fake.reads.get();
            app.invoke_request_camera_permission();
            app.invoke_query_ios_cameras();
            assert!(ui.select(0).is_err());
            assert_eq!(fake.reads.get(), reads);
            set(&app, false);
        }
        assert_eq!(fake.asks.get(), 0);
        assert_eq!(fake.queries.get(), 0);
    });
}
#[test]
fn proven_non_dispatch_and_reentrant_shutdown_do_not_release_an_os_owned_question() {
    headless(|_| {
        let (app, ui, fake, _, other) = setup();
        fake.snapshot.set(Snapshot {
            authorization: 0,
            ..granted()
        });
        fake.not_started.set(true);
        app.invoke_request_camera_permission();
        assert!(!ui.requests.status().pending);
        let slot = other.begin_if(true).unwrap();
        slot.not_started();
        fake.not_started.set(false);
        let weak = Rc::downgrade(&ui);
        *fake.request_hook.borrow_mut() =
            Some(Box::new(move || weak.upgrade().unwrap().shutdown()));
        app.invoke_request_camera_permission();
        assert!(ui.requests.status().closed);
        assert_eq!(fake.dropped.get(), 1);
        assert!(other.begin_if(true).is_none());
        fake.reply.borrow().as_ref().unwrap()(true);
        let slot = other.begin_if(true).unwrap();
        slot.not_started();
    });
}
