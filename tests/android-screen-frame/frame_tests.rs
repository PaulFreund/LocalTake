use super::*;

fn fixture() -> (Metadata, Vec<u8>) {
    let meta = Metadata {
        api: 33,
        format: RGBA_8888,
        data_space: DATASPACE_SRGB,
        timestamp_ns: 9_876_543_219,
        storage: (20, 19),
        crop: (3, 2, 19, 18),
        row: 96,
        pixel: 4,
    };
    // The last valid pixel is present; no trailing final-row padding required.
    let mut bytes = vec![17; 17 * 96 + 19 * 4];
    for y in 2..18 {
        for x in 3..19 {
            let at = y * 96 + x * 4;
            bytes[at..at + 4].copy_from_slice(&[x as u8, y as u8, (x + y) as u8, 255]);
        }
    }
    (meta, bytes)
}
fn read(meta: Metadata, bytes: &[u8]) -> Result<Frame> {
    Reader::new((16, 16)).unwrap().read(meta, bytes)
}

#[test]
fn crop_padding_and_byte_channels_preserve_exact_visible_pixels_and_nanoseconds() {
    let (meta, bytes) = fixture();
    let before = bytes.clone();
    let frame = read(meta, &bytes).unwrap();
    assert_eq!((frame.width, frame.height), (16, 16));
    assert_eq!(frame.timestamp_ns, 9_876_543_219); // no us/hns quantization
    assert_eq!(frame.bgra.len(), 16 * 16 * 4);
    for y in 0..16 {
        for x in 0..16 {
            assert_eq!(
                &frame.bgra[(y * 16 + x) * 4..][..4],
                &[(x + 3 + y + 2) as u8, (y + 2) as u8, (x + 3) as u8, 255]
            );
        }
    }
    assert_eq!(bytes, before);
    drop(bytes);
    assert_eq!(&frame.bgra[0..4], &[5, 2, 3, 255]); // fully owned output
}

#[test]
fn every_visible_alpha_is_required_but_padding_and_cropped_pixels_are_ignored() {
    let (meta, bytes) = fixture();
    assert!(read(meta, &bytes).is_ok()); // outside crop/padding alpha is 17
    for (x, y) in [(3, 2), (10, 10), (18, 17)] {
        for alpha in [0, 1, 127, 254] {
            let mut invalid = bytes.clone();
            invalid[y * meta.row + x * 4 + 3] = alpha;
            assert_eq!(read(meta, &invalid), Err(Error::Alpha));
        }
    }
}

#[test]
fn storage_does_not_imply_a_color_contract() {
    let (meta, bytes) = fixture();
    for api in [0, 26, 28, 32] {
        assert_eq!(read(Metadata { api, ..meta }, &bytes), Err(Error::Color));
    }
    // Unknown, linear sRGB, scRGB, P3, HDR and malformed spaces are rejected.
    for data_space in [
        0,
        -1,
        138_477_568,
        411_107_328,
        143_261_696,
        163_971_072,
        i32::MAX,
    ] {
        assert_eq!(
            read(Metadata { data_space, ..meta }, &bytes),
            Err(Error::Color)
        );
    }
    for api in [33, 34, 35, 36] {
        assert!(read(Metadata { api, ..meta }, &bytes).is_ok());
    }
}

#[test]
fn only_rgba8888_and_four_byte_pixels_are_accepted() {
    let (meta, bytes) = fixture();
    for format in [0, 2, 3, 4, 22, 35, i32::MAX] {
        assert_eq!(
            read(Metadata { format, ..meta }, &bytes),
            Err(Error::Format)
        );
    }
    for pixel in [0, 1, 2, 3, 5, 8, usize::MAX] {
        assert_eq!(read(Metadata { pixel, ..meta }, &bytes), Err(Error::Format));
    }
}

#[test]
fn source_geometry_is_fixed_even_and_bounded_without_scaling() {
    for size in [
        (0, 16),
        (16, 0),
        (14, 16),
        (16, 14),
        (17, 16),
        (16, 17),
        (3842, 16),
        (16, 3842),
        (2162, 2162),
        (2162, 3840),
        (3840, 2162),
        (u32::MAX, u32::MAX),
    ] {
        assert!(matches!(Reader::new(size), Err(Error::Geometry)));
    }
    for size in [
        (16, 16),
        (1280, 720),
        (1920, 1080),
        (3840, 2160),
        (2160, 3840),
        (1080, 2400),
        (1440, 3120),
        (16, 2162),
        (16, 3840),
    ] {
        assert!(Reader::new(size).is_ok());
    }
    let (meta, bytes) = fixture();
    for crop in [
        (3, 2, 18, 18),
        (3, 2, 19, 17),
        (3, 2, 21, 18),
        (19, 2, 3, 18),
        (3, 18, 19, 2),
        (0, 0, 0, 0),
        (usize::MAX, 2, 19, 18),
    ] {
        assert_eq!(
            read(Metadata { crop, ..meta }, &bytes),
            Err(Error::Geometry)
        );
    }
    for storage in [
        (0, 19),
        (20, 0),
        (18, 19),
        (20, 17),
        (3841, 19),
        (20, 3841),
        (2161, 2161),
        (2161, 3840),
        (3840, 2161),
        (usize::MAX, usize::MAX),
    ] {
        assert_eq!(
            read(Metadata { storage, ..meta }, &bytes),
            Err(Error::Geometry)
        );
    }
}

#[test]
fn row_extents_and_minimal_final_row_are_checked_before_pixel_access() {
    let (meta, bytes) = fixture();
    for row in [0, 1, 75, 79, MAX_ROW_BYTES + 1, usize::MAX] {
        assert_eq!(read(Metadata { row, ..meta }, &bytes), Err(Error::Bounds));
    }
    for length in [0, 1, 2 * 96, bytes.len() - 1, bytes.len() - 4] {
        assert_eq!(read(meta, &bytes[..length]), Err(Error::Bounds));
    }
    assert!(read(meta, &bytes).is_ok());
    let oversized = vec![255; MAX_PLANE_BYTES + 1];
    assert_eq!(read(meta, &oversized), Err(Error::Bounds));
}

#[test]
fn padded_maximum_frame_fits_the_explicit_plane_and_output_budgets() {
    let (w, h) = (MAX_LONG_EDGE, MAX_SHORT_EDGE);
    let row = MAX_ROW_BYTES;
    let mut bytes = vec![255; (h - 1) * row + w * 4];
    bytes[(h - 1) * row + (w - 1) * 4..][..4].copy_from_slice(&[1, 2, 3, 255]);
    assert!(bytes.len() < MAX_PLANE_BYTES);
    let frame = Reader::new((w as u32, h as u32))
        .unwrap()
        .read(
            Metadata {
                api: 36,
                format: RGBA_8888,
                data_space: DATASPACE_SRGB,
                timestamp_ns: i64::MAX,
                storage: (w, h),
                crop: (0, 0, w, h),
                row,
                pixel: 4,
            },
            &bytes,
        )
        .unwrap();
    assert_eq!(frame.bgra.len(), w * h * 4);
    assert_eq!(&frame.bgra[frame.bgra.len() - 4..], &[3, 2, 1, 255]);
    assert_eq!(frame.timestamp_ns, i64::MAX);
}

#[test]
fn portrait_copy_preserves_full_source_size_edge_pixels_and_nanoseconds() {
    for (w, h) in [(1080, 2400), (1440, 3120), (2160, 3840), (16, 3840)] {
        let row = w * 4 + 16;
        let mut bytes = vec![255; (h - 1) * row + w * 4];
        bytes[..4].copy_from_slice(&[11, 23, 91, 255]);
        let last = (h - 1) * row + (w - 1) * 4;
        bytes[last..last + 4].copy_from_slice(&[41, 83, 177, 255]);
        let frame = Reader::new((w as u32, h as u32))
            .unwrap()
            .read(
                Metadata {
                    api: 36,
                    format: RGBA_8888,
                    data_space: DATASPACE_SRGB,
                    timestamp_ns: 9_876_543_219,
                    storage: (w, h),
                    crop: (0, 0, w, h),
                    row,
                    pixel: 4,
                },
                &bytes,
            )
            .unwrap();
        assert_eq!((frame.width, frame.height), (w as u32, h as u32));
        assert_eq!(frame.bgra.len(), w * h * 4);
        assert!(frame.bgra.len() <= 33_177_600);
        assert_eq!(&frame.bgra[..4], &[91, 23, 11, 255]);
        assert_eq!(&frame.bgra[frame.bgra.len() - 4..], &[177, 83, 41, 255]);
        assert_eq!(frame.timestamp_ns, 9_876_543_219);
        assert_eq!(&bytes[..4], &[11, 23, 91, 255]);
        assert_eq!(&bytes[last..last + 4], &[41, 83, 177, 255]);
    }
}

#[test]
fn portrait_padding_still_obeys_existing_plane_row_and_output_budgets() {
    assert_eq!(
        (MAX_ROW_BYTES, MAX_PLANE_BYTES, MAX_PIXELS),
        (16384, 37_748_736, 8_294_400)
    );
    let (w, h) = (2160, 3840);
    let row = MAX_PLANE_BYTES / h / 4 * 4;
    let meta = Metadata {
        api: 36,
        format: RGBA_8888,
        data_space: DATASPACE_SRGB,
        timestamp_ns: 1,
        storage: (w, h),
        crop: (0, 0, w, h),
        row,
        pixel: 4,
    };
    let bytes = vec![255; (h - 1) * row + w * 4];
    assert!(bytes.len() <= MAX_PLANE_BYTES && row <= MAX_ROW_BYTES);
    let mut reader = Reader::new((w as u32, h as u32)).unwrap();
    let frame = reader.read(meta, &bytes).unwrap();
    assert_eq!(frame.bgra.len(), 33_177_600);
    // A row stride legal on its own cannot bypass the total plane budget.
    let too_padded = Metadata {
        row: MAX_ROW_BYTES,
        timestamp_ns: 2,
        ..meta
    };
    assert!((h - 1) * too_padded.row + w * 4 > MAX_PLANE_BYTES);
    assert_eq!(reader.read(too_padded, &bytes), Err(Error::Bounds));
    assert_eq!(
        reader.read(
            Metadata {
                timestamp_ns: 3,
                ..meta
            },
            &bytes
        ),
        Err(Error::Bounds)
    );
}

#[test]
fn portrait_rotation_releases_image_once_and_cannot_revive_the_selected_reader() {
    let mut reader = Reader::new((1080, 2400)).unwrap();
    let meta = Metadata {
        api: 36,
        format: RGBA_8888,
        data_space: DATASPACE_SRGB,
        timestamp_ns: 1,
        storage: (2400, 1080),
        crop: (0, 0, 2400, 1080),
        row: 2400 * 4,
        pixel: 4,
    };
    let mut closes = 0;
    assert_eq!(
        reader.with_image(
            &mut closes,
            |reader, _| reader.read(meta, &[]),
            |n| {
                *n += 1;
                Ok(())
            }
        ),
        Err(Error::Geometry)
    );
    assert_eq!(closes, 1);
    assert_eq!(reader.last_ns, None);
    assert_eq!(
        reader.read(
            Metadata {
                timestamp_ns: 2,
                storage: (1080, 2400),
                crop: (0, 0, 1080, 2400),
                row: 1080 * 4,
                ..meta
            },
            &[]
        ),
        Err(Error::Geometry)
    );
}

#[cfg(windows)]
#[test]
fn portrait_preview_admission_does_not_relax_original_profile_or_codec_bounds() {
    use super::super::screen_frame::{Error as OriginalError, Profile};
    use localtake_native_core::Quality;
    for (w, h) in [(1080, 2400), (1440, 3120), (2160, 3840)] {
        assert!(Reader::new((w, h)).is_ok());
        assert!(matches!(
            Profile::new(w, h, Quality::P2160),
            Err(OriginalError::Quality)
        ));
    }
}

#[test]
fn positive_strict_source_sequence_has_no_fallback_or_timebase_conversion() {
    let (meta, bytes) = fixture();
    for timestamp_ns in [i64::MIN, -1, 0] {
        assert_eq!(
            read(
                Metadata {
                    timestamp_ns,
                    ..meta
                },
                &bytes
            ),
            Err(Error::Timestamp)
        );
    }
    let mut reader = Reader::new((16, 16)).unwrap();
    for timestamp_ns in [1, 2, 100, 9_876_543_219, i64::MAX] {
        assert_eq!(
            reader
                .read(
                    Metadata {
                        timestamp_ns,
                        ..meta
                    },
                    &bytes
                )
                .unwrap()
                .timestamp_ns,
            timestamp_ns
        );
    }
    assert_eq!(
        reader.read(
            Metadata {
                timestamp_ns: i64::MAX,
                ..meta
            },
            &bytes
        ),
        Err(Error::Timestamp)
    );
}

#[test]
fn repeated_or_reversed_source_time_is_terminal_even_when_a_later_frame_looks_fresh() {
    let (meta, bytes) = fixture();
    for next in [meta.timestamp_ns, meta.timestamp_ns - 1] {
        let mut reader = Reader::new((16, 16)).unwrap();
        reader.read(meta, &bytes).unwrap();
        assert_eq!(
            reader.read(
                Metadata {
                    timestamp_ns: next,
                    ..meta
                },
                &bytes
            ),
            Err(Error::Timestamp)
        );
        assert_eq!(
            reader.read(
                Metadata {
                    timestamp_ns: meta.timestamp_ns + 1,
                    ..meta
                },
                &bytes
            ),
            Err(Error::Timestamp)
        );
    }
}

#[test]
fn any_admission_failure_poisoning_preserves_the_first_error() {
    let (meta, bytes) = fixture();
    let mut reader = Reader::new((16, 16)).unwrap();
    assert_eq!(
        reader.read(
            Metadata {
                data_space: 0,
                ..meta
            },
            &bytes
        ),
        Err(Error::Color)
    );
    assert_eq!(reader.read(meta, &bytes), Err(Error::Color));
    assert_eq!(reader.last_ns, None);
    assert_eq!(reader.fail::<Frame>(Error::Native), Err(Error::Color));
    assert_eq!(reader.failed, Some(Error::Color));
}

#[test]
fn a_release_failure_retires_the_reader_after_an_otherwise_valid_copy() {
    let (meta, bytes) = fixture();
    let mut reader = Reader::new((16, 16)).unwrap();
    let mut releases = 0;
    let result = reader.with_image(
        &mut releases,
        |reader, _| reader.read(meta, &bytes),
        |n| {
            *n += 1;
            Err(Error::Native)
        },
    );
    assert_eq!(result, Err(Error::Native));
    assert_eq!(releases, 1);
    assert_eq!(
        reader.read(
            Metadata {
                timestamp_ns: meta.timestamp_ns + 1,
                ..meta
            },
            &bytes
        ),
        Err(Error::Native)
    );
}

#[test]
fn image_close_runs_once_on_success_metadata_failure_and_unwind() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let (meta, bytes) = fixture();
    for fail in [false, true] {
        let mut reader = Reader::new((16, 16)).unwrap();
        let mut closes = 0;
        let result = reader.with_image(
            &mut closes,
            |reader, _| {
                if fail {
                    return Err(Error::Bounds);
                }
                reader.read(meta, &bytes)
            },
            |count| {
                *count += 1;
                Ok(())
            },
        );
        assert_eq!(result.is_ok(), !fail);
        assert_eq!(closes, 1);
        assert_eq!(reader.failed, if fail { Some(Error::Bounds) } else { None });
    }
    let mut reader = Reader::new((16, 16)).unwrap();
    let mut closes = 0;
    let panic = catch_unwind(AssertUnwindSafe(|| {
        reader.with_image(
            &mut closes,
            |_, _| panic!("borrowed image read"),
            |count| {
                *count += 1;
                Ok(())
            },
        )
    }));
    assert!(panic.is_err());
    assert_eq!(closes, 1);
}

#[cfg(windows)]
#[test]
fn admitted_bgra_uses_the_existing_screen_original_conversion_without_resizing() {
    use super::super::screen_frame::{Color, Profile};
    use localtake_native_core::Quality;
    let profile = Profile::new(16, 16, Quality::P720).unwrap();
    let (meta, mut bytes) = fixture();
    for pixel in [
        [0, 0, 0, 255],
        [255, 255, 255, 255],
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
    ] {
        for y in 2..18 {
            for x in 3..19 {
                bytes[y * 96 + x * 4..][..4].copy_from_slice(&pixel);
            }
        }
        let f = read(meta, &bytes).unwrap();
        let expected = [pixel[2], pixel[1], pixel[0], pixel[3]].repeat(16 * 16);
        assert_eq!(
            profile
                .convert(f.width, f.height, &f.bgra, Color::OpaqueSdrSrgb709)
                .unwrap(),
            profile
                .convert(16, 16, &expected, Color::OpaqueSdrSrgb709)
                .unwrap()
        );
    }
}
