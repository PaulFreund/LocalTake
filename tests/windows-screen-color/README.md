# Guarded Windows SDR Screen input

Ordinary selection offers a per-frame guarded SDR original source. It uses
WGC RGBA16F, DWM's linear scRGB/709 convention, then admits only finite RGB in
[0,1] and exactly opaque alpha. Values outside this subset end the source and
preserve a partial recording. No exposure adjustment, tone mapping, gamut clamp,
alpha discard, crop or scaling is performed. The UI explicitly names 8-bit SDR;
the existing sRGB BGRA-to-NV12/BT.709 encoder boundary is retained. This is not a
claim that the target application or physical display has no HDR content.
The producer validates every used native frame, including later color changes.
The separate small local preview remains BGRA8 and supplies no original pixels.

Microsoft references (checked2026-11-08):
- https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture
- https://learn.microsoft.com/en-us/windows/win32/direct3darticles/high-dynamic-range
- https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/converting-data-color-space

The tests enumerate all65536binary16 RGB encodings and all65536alpha encodings,
with an independent IEEE expansion/transfer reference. Actual own-window capture
uses the same guarded native mode and normal Consent/Recorder binding without
test SDR confirmation. The UI test has two explicit modes, handover/closing;
its full core actor is replaced by a held fixture worker and its clock is
synthetic. Pending close is synchronous normal Slint CloseRequested. Successful
handover and the separate normal launch smoke use actual native WM_CLOSE.
The exact ignored test is
screen_ui::color_tests::guarded_fp16_selection_handover_and_original.
Set LOCALTAKE_SCREEN_COLOR_ROOT to a fresh direct work/screen-color-runtime-<32hex>
child and LOCALTAKE_SCREEN_COLOR_CASE to handover or closing.
Only new own-PID synthetic640x360targets are selected through test interop; the
system picker is not repeated. No real desktop, sensor, external room or peer.
Physical HDR/WCG display behavior and ordinary full-actor mixed/RTC remain open.
