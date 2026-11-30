// Diagnostic for cameras that fail with "Kameraformat wird nicht direkt
// unterstützt": selects native NV12 at the given size/30 fps like the
// production path and reports only buffer layout facts of three samples
// (count, 2D interface, lengths, flags). Pixel data is never read or stored.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use windows::{
        Win32::{
            Media::MediaFoundation::*,
            System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        },
        core::Interface,
    };
    let wanted = std::env::args().nth(1).unwrap_or_default().to_lowercase();
    let width: u32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1280);
    let height: u32 = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(720);
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let mut filter = None;
        MFCreateAttributes(&mut filter, 1)?;
        let filter = filter.ok_or("attributes")?;
        filter.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
        let mut list = std::ptr::null_mut();
        let mut count = 0u32;
        MFEnumDeviceSources(&filter, &mut list, &mut count)?;
        for i in 0..count as usize {
            let Some(activate) = (*list.add(i)).take() else { continue };
            let mut name = windows::core::PWSTR::null();
            let mut len = 0;
            activate.GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut name, &mut len)?;
            let label = name.to_string().unwrap_or_default();
            CoTaskMemFree(Some(name.0 as _));
            if !label.to_lowercase().contains(&wanted) {
                continue;
            }
            println!("camera {label} want NV12 {width}x{height} 30fps");
            let source: IMFMediaSource = activate.ActivateObject()?;
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 1)?;
            let attrs = attrs.ok_or("attributes")?;
            attrs.SetUINT32(&MF_READWRITE_DISABLE_CONVERTERS, 1)?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, &attrs)?;
            let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            let size = (u64::from(width) << 32) | u64::from(height);
            let mut found = None;
            for index in 0..512 {
                let Ok(t) = reader.GetNativeMediaType(stream, index) else { break };
                if t.GetGUID(&MF_MT_SUBTYPE).ok() == Some(MFVideoFormat_NV12)
                    && t.GetUINT64(&MF_MT_FRAME_SIZE).ok() == Some(size)
                    && t.GetUINT64(&MF_MT_FRAME_RATE).ok() == Some((30u64 << 32) | 1)
                {
                    println!(
                        "  native index {index} interlace={:?}",
                        t.GetUINT32(&MF_MT_INTERLACE_MODE).ok()
                    );
                    found = Some(t);
                    break;
                }
            }
            let Some(format) = found else {
                println!("  no exact native NV12 type");
                break;
            };
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(stream, true)?;
            reader.SetCurrentMediaType(stream, None, &format)?;
            let actual = reader.GetCurrentMediaType(stream)?;
            println!(
                "  actual size={:?} rate={:?} nv12={} stride={:?} matrix={:?} range={:?}",
                actual.GetUINT64(&MF_MT_FRAME_SIZE).ok().map(|s| (s >> 32, s as u32)),
                actual.GetUINT64(&MF_MT_FRAME_RATE).ok().map(|s| (s >> 32, s as u32)),
                actual.GetGUID(&MF_MT_SUBTYPE).ok() == Some(MFVideoFormat_NV12),
                actual.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok().map(|s| s as i32),
                actual.GetUINT32(&MF_MT_YUV_MATRIX).ok(),
                actual.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).ok(),
            );
            let expected = width as usize * height as usize * 3 / 2;
            // Optional 4th argument: measure the delivered rate over N samples
            // from sample timestamps only (no pixel data is touched).
            let rate_samples: usize = std::env::args().nth(4).and_then(|s| s.parse().ok()).unwrap_or(0);
            if rate_samples > 0 {
                let started = std::time::Instant::now();
                let mut times = Vec::new();
                while times.len() < rate_samples && started.elapsed().as_secs() < 20 {
                    let mut flags = 0u32;
                    let mut stamp = 0i64;
                    let mut sample = None;
                    reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut stamp), Some(&mut sample))?;
                    if sample.is_some() {
                        times.push(stamp);
                    }
                }
                let gaps: Vec<f64> = times.windows(2).map(|w| (w[1] - w[0]) as f64 / 10_000.0).collect();
                let span = (times.last().unwrap_or(&0) - times.first().unwrap_or(&0)) as f64 / 10_000_000.0;
                let fps = if span > 0.0 { (times.len().saturating_sub(1)) as f64 / span } else { 0.0 };
                let max_gap = gaps.iter().cloned().fold(0.0, f64::max);
                println!(
                    "  rate: {} samples in {:.2}s device time, {:.2} fps, max gap {:.1} ms, wall {:.2}s",
                    times.len(), span, fps, max_gap, started.elapsed().as_secs_f64()
                );
            }
            for n in 0..3 {
                let mut flags = 0u32;
                let mut sample = None;
                reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample))?;
                let Some(sample) = sample else {
                    println!("  sample {n}: none flags={flags:#x}");
                    continue;
                };
                let buffers = sample.GetBufferCount()?;
                let buffer = sample.GetBufferByIndex(0)?;
                let planar = buffer.cast::<IMF2DBuffer>().ok();
                println!(
                    "  sample {n}: flags={flags:#x} buffers={buffers} current={} max={} 2d={} contiguous={:?} expected={expected} devicetime={}",
                    buffer.GetCurrentLength()?,
                    buffer.GetMaxLength()?,
                    planar.is_some(),
                    planar.as_ref().and_then(|p| p.GetContiguousLength().ok()),
                    sample.GetUINT64(&MFSampleExtension_DeviceTimestamp).is_ok(),
                );
            }
            let _ = source.Shutdown();
            let _ = activate.ShutdownObject();
            break;
        }
        CoTaskMemFree(Some(list as _));
        let _ = MFShutdown();
        CoUninitialize();
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
