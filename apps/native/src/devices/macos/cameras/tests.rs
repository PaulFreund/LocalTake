use super::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    thread::{self, ThreadId},
};

struct State {
    stop: Arc<AtomicBool>,
    calls: Cell<usize>,
    cancel: Cell<Option<usize>>,
    devices: Cell<usize>,
    texts: Cell<usize>,
    copies: RefCell<Vec<usize>>,
    thread: ThreadId,
}
impl State {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            stop: Arc::new(AtomicBool::new(false)),
            calls: Cell::new(0),
            cancel: Cell::new(None),
            devices: Cell::new(0),
            texts: Cell::new(0),
            copies: RefCell::new(vec![]),
            thread: thread::current().id(),
        })
    }
    fn step(&self) {
        assert_eq!(thread::current().id(), self.thread);
        assert!(
            !self.stop.load(Ordering::Acquire),
            "SDK call after observed cancellation"
        );
        self.calls.set(self.calls.get() + 1);
        if self.cancel.get() == Some(self.calls.get()) {
            self.stop.store(true, Ordering::Release);
        }
    }
    fn retired(&self) {
        assert_eq!((self.devices.get(), self.texts.get()), (0, 0));
    }
}
struct HeldDevice {
    index: usize,
    state: Rc<State>,
}
impl Drop for HeldDevice {
    fn drop(&mut self) {
        assert_eq!(thread::current().id(), self.state.thread);
        self.state.devices.set(self.state.devices.get() - 1);
    }
}
struct HeldText {
    units: Vec<u16>,
    length: usize,
    state: Rc<State>,
}
impl Drop for HeldText {
    fn drop(&mut self) {
        assert_eq!(thread::current().id(), self.state.thread);
        self.state.texts.set(self.state.texts.get() - 1);
    }
}
#[derive(Clone)]
struct Entry {
    id: Vec<u16>,
    name: Vec<u16>,
    id_length: Option<usize>,
    name_length: Option<usize>,
    connected: bool,
    suspended: bool,
    vanish_after_text: bool,
}
impl Entry {
    fn new(index: usize) -> Self {
        Self {
            id: format!("private-camera-{index}").encode_utf16().collect(),
            name: format!("Synthetic camera {index}").encode_utf16().collect(),
            id_length: None,
            name_length: None,
            connected: true,
            suspended: false,
            vanish_after_text: false,
        }
    }
}
struct Fake {
    state: Rc<State>,
    count: usize,
    entries: HashMap<usize, Entry>,
    authorization: isize,
    after: Option<isize>,
    authorizations: usize,
    discover_fails: bool,
    panics_in_copy: bool,
}
impl Fake {
    fn new(count: usize) -> Self {
        Self {
            state: State::new(),
            count,
            entries: HashMap::new(),
            authorization: 3,
            after: None,
            authorizations: 0,
            discover_fails: false,
            panics_in_copy: false,
        }
    }
    fn entry(&self, index: usize) -> Entry {
        self.entries
            .get(&index)
            .cloned()
            .unwrap_or_else(|| Entry::new(index))
    }
    fn query(&mut self, base: Inventory) -> Inventory {
        let stop = self.state.stop.clone();
        let list = append(base, self, &stop);
        self.state.retired();
        list
    }
}
impl Backend for Fake {
    type Device = HeldDevice;
    type Text = HeldText;
    fn authorization(&mut self) -> Result<isize, Error> {
        self.state.step();
        self.authorizations += 1;
        Ok(if self.authorizations > 1 {
            self.after.unwrap_or(self.authorization)
        } else {
            self.authorization
        })
    }
    fn discover(&mut self) -> Result<usize, Error> {
        self.state.step();
        if self.discover_fails {
            Err(Error::Native)
        } else {
            Ok(self.count)
        }
    }
    fn device(&mut self, index: usize) -> Result<HeldDevice, Error> {
        self.state.step();
        assert!(index < MAX_PER_KIND && index < self.count);
        assert_eq!(self.state.devices.get(), 0);
        self.state.devices.set(1);
        Ok(HeldDevice {
            index,
            state: self.state.clone(),
        })
    }
    fn connected(&mut self, device: &HeldDevice) -> Result<bool, Error> {
        self.state.step();
        let e = self.entry(device.index);
        Ok(e.connected && !(e.vanish_after_text && !self.state.copies.borrow().is_empty()))
    }
    fn suspended(&mut self, device: &HeldDevice) -> Result<bool, Error> {
        self.state.step();
        Ok(self.entry(device.index).suspended)
    }
    fn text(&mut self, device: &HeldDevice, field: Field) -> Result<HeldText, Error> {
        self.state.step();
        let e = self.entry(device.index);
        let (units, length) = match field {
            Field::Id => (e.id, e.id_length),
            Field::Name => (e.name, e.name_length),
        };
        assert_eq!(self.state.texts.get(), 0);
        self.state.texts.set(1);
        Ok(HeldText {
            length: length.unwrap_or(units.len()),
            units,
            state: self.state.clone(),
        })
    }
    fn length(&mut self, text: &HeldText) -> Result<usize, Error> {
        self.state.step();
        Ok(text.length)
    }
    fn characters(&mut self, text: &HeldText, output: &mut [u16]) -> Result<(), Error> {
        self.state.step();
        assert!((1..=MAX_TEXT).contains(&output.len()));
        self.state.copies.borrow_mut().push(output.len());
        if self.panics_in_copy {
            panic!("synthetic metadata copy");
        }
        output.copy_from_slice(&text.units);
        Ok(())
    }
}
fn audio() -> Inventory {
    let mut list = Inventory::default();
    list.push(Device {
        id: "private-audio".into(),
        label: "Synthetic audio".into(),
        kind: Kind::Input,
        is_default: true,
        audio_format: None,
        issue: None,
    })
    .unwrap();
    list
}

#[test]
fn camera_metadata_appends_to_audio_without_selecting_source_or_exposing_ids() {
    let mut f = Fake::new(2);
    let list = f.query(audio());
    assert_eq!((list.count(Kind::Input), list.count(Kind::Camera)), (1, 2));
    assert!(
        list.devices
            .iter()
            .filter(|d| d.kind == Kind::Camera)
            .all(|d| !d.is_default && d.audio_format.is_none())
    );
    let rows = list.rows().join("\n");
    assert!(
        rows.contains("Synthetic camera 0") && rows.contains("Kameraformate noch nicht geprüft")
    );
    assert!(!rows.contains("private-camera") && !rows.contains("private-audio"));
    assert_eq!(f.authorizations, 2);
}
#[test]
fn every_permission_status_is_metadata_only_and_unknown_is_not_authorized() {
    for status in [0, 1, 2, 3, 4, -1, isize::MAX] {
        let mut f = Fake::new(1);
        f.authorization = status;
        let list = f.query(Inventory::default());
        assert_eq!(list.count(Kind::Camera), 1);
        assert!(
            list.issues
                .iter()
                .any(|s| s == authorization_message(status))
        );
        assert!(!list.summary().contains("private-camera"));
    }
}
#[test]
fn camera_failure_keeps_audio_and_audio_failure_does_not_hide_camera_metadata() {
    let mut f = Fake::new(1);
    f.discover_fails = true;
    let list = f.query(audio());
    assert_eq!((list.count(Kind::Input), list.count(Kind::Camera)), (1, 0));
    assert!(list.rows().join("\n").contains(Error::Native.message()));
    let mut f = Fake::new(1);
    let list = f.query(Inventory::failure("synthetic HAL failure"));
    assert_eq!(list.count(Kind::Camera), 1);
    assert!(list.issues.iter().any(|s| s == "synthetic HAL failure"));
}
#[test]
fn oversized_native_list_has_only128_device_reads_and_duplicate_ids_stay_single() {
    let mut f = Fake::new(usize::MAX);
    let list = f.query(audio());
    assert_eq!(list.count(Kind::Camera), 128);
    assert_eq!(f.state.copies.borrow().len(), 256);
    assert!(list.issues.iter().any(|s| s.contains("128")));
    let mut f = Fake::new(3);
    f.entries.insert(1, Entry::new(0));
    let list = f.query(Inventory::default());
    assert_eq!(list.count(Kind::Camera), 2);
}
#[test]
fn invalid_identifier_length_is_rejected_before_copy_and_releases_exact_text() {
    for length in [0, MAX_TEXT + 1, usize::MAX] {
        let mut f = Fake::new(1);
        let mut e = Entry::new(0);
        e.id_length = Some(length);
        f.entries.insert(0, e);
        let list = f.query(audio());
        assert_eq!(list.count(Kind::Camera), 0);
        assert!(f.state.copies.borrow().is_empty());
    }
}
#[test]
fn maximum_utf16_identity_and_valid_surrogates_are_kept_exact_without_truncation() {
    let mut f = Fake::new(1);
    let mut e = Entry::new(0);
    let identifier = "😀".repeat(MAX_TEXT / 2);
    e.id = identifier.encode_utf16().collect();
    e.name = "Ω".repeat(MAX_TEXT).encode_utf16().collect();
    f.entries.insert(0, e);
    let list = f.query(Inventory::default());
    assert_eq!(list.devices[0].id, identifier);
    assert_eq!(list.devices[0].label.chars().count(), 256);
    assert_eq!(&*f.state.copies.borrow(), &[MAX_TEXT, MAX_TEXT]);
}

#[test]
fn invalid_private_unicode_nul_controls_never_become_an_identity_or_error_detail() {
    for units in [
        vec![0xd800],
        vec![0xdc00],
        vec![0],
        vec![b'a' as u16, 0, b'b' as u16],
        vec![10],
        vec![],
    ] {
        let mut f = Fake::new(1);
        let mut e = Entry::new(0);
        e.id = units;
        f.entries.insert(0, e);
        let list = f.query(audio());
        assert_eq!(list.count(Kind::Camera), 0);
        assert!(!list.rows().join("\n").contains("private-camera"));
    }
}
#[test]
fn name_failure_uses_label_fallback_and_valid_names_use_existing_ui_sanitization() {
    for name in [vec![0xd800], vec![], vec![0]] {
        let mut f = Fake::new(1);
        let mut e = Entry::new(0);
        e.name = name;
        f.entries.insert(0, e);
        let list = f.query(Inventory::default());
        assert_eq!(list.count(Kind::Camera), 1);
        assert_eq!(list.devices[0].label, "Kamera");
        assert!(list.devices[0].issue.is_some());
    }
    let mut f = Fake::new(1);
    let mut e = Entry::new(0);
    e.name = "Synthetic\n😀".repeat(100).encode_utf16().collect();
    f.entries.insert(0, e);
    let list = f.query(Inventory::default());
    assert_eq!(list.devices[0].label.chars().count(), 256);
    assert!(!list.devices[0].label.contains('\n'));
    assert!(list.devices[0].label.contains('😀'));
}
#[test]
fn disconnected_suspended_and_disappearing_devices_do_not_leave_camera_rows() {
    for case in 0..3 {
        let mut f = Fake::new(1);
        let mut e = Entry::new(0);
        match case {
            0 => e.connected = false,
            1 => e.suspended = true,
            _ => e.vanish_after_text = true,
        };
        f.entries.insert(0, e);
        let list = f.query(audio());
        assert_eq!((list.count(Kind::Input), list.count(Kind::Camera)), (1, 0));
    }
}
#[test]
fn changed_authorization_discards_camera_snapshot_without_discarding_audio() {
    for after in [0, 1, 2, 4] {
        let mut f = Fake::new(2);
        f.after = Some(after);
        let list = f.query(audio());
        assert_eq!((list.count(Kind::Input), list.count(Kind::Camera)), (1, 0));
        assert!(list.rows().join("\n").contains(Error::Native.message()));
    }
}
#[test]
fn cancellation_at_each_metadata_boundary_suppresses_all_results_and_releases_holds() {
    let mut baseline = Fake::new(2);
    baseline.query(audio());
    let calls = baseline.state.calls.get();
    for at in 0..=calls {
        let mut f = Fake::new(2);
        if at == 0 {
            f.state.stop.store(true, Ordering::Release);
        } else {
            f.state.cancel.set(Some(at));
        }
        let list = f.query(audio());
        assert!(
            list.devices.is_empty() && list.issues.is_empty(),
            "boundary {at}"
        );
        assert_eq!(f.state.calls.get(), at);
    }
}
#[test]
fn unwind_releases_borrowed_metadata_holds_on_the_same_thread() {
    let mut f = Fake::new(1);
    f.panics_in_copy = true;
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.query(audio())));
    assert!(failed.is_err());
    f.state.retired();
}
#[test]
fn modern_external_symbol_is_preferred_and_only_absence_allows_legacy_fallback() {
    for modern in [false, true] {
        let mut calls = vec![];
        let value = external_type(|name| {
            calls.push(name.to_bytes().to_vec());
            Ok((modern || calls.len() == 2).then_some(calls.len()))
        })
        .unwrap();
        assert_eq!(value, if modern { 1 } else { 2 });
        assert_eq!(calls.len(), value);
    }
    let mut calls = 0;
    assert!(matches!(
        external_type::<()>(|_| {
            calls += 1;
            Ok(None)
        }),
        Err(Error::Native)
    ));
    assert_eq!(calls, 2);
    let mut calls = 0;
    assert!(matches!(
        external_type::<()>(|_| {
            calls += 1;
            Err(Error::Native)
        }),
        Err(Error::Native)
    ));
    assert_eq!(calls, 1);
}
