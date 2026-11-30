//! Read-only logical-camera IDs. Hex keeps arbitrary UTF-8 IDs separate from
//! display text and audio roles; it is encoding, not anonymization or consent.
use super::devices::{Device, Kind};

pub(crate) const CAPTURE_SUPPORTED: bool = false;

/// Recover only the exact bounded ID emitted by CameraInventory. Labels and
/// another platform's identifiers are never valid camera selectors.
pub(crate) fn decode_id(value: &str) -> Result<String, &'static str> {
    let invalid = "Ungültige Android-Kamerakennung.";
    let hex = value.strip_prefix("android-camera:").ok_or(invalid)?;
    if hex.is_empty() || hex.len() > 1024 || hex.len() % 2 != 0 {
        return Err(invalid);
    }
    let digit = |b: u8| match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        _ => Err(invalid),
    };
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().chunks_exact(2) {
        bytes.push(digit(pair[0])? * 16 + digit(pair[1])?);
    }
    let raw = String::from_utf8(bytes).map_err(|_| invalid)?;
    if raw.contains('\0') || raw.encode_utf16().count() > 256 {
        return Err(invalid);
    }
    Ok(raw)
}

pub(crate) fn parse(value: &str) -> Result<Device, &'static str> {
    let invalid = "Ungültige Android-Kamerabeschreibung.";
    let (key, direction) = value.split_once('\t').ok_or(invalid)?;
    decode_id(key)?;
    let facing = direction.parse::<i32>().map_err(|_| invalid)?;
    if facing < -1 || direction != facing.to_string() {
        return Err(invalid);
    }
    let label = match facing {
        0 => "Vorne",
        1 => "Hinten",
        2 => "Extern",
        _ => "Ausrichtung nicht bekannt",
    };
    Ok(Device {
        id: key.into(),
        label: label.into(),
        kind: Kind::Camera,
        is_default: false,
        audio_format: None,
        issue: Some(
            "Nur Kamerametadaten. Das Aufnahmeformat wird beim Vorbereiten geprüft.".into(),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{android_inputs, devices::Inventory};

    #[test]
    fn camera_selector_round_trips_bounded_utf8_without_normalizing() {
        assert_eq!(decode_id("android-camera:30"), Ok("0".into()));
        assert_eq!(
            decode_id("android-camera:7573622fce94f09f9880"),
            Ok("usb/Δ😀".into())
        );
        assert_eq!(
            decode_id(&format!("android-camera:{}", "61".repeat(256))),
            Ok("a".repeat(256))
        );
        assert_eq!(
            decode_id(&format!("android-camera:{}", "f09f9880".repeat(128))),
            Ok("😀".repeat(128))
        );
        assert!(decode_id(&format!("android-camera:{}", "f09f9880".repeat(129))).is_err());
        assert!(decode_id("android-camera:efbfbd").is_ok());
        assert!(decode_id("Hinten").is_err());
    }

    #[test]
    fn opaque_camera_identity_is_distinct_from_labels_and_audio_roles() {
        let mut list = Inventory::default();
        for row in [
            "android-camera:30\t1",
            "android-camera:7573622fce94f09f9880\t2",
            "android-camera:31\t-1",
        ] {
            list.push(parse(row).unwrap()).unwrap();
        }
        list.push(android_inputs::parse("android-input:30\t15\tMicrophone").unwrap())
            .unwrap();
        android_inputs::finish(&mut list);
        assert_eq!(list.count(Kind::Camera), 3);
        let rows = list.rows().join("\n");
        assert!(!rows.contains("android-camera:") && !rows.contains("7573622f"));
        assert!(rows.contains("1 · Ausrichtung nicht bekannt"));
        assert!(rows.contains("Nur Kamerametadaten"));
        assert!(
            list.devices
                .iter()
                .filter(|d| d.kind == Kind::Camera)
                .all(|d| !d.is_default && d.audio_format.is_none())
        );
    }

    #[test]
    fn malformed_or_over_budget_camera_ids_cannot_be_reinterpreted() {
        for row in [
            "android-camera:\t0",
            "android-input:30\t0",
            "android-camera:3\t0",
            "android-camera:FF\t0",
            "android-camera:ff\t0",
            "android-camera:c080\t0",
            "android-camera:00\t0",
            "android-camera:30\t01",
            "android-camera:30\t-2",
            "android-camera:30\t0\textra",
        ] {
            assert!(parse(row).is_err(), "{row}");
        }
        assert!(parse(&format!("android-camera:{}\t0", "61".repeat(257))).is_err());
        assert!(parse(&format!("android-camera:{}\t0", "e4b8ad".repeat(171))).is_err());
        assert!(parse(&format!("android-camera:{}\t999", "61".repeat(256))).is_ok());
    }
}
