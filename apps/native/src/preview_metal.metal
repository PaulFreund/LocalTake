#include <metal_stdlib>
using namespace metal;

struct Preview {
    uint source_width;
    uint source_height;
    uint width;
    uint height;
    int matrix[6];
    uint transfer;
};

enum { Monochrome, Srgb, Bt709 };
using Plane = texture2d<float, access::read>;

inline uint luma(Plane plane, uint2 p, constant Preview &) {
    return uint(plane.read(p).r * 255.0f + 0.5f);
}

inline uint2 chroma(Plane plane, uint2 p, constant Preview &) {
    return uint2(plane.read(p).rg * 255.0f + 0.5f);
}

inline uint luma(const device uchar *plane, uint2 p, constant Preview &preview) {
    return plane[p.y * preview.source_width + p.x];
}

inline uint2 chroma(const device uchar *plane, uint2 p, constant Preview &preview) {
    uint offset = p.y * preview.source_width + p.x * 2;
    return uint2(plane[offset], plane[offset + 1]);
}

// The same pixel-centre taps and 1/256 bilinear weights as thumbnail_planes.
inline uint tap(uint pixel, uint input, uint output) {
    return max((2 * pixel + 1) * input * 256 / (2 * output), 128u) - 128;
}

template <typename Luma>
inline uint scale_luma(Luma y, uint2 p, constant Preview &preview, thread uint2 &first) {
    uint2 source(preview.source_width, preview.source_height);
    uint2 target(preview.width, preview.height);
    if (all(source == target)) {
        first = p;
        return luma(y, p, preview);
    }
    if (any(target > source)) {
        uint2 at(tap(p.x, source.x, target.x), tap(p.y, source.y, target.y));
        first = min(at >> 8, source - 1);
        uint2 second = min(first + 1, source - 1);
        uint2 fraction = at & 255;
        uint top = luma(y, first, preview) * (256 - fraction.x)
            + luma(y, uint2(second.x, first.y), preview) * fraction.x;
        uint bottom = luma(y, uint2(first.x, second.y), preview) * (256 - fraction.x)
            + luma(y, second, preview) * fraction.x;
        return (top * (256 - fraction.y) + bottom * fraction.y + 32768) >> 16;
    }

    // Chroma uses the first sample, luma the rounded mean of the entire box.
    first = p * source / target;
    uint2 end = (p + 1) * source / target;
    uint count = (end.x - first.x) * (end.y - first.y);
    uint sum = 0;
    for (uint row = first.y; row < end.y; ++row) {
        for (uint col = first.x; col < end.x; ++col) {
            sum += luma(y, uint2(col, row), preview);
        }
    }
    return (sum + count / 2) / count;
}

template <typename Luma, typename Chroma>
inline void write_pixel(Luma y, Chroma uv, device uchar *output, const device uchar *lut,
                        constant Preview &preview, uint2 p) {
    if (p.x >= preview.width || p.y >= preview.height) {
        return;
    }
    uint2 first;
    uint value = scale_luma(y, p, preview, first);
    uint offset = 3 * (p.y * preview.width + p.x);
    if (preview.transfer == Monochrome) {
        output[offset] = output[offset + 1] = output[offset + 2] = uchar(value);
        return;
    }
    int2 c = int2(chroma(uv, first / 2, preview)) - 128;
    constant int *m = preview.matrix;
    int base = m[0] * (int(value) - m[5]);
    int3 code = clamp(base + int3(m[1] * c.y, m[2] * c.x + m[3] * c.y, m[4] * c.x), 0, 255 * 65536);
    for (uint i = 0; i < 3; ++i) {
        output[offset + i] = preview.transfer == Bt709 ? lut[(code[i] + 2040) / 4080]
                                                      : uchar((code[i] + 32768) >> 16);
    }
}

kernel void nv12_planes_preview(Plane y [[texture(0)]], Plane uv [[texture(1)]],
                                device uchar *output [[buffer(0)]],
                                const device uchar *lut [[buffer(1)]],
                                constant Preview &preview [[buffer(2)]],
                                uint2 p [[thread_position_in_grid]]) {
    write_pixel(y, uv, output, lut, preview, p);
}

kernel void nv12_buffer_preview(const device uchar *nv12 [[buffer(3)]],
                                device uchar *output [[buffer(0)]],
                                const device uchar *lut [[buffer(1)]],
                                constant Preview &preview [[buffer(2)]],
                                uint2 p [[thread_position_in_grid]]) {
    const device uchar *uv = nv12 + preview.source_width * preview.source_height;
    write_pixel(nv12, uv, output, lut, preview, p);
}
