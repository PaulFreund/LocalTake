# Isolated Android input probe

This separate test APK uses a real `InputMethodService` and its current
`InputConnection`. It is never packaged into LocalTake. Install and enable it
only in an owned, disposable LocalTake AVD with synthetic text. Its receiver
requires Android's `DUMP` permission (the ADB shell has it), rejects editors
outside `org.localtake.studio`, limits text to 4096 UTF-16 units, and has no
network or sensor permissions.

Build with the existing debug key and SDK 36 / Build-Tools 36.0.0:

```powershell
pwsh -File scripts/native-android-input-probe-build.ps1
```

The build prints the APK path and hash under a new `work/android-input-probe-*`
directory; it neither installs nor enables anything. On the explicitly selected
test serial, save `settings get secure default_input_method` and
`settings get secure enabled_input_methods` before installing. Wait until
`ime list -a -s` actually contains `org.localtake.inputprobe/.ProbeIme`; package
installation can complete before input-method discovery. Enable and select that
IME, start LocalTake, and focus a text field. The small test input view identifies
the active IME.

The device descriptor supplies `directory`, `avdHome`, `avdPath`, `avdName`,
`serial`, and `sdk`. The scripts accept only explicitly named LocalTake test AVDs
under this project's `work` directory, and verify the connected AVD name.

```powershell
node scripts/native-android-input.mjs work/device.json read
node scripts/native-android-input.mjs work/device.json replace AndroidProbe
node scripts/native-android-input.mjs work/device.json compose 日本
node scripts/native-android-input.mjs work/device.json commit 日本語
node scripts/native-android-input.mjs work/device.json burst abcdefghijklmnopqrstuvwxyz
node scripts/native-android-input.mjs work/device.json batch abcdefghijklmnopqrstuvwxyz
```

`replace` selects the current text and commits a replacement. `burst` issues
individual code-point commits without waits; `batch` surrounds the same commits
with a batch edit. `read` reports text before/inside/after the selection. Text
travels as base64 UTF-8, independently of shell quoting or Unicode encoding.
The returned connection state is not an application callback acknowledgement.
Wait for all queued native updates to settle before clearing the next case;
short fixed delays can produce misleading partial reads and carry-over.
Validate accepted form values separately through an isolated application action.

At cleanup, restore the original IME, disable and uninstall **only**
`org.localtake.inputprobe`, and verify both saved settings match. Preserve
LocalTake's app data and recordings. Stop the owned emulator normally.

The preliminary TASK-0155 run on 2026-11-05 was checkpointed for coordinated
ENVY maintenance. Whole commits, batch edits and composition matched; rapid
events need a better queue-settling check before conclusions. No physical
keyboard, OEM IME or general text-input acceptance is established.

After the explicit maintenance release, `waitForInputText` now observes the
expected connection text remaining stable for two seconds, within a bounded
window. This is an observation interval, not a native queue acknowledgement or
a latency benchmark. A new eight-case run additionally clicked the real Slint
create button and checked the JSON body accepted by an isolated loopback HTTP
fixture. That fixture always returns an error and creates no room.

Rapid lowercase hardware events, whole Unicode commits, long/Unicode IME bursts,
Unicode batches and Japanese composition all matched their actual form values.
Two controlled cases exposed a separate problem: `AndroidProbe` through ADB
became `androidprobe`, and an explicit Shift+A became `a`, including in the
native form request. These failures are retained. The pinned Slint Android key
mapper resolves key codes to fixed text without the device character map;
this is a candidate cause, not a physical keyboard qualification. The new
coordinated maintenance pause interrupted further implementation. Checkpoint:
`work/task155-android-input-settled-checkpoint.json`. Next: correct and qualify
printable hardware-key mapping without changing the IME path or special keys.

API contracts: [InputMethodService](https://developer.android.com/reference/android/inputmethodservice/InputMethodService)
and [InputConnection](https://developer.android.com/reference/android/view/inputmethod/InputConnection).
