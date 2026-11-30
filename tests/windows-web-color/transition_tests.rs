//! Actual MFT transitions. Only this controlled fixture rewrites SPS metadata.
use super::*;
use std::time::Duration;

fn input(value: &Value) -> port::Unit {
    port::Unit {
        bytes: serde_json::from_value(value["data"].clone()).unwrap(),
        timestamp: u32::try_from(value["timestamp"].as_u64().unwrap()).unwrap(),
        key: value["key"].as_bool().unwrap(),
        sender_time: None,
        received: Instant::now(),
    }
}

// A real accepted input is deliberately held without ProcessOutput. The
// production decoder then meets and handles actual MF_E_NOTACCEPTING.
fn input_sample(unit: &port::Unit, token: i64) -> IMFSample {
    let sample = sample(unit.bytes.len() as u32, 0).unwrap();
    let buffer = unsafe { sample.GetBufferByIndex(0) }.unwrap();
    let (mut pointer, mut capacity) = (std::ptr::null_mut(), 0);
    unsafe { buffer.Lock(&mut pointer, Some(&mut capacity), None) }.unwrap();
    {
        let _lock = Locked(&buffer);
        assert!(!pointer.is_null() && capacity as usize >= unit.bytes.len());
        unsafe { std::ptr::copy_nonoverlapping(unit.bytes.as_ptr(), pointer, unit.bytes.len()) };
    }
    unsafe { buffer.SetCurrentLength(unit.bytes.len() as u32) }.unwrap();
    unsafe { sample.SetSampleTime(token) }.unwrap();
    unsafe { sample.SetSampleDuration(crate::video_display::timing::STEP) }.unwrap();
    sample
}

fn staged_input(
    decoder: &mut Decoder,
    unit: &port::Unit,
) -> std::result::Result<i64, ::windows::core::Error> {
    let token = decoder.timing.input_time().unwrap();
    let sample = input_sample(unit, token);
    unsafe { decoder.transform.ProcessInput(decoder.input, &sample, 0) }?;
    let mut source = decoder.colors.current();
    for nal in video_encoder::nals(&unit.bytes).unwrap() {
        if nal[0] & 31 == 7 {
            assert_eq!(
                localtake_native_core::h264_receive::dimensions(nal).unwrap(),
                (320, 180)
            );
            source = color::sps(nal);
        }
    }
    decoder.timing.accepted(token, unit).unwrap();
    decoder.colors.accepted(token, source).unwrap();
    Ok(token)
}

fn check_frame(decoder: &Decoder, frame: &port::Frame, phases: &[Value]) -> Value {
    assert_eq!((frame.width, frame.height), (320, 180));
    assert_eq!(frame.rgb.len(), 320 * 180 * 3);
    let stamp = frame.timing.unwrap();
    let phase = phases
        .iter()
        .find(|p| {
            p["units"]
                .as_array()
                .unwrap()
                .iter()
                .any(|u| u["timestamp"] == stamp.timestamp)
        })
        .expect("actual output timestamp has one source phase");
    let expected = phase["diagnostic"].as_bool().unwrap();
    assert_eq!(frame.monochrome, expected, "{}", phase["name"]);
    let pixel = &frame.rgb[((180 / 4 * 320 + 320 / 4) * 3)..][..3];
    if expected {
        assert!(
            frame
                .rgb
                .chunks_exact(3)
                .all(|p| p[0] == p[1] && p[1] == p[2])
        );
    } else {
        let rgb: Vec<u8> = serde_json::from_value(phase["rgb"].clone()).unwrap();
        assert!(pixel.iter().zip(rgb).all(|(v, e)| v.abs_diff(e) <= 8));
    }
    let actual = unsafe { decoder.transform.GetOutputCurrentType(decoder.output) }.unwrap();
    json!({"timestamp":stamp.timestamp,"pixel":pixel,"monochrome":frame.monochrome,"actualOutputType":media(&actual),"currentSourceColor":format!("{:?}",decoder.colors.current()),"sourcePhase":phase["name"],"expectedSourceColor":phase["sourceColor"]})
}

// Observe one actual OS output using the same production format, timing,
// source-color resolution and pixel conversion as Decoder::drain. This keeps
// every delayed output visible to assertions instead of retaining only the last.
fn observed_output(decoder: &mut Decoder) -> Option<port::Frame> {
    for _ in 0..8 {
        let info = unsafe { decoder.transform.GetOutputStreamInfo(decoder.output) }.unwrap();
        assert!(info.cbSize as usize <= MAX_BUFFER);
        let provided = info.dwFlags
            & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32
                | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0 as u32)
            != 0;
        let mut out = Output(MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: decoder.output,
            pSample: ManuallyDrop::new(if provided {
                None
            } else {
                Some(sample(info.cbSize, info.cbAlignment).unwrap())
            }),
            ..Default::default()
        });
        let mut status = 0;
        match unsafe {
            decoder
                .transform
                .ProcessOutput(0, std::slice::from_mut(&mut out.0), &mut status)
        } {
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return None,
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                decoder.format = Some(output_type(&decoder.transform, decoder.output).unwrap());
                continue;
            }
            result => result.unwrap(),
        }
        assert_eq!(status, 0);
        assert_eq!(out.0.dwStatus & 0x300, 0);
        let sample = out.0.pSample.as_ref().unwrap();
        let token = unsafe { sample.GetSampleTime() }.unwrap();
        let timing = decoder.timing.output(token).unwrap();
        let source = decoder.colors.output(token).unwrap();
        assert!(timing.fresh(Instant::now()));
        let mut format = decoder.format.unwrap();
        format.color = color::resolve(format.color, format.missing_transfer, source);
        let mut frame = pixels(sample, format).unwrap();
        frame.timing = Some(timing);
        return Some(frame);
    }
    panic!("bounded actual output format changes");
}
fn consumed(decoder: &mut Decoder, tokens: &[i64]) {
    for token in tokens {
        assert!(decoder.timing.output(*token).is_err());
        assert!(decoder.colors.output(*token).is_err());
    }
}
fn normal(phases: &[Value]) -> Value {
    let mut decoder = Decoder::new().unwrap();
    let mut proof = Vec::new();
    let mut all = Vec::new();
    let mut skipped = 0;
    for (p, phase) in phases.iter().enumerate() {
        let units = phase["units"].as_array().unwrap();
        assert_eq!(units.len(), 16);
        let mut frames = Vec::new();
        let mut tokens = Vec::new();
        let mut calls = Vec::new();
        for (i, value) in units.iter().enumerate() {
            let unit = input(value);
            let token = decoder.timing.input_time().unwrap();
            let display = i % 4 != if p % 2 == 1 { 0 } else { 2 };
            let frame = decoder.decode(&unit, display).unwrap();
            assert_eq!(
                format!("{:?}", decoder.colors.current()),
                phase["sourceColor"].as_str().unwrap()
            );
            if !display {
                skipped += 1;
                assert!(frame.is_none());
            }
            if let Some(frame) = frame {
                frames.push(check_frame(&decoder, &frame, phases));
            }
            calls.push(json!({"timestamp":unit.timestamp,"display":display}));
            tokens.push(token);
            all.push(token);
        }
        assert_eq!(frames.len(), 12);
        consumed(&mut decoder, &tokens);
        proof.push(json!({"name":phase["name"],"sps":phase["sps"],"frames":frames,"tokens":tokens,"calls":calls}));
    }
    assert!(decoder.drain(true).unwrap().is_none());
    assert!(decoder.timing.oldest_received().is_none());
    consumed(&mut decoder, &all);
    json!({"phases":proof,"acceptedUnits":all.len(),"displayFalseCalls":skipped,"productionDecodeAndDrain":true,"singleDecoder":true})
}
fn delayed(phases: &[Value]) -> Value {
    let mut decoder = Decoder::new().unwrap();
    decoder.start(320, 180).unwrap();
    let values: Vec<_> = phases
        .iter()
        .flat_map(|p| p["units"].as_array().unwrap())
        .collect();
    let mut all = Vec::new();
    let mut proof = Vec::new();
    let mut skipped = 0;
    let mut pressure = 0;
    let mut mismatch = 0;
    let mut shown = 0;
    let mut skip_calls = 0;
    for (batch, values) in values.chunks(5).enumerate() {
        let mut pending = Vec::new();
        let mut accepted = Vec::new();
        let mut frames = Vec::new();
        for value in values {
            let unit = input(value);
            let token = match staged_input(&mut decoder, &unit) {
                Ok(token) => token,
                Err(error) => {
                    assert_eq!(error.code(), MF_E_NOTACCEPTING);
                    pressure += 1;
                    while let Some(frame) = observed_output(&mut decoder) {
                        frames.push(check_frame(&decoder, &frame, phases));
                    }
                    consumed(&mut decoder, &pending);
                    pending.clear();
                    staged_input(&mut decoder, &unit).unwrap()
                }
            };
            accepted.push(json!({"timestamp":unit.timestamp,"token":token,"sourceColor":format!("{:?}",decoder.colors.current())}));
            pending.push(token);
            all.push(token);
        }
        assert!(pending.len() <= 5);
        std::thread::sleep(Duration::from_millis(20));
        let skip = batch % 4 == 3;
        if skip {
            // Exercise the actual production skip path, consuming every token.
            assert!(decoder.drain(false).unwrap().is_none());
            skipped += pending.len();
            skip_calls += 1;
        } else {
            while let Some(frame) = observed_output(&mut decoder) {
                frames.push(check_frame(&decoder, &frame, phases));
            }
        }
        consumed(&mut decoder, &pending);
        mismatch += frames
            .iter()
            .filter(|f| f["currentSourceColor"] != f["expectedSourceColor"])
            .count();
        shown += frames.len();
        proof.push(json!({"batch":batch,"accepted":accepted,"productionDrainSkipped":skip,"skippedOutputs":if skip {pending.len()} else {0},"frames":frames}));
    }
    assert_eq!(all.len(), 144);
    assert_eq!(shown + skipped, 144);
    assert!(mismatch > 0);
    assert!(skip_calls > 0);
    assert!(decoder.drain(false).unwrap().is_none());
    assert!(decoder.timing.oldest_received().is_none());
    consumed(&mut decoder, &all);
    json!({"batches":proof,"acceptedUnits":all.len(),"displayedFrames":shown,"normalDrainSkippedOutputs":skipped,"normalDrainSkipCalls":skip_calls,"actualBackpressureTransitions":pressure,"outputsWithDifferentCurrentInputColor":mismatch,"maxAcceptedBatch":5,"singleDecoder":true,"actualOsOutputsWithProductionColorTimingAndPixels":true})
}

#[test]
#[ignore = "Explicit generated WebRTC replay with controlled SPS metadata changes; no capture devices."]
fn actual_sps_changes_delayed_and_skipped_outputs() {
    let root = PathBuf::from(
        std::env::var_os("LOCALTAKE_WEB_COLOR_TRANSITIONS_ROOT").expect("Fresh owned root"),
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
            .starts_with("web-color-transitions-runtime-")
    );
    let path = root.join("input.json");
    let meta = fs::symlink_metadata(&path).unwrap();
    assert!(meta.is_file() && !meta.is_symlink() && meta.len() < 8 * 1024 * 1024);
    let fixture: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let phases = fixture["phases"].as_array().unwrap();
    assert_eq!(phases.len(), 9);
    use std::io::Write;
    let normal = normal(phases);
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join("normal-proof.json"))
        .unwrap()
        .write_all(&serde_json::to_vec_pretty(&normal).unwrap())
        .unwrap();
    let proof = json!({"normal":normal,"delayed":delayed(phases),"controlledMetadataOnlyFixture":true,"noCaptureNoPhysicalOutput":true});
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join("proof.json"))
        .unwrap();
    output
        .write_all(&serde_json::to_vec_pretty(&proof).unwrap())
        .unwrap();
    output.sync_all().unwrap();
}
