use super::*;

#[test]
fn rotated_uhd_capture_layout_keeps_padded_planes_without_a_larger_budget() {
    let s = Settings {
        width: 2160,
        height: 3840,
        rate_num: 30,
        rate_den: 1,
        bitrate: 50_000_000,
    };
    let layout = Layout::new(s).unwrap();
    assert_eq!(layout.bytes, 12_441_600);
    let (w, h, stride) = (2160usize, 3840usize, 2304usize);
    let mut y = vec![0xee; stride * h];
    let mut uv = vec![0xdd; stride * h / 2];
    for (row, pixels) in y.chunks_exact_mut(stride).enumerate() {
        pixels[..w].fill((row % 251) as u8);
    }
    for pixels in uv.chunks_exact_mut(stride) {
        pixels[..w].fill(128);
    }
    let mut output = vec![0; layout.bytes];
    layout.copy(&y, stride, &uv, stride, &mut output).unwrap();
    for (row, pixels) in output[..w * h].chunks_exact(w).enumerate() {
        assert!(pixels.iter().all(|v| *v == (row % 251) as u8));
    }
    assert!(output[w * h..].iter().all(|v| *v == 128));
    assert!(
        layout
            .extents(frame::MAX_NATIVE_BYTES + 1, stride, stride)
            .is_err()
    );
    assert!(
        layout
            .copy(
                &y[..stride * (h - 1) + w - 1],
                stride,
                &uv,
                stride,
                &mut output
            )
            .is_err()
    );
    assert!(
        layout
            .extents(frame::MAX_NATIVE_BYTES, frame::MAX_STRIDE + 1, stride)
            .is_err()
    );
}
