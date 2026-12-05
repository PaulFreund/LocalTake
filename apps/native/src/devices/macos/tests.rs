//! Synthetic HAL/CF ABI, never the host's real devices. Tests exercise the same
//! Reader, query and RAII paths used by the macOS adapter, including on Windows.
use super::*;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};

type Key = (u32, u32, u32);
#[derive(Clone)]
enum Value {
    Scalar(u32),
    Ids(Vec<u32>),
    Format(StreamFormat),
    Text {
        units: Vec<u16>,
        kind: usize,
        length: Option<isize>,
    },
    NullText,
}
impl Value {
    fn bytes(&self) -> u32 {
        match self {
            Self::Scalar(_) => 4,
            Self::Ids(ids) => ids.len() as u32 * 4,
            Self::Format(_) => size_of::<StreamFormat>() as u32,
            Self::Text { .. } | Self::NullText => size_of::<*const c_void>() as u32,
        }
    }
}
struct FakeText {
    units: Vec<u16>,
    kind: usize,
    length: Option<isize>,
}
#[derive(Default)]
struct Mock {
    values: HashMap<Key, Value>,
    sizes: HashMap<Key, VecDeque<u32>>,
    statuses: HashMap<Key, VecDeque<i32>>,
    used: Option<u32>,
    calls: Vec<(bool, Key)>,
    live: HashSet<usize>,
    releases: usize,
    violations: Vec<&'static str>,
    stop: Arc<AtomicBool>,
    cancel_at: Option<usize>,
}
thread_local! { static MOCK: RefCell<Mock> = RefCell::new(Mock::default()); }

fn record(state: &mut Mock, size: bool, key: Key) {
    if state.stop.load(Ordering::Acquire) {
        state.violations.push("HAL call after cancellation");
    }
    state.calls.push((size, key));
    if state.cancel_at == Some(state.calls.len()) {
        state.stop.store(true, Ordering::Release);
    }
}
unsafe extern "C" fn get_size(
    object: u32,
    property: *const Address,
    qsize: u32,
    qualifier: *const c_void,
    bytes: *mut u32,
) -> i32 {
    if property.is_null() || bytes.is_null() || qsize != 0 || !qualifier.is_null() {
        return -1;
    }
    let property = unsafe { *property };
    MOCK.with(|cell| {
        let state = &mut *cell.borrow_mut();
        if property.element != 0 {
            state.violations.push("wrong element");
        }
        let key = (object, property.selector, property.scope);
        record(state, true, key);
        let Some(value) = state.values.get(&key) else {
            return -2;
        };
        let length = state
            .sizes
            .get_mut(&key)
            .and_then(VecDeque::pop_front)
            .unwrap_or_else(|| value.bytes());
        unsafe {
            *bytes = length;
        }
        0
    })
}
unsafe extern "C" fn get_data(
    object: u32,
    property: *const Address,
    qsize: u32,
    qualifier: *const c_void,
    bytes: *mut u32,
    output: *mut c_void,
) -> i32 {
    if property.is_null()
        || bytes.is_null()
        || output.is_null()
        || qsize != 0
        || !qualifier.is_null()
    {
        return -1;
    }
    let property = unsafe { *property };
    MOCK.with(|cell| {
        let state = &mut *cell.borrow_mut();
        if property.element != 0 {
            state.violations.push("wrong element");
        }
        let key = (object, property.selector, property.scope);
        record(state, false, key);
        if let Some(status) = state.statuses.get_mut(&key).and_then(VecDeque::pop_front) {
            if status != 0 {
                return status;
            }
        }
        let Some(value) = state.values.get(&key).cloned() else {
            return -2;
        };
        if unsafe { *bytes } < value.bytes() {
            return BAD_SIZE;
        }
        unsafe {
            *bytes = state.used.take().unwrap_or_else(|| value.bytes());
        }
        match value {
            Value::Scalar(value) => unsafe {
                output.cast::<u32>().write(value);
            },
            Value::Ids(ids) => unsafe {
                ptr::copy_nonoverlapping(ids.as_ptr(), output.cast::<u32>(), ids.len());
            },
            Value::Format(value) => unsafe {
                output.cast::<StreamFormat>().write(value);
            },
            Value::Text {
                units,
                kind,
                length,
            } => {
                let text = Box::into_raw(Box::new(FakeText {
                    units,
                    kind,
                    length,
                }));
                state.live.insert(text as usize);
                unsafe {
                    output.cast::<*const c_void>().write(text.cast());
                }
            }
            Value::NullText => unsafe {
                output.cast::<*const c_void>().write(ptr::null());
            },
        }
        0
    })
}
unsafe extern "C" fn type_id(value: *const c_void) -> usize {
    unsafe { (*value.cast::<FakeText>()).kind }
}
unsafe extern "C" fn string_type_id() -> usize {
    1
}
unsafe extern "C" fn length(value: *const c_void) -> isize {
    let value = unsafe { &*value.cast::<FakeText>() };
    value.length.unwrap_or(value.units.len() as isize)
}
unsafe extern "C" fn characters(value: *const c_void, range: Range, output: *mut u16) {
    let value = unsafe { &*value.cast::<FakeText>() };
    if range.location != 0 || range.length < 0 || range.length as usize > value.units.len() {
        MOCK.with(|cell| cell.borrow_mut().violations.push("invalid CFString range"));
        return;
    }
    unsafe {
        ptr::copy_nonoverlapping(value.units.as_ptr(), output, range.length as usize);
    }
}
unsafe extern "C" fn release(value: *const c_void) {
    MOCK.with(|cell| {
        let state = &mut *cell.borrow_mut();
        if !state.live.remove(&(value as usize)) {
            state.violations.push("duplicate/foreign CFRelease");
            return;
        }
        state.releases += 1;
        unsafe {
            drop(Box::from_raw(value.cast_mut().cast::<FakeText>()));
        }
    });
}
static API: Api = Api {
    size: get_size,
    data: get_data,
    type_id,
    string_type_id,
    length,
    characters,
    release,
};

fn value(state: &mut Mock, object: u32, selector: u32, scope: u32, value: Value) {
    state.values.insert((object, selector, scope), value);
}
fn text(value: &str) -> Value {
    Value::Text {
        units: value.encode_utf16().collect(),
        kind: 1,
        length: None,
    }
}
fn format() -> StreamFormat {
    StreamFormat {
        sample_rate: 48000.0,
        format: u32::from_be_bytes(*b"lpcm"),
        flags: 1 | 8 | 32,
        bytes_per_packet: 4,
        frames_per_packet: 1,
        bytes_per_frame: 4,
        channels: 2,
        bits: 32,
        reserved: 0,
    }
}
fn duplex() -> Mock {
    let mut state = Mock::default();
    value(&mut state, 1, DEVICES, GLOBAL, Value::Ids(vec![10]));
    value(&mut state, 1, DEFAULT_INPUT, GLOBAL, Value::Scalar(10));
    value(&mut state, 1, DEFAULT_OUTPUT, GLOBAL, Value::Scalar(10));
    endpoint(&mut state, 10, "private-uid");
    state
}
fn endpoint(state: &mut Mock, object: u32, uid: &str) {
    value(state, object, ALIVE, GLOBAL, Value::Scalar(1));
    value(state, object, UID, GLOBAL, text(uid));
    value(state, object, NAME, GLOBAL, text("Synthetic\nÄΩ 😀"));
    for (scope, stream) in [(INPUT, object * 10), (OUTPUT, object * 10 + 1)] {
        value(state, object, STREAMS, scope, Value::Ids(vec![stream]));
        value(
            state,
            stream,
            VIRTUAL_FORMAT,
            GLOBAL,
            Value::Format(format()),
        );
    }
}
fn run<T>(state: Mock, test: impl FnOnce(&Reader<'_>) -> T) -> T {
    let stop = state.stop.clone();
    MOCK.with(|cell| {
        assert!(cell.borrow().live.is_empty());
        *cell.borrow_mut() = state;
    });
    let result = test(&Reader {
        api: &API,
        stop: &stop,
    });
    MOCK.with(|cell| {
        let state = cell.borrow();
        assert!(state.live.is_empty(), "CF reference leaked");
        assert!(state.violations.is_empty(), "{:?}", state.violations);
    });
    result
}

#[test]
fn duplex_defaults_formats_and_private_identity_use_real_reader_boundary() {
    run(duplex(), |reader| {
        let list = inventory(reader, false).unwrap();
        assert_eq!(
            (
                list.count(Kind::Input),
                list.count(Kind::Output),
                list.count(Kind::Camera)
            ),
            (1, 1, 0)
        );
        assert!(
            list.devices
                .iter()
                .all(|d| d.is_default && d.id == "private-uid" && d.issue.is_none())
        );
        let format = list.devices[0].audio_format.unwrap();
        assert_eq!(
            (format.channels, format.sample_rate, format.sample),
            (2, 48000, Sample::Float)
        );
        let rows = list.rows().join("\n");
        assert!(rows.contains("Synthetic ÄΩ 😀"));
        assert!(rows.contains("Systemstandard"));
        assert!(!rows.contains("private-uid"));
        assert!(!rows.contains("Windows"));
        assert!(rows.contains("keine Mikrofon-Systemfreigabe"));
        assert_eq!(list.issues.len(), 1); // HAL metadata never confirms access/capture.
        MOCK.with(|cell| assert_eq!(cell.borrow().releases, 2));
    });
}

#[test]
fn list_growth_shrink_duplicates_and_retry_exhaustion_are_bounded() {
    let key = (1, DEVICES, GLOBAL);
    for sizes in [vec![4, 8], vec![12]] {
        let mut state = duplex();
        state.values.insert(key, Value::Ids(vec![10, 11]));
        state.sizes.insert(key, sizes.into());
        run(state, |reader| {
            assert_eq!(
                reader.ids(1, address(DEVICES, GLOBAL), 4).unwrap(),
                [10, 11]
            )
        });
    }
    let mut state = duplex();
    state.values.insert(key, Value::Ids(vec![10, 10]));
    run(state, |reader| {
        assert_eq!(reader.ids(1, address(DEVICES, GLOBAL), 4).unwrap(), [10])
    });
    let mut state = duplex();
    state.statuses.insert(key, vec![BAD_SIZE; 4].into());
    run(state, |reader| {
        assert!(reader.ids(1, address(DEVICES, GLOBAL), 4).is_err());
        MOCK.with(|cell| assert_eq!(cell.borrow().calls.len(), 6));
    });
}

#[test]
fn invalid_sizes_and_returned_lengths_are_rejected_before_use() {
    let key = (1, DEVICES, GLOBAL);
    for bytes in [1, 3, 17, u32::MAX] {
        let mut state = duplex();
        state.sizes.insert(key, vec![bytes].into());
        run(state, |reader| {
            assert!(reader.ids(1, address(DEVICES, GLOBAL), 4).is_err());
            MOCK.with(|cell| assert_eq!(cell.borrow().calls.len(), 1));
        });
    }
    for bytes in [1, 8, u32::MAX] {
        let mut state = duplex();
        state.used = Some(bytes);
        run(state, |reader| {
            assert!(reader.ids(1, address(DEVICES, GLOBAL), 4).is_err())
        });
    }
    let mut state = duplex();
    state.used = Some(2);
    run(state, |reader| {
        assert!(reader.scalar(1, DEFAULT_INPUT).is_err())
    });
    let mut state = duplex();
    state.values.insert(key, Value::Ids(vec![0]));
    run(state, |reader| {
        assert!(reader.ids(1, address(DEVICES, GLOBAL), 4).is_err())
    });
}

#[test]
fn cf_references_release_on_invalid_type_length_unicode_and_success() {
    for (units, kind, length, okay) in [
        ("ÄΩ 😀".encode_utf16().collect(), 1, None, true),
        (vec![65], 2, None, false),
        (vec![], 1, None, false),
        (vec![65], 1, Some(-1), false),
        (vec![65], 1, Some(MAX_TEXT as isize + 1), false),
        (vec![0xd800], 1, None, false),
    ] {
        let mut state = duplex();
        value(
            &mut state,
            10,
            UID,
            GLOBAL,
            Value::Text {
                units,
                kind,
                length,
            },
        );
        run(state, |reader| {
            assert_eq!(reader.text(10, UID).is_ok(), okay);
            MOCK.with(|cell| assert_eq!(cell.borrow().releases, 1));
        });
    }
}

#[test]
fn returned_cf_reference_is_adopted_before_reported_size_validation() {
    for bytes in [0, 1, 7, 9, u32::MAX] {
        let mut state = duplex();
        state.used = Some(bytes);
        run(state, |reader| {
            assert!(reader.text(10, UID).is_err());
            MOCK.with(|cell| assert_eq!(cell.borrow().releases, 1));
        });
    }
    let mut state = duplex();
    value(&mut state, 10, UID, GLOBAL, Value::NullText);
    run(state, |reader| {
        assert!(reader.text(10, UID).is_err());
        MOCK.with(|cell| assert_eq!(cell.borrow().releases, 0));
    });
}

#[test]
fn cancellation_at_every_hal_boundary_suppresses_partial_results_and_releases_text() {
    let calls = run(duplex(), |reader| {
        inventory(reader, false).unwrap();
        MOCK.with(|cell| cell.borrow().calls.len())
    });
    for at in 1..=calls {
        let mut state = duplex();
        state.cancel_at = Some(at);
        run(state, |reader| {
            let list = query_with(&API, reader.stop, false);
            assert!(
                list.devices.is_empty() && list.issues.is_empty(),
                "call {at}"
            );
            MOCK.with(|cell| assert_eq!(cell.borrow().calls.len(), at));
        });
    }
    let state = duplex();
    state.stop.store(true, Ordering::Release);
    run(state, |reader| {
        assert!(query_with(&API, reader.stop, false).devices.is_empty());
        MOCK.with(|cell| assert!(cell.borrow().calls.is_empty()));
    });
}

#[test]
fn unplugged_devices_missing_uid_and_name_failures_do_not_invent_identity() {
    for (selector, replacement, expected) in [
        (ALIVE, Value::Scalar(0), 0),
        (UID, text(""), 0),
        (NAME, text(""), 2),
    ] {
        let mut state = duplex();
        value(&mut state, 10, selector, GLOBAL, replacement);
        run(state, |reader| {
            let list = inventory(reader, false).unwrap();
            assert_eq!(list.devices.len(), expected);
            if selector == NAME {
                assert!(
                    list.devices
                        .iter()
                        .all(|d| d.id == "private-uid" && d.issue.is_some())
                );
            }
        });
    }
    let mut state = duplex();
    state.statuses.insert((10, ALIVE, GLOBAL), vec![-50].into());
    run(state, |reader| {
        let list = inventory(reader, false).unwrap();
        assert!(list.devices.is_empty());
        assert!(list.rows().join("\n").contains("OSStatus 0xFFFFFFCE"));
        assert!(!list.rows().join("\n").contains("private-uid"));
    });
}

#[test]
fn multistream_or_unknown_format_stays_unconfirmed_and_other_direction_survives() {
    let mut state = duplex();
    value(&mut state, 10, STREAMS, INPUT, Value::Ids(vec![100, 102]));
    let mut invalid = format();
    invalid.format = u32::from_be_bytes(*b"aac ");
    value(
        &mut state,
        101,
        VIRTUAL_FORMAT,
        GLOBAL,
        Value::Format(invalid),
    );
    run(state, |reader| {
        let list = inventory(reader, false).unwrap();
        assert_eq!(list.devices.len(), 2);
        assert!(
            list.devices
                .iter()
                .all(|d| d.audio_format.is_none() && d.issue.is_some())
        );
        assert!(list.rows().join("\n").contains("Mehrere CoreAudio-Streams"));
    });
    let mut state = duplex();
    state.sizes.insert(
        (10, STREAMS, INPUT),
        vec![(MAX_STREAMS as u32 + 1) * 4].into(),
    );
    run(state, |reader| {
        let list = inventory(reader, false).unwrap();
        assert_eq!(list.count(Kind::Input), 0);
        assert_eq!(list.count(Kind::Output), 1);
    });
}

#[test]
fn inventory_caps_each_kind_without_unbounded_native_allocations() {
    let mut state = duplex();
    let objects: Vec<_> = (10..10 + MAX_PER_KIND as u32 * 2).collect();
    for &object in &objects {
        endpoint(&mut state, object, &format!("private-{object}"));
    }
    value(&mut state, 1, DEVICES, GLOBAL, Value::Ids(objects));
    run(state, |reader| {
        let list = inventory(reader, false).unwrap();
        assert_eq!(
            (list.count(Kind::Input), list.count(Kind::Output)),
            (MAX_PER_KIND, MAX_PER_KIND)
        );
        assert_eq!(
            list.issues
                .iter()
                .filter(|s| s.contains("Zu viele Geräte"))
                .count(),
            1
        );
        MOCK.with(|cell| assert_eq!(cell.borrow().releases, MAX_PER_KIND * 4));
    });
}

#[test]
fn lpcm_geometry_requires_exact_representable_values() {
    assert!(parse_format(format()).is_ok());
    for planar in [false, true] {
        for bits in [8, 16, 24, 32, 64] {
            let mut raw = format();
            raw.flags = 4 | 8 | if planar { 32 } else { 0 };
            raw.bits = bits;
            raw.bytes_per_frame = bits / 8 * if planar { 1 } else { 2 };
            raw.bytes_per_packet = raw.bytes_per_frame;
            assert!(parse_format(raw).is_ok());
        }
    }
    for rate in [
        f64::NAN,
        f64::INFINITY,
        -1.0,
        0.0,
        7999.0,
        48000.5,
        384001.0,
    ] {
        let mut raw = format();
        raw.sample_rate = rate;
        assert!(parse_format(raw).is_err());
    }
    let mut bad = Vec::new();
    for flags in [0, 1 | 8 | 2, 1 | 4 | 8, 8 | 16, 8 | 128] {
        let mut raw = format();
        raw.flags = flags;
        bad.push(raw);
    }
    for (channels, bits, frame, packet, frames, reserved) in [
        (0, 32, 4, 4, 1, 0),
        (33, 32, 4, 4, 1, 0),
        (2, 24, 4, 4, 1, 0),
        (2, 32, 8, 4, 1, 0),
        (2, 32, 4, 8, 1, 0),
        (2, 32, 4, 4, 2, 0),
        (2, 32, 4, 4, 1, 1),
    ] {
        let mut raw = format();
        raw.channels = channels;
        raw.bits = bits;
        raw.bytes_per_frame = frame;
        raw.bytes_per_packet = packet;
        raw.frames_per_packet = frames;
        raw.reserved = reserved;
        bad.push(raw);
    }
    for raw in bad {
        assert!(parse_format(raw).is_err());
    }
    assert_eq!(
        (
            size_of::<Address>(),
            size_of::<StreamFormat>(),
            size_of::<Range>()
        ),
        (12, 40, 2 * size_of::<isize>())
    );
    assert_eq!(std::mem::offset_of!(StreamFormat, channels), 28);
}
