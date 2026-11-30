//! Explicit process prewarm on the fixture worker, before Source::spawn_live.
//! No actual Capture, packet, lease, room clock or real preview hub is touched.
use super::super::android_format;
use super::{Color, Error, Observer, Settings, Tap, Transfer, android_platform, quote, timing};
use jni::objects::JValue;
use slint::android::AndroidApp;
use std::sync::atomic::Ordering;

fn timed<T>(rows: &mut Vec<[u64; 3]>, stage: u64, f: impl FnOnce() -> T) -> T {
    let meter = timing::Meter::new();
    let result = f();
    let (wall, cpu) = meter.finish();
    rows.push([stage, wall, cpu]);
    result
}
fn native(
    app: &AndroidApp,
    step: i32,
    bytes: &mut [u8],
    table: &[u32],
    rotated: &mut [u8],
) -> super::super::Result<()> {
    android_platform::call_on(app, |e, a| {
        // SAFETY: these owned disjoint slices remain live for this synchronous
        // call. Activity forwards local views only; table/input views readonly.
        let b = unsafe { e.new_direct_byte_buffer(bytes.as_mut_ptr(), bytes.len()) }?;
        let t = unsafe {
            e.new_direct_byte_buffer(table.as_ptr() as *mut u8, std::mem::size_of_val(table))
        }?;
        let r = unsafe { e.new_direct_byte_buffer(rotated.as_mut_ptr(), rotated.len()) }?;
        e.call_method(
            a,
            "localTakeCamera2Warm",
            "(ILjava/nio/ByteBuffer;Ljava/nio/ByteBuffer;Ljava/nio/ByteBuffer;)Z",
            &[
                JValue::Int(step),
                JValue::Object(&b),
                JValue::Object(&t),
                JValue::Object(&r),
            ],
        )?
        .z()
    })
    .filter(|v| *v)
    .map(|_| ())
    .ok_or(Error::Input)
}
fn rotate_reference(input: &[u8]) -> Vec<u8> {
    const W: usize = 1280;
    const H: usize = 720;
    const PIXELS: usize = W * H;
    let mut out = vec![0; PIXELS * 3 / 2];
    for y in 0..H {
        for x in 0..W {
            out[x * H + H - 1 - y] = input[y * W + x];
        }
    }
    for y in 0..H / 2 {
        for x in 0..W / 2 {
            let src = PIXELS + y * W + x * 2;
            let dst = PIXELS + x * H + (H / 2 - 1 - y) * 2;
            out[dst..dst + 2].copy_from_slice(&input[src..src + 2]);
        }
    }
    out
}
pub(super) fn run(app: &AndroidApp, settings: Settings) -> (bool, String) {
    let mut rows = Vec::with_capacity(7);
    let mut stage = "profile";
    let mut color_exact = false;
    let mut rotation_exact = false;
    let mut temp_rgb = false;
    let mut temp_count = 0;
    let mut temp_closed = false;
    let mut temp_rows = Vec::new();
    let result = (|| -> super::super::Result<()> {
        if (
            settings.width,
            settings.height,
            settings.rate_num,
            settings.rate_den,
        ) != (720, 1280, 30, 1)
        {
            return Err(Error::Input);
        }
        let raw_settings = Settings {
            width: 1280,
            height: 720,
            ..settings
        };
        stage = "synthetic-input";
        let (raw, mut bytes, mut rotated) = timed(&mut rows, 0, || {
            let raw: Vec<u8> = (0..1_382_400usize)
                .map(|i| ((i * 73 + i / 1280 * 19 + 31) % 256) as u8)
                .collect();
            let bytes = raw.clone();
            let rotated = vec![0; raw.len()];
            (raw, bytes, rotated)
        });
        stage = "transfer";
        timed(&mut rows, 1, android_format::prepare);
        let table = android_format::transfer()?;
        stage = "native-color";
        timed(&mut rows, 2, || {
            native(app, 0, &mut bytes, table, &mut rotated)
        })?;
        stage = "native-rotation";
        timed(&mut rows, 3, || {
            native(app, 1, &mut bytes, table, &mut rotated)
        })?;
        stage = "rust-color-reference";
        let mut expected = raw;
        timed(&mut rows, 4, || {
            android_format::Route::CameraJfifSrgb.apply(raw_settings, &mut expected)
        })?;
        color_exact = bytes == expected;
        if !color_exact {
            return Err(Error::Input);
        }
        stage = "rust-rotation-reference";
        let expected = timed(&mut rows, 5, || rotate_reference(&expected));
        rotation_exact = rotated == expected;
        if !rotation_exact {
            return Err(Error::Input);
        }
        stage = "temporary-observer";
        let tap = Tap::new(settings);
        timed(&mut rows, 6, || {
            tap.frame(settings, Color::Bt709Limited(Transfer::Bt709), 0, &rotated)
        });
        temp_count = tap.total.load(Ordering::Acquire);
        temp_rgb = tap.preview_rgb.load(Ordering::Acquire)
            && temp_count == 1
            && !tap.invalid.load(Ordering::Acquire)
            && tap.hub.snapshot().frame.is_some();
        temp_rows = tap.observer_timings.lock().unwrap().clone();
        tap.close();
        temp_closed = tap.closed.load(Ordering::Acquire);
        if !temp_rgb || !temp_closed || temp_rows.len() != 1 {
            return Err(Error::Input);
        }
        stage = "clock-guards";
        if rows.iter().any(|r| r[2] > r[1])
            || temp_rows
                .iter()
                .any(|r| (2..16).step_by(2).any(|i| r[i + 1] > r[i]))
        {
            return Err(Error::Input);
        }
        stage = "complete";
        Ok(())
    })();
    let complete = result.is_ok();
    let facts = format!(
        "{{\"requested\":true,\"complete\":{complete},\"stage\":{},\"error\":{},\"beforeSourceSpawn\":true,\"sourceWorkerWarmed\":false,\"scope\":\"one synthetic prewarm on fixture worker before source/room-clock creation; process code/LUT/allocator state, not capture bindings/poll/leases or source-thread warmup\",\"syntheticOnly\":true,\"cameraOrSourceUsedDuringWarmup\":false,\"rawWidth\":1280,\"rawHeight\":720,\"angle\":90,\"inputBytes\":1382400,\"nativeColorExactAgainstRust\":{color_exact},\"nativeRotationExactAgainstRust\":{rotation_exact},\"temporaryPreviewRgbShapeValid\":{temp_rgb},\"temporaryObserverClosed\":{temp_closed},\"temporaryObserverFrames\":{},\"actualPreviewHubUsed\":false,\"boundedSyntheticPasses\":1,\"capacity\":7,\"columns\":\"stage,wallNs,cpuNs\",\"stages\":\"syntheticAllocateAndClone,transferInit,nativeColor,nativeRotation,rustColorReference,rustRotationReference,temporaryObserver\",\"rows\":{rows:?},\"temporaryObserverRows\":{temp_rows:?},\"clockSpansQualified\":{complete},\"throughputQualified\":false,\"rawMediaSaved\":false}}",
        quote(stage),
        quote(&format!("{result:?}")),
        temp_count
    );
    (complete, facts)
}
