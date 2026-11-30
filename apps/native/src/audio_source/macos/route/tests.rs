use super::*;
use std::{cell::RefCell, collections::HashSet};

#[derive(Clone)]
struct Text {
    units: Vec<u16>,
    kind: usize,
    length: Option<isize>,
}
struct Mock {
    uid: Option<Text>,
    stream: StreamFormat,
    running: u32,
    fail: Option<u32>,
    partial_error: bool,
    size: Option<(u32, u32)>,
    calls: Vec<u32>,
    live: HashSet<usize>,
    releases: usize,
    characters: usize,
}
impl Default for Mock {
    fn default() -> Self {
        Self {
            uid: Some(Text {
                units: "private-🎙-uid".encode_utf16().collect(),
                kind: 1,
                length: None,
            }),
            stream: stream(),
            running: 1,
            fail: None,
            partial_error: false,
            size: None,
            calls: vec![],
            live: HashSet::new(),
            releases: 0,
            characters: 0,
        }
    }
}
thread_local! { static MOCK: RefCell<Mock> = RefCell::new(Mock::default()); }
fn queue() -> *mut Queue {
    ptr::dangling_mut()
}
fn stream() -> StreamFormat {
    StreamFormat {
        sample_rate: 48000.,
        format: u32::from_be_bytes(*b"lpcm"),
        flags: 9,
        bytes_per_packet: 4,
        frames_per_packet: 1,
        bytes_per_frame: 4,
        channels: 1,
        bits: 32,
        reserved: 0,
    }
}
unsafe extern "C" fn get(
    queue: *mut Queue,
    property: u32,
    out: *mut c_void,
    bytes: *mut u32,
) -> i32 {
    assert_eq!(queue, self::queue());
    MOCK.with(|cell| {
        let m = &mut *cell.borrow_mut();
        m.calls.push(property);
        let failing = m.fail == Some(property);
        if failing && !(property == CURRENT_DEVICE && m.partial_error) {
            return -51;
        }
        let expected = match property {
            CURRENT_DEVICE => size_of::<*const c_void>(),
            STREAM_DESCRIPTION => size_of::<StreamFormat>(),
            IS_RUNNING => 4,
            _ => panic!("unexpected property"),
        };
        assert_eq!(unsafe { *bytes }, expected as u32);
        unsafe {
            *bytes = m
                .size
                .filter(|s| s.0 == property)
                .map_or(expected as u32, |s| s.1)
        };
        match property {
            CURRENT_DEVICE => {
                let text = m.uid.clone().map(|t| Box::into_raw(Box::new(t)));
                if let Some(t) = text {
                    assert!(m.live.insert(t as usize));
                }
                unsafe {
                    out.cast::<*const c_void>()
                        .write(text.map_or(ptr::null(), |t| t.cast()));
                }
            }
            STREAM_DESCRIPTION => unsafe { out.cast::<StreamFormat>().write(m.stream) },
            IS_RUNNING => unsafe { out.cast::<u32>().write(m.running) },
            _ => unreachable!(),
        }
        if failing { -51 } else { 0 }
    })
}
unsafe extern "C" fn type_id(p: *const c_void) -> usize {
    unsafe { (*p.cast::<Text>()).kind }
}
unsafe extern "C" fn string_type_id() -> usize {
    1
}
unsafe extern "C" fn length(p: *const c_void) -> isize {
    let t = unsafe { &*p.cast::<Text>() };
    t.length.unwrap_or(t.units.len() as isize)
}
unsafe extern "C" fn characters(p: *const c_void, range: Range, out: *mut u16) {
    let t = unsafe { &*p.cast::<Text>() };
    assert_eq!(range.location, 0);
    assert!(range.length > 0 && range.length as usize <= t.units.len());
    MOCK.with(|cell| cell.borrow_mut().characters += 1);
    unsafe { ptr::copy_nonoverlapping(t.units.as_ptr(), out, range.length as usize) };
}
unsafe extern "C" fn release(p: *const c_void) {
    MOCK.with(|cell| {
        let m = &mut *cell.borrow_mut();
        assert!(
            m.live.remove(&(p as usize)),
            "foreign or duplicate CFRelease"
        );
        m.releases += 1;
        unsafe { drop(Box::from_raw(p.cast_mut().cast::<Text>())) };
    });
}
static API: Api = Api {
    get,
    type_id,
    string_type_id,
    length,
    characters,
    release,
};
fn run(test: impl FnOnce()) {
    MOCK.with(|c| {
        assert!(c.borrow().live.is_empty());
        *c.borrow_mut() = Mock::default();
    });
    test();
    MOCK.with(|c| assert!(c.borrow().live.is_empty(), "returned CF object leaked"));
}
fn route() -> Route {
    Route::bind(&API, queue(), "private-🎙-uid", stream()).unwrap()
}

#[test]
fn matching_route_releases_each_get_output_and_does_not_query_running_before_start() {
    run(|| {
        let r = route();
        r.check(&API, queue(), false).unwrap();
        r.check(&API, queue(), true).unwrap();
        MOCK.with(|c| {
            let m = c.borrow();
            assert_eq!(
                m.calls,
                [
                    CURRENT_DEVICE,
                    STREAM_DESCRIPTION,
                    CURRENT_DEVICE,
                    STREAM_DESCRIPTION,
                    CURRENT_DEVICE,
                    STREAM_DESCRIPTION,
                    IS_RUNNING
                ]
            );
            assert_eq!(m.releases, 3);
            assert_eq!(m.characters, 3);
        });
    });
}
#[test]
fn default_or_foreign_uid_is_rejected_without_replacing_selected_identity() {
    run(|| {
        let r = route();
        MOCK.with(|c| {
            c.borrow_mut().uid.as_mut().unwrap().units = "other-🎙-device".encode_utf16().collect()
        });
        assert_eq!(r.check(&API, queue(), false), Err(Error::Unavailable));
        assert_eq!(
            r.uid.iter().copied().collect::<Vec<_>>(),
            "private-🎙-uid".encode_utf16().collect::<Vec<_>>()
        );
        MOCK.with(|c| {
            let m = c.borrow();
            assert_eq!(*m.calls.last().unwrap(), CURRENT_DEVICE);
            assert_eq!(m.releases, 2);
        });
    });
}
#[test]
fn invalid_selected_uid_and_stream_are_rejected_before_any_native_read() {
    run(|| {
        for uid in [
            "".to_owned(),
            "bad\0uid".to_owned(),
            "a".repeat(4097),
            "🎙".repeat(2049),
        ] {
            assert!(Route::bind(&API, queue(), &uid, stream()).is_err());
        }
        let mut s = stream();
        s.channels = 0;
        assert!(Route::bind(&API, queue(), "uid", s).is_err());
        MOCK.with(|c| assert!(c.borrow().calls.is_empty()));
    });
}
#[test]
fn returned_reference_is_adopted_before_status_and_reported_size_checks() {
    for property in [CURRENT_DEVICE, STREAM_DESCRIPTION, IS_RUNNING] {
        run(|| {
            let r = route();
            MOCK.with(|c| {
                let m = &mut *c.borrow_mut();
                m.fail = Some(property);
                m.partial_error = true;
            });
            assert_eq!(
                r.check(&API, queue(), true),
                Err(Error::Platform("AudioQueue-Geräteprüfung", -51))
            );
            MOCK.with(|c| assert_eq!(c.borrow().releases, 2));
        });
    }
    for bytes in [0, 1, 7, 9, u32::MAX] {
        run(|| {
            MOCK.with(|c| c.borrow_mut().size = Some((CURRENT_DEVICE, bytes)));
            assert!(Route::bind(&API, queue(), "private-🎙-uid", stream()).is_err());
            MOCK.with(|c| assert_eq!(c.borrow().releases, 1));
        });
    }
}
#[test]
fn null_wrong_type_or_invalid_cf_length_is_rejected_without_character_access() {
    for mode in 0..7 {
        run(|| {
            MOCK.with(|c| {
                let m = &mut *c.borrow_mut();
                match mode {
                    0 => m.uid = None,
                    1 => m.uid.as_mut().unwrap().kind = 2,
                    2 => m.uid.as_mut().unwrap().length = Some(-1),
                    3 => m.uid.as_mut().unwrap().length = Some(0),
                    4 => m.uid.as_mut().unwrap().length = Some(4097),
                    5 => m.uid.as_mut().unwrap().units.clear(),
                    6 => m.uid.as_mut().unwrap().units = vec![0xd800],
                    _ => unreachable!(),
                }
            });
            assert!(Route::bind(&API, queue(), "private-🎙-uid", stream()).is_err());
            MOCK.with(|c| {
                let m = c.borrow();
                assert_eq!(m.characters, 0);
                assert_eq!(m.releases, usize::from(mode != 0));
            });
        });
    }
}
#[test]
fn stream_changes_and_bad_scalar_extents_fail_closed() {
    for mode in 0..7 {
        run(|| {
            let r = route();
            MOCK.with(|c| {
                let m = &mut *c.borrow_mut();
                match mode {
                    0 => m.stream.sample_rate = 44100.,
                    1 => m.stream.sample_rate = f64::NAN,
                    2 => m.stream.channels = 2,
                    3 => m.stream.flags = 0,
                    4 => m.stream.bits = 16,
                    5 => m.size = Some((STREAM_DESCRIPTION, 39)),
                    6 => m.size = Some((IS_RUNNING, 3)),
                    _ => unreachable!(),
                }
            });
            assert!(r.check(&API, queue(), true).is_err());
            MOCK.with(|c| assert_eq!(c.borrow().releases, 2));
        });
    }
}
#[test]
fn stopped_queue_or_null_handle_is_unavailable_and_nonzero_running_is_allowed() {
    run(|| {
        let r = route();
        assert_eq!(
            r.check(&API, ptr::null_mut(), true),
            Err(Error::Unavailable)
        );
        MOCK.with(|c| c.borrow_mut().running = 0);
        assert_eq!(r.check(&API, queue(), true), Err(Error::Unavailable));
        r.check(&API, queue(), false).unwrap();
        MOCK.with(|c| c.borrow_mut().running = 2);
        r.check(&API, queue(), true).unwrap();
        MOCK.with(|c| assert_eq!(c.borrow().releases, 4));
    });
}
#[test]
fn unicode_uid_budget_is_utf16_exact_and_each_successful_copy_is_released() {
    for uid in ["a".repeat(4096), "🎙".repeat(2048), "a🎙ÄΩ".into()] {
        run(|| {
            MOCK.with(|c| {
                c.borrow_mut().uid.as_mut().unwrap().units = uid.encode_utf16().collect()
            });
            let r = Route::bind(&API, queue(), &uid, stream()).unwrap();
            r.check(&API, queue(), true).unwrap();
            MOCK.with(|c| assert_eq!(c.borrow().releases, 2));
        });
    }
}
