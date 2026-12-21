use super::*;
mod history_view;
#[derive(Clone, Copy)]
struct Palette {
    bg: u32,
    surface: u32,
    text: u32,
    muted: u32,
    hint: u32,
}
const DARK: Palette = Palette {
    bg: 0x181818,
    surface: 0x333333,
    text: 0xfafafa,
    muted: 0xc9c9c9,
    hint: 0xa9a9a9,
};
const LIGHT: Palette = Palette {
    bg: 0xf0f0f0,
    surface: 0xffffff,
    text: 0x181818,
    muted: 0x464646,
    hint: 0x606060,
};
pub const KEYS: [&str; 20] = [
    "%", "AC", "⌫", "÷", "7", "8", "9", "×", "4", "5", "6", "−", "1", "2", "3", "+", "±", "0", ",",
    "=",
];
const HELP: [(&str, &str); 10] = [
    ("Paste calculation", "Ctrl+V"),
    ("Copy result", "Ctrl+C"),
    ("Copy calculation", "Ctrl+Shift+C"),
    ("Undo", "Ctrl+Z"),
    ("Redo", "Ctrl+Y"),
    ("Float", "Ctrl+P"),
    ("New calculator", "Ctrl+N"),
    ("Scroll calculation", "←   →"),
    ("Clear", "Delete"),
    ("Back", "Esc"),
];
const THEMES: [&str; 4] = ["System", "Light", "Dark", "OLED"];
// Cache one face for the repeated key labels; never hold a GDI handle while idle.
struct Canvas(HDC, std::cell::Cell<(i32, HFONT)>);
impl Drop for Canvas {
    fn drop(&mut self) {
        let (_, font) = self.1.get();
        if !font.is_null() {
            unsafe {
                DeleteObject(font);
            }
        }
    }
}
impl Canvas {
    unsafe fn label(
        &self,
        s: &str,
        (x, y, w): (i32, i32, i32),
        size: i32,
        bold: bool,
        col: u32,
        align: u32,
    ) {
        if s.is_empty() {
            return;
        }
        let key = if bold { -size } else { size };
        let (prev, mut f) = self.1.get();
        if key != prev || f.is_null() {
            if !f.is_null() {
                DeleteObject(f);
            }
            f = CreateFontW(
                -size * 2,
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                windows_sys::w!("Segoe UI Variable Text"),
            );
            self.1.set((key, f));
            if f.is_null() {
                return;
            }
        }
        let old = SelectObject(self.0, f);
        SetTextColor(self.0, col);
        let mut rc = RECT {
            left: x * 2,
            top: y * 2 - 60,
            right: (x + w) * 2,
            bottom: y * 2 + 60,
        };
        let mut v = wide(s);
        DrawTextW(
            self.0,
            v.as_mut_ptr(),
            -1,
            &mut rc,
            DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | align,
        );
        SelectObject(self.0, old);
    }
}

use motion::Box4;
pub fn bounds(id: i32, page: i32, pill: bool) -> Box4 {
    let b = match id {
        _ if pill => [0; 4],
        links::LINK => [111, 12, 34, 34],
        links::NAME => [45, 12, 63, 34],
        92 | 93 => [115 + (id - 92) * 31, 54, 29, 30],
        102 => [242, 54, 62, 30],
        103 => [184, 54, 52, 30],
        110..=113 => [16, 92 + (id - 110) * 43, 39, 38],
        114..=117 => [60, 92 + (id - 114) * 43, 244, 38],
        94 => [16, 272, 64, 38],
        95..=98 => [86 + (id - 95) * 55, 272, 51, 38],
        99 | 100 => [16 + (id - 99) * 148, 352, 140, 48],
        101 => [50, 413, 220, 36],
        1 => [151, 12, 34, 34],
        8 => [191, 12, 34, 34],
        30 | SHORTCUTS => [231, 12, 34, 34],
        3 => [271, 12, 34, 34],
        31 => [16, 89, 288, 54],
        10..=29 => [16 + (id - 10) % 4 * 74, 160 + (id - 10) / 4 * 60, 66, 52],

        update::DAILY if page == 5 => [24, 277, 272, 42],
        update::LATER => [28, 352, 92, 38],
        update::GET => [128, 352, 164, 38],
        update::CHECK if page == 3 => [12, 155, 296, 36],
        update::CHECK => [18, 356, 284, 48],
        update::DAILY => [18, 297, 284, 41],
        40..=43 => [22 + (id - 40) * 69, 94, 68, 32],
        SLIDER => [22, 161, 276, 32],
        45 => [18, 197, 284, 40],
        48 => [18, 255, 284, 40],
        49 => [116, 426, 78, 36],
        46 => [210, 426, 88, 36],
        54 => [10, 171, 300, 34],
        51..=53 => [8, 52 + 34 * (id - 51), W - 16, 34],
        _ => [0; 4],
    };
    b.map(|v| v as f32)
}
pub fn control_rect(a: &Panel, id: i32) -> Box4 {
    if a.page == 1 {
        history::bounds(a, id)
    } else {
        if a.page == 3 && id == 54 && a.offer.is_some() {
            [10., 209., 300., 34.]
        } else {
            bounds(id, a.page, a.pair.is_some())
        }
    }
}
pub fn controls(a: &Panel) -> &[i32] {
    if a.pair.is_some() {
        if a.links.live.as_ref().is_some_and(|l| l.op == 0) {
            return &[links::LINK, 31, 9, 104, 3];
        }
        if a.links.live.is_some() {
            return &[links::LINK, 31, 9, 3];
        }
        return &[31, 9, 3];
    }
    match a.page {
        6 => &a.links.picker.keys,
        0 => &[
            links::NAME,
            links::LINK,
            1,
            8,
            30,
            3,
            31,
            10,
            11,
            12,
            13,
            14,
            15,
            16,
            17,
            18,
            19,
            20,
            21,
            22,
            23,
            24,
            25,
            26,
            27,
            28,
            29,
        ],
        1 => history::controls(a),
        2 => &[
            40,
            41,
            42,
            43,
            SLIDER,
            45,
            48,
            update::DAILY,
            update::CHECK,
            SHORTCUTS,
            49,
            46,
            3,
        ],
        4 => &[3],
        5 => &[update::LATER, update::GET, update::DAILY],
        3 if a.offer.is_some() => &[51, 52, 53, update::CHECK, 54, 3],
        _ => &[51, 52, 53, 54, 3],
    }
}
pub fn hit(a: &Panel, x: i32, y: i32) -> i32 {
    let pill = a.pair.is_some();
    if pill {
        let f = a.motion.frame(now());
        let [left, _, width, _] = pill_rect(a, f, [0, 0, PW, PH]);
        if f.unfold > 0.90 {
            if x < left + 30 {
                return 31;
            }
            if x >= left + width - 30 {
                return 3;
            }
        }
        if f.unfold > 0.9
            && x >= left + width - 57
            && a.links.live.as_ref().is_some_and(|l| l.op == 0)
        {
            return 104;
        }
        if a.links.live.is_some() && x < left + 76 {
            return links::LINK;
        }
        return 9;
    }
    for &id in controls(a) {
        let [l, t, w, h] = control_rect(a, id).map(|v| v as i32);
        let pad = if matches!(id, 1 | 3 | 8 | 30) { 2 } else { 0 };
        if (l - pad..l + w + pad).contains(&x) && (t - pad..t + h + pad).contains(&y) {
            return id;
        }
    }
    if y < 50 && !(a.page == 1 && a.book.confirm) {
        0
    } else {
        -1
    }
}
fn rgb(c: u32) -> u32 {
    (c & 255) << 16 | c & 0xff00 | (c >> 16) & 255
}
fn mix(a: u32, b: u32, v: u32) -> u32 {
    let m = 0xff00ff;
    let n = 0x00ff00;
    ((((a & m) * (256 - v) + (b & m) * v) >> 8) & m)
        | ((((a & n) * (256 - v) + (b & n) * v) >> 8) & n)
}
struct Raster<'a> {
    dirty: Rows,
    buf: &'a mut [u32],
    w: usize,
}
impl Raster<'_> {
    fn background(
        &mut self,
        g: &glass::Glass,
        t: Palette,
        light: bool,
        oled: bool,
        strength: u32,
        neutral: bool,
    ) {
        let h = self.buf.len() / self.w;
        if g.data.is_empty() || strength == 0 {
            if self.dirty == Rows::ALL {
                self.buf.fill(rgb(t.surface));
            } else {
                for (a, b) in self.dirty.spans() {
                    self.buf[a * 2 * self.w..b * 2 * self.w].fill(rgb(t.surface));
                }
            }
            return;
        }
        // Choose one adaptive tint from the average of the blurred area.
        let mut avg = [0u64; 3];
        for p in &g.data {
            for i in 0..3 {
                avg[i] += p[i] as u64
            }
        }
        let [b, g0, r] = avg.map(|c| (c / g.data.len() as u64) as u32);
        let lum = (r + 2 * g0 + b) / 4;
        let avg = (r << 16) | (g0 << 8) | b;
        let lum = if light { 255 - lum } else { lum };
        let base = 132;
        let normal = if oled {
            238 + 10 * lum / 255
        } else {
            base + (215 - base) * lum / 255
        };
        let scale = strength.min(100);
        let alpha = if scale <= 50 {
            256 - (256 - normal) * scale / 50
        } else {
            normal - (scale - 50) * (if oled { 34 } else { 67 }) / 50
        };
        let calm = (0.24 * 255. * (1. - (scale.saturating_sub(50) as f32) / 65.)) as u32;
        let mut lut = Vec::with_capacity(g.data.len());
        for &[b, g, r] in &g.data {
            let color = mix(u32::from_le_bytes([b, g, r, 0]), avg, calm);
            let grey = (((color & 255) + 2 * ((color >> 8) & 255) + (color >> 16)) / 4) * 0x10101;
            let px = if neutral { grey } else { mix(color, grey, 103) };
            let tinted = mix(px, rgb(t.bg), alpha);
            let l = ((tinted & 255) + 2 * ((tinted >> 8) & 255) + (tinted >> 16)) / 4;
            let safe = if !light && l > 100 {
                mix(0, tinted, 25600 / l)
            } else if light && l < 174 {
                mix(0xffffff, tinted, 20736 / (255 - l))
            } else {
                tinted
            };
            lut.push(safe);
        }
        // Filter each source row horizontally once. Neighbouring output rows
        // then reuse the same two scanlines for vertical interpolation.
        let spans: Vec<_> = (0..self.w)
            .map(|x| {
                let u = x * (g.w - 1) * 256 / self.w;
                (u >> 8, (u & 255) as u32)
            })
            .collect();
        let mut top = vec![0; self.w];
        let mut bottom = vec![0; self.w];
        let expand = |at: usize, row: &mut [u32]| {
            let src = &lut[at * g.w..(at + 1) * g.w];
            for (dst, &(x, a)) in row.iter_mut().zip(&spans) {
                *dst = mix(src[x], src[(x + 1).min(g.w - 1)], a);
            }
        };
        let mut previous = None;
        for (y, row) in self.buf.chunks_exact_mut(self.w).enumerate() {
            if !self.dirty.scanline(y) {
                continue;
            }
            let v = y * (g.h - 1) * 256 / h;
            let i = v >> 8;
            if previous != Some(i) {
                if previous.map(|n| n + 1) == Some(i) {
                    std::mem::swap(&mut top, &mut bottom);
                } else {
                    expand(i, &mut top);
                }
                expand((i + 1).min(g.h - 1), &mut bottom);
                previous = Some(i);
            }
            let a = (v & 255) as u32;
            for ((dst, &hi), &lo) in row.iter_mut().zip(&top).zip(&bottom) {
                *dst = mix(hi, lo, a);
            }
        }
    }
    fn card(
        &mut self,
        b: Box4,
        r: f32,
        (fill, opacity): (u32, u32),
        (edge, stroke): (u32, u32),
        glow: f32,
        gradient: bool,
    ) {
        let [x, y, w, h] = b;
        let cx = x + w / 2.;
        let cy = y + h / 2.;
        let pad = if glow > 0. { 6. } else { 1. };
        let height = (self.buf.len() / self.w) as i32;
        for j in (((y - pad) * 2.) as i32).max(0)..(((y + h + pad) * 2.) as i32).min(height) {
            let dy = ((j as f32 * 0.5 + 0.25 - cy).abs() - h / 2. + r).max(0.);
            let base = rgb(fill);
            let top = 1. - ((j as f32 * 0.5 - y) / h).clamp(0., 1.);
            let shine = if gradient {
                (top.powi(2) * if opacity == 256 { 26. } else { 9. }) as u32
            } else {
                0
            };
            let rim = if gradient {
                (top.powi(4) * 44.) as u32
            } else {
                0
            };
            let start = (((x - pad) * 2.) as i32).max(0);
            let end = (((x + w + pad) * 2.) as i32).min(self.w as i32);
            if start >= end {
                continue;
            }
            let sy = (j as f32 * 0.5 + 0.25 - cy).abs() - h / 2. + r;
            // For the solid strip, coverage is exactly 1 and stroke is 0.
            // Only compute the signed distance near a corner, rim or halo.
            let (lo, hi) = if sy - r <= -1. && r >= 1. {
                let l = (((x + r) * 2.).ceil() as i32).clamp(start, end);
                let u = (((x + w - r) * 2.).floor() as i32).clamp(l, end);
                (l, u)
            } else {
                (start, start)
            };
            let row = &mut self.buf[j as usize * self.w..(j as usize + 1) * self.w];
            let middle = &mut row[lo as usize..hi as usize];
            if opacity == 256 {
                middle.fill(base);
            } else if opacity != 0 {
                for p in &mut *middle {
                    *p = mix(*p, base, opacity);
                }
            }
            if shine != 0 {
                for p in &mut *middle {
                    *p = mix(*p, 0xffffff, shine);
                }
            }
            for i in (start..lo).chain(hi..end) {
                let sx = (i as f32 * 0.5 + 0.25 - cx).abs() - w / 2. + r;
                let d = if sx <= 0. || sy <= 0. {
                    sx.max(sy) - r
                } else {
                    (sx * sx + dy * dy).sqrt() - r
                };
                let p = &mut row[i as usize];
                if d < 0.25 {
                    let k = (0.5 - d * 2.).clamp(0., 1.);
                    let edge_k = k - (0.5 - (d + 0.65) * 2.).clamp(0., 1.);
                    *p = mix(*p, base, (opacity as f32 * k).round() as u32);
                    if shine > 0 {
                        *p = mix(*p, 0xffffff, (shine as f32 * k) as u32)
                    }
                    if edge_k > 0. {
                        *p = mix(*p, rgb(edge), (stroke as f32 * edge_k) as u32);
                        if rim > 0 {
                            *p = mix(*p, 0xffffff, (rim as f32 * edge_k) as u32)
                        }
                    }
                } else if glow > 0. {
                    let a = if d < 1.5 {
                        37.
                    } else if d < 3. {
                        17.
                    } else if d < 4. {
                        6.
                    } else {
                        0.
                    };
                    *p = mix(*p, rgb(edge), (a * glow) as u32)
                }
            }
        }
    }
    // Distance to the closest point of the glyph, in logical units. One coverage
    // evaluation per pixel avoids seams around joins and keeps the clock circular.
    fn glyph(
        &mut self,
        x: f32,
        y: f32,
        sz: f32,
        stroke: f32,
        col: u32,
        field: impl Fn(f32, f32) -> f32,
    ) {
        let radius = (14. * sz).ceil() as i32;
        let height = (self.buf.len() / self.w) as i32;
        for j in ((y as i32 - radius) * 2).max(0)..((y as i32 + radius) * 2).min(height) {
            for i in ((x as i32 - radius) * 2).max(0)..((x as i32 + radius) * 2).min(self.w as i32)
            {
                let d = field(
                    (i as f32 * 0.5 + 0.25 - x) / sz,
                    (j as f32 * 0.5 + 0.25 - y) / sz,
                ) * sz;
                let coverage = ((stroke * 0.5 - d) * 2. + 0.5).clamp(0., 1.);
                if coverage > 0. {
                    let p = &mut self.buf[j as usize * self.w + i as usize];
                    *p = mix(*p, col, (coverage * 256.) as u32)
                }
            }
        }
    }
    fn icon(&mut self, id: i32, x: f32, y: f32, sz: f32, ink: u32) {
        self.symbol(id, x, y, sz, ink, 0.)
    }
    fn symbol(&mut self, id: i32, x: f32, y: f32, sz: f32, ink: u32, anim: f32) {
        let width = if matches!(id, 13 | 17 | 21 | 25 | 29) {
            1.9
        } else {
            1.6
        };
        let rotation = match id {
            links::LINK => 0.16,
            53 => 0.40,
            30 | 52 => 0.085,
            _ => 0.,
        } * anim;
        let (sn, cs) = rotation.sin_cos();
        self.glyph(x, y, sz, width * sz, rgb(ink), |xx, yy| {
            let (u, v) = (xx * cs + yy * sn, yy * cs - xx * sn);
            let line = |a: f32, b: f32, c: f32, d: f32| {
                let (dx, dy) = (c - a, d - b);
                let t = (((u - a) * dx + (v - b) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                ((u - a - dx * t).powi(2) + (v - b - dy * t).powi(2)).sqrt()
            };
            let arc =
                |a: f32, b: f32, r: f32| (((u - a).powi(2) + (v - b).powi(2)).sqrt() - r).abs();
            let box_line = |a: f32, b: f32, h: f32, w: f32, r: f32| {
                let dx = ((u - a).abs() - w + r).max(0.);
                let dy = ((v - b).abs() - h + r).max(0.);
                ((dx * dx + dy * dy).sqrt() - r).abs()
            };
            let cross = |r: f32| line(-r, -r, r, r).min(line(-r, r, r, -r));
            let plus =
                |x: f32, y: f32, r: f32| line(x - r, y, x + r, y).min(line(x, y - r, x, y + r));
            match id {
                links::LINK => {
                    let edge = if u.abs() > 6. {
                        arc(6. * u.signum(), 0., 4.)
                    } else if u.abs() >= 2. {
                        (v.abs() - 4.).abs()
                    } else {
                        arc(2. * u.signum(), 4. * v.signum(), 0.)
                    };
                    edge.min(line(-4., 0., 4., 0.))
                }
                1 => {
                    let (s, c) = (anim * 0.9).sin_cos();
                    line(-9., -7.5, 3., -7.5)
                        .min(line(-9., -2., -5., -2.))
                        .min(line(-9., 3.8, -6.5, 3.8))
                        .min(arc(3., 2.3, 6.25))
                        .min(line(3., 2.3, 3. + 3.35 * s, 2.3 - 3.35 * c))
                        .min(line(3., 2.3, 5.4, 3.8))
                }
                history::SORT | 67 => {
                    let dir = if id == 67 { -1. } else { 1. };
                    line(-9., -6. * dir, 1., -6. * dir)
                        .min(line(-9., -dir, -2., -dir))
                        .min(line(-9., 4. * dir, -5., 4. * dir))
                        .min(line(6., -7. * dir, 6., 8. * dir))
                        .min(line(2., 4. * dir, 6., 8. * dir))
                        .min(line(6., 8. * dir, 10., 4. * dir))
                }
                history::CLEAR => {
                    let y = -5. - anim;
                    line(-8., y, 8., y)
                        .min(line(-2.5, y - 3., 2.5, y - 3.))
                        .min(line(-2.5, y - 3., -3., y))
                        .min(line(2.5, y - 3., 3., y))
                        .min(line(-6., -4., -5., 7.))
                        .min(line(6., -4., 5., 7.))
                        .min(line(-5., 7., -4., 8.))
                        .min(line(5., 7., 4., 8.))
                        .min(line(-4., 8., 4., 8.))
                        .min(line(-2., -1.5, -1.7, 4.5))
                        .min(line(2., -1.5, 1.7, 4.5))
                }
                history::NEXT => line(-2., -6., 4., 0.).min(line(4., 0., -2., 6.)),
                SHORTCUTS => {
                    let row = if u.abs() < 6.2 && v < 1. {
                        let x = (u / 3.).round().clamp(-2., 2.) * 3.;
                        arc(x, if v < -1.5 { -3. } else { 0. }, 0.)
                    } else {
                        100.
                    };
                    box_line(0., 0., 7.4, 10., 2.2)
                        .min(row)
                        .min(line(-4., 3.5, 4., 3.5))
                }
                56 => line(0., -8., 8.6, 7.)
                    .min(line(0., -8., -8.6, 7.))
                    .min(line(-8.6, 7., 8.6, 7.))
                    .min(line(0., -2., 0., 1.5))
                    .min(arc(0., 4.1, 0.) - 0.2),
                3 => cross(5.),

                8 => {
                    let n = anim * 1.1;
                    box_line(0., 4.7, 4., 9., 4.)
                        .min(line(-2. + n, -2. - n, 4. + n, -8. - n))
                        .min(line(-1. + n, -8. - n, 4. + n, -8. - n))
                        .min(line(4. + n, -8. - n, 4. + n, -3. - n))
                }
                update::CHECK => {
                    let ring = if u > 0. && v < 0. && u > -v * 0.85 {
                        100.
                    } else {
                        arc(0., 0., 7.)
                    };
                    ring.min(line(5., -9., 5., -4.)).min(line(0., -4., 5., -4.))
                }
                update::GET => {
                    let y = 2. + anim;
                    line(0., -8., 0., y)
                        .min(line(-4., y - 4., 0., y))
                        .min(line(4., y - 4., 0., y))
                        .min(line(-7., 3., -7., 7.))
                        .min(line(-7., 7., 7., 7.))
                        .min(line(7., 3., 7., 7.))
                }
                51 => {
                    let outline = if u > 0. && v < 0. {
                        100.
                    } else {
                        box_line(-0.9, 0.9, 6.6, 6.6, 2.5)
                    };
                    let n = 1.45 * anim;
                    let a = 7.6 + n;
                    outline
                        .min(arc(-0.3, -5.7, 0.))
                        .min(arc(5.7, 0.3, 0.))
                        .min(line(-0.6 + n, 0.6 - n, a, -a))
                        .min(line(1.9 + n, -a, a, -a))
                        .min(line(a, -a, a, -1.9 - n))
                }
                30 | 52 => {
                    let outline = if u > -1. && v < 1. {
                        100.
                    } else {
                        box_line(-0.9, 0.9, 6.6, 6.6, 2.6)
                    };
                    outline
                        .min(arc(-1.1, -5.7, 0.))
                        .min(arc(5.7, 1.1, 0.))
                        .min(plus(5.2, -5.2, 3.65 + anim * 0.55))
                }
                31 => {
                    let back = if u < -5.4 || v < -5.4 {
                        box_line(-2.1, -2.1, 5.7, 5.3, 2.)
                    } else {
                        100.
                    };
                    box_line(2.1, 2.1, 5.7, 5.3, 2.)
                        .min(back)
                        .min(arc(3.2, -5.75, 0.))
                        .min(arc(-5.4, 3.6, 0.))
                }
                32 => line(-6., 0., -2., 4.).min(line(-2., 4., 6., -5.)),
                33 => line(2., -6., -4., 0.).min(line(-4., 0., 2., 6.)),
                53 => {
                    // One reflected half-tooth of an eight-tooth gear on a 20-unit grid.
                    let angle = (v.atan2(u) + std::f32::consts::PI / 8.)
                        .rem_euclid(std::f32::consts::PI / 4.)
                        - std::f32::consts::PI / 8.;
                    let length = u.hypot(v);
                    let (a, b) = (length * angle.cos(), length * angle.sin().abs());
                    let d = |x: f32, y: f32, end_x: f32, end_y: f32| {
                        let (dx, dy) = (end_x - x, end_y - y);
                        let q = (((a - x) * dx + (b - y) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                        (a - x - dx * q).hypot(b - y - dy * q)
                    };
                    arc(0., 0., 3.)
                        .min(d(8.85, 0., 8.85, 0.87))
                        .min(d(8.85, 0.87, 6.70, 2.03))
                        .min(d(6.70, 2.03, 6.18, 3.30))
                }
                54 => line(0., -8., 0., -1.).min(if u.abs() < 3. && v < 0. {
                    100.
                } else {
                    arc(0., 1., 7.)
                }),
                26 => plus(0., -3.2, 5.6).min(line(-5.6, 6., 5.6, 6.)),
                10 => line(-6.5, 7.2, 6.5, -7.2)
                    .min(arc(-4.8, -4.8, 2.8))
                    .min(arc(4.8, 4.8, 2.8)),
                13 => line(-7.8, 0., 7.8, 0.).min(arc(0., v.signum() * 5.7, 0.) - 0.5),
                17 => cross(5.4),
                21 => line(-7.8, 0., 7.8, 0.),
                25 => plus(0., 0., 7.6),
                12 => {
                    let outline = if u < -3.7 {
                        100.
                    } else {
                        box_line(1.8, 0., 6.8, 8.6, 2.)
                    };
                    let e = v.abs();
                    let d =
                        (((u + 10.5) * 6.8 - e * 6.8).abs() / 9.617).max((-10.5 - u).max(e - 6.8));
                    outline
                        .min(if u <= -3.65 { d } else { 100. })
                        .min(line(-0.8, -2.8, 4.8, 2.8))
                        .min(line(4.8, -2.8, -0.8, 2.8))
                }
                29 => line(-7.5, -3., 7.5, -3.).min(line(-7.5, 3., 7.5, 3.)),
                _ => 100.,
            }
        })
    }
    fn wave(&mut self, b: Box4, offset: [f32; 2], phase: f32, r: f32, ink: u32) {
        if phase >= 1. {
            return;
        }
        let [x, y, w, h] = b;
        let front = motion::ease(phase) * 55.;
        for j in (2. * y) as usize..(2. * (y + h)) as usize {
            for i in (2. * x) as usize..(2. * (x + w)) as usize {
                let dx = i as f32 / 2. - x - w * 0.5;
                let dy = j as f32 / 2. - y - h * 0.5;
                if (dx.abs() - w / 2. + r).max(0.).powi(2) + (dy.abs() - h / 2. + r).max(0.).powi(2)
                    > r * r
                {
                    continue;
                }
                let dist = ((dx - offset[0]).powi(2) + (dy - offset[1]).powi(2)).sqrt();
                let glow = (1. - ((dist - front) / 16.).abs()).max(0.);
                let alpha = (1. - phase) * (glow * 48. + (1. - dist / 48.).max(0.) * 33.);
                let p = &mut self.buf[j * self.w + i];
                *p = mix(*p, rgb(ink), alpha as u32)
            }
        }
    }
}
fn amount_size(v: &str, width: i32, max: i32) -> i32 {
    let em: f32 = v
        .chars()
        .map(|c| match c {
            '.' | ',' => 0.26,
            '−' => 0.77,
            _ => 0.58,
        })
        .sum();
    max.min((width as f32 / em.max(1.)) as i32)
}
// Crop the glass at native DPI. The digits never stretch or shift.
pub fn pill_rect(a: &Panel, f: motion::Frame, [x, y, w, h]: [i32; 4]) -> [i32; 4] {
    let Some((_, n)) = &a.pair else {
        return [x, y, w, h];
    };
    if a.links.live.is_some() || a.links.frozen {
        return [x, y, w, h];
    }
    let v = pretty(n);
    let em: f32 = v
        .chars()
        .map(|c| match c {
            '.' | ',' => 0.30,
            '−' | '-' => 0.82,
            _ => 0.59,
        })
        .sum();
    let compact = (em * 18. + 34.).clamp(72., 188.);
    let width = (compact + 68. * f.unfold).min(PW as f32);
    let dx = ((PW as f32 - width) * w as f32 / (2 * PW) as f32).round() as i32;
    let dy = ((2. - 2. * f.unfold) * h as f32 / PH as f32).round() as i32;
    [x + dx, y + dy, w - 2 * dx, h - 2 * dy]
}
#[derive(Clone, Copy)]
pub struct Appearance {
    pub icons: [HICON; 3],
    pub theme: usize,
    pub light: bool,
    pub strength: u32,
    pub neutral: bool,
    pub autostart: bool,
    pub updates: update::Status,
}
pub unsafe fn render(
    dc: HDC,
    buf: &mut [u32],
    a: &Panel,
    appearance: Appearance,
    f: motion::Frame,
    dirty: Rows,
) {
    let Appearance {
        icons,
        theme,
        light,
        strength,
        neutral,
        autostart,
        updates,
    } = appearance;
    let c = Canvas(dc, std::cell::Cell::new((0, null_mut())));
    SetBkMode(dc, TRANSPARENT as i32);
    let mut t = if light { LIGHT } else { DARK };
    if !neutral {
        t.bg = rgb(if light { 0xf3f4f7 } else { 0x1e2127 });
        t.surface = rgb(if light { 0xf8f9fb } else { 0x2a2e35 });
        t.text = rgb(if light { 0x1a1c21 } else { 0xf3f5f8 });
        t.muted = rgb(if light { 0x373d47 } else { 0xdfe3e9 });
    }
    if theme == 3 {
        t.bg = 0;
        t.surface = 0x0b0b0b;
    }
    let accent = if neutral { t.text } else { rgb(0x2466c9) };
    let on_accent = if neutral { t.bg } else { 0xffffff };
    let lit = if neutral { t.text } else { rgb(0x4a90ff) };
    let pill = a.pair.is_some();
    let (w, h) = a.size();
    let mut px = Raster {
        dirty,
        buf,
        w: 2 * w as usize,
    };
    px.background(&a.glass, t, light, theme == 3, strength, neutral);
    if a.page == 6 {
        let pick = &a.links.picker;
        let link = &pick.link;
        let count = link.src.len();
        let valid = pick.ready && pick.error.is_none();
        let blue = if neutral {
            t.text
        } else {
            rgb(if light { 0x174d8a } else { 0x9ac4ff })
        };
        let soft = if neutral {
            t.surface
        } else {
            rgb(if light { 0xdbeafb } else { 0x202f46 })
        };
        px.icon(links::LINK, 30., 29., 1., blue);
        c.label("Link results", (49, 29, 190), 16, true, t.text, 0);
        c.label(
            &format!("{} selected", count),
            (19, 69, 99),
            13,
            true,
            t.muted,
            0,
        );
        for &id in controls(a) {
            let b = control_rect(a, id);
            let [x, y, w, h] = b.map(|v| v as i32);
            let cy = y + h / 2;
            let hot = a.focus == id || a.hot == id;
            if (110..=117).contains(&id) {
                let row = pick.offset + ((id - 110) % 4) as usize;
                let Some(r) = pick.rows.get(row) else {
                    continue;
                };
                let pos = link.src.iter().position(|&k| k == r.id);
                let included = pos.is_some();
                let fg = if included { t.text } else { t.muted };
                let neg = pos.is_some_and(|i| link.negative[i]);
                px.card(
                    b,
                    9.,
                    if included && id < 114 {
                        (soft, 255)
                    } else {
                        (
                            t.text,
                            if hot {
                                36
                            } else if included {
                                18
                            } else {
                                8
                            },
                        )
                    },
                    (
                        if hot || included && id < 114 {
                            blue
                        } else {
                            t.text
                        },
                        if hot { 180 } else { 38 },
                    ),
                    0.,
                    false,
                );
                if id < 114 {
                    if let Some(i) = pos {
                        if link.op >= 2 && i == 0 {
                            c.label("1", (x, cy, w), 14, true, blue, DT_CENTER)
                        } else {
                            px.icon(
                                if link.op >= 2 {
                                    if link.op == 2 {
                                        17
                                    } else {
                                        13
                                    }
                                } else if neg {
                                    21
                                } else {
                                    25
                                },
                                (x + w / 2) as f32,
                                cy as f32,
                                0.85,
                                blue,
                            )
                        }
                    } else {
                        px.icon(links::LINK, (x + w / 2) as f32, cy as f32, 0.76, t.muted)
                    }
                } else {
                    c.label(&r.name, (x + 10, cy, 88), 13, true, fg, 0);
                    let v = if r.amount.is_empty() {
                        "Press =".into()
                    } else {
                        pretty(&r.amount)
                    };
                    c.label(&v, (x + 100, cy, 109), 13, false, fg, DT_RIGHT);
                    if included {
                        px.icon(32, 283., cy as f32, 0.64, blue)
                    } else {
                        px.icon(25, 283., cy as f32, 0.58, t.muted)
                    }
                }
                continue;
            }
            let selected = (id == 99 && valid)
                || (id == 97 && link.op == 2)
                || (id == 98 && link.op == 3)
                || (id == 95 && link.op == 0 && link.negative == [false, false])
                || (id == 96 && link.op == 0 && link.negative == [false, true]);
            let disabled = matches!(id, 99 | 100) && !valid
                || id == 92 && pick.offset == 0
                || id == 93 && pick.offset + 4 >= pick.rows.len();
            let col = if disabled {
                t.hint
            } else if selected {
                blue
            } else {
                t.text
            };
            px.card(
                b,
                9.,
                if selected {
                    (soft, 255)
                } else {
                    (
                        t.text,
                        if hot {
                            36
                        } else if matches!(id, 3 | 101 | 92 | 93) {
                            0
                        } else {
                            14
                        },
                    )
                },
                (
                    if selected || hot { blue } else { t.text },
                    if hot {
                        170
                    } else if selected {
                        85
                    } else {
                        12
                    },
                ),
                0.,
                false,
            );
            match id {
                3 => px.icon(33, 288., 29., 1., col),
                92 | 93 => px.icon(
                    if id == 92 { 33 } else { history::NEXT },
                    (x + w / 2) as f32,
                    cy as f32,
                    0.75,
                    col,
                ),
                94 => c.label("Swap", (x, cy, w), 12, false, col, DT_CENTER),
                95..=98 => px.icon(
                    [25, 21, 17, 13][(id - 95) as usize],
                    (x + w / 2) as f32,
                    cy as f32,
                    0.85,
                    col,
                ),
                99 | 100 => {
                    px.icon(
                        if id == 99 { 8 } else { 30 },
                        (x + 22) as f32,
                        cy as f32,
                        0.84,
                        col,
                    );
                    c.label(
                        if id == 99 { "Pill" } else { "Calculator" },
                        (x + 35, cy, w - 42),
                        14,
                        true,
                        col,
                        DT_CENTER,
                    )
                }
                101 => c.label(
                    "Unlink · Keep value",
                    (x, cy, w),
                    13,
                    false,
                    t.muted,
                    DT_CENTER,
                ),
                102 => c.label("+ New", (x, cy, w), 12, true, col, DT_CENTER),
                103 => c.label("All", (x, cy, w), 12, true, col, DT_CENTER),
                _ => {}
            }
        }
        if count != 2 {
            let label = if count < 2 {
                "Choose at least two calculators"
            } else {
                "Click + or − to change a sign"
            };
            c.label(label, (12, 291, 296), 13, false, t.muted, DT_CENTER)
        }
        let msg = if count < 2 {
            "Confirm an amount in each window"
        } else if !pick.ready {
            "Confirm selected amounts with ="
        } else if pick.error.is_some() {
            "Check the amounts and operation"
        } else {
            "Uses the last confirmed amounts"
        };
        c.label(msg, (10, 329, 300), 12, false, t.muted, DT_CENTER);
        if pick.output.is_null() {
            c.label(
                &format!(
                    "{}–{} of {} calculators",
                    pick.offset + 1,
                    (pick.offset + 4).min(pick.rows.len()),
                    pick.rows.len()
                ),
                (12, 431, 296),
                12,
                false,
                t.muted,
                DT_CENTER,
            )
        }
        return;
    }
    if a.page == 5 {
        let Some(v) = a.offer else { return };
        px.card(
            [14., 63., 292., 344.],
            16.,
            (t.surface, 216),
            (t.text, 35),
            0.,
            false,
        );
        px.icon(
            update::GET,
            41.,
            94.,
            1.,
            if neutral { t.text } else { lit },
        );
        for id in [update::LATER, update::GET, update::DAILY] {
            let rect = control_rect(a, id);
            let hot = if a.focus == id {
                1.
            } else if f.target == id {
                f.glow
            } else {
                0.
            };
            px.card(
                rect,
                9.,
                if id == update::GET {
                    (accent, 255)
                } else {
                    (t.text, if id == update::LATER { 20 } else { 0 })
                },
                (t.text, (hot * 135.) as u32),
                0.,
                false,
            );
            if hot > 0. {
                px.card(rect, 9., (t.text, (hot * 18.) as u32), (0, 0), 0., false)
            }
        }
        let on = updates.daily;
        let p = if f.turning == update::DAILY {
            f.switch
        } else {
            1.
        };
        px.card(
            [244., 288., 40., 20.],
            10.,
            (if on { lit } else { t.text }, if on { 255 } else { 24 }),
            (t.muted, 65),
            0.,
            false,
        );
        px.card(
            [247. + 20. * if on { p } else { 1. - p }, 291., 14., 14.],
            7.,
            (if on { on_accent } else { t.muted }, 255),
            (0, 0),
            0.,
            false,
        );
        px.card([32., 271., 256., 1.], 0.5, (t.text, 26), (0, 0), 0., false);
        c.label("Update available", (62, 94, 224), 16, true, t.text, 0);
        c.label(
            &format!("Skysum {}  →  {v}", env!("CARGO_PKG_VERSION")),
            (32, 128, 254),
            13,
            false,
            t.muted,
            0,
        );
        c.label("What’s new", (32, 164, 250), 13, true, t.text, 0);
        for (i, s) in a.notes.iter().take(4).enumerate() {
            c.label(
                &format!("•  {s}"),
                (32, 189 + i as i32 * 21, 256),
                13,
                false,
                t.text,
                0,
            )
        }
        if a.notes.is_empty() {
            c.label("Maintenance release", (32, 190, 250), 13, false, t.muted, 0)
        }
        c.label(
            "Check daily for updates",
            (32, 298, 205),
            13,
            false,
            t.text,
            0,
        );
        c.label(
            if updates.install_failed {
                "Update failed · Try again"
            } else {
                "Skysum will close all windows and restart"
            },
            (20, 331, 280),
            12,
            false,
            if updates.install_failed {
                rgb(0xef5350)
            } else {
                t.muted
            },
            DT_CENTER,
        );
        c.label("Later", (28, 371, 92), 13, true, t.text, DT_CENTER);
        c.label(
            if updates.installing {
                "Updating…"
            } else {
                "Update"
            },
            (128, 371, 164),
            13,
            true,
            on_accent,
            DT_CENTER,
        );
        return;
    }
    if let Some((_, n)) = &a.pair {
        let val = pretty(n);
        let k = f.unfold;
        let [left, _, width, _] = pill_rect(a, f, [0, 0, PW, PH]);
        let fade = ((k - 0.35) / 0.65).clamp(0., 1.);
        if fade > 0. {
            for (id, x) in [(31, left + 20), (3, left + width - 20)] {
                let hot = if a.focus == id {
                    1.
                } else if f.target == id {
                    f.glow
                } else {
                    0.
                };
                let failed = id == 31 && a.notice.is_some();
                let ink = if failed {
                    close_ink(light, hot)
                } else if id == 31 && a.copied {
                    t.text
                } else if id == 3 {
                    close_ink(light, hot)
                } else {
                    mix(t.muted, t.text, (hot * 256.) as u32)
                };
                let bg = rgb(px.buf[(PH * 2 * PW + 2 * x) as usize]);
                px.icon(
                    if failed {
                        56
                    } else if id == 31 && a.copied {
                        32
                    } else {
                        id
                    },
                    x as f32,
                    20.,
                    (0.58 + 0.29 * fade + 0.12 * hot)
                        * if id == 31 && a.copied {
                            0.65 + 0.35 * f.check
                        } else {
                            1.
                        },
                    mix(bg, ink, (fade * 256.) as u32),
                );
            }
        }
        let linked = a.links.live.is_some() || a.links.frozen;
        let add =
            a.links.live.as_ref().is_some_and(|l| l.op == 0) && (fade > 0.1 || a.focus == 104);
        if add {
            px.icon(
                25,
                213.,
                20.,
                0.75 + 0.12 * if a.hot == 104 { 1. } else { 0. },
                if a.hot == 104 || a.focus == 104 {
                    lit
                } else {
                    t.muted
                },
            )
        }
        if let Some(l) = &a.links.live {
            px.icon(links::LINK, 43., 20., 0.87, lit);
            if l.src.len() > 2 || l.negative.first() == Some(&true) {
                c.label(
                    &l.src.len().to_string(),
                    (52, 19, 25),
                    12,
                    true,
                    t.muted,
                    DT_CENTER,
                )
            } else {
                px.icon(
                    if l.op == 0 && l.negative.last() == Some(&true) {
                        21
                    } else {
                        [25, 21, 17, 13][l.op]
                    },
                    64.,
                    20.,
                    0.67,
                    t.muted,
                )
            }
        } else if a.links.frozen {
            px.icon(56, 48., 20., 0.85, t.muted)
        }
        c.label(
            &val,
            if add {
                (75, 19, 123)
            } else if linked {
                (78, 19, 140)
            } else {
                (40, 19, 176)
            },
            amount_size(
                &val,
                if add {
                    121
                } else if linked {
                    138
                } else {
                    174
                },
                18,
            ),
            true,
            if a.focus == 9 { lit } else { t.text },
            DT_CENTER,
        );
        return;
    }
    if a.page == 1 {
        history_view::draw(&mut px, &c, a, t, light, f);
        return;
    }
    let bounds = |id| control_rect(a, id);
    let active = |id| if f.target == id { f.icon } else { 0. };
    let danger = |id| matches!(id, 49 | 54) || id == 3 && !matches!(a.page, 2 | 4);
    let ink = |id| {
        if f.target != id {
            return t.muted;
        }
        let active = if neutral {
            t.text
        } else if light {
            rgb(if danger(id) { 0xa52322 } else { 0x064da9 })
        } else {
            0xffffff
        };
        mix(t.muted, active, (f.glow * 256.) as u32)
    };
    let radius = |id| match (a.page, id) {
        (2, 40..=43) => 9.,
        (2, 45 | 48 | update::DAILY | update::CHECK) => 8.,
        (2, SLIDER | 46 | 49) | (3, 51..=54) | (_, 10..=29) => 10.,
        _ => 8.,
    };
    let error = rgb(if light {
        0xb0283a
    } else if theme == 3 {
        0xff807b
    } else {
        0xff9ba4
    });
    let result = if a.calculator() && a.done {
        a.result()
    } else {
        Ok(0)
    };
    let message = a
        .notice
        .or_else(|| result.err().filter(|e| *e != Problem::Incomplete || a.done));
    let mut labels = Vec::with_capacity(if a.page == 0 { 20 } else { 0 });
    if !pill && a.page == 0 {
        for id in 10..30 {
            let i = (id - 10) as usize;
            if !dirty.contains_key(i) {
                continue;
            }
            let [x, top, w, h] = bounds(id);
            let y = top + f.rise(i / 4);
            let k = f.pressure[i];
            let sz = 1. - k * 0.066;
            let b = [
                x + (w - w * sz) / 2.,
                y + (h - h * sz) / 2. + k * 0.9,
                w * sz,
                h * sz,
            ];
            let special = id == 29;
            let op = i % 4 == 3;
            let func = i < 3 || i == 16;
            let (fill, opacity) = if special {
                (
                    if neutral {
                        accent
                    } else {
                        rgb(if light { 0xdbeafa } else { 0x202f46 })
                    },
                    256,
                )
            } else if light {
                if op {
                    (0, 36)
                } else if func {
                    (0, 19)
                } else {
                    (0xffffff, 187)
                }
            } else {
                (
                    0xffffff,
                    if op {
                        48
                    } else if func {
                        32
                    } else {
                        19
                    },
                )
            };
            let r = radius(id) * sz;
            px.card(
                b,
                r,
                (fill, opacity),
                (
                    if special && !neutral {
                        rgb(if light { 0x4775ab } else { 0x8bb9fa })
                    } else {
                        t.text
                    },
                    if special {
                        100
                    } else if light {
                        10
                    } else {
                        16
                    },
                ),
                0.,
                true,
            );
            let q = if special && !neutral {
                rgb(if light { 0x184f90 } else { 0x9bc6ff })
            } else if special {
                on_accent
            } else if id == f.target && f.glow > 0. {
                mix(t.text, ink(id), (f.glow * 256.) as u32)
            } else {
                t.text
            };
            if k > 0. {
                px.card(
                    b,
                    r,
                    (q, (k * 37.) as u32),
                    (q, (k * 38.) as u32),
                    k * 0.35,
                    false,
                )
            }
            px.wave(b, f.origin[i], f.waves[i], r, q);
            labels.push((id, x + w / 2., y + h / 2. + k * 0.9, sz, q));
        }
    } else if a.page == 2 || a.page == 3 {
        let mut card = |b| {
            px.card(
                b,
                12.,
                (t.text, if light { 10 } else { 13 }),
                (t.text, 20),
                0.,
                false,
            )
        };
        if a.page == 2 {
            card([14., 58., 292., 183.]);
            card([14., 251., 292., 91.]);
            card([14., 352., 292., 56.]);
        } else {
            card([10., 52., 300., if a.offer.is_some() { 140. } else { 102. }]);
        }
        let foot = h as f32 - 52.;
        px.card(
            [0., foot, 320., 52.],
            0.,
            (0, if light { 8 } else { 26 }),
            (0, 0),
            0.,
            false,
        );
        px.card([1., foot, 318., 1.], 0.5, (t.text, 24), (0, 0), 0., false);
        if a.page == 2 {
            for y in [135., 196., 296.] {
                px.card([26., y, 268., 1.], 0.5, (t.text, 23), (0, 0), 0., false)
            }
            px.card(
                bounds(40 + theme as i32),
                9.,
                (accent, 256),
                (lit, 90),
                0.,
                true,
            );
            let x = 34. + strength as f32 * 2.52;
            px.card([34., 175., 252., 4.], 2., (t.text, 45), (0, 0), 0., false);
            if x > 35. {
                px.card([34., 175., x - 34., 4.], 2., (lit, 255), (0, 0), 0., false);
            }
            if a.focus == SLIDER || a.sliding || a.hot == SLIDER {
                px.card(
                    [x - 13., 164., 26., 26.],
                    13.,
                    (lit, 35),
                    (lit, if a.focus == SLIDER { 120 } else { 50 }),
                    0.,
                    false,
                );
            }
            px.card(
                [x - 9., 168., 18., 18.],
                9.,
                (0xffffff, 255),
                (0, 50),
                0.,
                false,
            );
            px.card([x - 5., 172., 10., 10.], 5., (lit, 256), (0, 0), 0., false);
        }
    }
    if f.glow > 0.01 && !matches!(f.target, 31 | SLIDER) && f.rect[2] > 1. {
        let id = f.target;
        let mut b = f.rect;
        if (10..30).contains(&id) {
            let k = f.pressure[(id - 10) as usize];
            let dx = k * b[2] * 0.033;
            let dy = k * b[3] * 0.033;
            b = [
                b[0] + dx,
                b[1] + dy + k * 0.9 + f.rise((id - 10) as usize / 4),
                b[2] - 2. * dx,
                b[3] - 2. * dy,
            ]
        }
        let primary = id == 29 || a.page == 2 && id == 40 + theme as i32;
        let red = danger(id) && !neutral;
        let glow = if red { rgb(0xff453a) } else { lit };
        let rim = if light || neutral {
            glow
        } else if red {
            rgb(0xff8a80)
        } else {
            rgb(0x97c0ff)
        };
        let row = b[2] >= 160.;
        let k = f.glow;
        let alpha = if a.page == 2 && matches!(id, 45 | 48 | update::DAILY | update::CHECK) {
            if light {
                26.
            } else {
                38.
            }
        } else if primary {
            20.
        } else {
            (if row { 52. } else { 110. }) * if light { 0.70 } else { 1. }
        };
        let r = radius(id).min(b[3] / 2.);
        let border = if a.page == 2 && matches!(id, 45 | 48 | update::DAILY | update::CHECK) {
            74.
        } else if row {
            110.
        } else {
            150.
        };
        px.card(
            b,
            r,
            (if primary { on_accent } else { glow }, (alpha * k) as u32),
            (rim, (border * k) as u32),
            if a.page == 2 && matches!(id, 45 | 48 | update::DAILY | update::CHECK) {
                0.
            } else if row {
                k * 0.42
            } else {
                k
            },
            false,
        );
    }
    if a.focus > 0 && a.focus != SLIDER {
        px.card(
            bounds(a.focus),
            radius(a.focus),
            (t.bg, 0),
            (t.text, 233),
            0.,
            false,
        )
    }
    px.icon(
        if matches!(a.page, 1 | 2 | 4) { 33 } else { 3 },
        288.,
        29.,
        1.,
        ink(3),
    );
    let mark = icons[if !neutral {
        0
    } else if light {
        2
    } else {
        1
    }];
    if a.page == 3 {
        if a.offer.is_some() {
            px.symbol(
                update::GET,
                29.,
                173.,
                0.94,
                ink(update::CHECK),
                active(update::CHECK),
            );
        }
        for i in 0..4 {
            px.symbol(
                51 + i,
                29.,
                if i == 3 {
                    h as f32 - 26.
                } else {
                    69. + 34. * i as f32
                },
                0.92,
                ink(51 + i),
                active(51 + i),
            )
        }
    } else if a.page == 4 {
        px.card(
            [14., 64., 292., 340.],
            12.,
            (t.text, if light { 9 } else { 13 }),
            (t.text, 20),
            0.,
            false,
        );
        for i in 1..10 {
            px.card(
                [26., 64. + 34. * i as f32, 268., 1.],
                0.5,
                (t.text, 20),
                (0, 0),
                0.,
                false,
            );
        }
    } else if a.page == 2 {
        px.icon(
            SHORTCUTS,
            248.,
            29.,
            0.94 + 0.06 * active(SHORTCUTS),
            ink(SHORTCUTS),
        );
        for (id, y, on) in [
            (45, 217., neutral),
            (48, 275., autostart),
            (update::DAILY, 317., updates.daily),
        ] {
            let v = if f.turning == id { f.switch } else { 1. };
            let pos = if on { v } else { 1. - v };
            px.card(
                [252., y - 10., 40., 20.],
                10.,
                (if on { lit } else { t.text }, if on { 255 } else { 24 }),
                (t.muted, if on { 0 } else { 135 }),
                0.,
                false,
            );
            px.card(
                [255. + 20. * pos, y - 7., 14., 14.],
                7.,
                (if on { on_accent } else { t.muted }, 255),
                (t.bg, 14),
                0.,
                false,
            )
        }
        px.icon(
            54,
            bounds(49)[0] + bounds(49)[2] * 0.5 - 16.,
            444.,
            0.86,
            ink(49),
        );
        px.icon(
            33,
            bounds(46)[0] + bounds(46)[2] * 0.5 - 17.,
            444.,
            0.79,
            ink(46),
        );
    } else if a.page == 0 {
        px.symbol(
            links::LINK,
            128.,
            29.,
            1.,
            if a.links.live.is_some() || a.links.highlighted || !a.links.join.is_null() {
                lit
            } else if a.links.frozen {
                error
            } else {
                ink(links::LINK)
            },
            active(links::LINK),
        );
        for (id, x) in [(1, 168.), (8, 208.), (30, 248.)] {
            px.symbol(id, x, 29., 1. + 0.052 * active(id), ink(id), active(id))
        }
        if message.is_some() {
            px.icon(56, 33., 116., 0.94, error);
        } else {
            px.icon(
                if a.copied { 32 } else { 31 },
                33.,
                117.,
                if a.copied {
                    0.65 + 0.32 * f.check
                } else {
                    0.91
                },
                if a.copied || a.hot == 31 {
                    t.text
                } else {
                    t.hint
                },
            );
        }
        for &(id, x, y, sz, col) in &labels {
            if matches!(id, 10 | 12 | 13 | 17 | 21 | 25 | 26 | 29) {
                px.icon(id, x, y, sz * if id == 29 { 1.15 } else { 1. }, col)
            }
        }
    }
    // Put contextual hints in the existing title space, so neither the
    // expression nor the answer is ever covered while inspecting a control.
    let hint = if a.calculator() && f.hint > 0. && message.is_none() {
        match a.hot {
            links::LINK if a.links.frozen => Some(("Unlinked", "Ctrl+L")),
            links::LINK => Some(("Link", "Ctrl+L")),
            30 => Some(("New", "Ctrl+N")),
            31 => Some(("Copy", "Ctrl+C")),
            8 => Some(("Float result", "Ctrl+P")),
            1 => Some(("History", "")),

            _ => None,
        }
    } else {
        None
    };
    let backdrop = rgb(px.buf[58 * px.w + 108]);
    DrawIconEx(dc, 36, 34, mark, 48, 48, 0, null_mut(), DI_NORMAL);
    if let Some(name) = &a.links.rename {
        c.label(&format!("{name}|"), (46, 29, 64), 13, true, lit, 0)
    } else if let Some((name, key)) = hint {
        let alpha = (f.hint * 256.) as u32;
        let lift = ((1. - f.hint) * 3.).round() as i32;
        c.label(
            name,
            (48, if key.is_empty() { 29 } else { 21 } + lift, 61),
            13,
            true,
            mix(backdrop, t.text, alpha),
            0,
        );
        c.label(
            key,
            (48, 37 + lift, 61),
            12,
            false,
            mix(backdrop, t.muted, alpha),
            0,
        );
    } else {
        c.label(
            match a.page {
                2 => "Settings",
                4 => "Shortcuts",
                0 if !a.links.join.is_null() && a.links.title.is_empty() => "Join on =",
                0 if !a.links.title.is_empty() => a.links.title.as_str(),
                _ => "Skysum",
            },
            (48, 29, if a.page == 0 { 62 } else { 120 }),
            15,
            true,
            t.text,
            0,
        );
    }
    if a.page == 4 {
        for (i, &(action, key)) in HELP.iter().enumerate() {
            let y = 81 + i as i32 * 34;
            c.label(action, (26, y, 152), 13, false, t.text, 0);
            c.label(key, (180, y, 114), 13, true, t.muted, DT_RIGHT);
        }
        c.label(
            "Ctrl+L Link   ·   F2 Rename   ·   Ctrl+, Settings",
            (16, 436, 288),
            13,
            false,
            t.muted,
            DT_CENTER,
        );
        return;
    }
    if a.page == 3 {
        for (i, s) in [
            "Open calculator",
            "New calculator",
            "Settings",
            "Quit Skysum",
        ]
        .iter()
        .enumerate()
        {
            c.label(
                s,
                (50, if i == 3 { h - 26 } else { 69 + i as i32 * 34 }, 200),
                13,
                false,
                t.text,
                0,
            )
        }
        if let Some(v) = a.offer {
            c.label("Update available", (50, 173, 164), 13, true, t.text, 0);
            c.label(
                &format!("v{v}"),
                (216, 173, 77),
                12,
                false,
                t.muted,
                DT_RIGHT,
            );
        }
        c.label("Ctrl+,", (223, 137, 70), 12, false, t.muted, DT_RIGHT);
        c.label("Ctrl+N", (223, 103, 70), 12, false, t.muted, DT_RIGHT);
        return;
    }
    if a.page == 2 {
        c.label("Theme", (26, 78, 150), 13, true, t.text, 0);
        if a.hot == SHORTCUTS || a.focus == SHORTCUTS {
            c.label(
                "Shortcuts   F1",
                (180, 78, 112),
                12,
                false,
                t.muted,
                DT_RIGHT,
            )
        }
        for (i, name) in THEMES.iter().enumerate() {
            c.label(
                name,
                (22 + i as i32 * 69, 110, 68),
                13,
                i == theme,
                if i == theme { on_accent } else { t.text },
                DT_CENTER,
            )
        }
        c.label("Transparency", (26, 152, 190), 13, false, t.text, 0);
        c.label(
            &format!("{strength}%"),
            (220, 152, 72),
            13,
            true,
            t.muted,
            DT_RIGHT,
        );
        c.label("Monochrome", (26, 217, 206), 13, false, t.text, 0);
        c.label(
            if a.failed {
                "Startup change failed"
            } else {
                "Start with Windows"
            },
            (26, 275, 210),
            13,
            false,
            if a.failed { error } else { t.text },
            0,
        );
        c.label(
            "Check daily for updates",
            (26, 317, 220),
            13,
            false,
            t.text,
            0,
        );
        let ready = updates.available.is_some() && !updates.failed;
        px.symbol(
            if ready { update::GET } else { update::CHECK },
            39.,
            380.,
            1.,
            ink(update::CHECK),
            active(update::CHECK),
        );
        px.icon(history::NEXT, 278., 380., 0.8, t.muted);
        c.label(
            if updates.installing {
                "Updating…"
            } else if updates.busy {
                "Checking…"
            } else if ready {
                "Update available"
            } else {
                "Check for updates"
            },
            (60, 370, 204),
            13,
            true,
            t.text,
            0,
        );
        c.label(&updates.subtitle(), (60, 389, 210), 12, false, t.muted, 0);
        c.label(
            concat!("v", env!("CARGO_PKG_VERSION")),
            (20, 444, 80),
            12,
            false,
            t.muted,
            0,
        );
        c.label("Quit", (146, 444, 40), 13, false, t.text, DT_CENTER);
        c.label("Back", (241, 444, 44), 13, false, t.text, DT_CENTER);
        return;
    }
    let single = !a.done
        && !a
            .expr
            .trim_start_matches('-')
            .contains(['+', '-', '*', '/', '%', '(', ')'])
        && message.is_none();
    let exp = if single {
        String::new()
    } else {
        format!(
            "{}{}",
            pretty(&a.expr),
            if a.done && result.is_ok() { " =" } else { "" }
        )
    };
    let len = exp.chars().count();
    let end = len - a.scroll.min(len.saturating_sub(24));
    let start = end.saturating_sub(24);
    let shown = format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        exp.chars()
            .skip(start)
            .take(end - start)
            .collect::<String>(),
        if end < len { "…" } else { "" }
    );
    c.label(
        &shown,
        (21, 72, 276),
        if len > 23 { 14 } else { 17 },
        false,
        if a.done { t.hint } else { t.muted },
        DT_RIGHT,
    );
    if let Some(problem) = message {
        c.label(
            problem.message(),
            (54, 116, 242),
            if problem == Problem::Paste { 15 } else { 17 },
            true,
            error,
            DT_RIGHT,
        );
    } else {
        let val = if !a.done {
            pretty(a.entry())
        } else if let Ok(n) = result {
            pretty(&number(n))
        } else {
            "…".to_owned()
        };
        let size = amount_size(&val, 239, 48);
        let y = 114 + (f.lift * 4.).round() as i32;
        let dy = (f.digit * 3.).round() as i32;
        if dy > 0 && single && val.ends_with(|c: char| c.is_ascii_digit()) {
            let edge = 594 - (size as f32 * 1.1).round() as i32;
            let saved = SaveDC(dc);
            IntersectClipRect(dc, 0, 0, edge, 320);
            c.label(&val, (55, y, 242), size, false, t.text, DT_RIGHT);
            RestoreDC(dc, saved);
            let saved = SaveDC(dc);
            IntersectClipRect(dc, edge, 0, 640, 320);
            c.label(&val, (55, y + dy, 242), size, false, t.text, DT_RIGHT);
            RestoreDC(dc, saved);
        } else {
            c.label(
                &val,
                (55, y + if single { 0 } else { dy.min(1) }, 242),
                size,
                false,
                t.text,
                DT_RIGHT,
            )
        }
    }
    for (id, x, y, sz, col) in labels {
        if !matches!(id, 10 | 12 | 13 | 17 | 21 | 25 | 26 | 29) {
            let key = KEYS[(id - 10) as usize];
            let size = if id == 11 { 18. } else { 24. };
            c.label(
                key,
                (x as i32 - 31, y.round() as i32 - 1, 62),
                (size * sz).round() as i32,
                false,
                col,
                DT_CENTER,
            )
        }
    }
}
#[test]
fn monochrome() {
    for t in [LIGHT, DARK] {
        for c in [t.text, t.hint, t.muted, t.surface, t.bg] {
            assert_eq!(c, (c & 255) * 0x10101)
        }
    }
}

#[test]
fn glass_response() {
    let g = glass::Glass {
        w: 2,
        h: 2,
        data: vec![[26, 25, 24], [230, 148, 129], [26, 25, 24], [230, 148, 129]],
    };
    let sample = |v, mono| {
        let mut buf = vec![0; 200];
        Raster {
            dirty: Rows::ALL,
            buf: &mut buf,
            w: 20,
        }
        .background(&g, DARK, false, false, v, mono);
        buf
    };
    let solid = sample(0, false);
    assert_eq!(solid[0], solid[19]);
    let glass = sample(65, false);
    assert_ne!(glass[0], glass[19]);
    let mono = sample(65, true);
    assert_ne!(mono[0], mono[19]);
    assert!(mono.iter().all(|&n| n == (n & 255) * 0x10101));
    assert!(sample(90, true)[19] > sample(30, true)[19]);
}

#[test]
fn pill_actions_stay_outside_resting_number() {
    for n in ["1", "1721.5", "-999999999999.123456789"] {
        let mut p = Panel {
            pair: Some((String::new(), n.into())),
            ..Default::default()
        };
        p.motion.reduced = true;
        let [left, _, width, height] = pill_rect(&p, p.motion.frame(0.), [0, 0, PW, PH]);
        assert_eq!(height, 36);
        p.motion.expand(true, 0.);
        let [x, _, w, h] = pill_rect(&p, p.motion.frame(0.), [0, 0, PW, PH]);
        assert_eq!(h, 40);
        assert_eq!(x * 2 + w, PW);
        assert_eq!(hit(&p, x + 20, 20), 31);
        assert_eq!(hit(&p, x + w - 20, 20), 3);
        for at in left..left + width {
            assert_eq!(hit(&p, at, 20), 9);
        }
    }
}

fn close_ink(light: bool, hot: f32) -> u32 {
    mix(
        rgb(if light { 0xb5232c } else { 0xff726e }),
        rgb(if light { 0x91121e } else { 0xffa09b }),
        (hot * 256.) as u32,
    )
}
#[test]
fn pill_cross_is_red_in_dib() {
    for light in [false, true] {
        for hot in [0., 0.5, 1.] {
            let mut buf = vec![if light { 0xffffff } else { 0 }; 80 * 80];
            Raster {
                dirty: Rows::ALL,
                buf: &mut buf,
                w: 80,
            }
            .icon(3, 20., 20., 0.87, close_ink(light, hot));
            let c = buf[40 * 80 + 40];
            let red = (c >> 16) & 255;
            assert!(red > (c & 255) + 60 && red > ((c >> 8) & 255) + 60, "{c:x}");
        }
    }
}

#[test]
fn same_glass_for_panel_and_result() {
    let g = glass::Glass {
        w: 2,
        h: 2,
        data: vec![[0, 0, 0], [0, 0, 255], [0, 255, 0], [255, 255, 255]],
    };
    for (light, oled) in [(false, false), (true, false), (false, true)] {
        for n in [0, 25, 50, 65, 75, 100] {
            let sample = |w: usize, h: usize| {
                let mut buf = vec![0; w * h];
                Raster {
                    dirty: Rows::ALL,
                    buf: &mut buf,
                    w,
                }
                .background(
                    &g,
                    if light { LIGHT } else { DARK },
                    light,
                    oled,
                    n,
                    false,
                );
                let mut points = [
                    0u32,
                    w as u32 / 2,
                    (w * h / 2) as u32,
                    (w * h / 2 + w / 2) as u32,
                ]
                .map(|i| buf[i as usize] | 0xff000000);
                glass::transmit(&mut points, n, light, oled);
                points
            };
            let big = sample(640, 940);
            assert_eq!(big, sample(512, 80));
            for c in big {
                assert_eq!(c >> 24, 255 - (if oled { 74 } else { 105 }) * n / 100);
            }
        }
    }
}
