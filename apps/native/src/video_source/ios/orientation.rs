//! An immutable camera choice: manual, or sampled at explicit camera selection.
//! AVFoundation rotates the DataOutput pixels; no later display/mux transform.
use super::{Layout, Settings};
use localtake_native_core::Quality;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) enum Orientation {
    #[default]
    Sensor,
    Portrait,
    Sensor180,
    Portrait270,
}
impl Orientation {
    pub(crate) fn from_portrait(portrait: bool) -> Self {
        if portrait {
            Self::Portrait
        } else {
            Self::Sensor
        }
    }
    /// Only exact quarter turns fit the fixed-size NV12/AVC contract. Never
    /// round a coordinator's arbitrary horizon angle into a different promise.
    pub(crate) fn from_angle(angle: f64) -> Option<Self> {
        match angle {
            0.0 => Some(Self::Sensor),
            90.0 => Some(Self::Portrait),
            180.0 => Some(Self::Sensor180),
            270.0 => Some(Self::Portrait270),
            _ => None,
        }
    }
    pub(crate) fn from_marker(marker: &str) -> Option<Self> {
        [
            Self::Sensor,
            Self::Portrait,
            Self::Sensor180,
            Self::Portrait270,
        ]
        .into_iter()
        .find(|mode| mode.marker() == marker)
    }
    pub(crate) fn portrait(self) -> bool {
        matches!(self, Self::Portrait | Self::Portrait270)
    }
    // Legacy manual profiles use 0/90; geometry alone cannot identify 180/270.
    pub(crate) fn for_output(settings: Settings) -> Self {
        Self::from_portrait(settings.height > settings.width)
    }
    pub(crate) fn angle(self) -> f64 {
        match self {
            Self::Sensor => 0.0,
            Self::Portrait => 90.0,
            Self::Sensor180 => 180.0,
            Self::Portrait270 => 270.0,
        }
    }
    pub(crate) fn marker(self) -> &'static str {
        match self {
            Self::Sensor => "sensor-rotation0-unmirrored-no-display-transform",
            Self::Portrait => "sensor-rotation90-unmirrored-no-display-transform",
            Self::Sensor180 => "sensor-rotation180-unmirrored-no-display-transform",
            Self::Portrait270 => "sensor-rotation270-unmirrored-no-display-transform",
        }
    }
    pub(crate) fn output(self, mut sensor: Settings) -> Settings {
        if self.portrait() {
            std::mem::swap(&mut sensor.width, &mut sensor.height);
        }
        sensor
    }
    pub(crate) fn validate(self, output: Settings) -> super::super::Result<()> {
        output
            .frame_bytes()
            .map_err(|_| super::super::Error::Input)?;
        if Self::for_output(output).portrait() != self.portrait() {
            return Err(super::super::Error::Input);
        }
        Ok(())
    }
    pub(crate) fn quality_settings(self) -> fn(Quality) -> Settings {
        match self {
            Self::Sensor | Self::Sensor180 => crate::media_recorder::quality_settings,
            Self::Portrait | Self::Portrait270 => portrait_settings,
        }
    }
    pub(crate) fn sensor_layout(self, mut output: Layout) -> Layout {
        if self.portrait() {
            std::mem::swap(&mut output.width, &mut output.height);
        }
        output
    }
    pub(crate) fn check_connection(
        self,
        angle: f64,
        automatic_mirroring: bool,
        mirrored: bool,
    ) -> super::Result<()> {
        if angle == self.angle() && !automatic_mirroring && !mirrored {
            Ok(())
        } else {
            Err(super::Error::Changed)
        }
    }
}
fn portrait_settings(quality: Quality) -> Settings {
    Orientation::Portrait.output(crate::media_recorder::quality_settings(quality))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portrait_preserves_rate_bitrate_bytes_and_exact_sensor_geometry() {
        for quality in [Quality::P720, Quality::P1080, Quality::P2160] {
            let sensor = crate::media_recorder::quality_settings(quality);
            let output = (Orientation::Portrait.quality_settings())(quality);
            assert_eq!((output.width, output.height), (sensor.height, sensor.width));
            assert_eq!(
                (output.rate_num, output.rate_den, output.bitrate),
                (sensor.rate_num, sensor.rate_den, sensor.bitrate)
            );
            assert_eq!(output.frame_bytes(), sensor.frame_bytes());
            assert!(Orientation::Portrait.validate(output).is_ok());
            assert!(Orientation::Sensor.validate(output).is_err());
            let raw = Orientation::Portrait.sensor_layout(Layout {
                width: output.width as usize,
                height: output.height as usize,
                bytes: output.frame_bytes().unwrap(),
                period: super::super::macos::Time {
                    value: 1,
                    scale: 30,
                    flags: 1,
                    epoch: 0,
                },
            });
            assert_eq!(
                (raw.width, raw.height),
                (sensor.width as usize, sensor.height as usize)
            );
            assert_eq!(raw.bytes, sensor.frame_bytes().unwrap());
            assert_eq!(raw.period.value, 1);
            assert_eq!(raw.period.scale, 30);
        }
    }
    #[test]
    fn portrait_2160_keeps_exact_quality_without_a_substitution() {
        let output = (Orientation::Portrait.quality_settings())(Quality::P2160);
        assert_eq!(
            (output.width, output.height, output.bitrate),
            (2160, 3840, 50_000_000)
        );
        assert!(Orientation::Portrait.validate(output).is_ok());
        assert_eq!(output.frame_bytes().unwrap(), 12_441_600);
        assert!(
            (Orientation::Sensor.quality_settings())(Quality::P2160)
                .frame_bytes()
                .is_ok()
        );
    }
    #[test]
    fn fixed_connection_rejects_any_changed_angle_or_mirror() {
        for mode in [Orientation::Sensor, Orientation::Portrait] {
            assert!(mode.check_connection(mode.angle(), false, false).is_ok());
            for angle in [f64::NAN, f64::INFINITY, -90., 45., 180., 270.] {
                assert!(mode.check_connection(angle, false, false).is_err());
            }
            assert!(
                mode.check_connection(90. - mode.angle(), false, false)
                    .is_err()
            );
            assert!(mode.check_connection(mode.angle(), true, false).is_err());
            assert!(mode.check_connection(mode.angle(), false, true).is_err());
        }
    }
}
