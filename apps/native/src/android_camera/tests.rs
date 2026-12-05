use super::*;
use crate::{
    StudioWindow,
    android_lifecycle::Event,
    device_ui,
    devices::{Inventory, Kind},
    source_choices::{self, Selection},
    video_worker::macos_camera::tests::InputProbe,
};
use slint::platform::{
    Platform, WindowAdapter,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Barrier, atomic::AtomicUsize},
    time::{Duration, Instant},
};

struct Software;
impl Platform for Software {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}
fn headless(test: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        slint::platform::set_platform(Box::new(Software)).unwrap();
        test();
    })
    .join()
    .unwrap();
}
const SENTINEL: video_source::Error = video_source::Error::Platform("fixture route", 17);
#[derive(Default)]
struct Calls {
    builds: AtomicUsize,
    original: AtomicUsize,
    live: AtomicUsize,
}
fn builder(calls: Arc<Calls>) -> Builder {
    Arc::new(move |id, admission| {
        assert!(id == "android-camera:30" || id == "android-camera:31");
        calls.builds.fetch_add(1, Ordering::AcqRel);
        let (original, live, a, b) = (calls.clone(), calls.clone(), admission.clone(), admission);
        Routes {
            original: Arc::new(move |_, _, _| {
                a.check()?;
                original.original.fetch_add(1, Ordering::AcqRel);
                Err(SENTINEL)
            }),
            live: Arc::new(move |_| {
                b.check()?;
                live.live.fetch_add(1, Ordering::AcqRel);
                Err(SENTINEL)
            }),
            portrait: false,
        }
    })
}
fn inventory() -> Inventory {
    let mut list = Inventory::default();
    for row in ["android-camera:30\t1", "android-camera:31\t0"] {
        list.push(crate::android_cameras::parse(row).unwrap())
            .unwrap();
    }
    list
}
struct UiFixture {
    app: StudioWindow,
    owner: Rc<ui::Ui>,
    devices: Rc<device_ui::DeviceUi>,
    selection: Selection,
    granted: Rc<Cell<bool>>,
    calls: Arc<Calls>,
    life: Lifecycle,
}
fn setup(capable: bool) -> UiFixture {
    let app = StudioWindow::new().unwrap();
    let selection: Selection = Default::default();
    let devices = device_ui::bind_with_selection(&app, selection.clone());
    let granted = Rc::new(Cell::new(true));
    let permission = granted.clone();
    let calls = Arc::new(Calls::default());
    let life = Lifecycle::default();
    let owner = ui::bind_with(
        &app,
        devices.clone(),
        life.clone(),
        selection.clone(),
        capable,
        Rc::new(move || permission.get()),
        builder(calls.clone()),
    );
    UiFixture {
        app,
        owner,
        devices,
        selection,
        granted,
        calls,
        life,
    }
}
impl Drop for UiFixture {
    fn drop(&mut self) {
        self.owner.shutdown();
        self.devices.shutdown();
        self.devices.join();
    }
}
fn live(spec: &Spec) -> video_source::LiveFactory {
    let Spec::Video {
        live_source: Some(route),
        ..
    } = spec
    else {
        panic!("video route")
    };
    route.clone()
}
fn original(
    spec: &Spec,
) -> video_source::Result<(
    video_source::Source,
    tokio::sync::watch::Receiver<video_source::State>,
)> {
    let Spec::Video {
        source, settings, ..
    } = spec
    else {
        panic!("video route")
    };
    let (plan, _, _) = crate::video_source::macos::original_tests::plans(100);
    let settings = settings(localtake_native_core::Quality::P720);
    let input = InputProbe::new(&plan, settings);
    source(plan, settings, input.input())
}

#[test]
fn ordinary_ui_selection_is_inert_until_one_room_and_preserves_separate_live_consent() {
    headless(|| {
        let h = setup(true);
        h.devices.present(&h.app, inventory());
        h.app.invoke_authorize_camera(0);
        assert_eq!(h.app.get_source_error(), "");
        assert_eq!(h.selection.lock().unwrap().len(), 1);
        assert_eq!(h.calls.builds.load(Ordering::Acquire), 0);
        let spec = h.selection.lock().unwrap().specs().remove(0);
        assert_eq!(
            original(&spec).err(),
            Some(video_source::Error::Unavailable)
        );
        assert_eq!(
            live(&spec)(Instant::now()).err(),
            Some(video_source::Error::Unavailable)
        );
        // The explicitly chosen camera is live in the room (Paul, 25.11.).
        assert!(h.selection.lock().unwrap().live_requested());
        let (specs, room) = source_choices::freeze(h.selection.clone()).unwrap();
        assert!(source_choices::freeze(h.selection.clone()).is_none());
        let Spec::Video {
            label, settings, ..
        } = &specs[0]
        else {
            panic!()
        };
        assert_eq!(label, "Kamera 1");
        assert_eq!(
            (
                settings(localtake_native_core::Quality::P720).width,
                settings(localtake_native_core::Quality::P720).height
            ),
            (1280, 720)
        );
        assert_eq!(h.calls.builds.load(Ordering::Acquire), 1);
        assert_eq!(original(&specs[0]).err(), Some(SENTINEL));
        assert_eq!(live(&specs[0])(Instant::now()).err(), Some(SENTINEL));
        assert_eq!(h.calls.original.load(Ordering::Acquire), 1);
        assert_eq!(h.calls.live.load(Ordering::Acquire), 1);
        drop(room);
        assert_eq!(
            original(&specs[0]).err(),
            Some(video_source::Error::Unavailable)
        );
        assert_eq!(
            live(&specs[0])(Instant::now()).err(),
            Some(video_source::Error::Unavailable)
        );
        assert!(source_choices::freeze(h.selection.clone()).is_none());
        assert!(h.selection.lock().unwrap().rows()[0].contains("erneut auswählen"));
    });
}

#[test]
fn current_catalog_permission_supported_api_and_valid_indices_are_required() {
    headless(|| {
        let h = setup(true);
        h.app.invoke_authorize_camera(0);
        assert_eq!(h.selection.lock().unwrap().len(), 0);
        h.devices.present(&h.app, inventory());
        for index in [-1, 2, i32::MAX] {
            h.app.invoke_authorize_camera(index);
        }
        h.granted.set(false);
        h.app.invoke_authorize_camera(0);
        assert_eq!(h.selection.lock().unwrap().len(), 0);
        h.granted.set(true);
        let mut invalid = inventory();
        invalid.devices[0].id = "label-or-foreign-selector".into();
        h.devices.present(&h.app, invalid);
        h.app.invoke_authorize_camera(0);
        assert_eq!(h.selection.lock().unwrap().len(), 0);
        assert_eq!(h.calls.builds.load(Ordering::Acquire), 0);
        let old = setup(false);
        old.devices.present(&old.app, inventory());
        old.app.invoke_authorize_camera(0);
        assert!(!old.app.get_camera_selection_supported());
        assert!(old.app.get_source_error().contains("Android 13"));
        assert_eq!(old.selection.lock().unwrap().len(), 0);
    });
}

#[test]
fn pending_or_busy_ui_never_selects_or_opens_a_device() {
    headless(|| {
        let h = setup(true);
        h.devices.present(&h.app, inventory());
        for setter in [
            StudioWindow::set_busy,
            StudioWindow::set_source_choice_locked,
            StudioWindow::set_devices_busy,
            StudioWindow::set_screen_handover_pending,
            StudioWindow::set_camera_permission_pending,
            StudioWindow::set_microphone_permission_pending,
        ] {
            setter(&h.app, true);
            h.app.invoke_authorize_camera(0);
            setter(&h.app, false);
            assert_eq!(h.selection.lock().unwrap().len(), 0);
        }
        assert_eq!(h.calls.builds.load(Ordering::Acquire), 0);
    });
}

#[test]
fn refreshed_catalog_revokes_both_old_routes_even_when_the_id_is_unchanged() {
    headless(|| {
        let h = setup(true);
        h.devices.present(&h.app, inventory());
        h.app.invoke_authorize_camera(0);
        h.selection.lock().unwrap().choose_live(true).unwrap();
        let (specs, room) = source_choices::freeze(h.selection.clone()).unwrap();
        h.devices.present(&h.app, inventory());
        assert_eq!(
            live(&specs[0])(Instant::now()).err(),
            Some(video_source::Error::Unavailable)
        );
        assert_eq!(
            original(&specs[0]).err(),
            Some(video_source::Error::Unavailable)
        );
        drop(room);
        assert!(source_choices::freeze(h.selection.clone()).is_none());
        h.app.invoke_replace_camera(0, 0);
        // A replacement keeps the existing live choice.
        assert!(h.selection.lock().unwrap().live_requested());
        let (new, room) = source_choices::freeze(h.selection.clone()).unwrap();
        assert_eq!(live(&new[0])(Instant::now()).err(), Some(SENTINEL));
        assert_eq!(
            live(&specs[0])(Instant::now()).err(),
            Some(video_source::Error::Unavailable)
        );
        drop(room);
    });
}

#[test]
fn permission_refresh_brief_suspend_and_owner_close_cannot_revive_room_authority() {
    headless(|| {
        for reason in 0..7 {
            let h = setup(true);
            h.devices.present(&h.app, inventory());
            h.app.invoke_authorize_camera(0);
            let (specs, room) = source_choices::freeze(h.selection.clone()).unwrap();
            match reason {
                0 => {
                    h.granted.set(false);
                    ui::permission_changed(false);
                    h.granted.set(true);
                    ui::permission_changed(true);
                }
                1 => {
                    h.life.suspend();
                    h.life.resume();
                }
                2 => ui::lifecycle(Event::Pause),
                3 => ui::lifecycle(Event::TerminateWindow),
                4 => ui::lifecycle(Event::Destroy),
                5 => h.owner.shutdown(),
                _ => h.devices.shutdown(),
            }
            ui::lifecycle(Event::Resume);
            assert_eq!(
                live(&specs[0])(Instant::now()).err(),
                Some(video_source::Error::Unavailable)
            );
            assert_eq!(
                original(&specs[0]).err(),
                Some(video_source::Error::Unavailable)
            );
            assert_eq!(h.calls.original.load(Ordering::Acquire), 0);
            assert_eq!(h.calls.live.load(Ordering::Acquire), 0);
            assert!(!h.selection.lock().unwrap().has_camera());
            // The OS/UI callbacks still own a visible window. DeviceUi-only
            // teardown revokes authority without repainting a closing window.
            if matches!(reason, 0 | 2..=5) {
                assert!(!h.app.get_live_can_request());
            }
            drop(room);
            assert!(source_choices::freeze(h.selection.clone()).is_none());
        }
    });
}

/// TASK-0261 (27.11.): a lobby camera revoked by a brief pause came back as a
/// greyed-out entry and the room then had no camera. In the lobby it is now
/// chosen again through the ordinary path; without permission it stays revoked.
#[test]
fn lobby_choice_revoked_by_a_pause_is_chosen_again_on_resume() {
    headless(|| {
        for granted in [true, false] {
            let h = setup(true);
            h.devices.present(&h.app, inventory());
            h.app.invoke_authorize_camera(0);
            assert!(h.selection.lock().unwrap().has_camera());
            h.life.suspend();
            ui::lifecycle(Event::Pause);
            assert!(!h.selection.lock().unwrap().has_camera());
            h.granted.set(granted);
            h.life.resume();
            ui::lifecycle(Event::Resume);
            let choices = h.selection.lock().unwrap();
            assert_eq!(choices.len(), 1);
            assert_eq!(choices.has_camera(), granted);
            drop(choices);
            if granted {
                let (specs, room) = source_choices::freeze(h.selection.clone()).unwrap();
                assert_eq!(live(&specs[0])(Instant::now()).err(), Some(SENTINEL));
                drop(room);
            }
        }
    });
}

#[test]
fn replacement_is_exact_slot_only_and_neither_generic_factory_nor_locked_ui_bypasses_it() {
    headless(|| {
        let h = setup(true);
        h.devices.present(&h.app, inventory());
        h.app.invoke_authorize_camera(0);
        h.app.invoke_authorize_camera(1);
        assert_eq!(h.selection.lock().unwrap().len(), 1);
        h.app.invoke_replace_camera(-1, 1);
        h.app.invoke_replace_camera(99, 1);
        assert_eq!(h.selection.lock().unwrap().len(), 1);
        assert!(
            h.selection
                .lock()
                .unwrap()
                .add(Kind::Camera, "foreign".into(), "other".into())
                .is_err()
        );
        assert!(
            h.selection
                .lock()
                .unwrap()
                .replace(0, Kind::Camera, "foreign".into(), "other".into())
                .is_err()
        );
        let (initial, room) = source_choices::freeze(h.selection.clone()).unwrap();
        let changes = room.source_updates();
        h.app.set_source_choice_locked(true);
        h.app.set_recording_phase(1);
        h.app.invoke_replace_camera(0, 1);
        assert!(!changes.has_changed().unwrap());
        assert_eq!(h.calls.builds.load(Ordering::Acquire), 1);
        #[cfg(any(windows, target_os = "macos", target_os = "android"))]
        {
            h.app.set_recording_phase(2);
            h.app.invoke_replace_camera(0, 1);
            assert_eq!(h.app.get_source_error(), "");
            assert!(changes.has_changed().unwrap());
            assert_eq!(changes.borrow()[0].label(), initial[0].label());
            assert_eq!(h.calls.builds.load(Ordering::Acquire), 2);
            assert_eq!(live(&initial[0])(Instant::now()).err(), Some(video_source::Error::Unavailable));
            assert_eq!(h.calls.live.load(Ordering::Acquire), 0);
        }
        drop(room);
        h.app.set_recording_phase(0);
        h.app.set_source_choice_locked(false);
        h.app.invoke_replace_camera(0, 1);
        assert_eq!(h.app.get_source_error(), "");
        // A replacement keeps the existing live choice of the first camera.
        assert!(h.selection.lock().unwrap().live_requested());
        assert!(source_choices::freeze(h.selection.clone()).is_some());
    });
}

fn camera(routes: Builder) -> Camera {
    Camera::new(
        "android-camera:30".into(),
        Lifecycle::default(),
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(true)),
        routes,
    )
    .unwrap()
}
#[test]
fn selected_owner_and_room_are_each_required_and_a_choice_can_only_bind_once() {
    let calls = Arc::new(Calls::default());
    let mut choice = camera(builder(calls.clone()));
    let room = choice.bind();
    let route = live(&room.spec());
    let second = choice.bind();
    assert_eq!(
        live(&second.spec())(Instant::now()).err(),
        Some(video_source::Error::Unavailable)
    );
    drop(choice);
    assert_eq!(
        route(Instant::now()).err(),
        Some(video_source::Error::Unavailable)
    );
    assert_eq!(calls.live.load(Ordering::Acquire), 0);
    drop(room);
}

#[test]
fn callback_registration_racing_revocation_never_loses_the_stop_signal() {
    for _ in 0..100 {
        let choice = camera(builder(Arc::new(Calls::default())));
        let admission = choice.admission.clone();
        let barrier = Arc::new(Barrier::new(2));
        let stop = Arc::new(AtomicBool::new(false));
        let (ready, notified) = (barrier.clone(), stop.clone());
        let registering = std::thread::spawn(move || {
            ready.wait();
            admission.watch(Arc::new(move || {
                notified.store(true, Ordering::Release);
            }))
        });
        barrier.wait();
        choice.revoke();
        let _held = registering.join().unwrap();
        assert!(stop.load(Ordering::Acquire));
        assert_eq!(
            choice.admission.check(),
            Err(video_source::Error::Unavailable)
        );
    }
}

#[derive(Default)]
struct ThreadReceipt {
    prepared: AtomicUsize,
    exited: AtomicUsize,
}
fn owned_builder(receipt: Arc<ThreadReceipt>) -> Builder {
    fn run(
        admission: Admission,
        receipt: Arc<ThreadReceipt>,
        control: video_source::Control,
    ) -> video_source::Result<()> {
        struct Exited(Arc<ThreadReceipt>);
        impl Drop for Exited {
            fn drop(&mut self) {
                self.0.exited.fetch_add(1, Ordering::AcqRel);
            }
        }
        let _exited = Exited(receipt.clone());
        let _stop = admission.watch_source(&control);
        admission.check()?;
        assert!(control.prepared());
        receipt.prepared.fetch_add(1, Ordering::AcqRel);
        let start = control.wait_capture();
        admission.check()?;
        assert!(start.is_none(), "this test never sends Start");
        Ok(())
    }
    Arc::new(move |_, admission| {
        let (a, b, r, s) = (
            admission.clone(),
            admission,
            receipt.clone(),
            receipt.clone(),
        );
        Routes {
            original: Arc::new(move |plan, settings, input| {
                let (a, r) = (a.clone(), r.clone());
                video_source::Source::spawn(plan, settings, input, move |control| {
                    run(a, r, control)
                })
            }),
            live: Arc::new(move |origin| {
                let (b, s) = (b.clone(), s.clone());
                video_source::Source::spawn_live(
                    origin,
                    video_source::live_settings(),
                    move |control| run(b, s, control),
                )
            }),
            portrait: false,
        }
    })
}
async fn until(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(4), async {
        while !ready() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn room_revocation_wakes_prepared_original_and_live_threads_before_close_then_actually_joins()
{
    for live_only in [false, true] {
        let receipt = Arc::new(ThreadReceipt::default());
        let mut choice = camera(owned_builder(receipt.clone()));
        let room = choice.bind();
        let spec = room.spec();
        let (mut source, state) = if live_only {
            live(&spec)(Instant::now()).unwrap()
        } else {
            original(&spec).unwrap()
        };
        until(|| receipt.prepared.load(Ordering::Acquire) == 1).await;
        assert_eq!(*state.borrow(), video_source::State::Prepared);
        drop(room);
        // Observed Ended before close: close itself must not mask a missing wake.
        until(|| matches!(*state.borrow(), video_source::State::Ended(_))).await;
        assert_eq!(
            *state.borrow(),
            video_source::State::Ended(Err(video_source::Error::Unavailable))
        );
        assert_eq!(source.close().await, Err(video_source::Error::Unavailable));
        assert_eq!(receipt.exited.load(Ordering::Acquire), 1);
        assert_eq!(source.close().await, Err(video_source::Error::Unavailable));
        assert_eq!(
            live(&spec)(Instant::now()).err(),
            Some(video_source::Error::Unavailable)
        );
    }
}

#[test]
fn permission_and_lifecycle_callbacks_stop_a_prepared_source_without_waiting_for_start() {
    headless(|| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        for permission_loss in [false, true] {
            let h = setup(true);
            let receipt = Arc::new(ThreadReceipt::default());
            // Rebind the ordinary callbacks to a synthetic producer, retaining
            // exactly the same catalog/selection/room and cancellation path.
            let granted = h.granted.clone();
            let owner = ui::bind_with(
                &h.app,
                h.devices.clone(),
                h.life.clone(),
                h.selection.clone(),
                true,
                Rc::new(move || granted.get()),
                owned_builder(receipt.clone()),
            );
            h.devices.present(&h.app, inventory());
            h.app.invoke_authorize_camera(0);
            let (specs, room) = source_choices::freeze(h.selection.clone()).unwrap();
            runtime.block_on(async {
                let (mut source, state) = live(&specs[0])(Instant::now()).unwrap();
                until(|| receipt.prepared.load(Ordering::Acquire) == 1).await;
                if permission_loss {
                    ui::permission_changed(false);
                    ui::permission_changed(true);
                } else {
                    h.life.suspend();
                    ui::lifecycle(Event::Pause);
                    h.life.resume();
                    ui::lifecycle(Event::Resume);
                }
                until(|| matches!(*state.borrow(), video_source::State::Ended(_))).await;
                assert_eq!(source.close().await, Err(video_source::Error::Unavailable));
                assert_eq!(receipt.exited.load(Ordering::Acquire), 1);
            });
            drop(room);
            owner.shutdown();
        }
    });
}

/// TASK-0260 (27.11.): phone cameras (sensor at 90/270 degrees) list only
/// landscape raw sizes, so the room's landscape request never opened. An
/// upright portrait camera now records the room quality with exchanged axes.
#[test]
fn upright_portrait_cameras_record_the_room_quality_with_exchanged_axes() {
    use localtake_native_core::Quality;
    for q in [Quality::P720, Quality::P1080, Quality::P2160] {
        let (l, p) = (quality_settings(q), portrait_quality_settings(q));
        assert_eq!((p.width, p.height), (l.height, l.width));
        assert_eq!((p.rate_num, p.rate_den, p.bitrate), (l.rate_num, l.rate_den, l.bitrate));
        assert!(p.frame_bytes().is_ok());
    }
}
