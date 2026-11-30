use super::{
    color::{self, Key, Tag},
    *,
};
use crate::video_source::Transfer;

fn metadata(format: u32, p: Tag, t: Tag, m: Tag) -> Color {
    color::read(format, |key| match key {
        Key::Primaries => p,
        Key::Transfer => t,
        Key::Matrix => m,
    })
}
fn pool() -> Arc<Pool> {
    let settings = Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    };
    let pool = Pool::new(Layout::new(settings).unwrap()).unwrap();
    pool.arm().unwrap();
    pool
}
fn at(value: i64) -> Time {
    Time {
        value,
        scale: 30,
        flags: 1,
        epoch: 0,
    }
}
fn put(pool: &Arc<Pool>, value: i64, color: Color) -> Result<bool> {
    pool.fill(at(value), |out| {
        out.fill(value as u8);
        Ok(color)
    })
}
#[test]
fn complete_sdr_tags_preserve_matrix_and_transfer_independently() {
    for (t, transfer) in [(Tag::Bt709, Transfer::Bt709), (Tag::Srgb, Transfer::Srgb)] {
        assert_eq!(
            metadata(color::NV12_VIDEO, Tag::Bt709, t, Tag::Bt709),
            Color::Bt709Limited(transfer)
        );
        assert_eq!(
            metadata(color::NV12_VIDEO, Tag::Bt709, t, Tag::Bt601),
            Color::Bt601Limited(transfer)
        );
    }
}
#[test]
fn missing_wide_hdr_or_misplaced_tags_never_inherit_a_default() {
    // Unknown includes absent values, wrong CF types, oversized text, P3/2020,
    // HLG/PQ/log and unrecognized future constants. Enumerate all admitted
    // semantic tags in every position, including wrong-key combinations.
    for p in [Tag::Unknown, Tag::Bt709, Tag::Bt601, Tag::Srgb] {
        for t in [Tag::Unknown, Tag::Bt709, Tag::Bt601, Tag::Srgb] {
            for m in [Tag::Unknown, Tag::Bt709, Tag::Bt601, Tag::Srgb] {
                if p != Tag::Bt709
                    || !matches!(t, Tag::Bt709 | Tag::Srgb)
                    || !matches!(m, Tag::Bt709 | Tag::Bt601)
                {
                    assert_eq!(metadata(color::NV12_VIDEO, p, t, m), Color::Unknown);
                }
            }
        }
    }
}
#[test]
fn range_comes_only_from_the_exact_native_pixel_format() {
    for format in [
        0,
        u32::from_be_bytes(*b"420f"),
        u32::from_be_bytes(*b"BGRA"),
        u32::from_be_bytes(*b"x420"),
    ] {
        assert_eq!(
            color::read(format, |_| panic!("unsupported range must not read tags")),
            Color::Unknown
        );
    }
}
#[test]
fn invalid_type_or_unbounded_text_cannot_reach_native_string_comparison() {
    for (is_string, units) in [
        (false, 1),
        (false, 128),
        (true, -1),
        (true, 0),
        (true, 129),
        (true, isize::MAX),
    ] {
        assert_eq!(
            color::bounded_tag(is_string, units, || panic!(
                "invalid CF string must not be compared"
            )),
            Tag::Unknown
        );
    }
    for units in [1, 128] {
        let mut calls = 0;
        assert_eq!(
            color::bounded_tag(true, units, || {
                calls += 1;
                Tag::Srgb
            }),
            Tag::Srgb
        );
        assert_eq!(calls, 1);
    }
}
#[test]
fn frame_leases_keep_their_own_bytes_pts_and_color_through_reuse() {
    let p = pool();
    let a = Color::Bt709Limited(Transfer::Bt709);
    let b = Color::Bt601Limited(Transfer::Srgb);
    assert!(put(&p, 1, a).unwrap());
    let first = p.take().unwrap();
    assert!(put(&p, 2, b).unwrap());
    let second = p.take().unwrap();
    assert!(put(&p, 3, Color::Unknown).unwrap());
    let third = p.take().unwrap();
    assert!(
        !p.fill(at(4), |_| panic!("all byte/metadata leases are held"))
            .unwrap()
    );
    drop(second);
    assert!(put(&p, 5, Color::Unknown).unwrap());
    let reused = p.take().unwrap();
    for (read, value, color) in [
        (&first, 1, a),
        (&third, 3, Color::Unknown),
        (&reused, 5, Color::Unknown),
    ] {
        assert_eq!(read.timestamp(), at(value));
        assert_eq!(read.color(), color);
        assert_eq!(read.bytes(), vec![value as u8; 384]);
    }
    p.close();
    assert_eq!(first.color(), a);
    assert_eq!(first.bytes(), vec![1; 384]);
    let next = pool();
    assert!(put(&next, 1, Color::Unknown).unwrap());
    assert_eq!(next.take().unwrap().color(), Color::Unknown);
}
#[test]
fn latest_image_replaces_its_color_and_absent_metadata_stays_unknown() {
    let p = pool();
    assert!(put(&p, 1, Color::Bt709Limited(Transfer::Bt709)).unwrap());
    assert!(put(&p, 2, Color::Unknown).unwrap());
    let read = p.take().unwrap();
    assert_eq!(read.color(), Color::Unknown);
    assert_eq!(read.timestamp(), at(2));
    assert_eq!(read.bytes(), vec![2; 384]);
    drop(read);
    let c = Color::Bt601Limited(Transfer::Srgb);
    assert!(put(&p, 3, c).unwrap());
    assert_eq!(p.take().unwrap().color(), c);
}
#[test]
fn failed_copy_cannot_publish_partial_pixels_or_detached_color() {
    let p = pool();
    assert!(put(&p, 1, Color::Bt709Limited(Transfer::Srgb)).unwrap());
    assert_eq!(
        p.fill(at(2), |out| {
            out[0] = 99;
            Err(Error::Format)
        }),
        Err(Error::Format)
    );
    assert!(p.take().is_none());
    assert_eq!(p.arm(), Err(Error::Format));
}
#[test]
fn color_returned_after_close_cannot_escape_to_a_new_registration() {
    let p = pool();
    let old = p.clone();
    assert_eq!(
        p.fill(at(1), |out| {
            out.fill(9);
            old.close();
            Ok(Color::Bt709Limited(Transfer::Bt709))
        }),
        Ok(false)
    );
    assert!(p.take().is_none());
    let next = pool();
    assert!(put(&next, 1, Color::Unknown).unwrap());
    let read = next.take().unwrap();
    assert_eq!(read.color(), Color::Unknown);
    assert_eq!(read.bytes(), vec![1; 384]);
}
