//! Explicit generated-media probe of the actual shared Apple receive adapter.
//! No capture, window, audio device, network or original store is opened here.
use super::*;
use crate::video_display::Decoder as _;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread::{self, ThreadId},
    time::{Duration, Instant},
};

struct Log {
    owner: ThreadId,
    starts: usize,
    pixels: usize,
    owned: usize,
    relinquished: usize,
    sessions_closed: usize,
    outputs: Vec<Value>,
}
impl Log {
    fn check(&self) {
        assert_eq!(self.owner, thread::current().id());
    }
}
struct Picture {
    image: Option<Image>,
    log: Arc<Mutex<Log>>,
}
impl Drop for Picture {
    fn drop(&mut self) {
        // Both the skipped-image path and the pixels path relinquish one
        // actual Image owner. This counts Rust owners, not hidden SDK refs.
        drop(self.image.take());
        let mut log = self.log.lock().unwrap();
        log.check();
        log.relinquished += 1;
    }
}
struct Observed {
    inner: Native,
    log: Arc<Mutex<Log>>,
}
impl Drop for Observed {
    fn drop(&mut self) {
        let registration = self.inner.registration.take();
        let present = registration.is_some();
        // Use the real Registration destructor: wait, invalidate, CF release.
        drop(registration);
        let mut log = self.log.lock().unwrap();
        log.check();
        log.sessions_closed += usize::from(present);
    }
}
impl Session for Observed {
    type Picture = Picture;
    fn start(&mut self, format: &Format) -> Result<()> {
        self.log.lock().unwrap().check();
        self.inner.start(format)?;
        self.log.lock().unwrap().starts += 1;
        Ok(())
    }
    fn decode(&mut self, avc: &[u8], token: i64) -> Result<Output<Picture>> {
        self.log.lock().unwrap().check();
        let output = self.inner.decode(avc, token)?;
        let raw = output.picture.0.raw();
        let pts = output.pts.hns().unwrap();
        // No timestamp substitution: inspect the actual VT callback's CMTime.
        assert_eq!(pts, token);
        assert!(
            output.duration == MediaTime::default()
                || output.duration.hns().ok() == Some(timing::STEP)
        );
        let geometry = unsafe {
            json!({
                "width":CVPixelBufferGetWidth(raw),"height":CVPixelBufferGetHeight(raw),
                "pixelFormat":CVPixelBufferGetPixelFormatType(raw),
                "planes":CVPixelBufferGetPlaneCount(raw),
                "yStride":CVPixelBufferGetBytesPerRowOfPlane(raw,0),
                "uvStride":CVPixelBufferGetBytesPerRowOfPlane(raw,1),
                "dataSize":CVPixelBufferGetDataSize(raw)
            })
        };
        assert_eq!(geometry["pixelFormat"], json!(NV12));
        assert_eq!(geometry["planes"], 2);
        let mut log = self.log.lock().unwrap();
        log.owned += 1;
        log.outputs.push(json!({
            "inputToken":token,"outputToken":pts,
            "durationHns":output.duration.hns().ok(),
            "durationUnspecified":output.duration==MediaTime::default(),
            "geometry":geometry,"actualColor":format!("{:?}",color(raw, &[]))
        }));
        drop(log);
        Ok(Output {
            picture: Picture {
                image: Some(output.picture),
                log: self.log.clone(),
            },
            pts: output.pts,
            duration: output.duration,
        })
    }
    fn pixels(&mut self, mut picture: Picture, format: &Format) -> Result<port::Frame> {
        {
            let mut log = self.log.lock().unwrap();
            log.check();
            log.pixels += 1;
        }
        let image = picture.image.take().unwrap();
        self.inner.pixels(image, format)
    }
}
fn observed() -> (Codec<Observed>, Arc<Mutex<Log>>) {
    let log = Arc::new(Mutex::new(Log {
        owner: thread::current().id(),
        starts: 0,
        pixels: 0,
        owned: 0,
        relinquished: 0,
        sessions_closed: 0,
        outputs: Vec::new(),
    }));
    let decoder = Codec::with_session(Observed {
        inner: Native {
            registration: None,
            _owner: PhantomData,
        },
        log: log.clone(),
    });
    (decoder, log)
}
fn input(value: &Value, stale: bool) -> port::Unit {
    let bytes: Vec<u8> = serde_json::from_value(value["data"].clone()).unwrap();
    assert!(!bytes.is_empty() && bytes.len() <= port::MAX_UNIT);
    let timestamp = u32::try_from(value["timestamp"].as_u64().unwrap()).unwrap();
    port::Unit {
        timestamp,
        bytes,
        key: value["key"].as_bool().unwrap(),
        // The saved payload has no negotiated RTCP/CNAME map. Preserve None.
        sender_time: None,
        received: if stale {
            Instant::now() - Duration::from_secs(2)
        } else {
            Instant::now()
        },
    }
}
fn replay(case: &Value, mixed_skip: bool) -> Value {
    let units = case["units"].as_array().unwrap();
    assert_eq!(units.len(), 16);
    let (mut decoder, log) = observed();
    let mut frames = Vec::new();
    let mut hidden = 0;
    let mut stale = 0;
    for (index, value) in units.iter().enumerate() {
        let hidden_now = mixed_skip && index % 4 == 1;
        let stale_now = mixed_skip && index % 4 == 2;
        let unit = input(value, stale_now);
        let frame = decoder.decode(&unit, !hidden_now).unwrap();
        assert!(decoder.timing.oldest_received().is_none());
        if hidden_now || stale_now {
            assert!(frame.is_none());
            hidden += usize::from(hidden_now);
            stale += usize::from(stale_now);
            continue;
        }
        let frame = frame.expect("Fresh display input has an actual decoded image");
        assert_eq!((frame.width, frame.height), (320, 180));
        assert_eq!(frame.rgb.len(), 320 * 180 * 3);
        let stamp = frame.timing.as_ref().unwrap();
        assert_eq!(stamp.timestamp, unit.timestamp);
        assert_eq!(stamp.sender_time, unit.sender_time);
        assert_eq!(stamp.received, unit.received);
        let actual_color = log.lock().unwrap().outputs.last().unwrap()["actualColor"].clone();
        assert_eq!(frame.monochrome, actual_color == "Unknown");
        if frame.monochrome {
            assert!(
                frame
                    .rgb
                    .chunks_exact(3)
                    .all(|p| p[0] == p[1] && p[1] == p[2])
            );
        }
        let at = ((frame.height / 4 * frame.width + frame.width / 4) * 3) as usize;
        let expected: Vec<u8> = serde_json::from_value(case["rgb"].clone()).unwrap();
        if !frame.monochrome {
            assert!(
                frame.rgb[at..at + 3]
                    .iter()
                    .zip(&expected)
                    .all(|(v, e)| v.abs_diff(*e) <= 8),
                "Actual VT pixel matches generated canvas oracle: {:?} versus {expected:?}",
                &frame.rgb[at..at + 3]
            );
        }
        frames.push(json!({"index":index,"timestamp":stamp.timestamp,
            "senderTime":format!("{:?}",stamp.sender_time),"pixel":&frame.rgb[at..at+3],
            "expectedGeneratedSrgb":expected,"monochrome":frame.monochrome}));
    }
    assert_eq!(frames.len(), if mixed_skip { 8 } else { 16 });
    assert_eq!(
        decoder.format.as_ref().map(|f| (f.width, f.height)),
        Some((320, 180))
    );
    assert!(!decoder.failed);
    drop(decoder);
    let log = log.lock().unwrap();
    assert_eq!((log.starts, log.sessions_closed), (1, 1));
    assert_eq!((log.owned, log.relinquished), (16, 16));
    assert_eq!(log.pixels, frames.len());
    json!({"label":case["label"],"mixedSkip":mixed_skip,"inputs":16,
        "frames":frames,"hiddenBeforePixelCopy":hidden,"staleBeforePixelCopy":stale,
        "starts":log.starts,"sessionsClosed":log.sessions_closed,
        "imageOwners":log.owned,"imageOwnersRelinquished":log.relinquished,
        "pixelCalls":log.pixels,"outputs":log.outputs,
        "hardwareRequiredAndTypedConfirmation":true,"allProcessingTokensConsumed":true})
}

#[test]
#[ignore = "Explicit actual Mac VideoToolbox probe; pinned generated WebRTC media only."]
fn actual_generated_h264_tokens_pixels_skip_and_teardown() {
    let root = PathBuf::from(
        std::env::var_os("LOCALTAKE_APPLE_DECODER_ROOT")
            .expect("Fresh explicitly owned fixture root"),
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
            .starts_with("apple-decoder-runtime-")
    );
    let path = root.join("web-input.json");
    let meta = fs::symlink_metadata(&path).unwrap();
    assert!(meta.is_file() && !meta.is_symlink() && meta.len() < 1024 * 1024);
    let source: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(source["generatedCanvasOnly"], true);
    assert_eq!(source["ownLoopbackOnly"], true);
    assert_eq!(source["actualWebRtcEncoderAndBrowserDecoder"], true);
    let cases = source["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    let results: Vec<Value> = cases
        .iter()
        .flat_map(|c| [replay(c, false), replay(c, true)])
        .collect();
    let (mut rejected, log) = observed();
    let mut bad = input(&cases[0]["units"][0], false);
    bad.bytes.truncate(4);
    assert!(rejected.decode(&bad, true).is_err());
    assert!(
        rejected
            .decode(&input(&cases[0]["units"][0], false), true)
            .is_err()
    );
    drop(rejected);
    let log = log.lock().unwrap();
    assert_eq!(
        (log.starts, log.owned, log.pixels, log.sessions_closed),
        (0, 0, 0, 0)
    );
    let proof = json!({"cases":results,"actualVideoToolboxHardwareDecode":true,
        "actualProductionNativeAndCommonCodec":true,"generatedInputs":64,
        "imageOwners":64,"imageOwnersRelinquished":64,"pixelCalls":48,
        "hiddenBeforePixelCopy":8,"staleBeforePixelCopy":8,
        "starts":4,"sessionsClosed":4,"pendingProcessingTokens":0,
        "invalidInputRejectedBeforeSessionAndSticky":true,
        "ownerCountsAreRustOwnersNotAllSdkReferences":true,
        "noPhysicalDisplayIosDeviceCaptureAudioNetworkOriginalStore":true});
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(root.join("native-proof.json"))
        .unwrap();
    out.write_all(&serde_json::to_vec_pretty(&proof).unwrap())
        .unwrap();
    println!(
        "Actual Apple receive decoder: 64 inputs, 48 pixel copies, 16 skips, four session teardowns"
    );
}
