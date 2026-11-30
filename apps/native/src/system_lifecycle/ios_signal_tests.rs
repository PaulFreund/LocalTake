use super::*;

fn setup() -> (Lifecycle, Scenes, Callback) {
    let signal = Lifecycle::initially_suspended();
    let owner = Scenes::new(signal.clone());
    let callback = owner.callback();
    (signal, owner, callback)
}
#[test]
fn initial_connection_does_not_activate_and_foreign_events_are_ignored() {
    let (signal, _owner, callback) = setup();
    callback.active(Scene(0));
    assert!(signal.is_suspended());
    let scene = callback.connected().unwrap();
    assert!(signal.is_suspended());
    callback.active(Scene(scene.0 + 1));
    assert!(signal.is_suspended());
    callback.active(scene);
    assert!(!signal.is_suspended());
    assert_eq!(signal.interruption_count(), 0);
    callback.inactive(Scene(scene.0 + 1));
    callback.disconnected(Scene(scene.0 + 1));
    assert!(!signal.is_suspended());
}
#[test]
fn quick_deactivate_activate_latches_one_interruption_without_commands() {
    let (signal, _owner, callback) = setup();
    let scene = callback.connected().unwrap();
    callback.active(scene);
    for _ in 0..100 {
        callback.inactive(scene);
    }
    callback.active(scene);
    callback.active(scene);
    assert!(!signal.is_suspended());
    assert_eq!(signal.interruption_count(), 1);
    callback.inactive(scene);
    assert_eq!(signal.interruption_count(), 2);
}
#[test]
fn disconnected_scene_cannot_activate_or_disconnect_its_successor() {
    let (signal, _owner, callback) = setup();
    let old = callback.connected().unwrap();
    callback.active(old);
    callback.disconnected(old);
    let current = callback.connected().unwrap();
    assert_ne!(current, old);
    callback.active(old);
    assert!(signal.is_suspended());
    callback.active(current);
    callback.inactive(old);
    callback.disconnected(old);
    assert!(!signal.is_suspended());
    assert_eq!(signal.interruption_count(), 1);
}
#[test]
fn unexpected_second_scene_fails_closed_instead_of_replacing_current() {
    let (signal, _owner, callback) = setup();
    let scene = callback.connected().unwrap();
    callback.active(scene);
    assert!(callback.connected().is_none());
    assert!(signal.is_suspended());
    callback.active(scene);
    assert!(signal.is_suspended());
}
#[test]
fn retirement_and_old_copied_callbacks_cannot_unlock_either_monitor() {
    let (old_signal, owner, old) = setup();
    let scene = old.connected().unwrap();
    old.active(scene);
    drop(owner);
    let (signal, _owner, current) = setup();
    let fresh = current.connected().unwrap();
    old.active(scene);
    old.disconnected(scene);
    assert!(old_signal.is_suspended());
    assert!(signal.is_suspended());
    current.active(fresh);
    old.inactive(scene);
    assert!(!signal.is_suspended());
}
#[test]
fn copied_callback_racing_retirement_owns_only_its_retired_state() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Callback>();
    let (signal, owner, callback) = setup();
    let scene = callback.connected().unwrap();
    callback.active(scene);
    let (entered, waiting) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        entered.send(()).unwrap();
        released.recv().unwrap();
        callback.active(scene);
        callback.inactive(scene);
        callback.active(scene);
    });
    waiting.recv().unwrap();
    drop(owner);
    release.send(()).unwrap();
    thread.join().unwrap();
    assert!(signal.is_suspended());
    assert_eq!(signal.interruption_count(), 1);
}
#[test]
fn generation_exhaustion_and_poisoned_gate_cannot_admit_work() {
    let (signal, _owner, callback) = setup();
    callback.0.state.lock().unwrap().next = u64::MAX;
    assert!(callback.connected().is_none());
    assert!(signal.is_suspended());
    let (signal, _owner, callback) = setup();
    let scene = callback.connected().unwrap();
    callback.active(scene);
    let faulty = callback.clone();
    assert!(
        std::panic::catch_unwind(move || {
            let _guard = faulty.0.state.lock().unwrap();
            panic!("synthetic poisoned gate");
        })
        .is_err()
    );
    callback.active(scene);
    assert!(signal.is_suspended());
    callback.retire();
    assert!(callback.connected().is_none());
}
#[path = "ios_room_tests.rs"]
mod room_tests;
