//! Take marker settings (Paul 04.12.): names and shortcuts of markers A/B/C
//! per device, stored as `markers.json` in the native profile. Defaults:
//! A "Schnitt" on S, B "Interessant" on I, C optional and off.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Studio keys that stay fixed: M microphone, V camera, 1/2 layouts.
const RESERVED: [&str; 4] = ["M", "V", "1", "2"];
pub const KINDS: [char; 3] = ['A', 'B', 'C'];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkerSetting {
    pub name: String,
    pub key: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkerSettings {
    pub markers: [MarkerSetting; 3],
    pub c_enabled: bool,
}
impl Default for MarkerSettings {
    fn default() -> Self {
        let m = |name: &str, key: &str| MarkerSetting {
            name: name.into(),
            key: key.into(),
        };
        Self {
            markers: [m("Schnitt", "S"), m("Interessant", "I"), m("Marker C", "C")],
            c_enabled: false,
        }
    }
}
impl MarkerSettings {
    pub fn enabled(&self, index: usize) -> bool {
        index < 2 || (index == 2 && self.c_enabled)
    }
    /// Names 1-40 characters, shortcuts parseable, distinct among enabled
    /// markers and never one of the fixed studio keys.
    pub fn validated(mut self) -> Result<Self, String> {
        let mut used: Vec<String> = Vec::new();
        for (index, marker) in self.markers.iter_mut().enumerate() {
            let label = KINDS[index];
            marker.name = marker.name.trim().chars().filter(|c| !c.is_control()).collect();
            if marker.name.is_empty() || marker.name.chars().count() > 40 {
                return Err(format!("Marker {label}: Name mit 1 bis 40 Zeichen angeben."));
            }
            marker.key = parse_key(&marker.key).map_err(|e| format!("Marker {label}: {e}"))?;
            if marker.key.is_empty() || !(index < 2 || self.c_enabled) {
                continue;
            }
            if RESERVED.contains(&marker.key.as_str()) {
                return Err(format!(
                    "Marker {label}: Taste {} ist schon belegt (M Mikrofon, V Kamera, 1/2 Ansicht).",
                    marker.key
                ));
            }
            if used.contains(&marker.key) {
                return Err(format!("Marker {label}: Taste {} ist doppelt vergeben.", marker.key));
            }
            used.push(marker.key.clone());
        }
        Ok(self)
    }
}

/// "s", "strg+k", "Ctrl + Shift + 3" → "S", "Strg+K", "Strg+Umschalt+3".
/// Empty input means no shortcut.
pub fn parse_key(input: &str) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(String::new());
    }
    let parts: Vec<&str> = input.split('+').map(str::trim).collect();
    let (key, modifiers) = parts.split_last().ok_or("Taste angeben.")?;
    let mut chars = key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return Err("Genau eine Taste angeben, z. B. „S“ oder „Strg+K“.".into());
    };
    if c.is_whitespace() || c.is_control() {
        return Err("Genau eine Taste angeben, z. B. „S“ oder „Strg+K“.".into());
    }
    let (mut ctrl, mut alt, mut shift) = (false, false, false);
    for modifier in modifiers {
        match modifier.to_lowercase().as_str() {
            "strg" | "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "umschalt" | "shift" => shift = true,
            other => return Err(format!("Unbekannte Zusatztaste „{other}“ (Strg, Alt, Umschalt).")),
        }
    }
    Ok(canonical(c, ctrl, alt, shift))
}
fn canonical(key: char, ctrl: bool, alt: bool, shift: bool) -> String {
    let mut out = String::new();
    for (on, name) in [(ctrl, "Strg+"), (alt, "Alt+"), (shift, "Umschalt+")] {
        if on {
            out.push_str(name);
        }
    }
    out.extend(key.to_uppercase());
    out
}
/// The marker a key press triggers. Shift that only produced an upper-case
/// letter does not count as a modifier.
pub fn match_key(
    settings: &MarkerSettings,
    text: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
) -> Option<usize> {
    let mut chars = text.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return None;
    };
    if c.is_control() {
        return None;
    }
    // Shift alone on a letter only changed its case.
    let shift = shift && !(c.is_alphabetic() && !ctrl && !alt);
    let pressed = canonical(c, ctrl, alt, shift);
    (0..3).find(|&i| settings.enabled(i) && settings.markers[i].key == pressed)
}

fn path(profile: &Path) -> PathBuf {
    profile.join("markers.json")
}
pub fn load(profile: &Path) -> MarkerSettings {
    std::fs::read(path(profile))
        .ok()
        .and_then(|data| serde_json::from_slice::<MarkerSettings>(&data).ok())
        .and_then(|s| s.validated().ok())
        .unwrap_or_default()
}
pub fn save(profile: &Path, settings: &MarkerSettings) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(settings).map_err(|_| "Marker nicht speicherbar.".to_string())?;
    let target = path(profile);
    let temp = target.with_extension("json.tmp");
    std::fs::create_dir_all(profile)
        .and_then(|_| std::fs::write(&temp, data))
        .and_then(|_| std::fs::rename(&temp, &target))
        .map_err(|_| "Marker-Einstellungen konnten nicht gespeichert werden.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_parse_conflicts_and_key_matching() {
        let d = MarkerSettings::default();
        assert_eq!(d.clone().validated().unwrap(), d);
        assert_eq!(parse_key(" strg + k ").unwrap(), "Strg+K");
        assert_eq!(parse_key("ctrl+shift+3").unwrap(), "Strg+Umschalt+3");
        assert_eq!(parse_key("").unwrap(), "");
        assert!(parse_key("SS").is_err());
        assert!(parse_key("Hyper+K").is_err());
        let mut s = d.clone();
        s.markers[1].key = "m".into();
        assert!(s.validated().unwrap_err().contains("schon belegt"));
        let mut s = d.clone();
        s.markers[1].key = "s".into();
        assert!(s.validated().unwrap_err().contains("doppelt"));
        // C is off by default: its key may repeat until it is enabled.
        let mut s = d.clone();
        s.markers[2].key = "S".into();
        assert!(s.clone().validated().is_ok());
        s.c_enabled = true;
        assert!(s.validated().is_err());
        let mut s = d.clone();
        s.markers[0].name = "  ".into();
        assert!(s.validated().is_err());
        // Matching: plain letters either case, modifiers must match, C only when on.
        assert_eq!(match_key(&d, "s", false, false, false), Some(0));
        assert_eq!(match_key(&d, "I", false, false, true), Some(1));
        assert_eq!(match_key(&d, "s", true, false, false), None);
        assert_eq!(match_key(&d, "c", false, false, false), None);
        let mut s = d.clone();
        s.c_enabled = true;
        s.markers[2].key = "Strg+K".into();
        assert_eq!(match_key(&s, "k", true, false, false), Some(2));
        assert_eq!(match_key(&s, "k", false, false, false), None);
        assert_eq!(match_key(&d, "m", false, false, false), None);
    }
    #[test]
    fn settings_round_trip_and_fall_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), MarkerSettings::default());
        let mut s = MarkerSettings::default();
        s.markers[0].name = "Cut".into();
        s.c_enabled = true;
        save(dir.path(), &s).unwrap();
        assert_eq!(load(dir.path()), s);
        std::fs::write(dir.path().join("markers.json"), b"{broken").unwrap();
        assert_eq!(load(dir.path()), MarkerSettings::default());
    }
}
