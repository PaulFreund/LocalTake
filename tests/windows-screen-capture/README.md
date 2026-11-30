# Owned Windows screen capture input

The production module `apps/native/src/screen_capture.rs` offers explicit async
system selection and a separate owned SDR BGRA input. It is compiled by the
Windows client; Screen-specific Slint/source-choice/Recorder/live/clock wiring
is pending. It does not open any input at application startup.

The picker future borrows the owner window, initializes its WinRT apartment,
associates the HWND and waits asynchronously. Dropping it requests cancellation.
The caller must own a live Windows DispatcherQueue and pump the item-creation
thread through capture retirement; missing queues are rejected. The fixture
creates the item on its own STA UI thread, keeps pumping after target destruction
and explicitly completes ShutdownQueueAsync before joining that creation thread.
The picker is not yet exercised by this fixture. No normal constructor accepts
an arbitrary HWND or a default display identifier.

The worker uses two free-threaded WGC GPU buffers, one staging texture and a
single replaceable CPU frame. It exposes tight SDR BGRA8 rows and the original
compositor QPC timestamp in100ns units. Cursor is excluded, the Windows border
is retained. Input ceiling is30fps/3840x2160; no claim of sustained throughput,
HDR correctness, encoding, room-clock admission or Original completeness.
Resize/target-close retire the source; no clipped/undefined content is published.
Actual thread join precedes reuse of the selected source. All callbacks only
signal the worker. GPU readback polls bounded nonblocking maps and observes stop.
After first use the activated `GraphicsCapture.dll` stays loaded for the process;
this host reproduced a late internal call into the unloaded DLL despite closed
capture objects and joined owners. Module retention uses the documented Windows
PIN flag. It does not keep sessions or input running, and it avoids a timing sleep.

Run the ignored compositor fixture explicitly with an existing empty UUID folder
`work/screen-capture-runtime-<32hex>` in `LOCALTAKE_SCREEN_CAPTURE_OUTPUT`:

```
cargo test -p localtake-native --example screen_capture_probe --locked --offline -- --ignored --nocapture --test-threads=1
```

It creates and paints only its own borderless640x360 window without activation,
checks the HWND's process ID, and obtains the capture item through test-only
Win32 interop. It never takes a display/foreign-window argument or captures real
desktop contents. Every consumed frame is compared against a full synthetic
BGRA pixel oracle; one frame and bounded JSON evidence are saved locally. Cases:
consumer pressure/latest-frame replacement, busy selection, explicit stop/join,
Drop/join, same-selection reuse, resize retirement and target-close retirement.
No actual pass is claimed until the saved run/result is independently checked.
The synthetic painter uses one offscreen image and a single blit to prevent
capturing intermediate quadrant fills. Failed attempts remain separate evidence.

References: [Microsoft screen capture](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture),
[free-threaded frame pool](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.direct3d11captureframepool.createfreethreaded),
[own-window fixture interop](https://learn.microsoft.com/en-us/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createforwindow),
[QPC frame time](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.direct3d11captureframe.systemrelativetime),
[WinRT apartment lifetime](https://learn.microsoft.com/en-us/windows/win32/api/roapi/nf-roapi-roinitialize).
