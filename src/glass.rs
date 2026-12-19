//! Retain only a downsampled blur while the window is open.
use super::*;
#[derive(Default)]
pub struct Glass {
    pub w: usize,
    pub h: usize,
    pub data: Vec<[u8; 3]>,
}
unsafe fn bitmap(dc: HDC, w: i32, h: i32) -> (HBITMAP, *mut u32) {
    let mut i: BITMAPINFO = zeroed();
    i.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    i.bmiHeader.biWidth = w;
    i.bmiHeader.biHeight = -h;
    i.bmiHeader.biPlanes = 1;
    i.bmiHeader.biBitCount = 32;
    let mut ptr = null_mut();
    let bmp = CreateDIBSection(dc, &i, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
    (bmp, ptr.cast())
}
/// Own a memory DC and the top-down DIB selected into it as one unit.
pub struct Bitmap {
    pub dc: HDC,
    pub w: i32,
    pub h: i32,
    handle: HBITMAP,
    old: HGDIOBJ,
    pixels: *mut u32,
}
impl Bitmap {
    pub unsafe fn new(dc: HDC, w: i32, h: i32) -> Option<Self> {
        if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) {
            return None;
        }
        let mem = CreateCompatibleDC(dc);
        if mem.is_null() {
            return None;
        }
        let (handle, pixels) = bitmap(dc, w, h);
        let mut owned = Self {
            dc: mem,
            w,
            h,
            handle,
            old: null_mut(),
            pixels,
        };
        if handle.is_null() || pixels.is_null() {
            return None;
        }
        owned.old = SelectObject(mem, handle);
        if owned.old.is_null() {
            return None;
        }
        Some(owned)
    }
    // Call GdiFlush before reading back a GDI drawing operation.
    pub unsafe fn pixels(&mut self) -> &mut [u32] {
        std::slice::from_raw_parts_mut(self.pixels, (self.w * self.h) as usize)
    }
}
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            if !self.old.is_null() {
                SelectObject(self.dc, self.old);
            }
            if !self.handle.is_null() {
                DeleteObject(self.handle);
            }
            DeleteDC(self.dc);
        }
    }
}
impl Glass {
    pub unsafe fn under(x: i32, y: i32, w: i32, h: i32) -> Self {
        if GetSystemMetrics(SM_REMOTESESSION) != 0
            || reg(
                r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "EnableTransparency",
            ) == Some(0)
            || w <= 0
            || h <= 0
            || w > 4096
            || h > 4096
        {
            return Self::default();
        }
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return Self::default();
        }
        let snapshot = Bitmap::new(screen, w, h);
        let copied = snapshot
            .as_ref()
            .is_some_and(|b| BitBlt(b.dc, 0, 0, w, h, screen, x, y, SRCCOPY) != 0);
        GdiFlush();
        ReleaseDC(null_mut(), screen);
        if let Some(mut b) = snapshot.filter(|_| copied) {
            Self::blur(w as usize, h as usize, b.pixels())
        } else {
            Self::default()
        }
    }
    pub fn blur(width: usize, height: usize, src: &[u32]) -> Self {
        let (w, h) = (width.div_ceil(4), height.div_ceil(4));
        let mut pixels = vec![[0f32; 3]; w * h];
        for (idx, v) in pixels.iter_mut().enumerate() {
            for j in 0..4 {
                for k in 0..2 {
                    let x = (idx % w * 4 + k * 2 + j % 2).min(width - 1);
                    let y = (idx / w * 4 + j).min(height - 1);
                    let p = src[y * width + x];
                    for (i, channel) in v.iter_mut().enumerate() {
                        *channel += ((p >> (i * 8)) & 255) as f32 / 8.;
                    }
                }
            }
        }
        // Match the blur in physical pixels even for short result windows.
        let r = 4usize;
        let mut tmp = vec![[0f32; 3]; w * h];
        for _ in 0..3 {
            for (lines, len, stride, step) in [(h, w, w, 1), (w, h, 1, w)] {
                for line in 0..lines {
                    let at = |j: usize| line * stride + j.min(len - 1) * step;
                    let mut sum = [0f32; 3];
                    for k in 0..=2 * r {
                        for c in 0..3 {
                            sum[c] += pixels[at(k.saturating_sub(r))][c]
                        }
                    }
                    for j in 0..len {
                        for c in 0..3 {
                            tmp[at(j)][c] = sum[c] / (2 * r + 1) as f32;
                            sum[c] += pixels[at(j + r + 1)][c] - pixels[at(j.saturating_sub(r))][c];
                        }
                    }
                }
                std::mem::swap(&mut tmp, &mut pixels);
            }
        }
        let data = pixels
            .into_iter()
            .enumerate()
            .map(|(idx, p)| {
                let dither = ((idx as u32).wrapping_mul(2654435761) >> 24) as f32 / 256.;
                std::array::from_fn(|i| (p[i] + dither) as u8)
            })
            .collect();
        Self { w, h, data }
    }
    #[cfg(feature = "film")]
    pub fn sample(w: i32, h: i32) -> Self {
        let mut v = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let a = x as f32 / w as f32;
                let b = y as f32 / h as f32;
                let q = (0.5 + 0.5 * (a * 5. + b * 4.).cos()).powi(2);
                v.push(
                    ((30. + 130. * q) as u32) << 16
                        | ((48. + 95. * a) as u32) << 8
                        | (78. + 135. * q + 32. * b) as u32,
                );
            }
        }
        Self::blur(w as usize, h as usize, &v)
    }
}
#[test]
fn blur_flat() {
    let g = Glass::blur(32, 24, &[0x956611; 768]);
    assert_eq!(g.data, vec![[17, 102, 149]; 48]);
}

// The final layered DIB holds premultiplied BGRA. Keep shadows and curved
// edges intact. Preserve contrast on type, glyphs and saturated controls.
// Only the live component changes with the windows behind this panel.
pub fn transmit(buf: &mut [u32], strength: u32, light: bool, oled: bool) {
    if strength == 0 {
        return;
    }
    let ceiling = if oled { 74 } else { 105 };
    let gain = ceiling * strength.min(100) / 100;
    for p in buf.iter_mut() {
        let c = *p;
        if c >> 24 != 255 {
            continue;
        }
        let r = (c >> 16) & 255;
        let g = (c >> 8) & 255;
        let b = c & 255;
        let hi = r.max(g).max(b);
        let lo = r.min(g).min(b);
        // Most surface pixels sit on the constant-coverage plateau. Keep
        // text and very saturated controls opaque on either theme.
        let pass = if (!light && hi <= 103) || (light && lo >= 152) {
            gain
        } else {
            let lum = (r + 2 * g + b) / 4;
            let surface = if light { lum } else { 255 - lum };
            let coverage = surface.saturating_sub(86).min(66);
            let chroma = 42u32.saturating_sub((hi - lo).saturating_sub(126));
            gain * coverage * chroma / (66 * 42)
        };
        if pass == 0 {
            continue;
        }
        let a = 255 - pass;
        let rb = (((c & 0xff00ff) * a + 0x800080) >> 8) & 0xff00ff;
        let green = ((g * a + 128) >> 8) << 8;
        *p = (a << 24) | rb | green;
    }
}
#[test]
fn live_alpha() {
    for light in [false, true] {
        let bg = if light { 0xffeeeef0 } else { 0xff252526 };
        let text = if light { 0xff161616 } else { 0xfffafafa };
        let mut last = 256;
        for n in [0, 25, 50, 75, 100] {
            let mut pixels = [bg, text, 0xff1975f5, 0x36000000, 0x78252023];
            transmit(&mut pixels, n, light, false);
            if n == 0 {
                assert_eq!(pixels[0], bg);
            }
            assert_eq!(&pixels[1..], &[text, 0xff1975f5, 0x36000000, 0x78252023]);
            let a = pixels[0] >> 24;
            assert!(a < last);
            last = a;
            for k in [0, 8, 16] {
                assert!(((pixels[0] >> k) & 255) <= a);
            }
        }
        assert!(last <= 155);
    }
}
