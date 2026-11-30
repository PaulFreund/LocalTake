# Android H.264 receive and display

Stand 13.11.2026, TASK-0155 /395. Controlled host contract evidence; production code unchanged. The actual SDK36 compiles VideoDecoder and the color constants. Unchanged product poll/release bytecode executes in the host JVM through a reflection-injected test constructor and scripted Android API doubles. Decoder inventory/open/configuration, Android runtime, JNI and hardware decoding are not executed.

The output's own [getOutputFormat(index)](https://developer.android.com/reference/android/media/MediaCodec#getOutputFormat(int)) supplies its immutable integer color fields. The [MediaFormat color contract](https://developer.android.com/reference/android/media/MediaFormat#KEY_COLOR_STANDARD) distinguishes standard/primaries, range and transfer. Rust admits only explicit BT.709 standard1, full1 or limited2 range and SDR transfer3. Absent keys become unknown0; unsupported standards/transfers including HDR remain monochrome. Wrong Java value types fail closed and release the acquired Image/buffer; they do not silently inherit a prior color. No input defaults, SPS recovery, transfer request or tone mapping is added.

Twelve output records exercise known→missing/unsupported→known, independent per-buffer/global formats, immutable snapshots, exact/stale leases and thread ownership. Three wrong-type cleanup cases pass. A work-only mutant replaces the indexed query with the global query and is rejected by the same fixture. Generated direct read-only YUV buffers retain padding, positions/limits, pixel strides and crop. Three known and nine diagnostic cases pass actual Rust planes; known pixels match an independent floating-point BT.709→sRGB oracle within3 code values. The normal Rust Codec with a scripted Session consumes twelve delayed/reordered outputs: nine copies, three skips before pixels, twelve releases and no pending timing. The same Java records and product classes are byte-identical across the final two source stages.

48 display tests plus the opt-in color boundary test pass; four explicit opt-ins remain ignored in the group. No new normal APK/Windows build is needed: production source/normal compiler inputs and staged Windows393/Android388 artifacts are unchanged. This is a cross-language contract test using synthetic API/YUV boundaries, not an Android/JNI or media-decoder integration test. Existing fixed SPS/PPS admission remains unchanged. Real output attributes, OEM behavior, codec support and device color/lifecycle still require actual Android qualification. Authoritative evidence: work/task155-turn395-color-audit.json, negative-control.json and checkpoint.json.

## Previous implementation contract

The existing room camera/screen receiver and Slint binding select a narrow
MediaCodec adapter on Android. Capture, speaker opt-in, transport and source
selection remain separate. Reception starts enabled, as on the existing Windows
and Mac paths, with the existing pause, source reset, participant limits and
disconnect join. No Surface, extra Java thread, callback, sensor or file is used.

Mac and Android now share the existing first-IDR/SPS/PPS validation, AVC conversion
and thumbnail converter. Progressive 8-bit 4:2:0 Baseline is admitted from 48 pixels
through 1280 by 720, with bounded parameter sets, NAL count and 1 MiB input. Format
changes and inconsistent key markers fail before native input. Existing Mac
synthetic cases continue to exercise this shared path; this extraction supplies
no new Mac SDK or hardware evidence.

The Java component is created through the actual resumed Activity on the receive
worker. It selects a compatible Image decoder; API 29 and later require a
hardware-accelerated component. Earlier supported APIs cannot provide that same
hardware classification. Unsupported format or component availability fails
explicitly. Low-latency mode is requested on API 30 and later; this is a request,
not measured latency or evidence that a device accepted it.

The SDK format carries start-code-prefixed SPS/PPS as CSD. Each validated AVC
sample is copied to Annex B in the codec input buffer, independent of its byte
order. Java validates all lengths before writing. Codec data ownership follows
the [MediaCodec synchronous buffer contract](https://developer.android.com/reference/android/media/MediaCodec).
Only an accepted queue operation records its unique opaque processing label in
the existing bounded association. These numeric labels travel through the codec
timestamp slot; they are not RTP, capture, sender or playout time.

Output can arrive after later input. The owner matches the returned label to its
accepted input, preserving the actual RTP value, sender metadata and receive
instant. Unknown or repeated labels fail. Display-skipped and stale output is
released without RGB copying. Backpressure gets one bounded drain/retry; repeated
refusal fails instead of inventing acceptance. Format/output work is bounded per
drain and accepted associations remain limited to sixteen.

The existing worker can now poll a decoder that has accepted output outstanding.
It checks at 10 ms intervals until that decoder no longer needs polling; the
normal idle path still waits for input. This lets the last delayed image arrive
without another network unit. Missing output expires at the existing 250 ms
receive-age limit and retires that decoder. Windows and Mac retain default
no-poll behavior. Native calls themselves have no imposed hard execution deadline.

One exact Java output lease owns a read-only YUV_420_888 Image. All JNI reads and
conversion finish while that lease remains open. The shared release helper runs
after success, processing error or Rust unwind, preserving the first error. The
worker then closes the Image and returns its exact output index without rendering.
An uncertain index release is not retried as another index operation; component
cleanup retains the same Java object and Activity until actual release is
confirmed. Partial opens and failed global-reference allocation also keep their
component through cleanup. A stop request alone never ends the existing binding.

Image crop coordinates identify the valid region in the largest-resolution
plane, as specified by the [Image API](https://developer.android.com/reference/android/media/Image).
The adapter validates three direct plane buffers, position/limit/capacity, even
crop coordinates, visible dimensions, row and pixel strides, and every accessed
extent before copying. Strides are limited to 4096 bytes and each plane to 4 MiB.
Planar and interleaved U/V may overlap because all Rust views are immutable. Only
the visible region becomes tightly packed NV12 and enters the existing thumbnail
converter. RGB remains bounded to 320 by 180 with the real aspect ratio.

Color requires explicit BT.709 standard, known full/limited range and SDR-video
transfer from the per-buffer output format. Other primaries, HDR and incomplete
metadata remain the existing visible monochrome diagnostic. The numeric boundary
uses the documented [MediaFormat constants](https://developer.android.com/reference/android/media/MediaFormat)
and an executable compile-against-SDK constant check. No unknown color is silently
promoted to a color picture.

Windows synthetic tests inject a codec into this actual room owner. They cover
deferred/repeated/invalid output, age retention, backpressure, bounded missing
output, exact release on error, padded/cropped/interleaved planes, color fallback,
thumbnail size, a delayed last image without new input and a held destruction at
disconnect. Existing Windows codec, Mac shared-path and scheduling cases remain
part of the selected checks. Desktop Java tests execute the actual input-copy
helper and inlined SDK constants without invoking any Android runtime API.

The real Android Rust/JNI library and all product Java sources can be compiled
with the existing local ARM64 NDK, Rust target and Android SDK. Build evidence,
exact test counts and any failed attempts belong in the turn verification report.
Compilation is not execution of MediaCodec, JNI, hardware selection, Image layout,
color metadata, Activity recreation or mixed-device playback. No new APK,
installation, signing, emulator, physical device or source/output run is implied.
Questions #261 (real folder/Pixel/thermal conditions) and #264 (Mac access) remain
the existing entry points for external acceptance evidence.
