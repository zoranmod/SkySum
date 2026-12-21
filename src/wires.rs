//! Short-lived, click-through curved links. Only the small operator buttons
//! accept input. No desktop-sized bitmap, polling hook or permanent timer.
use super::*;
pub const TIMER: usize = 103;
pub const CLICK: u32 = WM_APP + 38;
type XY = (i32, i32);
#[derive(Default)]
struct Layer {
    dest: HWND,
    parts: Vec<HWND>,
    buttons: Vec<(HWND, HWND)>,
    expires: f64,
    pulse: Option<(HWND, Curve, f64, i32)>,
    rects: Vec<[i32; 4]>,
}
thread_local! {static ACTIVE:RefCell<Layer>=RefCell::new(Layer::default());}
#[derive(Clone, Copy)]
struct Curve {
    a: XY,
    b: XY,
    vertical: bool,
}
impl Curve {
    fn at(self, t: f32) -> XY {
        let (x, y) = self.point(t);
        (x.round() as i32, y.round() as i32)
    }
    fn point(self, t: f32) -> (f32, f32) {
        let k = t * t * (3. - 2. * t);
        let q = t;
        let (x, y) = if self.vertical { (k, q) } else { (q, k) };
        (
            self.a.0 as f32 + (self.b.0 - self.a.0) as f32 * x,
            self.a.1 as f32 + (self.b.1 - self.a.1) as f32 * y,
        )
    }
    fn new(r: [i32; 4], d: [i32; 4], fraction: f32) -> Self {
        let [x, y, w, h] = r;
        let [u, v, m, n] = d;
        let vertical = y >= v + n || y + h <= v;
        let f = 0.15 + 0.7 * fraction;
        let (a, b) = if vertical {
            (
                (x + w / 2, if y >= v + n { y } else { y + h }),
                (
                    u + (m as f32 * f) as i32,
                    if y >= v + n { v + n } else { v },
                ),
            )
        } else {
            (
                (if x > u { x } else { x + w }, y + h / 2),
                (if x > u { u + m } else { u }, v + (n as f32 * f) as i32),
            )
        };
        Self { a, b, vertical }
    }
}
unsafe fn rect(h: HWND) -> [i32; 4] {
    let r = edge::body(h);
    [r.left, r.top, r.right - r.left, r.bottom - r.top]
}
unsafe extern "system" fn button(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            return 1;
        }
        WM_LBUTTONUP => {
            PostMessageW(state(|a| a.main), CLICK, h as usize, 0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, msg, w, l)
}
unsafe fn layer(pos: XY, b: &glass::Bitmap, interactive: bool) -> HWND {
    let h = CreateWindowExW(
        WS_EX_LAYERED
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_TOPMOST
            | if interactive { 0 } else { WS_EX_TRANSPARENT },
        windows_sys::w!("STATIC"),
        std::ptr::null(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        GetModuleHandleW(std::ptr::null()),
        null_mut(),
    );
    if h.is_null() {
        return h;
    }
    if interactive {
        SetWindowLongPtrW(h, GWLP_WNDPROC, button as *const () as isize);
    }
    let blend = BLENDFUNCTION {
        BlendOp: 0,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: 1,
    };
    if UpdateLayeredWindow(
        h,
        null_mut(),
        &POINT { x: pos.0, y: pos.1 },
        &SIZE { cx: b.w, cy: b.h },
        b.dc,
        &POINT { x: 0, y: 0 },
        0,
        &blend,
        ULW_ALPHA,
    ) == 0
    {
        DestroyWindow(h);
        return null_mut();
    }
    ShowWindow(h, SW_SHOWNOACTIVATE);
    h
}
fn pixel(rgb: u32, a: u32) -> u32 {
    (a << 24)
        | (((rgb >> 16) * a / 255) << 16)
        | ((((rgb >> 8) & 255) * a / 255) << 8)
        | ((rgb & 255) * a / 255)
}
unsafe fn disc(pt: XY, r: i32, op: Option<usize>, mono: bool) -> HWND {
    let w = 2 * r + 2;
    let Some(mut b) = glass::Bitmap::new(null_mut(), w, w) else {
        return null_mut();
    };
    let data = b.pixels();
    for y in 0..w {
        for x in 0..w {
            let u = (x - r) as f32;
            let v = (y - r) as f32;
            let d = u.hypot(v);
            let edge = r as f32 - d;
            let ink = if mono { 0xf2f2f2 } else { 0xadd2ff };
            let fill = if mono { 0x282828 } else { 0x20314a };
            let a = (edge + 0.5).clamp(0., 1.);
            let c = if let Some(id) = op {
                let s = r as f32;
                let (i, j) = (u.abs() / s, v.abs() / s);
                let mark = match id {
                    0 => i.min(j) < 0.066 && i.max(j) < 0.43,
                    1 => j < 0.066 && i < 0.43,
                    2 => (i - j).abs() < 0.09 && i.max(j) < 0.33,
                    _ => j < 0.06 && i < 0.43 || i.hypot(j - 0.29) < 0.075,
                };
                pixel(
                    if mark || edge < 1.2 { ink } else { fill },
                    (a * 255.) as u32,
                )
            } else {
                pixel(
                    ink,
                    ((1. - d / r as f32).clamp(0., 1.).powi(2) * 255.) as u32,
                )
            };
            data[(y * w + x) as usize] = c;
        }
    }
    layer((pt.0 - r, pt.1 - r), &b, op.is_some())
}
// Split long spans to keep temporary DIBs small even between displays.
unsafe fn line(c: Curve, scale: f32, mono: bool, parts: &mut Vec<HWND>) {
    let distance = (c.a.0 - c.b.0).abs().max((c.a.1 - c.b.1).abs());
    let chunks = 1 + distance / 880;
    for segment in 0..chunks {
        let lo = segment as f32 / chunks as f32;
        let hi = (segment + 1) as f32 / chunks as f32;
        let (a, b) = (c.at(lo), c.at(hi));
        let (x, y) = (a.0.min(b.0) - 6, a.1.min(b.1) - 6);
        let (w, h) = ((a.0 - b.0).abs() + 13, (a.1 - b.1).abs() + 13);
        let Some(mut bitmap) = glass::Bitmap::new(null_mut(), w, h) else {
            continue;
        };
        let data = bitmap.pixels();
        data.fill(0);
        let steps = 2 * (w + h);
        for i in 0..=steps {
            let (u, v) = c.point(lo + (hi - lo) * i as f32 / steps as f32);
            let (cx, cy) = (u.round() as i32, v.round() as i32);
            for dy in -4..=4 {
                for dx in -4..=4 {
                    let j = ((cy - y + dy) * w + cx - x + dx) as usize;
                    let d2 = ((cx + dx) as f32 - u).powi(2) + ((cy + dy) as f32 - v).powi(2);
                    let alpha = (((0.85 * scale + 0.55 - d2.sqrt()).clamp(0., 1.) * 175.)
                        + (16. - d2).max(0.) * 1.6) as u32;
                    if alpha > data[j] >> 24 {
                        data[j] = pixel(if mono { 0x999999 } else { 0x578fe4 }, alpha)
                    }
                }
            }
        }
        let part = layer((x, y), &bitmap, false);
        if !part.is_null() {
            parts.push(part)
        }
    }
}
pub unsafe fn clear() {
    let old = ACTIVE.with(|a| a.take());
    if old.dest.is_null() {
        return;
    }
    KillTimer(state(|a| a.main), TIMER);
    for h in old
        .parts
        .into_iter()
        .chain(old.buttons.into_iter().map(|b| b.0))
        .chain(old.pulse.map(|p| p.0))
    {
        if !h.is_null() {
            DestroyWindow(h);
        }
    }
}
pub unsafe fn clicked(h: HWND) {
    let pair = ACTIVE.with(|a| {
        let a = a.borrow();
        a.buttons.iter().find(|b| b.0 == h).map(|b| (a.dest, b.1))
    });
    if let Some((d, s)) = pair {
        if panel(d, |p| p.links.live.as_ref().is_some_and(|l| l.op >= 2)) == Some(true) {
            links::open(d, None)
        } else {
            links::flip(d, s)
        }
    }
}
pub unsafe fn show(dest: HWND, flash: Option<HWND>) {
    let Some(l) = panel(dest, |p| p.links.live.clone()).flatten() else {
        return;
    };
    if l.src.is_empty() || IsWindowVisible(dest) == 0 {
        return;
    }
    let rects: Vec<_> = std::iter::once(dest)
        .chain(l.src.iter().copied())
        .map(|h| rect(h))
        .collect();
    let unchanged = ACTIVE.with(|a| {
        let a = a.borrow();
        a.dest == dest && a.rects == rects
    });
    if unchanged && flash.is_none() {
        return;
    }
    clear();
    let d = rects[0];
    let scale = (GetDpiForWindow(dest) as f32 / 96.).clamp(1., 2.5);
    let (mono, main) = state(|a| (a.neutral, a.main));
    let mut scene = Layer {
        dest,
        expires: now() + 1800.,
        rects,
        ..Default::default()
    };
    let mut order = (0..l.src.len()).collect::<Vec<_>>();
    order.sort_by_key(|&i| scene.rects[i + 1][0]);
    let mut spots: Vec<XY> = vec![];
    for (rank, i) in order.into_iter().enumerate() {
        let src = l.src[i];
        let curve = Curve::new(
            scene.rects[i + 1],
            d,
            (rank as f32 + 0.5) / l.src.len() as f32,
        );
        line(curve, scale, mono, &mut scene.parts);
        let r = (14. * scale) as i32;
        let spot =
            [0.5, 0.32, 0.68, 0.18, 0.82]
                .into_iter()
                .map(|t| curve.at(t))
                .find(|&(x, y)| {
                    !scene.rects.iter().any(|&[u, v, w, h]| {
                        x > u - r && x < u + w + r && y > v - r && y < v + h + r
                    }) && spots
                        .iter()
                        .all(|&(u, v)| (x - u).abs().max((y - v).abs()) > 2 * r)
                });
        if let Some(pt) = spot {
            spots.push(pt);
            let op = if l.op >= 2 {
                if i == 0 {
                    continue;
                }
                l.op
            } else {
                usize::from(l.negative[i])
            };
            let mark = disc(pt, r, Some(op), mono);
            if !mark.is_null() {
                scene.buttons.push((mark, src))
            }
        }
        if flash == Some(src) && !motion::reduced() {
            let size = (11. * scale) as i32;
            let dot = disc(curve.a, size, None, mono);
            if !dot.is_null() {
                scene.pulse = Some((dot, curve, now(), size))
            }
        }
    }
    let interval = if scene.pulse.is_some() { 16 } else { 90 };
    ACTIVE.with(|a| a.replace(scene));
    if SetTimer(main, TIMER, interval, None) == 0 {
        clear()
    }
}
pub unsafe fn tick() {
    let (d, expires, pulse) = ACTIVE.with(|a| {
        let a = a.borrow();
        (a.dest, a.expires, a.pulse)
    });
    if d.is_null() {
        return;
    }
    let Some(l) = panel(d, |p| p.links.live.clone()).flatten() else {
        clear();
        return;
    };
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    let hover = WindowFromPoint(pt);
    let held = ACTIVE.with(|a| a.borrow().buttons.iter().any(|b| b.0 == hover)) || hover == d;
    if held {
        ACTIVE.with(|a| a.borrow_mut().expires = now() + 1200.)
    } else if now() > expires {
        clear();
        return;
    }
    let moved = ACTIVE.with(|a| {
        let a = a.borrow();
        !std::iter::once(d)
            .chain(l.src.iter().copied())
            .map(|id| rect(id))
            .eq(a.rects.iter().copied())
    });
    if moved {
        show(d, None);
        return;
    }
    if let Some((dot, c, start, r)) = pulse {
        let t = ((now() - start) / 450.) as f32;
        if t >= 1. {
            ACTIVE.with(|a| a.borrow_mut().pulse = None);
            DestroyWindow(dot);
            SetTimer(state(|a| a.main), TIMER, 90, None);
        } else {
            let (x, y) = c.at(t);
            SetWindowPos(
                dot,
                null_mut(),
                x - r,
                y - r,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE,
            );
        }
    }
}

pub unsafe fn smoke_button(dest: HWND, source: HWND) {
    let (parts, button) = ACTIVE.with(|a| {
        let a = a.borrow();
        assert_eq!(a.dest, dest);
        (
            a.parts.clone(),
            a.buttons.iter().find(|b| b.1 == source).map(|b| b.0),
        )
    });
    assert!(!parts.is_empty());
    for h in parts {
        assert_ne!(GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT, 0)
    }
    if let Some(b) = button {
        SendMessageW(b, WM_LBUTTONUP, 0, 0);
        let mut msg = zeroed();
        assert_ne!(
            PeekMessageW(&mut msg, state(|a| a.main), CLICK, CLICK, PM_REMOVE),
            0
        );
        DispatchMessageW(&msg);
    } else {
        links::flip(dest, source)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoints_and_negative_monitor_coordinates() {
        for r in [
            [-3800, 840, 640, 940],
            [900, -620, 320, 470],
            [330, 10, 320, 470],
        ] {
            let c = Curve::new(r, [0, 0, 256, 40], 0.5);
            assert_eq!(c.at(0.), c.a);
            assert_eq!(c.at(1.), c.b);
            for i in 0..=100 {
                let (x, y) = c.at(i as f32 / 100.);
                assert!((c.a.0.min(c.b.0)..=c.a.0.max(c.b.0)).contains(&x));
                assert!((c.a.1.min(c.b.1)..=c.a.1.max(c.b.1)).contains(&y))
            }
        }
    }
}
