//! A physical-pixel edge and soft shadow for the Win32 layered window.
//! GDI only produces RGB. Resolve coverage after resampling, at native DPI.
use super::*;
pub fn inset(dpi: i32) -> i32 {
    (24 * dpi / 96).max(1)
}
pub unsafe fn body(hwnd: HWND) -> RECT {
    let mut r = zeroed();
    GetWindowRect(hwnd, &mut r);
    let m = panel(hwnd, |p| p.margin).unwrap_or(0);
    r.left += m;
    r.right -= m;
    r.top += m;
    r.bottom -= m;
    r
}
fn distance(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let a = (x - w * 0.5).abs() - w * 0.5 + r;
    let b = (y - h * 0.5).abs() - h * 0.5 + r;
    if a <= 0. || b <= 0. {
        a.max(b) - r
    } else {
        (a * a + b * b).sqrt() - r
    }
}
pub fn inside(x: i32, y: i32, w: i32, h: i32, pill: bool) -> bool {
    let r = if pill {
        h as f32 * 0.5
    } else {
        w as f32 * 12. / 320.
    };
    distance(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32, r) <= 0.
}
#[cfg(test)]
pub fn compose(data: &mut [u32], w: i32, h: i32, m: i32, pill: bool, light: bool, clip: RECT) {
    compose_at(
        data,
        (w + 2 * m) as usize,
        [m, m, w, h],
        m,
        pill,
        light,
        clip,
    )
}
pub fn compose_at(
    data: &mut [u32],
    stride: usize,
    [left, top, w, h]: [i32; 4],
    m: i32,
    pill: bool,
    light: bool,
    clip: RECT,
) {
    let scale = m as f32 / 24.;
    let radius = if pill { h as f32 / 2. } else { 12. * scale };
    let corner = radius.ceil() as i32 + 2;
    let mut falloff = [0u8; 193];
    for (i, a) in falloff.iter_mut().enumerate() {
        let v = i as f32 / 8.;
        *a = (70. * (1. - v / 24.).max(0.).powi(3)) as u8;
    }
    // Below both top corners the outside shadow is identical on each
    // scanline. Keep a reference to one row, never an extra bitmap.
    let mut sides: Option<(&[u32], &[u32])> = None;
    for (j, row) in data.chunks_exact_mut(stride).enumerate() {
        let y = j as i32 - top;
        let fy = y as f32 + 0.5;
        let margin = if y >= corner && y < h - corner {
            2
        } else {
            corner
        };
        let (a, b) = if y >= 2 && y < h - 2 {
            let start = (left + margin).clamp(0, stride as i32);
            let end = (left + w - margin).clamp(start, stride as i32);
            (start as usize, end as usize)
        } else {
            (0, 0)
        };
        for px in &mut row[a..b] {
            *px |= 0xff000000;
        }
        let straight = fy >= radius + 5. * scale
            && fy < h as f32 - radius
            && y >= clip.top
            && y < clip.bottom
            && left >= 0
            && left + w <= stride as i32
            && a > 0;
        let (start, end) = if let Some((l, r)) = sides.filter(|_| straight) {
            row[..l.len()].copy_from_slice(l);
            row[stride - r.len()..].copy_from_slice(r);
            (l.len(), stride - r.len())
        } else {
            (0, stride)
        };
        for i in (start..a).chain(b..end) {
            let px = &mut row[i];
            let x = i as i32 - left;
            let fx = x as f32 + 0.5;
            let d = distance(fx, fy, w as f32, h as f32, radius);
            let cover = (0.5 - d).clamp(0., 1.);
            let mut shade = 0.;
            if cover < 1. && x >= clip.left && x < clip.right && y >= clip.top && y < clip.bottom {
                let sd = distance(fx, fy - scale * 5., w as f32, h as f32, radius).max(0.);
                shade = falloff[((sd * 8. / scale) as usize).min(192)] as f32;
                shade += (1. - d.abs()).max(0.) * 52.;
            }
            if cover == 0. {
                *px = (shade.round() as u32) << 24;
                continue;
            }
            let a = (cover * 255. + (1. - cover) * shade).round() as u32;
            let line = (d + 1.5).clamp(0., 1.) * if light { 0.08 } else { 0.12 };
            let ink = if light { 0. } else { 255. };
            let color = *px;
            *px = a << 24;
            for shift in [0, 8, 16] {
                let c = ((color >> shift) & 255) as f32;
                *px |= ((((c + (ink - c) * line) * cover).round() as u32).min(a)) << shift;
            }
        }
        if straight && sides.is_none() {
            sides = Some((&row[..left as usize], &row[(left + w) as usize..]));
        }
    }
}

pub struct Layout {
    pub rect: [i32; 4],
    pub crop: [i32; 4],
    pub clip: RECT,
    pub margin: i32,
}
/// Reuse already composited pixels only when the row boundaries map to
/// exact device pixels and the window is stationary. Clipped shadows use
/// coordinates relative to the full panel, even when composing one band.
pub unsafe fn composite(
    canvas: &mut Scratch,
    Layout {
        rect,
        crop,
        clip,
        margin: m,
    }: Layout,
    pill: bool,
    style: ui::Appearance,
    dirty: Rows,
) -> bool {
    let src = &mut canvas.source;
    let out = &mut canvas.target;
    let (tw, th) = (out.w, out.h);
    let [left, top, dw, dh] = rect;
    let sw = src.w as usize;
    let stride = tw as usize;
    let transmit =
        |pixels: &mut [u32]| glass::transmit(pixels, style.strength, style.light, style.theme == 3);
    if dirty != Rows::ALL
        && !pill
        && m == left
        && m == top
        && dw * H == dh * W
        && matches!(dw, 320 | 480 | 640)
        && th == dh + 2 * m
        && src.h == 2 * H
        && sw == 2 * W as usize
    {
        for (start, end) in dirty.spans() {
            let y = start as i32 * dh / H;
            let height = (end - start) as i32 * dh / H;
            let src = &src.pixels()[start * 2 * sw..end * 2 * sw];
            let band =
                &mut out.pixels()[(m + y) as usize * stride..(m + y + height) as usize * stride];
            if !resample::draw(src, sw, band, stride, [m, 0, dw, height]) {
                return false;
            }
            compose_at(band, stride, [m, -y, dw, dh], m, false, style.light, clip);
            transmit(band);
        }
        return true;
    }
    if !resample::draw(src.pixels(), sw, out.pixels(), stride, rect) {
        SetStretchBltMode(out.dc, HALFTONE);
        SetBrushOrgEx(out.dc, 0, 0, null_mut());
        if StretchBlt(
            out.dc, left, top, dw, dh, src.dc, 0, 0, src.w, src.h, SRCCOPY,
        ) == 0
        {
            return false;
        }
        GdiFlush();
    }
    let pixels = out.pixels();
    compose_at(pixels, stride, crop, m, pill, style.light, clip);
    transmit(pixels);
    true
}

pub unsafe fn show(
    hwnd: HWND,
    r: RECT,
    canvas: &mut Scratch,
    pill: bool,
    style: ui::Appearance,
    frame: motion::Frame,
    dirty: Rows,
) -> bool {
    let m = panel(hwnd, |p| p.margin).unwrap_or(0);
    let (tw, th) = (canvas.target.w, canvas.target.h);
    let (w, h) = (tw - 2 * m, th - 2 * m);
    if m <= 0 || w <= 0 || h <= 0 {
        return false;
    }
    let rect = frame.rect_px(w, h, m);
    let crop = panel(hwnd, |p| ui::pill_rect(p, frame, rect)).unwrap_or(rect);
    let (work, _) = area(POINT {
        x: r.left + tw / 2,
        y: r.top + th / 2,
    });
    let clip = RECT {
        left: work.left - r.left - crop[0],
        top: work.top - r.top - crop[1],
        right: work.right - r.left - crop[0],
        bottom: work.bottom - r.top - crop[1],
    };
    if !composite(
        canvas,
        Layout {
            rect,
            crop,
            clip,
            margin: m,
        },
        pill,
        style,
        dirty,
    ) {
        return false;
    }
    let dc = canvas.target.dc;
    let blend = BLENDFUNCTION {
        BlendOp: 0,
        BlendFlags: 0,
        SourceConstantAlpha: (frame.show * 255.).round() as u8,
        AlphaFormat: 1,
    };
    UpdateLayeredWindow(
        hwnd,
        null_mut(),
        &POINT {
            x: r.left,
            y: r.top,
        },
        &SIZE { cx: tw, cy: th },
        dc,
        &POINT { x: 0, y: 0 },
        0,
        &blend,
        ULW_ALPHA,
    ) != 0
}
#[test]
fn corners() {
    for dpi in [96, 120, 144, 168, 192, 240, 288] {
        for (width, height) in [(320, 470), (320, 214), (320, 252), (PW, PH)] {
            let (w, h, m) = (width * dpi / 96, height * dpi / 96, inset(dpi));
            let stride = (w + 2 * m) as usize;
            let mut buf = vec![0xffffff; stride * (h + 2 * m) as usize];
            compose(
                &mut buf,
                w,
                h,
                m,
                width == 256,
                false,
                RECT {
                    left: -m,
                    top: -m,
                    right: w + m,
                    bottom: h + 10,
                },
            );
            let at = |x: i32, y: i32| buf[(y + m) as usize * stride + (x + m) as usize];
            assert_eq!(at(w / 2, h / 2), 0xffffffff);
            assert_eq!(at(w / 2, h + 11), 0);
            assert!(!inside(0, 0, w, h, width == 256));
            let mut partial = 0;
            for y in 0..h.min(2 * m) {
                for x in 0..m * 2 {
                    let p = at(x, y);
                    assert_eq!(p, at(w - x - 1, y));
                    assert!(p & 255 <= p >> 24);
                    if p >> 24 < 255 && p & 255 > 0 {
                        partial += 1
                    }
                }
            }
            assert!(partial > 5);
        }
    }
}
