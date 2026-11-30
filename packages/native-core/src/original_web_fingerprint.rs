//! A bounded candidate for the Web inventory's JSON.stringify preimage.
//! Never reserialize typed metadata: that loses property order and raw numbers.
//! Web localeCompare does not record its locale. We try canonical lowercase UUID
//! ordinal keys, and confirm only an exact match to the stored SHA256. A mismatch
//! is not evidence of damaged media or of an unsupported catalog's corruption.
use super::*;
use crate::originals::export_io::check;
use serde::de::{MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use std::{fmt, sync::atomic::AtomicBool};

const MAX_NODES: usize = 250_000;
const MAX_DEPTH: usize = 32;

// Borrow validated JSON subvalues; each immediate container is bounded before
// collecting it. No nested tree, JS engine, global map-order or float feature.
enum Members<'a> {
    Array(Vec<&'a RawValue>),
    Object(Vec<(String, &'a RawValue)>),
}
impl<'de> Deserialize<'de> for Members<'de> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Members<'de>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a bounded JSON container")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut a: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut items = Vec::new();
                while let Some(value) = a.next_element::<&RawValue>()? {
                    if items.len() == MAX_NODES {
                        return Err(serde::de::Error::custom("container limit"));
                    }
                    items.push(value);
                }
                Ok(Members::Array(items))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut a: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut items = Vec::new();
                while let Some(pair) = a.next_entry::<String, &RawValue>()? {
                    if items.len() == MAX_NODES {
                        return Err(serde::de::Error::custom("container limit"));
                    }
                    items.push(pair);
                }
                Ok(Members::Object(items))
            }
        }
        d.deserialize_any(V)
    }
}
struct JsonHash<'a> {
    hash: Sha256,
    bytes: u64,
    nodes: usize,
    cancel: &'a AtomicBool,
    profile: FingerprintProfile,
}
impl JsonHash<'_> {
    fn put(&mut self, bytes: &[u8]) -> Result<()> {
        check(self.cancel)?;
        self.bytes = self
            .bytes
            .checked_add(bytes.len() as u64)
            .ok_or(OriginalError::Limit)?;
        if self.bytes > MAX_JSON {
            return Err(OriginalError::Limit);
        }
        self.hash.update(bytes);
        Ok(())
    }
    fn string(&mut self, value: &str) -> Result<()> {
        // serde's UTF-8/control-character escaping matches JSON.stringify for
        // Unicode scalar strings. Lone UTF-16 surrogates remain unsupported.
        let bytes = serde_json::to_vec(value).map_err(|_| OriginalError::Invalid)?;
        self.put(&bytes)
    }
    fn raw(&mut self, value: &RawValue, depth: usize) -> Result<()> {
        check(self.cancel)?;
        self.nodes += 1;
        if depth > MAX_DEPTH || self.nodes > MAX_NODES {
            return Err(OriginalError::Limit);
        }
        let raw = value.get();
        match raw.as_bytes()[0] {
            b'"' => self.string(
                &serde_json::from_str::<String>(raw).map_err(|_| OriginalError::Unsupported)?,
            ),
            b'n' | b't' | b'f' => self.put(raw.as_bytes()),
            b'[' | b'{' => {
                let members: Members<'_> =
                    serde_json::from_str(raw).map_err(|_| OriginalError::Limit)?;
                match members {
                    Members::Array(items) => self.array(&items, depth),
                    Members::Object(items) => {
                        // JSON.parse keeps the first insertion position and the
                        // last value for a duplicate key. Integer-index keys
                        // are then emitted numerically before other keys.
                        let mut positions: BTreeMap<String, usize> = BTreeMap::new();
                        let mut unique: Vec<(String, &RawValue)> = Vec::new();
                        for (key, value) in items {
                            check(self.cancel)?;
                            if let Some(&i) = positions.get(&key) {
                                unique[i].1 = value;
                            } else {
                                positions.insert(key.clone(), unique.len());
                                unique.push((key, value));
                            }
                        }
                        unique.sort_by(|a, b| match self.profile {
                            FingerprintProfile::Canonical => {
                                a.0.encode_utf16().cmp(b.0.encode_utf16())
                            }
                            FingerprintProfile::Legacy => match (index(&a.0), index(&b.0)) {
                                (Some(a), Some(b)) => a.cmp(&b),
                                (Some(_), None) => std::cmp::Ordering::Less,
                                (None, Some(_)) => std::cmp::Ordering::Greater,
                                (None, None) => std::cmp::Ordering::Equal,
                            },
                        });
                        self.put(b"{")?;
                        for (i, (key, value)) in unique.iter().enumerate() {
                            if i != 0 {
                                self.put(b",")?;
                            }
                            self.string(key)?;
                            self.put(b":")?;
                            self.raw(value, depth + 1)?;
                        }
                        self.put(b"}")
                    }
                }
            }
            _ => {
                // Parse the original token directly to binary64; serde_json's
                // ordinary typed/Value number representation is not used here.
                let number: f64 = raw.parse().map_err(|_| OriginalError::Unsupported)?;
                if !number.is_finite() {
                    return Err(OriginalError::Unsupported);
                }
                self.put(ryu_js::Buffer::new().format_finite(number).as_bytes())
            }
        }
    }
    fn array(&mut self, items: &[&RawValue], depth: usize) -> Result<()> {
        self.put(b"[")?;
        for (i, value) in items.iter().enumerate() {
            if i != 0 {
                self.put(b",")?;
            }
            self.raw(value, depth + 1)?;
        }
        self.put(b"]")
    }
}
fn index(key: &str) -> Option<u32> {
    let n: u32 = key.parse().ok()?;
    (n != u32::MAX && n.to_string() == key).then_some(n)
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCatalog<'a> {
    #[serde(borrow)]
    inventory: &'a RawValue,
    #[serde(default)]
    fingerprint_profile: FingerprintProfile,
}
#[derive(Deserialize)]
struct RawInventory<'a> {
    #[serde(borrow)]
    recording: &'a RawValue,
    #[serde(borrow)]
    tracks: Vec<&'a RawValue>,
    #[serde(borrow)]
    segments: Vec<&'a RawValue>,
    complete: bool,
    #[serde(borrow)]
    issues: &'a RawValue,
    #[serde(borrow)]
    warnings: Option<&'a RawValue>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrackKey {
    epoch_id: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SegmentKey {
    track_id: String,
    epoch_id: String,
    sequence: u64,
}
fn uuid_key(raw: &str) -> Result<()> {
    let id = Uuid::parse_str(raw).map_err(|_| OriginalError::Unsupported)?;
    if id.to_string() != raw {
        return Err(OriginalError::Unsupported);
    }
    Ok(())
}
pub(crate) fn candidate(raw: &[u8], cancel: &AtomicBool) -> Result<String> {
    check(cancel)?;
    if raw.len() as u64 > MAX_JSON {
        return Err(OriginalError::Limit);
    }
    let c: RawCatalog<'_> = serde_json::from_slice(raw).map_err(|_| OriginalError::Invalid)?;
    let inventory: RawInventory<'_> =
        serde_json::from_str(c.inventory.get()).map_err(|_| OriginalError::Invalid)?;
    if inventory.tracks.len() > 64 || inventory.segments.len() > 100_000 {
        return Err(OriginalError::Limit);
    }
    let mut tracks = Vec::new();
    for raw in inventory.tracks {
        check(cancel)?;
        let key: TrackKey = serde_json::from_str(raw.get()).map_err(|_| OriginalError::Invalid)?;
        uuid_key(&key.epoch_id)?;
        tracks.push((key.epoch_id, raw));
    }
    let mut segments = Vec::new();
    for raw in inventory.segments {
        check(cancel)?;
        let key: SegmentKey =
            serde_json::from_str(raw.get()).map_err(|_| OriginalError::Invalid)?;
        uuid_key(&key.track_id)?;
        uuid_key(&key.epoch_id)?;
        if key.sequence > JS_INTEGER {
            return Err(OriginalError::Unsupported);
        }
        segments.push((
            format!("{}/{}/{}", key.track_id, key.epoch_id, key.sequence),
            raw,
        ));
    }
    // Stable string-key sort, including sequence 10 before 2. No claim that an
    // unrecorded browser locale's collation always equals this candidate.
    tracks.sort_by(|a, b| a.0.cmp(&b.0));
    segments.sort_by(|a, b| a.0.cmp(&b.0));
    check(cancel)?;
    let mut out = JsonHash {
        hash: Sha256::new(),
        bytes: 0,
        nodes: 0,
        cancel,
        profile: c.fingerprint_profile,
    };
    if c.fingerprint_profile == FingerprintProfile::Canonical {
        #[derive(Serialize)]
        struct Body<'a> {
            recording: &'a RawValue,
            tracks: Vec<&'a RawValue>,
            segments: Vec<&'a RawValue>,
            complete: bool,
            issues: &'a RawValue,
            warnings: &'a RawValue,
        }
        let body = Body {
            recording: inventory.recording,
            tracks: tracks.iter().map(|t| t.1).collect(),
            segments: segments.iter().map(|t| t.1).collect(),
            complete: inventory.complete,
            issues: inventory.issues,
            warnings: inventory
                .warnings
                .unwrap_or(serde_json::from_str("[]").map_err(|_| OriginalError::Invalid)?),
        };
        // Borrowed raw subvalues appear once. This temporary preimage is bounded
        // by the already bounded source plus the small fixed body envelope.
        let json = serde_json::to_vec(&body).map_err(|_| OriginalError::Invalid)?;
        if json.len() as u64 > MAX_JSON {
            return Err(OriginalError::Limit);
        }
        out.raw(
            serde_json::from_slice(&json).map_err(|_| OriginalError::Invalid)?,
            0,
        )?;
        return Ok(format!("{:x}", out.hash.finalize()));
    }
    out.put(b"{\"recording\":")?;
    out.raw(inventory.recording, 1)?;
    out.put(b",\"tracks\":")?;
    out.array(&tracks.iter().map(|t| t.1).collect::<Vec<_>>(), 1)?;
    out.put(b",\"segments\":")?;
    out.array(&segments.iter().map(|t| t.1).collect::<Vec<_>>(), 1)?;
    out.put(if inventory.complete {
        b",\"complete\":true"
    } else {
        b",\"complete\":false"
    })?;
    out.put(b",\"issues\":")?;
    out.raw(inventory.issues, 1)?;
    out.put(b",\"warnings\":")?;
    if let Some(warnings) = inventory.warnings {
        out.raw(warnings, 1)?;
    } else {
        out.put(b"[]")?;
    }
    out.put(b"}")?;
    Ok(format!("{:x}", out.hash.finalize()))
}

#[cfg(test)]
#[path = "original_web_fingerprint_tests.rs"]
mod tests;
