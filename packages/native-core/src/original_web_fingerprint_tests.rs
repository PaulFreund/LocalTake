use super::*;

#[test]
fn web_fingerprint_matches_independent_node_json_stringify_vectors() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/web-fingerprint-vectors.json")).unwrap();
    for v in data["vectors"].as_array().unwrap() {
        let expected = v["sha256"].as_str().unwrap();
        assert_eq!(
            format!(
                "{:x}",
                Sha256::digest(v["preimage"].as_str().unwrap().as_bytes())
            ),
            expected
        );
        assert_eq!(
            candidate(
                v["raw"].as_str().unwrap().as_bytes(),
                &AtomicBool::new(false)
            )
            .unwrap(),
            expected,
            "{}",
            v["name"]
        );
    }
}

#[test]
fn web_canonical_profile_matches_node_vectors_with_utf16_keys_and_order_independence() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../testdata/web-canonical-fingerprint-vectors.json"
    ))
    .unwrap();
    for v in data["vectors"].as_array().unwrap() {
        let expected = v["sha256"].as_str().unwrap();
        assert_eq!(
            format!(
                "{:x}",
                Sha256::digest(v["preimage"].as_str().unwrap().as_bytes())
            ),
            expected
        );
        assert_eq!(
            candidate(
                v["raw"].as_str().unwrap().as_bytes(),
                &AtomicBool::new(false)
            )
            .unwrap(),
            expected,
            "{}",
            v["name"]
        );
    }
    assert_ne!(data["welshOrder"], data["ordinalOrder"]);
    assert_eq!(data["vectors"][4]["sha256"], data["vectors"][5]["sha256"]);
}
#[test]
fn web_fingerprint_rejects_unsupported_numbers_keys_and_bounded_work_without_success() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/web-fingerprint-vectors.json")).unwrap();
    let raw = data["vectors"][1]["raw"].as_str().unwrap();
    assert_eq!(
        candidate(raw.as_bytes(), &AtomicBool::new(true)).unwrap_err(),
        OriginalError::Cancelled
    );
    let uppercase = raw.replace(
        "00000000-0000-4000-8000-000000000001",
        "AAAAAAAA-0000-4000-8000-000000000001",
    );
    assert_eq!(
        candidate(uppercase.as_bytes(), &AtomicBool::new(false)).unwrap_err(),
        OriginalError::Unsupported
    );
    let cancel = AtomicBool::new(false);
    let mut out = JsonHash {
        hash: Sha256::new(),
        bytes: 0,
        nodes: 0,
        cancel: &cancel,
        profile: FingerprintProfile::Legacy,
    };
    for s in ["1e400", r#""\ud800""#] {
        let raw: &RawValue = serde_json::from_str(s).unwrap();
        assert_eq!(out.raw(raw, 1).unwrap_err(), OriginalError::Unsupported);
    }
    let deep = format!(
        "{}0{}",
        "[".repeat(MAX_DEPTH + 1),
        "]".repeat(MAX_DEPTH + 1)
    );
    assert_eq!(
        out.raw(serde_json::from_str(&deep).unwrap(), 0)
            .unwrap_err(),
        OriginalError::Limit
    );
    let many = format!("[{}]", vec!["0"; MAX_NODES + 1].join(","));
    assert_eq!(
        out.raw(serde_json::from_str(&many).unwrap(), 0)
            .unwrap_err(),
        OriginalError::Limit
    );
    let large = format!("\"{}\"", "x".repeat(MAX_JSON as usize));
    assert_eq!(
        out.raw(serde_json::from_str(&large).unwrap(), 0)
            .unwrap_err(),
        OriginalError::Limit
    );
}
