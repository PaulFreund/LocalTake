//! Independent consumer validation of bounded signed C clock observations.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Stats {
    pub accepted: usize,
    pub rejected: usize,
}
pub(crate) fn validate(values: &[i64], reverse: bool) -> Option<Stats> {
    if values.len() != 336
        || values[..6] != [1, 32, 32, 10, 1, 3]
        || values[12] != i64::from(reverse)
        || values[13] < 0
        || values[14..16] != [16, 0]
    {
        return None;
    }
    for offset in [6, 9] {
        let [status, resolution, errno] = values[offset..offset + 3].try_into().ok()?;
        if !matches!(status, -1 | 0)
            || resolution < -1
            || errno < 0
            || status == 0 && errno != 0
            || status == -1 && resolution != -1
        {
            return None;
        }
    }
    let mut accepted = 0;
    let work = [0, 64, 4096, 65536];
    for (i, r) in values[16..].chunks_exact(10).enumerate() {
        let (ws, cs, ce, we) = (r[2], r[3], r[4], r[5]);
        let wall = if ws >= 0 && we >= ws { we - ws } else { -1 };
        let cpu = if cs >= 0 && ce >= cs { ce - cs } else { -1 };
        let code = if [ws, cs, ce, we].iter().any(|v| *v < 0) {
            1
        } else if we < ws {
            2
        } else if ce < cs {
            3
        } else if cpu > wall {
            4
        } else {
            0
        };
        if r[0] != i as i64
            || r[1] != work[if reverse { 3 - i % 4 } else { i % 4 }]
            || r[6] != wall
            || r[7] != cpu
            || r[8] != i64::from(code == 0)
            || r[9] != code
        {
            return None;
        }
        accepted += usize::from(code == 0);
    }
    Some(Stats {
        accepted,
        rejected: 32 - accepted,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn report(reverse: bool) -> [i64; 336] {
        let mut a = [0; 336];
        a[..16].copy_from_slice(&[
            1,
            32,
            32,
            10,
            1,
            3,
            0,
            1,
            0,
            0,
            1,
            0,
            i64::from(reverse),
            123,
            16,
            0,
        ]);
        for i in 0..32 {
            a[16 + i * 10..26 + i * 10].copy_from_slice(&[
                i as i64,
                [0, 64, 4096, 65536][if reverse { 3 - i % 4 } else { i % 4 }],
                10,
                20,
                60,
                100,
                90,
                40,
                1,
                0,
            ]);
        }
        a
    }
    #[test]
    fn clock_rejections_remain_complete_but_unqualified() {
        let mut a = report(false);
        a[16..26].copy_from_slice(&[0, 0, 10, 20, 111, 100, 90, 91, 0, 4]);
        assert_eq!(
            validate(&a, false),
            Some(Stats {
                accepted: 31,
                rejected: 1
            })
        );
        a[24] = 1;
        assert!(validate(&a, false).is_none());
    }
    #[test]
    fn unavailable_reversed_and_zero_readings_are_distinct() {
        for row in [
            [0, 0, -1, 20, 60, 100, -1, 40, 0, 1],
            [0, 0, 100, 20, 60, 99, -1, 40, 0, 2],
            [0, 0, 10, 60, 59, 100, 90, -1, 0, 3],
            [0, 0, 0, 0, 0, 0, 0, 0, 1, 0],
            [0, 0, 0, 0, i64::MAX, i64::MAX, i64::MAX, i64::MAX, 1, 0],
        ] {
            let mut a = report(false);
            a[16..26].copy_from_slice(&row);
            assert!(validate(&a, false).is_some());
        }
        let mut a = report(false);
        a[16..26].copy_from_slice(&[0, 0, -1, 20, 60, 100, 0, 40, 0, 1]);
        assert!(validate(&a, false).is_none());
    }
    #[test]
    fn exact_bounds_order_and_reported_resolution_status() {
        assert!(validate(&report(true), true).is_some());
        assert!(validate(&report(true), false).is_none());
        let mut a = report(false);
        a[6..9].copy_from_slice(&[-1, -1, 22]);
        assert!(validate(&a, false).is_some());
        a[7] = 0;
        assert!(validate(&a, false).is_none());
        assert!(validate(&report(false)[..335], false).is_none());
        let mut a = report(false);
        a[17] = 64;
        assert!(validate(&a, false).is_none());
    }
}
