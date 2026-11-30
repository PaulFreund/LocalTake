#!/bin/sh
# SDK ABI, synthetic inventory tests and real target builds. Never starts a
# sensor, output, inventory probe, signer, packaging step or installation.
set -eu
if [ "$(uname -s)" != Darwin ]; then
    echo 'This check requires macOS with Xcode tools and the macOS SDK.' >&2
    exit 2
fi
case "${1-}" in
    '') ;;
    --offline) ;;
    *) echo 'Usage: sh scripts/native-macos-devices-check.sh [--offline]' >&2; exit 2 ;;
esac
if [ "$#" -gt 1 ]; then
    echo 'Usage: sh scripts/native-macos-devices-check.sh [--offline]' >&2
    exit 2
fi
task_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$task_root"
sw_vers
xcodebuild -version
xcrun --sdk macosx --show-sdk-version
rustc --version --verbose
cargo --version
xcrun --sdk macosx clang -std=c11 -Wall -Wextra -Werror -fsyntax-only tests/macos-audio-devices/abi.c
xcrun --sdk macosx clang -fobjc-arc -Wall -Wextra -Werror -fsyntax-only tests/macos-camera-devices/abi.m
xcrun --sdk macosx clang -fobjc-arc -Wall -Wextra -Werror -fsyntax-only tests/macos-folder-picker/abi.m
xcrun --sdk macosx clang -fobjc-arc -fblocks -Wall -Wextra -Werror -fsyntax-only tests/macos-system-lifecycle/abi.m
xcrun --sdk macosx clang -fobjc-arc -fblocks -Wall -Wextra -Werror -fsyntax-only tests/macos-microphone-permission/abi.m
plutil -lint apps/native/macos/Info.plist
xcrun --sdk macosx clang -std=c11 -fblocks -Wall -Wextra -Werror -fsyntax-only tests/macos-audio-input/abi.c
xcrun --sdk macosx clang -std=c11 -fblocks -Wall -Wextra -Werror -fsyntax-only tests/macos-video-encoder/abi.c
xcrun --sdk macosx clang -std=c11 -fblocks -Wall -Wextra -Werror -fsyntax-only tests/macos-video-decoder/abi.c
xcrun --sdk macosx clang -fobjc-arc -fblocks -Wall -Wextra -Werror -fsyntax-only tests/macos-camera-source/abi.m
xcrun --sdk macosx clang -fobjc-arc -fblocks -Wall -Wextra -Werror -fsyntax-only tests/macos-screen-picker/abi.m
xcrun --sdk macosx clang -fobjc-arc -fblocks -Wall -Wextra -Werror -fsyntax-only tests/macos-screen-stream/abi.m
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
cargo test -p localtake-native --bin localtake-native --locked "$@" devices:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" folder_picker:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" system_lifecycle:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" macos_microphone:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" macos_security:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" macos_screen:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" audio_source::macos:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" video_source::macos:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" idle_audio:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" media_recorder:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" playback:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" video_encoder:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" video_display:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" video_worker:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --locked "$@" live_camera:: -- --test-threads=2
cargo build -p localtake-native --bin localtake-native --example device_probe --locked "$@"
