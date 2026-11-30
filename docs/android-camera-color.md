The Android source supports two exact per-image dataspace routes: direct
BT.709 limited SDR (`0x10c10000`), and default Camera2 JFIF (`0x08c20000`) converted
to that encoder input. The source owner explicitly confirms its default sRGB
contract. Unknown, unconfirmed JFIF, custom/HDR/other spaces fail inside the
exact packet-release guard. No metadata fallback is inferred from resolution.

Camera2 documents an important exception to generic JFIF: its default YUV uses
the Rec.601 full-range matrix but decodes to sRGB RGB, including Rec.709 primaries.
See [Camera2 color contract](https://developer.android.com/reference/android/hardware/camera2/package-summary).
The generic [DataSpace.JFIF definition](https://developer.android.com/reference/android/hardware/DataSpace#DATASPACE_JFIF)
instead names BT601-625/SMPTE170M. This adapter is specific to the default camera
owner, which never selects a custom color space, extension or reprocessing.
It is not a generic JFIF converter.

After copying NV12 into owned storage and releasing the exact Java packet,
the source converts in place. Full-range JFIF is reconstructed as clipped SDR
sRGB RGB, inverse sRGB produces linear light, and the BT.709 OETF produces the
encoder's nonlinear RGB. The BT.709 matrix then encodes Y in16..235 and Cb/Cr
in16..240. A matrix/range change alone would miss the transfer difference.
The [AOSP transfer definitions](https://android.googlesource.com/platform/hardware/interfaces/+/main/graphics/common/aidl/android/hardware/graphics/common/Dataspace.aidl)
specify both piecewise curves. No chromatic-adaptation matrix is needed for
the camera's sRGB and output BT.709 primaries/white point.

An immutable4097-entry Q16 lookup (16388 bytes, once per process) is initialized
before Prepared/Start. The existing optimized C/JNI helper performs frame work
using fixed-point matrices and nearest lookup,
with no per-pixel powers or intermediate full-resolution RGB image. Each2x2
block reconstructs its existing shared4:2:0 chroma, converts all four luma
values, and averages transformed chroma back to the same footprint before a
single rounding. Dimensions, frame rate, bitrate and storage layout are
unchanged. The color conversion necessarily rounds and clips out-of-gamut
values to supported SDR; it does not preserve original YUV bytes. The direct
BT.709 route preserves them exactly.

Rust lends only the exact owned mutable NV12 and an immutable native-word table
to a synchronous JNI call. Java forwards local direct-buffer views and retains
none. C checks writable output, exact lengths, dimensions, alignment, pointer
range, output/table disjointness, table endpoints/range/monotonicity before
mutation. The table's Java view is read-only. No array pins, callbacks or retained
pointers are used. The original layout-copy JNI entry stays registered alongside
the new color entry; the fixture checks the real copy and color guards.

Host tests compare8000 saturated, neutral and out-of-gamut tuples against an
independent double-precision reference, with at most0.65 output code error.
A256-value neutral ramp checks endpoints/monotonicity and the transfer curve
(input128 becomes limited Y115, rather than a range-only126). Mixed-luma blocks
check chroma averaging and plane layout; malformed lengths/settings are rejected
before mutation. Metadata and coordinate rejection tests remain.

`scripts/native-android-camera-color-contract-test.ps1` builds a test-only host
DLL from the exact production header and a harness using the actual Rust
reference. With the installed GCC and Rust toolchains,8000 uniform tuples plus
128 random layouts compare3259200 bytes exactly;12 malformed/alias/overflow/null
cases reject before mutation. The NDK build also pins the color header hash.

The first software-AVD implementation used the portable reference in the
unoptimized Rust profile. Full JFIF recording and live failed; the alternating
direct/JFIF recording passed. A separate diagnostic build measured432577..525166us
per converted720p image and identified source Clock Age failures:1.484297650s
and1.145855884s at the unchanged1s limit. Original failures and diagnostic files
are retained. This motivated the C helper with the same arithmetic, rather than
changing time limits, dimensions, FPS, bitrate or dropping original images.
These are software-AVD observations, not physical camera or phone measurements.

The separate source fixture adds JFIF recording, alternating direct/JFIF images,
unconfirmed-JFIF rejection and optional JFIF live. Its decoder independently
computes the expected pixel values from the original synthetic JFIF bytes using
double precision. It does not call or reuse the production fixed-point lookup.
The fixture still replaces Java CameraCapture and cannot qualify actual Camera2.

An explicit [orientation/dimension adapter](android-camera-orientation.md) now
implements bounded exact quarter turns after this color conversion. Positive
rotated Source/Android runtime qualification remains open. Public `CAPTURE_SUPPORTED=false`.
The turn122 preview observer test only establishes RGB delivery. The subsequent
[thumbnail color change](native-preview-color.md) establishes explicit transfer
metadata and sRGB-encoded thumbnail bytes with independent host references.
Physical color accuracy and display color management remain unqualified. No
sustained FPS, performance/thermal, rendered Slint or peer/network acceptance
follows from these synthetic tests.

Final turn122 verification on2026-11-07:207 Rust client tests pass with1 existing
ignored;31 Java host groups pass. All11 final source cases pass, including full
JFIF recording/live, alternating supported metadata and unconfirmed-JFIF rejection.
Three stored originals reopen/decode12 frames with576 independent YUV checks.
Per-image C/JNI times in the software AVD are25615..87556us, compared with the
retained unoptimized Rust diagnostic above. This still does not prove reliable
30fps: the synthetic producer waits for release and the run is short.

All24 outer workers join and24 NativeActivities are destroyed. All209 original
files/137439bytes are copied and byte-checked before removing the three owned
test installations. Five successful ARM64 builds pass signing/ZIP/ELF/export/
16KiB checks. The final normal build is not installed, excludes fixture entry
points, and shares10 production Java classes plus the9296-byte C helper exactly
with the final probe. The real Camera2 class is compiled only.

The first preservation read returned an empty ADB readlink error on an existing
public ZIP; a repeated full baseline verifies every original hash before any
test install. Its cause is unknown. Product APK/data/permissions/configuration
remain unchanged. Global crash buffers are byte-identical6858-byte Bluetooth
system SIGABRT records from before the first request, not an empty crash buffer.
Own PID logs have no fatal/JNI/panic/binding-loop finding. No camera connection
occurs. Owned SDK and exact ADB generation stop normally at
2026-11-07T00:11:56.5039914Z. Evidence:
`work/task155-android-camera-color-verification.json` and independent final rehash.
