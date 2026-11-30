# The native C codec and Rust linker use the same ABI and minimum API. Keep
# this target-specific file separate from Slint's Java SDK platform selection.
set(ANDROID_ABI arm64-v8a CACHE STRING "" FORCE)
set(ANDROID_PLATFORM android-26 CACHE STRING "" FORCE)
set(ANDROID_STL c++_static CACHE STRING "" FORCE)
include("$ENV{ANDROID_NDK_ROOT}/build/cmake/android.toolchain.cmake")
