use super::*;

#[test]
fn quarter_turn_profiles_keep_the_uhd_pixel_and_byte_budget() {
    for (width, height) in [(1280, 720), (1920, 1080), (3840, 2160)] {
        let s = Settings {
            width,
            height,
            rate_num: 30,
            rate_den: 1,
            bitrate: 50_000_000,
        };
        let portrait = Settings {
            width: height,
            height: width,
            ..s
        };
        assert_eq!(s.frame_bytes(), portrait.frame_bytes());
        assert!(portrait.frame_bytes().unwrap() <= 12_441_600);
    }
    let uhd = Settings {
        width: 2160,
        height: 3840,
        rate_num: 60,
        rate_den: 1,
        bitrate: 50_000_000,
    };
    assert_eq!(uhd.frame_bytes(), Ok(12_441_600));
    for (width, height) in [
        (2162, 3840),
        (3840, 2162),
        (2160, 3842),
        (3842, 2160),
        (3840, 3840),
        (16, 0),
        (2159, 3840),
        (2160, 3839),
        (u32::MAX, 16),
    ] {
        assert_eq!(
            Settings {
                width,
                height,
                ..uhd
            }
            .frame_bytes(),
            Err(Error::Input)
        );
    }
}

#[test]
fn rotated_camera_admission_does_not_expand_the_macos_screen_envelope() {
    let s = Settings {
        width: 2160,
        height: 3840,
        rate_num: 30,
        rate_den: 1,
        bitrate: 50_000_000,
    };
    assert!(s.frame_bytes().is_ok());
    let (plan, _, _) = crate::video_source::macos::original_tests::plans(1000);
    let spec = crate::video_worker::Spec {
        participant_name: "Synthetic".into(),
        label: "Screen boundary".into(),
        settings: s,
    };
    assert!(matches!(
        crate::video_worker::macos_screen::metadata(&plan, &spec, 1),
        Err(crate::video_worker::Error::Input)
    ));
    let capture = crate::macos_screen::stream::Plan {
        width: 2160,
        height: 3840,
        fps: 30,
        cursor: true,
    };
    assert!(capture.validate().is_err());
}
