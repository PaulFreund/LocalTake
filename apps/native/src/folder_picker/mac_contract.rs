//! Small shared contract for AppKit's path/response/entitlement boundary.
//! Tests can exercise these decisions on Windows without loading AppKit.
pub(super) const PATH_BYTES: usize = 32768;
pub(super) const TEXT_UNITS: usize = 4096;

pub(super) use super::super::macos_security::Entitlement;

pub(super) fn allow_path_storage(entitlement: Entitlement) -> Result<(), &'static str> {
    match entitlement {
        Entitlement::Absent | Entitlement::Boolean(false) => Ok(()),
        Entitlement::Boolean(true) => Err(
            "Die Ordnerwahl für eine macOS-Sandbox benötigt dauerhafte Ordnerfreigaben, die noch nicht implementiert sind. Die bisherige Ablage bleibt erhalten.",
        ),
        Entitlement::Unknown => Err(
            "Die macOS-Dateifreigaben konnten nicht bestimmt werden. Die bisherige Ablage bleibt erhalten.",
        ),
    }
}

pub(super) fn accepted(response: isize) -> Result<bool, &'static str> {
    match response {
        1 => Ok(true),
        0 => Ok(false),
        _ => Err(
            "Die macOS-Ordnerauswahl wurde unerwartet beendet. Die bisherige Ablage bleibt erhalten.",
        ),
    }
}

pub(super) fn text_allowed(value: &str) -> bool {
    !value.is_empty() && !value.contains('\0') && value.encode_utf16().count() <= TEXT_UNITS
}

pub(super) fn initial_path(value: &str) -> bool {
    text_allowed(value) && value.starts_with('/') && value.len() < PATH_BYTES
}

pub(super) fn selected_path(
    count: usize,
    file_url: bool,
    converted: bool,
    bytes: &[u8],
) -> Result<String, &'static str> {
    const INVALID: &str = "Bitte genau einen vorhandenen Dateisystemordner auswählen. Die bisherige Ablage bleibt erhalten.";
    if count != 1 || !file_url || !converted || bytes.is_empty() || bytes.len() > PATH_BYTES {
        return Err(INVALID);
    }
    let length = bytes.iter().position(|b| *b == 0).ok_or(INVALID)?;
    let text = std::str::from_utf8(&bytes[..length]).map_err(|_| "Der gewählte Ordnerpfad ist nicht verlustfrei als UTF-8 speicherbar. Die bisherige Ablage bleibt erhalten.")?;
    // The existing profile and export UI store UTF-8 strings. Never replace an
    // unrepresentable filesystem path with a lossy, different path.
    if !text.starts_with('/') || text.encode_utf16().count() > TEXT_UNITS {
        return Err(INVALID);
    }
    Ok(text.into())
}
