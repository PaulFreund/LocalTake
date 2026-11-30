# LocalTake Android character mapping

This directory is the crates.io `i-slint-backend-android-activity` 1.18.1 source,
selected by the root Cargo patch. `UPSTREAM.json` records the original file
hashes and crate checksum. Upstream source/copyright/license files are retained;
registry cache markers and the dependency crate's own lockfile are omitted.
The application workspace lockfile remains authoritative. This is not a new
published dependency or a Slint version upgrade.

Only `androidwindowadapter.rs` changes: known ASCII printable key codes use
Android's device `KeyCharacterMap` and the event's modifier state with the
application's `android-activity` 0.6 feature. A fixed keycode table alone turned
`AndroidProbe` into `androidprobe` and explicit Shift+A into `a`, both confirmed
through the real Slint form and Rust HTTP request before this patch.

Special/control key identities, event kinds, repeats, dispatch results and IME
composition retain the upstream paths. Character-map failures, control characters
used by shortcuts, dead-key results and unsupported mappings retain the previous
fallback. This patch does not claim complete dead-key/keyboard-layout support;
that requires further platform qualification. The legacy 0.5 feature is unchanged.

Remove the local patch when an upstream pinned version provides the same fix,
after repeating the input/form, shortcut, Back and IME checks. Do not silently
edit the global Cargo registry. API contract:
[android-activity 0.6.1](https://docs.rs/android-activity/0.6.1/android_activity/struct.AndroidApp.html#method.device_key_character_map).
