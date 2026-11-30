//! Scalar SCK status/EXIF contract, shared by native metadata reads and tests.
use crate::ios_screen::{Error, Result, frames::Orientation};

pub(super) fn orientation(status: Option<i64>, exif: Option<i64>) -> Result<Option<Orientation>> {
    match status {
        // Idle and started are control records, never manufactured video.
        Some(1 | 4) => Ok(None),
        Some(2 | 3 | 5) => Err(Error::Interrupted),
        Some(0) => match Orientation::from_tag(exif) {
            Orientation::Unknown => Err(Error::Format),
            value => Ok(Some(value)),
        },
        _ => Err(Error::Sample),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_complete_with_actual_exif_is_video_and_idle_never_duplicates_pixels() {
        for exif in 1..=8 {
            assert_eq!(
                orientation(Some(0), Some(exif)),
                Ok(Some(Orientation::Exif(exif as u8)))
            );
        }
        for status in [1, 4] {
            assert_eq!(orientation(Some(status), None), Ok(None));
        }
        for status in [2, 3, 5] {
            assert_eq!(orientation(Some(status), Some(1)), Err(Error::Interrupted));
        }
        for status in [None, Some(-1), Some(6), Some(i64::MAX)] {
            assert_eq!(orientation(status, Some(1)), Err(Error::Sample));
        }
        for exif in [None, Some(0), Some(9), Some(i64::MAX)] {
            assert_eq!(orientation(Some(0), exif), Err(Error::Format));
        }
    }
}
