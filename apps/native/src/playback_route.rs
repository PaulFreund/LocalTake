//! Volatile output choice and observed route. No device calls, persistence or IDs
//! in diagnostic text. A stream never adopts a different observed endpoint.
use super::Result;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Choice {
    #[default]
    System,
    Device(i32),
}
impl Choice {
    pub(super) fn selected(id: Option<&str>) -> Result<Self> {
        id.map(super::super::android_inputs::output_id)
            .transpose()
            .map(|id| id.map(Self::Device).unwrap_or(Self::System))
    }
    pub(super) fn requested(self) -> Option<i32> {
        match self {
            Self::System => None,
            Self::Device(id) => Some(id),
        }
    }
    pub(super) fn pin(self, devices: &[i32]) -> Result<Pinned> {
        let [id] = devices else {
            return Err("Android-Audioroute nicht eindeutig bestätigt. Ausgabe bleibt stumm.");
        };
        if *id <= 0 || self.requested().is_some_and(|wanted| wanted != *id) {
            return Err(
                "Android meldet einen anderen Audioausgang. Ausgang prüfen und erneut einschalten.",
            );
        }
        Ok(Pinned(*id))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Pinned(i32);
impl Pinned {
    pub(super) fn check(self, devices: &[i32]) -> Result<()> {
        if devices == [self.0] {
            Ok(())
        } else {
            Err("Android-Audioroute geändert. Ausgang prüfen und bewusst erneut einschalten.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_canonical_output_roles_can_be_requested() {
        assert!(matches!(Choice::selected(None), Ok(Choice::System)));
        for id in [1, 22, i32::MAX] {
            assert_eq!(
                Choice::selected(Some(&format!("android-output:{id}")))
                    .unwrap()
                    .requested(),
                Some(id)
            );
        }
        for value in [
            "",
            "android-input:1",
            "android-output:0",
            "android-output:-1",
            "android-output:01",
            "android-output:+1",
            "android-output:2147483648",
            "android-output:1\n",
        ] {
            assert!(Choice::selected(Some(value)).is_err(), "{value:?}");
        }
    }

    #[test]
    fn selected_device_cannot_fall_back_and_system_choice_pins_actual_device() {
        let selected = Choice::Device(7);
        assert!(selected.pin(&[7]).is_ok());
        for ids in [&[][..], &[0], &[-1], &[8], &[7, 8], &[7, 7]] {
            assert!(selected.pin(ids).is_err());
        }
        let system = Choice::System.pin(&[8]).unwrap();
        assert!(system.check(&[8]).is_ok());
        for ids in [&[][..], &[0], &[7], &[8, 7], &[8, 8]] {
            assert!(system.check(ids).is_err());
        }
        assert!(Choice::System.pin(&[7, 8]).is_err());
    }
}
