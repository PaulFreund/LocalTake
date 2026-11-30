//! Validate all writable codec Image planes before the first write. U/V may
//! share interleaved storage; callers create mutable slices one at a time.
use super::{Error, MAX_PACKET, Result, Settings};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Plane {
    pub(crate) address: usize,
    pub(crate) length: usize,
    pub(crate) row: usize,
    pub(crate) pixel: usize,
}
fn end(address: usize, length: usize) -> Result<usize> {
    if address == 0 || length == 0 || length > MAX_PACKET {
        return Err(Error::Input);
    }
    address.checked_add(length).ok_or(Error::Input)
}
fn overlap(a: Plane, b: Plane) -> bool {
    a.address < b.address + b.length && b.address < a.address + a.length
}
pub(crate) fn validate(settings: Settings, source: &[u8], planes: [Plane; 3]) -> Result<()> {
    if source.len() != settings.frame_bytes()? {
        return Err(Error::Input);
    }
    let src = Plane {
        address: source.as_ptr() as usize,
        length: source.len(),
        row: 0,
        pixel: 0,
    };
    end(src.address, src.length)?;
    for (i, p) in planes.iter().copied().enumerate() {
        end(p.address, p.length)?;
        let (w, h) = dimensions(settings, i)?;
        let minimum_row = w.checked_mul(p.pixel).ok_or(Error::Input)?;
        if !(1..=2).contains(&p.pixel) || i == 0 && p.pixel != 1 || p.row < minimum_row {
            return Err(Error::Input);
        }
        let needed = (h - 1)
            .checked_mul(p.row)
            .and_then(|n| n.checked_add((w - 1) * p.pixel + 1))
            .ok_or(Error::Input)?;
        if needed > p.length || overlap(src, p) {
            return Err(Error::Input);
        }
    }
    let [y, u, v] = planes;
    if overlap(y, u) || overlap(y, v) || u.row != v.row || u.pixel != v.pixel {
        return Err(Error::Input);
    }
    if overlap(u, v) && (u.pixel != 2 || u.address.abs_diff(v.address) != 1) {
        return Err(Error::Input);
    }
    Ok(())
}
fn dimensions(settings: Settings, plane: usize) -> Result<(usize, usize)> {
    settings.frame_bytes()?;
    match plane {
        0 => Ok((settings.width as usize, settings.height as usize)),
        1 | 2 => Ok((settings.width as usize / 2, settings.height as usize / 2)),
        _ => Err(Error::Input),
    }
}
pub(crate) fn copy(
    settings: Settings,
    source: &[u8],
    plane: usize,
    layout: Plane,
    destination: &mut [u8],
) {
    let width = settings.width as usize;
    let (columns, rows) = if plane == 0 {
        (width, settings.height as usize)
    } else {
        (width / 2, settings.height as usize / 2)
    };
    for row in 0..rows {
        if plane == 0 {
            destination[row * layout.row..row * layout.row + columns]
                .copy_from_slice(&source[row * width..row * width + columns]);
        } else {
            let begin = width * settings.height as usize + row * width + plane - 1;
            for column in 0..columns {
                destination[row * layout.row + column * layout.pixel] = source[begin + column * 2];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings() -> Settings {
        Settings {
            width: 16,
            height: 16,
            rate_num: 30,
            rate_den: 1,
            bitrate: 1_000_000,
        }
    }
    fn p(b: &mut [u8], row: usize, pixel: usize) -> Plane {
        Plane {
            address: b.as_mut_ptr() as usize,
            length: b.len(),
            row,
            pixel,
        }
    }
    #[test]
    fn planar_rows_preserve_padding_and_source_chroma_order() {
        let s = settings();
        let source = (0..s.frame_bytes().unwrap())
            .map(|i| (i * 13 + 7) as u8)
            .collect::<Vec<_>>();
        let (mut y, mut u, mut v) = (vec![0xA5; 20 * 16], vec![0xA5; 12 * 8], vec![0xA5; 12 * 8]);
        let planes = [p(&mut y, 20, 1), p(&mut u, 12, 1), p(&mut v, 12, 1)];
        validate(s, &source, planes).unwrap();
        for (i, b) in [&mut y, &mut u, &mut v].into_iter().enumerate() {
            copy(s, &source, i, planes[i], b);
        }
        for row in 0..16 {
            assert_eq!(
                &y[row * 20..row * 20 + 16],
                &source[row * 16..row * 16 + 16]
            );
            assert_eq!(&y[row * 20 + 16..row * 20 + 20], &[0xA5; 4]);
        }
        for row in 0..8 {
            for col in 0..8 {
                assert_eq!(u[row * 12 + col], source[256 + row * 16 + col * 2]);
                assert_eq!(v[row * 12 + col], source[256 + row * 16 + col * 2 + 1]);
            }
            assert_eq!(&u[row * 12 + 8..row * 12 + 12], &[0xA5; 4]);
        }
    }
    #[test]
    fn shared_uv_and_vu_storage_accepts_exact_plane_offsets_without_aliasing_refs() {
        for reverse in [false, true] {
            let s = settings();
            let source = (0..384).map(|i| i as u8).collect::<Vec<_>>();
            let mut y = vec![0; 256];
            let mut chroma = vec![0xA5; 20 * 8];
            let base = chroma.as_mut_ptr() as usize;
            let u = usize::from(reverse);
            let v = 1 - u;
            let planes = [
                p(&mut y, 16, 1),
                Plane {
                    address: base + u,
                    length: chroma.len() - u,
                    row: 20,
                    pixel: 2,
                },
                Plane {
                    address: base + v,
                    length: chroma.len() - v,
                    row: 20,
                    pixel: 2,
                },
            ];
            validate(s, &source, planes).unwrap();
            copy(s, &source, 1, planes[1], &mut chroma[u..]);
            copy(s, &source, 2, planes[2], &mut chroma[v..]);
            for row in 0..8 {
                for col in 0..8 {
                    assert_eq!(
                        chroma[row * 20 + col * 2 + u],
                        source[256 + row * 16 + col * 2]
                    );
                    assert_eq!(
                        chroma[row * 20 + col * 2 + v],
                        source[256 + row * 16 + col * 2 + 1]
                    );
                }
                assert_eq!(&chroma[row * 20 + 16..row * 20 + 20], &[0xA5; 4]);
            }
        }
    }
    #[test]
    fn rejects_all_bounds_layout_and_alias_faults_before_writes() {
        let s = settings();
        let source = vec![0; 384];
        let (mut y, mut u, mut v) = (vec![0xA5; 256], vec![0xA5; 64], vec![0xA5; 64]);
        let good = [p(&mut y, 16, 1), p(&mut u, 8, 1), p(&mut v, 8, 1)];
        validate(s, &source, good).unwrap();
        for (i, bad) in [
            (
                0,
                Plane {
                    length: 255,
                    ..good[0]
                },
            ),
            (0, Plane { row: 15, ..good[0] }),
            (
                0,
                Plane {
                    pixel: 2,
                    ..good[0]
                },
            ),
            (
                1,
                Plane {
                    address: 0,
                    ..good[1]
                },
            ),
            (
                1,
                Plane {
                    address: usize::MAX - 10,
                    ..good[1]
                },
            ),
            (
                1,
                Plane {
                    pixel: 0,
                    ..good[1]
                },
            ),
            (1, Plane { row: 9, ..good[1] }),
            (
                1,
                Plane {
                    address: source.as_ptr() as usize,
                    ..good[1]
                },
            ),
            (
                1,
                Plane {
                    address: good[0].address,
                    ..good[1]
                },
            ),
            (
                2,
                Plane {
                    address: good[1].address,
                    ..good[2]
                },
            ),
        ] {
            let mut planes = good;
            planes[i] = bad;
            assert!(validate(s, &source, planes).is_err());
        }
        assert!(validate(s, &source[..383], good).is_err());
        assert!(y.iter().chain(&u).chain(&v).all(|&b| b == 0xA5));
    }
}
