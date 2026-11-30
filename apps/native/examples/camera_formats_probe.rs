// Read-only camera format probe for diagnosis: creates each camera's media
// source and lists its native formats. Never reads a sample (no picture is
// captured or stored) and shuts every source down again.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use windows::Win32::{
        Media::MediaFoundation::*,
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
    };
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
        // Optional device category: "video" = KSCATEGORY_VIDEO, "camera" =
        // KSCATEGORY_VIDEO_CAMERA, "sensor" = KSCATEGORY_SENSOR_CAMERA.
        let category = std::env::args().nth(1).unwrap_or_default();
        let guid = match category.as_str() {
            "video" => Some(windows::core::GUID::from_u128(0x6994AD05_93EF_11D0_A3CC_00A0C9223196)),
            "camera" => Some(windows::core::GUID::from_u128(0xE5323777_F976_4F5B_9B55_B94699C46E44)),
            "sensor" => Some(windows::core::GUID::from_u128(0x24E552D7_6523_47F7_A647_D3465BF1F5CA)),
            _ => None,
        };
        if let Some(guid) = guid {
            filter.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_CATEGORY, &guid)?;
        }
        let mut list = std::ptr::null_mut();
        let mut count = 0u32;
        MFEnumDeviceSources(&filter, &mut list, &mut count)?;
        println!("category={} cameras={count}", if category.is_empty() { "default" } else { &category });
        let fourcc = |g: windows::core::GUID| {
            let b = g.data1.to_le_bytes();
            if b.iter().all(|c| c.is_ascii_graphic()) {
                String::from_utf8_lossy(&b).into_owned()
            } else {
                format!("{:08X}", g.data1)
            }
        };
        for i in 0..count as usize {
            let Some(activate) = (*list.add(i)).take() else { continue };
            let mut name = windows::core::PWSTR::null();
            let mut len = 0;
            let label = if activate
                .GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut name, &mut len)
                .is_ok()
            {
                let s = name.to_string().unwrap_or_default();
                CoTaskMemFree(Some(name.0 as _));
                s
            } else {
                "?".into()
            };
            println!("camera #{} {label}", i + 1);
            let source: IMFMediaSource = match activate.ActivateObject() {
                Ok(s) => s,
                Err(e) => {
                    println!("  open failed 0x{:08X} {}", e.code().0 as u32, e.message());
                    continue;
                }
            };
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 1)?;
            let attrs = attrs.ok_or("attributes")?;
            attrs.SetUINT32(&MF_READWRITE_DISABLE_CONVERTERS, 1)?;
            match MFCreateSourceReaderFromMediaSource(&source, &attrs) {
                Err(e) => println!("  reader failed 0x{:08X}", e.code().0 as u32),
                Ok(reader) => {
                    let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
                    let mut seen = std::collections::BTreeSet::new();
                    for index in 0..512 {
                        let Ok(t) = reader.GetNativeMediaType(stream, index) else { break };
                        let sub = t.GetGUID(&MF_MT_SUBTYPE).map(fourcc).unwrap_or_default();
                        let size = t.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
                        let rate = t.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0);
                        let inter = t.GetUINT32(&MF_MT_INTERLACE_MODE).unwrap_or(0);
                        let fps = if rate as u32 == 0 { 0.0 } else { (rate >> 32) as f64 / (rate as u32) as f64 };
                        // Raw rate and default stride show why an exact match fails.
                        let stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s.to_string()).unwrap_or("-".into());
                        seen.insert(format!(
                            "{sub} {}x{} {:.2}fps ({}/{}) stride={stride}{}",
                            size >> 32,
                            size as u32,
                            fps,
                            rate >> 32,
                            rate as u32,
                            if inter == MFVideoInterlace_Progressive.0 as u32 { "" } else { " interlaced" }
                        ));
                    }
                    println!("  native formats={}", seen.len());
                    for f in seen {
                        println!("  {f}");
                    }
                }
            }
            let _ = source.Shutdown();
            let _ = activate.ShutdownObject();
        }
        CoTaskMemFree(Some(list as _));
        let _ = MFShutdown();
        CoUninitialize();
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
