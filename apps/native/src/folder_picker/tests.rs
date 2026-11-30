use super::*;
use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, catch_unwind},
};

#[test]
fn cancel_error_and_selection_release_guard_for_the_next_operation() {
    let picker = FolderPicker::default();
    assert_eq!(picker.select_with(|| Ok(None)).unwrap(), None);
    assert_eq!(
        picker
            .select_with(|| Err("synthetic failure".into()))
            .unwrap_err(),
        "synthetic failure"
    );
    let path = PathBuf::from("synthetic-root");
    for _ in 0..2 {
        assert_eq!(
            picker.select_with(|| Ok(Some(path.clone()))).unwrap(),
            Some(path.clone())
        );
        assert!(!picker.open.get());
    }
}

#[test]
fn nested_modal_callback_cannot_start_another_native_dialog() {
    let picker = FolderPicker::default();
    let starts = Cell::new(0);
    picker
        .select_with(|| {
            starts.set(starts.get() + 1);
            assert!(
                picker
                    .select_with(|| {
                        starts.set(99);
                        Ok(None)
                    })
                    .is_err()
            );
            assert!(picker.open.get());
            Ok(None)
        })
        .unwrap();
    assert_eq!(starts.get(), 1);
    assert!(!picker.open.get());
}

#[test]
fn closing_suppresses_late_selection_and_error_and_prevents_reopening() {
    for success in [false, true] {
        let picker = FolderPicker::default();
        let selected = picker
            .select_with(|| {
                picker.shutdown();
                if success {
                    Ok(Some(PathBuf::from("late-choice")))
                } else {
                    Err("late-error".into())
                }
            })
            .unwrap();
        assert!(selected.is_none());
        assert!(!picker.open.get());
        assert!(
            picker
                .select_with(|| panic!("native dialog after shutdown"))
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn unwind_releases_modal_guard_and_does_not_invent_a_selection() {
    let picker = FolderPicker::default();
    assert!(
        catch_unwind(AssertUnwindSafe(
            || picker.select_with(|| panic!("synthetic native failure"))
        ))
        .is_err()
    );
    assert!(!picker.open.get());
    assert!(picker.select_with(|| Ok(None)).unwrap().is_none());
}

#[test]
fn closed_picker_never_invokes_native_code() {
    let picker = FolderPicker::default();
    picker.shutdown();
    picker.shutdown();
    assert!(
        picker
            .select_with(|| panic!("must not run"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn mac_modal_abort_and_unknown_responses_cannot_select_a_path() {
    assert_eq!(mac_contract::accepted(1).unwrap(), true);
    assert_eq!(mac_contract::accepted(0).unwrap(), false);
    for response in [-1001, -1000, -1, 2, isize::MAX] {
        assert!(mac_contract::accepted(response).is_err());
    }
}

#[test]
fn mac_selected_file_url_requires_bounded_lossless_absolute_path() {
    use mac_contract::{PATH_BYTES, TEXT_UNITS, selected_path};
    let path = "/Users/synthetic/ÄΩ 😀 folder";
    let mut bytes = path.as_bytes().to_vec();
    bytes.resize(PATH_BYTES, 0);
    assert_eq!(selected_path(1, true, true, &bytes).unwrap(), path);
    for (count, file_url, converted) in [
        (0, true, true),
        (2, true, true),
        (1, false, true),
        (1, true, false),
    ] {
        assert!(selected_path(count, file_url, converted, &bytes).is_err());
    }
    for bad in [
        vec![],
        vec![b'a'; PATH_BYTES],
        vec![0; PATH_BYTES + 1],
        b"relative/path\0".to_vec(),
        vec![b'/', 0xff, 0],
        vec![0],
    ] {
        assert!(selected_path(1, true, true, &bad).is_err());
    }
    let mut long = format!("/{}", "😀".repeat(TEXT_UNITS)).into_bytes();
    long.push(0);
    assert!(selected_path(1, true, true, &long).is_err());
    assert!(mac_contract::initial_path(path));
    for bad in ["", "relative", "/a\0b"] {
        assert!(!mac_contract::initial_path(bad));
    }
    assert!(!mac_contract::text_allowed(&"😀".repeat(TEXT_UNITS)));
}

#[test]
fn mac_sandbox_or_unknown_entitlement_cannot_fall_back_to_a_persisted_path() {
    use mac_contract::{Entitlement, allow_path_storage};
    assert!(allow_path_storage(Entitlement::Absent).is_ok());
    assert!(allow_path_storage(Entitlement::Boolean(false)).is_ok());
    for value in [Entitlement::Boolean(true), Entitlement::Unknown] {
        assert!(allow_path_storage(value).is_err());
    }
}
