# Android document provider verification

TASK-0155 follow-ups, 2026-11-06. The existing product APK `fb162f7e` and all
519 previously frozen product inputs are unchanged. This increment adds an
isolated Android test APK and reproducible build script; it expands the actual
SAF verification of [document export](android-document-export.md).

## Fixture

`tests/android-documents-provider/ProviderProbe.java` compiles the exact product
`ExportZip.java` into a separate test-only package. The fixture requests no
permissions: no microphone, camera, storage or network permission. Its Activity
and control receiver require DUMP (shell), and its DocumentsProvider requires
MANAGE_DOCUMENTS with ordinary picker-granted document access. It exposes only
new UUID documents in its private directory. Commands accept registered own
probe identities, not arbitrary URIs or paths, and record stable request IDs.

Build with `scripts/native-android-documents-probe-build.ps1` using the existing
SDK and debug key. The first run's final fixture APK is 29,075 bytes, SHA256
`357a46b9a0ec2c0a295323b43a19222b6a47c17eaaae6c271dd63d1921bff8af`.
Independent ZIP CRC checks cover its six entries; decoded manifest confirms
test-only, min26/target36, protected components and no requested permissions.
The 40-byte resource table is the empty table emitted by AAPT. This is a test
APK build, not a new product build or physical/API26 acceptance.

The first fixture compile had an ambiguous `Process` reference, corrected to
`android.os.Process`. A small subsequent fixture-only update allowed guarded
repair from the exact deterministic injected conflict hash. Unknown contents
remain rejected. Both successful fixture stages and the failed build log are
retained. The APK reader initially omitted AAPT's empty resource table and used
the old badging key; corrected against the actual SDK output.

## Actual run

The existing own API36 AVD used two CPUs, 2 GiB and ARM64 native bridge. Host
audio/cameras were disabled, Android mic permission denied, archive choice off,
no room joined and no Capture, Writer or AAudio stream opened. Image fingerprint:
`google/sdk_gphone64_x86_64/emu64xa:16/BE2A.250530.026.F3/13894323:userdebug/dev-keys`.
The initial SystemUI ANR was dismissed with Wait. First return frames were black
and later rendered normally without product interaction; durations unmeasured.

Two new Downloads documents used a 512 KiB deterministic binary source plus
metadata and an empty file. Each ZIP has three entries, 524,708 bytes and SHA256
`2a73e2cf939697c48e272eef2f9837b0fbd90ece99a977d6721b9eaaa8f56a3d`.
All deliberate target mutations used ContentResolver on those newly selected
fixtures. There was no ADB filesystem mutation of any document in this run.

- Document A: initial `rw` copy, read-only repeat (append0), guarded 4,097-byte
  prefix, resume (append520,611), one-byte full-file conflict, rejection through
  both read-only verification and forced `rw` prefix comparison, unchanged
  conflict hash, guarded repair prefix and successful resume.
- Document B: 4,097-byte prefix written while the document was initially empty,
  then `rw` resume (append520,611) and read-only repeat (append0).
- Both complete public files matched their expected ZIP byte for byte. An
  independent ZIP32 reader checked all local/central headers, CRCs and payload
  bytes against the backed-up synthetic sources. Both persisted grants released.

The helper's `rwt` writes are deliberate fixture setup/repair, restricted by
exact size/hash guards. Production publication still never truncates a target.
The 17 control jobs comprise 15 successes and two expected conflict failures.

The actual unchanged LocalTake app then selected the second, controlled
seekable provider through the system picker. Its provider gate blocked the
first `rw` open. Sending Home caused the provider to observe CancellationSignal
451 ms after the open request, before opening any descriptor. The product logged
OperationCanceledException/cancelled and retained a zero-byte pending document.
This is an observation with a cooperative fixture, not a general time bound.
Returning and opening the gate caused no automatic copy. Explicit resume saved
the existing 52-file participant export: 32,285,755-byte ZIP, SHA256
`5efc72ab5a2f52958eb4aaa004c6ca2f1b37d45d2712adbde82ab30d20d00566`.
It is byte-identical to the retained independently parsed prior ZIP.

After an idle product-process restart, provider events and document bytes stayed
unchanged until explicit verification. That verification used only `r` and
appended zero bytes. Exactly one successful `rw` and one successful `r`
descriptor opened/closed in the controlled provider, in addition to the cancelled
open request. Explicit rights release succeeded; retry failed SecurityException
before another provider call. No duplicate document was created.

## Outcome and limits

The crash buffer was empty after this boot and remained empty throughout the
new controlled run. The two prior API36 DownloadProvider UNIQUE `files._data`
crashes after ADB file mutations remain retained in the prior report. They were
not reproduced through these legitimate document paths; this narrows the
conditions but proves neither a root cause nor a general provider fix. The
provider database was never reset. Current AOSP shows metadata updates from an
asynchronous writable-descriptor close callback; its branch is not asserted to
be the exact installed build's source revision.

All 671 old archive files, 17 room files, 52 private export files, two historical
journals and the earlier public ZIP remained byte-identical. Only a new product
journal and its latest pointer were added/updated. All 30 fixture files were
backed up byte for byte (the 32 MiB duplicate references the identical retained
ZIP) before uninstalling the test package. The two small valid public probe ZIPs
remain. IME restored, fixtures removed, mic denied/no user-set flags, archive off,
reverse empty, product/AVD/ADB stopped. A 12-second process-drain deadline expired;
later read-only observations found all SDK processes/ports gone, with no repeated
stop or foreign process termination.

No fresh Rust/client/portable-Java suite was run: the 519 product inputs remain
identical to the prior 174-client/nine-Java-group accepted freeze. Final freeze
including the three new fixture/build files: 522 inputs, SHA256
`ad754a7fc691957de2784b72a36bd95a2afe957c6f1dab401fa254d3cbdecd58`.
Previous evidence and environment hashes are rechecked by the local report.
Eighteen accepted own build/synthetic-evidence files were losslessly NTFS LZX
compressed with unchanged bytes; no original recordings or evidence deleted or
moved. The SDK/build 2-GiB guard was preserved, including a refused build while
below it. Recheck space before future SDK/build work.

After that first run, cancellation after actual partial writes and provider
process loss were the next gaps. The follow-up below covers those two paths on
this fixture. Revocation during an operation, noncooperating writers, other/cloud
providers, ZIP64 and physical/API26–35 acceptance remain open. This controlled
provider does not certify a shipping OEM/cloud provider. Direct SAF Archive/import,
camera/device/routing parity and earlier media defects remain separate work.
Overall TASK-0155 remains Todo.

Report: `work/task155-android-provider-verification.json`. No attachments,
artifact uploads, commits or deployments.

References: [DocumentsProvider contract](https://developer.android.com/reference/android/provider/DocumentsProvider),
[provider manifest and roots](https://developer.android.com/guide/topics/providers/create-document-provider),
[current AOSP DownloadProvider](https://android.googlesource.com/platform/packages/providers/DownloadProvider/+/refs/heads/main/src/com/android/providers/downloads/DownloadProvider.java).

## Partial writes and provider-process loss

The next run retains all 519 product inputs and APK `fb162f7e`. The build script
now includes every fixture Java source, including `ProxyDocument.java`. The
523-input freeze is
`bdf51083d64c5fd157ee6e9cca81307aa9acdf1df2e772b0f2f1d3f2415f97b8`.
The new test-only APK is 29,075 bytes, SHA256
`3f9eabc4dd044a30a1fdd177761ba1301b2c1dff3ec177c8827a7a4c4dc312d4`.
All six ZIP entry CRCs and the protected min26/target36 manifest were checked.
There is no new product build or fresh Rust/client/portable-Java unit suite.

A StorageManager proxy FD was tried first. The fixture ZIP copy and the actual
product both received no lease from `FileChannel.tryLock()` on this API36 AVD.
Both rejected publication before writing; the product journal remained pending,
its target stayed empty, and the UI reported that the ZIP was not confirmed.
All three proxy descriptors were released. The proxy's write gate, seek/fsync
copy path and blocked-write cancellation were therefore **not reached**.
Production locking was not relaxed. Switching the fixture to an ordinary
seekable FD let the same small ZIP copy and readback succeed with the known
524,708-byte hash. A proxy being seekable does not establish this application's
entire storage contract. [StorageManager](https://developer.android.com/reference/android/os/storage/StorageManager),
[proxy callbacks](https://developer.android.com/reference/android/os/ProxyFileDescriptorCallback).

For the real partial-write tests, a bounded shell observer only read the newly
named fixture target's size. No ADB command wrote source or target bytes. It
acted only after seeing a size of at least 64 KiB and less than the complete ZIP.

- Home: the observer saw 1,056,768 bytes. The actual copy subsequently ended
  `cancelled/InterruptedIOException`, leaving 2,295,542 bytes, all matching the
  known ZIP prefix. The regular provider recorded the real close callback; the
  journal contained no saved receipt. Return left bytes/events unchanged and
  showed the idle cancelled state. Explicit resume used the same URI, appended
  29,990,213 bytes and fully verified the 32,285,755-byte ZIP. Another explicit
  verification opened only `r` and appended zero bytes.
- Provider loss: after observing 5,506,806 bytes, the observer killed only the
  current test-provider process, guarded by UID, command line and process-start
  ticks. Android also terminated LocalTake; ApplicationExitInfo records reason12,
  **DEPENDENCY DIED**, naming that provider. The final retained prefix was
  11,853,824 correct bytes. The journal stayed pending without a saved hash.
  This was process death, not an observed Java exception or graceful worker join.
  Restarting LocalTake produced no automatic provider call or write. Explicit
  resume reopened the same URI with a new provider process, appended 20,431,931
  bytes and verified the complete ZIP. A subsequent `r` verification appended zero.

Both complete product targets equal the retained independently parsed ZIP,
SHA256 `5efc72ab5a2f52958eb4aaa004c6ca2f1b37d45d2712adbde82ab30d20d00566`.
Eight regular descriptors opened and seven delivered close callbacks. The one
missing callback belongs to the killed provider generation; it is not reported
as a graceful close. All later descriptors closed, and all fixture/product
document grants were explicitly released.

The 52 source files and three pre-run historical journals remained unchanged,
as did the 17 rooms, 671 archive files and all three old public ZIPs. No new room,
recording, capture, Writer or AAudio stream was created. The 22 own fixture files
and control preferences were backed up or reference the identical retained
complete ZIP before test-package removal. The IME was not changed in this run.

This boot also had the initial SystemUI ANR and one NexusLauncher
SurfaceControl NullPointerException at 11:10:59, before the document tests.
The crash buffer stayed at that one launcher event through both cases; there
was no product/provider fatal exception. The explicit SIGKILL and dependent
client exit are recorded separately. Black/splash first frames later rendered;
no performance or latency claim follows from these observations.

The 2-GiB SDK/build guard remained enforced. Refused builds are retained;
lossless NTFS compression of exact own build/cache files preserved logical
sizes and SHA256 hashes. No recordings or evidence were deleted or moved.
The fixture was removed only after backup and grant release; archive stayed off,
mic denied, reverse empty, and the product was stopped. Normal AVD/ADB shutdown
passed its ownership guards. Its 12-second drain check expired; later read-only
process/port observations were empty, with no stop replay or foreign termination.
Free space was again below 2 GiB after shutdown; future SDK/build work must
recheck the guard before starting.

Remaining limits include a provider that blocks after accepting a write,
in-flight revocation, concurrent writers, cloud publication/durability and
physical/API26–35 behavior. This local-FD process-death case does not prove that
a cloud provider's bytes survive its death or that cancellation has a deadline.
Next independent work can continue camera/device/routing parity. Overall ticket
remains Todo. Local report: `work/task155-android-proxy-verification.json`.


## Partial recording backup with retained manifest orphan

2026-11-08 / TASK-0155 turn162: partial native package through host Java and an actual Android document provider.

A new explicit test-source profile in ProviderProbe and an optional
partial-recording branch in ExportZipTest exercise the exact11file213372B
package from161. Production ExportZip.java/DocumentExport.java, Rust/core, normal
manifest, Cargo and policies are unchanged. The provider fixture accepts only
the selected UUID private source, pinned4498B manifest SHA6e58bad71e6fcbf46d1e47ab035db232d8ab46abd4180e6968760eb7ac4abe16,
false sourceComplete/sessionMembershipVerified/uncommittedCopied/retirementAllowed
and true metadataVerified, exact known11paths/sizes/hashes and bounded tree.
Default three-file fixture mode is retained, not rerun.

The package contains10normal208874B files plus the separate4498B
.pending-media-export-0VxlAR. ZIP backup preserves this named extra file as
backup content. It does not turn it into confirmed media, recover an uncommitted
source tail, authorize retirement or assert complete recording/session coverage.

One host javac/Java run and one test-only APK build succeeded with636inputs
frozen before both builds (3small reconstruction copies). JDK25 emits3obsolete
release8 option warnings for each compiler; apksigner emits8restricted-native-access
warning lines. Logs retained, no compiler failure. Test APK33171B/SHA
de0ca1c59f86011296dc8cd4a9156a187fa023257b7e06cc21e4b53420f37bc2,
6ZIP entry CRCs/decoded min26-target36 protected manifest checked, no requested
permissions/native payload. Exact shipped production ZIP engine SHA
574cd6e00b26e044b5ee36a01db25f2f796deb253694e861df751363218e47d5.
No normal client/Rust/Android-native build or old generic suites.

Host and actual API36 x86_64 Android both produced215980B ZIP/SHA
d989983ff00986221dbcddebe53254013759ed1ecc8111a4dd174f9794263904.
Independent reader verifies all11local/central entries, CRCs, source bytes and
hashes, manifest flags and the separate orphan body. Equality applies to this
case, not arbitrary ZIP runtime versions. Controlled provider was selected via
the actual system picker.6jobs succeeded: first copy, read-only repeat, guarded
fixture-only ContentResolver rwt seed of4097B valid prefix, explicit resume
appending211883B, read-only repeat and rights release. No ADB target mutation.
14real descriptors opened/closed (r11,rw2,rwt1), no close-error. On-device source
bytes/modes/mtime/file IDs unchanged, manifest/orphan remain distinct files.

Retained preparation failure: runner expected successful adb push status on
stdout, but adb emitted it on stderr. First4498B file had already arrived and
was fully verified by device size/SHA; no picker/provider had run. Original
runner/failure/inspection retained. Corrected helper records both streams and
verifies full transferred bytes. Same installation/probe identity continued by
uploading only10missing files; first file not resent. One preparation failure,
zero host/Android compiler or provider-job failures. Current/recorded checks
pass; allAttemptedScenarioContractsPassed=false. Initial orchestration-JS parse
error before any nested tool/action recorded separately.

Fresh baseline and final preservation passed for old product APK,18rooms,
671archivefiles,59private exports/journals,3public ZIPs and settings. Product
never started/updated; camera/mic denied, archive off, IME/display unchanged.
Crash buffers both empty. SystemUI ANR was visible at initial picker before
first provider job and Wait selected; empty crash buffers are not an AVD stability
or latency claim.22private test files654294B fully copied and byte-compared
before own test-package uninstall and grant release. Host source and all prior
evidence retained.11synthetic staging inputs213372B remain under the own UUID
in/data/local/tmp, backed by host source; no cache cleanup. Exact own AVD/ADB
generation stopped normally, SDK paths/ports empty. No foreign stops/global-idle
claim, attachment/upload/commit/deployment or new codec/pixel decode.

This verifies shared Java ZIP engine and controlled ContentResolver/provider
harness. Actual normal Slint Android DocumentExport owner/UI/journal lifecycle on
this exact partial package remains open. Next prepare an isolated test-only normal
client package variant with separate private data, preserving old org.localtake.studio.
Inspect accepted normal payload/source pins and packaging/resource/JNI identity
before reuse; rebuild only when necessary. Then exercise actual private export
selection, ZIP save/readback/repeat and owner lifecycle on this source with fresh
device baselines. Do not present this Java-only probe as that UI proof. Physical
Edge/thermal, sensors/SourceClock, Apple/platform/mixed/Web, direct SAF archives,
cloud/arbitrary providers, ZIP64, kill within write/fsync/rename and power loss
remain separate. CAPTURE_SUPPORTED=false. OverallTodo. Local evidence
work/task155-partial-zip-{verification,recorded-check,final-rehash,next-work}.json.
