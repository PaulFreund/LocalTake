//! Exact fixed-point BT.709 display conversion on Apple Silicon.
use super::{Matrix, convert_row};
use std::arch::aarch64::*;

// For a clipped channel plus the rounding bias, ceil(2^37 / 4080) introduces
// less than 1/4080 error. The floor is therefore identical to integer division.
const TRANSFER_RECIPROCAL: i32 = (((1_i64 << 37) + 4079) / 4080) as i32;
const MAX_COMPONENT: i32 = 255 * 65_536;
const _: () = assert!((MAX_COMPONENT as i64 + 2040) * 4080 < (1_i64 << 37));

#[inline]
#[target_feature(enable = "neon")]
fn transfer_indices(v: int32x4_t) -> uint16x4_t {
    let clipped = vminq_s32(vmaxq_s32(v, vdupq_n_s32(0)), vdupq_n_s32(MAX_COMPONENT));
    let rounded = vaddq_s32(clipped, vdupq_n_s32(2040));
    let divided = vshrq_n_s32::<6>(vqdmulhq_n_s32(rounded, TRANSFER_RECIPROCAL));
    vmovn_u32(vreinterpretq_u32_s32(divided))
}

#[inline]
#[target_feature(enable = "neon")]
fn matrix_indices(y: int16x4_t, u: int16x4_t, v: int16x4_t, matrix: Matrix) -> [uint16x4_t; 3] {
    let [ys, rv, gu, gv, bu, offset] = matrix.0;
    let y = vmulq_n_s32(vsubq_s32(vmovl_s16(y), vdupq_n_s32(offset)), ys);
    let u = vmovl_s16(u);
    let v = vmovl_s16(v);
    [
        transfer_indices(vmlaq_n_s32(y, v, rv)),
        transfer_indices(vmlaq_n_s32(vmlaq_n_s32(y, u, gu), v, gv)),
        transfer_indices(vmlaq_n_s32(y, u, bu)),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn eight_pixels(
    rgb: &mut [[u8; 3]; 8],
    luma: &[u8; 8],
    chroma: &[[u8; 2]; 16],
    offsets: &[u8; 8],
    matrix: Matrix,
    table: &[u8; 4097],
) {
    let from_bytes = |codes| vreinterpretq_s16_u16(vmovl_u8(codes));
    // Both loads and all stores fit their fixed-size arrays.
    unsafe {
        let y = from_bytes(vld1_u8(luma.as_ptr()));
        let uv = vld2q_u8(chroma.as_ptr().cast());
        let offsets = vld1_u8(offsets.as_ptr());
        let bias = vdupq_n_s16(128);
        let u = vsubq_s16(from_bytes(vqtbl1_u8(uv.0, offsets)), bias);
        let v = vsubq_s16(from_bytes(vqtbl1_u8(uv.1, offsets)), bias);
        let [r0, g0, b0] =
            matrix_indices(vget_low_s16(y), vget_low_s16(u), vget_low_s16(v), matrix);
        let [r1, g1, b1] =
            matrix_indices(vget_high_s16(y), vget_high_s16(u), vget_high_s16(v), matrix);
        let mut r = [0_u16; 8];
        let mut g = [0_u16; 8];
        let mut b = [0_u16; 8];
        vst1q_u16(r.as_mut_ptr(), vcombine_u16(r0, r1));
        vst1q_u16(g.as_mut_ptr(), vcombine_u16(g0, g1));
        vst1q_u16(b.as_mut_ptr(), vcombine_u16(b0, b1));
        for (i, dst) in rgb.iter_mut().enumerate() {
            // The clipping and transfer rounding give indices in 0..=4096.
            *dst = [
                *table.get_unchecked(r[i] as usize),
                *table.get_unchecked(g[i] as usize),
                *table.get_unchecked(b[i] as usize),
            ];
        }
    }
}

struct ChromaBlock {
    start: usize,
    offsets: [u8; 8],
}

pub(super) struct ChromaPlan(Vec<ChromaBlock>);

impl ChromaPlan {
    pub(super) fn new(
        source_width: u32,
        output_width: u32,
        columns: Option<&[usize]>,
    ) -> Option<Self> {
        let last_block = (source_width as usize / 2).checked_sub(16)?;
        let mut blocks = Vec::with_capacity(output_width as usize / 8);
        for first in (0..output_width as usize / 8).map(|block| block * 8) {
            let source = |x| columns.map_or(x / 2, |cols| cols[x]);
            let start = source(first).min(last_block);
            // A single shuffle selects chroma for eight pixels from sixteen
            // adjacent pairs. Large scale ratios use the scalar converter.
            if source(first + 7) - start >= 16 {
                return None;
            }
            blocks.push(ChromaBlock {
                start,
                offsets: std::array::from_fn(|i| (source(first + i) - start) as u8),
            });
        }
        Some(Self(blocks))
    }
}

pub(super) fn convert_bt709_row(
    rgb: &mut [[u8; 3]],
    luma: &[u8],
    chroma: &[[u8; 2]],
    chroma_columns: Option<&[usize]>,
    matrix: Matrix,
    table: &[u8; 4097],
    plan: Option<&ChromaPlan>,
) {
    let Some(plan) = plan else {
        convert_row(rgb, luma, chroma, chroma_columns, matrix, |code| {
            table[((code + 2040) / 4080) as usize]
        });
        return;
    };
    // This module is compiled only for Apple Silicon, which supports NEON.
    unsafe { convert_neon(rgb, luma, chroma, chroma_columns, matrix, table, plan) }
}

#[target_feature(enable = "neon")]
fn convert_neon(
    rgb: &mut [[u8; 3]],
    luma: &[u8],
    chroma: &[[u8; 2]],
    chroma_columns: Option<&[usize]>,
    matrix: Matrix,
    table: &[u8; 4097],
    plan: &ChromaPlan,
) {
    let (rgb_blocks, rgb_tail) = rgb.as_chunks_mut::<8>();
    let (luma_blocks, luma_tail) = luma.as_chunks::<8>();
    let processed = luma_blocks.len() * 8;
    for ((rgb, y), block) in rgb_blocks.iter_mut().zip(luma_blocks).zip(&plan.0) {
        let chroma_block = chroma[block.start..].first_chunk::<16>().unwrap();
        eight_pixels(rgb, y, chroma_block, &block.offsets, matrix, table);
    }
    let (tail_chroma, tail_columns) = match chroma_columns {
        Some(columns) => (chroma, Some(&columns[processed..])),
        None => (&chroma[processed / 2..], None),
    };
    convert_row(
        rgb_tail,
        luma_tail,
        tail_chroma,
        tail_columns,
        matrix,
        |code| table[((code + 2040) / 4080) as usize],
    );
}

#[cfg(test)]
#[test]
fn vector_transfer_matches_the_scalar_index_at_each_boundary() {
    for next in 0..=4097 {
        let boundary = next * 4080 - 2040;
        let codes = [boundary - 2, boundary - 1, boundary, boundary + 1];
        let expected = codes.map(|code| ((code.clamp(0, MAX_COMPONENT) + 2040) / 4080) as u16);
        let mut actual = [0; 4];
        // The pointers cover one vector each and Apple Silicon supports NEON.
        unsafe {
            vst1_u16(
                actual.as_mut_ptr(),
                transfer_indices(vld1q_s32(codes.as_ptr())),
            );
        }
        assert_eq!(actual, expected);
    }
}
