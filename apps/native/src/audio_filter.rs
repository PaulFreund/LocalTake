//! Normalized 65-phase Blackman-windowed sinc shared by live send/playout.
pub(crate) fn kernel(radius: usize, cutoff: f64) -> Vec<Vec<f32>> {
    (0..=64)
        .map(|phase| {
            let fraction = phase as f64 / 64.;
            let mut weights: Vec<f64> = (0..=2 * radius)
                .map(|index| {
                    let x = index as f64 - radius as f64 - fraction;
                    let window = if x.abs() > radius as f64 {
                        0.
                    } else {
                        0.42 + 0.5 * (std::f64::consts::PI * x / radius as f64).cos()
                            + 0.08 * (2. * std::f64::consts::PI * x / radius as f64).cos()
                    };
                    let angle = 2. * std::f64::consts::PI * cutoff * x;
                    2. * cutoff
                        * if angle.abs() < 1e-12 {
                            1.
                        } else {
                            angle.sin() / angle
                        }
                        * window
                })
                .collect();
            let sum: f64 = weights.iter().sum();
            weights.iter_mut().map(|w| (*w / sum) as f32).collect()
        })
        .collect()
}
