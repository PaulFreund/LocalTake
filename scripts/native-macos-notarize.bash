#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 4 || "$(uname -s)" != Darwin ]]; then
    printf '%s\n' 'Usage on macOS: bash scripts/native-macos-notarize.bash INPUT.app OUTPUT.zip DEVELOPER_ID_SHA1 KEYCHAIN_PROFILE' >&2
    exit 2
fi

input="$1"
output="$2"
identity="$3"
profile="$4"
if [[ "$input" != *.app || ! -d "$input" || "$output" != *.zip || -e "$output" || ! "$identity" =~ ^[[:xdigit:]]{40}$ || -z "$profile" ]]; then
    printf '%s\n' 'Provide a LocalTake app, a new ZIP path, and the intended Developer ID and notary profile.' >&2
    exit 2
fi
bundle_id="$(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$input/Contents/Info.plist")"
if [[ "$bundle_id" != dev.localtake.native ]]; then
    printf '%s\n' 'Unexpected app bundle identifier.' >&2
    exit 2
fi

stage="$(mktemp -d "${TMPDIR:-/tmp}/localtake-notary.XXXXXXXX")"
printf 'Signing work directory %s\n' "$stage"
app="$stage/LocalTake.app"
/usr/bin/ditto "$input" "$app"
/usr/bin/codesign --force --options runtime --timestamp --sign "$identity" "$app"
/usr/bin/codesign --verify --deep --strict "$app"
/usr/bin/ditto -c -k --keepParent "$app" "$stage/submission.zip"
/usr/bin/xcrun notarytool submit "$stage/submission.zip" --keychain-profile "$profile" --wait
/usr/bin/xcrun stapler staple "$app"
/usr/bin/xcrun stapler validate "$app"
/usr/sbin/spctl --assess --type execute "$app"
/usr/bin/ditto -c -k --keepParent "$app" "$stage/LocalTake.zip"
if ! (set -o noclobber; cat "$stage/LocalTake.zip" > "$output"); then
    printf '%s\n' 'Verified ZIP remains in the signing work directory.' >&2
    exit 1
fi
/usr/bin/shasum -a 256 "$output"
