//! Primitive-only fixture guards, also compiled as an independent host test.
pub(crate) fn spans(report: [i64; 18]) -> Option<[u64; 8]> {
    if report[8..14] != [1, 1, 1, 3, 0, -1] || report[..8].iter().any(|v| *v < 0) {
        return None;
    }
    Some(std::array::from_fn(|i| report[i] as u64))
}
pub(crate) fn clock_rejections(normal: [u64; 2], measured: [u64; 2], c: [u64; 8]) -> u32 {
    let sum = |a: u64, b: u64, d: u64| a.checked_add(b).and_then(|v| v.checked_add(d));
    u32::from(normal[1] > normal[0])
        | (u32::from(measured[1] > measured[0]) << 1)
        | (u32::from(c.chunks_exact(2).any(|a| a[1] > a[0])) << 2)
        | (u32::from(c[0] > measured[0]) << 3)
        | (u32::from(c[1] > measured[1]) << 4)
        | (u32::from(sum(c[2], c[4], c[6]).is_none_or(|v| v > c[0])) << 5)
        | (u32::from(sum(c[3], c[5], c[7]).is_none_or(|v| v > c[1])) << 6)
}
#[cfg(test)]
mod tests {
    use super::*;
    const VALID: [i64; 18] = [
        100, 80, 10, 8, 20, 16, 30, 24, 1, 1, 1, 3, 0, -1, -1, -1, -1, -1,
    ];
    #[test]
    fn invalid_c_metadata_never_becomes_success() {
        assert!(spans(VALID).is_some());
        for (i, value) in [(0, -1), (8, 2), (9, 0), (10, 0), (11, 2), (12, 4), (13, 0)] {
            let mut r = VALID;
            r[i] = value;
            assert!(spans(r).is_none(), "column {i}");
        }
    }
    #[test]
    fn zero_short_spans_are_valid_and_all_guards_reject() {
        assert_eq!(clock_rejections([10, 0], [10, 0], [0; 8]), 0);
        let c = spans(VALID).unwrap();
        assert_eq!(clock_rejections([200, 100], [200, 100], c), 0);
        assert_eq!(clock_rejections([1, 2], [200, 100], c), 1);
        assert_eq!(clock_rejections([200, 100], [100, 101], c), 2);
        assert_eq!(clock_rejections([200, 100], [99, 100], c), 2 | 8);
        assert_eq!(clock_rejections([200, 100], [200, 79], c), 16);
        let mut bad = c;
        bad[3] = 11;
        assert_eq!(clock_rejections([200, 100], [200, 100], bad), 4);
        let mut bad = c;
        bad[6] = 80;
        assert_eq!(clock_rejections([200, 100], [200, 100], bad), 32);
        let mut bad = c;
        bad[6] = 70;
        bad[7] = 60;
        assert_eq!(clock_rejections([200, 100], [200, 100], bad), 64);
        assert_ne!(
            clock_rejections([u64::MAX; 2], [u64::MAX; 2], [u64::MAX; 8]) & (32 | 64),
            0
        );
    }
}
