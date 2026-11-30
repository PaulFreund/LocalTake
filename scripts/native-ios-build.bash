#!/usr/bin/env bash
# Local, unsigned builds only. Never installs targets, signs, runs or deploys.
set -euo pipefail

fail() { printf '%s\n' "$*" >&2; exit 2; }

plan() {
    local platform="$1" architectures="$2" configuration="$3" arch target
    case "$configuration" in Debug) task_profile=debug ;; Release) task_profile=release ;; *) fail 'Configuration must be Debug or Release.' ;; esac
    task_targets=()
    task_seen=' '
    # ARCHS is Xcode's whitespace-separated list; only these fixed values pass.
    for arch in $architectures; do
        case "$platform:$arch" in
            iphoneos:arm64) target=aarch64-apple-ios ;;
            iphonesimulator:arm64) target=aarch64-apple-ios-sim ;;
            iphonesimulator:x86_64) target=x86_64-apple-ios ;;
            *) fail 'Unsupported iOS platform/architecture combination.' ;;
        esac
        case "$task_seen" in *" $target "*) fail 'Duplicate architecture.' ;; esac
        task_seen="$task_seen$target "
        task_targets+=("$target")
    done
    [[ -n "${task_targets[0]-}" ]] || fail 'No iOS architecture supplied.'
}

task_mode=build
case "${1-}" in
    --plan)
        (($# == 4)) || fail 'Usage: native-ios-build.bash --plan PLATFORM ARCHS CONFIGURATION'
        plan "$2" "$3" "$4"
        for task_target in "${task_targets[@]}"; do printf '%s|%s\n' "$task_target" "$task_profile"; done
        exit 0
        ;;
    --check)
        (($# == 2)) || fail 'Usage: native-ios-build.bash --check RUST_TARGET'
        task_mode=check
        case "$2" in
            aarch64-apple-ios) plan iphoneos arm64 Debug ;;
            aarch64-apple-ios-sim) plan iphonesimulator arm64 Debug ;;
            x86_64-apple-ios) plan iphonesimulator x86_64 Debug ;;
            *) fail 'Unsupported iOS Rust target.' ;;
        esac
        ;;
    '')
        (($# == 0)) || fail 'Unexpected empty argument.'
        plan "${PLATFORM_NAME-}" "${ARCHS-}" "${CONFIGURATION-}"
        [[ "${CODE_SIGNING_ALLOWED-}" == NO ]] || fail 'Only CODE_SIGNING_ALLOWED=NO builds are supported.'
        ;;
    *) fail 'Use no arguments from Xcode, --check RUST_TARGET, or --plan PLATFORM ARCHS CONFIGURATION.' ;;
esac

[[ "$(uname -s)" == Darwin ]] || fail 'An actual Mac with Xcode and the selected SDK is required.'
task_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$task_root"
command -v cargo >/dev/null || fail 'Existing cargo is required.'
command -v rustup >/dev/null || fail 'Existing rustup is required; no toolchain is installed by this script.'
task_installed=$(rustup target list --installed)
for task_target in "${task_targets[@]}"; do
    [[ $'\n'"$task_installed"$'\n' == *$'\n'"$task_target"$'\n'* ]] || fail "Rust target is not installed: $task_target"
done
case "${task_targets[0]}" in aarch64-apple-ios) task_sdk=iphoneos ;; *) task_sdk=iphonesimulator ;; esac
export SDKROOT
SDKROOT=$(xcrun --sdk "$task_sdk" --show-sdk-path)
[[ -d "$SDKROOT" ]] || fail 'Selected Xcode SDK is unavailable.'
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-17.0}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
case "$CARGO_BUILD_JOBS" in 1|2) ;; *) fail 'Use one or two Cargo jobs.' ;; esac
export CARGO_INCREMENTAL=0

# Cargo's limited paths override preserves the pinned dependency graph. The
# helper verifies the cached archive and changes only a private output copy.
task_nix_config=''
prepare_ios_nix() {
    command -v node >/dev/null || fail 'Existing Node.js is required for the pinned iOS nix workaround.'
    task_nix_config=$(node "$task_root/scripts/native-ios-nix.mjs" --prepare "$task_root" "$1") || fail 'Could not prepare the pinned iOS nix workaround.'
}
ios_cargo() {
    local task_status=0
    cargo --config "$task_nix_config" "$@" || task_status=$?
    node "$task_root/scripts/native-ios-nix.mjs" --verify "$task_root" "$task_nix_config" || fail 'iOS lock or private dependency bytes changed during Cargo.'
    return "$task_status"
}

if [[ "$task_mode" == check ]]; then
    case "${task_targets[0]}" in x86_64-apple-ios) task_clang_arch=x86_64 ;; *) task_clang_arch=arm64 ;; esac
    task_clang_target="$task_clang_arch-apple-ios$IPHONEOS_DEPLOYMENT_TARGET"
    if [[ "$task_sdk" == iphonesimulator ]]; then task_clang_target="$task_clang_target-simulator"; fi
    for task_contract in tests/ios-lifecycle/abi.m tests/ios-camera-source/abi.m tests/ios-video-encoder/abi.m tests/ios-screen-capture/abi.m tests/ios-screen-capture/sck-abi.m tests/ios-screen-capture/sck-source-abi.m tests/ios-screen-capture/sck-pixels-abi.m tests/ios-screen-capture/sck-size-abi.m tests/ios-screen-capture/sck-bgra-abi.m; do
        printf 'Checking iOS SDK contract: %s\n' "$task_contract"
        xcrun --sdk "$task_sdk" clang -target "$task_clang_target" -isysroot "$SDKROOT" \
            -fobjc-arc -fblocks -Wall -Wextra -Werror -fsyntax-only "$task_contract"
    done
    # Compile checking still requires the real Apple toolchain and SDK. This is
    # not a linker, package, simulator or device acceptance result.
    prepare_ios_nix "${CARGO_TARGET_DIR:-$task_root/target}/localtake-ios-deps"
    ios_cargo check -p localtake-native --bin localtake-native --locked --offline --target "${task_targets[0]}" -j "$CARGO_BUILD_JOBS"
    exit 0
fi

: "${DERIVED_FILE_DIR:?Xcode DERIVED_FILE_DIR is required}"
: "${TARGET_BUILD_DIR:?Xcode TARGET_BUILD_DIR is required}"
: "${EXECUTABLE_PATH:?Xcode EXECUTABLE_PATH is required}"
[[ "$DERIVED_FILE_DIR" == /* && "$TARGET_BUILD_DIR" == /* ]] || fail 'Xcode output directories must be absolute.'
case "/$EXECUTABLE_PATH/" in *'/../'*|*'/./'*|*'//'*) fail 'Invalid Xcode executable path.' ;; esac
export CARGO_TARGET_DIR="$DERIVED_FILE_DIR/localtake-cargo"
mkdir -p -- "$CARGO_TARGET_DIR"
prepare_ios_nix "$CARGO_TARGET_DIR/localtake-ios-deps"
task_outputs=()
task_build_args=(--locked --offline)
if [[ "$task_profile" == release ]]; then
    task_build_args+=(--release)
    export CARGO_PROFILE_RELEASE_DEBUG="${CARGO_PROFILE_RELEASE_DEBUG:-1}"
    # The workspace strips release binaries. Keep DWARF until Xcode's dSYM
    # extraction; stripping first would leave dsymutil no debug information.
    export CARGO_PROFILE_RELEASE_STRIP=none
fi
for task_target in "${task_targets[@]}"; do
    # Prevent ld's default ad-hoc signature too; CODE_SIGNING_ALLOWED=NO alone
    # only controls Xcode. These local executables are never installed or run.
    ios_cargo rustc -p localtake-native --bin localtake-native --target "$task_target" -j "$CARGO_BUILD_JOBS" "${task_build_args[@]}" -- -C link-arg=-Wl,-no_adhoc_codesign
    task_outputs+=("$CARGO_TARGET_DIR/$task_target/$task_profile/localtake-native")
done
task_output="$TARGET_BUILD_DIR/$EXECUTABLE_PATH"
[[ ! -L "$task_output" && ! -d "$task_output" ]] || fail 'Refusing a linked/directory executable destination.'
mkdir -p -- "$(dirname -- "$task_output")"
xcrun lipo -create -output "$task_output" "${task_outputs[@]}"
chmod 755 "$task_output"
# Xcode supplies dSYM paths even for Debug's plain DWARF setting. Extract
# symbols only when requested, while retaining Release archive symbols.
if [[ "$task_profile" == release || "${DEBUG_INFORMATION_FORMAT-}" == dwarf-with-dsym ]] &&
   [[ -n "${DWARF_DSYM_FOLDER_PATH-}" && -n "${DWARF_DSYM_FILE_NAME-}" ]]; then
    mkdir -p -- "$DWARF_DSYM_FOLDER_PATH"
    xcrun dsymutil "$task_output" -o "$DWARF_DSYM_FOLDER_PATH/$DWARF_DSYM_FILE_NAME"
fi
