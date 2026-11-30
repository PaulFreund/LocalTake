//! Read-only Android audio descriptions. IDs stay separate from display text;
//! the visible number belongs only to this completed in-memory inventory.
use super::{
    android_audio_contract,
    devices::{Device, Inventory, Kind},
};

pub(crate) fn parse(value: &str) -> Result<Device, &'static str> {
    parse_kind(value, Kind::Input)
}

pub(crate) fn parse_output(value: &str) -> Result<Device, &'static str> {
    parse_kind(value, Kind::Output)
}

pub(crate) fn output_id(value: &str) -> Result<i32, &'static str> {
    let invalid = "Ungültiger Android-Audioausgang.";
    let raw = value.strip_prefix("android-output:").ok_or(invalid)?;
    let number = raw.parse::<i32>().map_err(|_| invalid)?;
    if number <= 0 || raw != number.to_string() {
        return Err(invalid);
    }
    Ok(number)
}

fn parse_kind(value: &str, kind: Kind) -> Result<Device, &'static str> {
    let invalid = if kind == Kind::Input {
        "Ungültiger Android-Audioeingang."
    } else {
        "Ungültiger Android-Audioausgang."
    };
    let mut fields = value.splitn(3, '\t');
    let id = fields.next().ok_or(invalid)?;
    if kind == Kind::Input {
        android_audio_contract::input_id(id).map_err(|_| invalid)?;
    } else {
        output_id(id)?;
    }
    let raw_type = fields.next().ok_or(invalid)?;
    let device_type = raw_type.parse::<u32>().map_err(|_| invalid)?;
    if raw_type != device_type.to_string() {
        return Err(invalid);
    }
    let name = fields
        .next()
        .ok_or(invalid)?
        .chars()
        .take(192)
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>();
    let name = name.trim();
    let label = if name.is_empty() {
        device_type_label(device_type, kind).into()
    } else {
        format!("{} · {name}", device_type_label(device_type, kind))
    };
    Ok(Device {
        id: id.into(),
        label,
        kind,
        is_default: false,
        audio_format: None,
        issue: (kind == Kind::Output).then(|| {
            "Verfügbarer Ausgang. Aktive Systemroute und Wiedergabeformat hier nicht bestätigt."
                .into()
        }),
    })
}

pub(crate) fn finish(list: &mut Inventory) {
    list.finish();
    // Android names no default input, and the first one becomes the room's
    // microphone. Alphabetical order put "FM-Tuner" before the built-in
    // microphone (TASK-0260, 27.11.). Headsets first like Android's own
    // routing, then the built-in microphone, other inputs, and tuners,
    // telephony, bus, IP and remote mixes last. Stable: ties keep the order.
    list.devices.sort_by_key(|d| {
        (
            d.kind,
            if d.kind == Kind::Input {
                input_rank(&d.label)
            } else {
                0
            },
        )
    });
    // Number after sorting/deduplication, so list and replacement selectors
    // share the same order and 10 never sorts ahead of 2. No ID-derived suffix.
    let (mut inputs, mut outputs, mut cameras) = (0, 0, 0);
    for device in &mut list.devices {
        let count = match device.kind {
            Kind::Input => &mut inputs,
            Kind::Output => &mut outputs,
            Kind::Camera => &mut cameras,
        };
        *count += 1;
        device.label = format!("{count} · {}", device.label);
    }
}

fn input_rank(label: &str) -> u8 {
    let is = |value: u32| {
        let name = device_type_label(value, Kind::Input);
        label == name || label.starts_with(&format!("{name} · "))
    };
    if [3, 7, 11, 12, 22, 26].into_iter().any(is) {
        0
    } else if is(15) {
        1
    } else if [14, 16, 17, 18, 20, 21, 25].into_iter().any(is) {
        3
    } else {
        2
    }
}

// Public AudioDeviceInfo constants in the Android SDK. getType() is API23;
// unknown/newer values retain their actual ID and get a neutral description.
fn device_type_label(value: u32, kind: Kind) -> &'static str {
    match value {
        1 => "Hörer",
        2 => "Lautsprecher",
        3 => "Kabelheadset",
        4 => "Kopfhörer (Kabel)",
        5 => "Analog",
        6 => "Digital",
        7 => "Bluetooth (SCO)",
        8 => "Bluetooth (A2DP)",
        9 => "HDMI",
        10 => "HDMI ARC",
        11 => "USB",
        12 => "USB-Zubehör",
        13 => "Dock",
        14 => "FM",
        15 => "Internes Mikrofon",
        16 => "FM-Tuner",
        17 => "TV-Tuner",
        18 => "Telefonie",
        19 => "Line-Eingang",
        20 => "IP",
        21 => "Bus",
        22 => "USB-Headset",
        23 => "Hörgerät",
        24 => "Lautsprecher (sicher)",
        25 => "Remote-Mix",
        26 => "Bluetooth LE-Headset",
        27 => "Bluetooth LE-Lautsprecher",
        29 => "HDMI eARC",
        30 => "Bluetooth LE-Broadcast",
        31 => "Dock (analog)",
        32 => "Mehrkanalgruppe",
        _ if kind == Kind::Input => "Unbekannter Eingang",
        _ => "Unbekannter Ausgang",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn identical_names_show_type_and_list_number_without_exposing_or_replacing_ids() {
        let mut list = Inventory::default();
        for row in [
            "android-input:4015\t15\tSame name",
            "android-input:4018\t18\tSame name",
            "android-input:4021\t21\tSame name",
            "android-input:4016\t16\tSame name",
            "android-input:4015\t22\tDuplicate must not change the chosen device",
        ] {
            list.push(parse(row).unwrap()).unwrap();
        }
        finish(&mut list);
        // The built-in microphone comes first (it becomes the room default);
        // tuner, telephony and bus inputs follow (TASK-0260 finding 3).
        let expected = [
            ("android-input:4015", "1 · Internes Mikrofon · Same name"),
            ("android-input:4021", "2 · Bus · Same name"),
            ("android-input:4016", "3 · FM-Tuner · Same name"),
            ("android-input:4018", "4 · Telefonie · Same name"),
        ];
        assert_eq!(list.devices.len(), expected.len());
        for (device, (id, label)) in list.devices.iter().zip(expected) {
            assert_eq!(device.id, id);
            assert_eq!(device.label, label);
            assert!(!device.is_default);
            assert!(device.audio_format.is_none());
        }
        let rows = list.rows().join("\n");
        assert!(!rows.contains("android-input:") && !rows.contains("4015"));
    }

    #[test]
    fn connected_headset_precedes_built_in_microphone_and_fm_never_leads() {
        let mut list = Inventory::default();
        for row in [
            "android-input:5\t16\tRadio",
            "android-input:6\t15\tBuilt-in",
            "android-input:7\t22\tHeadset",
            "android-input:8\t14\tFM",
        ] {
            list.push(parse(row).unwrap()).unwrap();
        }
        finish(&mut list);
        let ids: Vec<_> = list.devices.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            ["android-input:7", "android-input:6", "android-input:8", "android-input:5"]
        );
        assert_eq!(list.devices[0].label, "1 · USB-Headset · Headset");
    }

    #[test]
    fn bounded_unicode_names_keep_distinguishing_prefixes_even_for_unknown_types() {
        let mut list = Inventory::default();
        let name = "ÄΩ😀\t\n\u{2028}\u{2029}".repeat(100);
        for id in 1..=super::super::devices::MAX_PER_KIND {
            list.push(parse(&format!("android-input:{id}\t999\t{name}")).unwrap())
                .unwrap();
        }
        assert!(
            list.push(parse("android-input:1000\t999\tOverflow").unwrap())
                .is_err()
        );
        finish(&mut list);
        let mut labels = HashSet::new();
        for (index, device) in list.devices.iter().enumerate() {
            assert!(
                device
                    .label
                    .starts_with(&format!("{} · Unbekannter Eingang · ", index + 1))
            );
            assert!(device.label.chars().count() <= 256);
            assert!(!device.label.chars().any(char::is_control));
            assert!(!device.label.contains(['\u{2028}', '\u{2029}']));
            assert!(labels.insert(device.label.clone()));
            assert_eq!(device.id, format!("android-input:{}", index + 1));
        }
        assert_eq!(
            parse("android-input:3\t0\t\t\n").unwrap().label,
            "Unbekannter Eingang"
        );
    }

    #[test]
    fn malformed_descriptions_cannot_fall_back_to_another_device() {
        for value in [
            "",
            "android-input:0\t15\tName",
            "android-input:01\t15\tName",
            "android-input:-1\t15\tName",
            "android-input:3\tName",
            "android-input:3\t015\tName",
            "android-input:3\t-1\tName",
            "android-input:3\t4294967296\tName",
            "android-input:3\t15",
        ] {
            assert_eq!(parse(value).err(), Some("Ungültiger Android-Audioeingang."));
        }
    }

    #[test]
    fn bidirectional_endpoints_keep_distinct_roles_and_independent_visible_numbers() {
        let mut list = Inventory::default();
        list.push(parse("android-input:44\t15\tSame product").unwrap())
            .unwrap();
        list.push(parse_output("android-output:44\t2\tSame product").unwrap())
            .unwrap();
        list.push(parse_output("android-output:45\t1\tSame product").unwrap())
            .unwrap();
        list.push(
            parse_output("android-output:44\t8\tDuplicate must not replace speaker").unwrap(),
        )
        .unwrap();
        finish(&mut list);
        assert_eq!(list.count(Kind::Input), 1);
        assert_eq!(list.count(Kind::Output), 2);
        assert_eq!(
            list.devices[0].label,
            "1 · Internes Mikrofon · Same product"
        );
        assert_eq!(list.devices[1].label, "1 · Hörer · Same product");
        assert_eq!(list.devices[2].label, "2 · Lautsprecher · Same product");
        assert_eq!(list.devices[2].id, "android-output:44");
        assert!(
            list.devices
                .iter()
                .all(|d| !d.is_default && d.audio_format.is_none())
        );
        let rows = list.rows().join("\n");
        assert!(!rows.contains("android-input:") && !rows.contains("android-output:"));
        assert!(!rows.contains("Windows-Standard"));
        assert!(rows.contains("Aktive Systemroute und Wiedergabeformat hier nicht bestätigt"));
    }

    #[test]
    fn output_ids_cannot_become_microphone_consent_or_fallback_devices() {
        let device = parse_output("android-output:2147483647\t22\tUSB").unwrap();
        assert_eq!(device.kind, Kind::Output);
        assert!(android_audio_contract::input_id(&device.id).is_err());
        assert!(parse("android-output:7\t2\tSpeaker").is_err());
        for value in [
            "android-input:7\t2\tName",
            "android-output:0\t2\tName",
            "android-output:-1\t2\tName",
            "android-output:+1\t2\tName",
            "android-output:01\t2\tName",
            "android-output:2147483648\t2\tName",
            "android-output:1\t02\tName",
            "android-output:1\t-2\tName",
            "android-output:1\t4294967296\tName",
            "android-output:1\t2",
        ] {
            assert_eq!(
                parse_output(value).err(),
                Some("Ungültiger Android-Audioausgang.")
            );
        }
    }

    #[test]
    fn output_names_and_per_kind_capacity_remain_bounded_without_claiming_a_route() {
        let mut list = Inventory::default();
        let name = "ÄΩ😀\t\n\u{2028}\u{2029}".repeat(100);
        for id in 1..=super::super::devices::MAX_PER_KIND {
            list.push(parse(&format!("android-input:{id}\t15\tInput")).unwrap())
                .unwrap();
            list.push(parse_output(&format!("android-output:{id}\t999\t{name}")).unwrap())
                .unwrap();
        }
        assert!(
            list.push(parse_output("android-output:1000\t2\tOverflow").unwrap())
                .is_err()
        );
        finish(&mut list);
        let mut labels = HashSet::new();
        for (index, device) in list
            .devices
            .iter()
            .filter(|d| d.kind == Kind::Output)
            .enumerate()
        {
            assert!(
                device
                    .label
                    .starts_with(&format!("{} · Unbekannter Ausgang · ", index + 1))
            );
            assert!(device.label.chars().count() <= 256);
            assert!(!device.label.chars().any(char::is_control));
            assert!(!device.label.contains(['\u{2028}', '\u{2029}']));
            assert!(
                device
                    .issue
                    .as_ref()
                    .unwrap()
                    .contains("Verfügbarer Ausgang")
            );
            assert!(labels.insert(device.label.clone()));
        }
        assert_eq!(
            parse_output("android-output:3\t0\t\t\n").unwrap().label,
            "Unbekannter Ausgang"
        );
    }
}
