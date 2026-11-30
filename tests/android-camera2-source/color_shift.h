#ifndef LOCALTAKE_CAMERA_COLOR_SHIFT_H
#define LOCALTAKE_CAMERA_COLOR_SHIFT_H
#include <stdint.h>
#include <stddef.h>
#ifndef LOCALTAKE_COLOR_VALIDATED
#define LOCALTAKE_COLOR_VALIDATED() ((void)0)
#endif
#ifndef LOCALTAKE_COLOR_FINISHED
#define LOCALTAKE_COLOR_FINISHED() ((void)0)
#endif

/* Default Camera2 JFIF/sRGB -> BT709 limited NV12. Same Q16 arithmetic as the
 * portable Rust reference. No allocation, retained pointer, Java callback or I/O.
 * All validation precedes mutation; LUT words use the CPU's native byte order. */
static uint32_t camera_shift_channel_index(int32_t code) {
    if (code < 0) code = 0;
    if (code > 255 * 65536) code = 255 * 65536;
    /* Exact nearest-sample division by 4080 = 16 * 255. After the first
     * shift the domain is 0..1044607; these two unsigned folds divide that
     * entire domain by 255 exactly. The host contract exhausts every one of
     * the 16711681 clamped Q16 codes against ordinary integer division. */
    uint32_t index = (uint32_t)(code + 2040) >> 4;
    index++;
    index += index >> 8;
    index += index >> 16;
    return index >> 8;
}
static int64_t camera_shift_channel(const uint32_t *table, int32_t code) {
    return (int64_t)table[camera_shift_channel_index(code)];
}
static uint8_t camera_shift_pixel(const uint32_t *table, uint8_t y, int32_t cb, int32_t cr,
        int64_t *sum_cb, int64_t *sum_cr) {
    int32_t base = (int32_t)y * 65536;
    int64_t r = camera_shift_channel(table, base + 91881 * cr);
    int64_t g = camera_shift_channel(table, base - 22553 * cb - 46802 * cr);
    int64_t b = camera_shift_channel(table, base + 116130 * cb);
    int64_t luma = (13933 * r + 46871 * g + 4732 * b + 32768) / 65536;
    *sum_cb += (b - luma) * 35318;
    *sum_cr += (r - luma) * 41615;
    return (uint8_t)(16 + (219 * luma + 32768) / 65536);
}
static uint8_t camera_shift_chroma(int64_t sum) {
    int64_t value = sum * 224, denominator = INT64_C(17179869184);
    int64_t rounded = value < 0 ? -((-value + denominator / 2) / denominator)
        : (value + denominator / 2) / denominator;
    int64_t code = 128 + rounded;
    return (uint8_t)(code < 16 ? 16 : code > 240 ? 240 : code);
}
static int camera_shift_jfif_nv12(uint8_t *bytes, size_t length, uint32_t width,
        uint32_t height, const uint32_t *table, size_t entries) {
    if (bytes == NULL || table == NULL || width < 16 || width > 3840
            || height < 16 || height > 2160 || (width & 1u) || (height & 1u)
            || entries != 4097 || ((uintptr_t)table & 3u) != 0) return 0;
    size_t area = (size_t)width * height, table_bytes = 4097u * sizeof(uint32_t);
    if (length != area * 3u / 2u || (uintptr_t)bytes > UINTPTR_MAX - length
            || (uintptr_t)table > UINTPTR_MAX - table_bytes) return 0;
    if ((uintptr_t)bytes < (uintptr_t)table + table_bytes
            && (uintptr_t)table < (uintptr_t)bytes + length) return 0;
    if (table[0] != 0 || table[4096] != 65536) return 0;
    for (size_t i = 1; i < 4097; ++i)
        if (table[i] > 65536 || table[i] < table[i - 1]) return 0;
    LOCALTAKE_COLOR_VALIDATED();
    uint8_t *uvs = bytes + area;
    for (uint32_t row = 0; row < height / 2u; ++row) {
        for (uint32_t col = 0; col < width / 2u; ++col) {
            size_t uv = (size_t)row * width + col * 2u;
            int32_t cb = (int32_t)uvs[uv] - 128, cr = (int32_t)uvs[uv + 1] - 128;
            size_t top = (size_t)row * 2u * width + col * 2u;
            int64_t sum_cb = 0, sum_cr = 0;
            bytes[top] = camera_shift_pixel(table, bytes[top], cb, cr, &sum_cb, &sum_cr);
            bytes[top + 1] = camera_shift_pixel(table, bytes[top + 1], cb, cr, &sum_cb, &sum_cr);
            bytes[top + width] = camera_shift_pixel(table, bytes[top + width], cb, cr, &sum_cb, &sum_cr);
            bytes[top + width + 1] = camera_shift_pixel(table, bytes[top + width + 1], cb, cr, &sum_cb, &sum_cr);
            uvs[uv] = camera_shift_chroma(sum_cb);uvs[uv + 1] = camera_shift_chroma(sum_cr);
        }
    }
    LOCALTAKE_COLOR_FINISHED();
    return 1;
}
#endif
