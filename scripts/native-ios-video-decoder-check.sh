#!/bin/sh
# SDK syntax/availability checks only. No app, decoder, device, signing or install.
set -eu
test "$(uname -s)" = Darwin || { echo 'An actual Mac with Xcode is required.' >&2; exit 2; }
task_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$task_root"
test "$#" -eq 0 || { echo 'No arguments are supported.' >&2; exit 2; }
for task_sdk in iphoneos iphonesimulator; do
    task_sdk_path=$(xcrun --sdk "$task_sdk" --show-sdk-path)
    case "$task_sdk" in
        iphoneos) task_target=arm64-apple-ios17.0 ;;
        iphonesimulator) task_target=arm64-apple-ios17.0-simulator ;;
    esac
    xcrun --sdk "$task_sdk" clang -target "$task_target" -isysroot "$task_sdk_path" \
        -std=c11 -fblocks -Wall -Wextra -Werror -Wunguarded-availability \
        -fsyntax-only tests/ios-video-decoder/abi.m
done
