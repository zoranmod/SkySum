//! Integer area filters for the common exact ratios of a 2× source.
//! Channels are separated into 16-bit lanes. A 4×4 block contributes
//! at most 16 × 255 to a lane, so no carry reaches a neighbouring colour.
//! Other ratios (including the animated zoom) use the GDI fallback.
#[inline(always)]
fn spread(p: u32) -> u64 {
    u64::from(p & 0xff00ff) | (u64::from(p & 0xff00) << 24)
}
#[inline(always)]
fn pack(sum: u64, bits: u32) -> u32 {
    let v = (sum + (0x0001_0001_0001_u64 << (bits - 1))) >> bits;
    (v as u32 & 0xff00ff) | ((v >> 24) as u32 & 0xff00)
}

#[inline(always)]
fn quarters(q: &[u32; 4]) -> [u64; 3] {
    let a = spread(q[0]);
    let b = spread(q[1]);
    let c = spread(q[2]);
    let d = spread(q[3]);
    [3 * a + b, 2 * (b + c), c + 3 * d]
}
pub fn draw(src: &[u32], sw: usize, dst: &mut [u32], stride: usize, rect: [i32; 4]) -> bool {
    let [x, y, w, h] = rect;
    if x < 0 || y < 0 || w <= 0 || h <= 0 || sw == 0 || stride == 0 {
        return false;
    }
    let (x, y, w, h) = (x as usize, y as usize, w as usize, h as usize);
    if x + w > stride || y + h > dst.len() / stride || !src.len().is_multiple_of(sw) {
        return false;
    }
    let sh = src.len() / sw;
    let rows = &mut dst[y * stride..(y + h) * stride];
    if sw == 2 * w && sh == 2 * h {
        for (source, target) in src.chunks_exact(2 * sw).zip(rows.chunks_exact_mut(stride)) {
            let (top, bottom) = source.split_at(sw);
            for ((a, b), out) in top
                .as_chunks::<2>()
                .0
                .iter()
                .zip(bottom.as_chunks::<2>().0.iter())
                .zip(&mut target[x..x + w])
            {
                *out = pack(spread(a[0]) + spread(a[1]) + spread(b[0]) + spread(b[1]), 2);
            }
        }
    } else if sw * 3 == w * 4 && sh * 3 == h * 4 {
        for (source, target) in src
            .chunks_exact(4 * sw)
            .zip(rows.chunks_exact_mut(3 * stride))
        {
            let (a, rest) = source.split_at(sw);
            let (b, rest) = rest.split_at(sw);
            let (c, d) = rest.split_at(sw);
            let (top, rest) = target.split_at_mut(stride);
            let (mid, bot) = rest.split_at_mut(stride);
            let mut i = x;
            for (((a, b), c), d) in a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.as_chunks::<4>().0.iter())
                .zip(c.as_chunks::<4>().0.iter())
                .zip(d.as_chunks::<4>().0.iter())
            {
                let (a, b, c, d) = (quarters(a), quarters(b), quarters(c), quarters(d));
                for j in 0..3 {
                    top[i] = pack(3 * a[j] + b[j], 4);
                    mid[i] = pack(b[j] + c[j], 3);
                    bot[i] = pack(c[j] + 3 * d[j], 4);
                    i += 1;
                }
            }
        }
    } else if sw == w && sh == h {
        for (source, target) in src.chunks_exact(sw).zip(rows.chunks_exact_mut(stride)) {
            target[x..x + w].copy_from_slice(source);
        }
    } else {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_pixel_areas() {
        let (sw, sh) = (16usize, 12usize);
        let src: Vec<u32> = (0..sw * sh)
            .map(|i| (i as u32).wrapping_mul(0x7a589bde) & 0xffffff)
            .collect();
        let stride = sw + 8;
        for n in [2, 3, 4] {
            let (w, h) = (sw * n / 4, sh * n / 4);
            let mut dst = vec![0xffffffff; stride * (sh + 6)];
            assert!(draw(&src, sw, &mut dst, stride, [5, 3, w as i32, h as i32]));
            for (i, &c) in dst.iter().enumerate() {
                let col = i % stride;
                let row = i / stride;
                if !(5..5 + w).contains(&col) || !(3..3 + h).contains(&row) {
                    assert_eq!(c, 0xffffffff);
                    continue;
                }
                for shift in [0, 8, 16] {
                    let mut sum = 0;
                    for y in 0..4 {
                        for x in 0..4 {
                            let off = ((row - 3) * 4 + y) / n * sw + ((col - 5) * 4 + x) / n;
                            sum += (src[off] >> shift) & 255;
                        }
                    }
                    assert_eq!((c >> shift) & 255, (sum + 8) / 16, "{i} / {n}");
                }
            }
        }
    }
    #[test]
    fn no_partial_writes() {
        let mut dst = [3; 64];
        for rect in [
            [1, 1, 5, 5],
            [-1, 0, 4, 4],
            [0, 1, 8, 8],
            [6, 0, 4, 4],
            [1, -3, 4, 4],
            [0, 0, 0, 0],
        ] {
            assert!(!draw(&[0; 64], 8, &mut dst, 8, rect));
            assert_eq!(dst, [3; 64])
        }
    }
}
