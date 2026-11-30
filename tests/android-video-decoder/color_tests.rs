//! JVM product outputs cross the scripted Session boundary into real Rust
//! color/planes/Codec. No Android runtime, hardware codec or JNI is executed.
use super::*;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

fn render(record: &Value, sample: &Value) -> port::Frame {
    let color = planes::color(
        record["standard"].as_i64().unwrap() as i32,
        record["range"].as_i64().unwrap() as i32,
        record["transfer"].as_i64().unwrap() as i32,
        // Recorded device evidence without SPS facts: decoder keys only.
        Color::Unknown,
    );
    let metadata = sample["planes"].as_array().unwrap();
    assert_eq!(metadata.len(), 3);
    let bytes: Vec<Vec<u8>> = metadata
        .iter()
        .map(|p| serde_json::from_value(p["bytes"].clone()).unwrap())
        .collect();
    let p = std::array::from_fn(|i| {
        let m = &metadata[i];
        let position = m["position"].as_u64().unwrap() as usize;
        let limit = m["limit"].as_u64().unwrap() as usize;
        assert!(position < limit && limit <= bytes[i].len());
        planes::Plane {
            bytes: &bytes[i][position..limit],
            row: m["row"].as_u64().unwrap() as usize,
            pixel: m["pixel"].as_u64().unwrap() as usize,
        }
    });
    assert_eq!(sample["visible"], json!([64, 64]));
    assert_eq!(sample["storage"], json!([80, 80]));
    assert_eq!(sample["crop"], json!([8, 8]));
    planes::frame((64, 64), (80, 80), (8, 8), p, color).unwrap()
}
fn oracle(full: bool) -> [u8; 3] {
    let (y, u, v) = if full {
        (
            90.0 / 255.0,
            (100.0 - 128.0) / 255.0,
            (180.0 - 128.0) / 255.0,
        )
    } else {
        (
            (90.0 - 16.0) / 219.0,
            (100.0 - 128.0) / 224.0,
            (180.0 - 128.0) / 224.0,
        )
    };
    [
        y + 1.5748 * v,
        y - 0.187324 * u - 0.468124 * v,
        y + 1.8556 * u,
    ]
    .map(|n: f64| {
        let n = n.clamp(0.0, 1.0);
        let linear = if n < 0.081 {
            n / 4.5
        } else {
            ((n + 0.099) / 1.099).powf(1.0 / 0.45)
        };
        let srgb = if linear <= 0.0031308 {
            12.92 * linear
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
        (srgb * 255.0).round() as u8
    })
}
fn check(record: &Value, frame: &port::Frame) -> Value {
    let known = record["standard"] == 1
        && record["transfer"] == 3
        && (record["range"] == 1 || record["range"] == 2);
    assert_eq!(frame.monochrome, !known);
    assert_eq!(
        (frame.width, frame.height, frame.rgb.len()),
        (64, 64, 64 * 64 * 3)
    );
    let expected = if known {
        oracle(record["range"] == 1)
    } else {
        [90; 3]
    };
    for pixel in frame.rgb.chunks_exact(3) {
        assert!(
            pixel.iter().zip(expected).all(|(v, e)| v.abs_diff(e) <= 3),
            "record {} pixel {:?} expected {:?}",
            record["index"],
            pixel,
            expected
        );
    }
    if !known {
        assert!(frame.rgb.chunks_exact(3).all(|p| p == [90, 90, 90]));
    }
    json!({"index":record["index"],"token":record["token"],"monochrome":frame.monochrome,"pixel":&frame.rgb[..3],"independentFloatExpected":expected})
}
struct BridgeState {
    records: Vec<Value>,
    sample: Value,
    pending: VecDeque<usize>,
    next: usize,
    ready: bool,
    released: Vec<i64>,
    observed: Vec<Value>,
    copied: usize,
    skipped: usize,
    drops: usize,
}
struct Bridge(Arc<Mutex<BridgeState>>);
impl Session for Bridge {
    fn start(&mut self, format: &Format) -> Result<()> {
        assert_eq!((format.width, format.height), (64, 64));
        Ok(())
    }
    fn queue(&mut self, _: &[u8], token: i64) -> Result<bool> {
        let mut s = self.0.lock().unwrap();
        let i = s.next;
        assert_eq!(token, s.records[i]["token"].as_i64().unwrap());
        s.pending.push_back(i);
        s.next += 1;
        Ok(true)
    }
    fn poll(&mut self, select: impl FnOnce(i64) -> Result<bool>) -> Result<Event> {
        let item = {
            let mut s = self.0.lock().unwrap();
            if !s.ready {
                return Ok(Event::Idle);
            }
            s.pending
                .pop_front()
                .map(|i| (s.records[i].clone(), s.sample.clone()))
        };
        let Some((record, sample)) = item else {
            return Ok(Event::Idle);
        };
        let token = record["token"].as_i64().unwrap();
        crate::android_camera_contract::with_release(
            &mut self.0.clone(),
            |shared| {
                if !select(token)? {
                    shared.lock().unwrap().skipped += 1;
                    return Ok(Event::Picture(None));
                }
                let frame = render(&record, &sample);
                let observed = check(&record, &frame);
                let mut s = shared.lock().unwrap();
                s.copied += 1;
                s.observed.push(observed);
                Ok(Event::Picture(Some(frame)))
            },
            |shared| {
                let mut s = shared.lock().unwrap();
                assert!(!s.released.contains(&token));
                s.released.push(token);
                Ok(())
            },
        )
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.0.lock().unwrap().drops += 1;
    }
}

#[test]
#[ignore = "Explicit SDK/JVM product-boundary fixture; synthetic Android APIs and YUV planes, no Android runtime or JNI."]
fn sdk_java_output_metadata_reaches_rust_planes_and_late_tokens() {
    let root = PathBuf::from(
        std::env::var_os("LOCALTAKE_ANDROID_COLOR_ROOT").expect("Fresh owned Java fixture"),
    );
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("android-color-runtime-")
    );
    let path = root.join("java-fixture.json");
    let meta = fs::symlink_metadata(&path).unwrap();
    assert!(meta.is_file() && !meta.is_symlink() && meta.len() < 4 * 1024 * 1024);
    let fixture: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(fixture["androidRuntimeOrJniExecuted"], false);
    assert_eq!(fixture["wrongTypesFailClosed"], 3);
    let records = fixture["records"].as_array().unwrap().clone();
    assert_eq!(records.len(), 12);
    let cases: Vec<_> = records
        .iter()
        .map(|r| check(r, &render(r, &fixture["sample"])))
        .collect();
    let shared = Arc::new(Mutex::new(BridgeState {
        records,
        sample: fixture["sample"].clone(),
        pending: VecDeque::new(),
        next: 0,
        ready: false,
        released: Vec::new(),
        observed: Vec::new(),
        copied: 0,
        skipped: 0,
        drops: 0,
    }));
    let mut codec = Codec::with_session(Bridge(shared.clone()));
    let mut returns = Vec::new();
    for group in 0..4 {
        shared.lock().unwrap().ready = false;
        for j in 0..3 {
            let i = group * 3 + j;
            assert!(
                codec
                    .decode(&unit(i == 0, 700 + i as u32), true)
                    .unwrap()
                    .is_none()
            );
        }
        assert!(codec.needs_poll());
        {
            let mut s = shared.lock().unwrap();
            assert_eq!(s.pending.len(), 3);
            let a = s.pending.pop_front().unwrap();
            let b = s.pending.pop_front().unwrap();
            let c = s.pending.pop_front().unwrap();
            s.pending.extend([c, a, b]);
            s.ready = true;
        }
        let frame = codec.poll(group != 2).unwrap();
        if group == 2 {
            assert!(frame.is_none());
        } else {
            let frame = frame.unwrap();
            let index = group * 3 + 1;
            assert_eq!(frame.timing.unwrap().timestamp, 700 + index as u32);
            returns.push(json!({"record":index,"sourceTimestamp":frame.timing.unwrap().timestamp}));
        }
        assert!(!codec.needs_poll());
        assert!(codec.timing.oldest_received().is_none());
        assert_eq!(shared.lock().unwrap().released.len(), (group + 1) * 3);
    }
    drop(codec);
    let s = shared.lock().unwrap();
    assert_eq!((s.copied, s.skipped, s.drops), (9, 3, 1));
    assert_eq!(s.released.len(), 12);
    let proof = json!({"cases":cases,"normalCodecReturns":returns,"normalCodecObserved":s.observed,"normalCodecReleasedTokens":s.released,"normalCodecCopies":s.copied,"normalCodecSkippedBeforePixels":s.skipped,"normalCodecDropped":s.drops,"allAcceptedTimingConsumed":true,"javaOutputRecordsReusedExact":true,"independentBt709ToSrgbFloatOracle":true,"androidRuntimeOrJniExecuted":false});
    use std::io::Write;
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join("rust-proof.json"))
        .unwrap();
    out.write_all(&serde_json::to_vec_pretty(&proof).unwrap())
        .unwrap();
    out.sync_all().unwrap();
}
