//! Bounded passive port metadata; opaque UIDs stay private and in memory.
use super::super::devices::{Device, Inventory, Kind, MAX_PER_KIND, MAX_TEXT};
pub(super) struct Port {
    pub kind: Kind,
    pub uid: String,
    pub name: String,
    pub port_type: String,
    pub current: bool,
}
pub(super) fn inventory(ports: Vec<Port>, unavailable: bool) -> Inventory {
    let mut out = Inventory::default();
    out.issues.push("iOS-Routenbild ohne Aktivierung oder Änderung der Audio-Session. Sichtbare Eingänge hängen von deren Kategorie ab; keine vollständige Geräteliste oder bestätigten Aufnahmeformate.".into());
    if unavailable {
        out.issues.push(
            "Zusätzliche Eingangsports sind in der aktuellen Audiokonfiguration nicht gemeldet."
                .into(),
        );
    }
    append(ports, out)
}
fn append(ports: Vec<Port>, mut out: Inventory) -> Inventory {
    if ports.len() > MAX_PER_KIND * 3 {
        out.issues
            .push("Zu viele iOS-Audioports; Routenabfrage verworfen.".into());
        return out;
    }
    for p in ports {
        if !matches!(p.kind, Kind::Input | Kind::Output)
            || p.uid.is_empty()
            || p.uid.encode_utf16().count() > MAX_TEXT
            || p.uid.contains('\0')
            || p.name.encode_utf16().count() > MAX_TEXT
            || p.port_type.encode_utf16().count() > MAX_TEXT
        {
            out.issues
                .push("Ein iOS-Audioport besitzt ungültige oder zu große Metadaten.".into());
            continue;
        }
        let issue = if p.current {
            "Aktuelle Route; kein Systemstandard oder Aufnahmeformat bestätigt."
        } else {
            "Von iOS als verfügbar gemeldet; nicht ausgewählt oder geöffnet."
        };
        if let Err(message) = out.push(Device {
            id: p.uid,
            label: format!("{} · {}", p.name, p.port_type),
            kind: p.kind,
            is_default: false,
            audio_format: None,
            issue: Some(issue.into()),
        }) {
            if !out.issues.iter().any(|s| s == message) {
                out.issues.push(message.into());
            }
        }
    }
    out.finish();
    out
}

pub(super) fn available(ports: Vec<Port>) -> Result<Inventory, &'static str> {
    if ports.len() > MAX_PER_KIND
        || ports.iter().enumerate().any(|(i, p)| {
            p.kind != Kind::Input
                || p.uid.is_empty()
                || p.uid.contains('\0')
                || [&p.uid, &p.name, &p.port_type]
                    .into_iter()
                    .any(|s| s.encode_utf16().count() > MAX_TEXT || s.contains('\0'))
                || ports[..i].iter().any(|old| old.uid == p.uid)
        })
    {
        return Err("Die iOS-Eingangsliste ist ungültig oder überschreitet die Grenze.");
    }
    let mut out = Inventory::default();
    out.issues.push("Audio-Session zur Eingangsprüfung kurz aktiviert und danach wieder freigegeben. Keine Aufnahme gestartet; noch keine Quelle für einen Raum freigegeben.".into());
    if ports.is_empty() {
        out.issues
            .push("iOS meldet unter dieser Audiokonfiguration keine verfügbaren Eingänge.".into());
    }
    Ok(append(ports, out))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn port(kind: Kind, id: &str, current: bool) -> Port {
        Port {
            kind,
            uid: id.into(),
            name: "Synthetic ÄΩ\nheadset".into(),
            port_type: "SyntheticPort".into(),
            current,
        }
    }
    #[test]
    fn route_and_available_inputs_deduplicate_without_exposing_ids_or_claiming_formats() {
        let list = inventory(
            vec![
                port(Kind::Input, "private-input", true),
                port(Kind::Input, "private-input", false),
                port(Kind::Output, "private-input", true),
            ],
            false,
        );
        assert_eq!(list.count(Kind::Input), 1);
        assert_eq!(list.count(Kind::Output), 1);
        assert!(
            list.devices
                .iter()
                .all(|d| !d.is_default && d.audio_format.is_none() && !d.label.contains('\n'))
        );
        assert!(list.rows().iter().all(|r| !r.contains("private-input")));
        assert!(list.rows().iter().any(|r| r.contains("Aktuelle Route")));
    }
    #[test]
    fn invalid_port_metadata_and_excessive_arrays_do_not_become_selectable_devices() {
        let mut bad = port(Kind::Input, "bad\0id", false);
        bad.name = "x".repeat(MAX_TEXT + 1);
        assert!(
            inventory(vec![bad, port(Kind::Camera, "camera", false)], true)
                .devices
                .is_empty()
        );
        let ports = (0..MAX_PER_KIND * 3 + 1)
            .map(|n| port(Kind::Input, &n.to_string(), false))
            .collect();
        assert!(inventory(ports, false).devices.is_empty());
    }
    #[test]
    fn per_kind_limit_and_empty_passive_route_remain_explicitly_incomplete() {
        let ports = (0..MAX_PER_KIND + 1)
            .map(|n| port(Kind::Input, &n.to_string(), false))
            .collect();
        let list = inventory(ports, false);
        assert_eq!(list.count(Kind::Input), MAX_PER_KIND);
        assert!(list.summary().contains("eingeschränkt"));
        let empty = inventory(vec![], true);
        assert!(empty.devices.is_empty());
        assert_eq!(empty.issues.len(), 2);
    }
    #[test]
    fn active_input_metadata_has_no_passive_or_capture_claim_and_preserves_private_ids() {
        let list = available(vec![port(Kind::Input, "private-active-input", false)]).unwrap();
        assert_eq!(list.devices[0].id, "private-active-input");
        assert!(!list.devices[0].is_default && list.devices[0].audio_format.is_none());
        assert!(
            list.rows()
                .iter()
                .all(|row| !row.contains("private-active-input")
                    && !row.contains("ohne Aktivierung"))
        );
        assert!(
            list.rows()
                .iter()
                .any(|row| row.contains("wieder freigegeben"))
        );
        assert_eq!(available(Vec::new()).unwrap().devices.len(), 0);
    }
    #[test]
    fn active_input_lists_reject_ambiguous_uids_wrong_kind_oversized_and_nul_metadata() {
        assert!(
            available(vec![
                port(Kind::Input, "same", false),
                port(Kind::Input, "same", false)
            ])
            .is_err()
        );
        assert!(available(vec![port(Kind::Output, "output", false)]).is_err());
        assert!(
            available(
                (0..MAX_PER_KIND + 1)
                    .map(|n| port(Kind::Input, &n.to_string(), false))
                    .collect()
            )
            .is_err()
        );
        for field in 0..3 {
            for text in ["bad\0text".into(), "😀".repeat(MAX_TEXT / 2 + 1)] {
                let mut p = port(Kind::Input, "id", false);
                match field {
                    0 => p.uid = text,
                    1 => p.name = text,
                    _ => p.port_type = text,
                }
                assert!(available(vec![p]).is_err());
            }
        }
    }
}
