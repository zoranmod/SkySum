//! A single short-lived scratch pair for the whole UI thread. During a key
//! animation, repaint only the display and the affected key rows. Discard the
//! DIBs as soon as the animation settles, on a theme change or when hidden.
use super::*;
use glass::Bitmap;
const BANDS: [usize; 7] = [0, 156, 216, 276, 336, 396, H as usize];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rows(u8);
impl Rows {
    pub const ALL: Self = Self(0b11_1111);

    pub fn current(panel: &Panel, f: &motion::Frame) -> Self {
        if !panel.calculator()
            || f.rise(4) != 0.
            || f.closing
            || f.scale != 1.
            || f.offset != [0., 0.]
        {
            return Self::ALL;
        }
        let mut mask = 1;
        for row in 0..5 {
            let i = row * 4;
            let active = (i..i + 4).any(|k| {
                f.waves[k] < 1. || f.pressure[k] > 0. || f.glow > 0. && f.target == 10 + k as i32
            });
            let focus = (10 + i as i32..14 + i as i32).contains(&panel.focus);
            // Include the glow that can extend into the adjacent band.
            let glow = f.glow > 0.01
                && f.rect[1] - 4. < BANDS[row + 2] as f32
                && f.rect[1] + f.rect[3] + 4. > BANDS[row + 1] as f32;
            if active || focus || glow {
                mask |= 2 << row;
            }
        }
        Self(mask)
    }
    pub fn including(self, previous: Self) -> Self {
        Self(self.0 | previous.0)
    }
    pub fn contains_key(self, key: usize) -> bool {
        self.0 & (2 << (key / 4)) != 0
    }
    pub fn scanline(self, y: usize) -> bool {
        let start = BANDS[1] * 2;
        let pitch = (BANDS[2] - BANDS[1]) * 2;
        self == Self::ALL || y < start || self.0 & (2 << ((y - start) / pitch).min(4)) != 0
    }
    pub fn spans(self) -> impl Iterator<Item = (usize, usize)> {
        let mut mask = self.0;
        std::iter::from_fn(move || {
            if mask == 0 {
                return None;
            }
            let first = mask.trailing_zeros() as usize;
            let end = first + (mask >> first).trailing_ones() as usize;
            mask &= u8::MAX << end;
            Some((BANDS[first], BANDS[end]))
        })
    }
}

pub struct Scratch {
    pub owner: HWND,
    pub source: Bitmap,
    pub target: Bitmap,
    pub previous: Rows,
}

impl Scratch {
    pub unsafe fn acquire(
        h: HWND,
        dc: HDC,
        (w, ht): (i32, i32),
        (tw, th): (i32, i32),
    ) -> Option<Self> {
        if let Some(saved) = state(|a| a.scratch.take()) {
            if saved.owner == h
                && saved.source.w == w
                && saved.source.h == ht
                && saved.target.w == tw
                && saved.target.h == th
            {
                return Some(saved);
            }
        }
        Some(Self {
            owner: h,
            source: Bitmap::new(dc, w, ht)?,
            target: Bitmap::new(dc, tw, th)?,
            previous: Rows::ALL,
        })
    }
    pub fn discard(h: HWND) {
        state(|a| {
            if a.scratch.as_ref().is_some_and(|s| s.owner == h) {
                a.scratch = None
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn band_coverage() {
        for mask in 1..64 {
            let rows = Rows(mask | 1);
            let mut used = [false; H as usize];
            for (start, end) in rows.spans() {
                for row in &mut used[start..end] {
                    assert!(!*row);
                    *row = true
                }
            }
            for (i, &used) in used.iter().enumerate() {
                assert_eq!(rows.scanline(i * 2), used);
                assert_eq!(rows.scanline(i * 2 + 1), used);
            }
        }
    }
}

// Render the same sequence from scratch and through the incremental path.
// This includes moving highlights, held keys, fast input and an error.
#[cfg(all(test, feature = "film"))]
#[test]
fn matches_full_frames() {
    unsafe {
        let dc = GetDC(null_mut());
        let icons = [1usize, 2, 3].map(|i| {
            LoadImageW(
                GetModuleHandleW(null_mut()),
                i as _,
                IMAGE_ICON,
                48,
                48,
                LR_SHARED,
            )
        });
        for (dpi, strength, theme) in [(96, 65, 2), (120, 100, 1), (144, 0, 3), (192, 80, 1)] {
            let m = edge::inset(dpi);
            let (w, h) = (W * dpi / 96, H * dpi / 96);
            let (tw, th) = (w + m * 2, h + m * 2);
            let new = || Scratch::acquire(null_mut(), dc, (W * 2, H * 2), (tw, th)).unwrap();
            let mut fast = new();
            let mut full = new();
            let mut p = Panel {
                expr: "1234.5+7".into(),
                glass: glass::Glass::sample(320, 470),
                ..Default::default()
            };
            let style = ui::Appearance {
                light: theme == 1,
                theme,
                icons,
                strength,
                neutral: theme == 3,
                autostart: false,
                updates: Default::default(),
            };
            let mut partial = 0;
            for frame in 0..44 {
                let t = 500. + frame as f64 * 31.;
                match frame {
                    1 => p.motion.tap(27, t),
                    2 => p.motion.tap(11, t),
                    4 | 5 | 9 | 13 | 15 | 25 | 30 => {
                        let id = match frame {
                            4 => 14,
                            5 => 19,
                            9 => 23,
                            13 => 29,
                            15 => 1,
                            25 => 28,
                            _ => -1,
                        };
                        p.motion.hover(id, ui::bounds(id, 0, false), t);
                    }
                    7 => {
                        p.motion.tap(19, t);
                        p.motion.hold(19, 15., 9.)
                    }
                    8 => {
                        p.expr = "2/0".into();
                        p.focus = 27
                    }
                    11 => p.motion.release(t),
                    12 => {
                        p.expr = "2/0.6".into();
                        p.focus = 10
                    }
                    14 => p.focus = 0,
                    18 => {
                        p.motion.tap(13, t);
                        p.expr = "235".into();
                    }
                    20 => p.motion.tap(24, t),
                    22 => p.motion.tap(20, t),
                    27 => p.motion.tap(26, t),
                    28 => p.motion.tap(16, t),
                    29 => p.motion.tap(29, t),
                    33 => p.motion.tap(19, t),
                    35 => p.motion.tap(10, t),
                    _ => {}
                }
                let pose = p.motion.frame(t);
                let affected = Rows::current(&p, &pose);
                let dirty = affected.including(fast.previous);
                fast.previous = affected;
                if dirty != Rows::ALL {
                    partial += 1;
                }
                let draw = |s: &mut Scratch, rows| {
                    ui::render(s.source.dc, s.source.pixels(), &p, style, pose, rows);
                    GdiFlush();
                    let rect = [m, m, w, h];
                    let layout = edge::Layout {
                        rect,
                        crop: rect,
                        margin: m,
                        clip: RECT {
                            left: -m,
                            top: -m,
                            right: w + 5,
                            bottom: h + 10,
                        },
                    };
                    assert!(edge::composite(s, layout, false, style, rows));
                };
                draw(&mut fast, dirty);
                draw(&mut full, Rows::ALL);
                for (a, b) in [
                    (&mut fast.source, &mut full.source),
                    (&mut fast.target, &mut full.target),
                ] {
                    let width = a.w as usize;
                    let (a, b) = (a.pixels(), b.pixels());
                    if let Some(i) = a.iter().zip(b.iter()).position(|(x, y)| x != y) {
                        panic!("{dpi}dpi frame {frame}, {dirty:?} at {},{} (width {width}) actual {:08x} expected {:08x}",i%width,i/width,a[i],b[i]);
                    }
                }
            }
            assert!(partial > 20);
        }
        ReleaseDC(null_mut(), dc);
    }
}
