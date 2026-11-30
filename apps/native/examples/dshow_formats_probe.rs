// Read-only DirectShow probe for capture cards that Media Foundation cannot
// open: lists video input devices and the formats of their capture pin. Never
// runs a graph, so no picture is captured.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use windows::{
        Win32::{
            Media::{DirectShow::*, MediaFoundation::*},
            System::{
                Com::{StructuredStorage::IPropertyBag, *},
                Variant::{VARIANT, VariantClear},
            },
        },
        core::{GUID, Interface, w},
    };
    const CLSID_SYSTEM_DEVICE_ENUM: GUID = GUID::from_u128(0x62BE5D10_60EB_11d0_BD3B_00A0C911CE86);
    const CLSID_VIDEO_INPUT_CATEGORY: GUID = GUID::from_u128(0x860BB310_5D01_11d0_BD3B_00A0C911CE86);
    const CLSID_CAPTURE_GRAPH_BUILDER2: GUID = GUID::from_u128(0xBF87B6E1_8C27_11d0_B3F0_00AA003761C5);
    const PIN_CATEGORY_CAPTURE: GUID = GUID::from_u128(0xfb6c4281_0353_11d1_905f_0000c0cc16ba);
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let devices: ICreateDevEnum =
            CoCreateInstance(&CLSID_SYSTEM_DEVICE_ENUM, None, CLSCTX_INPROC_SERVER)?;
        let mut list = None;
        devices.CreateClassEnumerator(&CLSID_VIDEO_INPUT_CATEGORY, &mut list, 0)?;
        let Some(list) = list else {
            println!("dshow devices=0");
            return Ok(());
        };
        let builder: ICaptureGraphBuilder2 =
            CoCreateInstance(&CLSID_CAPTURE_GRAPH_BUILDER2, None, CLSCTX_INPROC_SERVER)?;
        let fourcc = |g: GUID| {
            let b = g.data1.to_le_bytes();
            if b.iter().all(|c| c.is_ascii_graphic()) {
                String::from_utf8_lossy(&b).into_owned()
            } else {
                format!("{:08X}", g.data1)
            }
        };
        loop {
            let mut monikers = [None];
            let mut fetched = 0;
            if list.Next(&mut monikers, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(moniker) = monikers[0].take() else { break };
            let bag: IPropertyBag = moniker.BindToStorage(None, None)?;
            let read = |name: windows::core::PCWSTR| {
                let mut value = VARIANT::default();
                let text = bag
                    .Read(name, &mut value, None)
                    .ok()
                    .map(|_| value.to_string());
                let _ = VariantClear(&mut value);
                text.unwrap_or_default()
            };
            let name = read(w!("FriendlyName"));
            let path = read(w!("DevicePath"));
            println!("device {name}");
            println!("  path-tail {}", path.chars().rev().take(48).collect::<String>().chars().rev().collect::<String>());
            let filter: IBaseFilter = match moniker.BindToObject(None, None) {
                Ok(f) => f,
                Err(e) => {
                    println!("  bind failed 0x{:08X}", e.code().0 as u32);
                    continue;
                }
            };
            let mut config: Option<IAMStreamConfig> = None;
            let found = builder.FindInterface(
                Some(&PIN_CATEGORY_CAPTURE),
                Some(&MEDIATYPE_Video),
                &filter,
                &IAMStreamConfig::IID,
                &mut config as *mut _ as *mut *mut core::ffi::c_void,
            );
            let Some(config) = found.ok().and(config) else {
                println!("  no capture pin config");
                continue;
            };
            let (mut count, mut size) = (0, 0);
            config.GetNumberOfCapabilities(&mut count, &mut size)?;
            let mut seen = std::collections::BTreeSet::new();
            for i in 0..count {
                let mut caps = vec![0u8; size.max(0) as usize];
                let mut media: *mut AM_MEDIA_TYPE = std::ptr::null_mut();
                if config.GetStreamCaps(i, &mut media, caps.as_mut_ptr()).is_err() || media.is_null() {
                    continue;
                }
                let m = &*media;
                if m.formattype == FORMAT_VideoInfo && !m.pbFormat.is_null() {
                    let v = &*(m.pbFormat as *const VIDEOINFOHEADER);
                    let vscc = &*(caps.as_ptr() as *const VIDEO_STREAM_CONFIG_CAPS);
                    let fps = |t: i64| if t > 0 { 10_000_000.0 / t as f64 } else { 0.0 };
                    seen.insert(format!(
                        "{} {}x{} default {:.2}fps range {:.2}-{:.2}fps",
                        fourcc(m.subtype),
                        v.bmiHeader.biWidth,
                        v.bmiHeader.biHeight.abs(),
                        fps(v.AvgTimePerFrame),
                        fps(vscc.MaxFrameInterval),
                        fps(vscc.MinFrameInterval),
                    ));
                } else {
                    seen.insert(format!("{} other-format {:?}", fourcc(m.subtype), m.formattype));
                }
                if !m.pbFormat.is_null() {
                    CoTaskMemFree(Some(m.pbFormat as _));
                }
                CoTaskMemFree(Some(media as _));
            }
            println!("  capture formats={}", seen.len());
            for f in seen {
                println!("  {f}");
            }
        }
        CoUninitialize();
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
