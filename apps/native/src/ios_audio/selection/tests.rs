use super::*;
use crate::{devices::Device, source_choices};

#[derive(Default)]
struct Driver {
    calls: RefCell<Vec<String>>,
    selection: Selection,
    pending: Cell<bool>,
    hook: RefCell<Option<Box<dyn Fn()>>>,
}
impl Owner for Driver {
    fn choose(&self, selection: &Selection, uid: String, label: String) -> Result<(), String> {
        assert!(selection.try_lock().is_ok(), "choose under selection mutex");
        assert!(!self.pending.get(), "pending owner replaced");
        self.calls.borrow_mut().push(format!("choose:{uid}"));
        selection.lock().unwrap().add(Kind::Input, uid, label)?;
        let hook = self.hook.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }
        Ok(())
    }
    fn revoke(&self) {
        assert!(
            self.selection.try_lock().is_ok(),
            "revoke under selection mutex"
        );
        self.calls.borrow_mut().push("revoke".into());
    }
    fn retire(&self) -> Result<(), String> {
        assert!(
            self.selection.try_lock().is_ok(),
            "retire under selection mutex"
        );
        self.calls.borrow_mut().push("retire".into());
        if self.pending.get() {
            Err("original native owner still pending".into())
        } else {
            Ok(())
        }
    }
}
fn list(ids: &[&str]) -> Inventory {
    Inventory {
        devices: ids
            .iter()
            .map(|id| Device {
                id: (*id).into(),
                label: "Same visible name".into(),
                kind: Kind::Input,
                is_default: false,
                audio_format: None,
                issue: None,
            })
            .collect(),
        issues: vec![],
    }
}
fn setup() -> (Rc<Choices>, Rc<Driver>, Lifecycle) {
    let driver = Rc::new(Driver::default());
    let lifecycle = Lifecycle::default();
    let choices = Choices::new(driver.selection.clone(), driver.clone(), lifecycle.clone());
    (choices, driver, lifecycle)
}
#[test]
fn binding_and_unqueried_indices_never_select_or_create_an_owner() {
    let (choices, driver, _) = setup();
    for i in [-1, 0, 1, i32::MAX] {
        assert!(choices.choose(i).is_err());
    }
    assert!(!choices.current());
    assert!(driver.calls.borrow().is_empty());
    assert_eq!(driver.selection.lock().unwrap().len(), 0);
}
#[test]
fn exact_active_list_order_and_labels_choose_one_id_without_default_or_replacement() {
    let (choices, driver, life) = setup();
    choices.publish(
        &list(&["private-a", "private-b"]),
        life.interruption_count(),
    );
    assert!(choices.current());
    choices.choose(1).unwrap();
    assert_eq!(&*driver.calls.borrow(), &["retire", "choose:private-b"]);
    assert!(driver.selection.lock().unwrap().rows()[0].contains("Same visible name"));
    assert!(!driver.selection.lock().unwrap().rows()[0].contains("private-b"));
    assert!(choices.choose(0).is_err());
    assert_eq!(driver.calls.borrow().len(), 2);
}
#[test]
fn malformed_ambiguous_empty_or_oversized_lists_do_not_leave_old_admission() {
    let (choices, driver, life) = setup();
    for ids in [
        vec![""],
        vec!["bad\0id"],
        vec!["same", "same"],
        vec![],
        vec!["x"; MAX_PER_KIND + 1],
        vec!["x"; 1],
    ] {
        choices.publish(&list(&["valid"]), life.interruption_count());
        let long = "😀".repeat(MAX_TEXT);
        let invalid = if ids == vec!["x"] {
            list(&[&long])
        } else {
            list(&ids)
        };
        choices.publish(&invalid, life.interruption_count());
        assert!(!choices.current());
        assert!(choices.choose(0).is_err());
    }
    assert!(driver.calls.borrow().is_empty());
}
#[test]
fn short_suspend_resume_invalidates_list_and_only_a_fresh_probe_can_reauthorize() {
    let (choices, driver, life) = setup();
    let old = life.interruption_count();
    choices.publish(&list(&["same"]), old);
    life.suspend();
    life.resume();
    assert!(choices.stale());
    assert!(!choices.current());
    assert!(choices.choose(0).is_err());
    choices.publish(&list(&["same"]), old);
    assert!(!choices.current());
    choices.publish(&list(&["same"]), life.interruption_count());
    choices.choose(0).unwrap();
    assert_eq!(&*driver.calls.borrow(), &["retire", "choose:same"]);
}
#[test]
fn actual_room_lock_blocks_clear_replace_remove_and_choice_even_with_stale_ui_flags() {
    let (choices, driver, life) = setup();
    choices.publish(&list(&["a", "b"]), life.interruption_count());
    choices.choose(0).unwrap();
    let (_, room) = source_choices::freeze(driver.selection.clone()).unwrap();
    let before = driver.calls.borrow().len();
    assert!(choices.reset().is_err());
    assert!(choices.replace(0, 1).is_err());
    assert!(choices.remove(0).is_err());
    assert!(choices.choose(1).is_err());
    assert_eq!(driver.calls.borrow().len(), before);
    drop(room);
    choices.remove(0).unwrap();
    assert_eq!(&driver.calls.borrow()[before..], &["revoke", "retire"]);
}
#[test]
fn replacement_validates_both_indices_before_revoking_then_retires_before_new_choice() {
    let (choices, driver, life) = setup();
    choices.publish(&list(&["a", "b"]), life.interruption_count());
    choices.choose(0).unwrap();
    for (source, device) in [(-1, 0), (1, 0), (0, -1), (0, 2)] {
        assert!(choices.replace(source, device).is_err());
    }
    assert_eq!(driver.calls.borrow().len(), 2);
    choices.replace(0, 1).unwrap();
    assert_eq!(
        &*driver.calls.borrow(),
        &["retire", "choose:a", "revoke", "retire", "choose:b"]
    );
    assert_eq!(driver.selection.lock().unwrap().len(), 1);
}
#[test]
fn pending_retirement_retains_original_owner_and_prevents_new_install_until_explicit_retry() {
    let (choices, driver, life) = setup();
    choices.publish(&list(&["a", "b"]), life.interruption_count());
    choices.choose(0).unwrap();
    driver.pending.set(true);
    assert!(choices.replace(0, 1).unwrap_err().contains("pending"));
    assert_eq!(
        &*driver.calls.borrow(),
        &["retire", "choose:a", "revoke", "retire"]
    );
    assert_eq!(driver.selection.lock().unwrap().len(), 0);
    driver.pending.set(false);
    assert_eq!(driver.calls.borrow().len(), 4, "no automatic retry");
    choices.reset().unwrap();
    assert!(!choices.current());
    assert!(choices.choose(1).is_err());
    choices.publish(&list(&["b"]), life.interruption_count());
    choices.choose(0).unwrap();
}
#[test]
fn reentrant_install_is_rejected_and_lifecycle_loss_after_insertion_revokes_it() {
    let (choices, driver, life) = setup();
    choices.publish(&list(&["a"]), life.interruption_count());
    let weak = Rc::downgrade(&choices);
    *driver.hook.borrow_mut() = Some(Box::new(move || {
        assert!(weak.upgrade().unwrap().choose(0).is_err());
        life.suspend();
        life.resume();
    }));
    assert!(choices.choose(0).is_err());
    assert_eq!(
        &*driver.calls.borrow(),
        &["retire", "choose:a", "revoke", "retire"]
    );
    assert!(!choices.current());
    assert_eq!(driver.selection.lock().unwrap().len(), 0);
}
#[test]
fn permission_revocation_cancels_locked_owner_without_native_teardown_or_permanent_close() {
    let (choices, driver, life) = setup();
    choices.publish(&list(&["a"]), life.interruption_count());
    choices.choose(0).unwrap();
    let (_, room) = source_choices::freeze(driver.selection.clone()).unwrap();
    choices.invalidate();
    assert_eq!(&*driver.calls.borrow(), &["retire", "choose:a", "revoke"]);
    assert!(!choices.current());
    assert!(driver.selection.lock().unwrap().locked());
    drop(room);
    choices.reset().unwrap();
    choices.publish(&list(&["a"]), life.interruption_count());
    choices.choose(0).unwrap();
    assert!(choices.current());
}
#[test]
fn shutdown_during_install_revokes_and_never_allows_a_later_choice_or_publication() {
    let (choices, driver, life) = setup();
    choices.publish(&list(&["a"]), life.interruption_count());
    let weak = Rc::downgrade(&choices);
    *driver.hook.borrow_mut() = Some(Box::new(move || weak.upgrade().unwrap().shutdown()));
    assert!(choices.choose(0).is_err());
    assert_eq!(driver.selection.lock().unwrap().len(), 0);
    let before = driver.calls.borrow().len();
    choices.publish(&list(&["a"]), life.interruption_count());
    assert!(choices.choose(0).is_err());
    assert!(choices.reset().is_err());
    assert_eq!(driver.calls.borrow().len(), before);
}
