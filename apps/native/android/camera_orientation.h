#ifndef LOCALTAKE_CAMERA_ORIENTATION_H
#define LOCALTAKE_CAMERA_ORIENTATION_H
#include <stdint.h>
#include <stddef.h>
#include <string.h>

/* Exact clockwise NV12 permutation. Rotate luma samples and whole UV pairs,
 * never individual chroma bytes. All rejection precedes any output mutation.
 * No allocation, callbacks, retained pointers, resampling or metadata changes. */
static int camera_rotate_nv12(const uint8_t *input, size_t input_length,
        uint8_t *output, size_t output_length, uint32_t width, uint32_t height,
        int32_t angle) {
    if (input == NULL || output == NULL || width < 16 || width > 3840
            || height < 16 || height > 2160 || (width & 1u) || (height & 1u)
            || (angle != 0 && angle != 90 && angle != 180 && angle != 270)) return 0;
    uint32_t ow = (angle == 90 || angle == 270) ? height : width;
    uint32_t oh = (angle == 90 || angle == 270) ? width : height;
    if (ow > 3840 || oh > 2160) return 0;
    size_t area = (size_t)width * height, length = area * 3u / 2u;
    if (input_length != length || output_length != length
            || (uintptr_t)input > UINTPTR_MAX - length
            || (uintptr_t)output > UINTPTR_MAX - length) return 0;
    if ((uintptr_t)input < (uintptr_t)output + length
            && (uintptr_t)output < (uintptr_t)input + length) return 0;
    if (angle == 0) { memcpy(output, input, length); return 1; }
    for (uint32_t plane = 0; plane < 2; ++plane) {
        uint32_t w = plane == 0 ? width : width / 2u;
        uint32_t h = plane == 0 ? height : height / 2u;
        uint32_t target_w = plane == 0 ? ow : ow / 2u;
        size_t base = plane == 0 ? 0 : area, step = plane == 0 ? 1u : 2u;
        for (uint32_t y = 0; y < h; ++y) {
            for (uint32_t x = 0; x < w; ++x) {
                uint32_t dx, dy;
                if (angle == 90) { dx = h - y - 1u; dy = x; }
                else if (angle == 180) { dx = w - x - 1u; dy = h - y - 1u; }
                else { dx = y; dy = w - x - 1u; }
                size_t source = base + ((size_t)y * w + x) * step;
                size_t target = base + ((size_t)dy * target_w + dx) * step;
                output[target] = input[source];
                if (plane != 0) output[target + 1u] = input[source + 1u];
            }
        }
    }
    return 1;
}
#endif
