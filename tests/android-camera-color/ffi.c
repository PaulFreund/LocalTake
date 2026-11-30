#include "../../apps/native/android/camera_color.h"
#include "../android-camera2-source/color_shift.h"
/* Test-only DLL wrapper for the exact production C header. */
__declspec(dllexport) uint32_t color_index_contract(int32_t code) {
    return camera_shift_channel_index(code);
}
__declspec(dllexport) int color_shift_contract(uint8_t *bytes, size_t length,
        uint32_t w, uint32_t h, const uint32_t *table, size_t entries) {
    return camera_shift_jfif_nv12(bytes, length, w, h, table, entries);
}
__declspec(dllexport) int color_contract(uint8_t *bytes, size_t length, uint32_t w,
        uint32_t h, const uint32_t *table, size_t entries) {
    return camera_jfif_nv12(bytes, length, w, h, table, entries);
}
