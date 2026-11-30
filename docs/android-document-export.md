# Android document export

TASK-0155, 2026-11-06. This increment adds explicit app-private original and
export folders and a separate Storage Access Framework (SAF) ZIP publication
step. The native Archive still uses ordinary filesystem paths, locks, fsync and
no-clobber publication. A content URI is never passed to Archive as a path.
Direct provider-backed originals and native archive import remain open.

## User flow and ownership

Choose **Interne Originalablage verwenden** to use Android's private directory.
The UI explains that uninstalling the app deletes these originals. Choose
**App-Exportordner verwenden**, then create a normal native media export. Only a
finished export below this private export directory can be saved as a ZIP with
**ZIP speichern unter …**. The system document picker selects the destination.
**Dokument prüfen / fortsetzen** reuses that operation's document; it does not
open a new picker. **Dokumentzugriff freigeben** releases that operation's
persisted URI rights while retaining the source files and document.

An operation retains the actual requesting Activity/AndroidApp until its worker
has really joined. Monotonic request codes and owner/operation checks reject
stale or queued picker launches/results. Pause cancels copying; the picker itself
can remain foreground. Shutdown cancels and joins the worker before releasing
the Activity handle. Startup performs no automatic document writes. The UI
currently offers the latest journal operation, while older journals remain.

The private AtomicFile journal stores the URI, source fingerprints and last
successful receipt. `phase: saved` describes that committed receipt, not every
later attempt or the document's current contents. Later failures are visible in
the current process; they do not replace that receipt. The UI deliberately says
the ZIP was **last** fully read back. Explicit verification is required after
external changes. URIs remain in local private evidence and are not diagnostics.

## Copy contract

The portable engine scans ordinary files, rejects symlink components and path
escapes, and bounds entry count (512), nesting (8), total source bytes (64 GiB)
and the copy buffer (64 KiB). Ordered names, size, SHA256 and CRC are checked
before publication and during copying. ZIP entries use STORED with a fixed
timestamp, avoiding media re-encoding and timezone-dependent output. Inert
native export lock files are included with the folder contents.

For an existing complete receipt, a read-only descriptor first checks the full
document. Matching content succeeds with zero appended bytes; a full-size
conflict fails before opening a writable descriptor. A short document can fall
back to `rw`, requiring a seekable channel and cooperative exclusive file lock.
The engine compares every existing prefix byte before appending, never truncates
or deletes a destination, forces writes, then reads back the complete result.
All channels/descriptors close before the successful receipt is committed.
Noncooperating concurrent writers and arbitrary providers are not guaranteed.
Cross-runtime ZIP-format changes can safely reject an old partial prefix.

## Verification

174 native client tests including the explicitly enabled finite sample/packet
comparison passed, plus format checks. Nine portable Java groups cover ZIP
contents/CRC, timezone stability, prefix resume, repeated verification, conflicts
and extra bytes, source changes, cancellation, invalid inputs and read-only
receipt checks. Host symlink creation was unavailable (`symlinkChecks=0`), so
that branch was skipped explicitly. Core is unchanged since the earlier 334
tests; no new Core/server/Web suite or Windows-window acceptance is claimed.

Three Android APKs were built with the existing debug key. The final APK SHA256
is `fb162f7e49bf8573a145a8f73f8bb5544cc089bbc12f24bb586ec9e92e4efe12`.
Independent ZIP/CRC, ARM64, 16 KiB alignment and Activity checks passed. All 631
compiler receipts retain opt0 except SHA2 opt3, with debug/overflow checks on and
the Original profiler off. Native library and Dex differ from the prior focus
APK; its four other package payloads are unchanged. Final product source freeze:
519 inputs, SHA256
`07c6a0152a5f7f555ffe35d368efc9a9793c0591f499aaa217152a621d7066c4`.

The actual run used the existing own API36 AVD with ARM64 native bridge, two CPUs,
2 GiB, host audio/cameras disabled, microphone permission denied, no room joined
and no capture/Writer/AAudio stream started. A previously synthetic Asha2 source
produced a finished native participant export: one 32,207,848-byte WAV, 47
original metadata files, a manifest/timeline and two inert lock files (52 files).
The participant/session completeness warning remains visible; this is not proof
of a complete multi-participant session or Original release.

Picker cancellation created no public document. A second explicit save through
the local Downloads provider produced a 32,285,755-byte ZIP, SHA256
`5efc72ab5a2f52958eb4aaa004c6ca2f1b37d45d2712adbde82ab30d20d00566`.
An independent reader checked all 52 local/central headers, CRCs and file SHA256
against both the journal inventory and the native export, including the WAV.
This checks the actual ZIP32 fixture, not ZIP64 limits.

Fault injection touched only this new UUID-named synthetic public ZIP, after
strict path/hash checks and a retained complete backup. An initial ADB stdin
transport wrote 2,471 rather than the intended 4,097 bytes; read-only comparison
confirmed the actual bytes were a valid prefix. No blind replay was performed.
After an explicit process restart, the URI/journal survived and the prefix stayed
unchanged until explicit resume appended 32,283,284 bytes. Rechecking appended
zero. A later binary ADB push changed one byte in the full target; verification
rejected it and preserved its corrupt hash. A guarded 4,097-byte valid prefix
then resumed by appending 32,281,658 bytes, restoring the original full hash.

Two API36 Downloads/media-provider crashes occurred after external ADB fixture
mutations and subsequent `rw` close: `SQLiteConstraintException`, UNIQUE
`files._data`, in `DownloadProvider.updateMediaProvider`/`onClose`. This is a
correlation in that test environment; provider data was not reset. The final
build added the read-only complete-receipt path. Its full verification appended
zero, then explicit rights release succeeded and retry failed with
SecurityException before opening a descriptor. The public ZIP and all 52 private
export files remained byte-identical. The final crash buffer contains the same
two earlier events and no additional event. Partial-write/provider robustness
remains qualified; this is not a general provider-failure fix.

All 671 prior archive files and 17 room files were byte-identical, with no new
room or recording. The app-private archive choice was switched off. The new
private export/journals, empty private archive lock and valid public ZIP remain.
The IME fixture was removed and the original IME restored; mic permission stays
denied. Product and owned SDK processes were stopped. The first ADB generation
guard rejected an identical process because a DateTime string conversion lost
fractional seconds; it left the daemon untouched. Read-only comparison confirmed
the exact generation, then the corrected tick comparison allowed normal stop.
Twelve files across the three APK stages were losslessly NTFS-compressed with
unchanged hashes; no original
recordings or evidence were deleted or moved. `.env`, lockfile, existing signing
key and main/HEAD/remote baseline are unchanged. No attachment, upload, commit or
deployment was made.

The AVD had an initial SystemUI ANR/Wait dialog and an unmeasured black first
picker-return frame that later rendered normally. No latency/performance claim
is derived from these runs. Physical devices, API26–35, other providers, cloud
documents, large ZIPs, routing/camera parity, Apple and Edge heat acceptance and
the earlier capture/Original-queue defects remain open. Next independent work:
reproduce and isolate the provider `rw` close failure without out-of-band ADB
mutation, then validate a second seekable provider and cancellation/lifecycle
boundaries. Direct SAF archive storage needs its own storage-contract design.

Local report: `work/task155-android-documents-verification.json`. Overall ticket
remains Todo under release comment110; there is no global wait dependency.

Contract references: [SAF document access](https://developer.android.com/training/data-storage/shared/documents-files),
[ContentResolver descriptor modes](https://developer.android.com/reference/android/content/ContentResolver),
[DocumentsContract](https://developer.android.com/reference/android/provider/DocumentsContract),
[ZipOutputStream](https://developer.android.com/reference/java/util/zip/ZipOutputStream).

Follow-up on the unchanged product freeze: two fresh Downloads fixtures passed
ContentResolver prefix/conflict/repeat cases without another provider crash.
The actual app also passed a controlled second provider's blocked-open/Home
cancellation, explicit copy, process restart/read-only verification and rights
release. The earlier ADB-correlated crashes remain qualified, not declared fixed.
Details [android-document-provider-tests.md](android-document-provider-tests.md).

The next unchanged-product run observed Home after actual write progress and
recovered the retained 2,295,542-byte prefix through the same URI. A guarded
test-provider kill also caused Android to terminate the client with DEPENDENCY
DIED; its 11,853,824-byte prefix/journal survived and resumed after explicit
restart. Both results equal the known complete ZIP; repeat verification used
only `r` and appended zero. A StorageManager proxy failed the required lock and
was rejected with an empty target. Blocked writes, in-flight revocation and
cloud/physical acceptance remain open; the detailed report qualifies these paths.


## Isolated normal client: partial recording ZIP and owner lifecycle

2026-11-08 / TASK-0155 turn163: actual Android Slint document owner on the partial recording package.

Build with `scripts/native-android-build.ps1 -SignDebug -DocumentOwnerProbe`.
The switch selects `tests/android-document-owner/AndroidManifest.xml`: separate
application ID `org.localtake.documentowner`, label and testOnly. Normal Java
classes/resources, Rust features, Slint entry, native Activity class
`org.localtake.studio.LocalTakeActivity` and library `localtake_native` remain
the normal ones. The product manifest is unchanged. This variant requests the
same permissions but does not grant camera/microphone access or open sources.
Do not install over or start the retained product `org.localtake.studio`.

One fresh offline/locked/jobs2 ARM64 dev build from637frozen inputs succeeded
(Cargo1m27s, opt0, SHA2opt3, debug/overflow checks on). APK57893585B/SHA
0e2e3c6ec91e57cb8ece64df21ce337d497f21ec094dd27d97d73672fc273374.
Independent ZIP/CRC, ELF/ABI/exports,16KiB alignment and decoded manifest checks
passed.21native warnings,1Slint deprecated warning/build-tools fallback,3javac
obsolete-options warnings and8signer warning lines are retained. No old normal
native payload was reused; existing controlled-provider APK was reused by hash.

The actual API36 AVD/ARM64 bridge run used fresh private copies of25synthetic
archive files782696B and the11file213372B package from161/162. Actual Slint
buttons select internal originals, App export folder and the5aab8fc2/2639cf42
participant, then run the normal recording-export actor. Its result has1MP4
200839B,5metadata files and3warnings/retained remnants. The whole seeded package
and archive remain byte/mode/mtime/file-ID identical. The separately named
4498B `.pending-media-export-0VxlAR` and final manifest retain different IDs.

The actual ZIP save callback opens the system picker and selects the controlled
provider. After an observed blocked rw open, actual Home cancels the provider
signal and the observed Java document worker exits:0opened descriptors,0target
bytes, pending journal. Explicit UI resume then appends215980B and confirms full
readback. Same-process repeat and a repeat after normal close/new process both
use only r and append0. Three opened/closed descriptors:rw1/r2;1cancelled open,
1new document. Complete ZIP215980B/SHA
d989983ff00986221dbcddebe53254013759ed1ecc8111a4dd174f9794263904 matches162.
Independent reader checks every local/central ZIP32 header,CRC and complete
payload against the source and journal for all3readbacks.

Regular Back closes the Activity; native main/session/document threads disappear.
A normal new Activity opens in the same Java process. After another regular
close, only the verified idle own Java process is stopped. A fresh process
restores the saved journal without any automatic provider access, then the actual
UI check succeeds. The unchanged source requires joins before native return;
thread exit/reopen are observed, the join call itself has no new instrumentation.
UI rights release succeeds.47private files1216695B from both test packages are
fully copied and byte/metadata compared before own uninstall.

One retained preparation failure: recursive Windows adb push exits0 while
reporting15cannot-lstat errors on long local paths.10archive and11export files
were already present. Full read-only subset comparison precedes transferring
only the15missing files through short flat host copies, same installations.
Two retained read-only collector failures assumed equal strings for/data/data
and/data/user/0. Inspection proves identical directory and all11file IDs; the
corrected collector validates exact private aliases and actual IDs. No client,
picker or document action is replayed. Current/recorded checks pass; allAttempted
remainsfalse. No production Rust/Java/policies changed.

Fresh old-product baseline/final checks preserve18rooms,671archive files,
59private export/journal files,3public ZIPs,APK/settings. Camera/mic denied,
archive off, IME/display unchanged. Crash buffers0B before/after; initial SystemUI
ANR/Wait is separately retained, no stability/latency claim. Own AVD/ADB stop
normally; unrelated Cargo is observed and left untouched.36synthetic staged
inputs996068B remain under the own UUID in/data/local/tmp, backed by host copies.
No sensor/room/network/peer, new codec/pixel decode, active-worker kill, attachment,
upload, commit, deployment or cache cleanup.

sourceComplete/sessionMembershipVerified/uncommittedCopied/retirementAllowed
remainfalse; metadataVerified remainstrue. A ZIP receipt does not certify complete
media/session coverage. This exact normal Android UI/owner/journal case is closed.
Physical Edge/thermal, sensor/Clock admission, Apple/platform/mixed acceptance,
direct SAF archives, cloud providers/ZIP64 and power-loss boundaries remain open.
CAPTURE_SUPPORTED=false. OverallTodo. Local evidence:
work/task155-document-owner-{recorded-check,verification,final-rehash,next-work}.json.
