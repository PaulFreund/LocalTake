use super::*;

#[test]
fn uhd_portrait_encoder_copy_keeps_all_rows_and_ignores_destination_padding() {
    let s = Settings {
        width: 2160,
        height: 3840,
        rate_num: 30,
        rate_den: 1,
        bitrate: 50_000_000,
    };
    let (w, h, stride) = (2160usize, 3840usize, 2304usize);
    let mut input = vec![0; s.frame_bytes().unwrap()];
    for (row, pixels) in input[..w * h].chunks_exact_mut(w).enumerate() {
        pixels.fill((row % 251) as u8);
    }
    input[w * h..].fill(128);
    let mut y = vec![0xee; stride * h];
    let mut uv = vec![0xdd; stride * h / 2];
    copy_nv12(s, &input, &mut y, stride, &mut uv, stride).unwrap();
    for (row, pixels) in y.chunks_exact(stride).enumerate() {
        assert!(pixels[..w].iter().all(|v| *v == (row % 251) as u8));
        assert!(pixels[w..].iter().all(|v| *v == 0xee));
    }
    for pixels in uv.chunks_exact(stride) {
        assert!(pixels[..w].iter().all(|v| *v == 128));
        assert!(pixels[w..].iter().all(|v| *v == 0xdd));
    }
    assert!(
        copy_nv12(
            s,
            &input[..input.len() - 1],
            &mut y,
            stride,
            &mut uv,
            stride
        )
        .is_err()
    );
}
