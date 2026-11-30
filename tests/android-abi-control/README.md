Software-only synthetic JNI ABI control for TASK-0155.

Build reference assets with `node tests/android-abi-control/reference.mjs`, then
run `pwsh -NoProfile -File tests/android-abi-control/build.ps1`. This creates two
isolated debug packages in fresh work stages. No Rust Android build or normal
client change. Same compiled Java classes/DEX/assets/manifest and C source/O2
flags, only compiler target and packaged ABI differ. ARM64 helper must match
the prior Camera2 probe helper byte-for-byte. x86_64 runs without ARM64 native
translation on the software x86_64 AVD. Neither build has camera/mic/network
permissions, actual CameraCapture, Rust source, encoder, writer or media.

Clock modes reuse the unchanged C336-value/32sample collector and exact guards.
Kernel modes use one deterministic1280x720 NV12 pattern, shared production
NativeCameraCopy/CameraFrame facades and independent Rust-generated color and
rotation assets. Four rounds, planar/pixel2chroma, alternating ordinary and
instrumented color order, packing/color/rotation full-byte comparisons. Java
raw wall/thread-CPU readings and signed C reports remain separate. Invalid
spans and failed nesting never qualify durations; all bounded rows retained.
An execution-complete collection can be rejected. Partial benchmark outputs
are not qualified. Input/assets are synthetic test data; no captured media.

Both packages use the same isolated application ID, installed sequentially,
with fresh UUID/process per request and metadata copied/byte-compared before
each uninstall. Never install over a pre-existing package. Host must verify
actual primaryCpuAbi, library directory, APK hash, ELF machine/exports/16KiB,
DEX/assets equality and original product preservation before/after each phase.
No pairing of physical frames, no normal-source throughput/physical/thermal
inference, and no explanation of old failures without reproducing evidence.

2026-11-07 runtime result (TASK-0155 turn140)

16freshUUIDs13positive/3negative; all16Java workers joined/Activities destroyed,
no actual camera/source/frame. First ARM clock-forward-a fails the composite
software/foreground/worker guard after successful library load, before clock
collection. Cause unknown. Original result/log/UUID and initial host assertion
retained; inspected before continuing the other7planned cases, no replay or
guard relaxation. Three completed ARM clock calls96samples and four x86 calls
128samples: all224accepted,6validzeroCPU spans onx86, nominalgetres1ns only.
Opaque work checksums agree exactly across ABI/repeatedorder, not a precision
or free-work proof.

All8kernel collections finish and all128synthetic outputs compare exactly
(176947200B). Six whole kernel runs qualify,96outputs132710400B; two whole
collections rejected on Java span validity, their partialoutputs unqualified.
All32internalC reports/status/subspans/outer nesting checks pass. ARM rejected
round3rotation Java CPU8560067ns>wall8535200ns; x86 rejected round1packing
CPU2752017ns>wall1397800ns. Raw readings retained, no clamping/acceptance.
An outer Java timing contradiction occurs in an x86-only C package, so ARM64
translation is not required for that observed contradiction. This is not an
identical reproduction or explanation of the earlier internalC guard errors;
Java Debug and C clock measurements remain distinct, root cause still unknown.

Qualified12rounds/ABI: ordinary color CPU ARM20.402060–42.853805ms vs
x866.335202–11.018947ms; C-internal total18.680068–45.421221 vs
5.988988–9.708495ms; packingJava0.377214–16.385663 vs0.269950–2.027686ms.
Same synthetic pattern/assets/Java/O2source flags, different generated machine
code and ARM-native-bridge path, ARMphase beforex86, cold/JIT/host scheduling/
cache/checkJNI/measurement effects remain. No speedup ratio, physical ARM or
normal client/120frame/30fps/thermal conclusion. x86 package alone exercises no
Rust/Slint/CameraCapture, previous source overruns and C failures remain open.

Two APKs881395B/881392B pass signatures/ZIPCRC/ELF183or62/JNI_OnLoad/16KiB.
CommonDEX20108B/manifest/assets byte-identical; ARM helper19768Bce4a... matches
priorprobe, x86helper21848Be5d5.... No normal client build/change/install;
existing application code remains hash-identical.32privateJSON metadatafiles
45445B copied/byte-compared before2uninstalls/rehashed. Fullproduct/originals/
permissions/display/IME/reverse preservation passes before/afterbothphases,
fourcrashbuffers0, SDK/exactownADB normalstop/portsprocessesempty. No usermedia,
physicalcamera/mic, cachedelete/move/compaction, upload/attachment/commit/deploy.
Evidence:work/task155-camera2-abi-verification.json. Current installed Rust
targets lack x86_64-linux-android; the existing product builder remains ARM64.
