# Isolated Camera2 Source emulator diagnostic; normal clients use the ARM64 file.
set(ANDROID_ABI x86_64 CACHE STRING "" FORCE)
set(ANDROID_PLATFORM android-26 CACHE STRING "" FORCE)
set(ANDROID_STL c++_static CACHE STRING "" FORCE)
include("$ENV{ANDROID_NDK_ROOT}/build/cmake/android.toolchain.cmake")
