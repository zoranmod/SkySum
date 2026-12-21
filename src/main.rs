#![windows_subsystem = "windows"]
mod calc;
mod clipboard;
mod damage;
mod edge;
mod edit;
#[cfg(feature = "film")]
mod film;
mod glass;
mod history;
mod instance;
mod links;
mod motion;
mod paste;
mod resample;
mod ui;
mod update;
mod wires;
use calc::*;
use damage::{Rows, Scratch};
use motion::now;
use std::{
    cell::RefCell,
    collections::HashMap,
    mem::{size_of, zeroed},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{DataExchange::*, LibraryLoader::*, Memory::*, Registry::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
const W: i32 = 320;
const H: i32 = 470;
const PW: i32 = 256;
const PH: i32 = 40;
const BUTTON_CHARS: &str = "%cb/789*456-123+n0.=";
const SHORTCUTS: i32 = 55;
const SLIDER: i32 = 47;
const TRAY: u32 = WM_APP + 1;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn reg(key: &str, name: &str) -> Option<u32> {
    let mut n = 0u32;
    let mut size = 4;
    (RegGetValueW(
        HKEY_CURRENT_USER,
        wide(key).as_ptr(),
        wide(name).as_ptr(),
        RRF_RT_REG_DWORD,
        null_mut(),
        (&mut n as *mut u32).cast(),
        &mut size,
    ) == 0)
        .then_some(n)
}
unsafe fn light(name: &str) -> bool {
    reg(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        name,
    ) == Some(1)
}
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const PREF: &str = r"Software\Skysum";
unsafe fn startup(set: Option<bool>) -> bool {
    let key = wide(RUN);
    let name = wide("Skysum");
    if let Some(on) = set {
        if !on {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) == 0;
        }
        let Ok(path) = std::env::current_exe() else {
            return false;
        };
        let cmd = wide(&format!("\"{}\" --tray", path.display()));
        return RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            cmd.as_ptr().cast(),
            cmd.len() as u32 * 2,
        ) == 0;
    }
    let mut len = 0;
    RegGetValueW(
        HKEY_CURRENT_USER,
        key.as_ptr(),
        name.as_ptr(),
        RRF_RT_REG_SZ,
        null_mut(),
        null_mut(),
        &mut len,
    ) == 0
}

const LAUNCH: u32 = WM_APP + 2;
const ANIMATE: usize = 12;
const RETRY: usize = 13;
const TIP: usize = 14;
const COPIED: usize = 15;
const NOTICE: usize = 16;
const REFLOW: usize = 17;
#[derive(Default)]
struct App {
    updates: update::Manager,
    zoom: i32,
    scratch: Option<Scratch>,
    main: HWND,
    menu: HWND,
    last: HWND,
    icons: [HICON; 3],
    panels: HashMap<HWND, Panel>,
    theme: usize,
    system_light: bool,
    strength: u32,
    neutral: bool,
    start: bool,
    taskbar: u32,
    modern: bool,
    retries: u8,
    testing: bool,
}
#[derive(Default)]
struct Panel {
    links: links::Data,
    offer: Option<update::Version>,
    notes: Vec<String>,
    resize: Option<Resize>,
    expr: String,
    done: bool,
    edits: edit::Edits,
    notice: Option<Problem>,
    return_page: i32,
    sliding: bool,
    drag_start: Option<(i32, i32)>,
    copied: bool,
    history: history::History,
    book: history::View,
    page: i32,
    failed: bool,
    scroll: usize,
    pair: Option<(String, String)>,
    hot: i32,
    focus: i32,
    motion: motion::Motion,
    glass: glass::Glass,
    origin: Option<POINT>,
    margin: i32,
}
thread_local! {static STATE:RefCell<App>=RefCell::new(App::default());}
fn state<T>(f: impl FnOnce(&mut App) -> T) -> T {
    STATE.with(|a| f(&mut a.borrow_mut()))
}
impl Panel {
    fn size(&self) -> (i32, i32) {
        if self.pair.is_some() {
            (PW, PH)
        } else if self.page == 3 {
            (W, if self.offer.is_some() { 252 } else { 214 })
        } else {
            (W, H)
        }
    }
    fn calculator(&self) -> bool {
        self.pair.is_none() && self.page == 0
    }
    fn copy_text(&self, expression: bool) -> Result<String, Problem> {
        let text = match (&self.pair, expression) {
            (Some((e, _)), true) => e.clone(),
            (Some((_, n)), false) => n.clone(),
            (None, true) if !self.expr.is_empty() => self.expr.clone(),
            (None, false) if !self.done => self.entry().trim_end_matches('%').to_owned(),
            _ => number(self.result()?),
        };
        Ok(text.replace('.', ","))
    }
}
unsafe fn copy(h: HWND, expression: bool) {
    KillTimer(h, TIP);
    let Some(result) = panel(h, |p| p.copy_text(expression)) else {
        return;
    };
    let written = result.and_then(|s| clipboard::write(h, &s));
    panel(h, |p| {
        p.copied = written.is_ok();
        p.motion.hint = None;
        p.motion.check = written.is_ok().then(now);
        p.notice = written.err();
    });
    if written.is_ok() {
        SetTimer(h, COPIED, 850, None);
    }
}
unsafe fn paste_into(h: HWND) {
    if panel(h, |p| p.calculator()) == Some(true) {
        let parsed = clipboard::read(h);
        panel(h, |p| p.paste(parsed));
        refresh(h);
    }
}
unsafe fn area(pt: POINT) -> (RECT, i32) {
    let m = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(m, &mut info) == 0 {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            (&mut info.rcWork as *mut RECT).cast(),
            0,
        );
    }
    let (mut x, mut y) = (96, 96);
    GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    (info.rcWork, if x > 0 { x as i32 } else { 96 })
}
fn panel<R>(h: HWND, f: impl FnOnce(&mut Panel) -> R) -> Option<R> {
    state(|a| a.panels.get_mut(&h).map(f))
}
unsafe fn tray(action: u32) {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = state(|a| a.main);
    n.uID = 1;
    if action == NIM_DELETE {
        Shell_NotifyIconW(action, &n);
        return;
    }
    let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
    let resource = if light("SystemUsesLightTheme") {
        3usize
    } else {
        2
    };
    n.hIcon = LoadImageW(
        GetModuleHandleW(null_mut()),
        resource as _,
        IMAGE_ICON,
        size,
        size,
        0,
    );
    if n.hIcon.is_null() {
        n.hIcon = state(|a| a.icons[resource - 1])
    }
    let tip = wide("Skysum  ·  Click to toggle  ·  Shift+click for a new calculator");
    n.szTip[..tip.len()].copy_from_slice(&tip);
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    n.uCallbackMessage = TRAY;
    let ok = Shell_NotifyIconW(action, &n) != 0
        || Shell_NotifyIconW(
            if action == NIM_ADD {
                NIM_MODIFY
            } else {
                NIM_ADD
            },
            &n,
        ) != 0;
    if n.hIcon != state(|a| a.icons[resource - 1]) {
        DestroyIcon(n.hIcon);
    }
    if ok {
        n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let modern = Shell_NotifyIconW(NIM_SETVERSION, &n) != 0;
        state(|a| {
            a.modern = modern;
            a.retries = 0
        });
        KillTimer(n.hWnd, RETRY);
    } else if state(|a| {
        a.retries = a.retries.saturating_add(1);
        a.retries < 10
    }) {
        SetTimer(n.hWnd, RETRY, 1200, None);
    } else {
        KillTimer(n.hWnd, RETRY);
        if IsWindowVisible(n.hWnd) == 0 {
            launch(n.hWnd)
        }
    }
}
unsafe fn icon_point(h: HWND) -> POINT {
    let id = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: h,
        uID: 1,
        guidItem: zeroed(),
    };
    let mut r: RECT = zeroed();
    if Shell_NotifyIconGetRect(&id, &mut r) >= 0 && r.right > r.left && r.bottom > r.top {
        return POINT {
            x: (r.left + r.right) / 2,
            y: r.top,
        };
    }
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    let (r, _) = area(pt);
    POINT {
        x: r.right - 16,
        y: r.bottom,
    }
}
unsafe fn window(name: &str, mut p: Panel) -> HWND {
    if p.calculator() {
        if let Some(shared) = state(|a| a.panels.get(&a.main).map(|p| p.history.clone())) {
            p.history = shared;
        }
    }
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
        wide(class_name()).as_ptr(),
        wide(name).as_ptr(),
        WS_POPUP,
        0,
        0,
        W,
        H,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null_mut()),
        null_mut(),
    );
    if !h.is_null() {
        state(|a| a.panels.insert(h, p));
    }
    h
}
unsafe fn refresh(h: HWND) {
    let Some((active, feedback)) = panel(h, |p| (p.motion.frame(now()).busy, p.notice.is_some()))
    else {
        return;
    };
    if active {
        SetTimer(h, ANIMATE, 15, None);
    }
    if feedback {
        SetTimer(h, NOTICE, 1900, None);
    }
    InvalidateRect(h, null_mut(), 0);
}
unsafe fn finish(h: HWND) {
    links::highlight(h, false);
    links::closed(h);
    update::cancel_prompt(h);
    Scratch::discard(h);
    KillTimer(h, COPIED);
    KillTimer(h, NOTICE);
    KillTimer(h, ANIMATE);
    KillTimer(h, TIP);
    if state(|a| a.main == h || a.menu == h) {
        ShowWindow(h, SW_HIDE);
        panel(h, |p| {
            p.glass = Default::default();
            p.motion = Default::default();
            p.copied = false;
            p.notice = None;
            p.hot = -1;
            p.focus = 0;
            p.motion.hint = None;
        });
    } else {
        state(|a| {
            a.panels.remove(&h);
            if a.last == h {
                a.last = a.main
            }
        });
        DestroyWindow(h);
    }
}
unsafe fn hide(h: HWND) {
    if IsWindowVisible(h) == 0 {
        return;
    }
    if panel(h, |p| {
        if !p.motion.closing {
            p.motion.closing = true;
            p.motion.appear = Some(now())
        }
        p.motion.reduced
    })
    .unwrap_or(true)
    {
        finish(h)
    } else {
        SetTimer(h, ANIMATE, 15, None);
    }
}
unsafe fn tick(h: HWND) {
    let Some(f) = panel(h, |p| p.motion.frame(now())) else {
        return;
    };
    if f.closing && f.show <= 0. {
        finish(h);
        return;
    }
    if !f.busy {
        KillTimer(h, ANIMATE);
    }
    InvalidateRect(h, null_mut(), 0);
}
fn constrain(x: i32, y: i32, w: i32, h: i32, work: RECT, g: i32) -> (i32, i32) {
    // Keep both sides padded where possible, but never force the title
    // off screen when the monitor's work area is unusually small.
    let fit = |v: i32, start: i32, end: i32, dim: i32| {
        let padding = g.min((end - start - dim).max(0) / 2);
        v.clamp(start + padding, (end - dim - padding).max(start))
    };
    (
        fit(x, work.left, work.right, w),
        fit(y, work.top, work.bottom, h),
    )
}
unsafe fn backdrop(x: i32, y: i32, w: i32, h: i32) -> glass::Glass {
    if state(|a| a.strength) == 0 {
        return glass::Glass::default();
    }
    glass::Glass::under(x, y, w, h)
}
unsafe fn update_backdrop(h: HWND) {
    Scratch::discard(h);
    let r = edge::body(h);
    let g = backdrop(r.left, r.top, r.right - r.left, r.bottom - r.top);
    panel(h, |p| p.glass = g);
    refresh(h);
}
unsafe fn visible_panels() -> Vec<HWND> {
    let windows = state(|a| a.panels.keys().copied().collect::<Vec<_>>());
    windows
        .into_iter()
        .filter(|&h| IsWindowVisible(h) != 0)
        .collect()
}
unsafe fn occupied_except(h: HWND) -> Vec<RECT> {
    let menu = state(|a| a.menu);
    visible_panels()
        .into_iter()
        .filter(|&o| o != h && o != menu)
        .map(|o| edge::body(o))
        .collect()
}
fn best_position(request: RECT, work: RECT, g: i32, pill: bool, occupied: &[RECT]) -> (i32, i32) {
    let (x, y, w, h) = (
        request.left,
        request.top,
        request.right - request.left,
        request.bottom - request.top,
    );
    if occupied.iter().all(|o| overlap_area(x, y, w, h, g, o) == 0) {
        (x, y)
    } else {
        slot(request, work, w, h, g, pill, occupied)
    }
}
// Work area, scaling or monitor changes must never strand a window on a
// disconnected display. Leave manually positioned visible panels in place.
fn scaled(w: i32, ht: i32, d: i32, work: RECT) -> (i32, i32) {
    let (width, height) = (w * d / 96, ht * d / 96);
    if (w, ht) != (W, H) {
        return (width, height);
    }
    let z = state(|a| a.zoom.clamp(80, 180));
    let cap = (work.right - work.left - 12).min((work.bottom - work.top - 12) * W / H);
    let width = (width * z / 100).min(cap).max(1);
    (width, (width * H + W / 2) / W)
}
#[derive(Clone, Copy)]
struct Resize {
    body: RECT,
    work: RECT,
    start: POINT,
    left: bool,
    top: bool,
    dpi: i32,
}
impl Resize {
    fn adjust(self, pt: POINT) -> (i32, i32, i32, i32, i32) {
        let r = self.body;
        let x = if self.left { r.right } else { r.left };
        let y = if self.top { r.bottom } else { r.top };
        let dx = (pt.x - self.start.x) * if self.left { -1 } else { 1 };
        let dy = (pt.y - self.start.y) * if self.top { -1 } else { 1 };
        let width = r.right - r.left + (dx * W + dy * H) * W / (W * W + H * H);
        let mx = if self.left {
            x - self.work.left
        } else {
            self.work.right - x
        };
        let my = if self.top {
            y - self.work.top
        } else {
            self.work.bottom - y
        };
        let base = W * self.dpi / 96;
        let z = ((width * 100 + base / 2) / base)
            .clamp(80, 180)
            .min(mx.min(my * W / H) * 100 / base)
            .max(1);
        let w = base * z / 100;
        let ht = (w * H + W / 2) / W;
        (
            if self.left { x - w } else { x },
            if self.top { y - ht } else { y },
            w,
            ht,
            z,
        )
    }
}
unsafe fn resizing(h: HWND, msg: u32, pos: (i32, i32), rc: RECT, m: i32) -> bool {
    let active = panel(h, |p| p.resize).flatten();
    if active.is_none() && (GetCapture() == h || panel(h, |p| p.calculator()) != Some(true)) {
        return false;
    }
    let mut pt = POINT { x: pos.0, y: pos.1 };
    ClientToScreen(h, &mut pt);
    let drag = if let Some(d) = active {
        d
    } else {
        let (x, y) = (pos.0 - m, pos.1 - m);
        let (w, ht) = (rc.right - 2 * m, rc.bottom - 2 * m);
        let grip = w * 15 / W;
        if x.min(w - x) > grip || y.min(ht - y) > grip {
            return false;
        }
        let (work, dpi) = area(pt);
        Resize {
            body: edge::body(h),
            work,
            start: pt,
            left: x < w / 2,
            top: y < ht / 2,
            dpi,
        }
    };
    SetCursor(LoadCursorW(
        null_mut(),
        if drag.left == drag.top {
            IDC_SIZENWSE
        } else {
            IDC_SIZENESW
        },
    ));
    if msg == WM_LBUTTONDOWN {
        panel(h, |p| p.resize = Some(drag));
        SetCapture(h);
    } else if active.is_some() {
        let (x, y, w, ht, z) = drag.adjust(pt);
        if w + 2 * m != rc.right {
            state(|a| a.zoom = z);
            Scratch::discard(h);
            SetWindowPos(
                h,
                null_mut(),
                x - m,
                y - m,
                w + 2 * m,
                ht + 2 * m,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            refresh(h);
            UpdateWindow(h);
        }
    }
    true
}
unsafe fn reflow() {
    for h in visible_panels() {
        let r = edge::body(h);
        let point = POINT {
            x: (r.left + r.right) / 2,
            y: (r.top + r.bottom) / 2,
        };
        let (work, d) = area(point);
        let Some(((w, ht), pill)) = panel(h, |p| (p.size(), p.pair.is_some())) else {
            continue;
        };
        let (w, ht) = scaled(w, ht, d, work);
        let g = 10 * d / 96;
        let (x, y) = constrain(r.left, r.top, w, ht, work, 0);
        let m = edge::inset(d);
        if x != r.left || y != r.top || r.right - r.left != w || r.bottom - r.top != ht {
            let (x, y) = constrain(x, y, w, ht, work, g);
            let request = RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + ht,
            };
            let (x, y) = best_position(request, work, g, pill, &occupied_except(h));
            panel(h, |p| p.margin = m);
            SetWindowPos(
                h,
                null_mut(),
                x - m,
                y - m,
                w + 2 * m,
                ht + 2 * m,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        update_backdrop(h);
    }
}
unsafe fn place(h: HWND, x: i32, y: i32, r: RECT, d: i32) {
    Scratch::discard(h);
    let Some(((w, ht), pill)) = panel(h, |p| (p.size(), p.pair.is_some())) else {
        return;
    };
    let (w, ht) = scaled(w, ht, d, r);
    let g = 10 * d / 96;
    let (mut x, mut y) = constrain(x, y, w, ht, r, g);
    let visible = IsWindowVisible(h) != 0;
    if !visible && state(|a| a.menu != h) && !pill && panel(h, |p| p.origin.is_none()) == Some(true)
    {
        let request = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + ht,
        };
        (x, y) = best_position(request, r, g, false, &occupied_except(h));
    }
    if !visible {
        let glass = backdrop(x, y, w, ht);
        let reduce = motion::reduced();
        panel(h, |p| {
            p.glass = glass;
            p.motion = motion::Motion {
                reduced: reduce,
                appear: Some(now()),
                ..Default::default()
            };
            p.motion.pill = p.pair.is_some();
            if let Some(src) = p.origin.take() {
                let dx = src.x - x - w / 2;
                let dy = src.y - y - ht / 2;
                p.motion.direction = if dx.abs() > w / 2 {
                    [dx.signum() as f32, 0.]
                } else {
                    [0., dy.signum() as f32]
                };
            }
            p.hot = -1;
        });
    } else {
        let glass = backdrop(x, y, w, ht);
        panel(h, |p| {
            p.glass = glass;
            p.motion.closing = false;
            p.motion.appear = None;
        });
    }
    let m = edge::inset(d);
    panel(h, |p| p.margin = m);
    SetWindowPos(
        h,
        HWND_TOPMOST,
        x - m,
        y - m,
        w + 2 * m,
        ht + 2 * m,
        SWP_NOACTIVATE,
    );
    panel(h, |p| p.margin = m);
    tick(h);
    UpdateWindow(h);
    ShowWindow(h, if pill { SW_SHOWNOACTIVATE } else { SW_SHOW });
    if !pill {
        SetForegroundWindow(h);
        SetFocus(h);
    }
    refresh(h)
}
unsafe fn above(h: HWND, pt: POINT) {
    let (r, d) = area(pt);
    let Some((w, ht)) = panel(h, |p| p.size()) else {
        return;
    };
    let (w, ht) = scaled(w, ht, d, r);
    place(h, pt.x - w / 2, pt.y - ht - 10 * d / 96, r, d)
}
fn overlap_area(x: i32, y: i32, w: i32, h: i32, g: i32, o: &RECT) -> i64 {
    let dx = ((x + w + g).min(o.right) - (x - g).max(o.left)).max(0);
    let dy = ((y + h + g).min(o.bottom) - (y - g).max(o.top)).max(0);
    dx as i64 * dy as i64
}
#[test]
fn exact_gap_is_free() {
    for dpi in [96, 120, 144, 192] {
        let gap = 10 * dpi / 96;
        let w = PW * dpi / 96;
        let h = PH * dpi / 96;
        let panel = RECT {
            left: 1200,
            top: 110,
            right: 1200 + W * dpi / 96,
            bottom: 110 + H * dpi / 96,
        };
        let x = panel.left - gap - w;
        let y = panel.bottom - h;
        assert_eq!(overlap_area(x, y, w, h, gap, &panel), 0);
        assert!(overlap_area(x + 1, y, w, h, gap, &panel) > 0);
        let pill = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        assert_eq!(overlap_area(x, y - h - gap, w, h, gap, &pill), 0);
        assert!(overlap_area(x, y - h - gap + 1, w, h, gap, &pill) > 0);
    }
}
unsafe fn adjacent(src: HWND, h: HWND, pill: bool) {
    let mut b = edge::body(src);
    let group = panel(h, |p| p.links.live.clone())
        .flatten()
        .filter(|_| pill);
    if let Some(l) = &group {
        for &s in &l.src {
            let t = edge::body(s);
            b.left = b.left.min(t.left);
            b.top = b.top.min(t.top);
            b.right = b.right.max(t.right);
            b.bottom = b.bottom.max(t.bottom);
        }
    }
    panel(h, |p| {
        p.origin = Some(POINT {
            x: (b.left + b.right) / 2,
            y: (b.top + b.bottom) / 2,
        })
    });
    let (r, d) = area(POINT {
        x: (b.left + b.right) / 2,
        y: (b.top + b.bottom) / 2,
    });
    let (w, ht) = if pill {
        scaled(PW, PH, d, r)
    } else {
        scaled(W, H, d, r)
    };
    let g = 10 * d / 96;
    let occupied = occupied_except(h);
    if group.is_some() {
        let cx = (b.left + b.right - w) / 2;
        for cy in [
            b.top - ht - 12 * g,
            b.bottom + 12 * g,
            b.top - ht - 6 * g,
            b.bottom + 6 * g,
        ] {
            let (x, y) = constrain(cx, cy, w, ht, r, g);
            if y == cy
                && occupied
                    .iter()
                    .all(|o| overlap_area(x, y, w, ht, g, o) == 0)
            {
                place(h, x, y, r, d);
                return;
            }
        }
        b = edge::body(src);
    }
    let (x, y) = slot(b, r, w, ht, g, pill, &occupied);
    place(h, x, y, r, d)
}
fn slot(b: RECT, r: RECT, w: i32, ht: i32, g: i32, pill: bool, occupied: &[RECT]) -> (i32, i32) {
    let (x0, y0) = constrain(r.left, r.top, w, ht, r, g);
    let (x1, y1) = constrain(r.right, r.bottom, w, ht, r, g);
    let base = (b.bottom - ht).clamp(y0, y1);
    let mut xs = vec![b.left - w - g, b.right + g, b.left, b.right - w, x0, x1];
    let mut ys = vec![base, y0, y1];
    for o in occupied {
        xs.extend([o.left - w - g, o.right + g]);
        ys.extend([o.top - ht - g, o.bottom + g])
    }
    for x in &mut xs {
        *x = (*x).clamp(x0, x1)
    }
    for y in &mut ys {
        *y = (*y).clamp(y0, y1)
    }
    xs.sort_unstable_by_key(|&x| ((2 * x + w - b.left - b.right).abs(), x));
    xs.dedup();
    ys.sort_unstable_by_key(|&y| ((y - base).abs(), y));
    ys.dedup();
    // Panels share the baseline first. Results fill the closest available column first.
    let mut best = (i64::MAX, x0, y0);
    for k in 0..xs.len() * ys.len() {
        let (x, y) = if pill {
            (xs[k / ys.len()], ys[k % ys.len()])
        } else {
            (xs[k % xs.len()], ys[k / xs.len()])
        };
        if pill && x < b.right + g && x + w + g > b.left {
            continue;
        }
        let area = occupied
            .iter()
            .map(|o| overlap_area(x, y, w, ht, g, o))
            .sum::<i64>();
        if area == 0 {
            return (x, y);
        }
        if area < best.0 {
            best = (area, x, y)
        }
    }
    // Prefer a free position above or below the parent to covering another
    // result when the side columns are full.
    if pill {
        return slot(b, r, w, ht, g, false, occupied);
    }
    (best.1, best.2)
}
#[test]
fn layout_order() {
    let r = RECT {
        left: 0,
        top: 0,
        right: 1440,
        bottom: 1100,
    };
    let b = RECT {
        left: 1110,
        top: 620,
        right: 1430,
        bottom: 1090,
    };
    let p = RECT {
        left: 844,
        top: 1034,
        right: 1100,
        bottom: 1090,
    };
    assert_eq!(slot(b, r, 256, 56, 10, true, &[b]), (844, 1034));
    assert_eq!(slot(b, r, 256, 56, 10, true, &[b, p]), (844, 968));
    assert_eq!(slot(b, r, 320, 470, 10, false, &[b, p]), (514, 620));
    assert_eq!(slot(b, r, 320, 470, 10, false, &[b]), (780, 620));
}
unsafe fn extra(src: HWND) -> HWND {
    let h = window("Calculator", Panel::default());
    if h.is_null() {
        return h;
    }
    if IsWindowVisible(src) != 0 {
        adjacent(src, h, false)
    } else if let Some(parent) = visible_panels()
        .into_iter()
        .find(|&hwnd| panel(hwnd, |p| p.pair.is_none() && p.page != 3) == Some(true))
    {
        adjacent(parent, h, false)
    } else {
        above(h, icon_point(state(|a| a.main)))
    }
    state(|a| a.last = h);
    h
}
unsafe fn launch(h: HWND) {
    if IsWindowVisible(h) != 0 && !panel(h, |p| p.motion.closing).unwrap_or(true) {
        extra(h);
    } else {
        panel(h, |p| p.page = 0);
        above(h, icon_point(h))
    }
}
unsafe fn pop(h: HWND) {
    let Some(pair) = panel(h, |p| p.save()).flatten() else {
        return;
    };
    links::commit(h);
    history::changed();
    let ph = window(
        "Result",
        Panel {
            pair: Some(pair),
            ..Default::default()
        },
    );
    if !ph.is_null() {
        adjacent(h, ph, true)
    }
}
unsafe fn page(h: HWND, n: i32) {
    links::highlight(h, false);
    if n != 2 {
        update::cancel_prompt(h);
    }
    KillTimer(h, TIP);
    panel(h, |p| {
        p.links.rename = None;
        if n != 6 {
            p.links.picker = Default::default()
        }
        if n == 1 {
            p.book = history::View::default();
        }
        if n == 4 {
            p.return_page = p.page;
        }
        p.notice = None;
        p.copied = false;
        p.page = n;
        p.motion.change = Some(now());
        p.focus = 0;
        p.hot = -1;
        p.motion.hover(-1, [0.; 4], now());
        p.motion.alpha = 0.;
        p.motion.hint = None;
    });
    refresh(h)
}
unsafe fn repaint_all() {
    state(|a| a.scratch = None);
    for h in visible_panels() {
        InvalidateRect(h, null_mut(), 0);
    }
}
unsafe fn save_pref(key: &str, value: u32) {
    RegSetKeyValueW(
        HKEY_CURRENT_USER,
        wide(PREF).as_ptr(),
        wide(key).as_ptr(),
        REG_DWORD,
        (&value as *const u32).cast(),
        4,
    );
}
fn slider(x: i32) -> u32 {
    (((x - 34).clamp(0, 252) * 100 + 126) / 252) as u32
}
unsafe fn adjust(n: u32, save: bool) {
    let n = n.min(100);
    let prev = state(|a| std::mem::replace(&mut a.strength, n));
    if save {
        save_pref("Transparency", n)
    }
    if n != prev {
        if prev == 0 || n == 0 {
            for hwnd in visible_panels() {
                update_backdrop(hwnd);
            }
        } else {
            repaint_all();
        }
    }
}
unsafe fn action(h: HWND, id: i32) {
    let (main, menu, last) = state(|a| (a.main, a.menu, a.last));
    let Some((view, pair)) = panel(h, |p| (p.page, p.pair.clone())) else {
        return;
    };
    if view == 6 {
        links::handle(h, id);
        return;
    }
    if id == 104 && pair.is_some() {
        links::add(h);
        return;
    }
    if id == links::LINK {
        links::highlight(h, false);
        links::open(h, None);
        return;
    }
    if id != links::NAME && panel(h, |p| p.links.rename.is_some()) == Some(true) {
        panel(h, |p| links::rename(p, 13));
    }
    if id == links::NAME {
        panel(h, |p| {
            p.focus = 0;
            p.motion.hint = None;
            p.links.rename = Some(p.links.title.clone())
        });
        refresh(h);
        return;
    }
    if view == 1 {
        history::handle(h, id);
        return;
    }
    if view == 5 {
        update::action(h, if id == 3 { update::LATER } else { id });
        return;
    }
    if id == 3 {
        if view == 4 {
            let prev = panel(h, |p| p.return_page).unwrap_or(0);
            page(h, prev)
        } else if view == 2 {
            page(h, 0)
        } else {
            hide(h)
        }
        return;
    }
    if let Some((_, n)) = pair {
        if id == 31 {
            copy(h, false);
            refresh(h);
            return;
        }
        if id == 9 {
            // A recalled number animates in the display only. Replaying the
            // whole keypad entrance on every addition makes the keys jump.
            if panel(last, |p| p.page != 0) == Some(true) {
                page(last, 0);
            }
            panel(last, |p| {
                links::edit(p);
                p.insert(&n);
                if p.motion.closing {
                    p.motion.appear = None;
                    p.motion.closing = false;
                }
            });
            if IsWindowVisible(last) == 0 {
                above(last, icon_point(main))
            } else {
                SetForegroundWindow(last);
                refresh(last)
            }
        }
        return;
    }
    if view == 3 {
        let version = panel(h, |p| p.offer).flatten();
        finish(menu);
        match id {
            update::CHECK => {
                if let Some(v) = version {
                    update::offer(main, v);
                    above(main, icon_point(main));
                }
            }
            51 | 53 => {
                page(main, if id == 51 { 0 } else { 2 });
                above(main, icon_point(main))
            }
            52 => {
                extra(last);
            }
            54 => {
                tray(NIM_DELETE);
                PostQuitMessage(0)
            }
            _ => {}
        }
        return;
    }
    match id {
        update::DAILY | update::CHECK if view == 2 => update::action(h, id),
        SHORTCUTS => page(h, 4),
        1 => page(h, id),
        8 => pop(h),
        10..=29 => {
            panel(h, |p| {
                p.input(BUTTON_CHARS.as_bytes()[(id - 10) as usize] as char)
            });
            if id == 29 {
                links::commit(h);
                history::changed()
            }
        }
        30 => {
            extra(h);
        }
        31 => {
            copy(h, false);
        }
        40..=43 if view == 2 => {
            let n = (id - 40) as u32;
            save_pref("Theme", n);
            state(|a| a.theme = n as usize);
            repaint_all();
        }
        SLIDER if view == 2 => adjust(50, true),
        45 if view == 2 => {
            panel(h, |p| {
                p.motion.turning = 45;
                p.motion.turn = Some(now());
            });
            let mono = state(|a| {
                a.neutral = !a.neutral;
                a.neutral
            });
            save_pref("Neutral", mono as u32);
            repaint_all();
        }
        46 if view == 2 => page(h, 0),
        48 => {
            let ok = startup(Some(!state(|a| a.start)));
            let on = startup(None);
            if ok {
                panel(h, |p| {
                    p.motion.turning = 48;
                    p.motion.turn = Some(now());
                });
            }
            state(|a| a.start = on);
            panel(h, |p| p.failed = !ok);
            repaint_all();
        }
        49 => {
            tray(NIM_DELETE);
            PostQuitMessage(0)
        }
        _ => {}
    }
    refresh(h);
}
unsafe fn paint(h: HWND) {
    let mut ps = zeroed();
    let dc = BeginPaint(h, &mut ps);

    if let Some((w, ht)) = panel(h, |p| p.size()) {
        let mut r = zeroed();
        GetWindowRect(h, &mut r);
        let size = (r.right - r.left, r.bottom - r.top);
        if let Some(mut canvas) = Scratch::acquire(h, dc, (w * 2, ht * 2), size) {
            let (pill, style, pose, dirty) = state(|a| {
                let p = &a.panels[&h];
                let pose = p.motion.frame(now());
                let style = ui::Appearance {
                    icons: a.icons,
                    theme: a.theme,
                    light: a.theme == 1 || (a.theme == 0 && a.system_light),
                    strength: a.strength,
                    neutral: a.neutral,
                    autostart: a.start,
                    updates: a.updates.status,
                };
                let active = Rows::current(p, &pose);
                let dirty = active.including(canvas.previous);
                canvas.previous = active;
                ui::render(
                    canvas.source.dc,
                    canvas.source.pixels(),
                    p,
                    style,
                    pose,
                    dirty,
                );
                (p.pair.is_some(), style, pose, dirty)
            });
            GdiFlush();
            if edge::show(h, r, &mut canvas, pill, style, pose, dirty)
                && pose.busy
                && IsWindowVisible(h) != 0
            {
                state(|a| a.scratch = Some(canvas))
            }
        }
    }
    EndPaint(h, &ps);
}
unsafe fn tray_event(h: HWND, w: WPARAM, l: LPARAM) {
    let (menu, last, modern) = state(|a| (a.menu, a.last, a.modern));
    let code = (l as u32) & 65535;
    let mut pt = POINT {
        x: w as i16 as i32,
        y: (w >> 16) as i16 as i32,
    };
    if !modern || pt.x == -1 && pt.y == -1 || code == 1025 {
        pt = icon_point(h)
    }
    match code {
        WM_CONTEXTMENU | WM_RBUTTONUP if !modern || code == WM_CONTEXTMENU => {
            let available = state(|a| a.updates.status.available);
            panel(menu, |p| {
                p.offer = available;
                p.focus = 0;
                p.hot = -1;
            });
            above(menu, pt);
        }
        WM_MBUTTONUP => {
            extra(last);
        }
        NIN_SELECT | 1025 | WM_LBUTTONUP => {
            // Explorer can send both a button release and NIN_SELECT for a single click.
            thread_local! {static RECENT:std::cell::Cell<(u32,f64)>=const{std::cell::Cell::new((0,-1000.))};}
            let dup = RECENT.with(|c| {
                let (old, t) = c.get();
                if code != old && now() - t < 100. {
                    true
                } else {
                    c.set((code, now()));
                    false
                }
            });
            if dup {
                return;
            }
            if GetKeyState(16) < 0 {
                extra(last);
            } else if IsWindowVisible(h) != 0 && !panel(h, |p| p.motion.closing).unwrap_or(false) {
                hide(h)
            } else {
                page(h, 0);
                above(h, pt)
            }
        }
        _ => {}
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (main, menu) = state(|a| (a.main, a.menu));
    match msg {
        WM_PAINT => paint(h),
        WM_TIMER if w == wires::TIMER && h == main => wires::tick(),
        wires::CLICK if h == main => wires::clicked(w as HWND),
        WM_ERASEBKGND => return 1,
        WM_TIMER if w == ANIMATE => tick(h),
        WM_TIMER if w == update::WAKE && h == main => update::wake(),
        WM_TIMER if w == update::POLL && h == main => update::poll(),
        WM_POWERBROADCAST if h == main && w == PBT_APMRESUMEAUTOMATIC as usize => {
            update::schedule();
            return 1;
        }
        WM_TIMER if w == history::FORGET && h == main => history::forget(h),
        WM_TIMER if w == RETRY => {
            KillTimer(h, RETRY);
            tray(NIM_ADD)
        }
        WM_TIMER if w == NOTICE => {
            KillTimer(h, NOTICE);
            if panel(h, |p| p.notice.take()).flatten().is_some() {
                refresh(h);
            }
        }
        WM_TIMER if w == REFLOW && h == main => {
            KillTimer(h, REFLOW);
            reflow();
        }
        WM_TIMER if w == COPIED => {
            KillTimer(h, COPIED);
            panel(h, |p| p.copied = false);
            refresh(h);
        }
        WM_TIMER if w == TIP => {
            KillTimer(h, TIP);
            panel(h, |p| {
                if p.calculator() && p.hot > 0 {
                    p.motion.hint = Some(now())
                }
            });
            refresh(h)
        }
        WM_TIMER if w == 97 && state(|a| a.testing) => {
            tray(NIM_DELETE);
            PostQuitMessage(0)
        }
        WM_ACTIVATE if h == menu && w & 65535 == 0 => hide(h),
        WM_ACTIVATE if w & 65535 != 0 && h != menu => {
            if panel(h, |p| p.pair.is_none()) == Some(true) {
                state(|a| a.last = h);
            }
        }
        WM_MOVE => Scratch::discard(h),
        WM_ENTERSIZEMOVE => {
            panel(h, |p| p.motion.appear = None);
        }
        WM_EXITSIZEMOVE => update_backdrop(h),
        WM_DPICHANGED => {
            Scratch::discard(h);
            if l != 0 {
                let r = *(l as *const RECT);
                if let Some((width, height)) = panel(h, |p| p.size()) {
                    let d = (w & 65535) as i32;
                    let (work, _) = area(POINT {
                        x: r.left,
                        y: r.top,
                    });
                    let (width, height) = scaled(width, height, d, work);
                    let m = edge::inset(d);
                    panel(h, |p| p.margin = m);
                    SetWindowPos(
                        h,
                        null_mut(),
                        r.left,
                        r.top,
                        width + 2 * m,
                        height + 2 * m,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    refresh(h);
                    if !main.is_null() {
                        SetTimer(main, REFLOW, 180, None);
                    }
                }
            }
        }
        WM_NCHITTEST => {
            if let Some((m, pill)) = panel(h, |p| (p.margin, p.pair.is_some())) {
                let mut r = zeroed();
                GetWindowRect(h, &mut r);
                let base = [m, m, r.right - r.left - 2 * m, r.bottom - r.top - 2 * m];
                let [x, y, w, hgt] =
                    panel(h, |p| ui::pill_rect(p, p.motion.frame(now()), base)).unwrap_or(base);
                if edge::inside(
                    l as i16 as i32 - r.left - x,
                    (l >> 16) as i16 as i32 - r.top - y,
                    w,
                    hgt,
                    pill,
                ) {
                    return HTCLIENT as isize;
                }
                return HTTRANSPARENT as isize;
            }
            return DefWindowProcW(h, msg, w, l);
        }
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE if h == main => {
            let reduced = motion::reduced();
            let system_light = light("AppsUseLightTheme");
            state(|a| {
                a.system_light = system_light;
                for p in a.panels.values_mut() {
                    p.motion.reduced = reduced
                }
            });
            tray(NIM_MODIFY);
            if msg == WM_DISPLAYCHANGE || w == SPI_SETWORKAREA as usize {
                SetTimer(main, REFLOW, 180, None);
            }
            repaint_all();
        }
        TRAY if h == main => tray_event(h, w, l),
        LAUNCH if h == main => launch(h),
        WM_CLOSE => hide(h),
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if let Some(pt) = panel(h, |p| p.links.drag.take()).flatten() {
                if msg == WM_LBUTTONUP {
                    let pos = POINT {
                        x: l as i16 as i32,
                        y: (l >> 16) as i16 as i32,
                    };
                    ReleaseCapture();
                    if (pt.x - pos.x).abs().max((pt.y - pos.y).abs()) < 5 {
                        action(h, 31)
                    } else {
                        links::drop_result(h, pos)
                    }
                }
                return 0;
            }
            if panel(h, |p| p.resize.take()).flatten().is_some() {
                if GetCapture() == h {
                    ReleaseCapture();
                }
                if !state(|a| a.testing) {
                    save_pref("Zoom", state(|a| a.zoom as u32));
                }
                update_backdrop(h);
                return 0;
            }
            if panel(h, |p| p.drag_start.take()).flatten().is_some() {
                if msg == WM_LBUTTONUP && GetCapture() == h {
                    ReleaseCapture();
                    action(h, 9);
                }
                return 0;
            }
            if panel(h, |p| std::mem::take(&mut p.sliding)) == Some(true) {
                save_pref("Transparency", state(|a| a.strength));
                if GetCapture() == h {
                    ReleaseCapture();
                }
                return 0;
            }
            if panel(h, |p| p.motion.held.is_some()) == Some(true) {
                panel(h, |p| p.motion.release(now()));
                if msg == WM_LBUTTONUP && GetCapture() == h {
                    ReleaseCapture();
                }
                refresh(h);
            }
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN => {
            let mut rc = zeroed();
            GetClientRect(h, &mut rc);
            let m = panel(h, |p| p.margin).unwrap_or(0);
            let pos = (l as i16 as i32, (l >> 16) as i16 as i32);
            if msg == WM_MOUSEMOVE && panel(h, |p| p.links.drag.is_some()) == Some(true) {
                SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL));
                return 0;
            }
            if resizing(h, msg, pos, rc, m) {
                return 0;
            }
            if msg == WM_MOUSEMOVE {
                if let Some((x, y)) = panel(h, |p| p.drag_start).flatten() {
                    if (x - pos.0).abs().max((y - pos.1).abs()) >= (m / 6).max(3) {
                        panel(h, |p| p.drag_start = None);
                        ReleaseCapture();
                        SendMessageW(
                            h,
                            WM_NCLBUTTONDOWN,
                            HTCAPTION as usize,
                            GetMessagePos() as isize,
                        );
                    }
                    return 0;
                }
            }
            rc.right -= 2 * m;
            rc.bottom -= 2 * m;
            let Some(id) = panel(h, |p| {
                let (cw, ch) = p.size();
                ui::hit(
                    p,
                    (l as i16 as i32 - m) * cw / rc.right.max(1),
                    ((l >> 16) as i16 as i32 - m) * ch / rc.bottom.max(1),
                )
            }) else {
                return 0;
            };
            if (id == SLIDER && msg == WM_LBUTTONDOWN && panel(h, |p| p.page == 2) == Some(true))
                || panel(h, |p| p.sliding) == Some(true)
            {
                if msg == WM_LBUTTONDOWN {
                    panel(h, |p| {
                        p.sliding = true;
                        p.focus = SLIDER;
                    });
                    SetCapture(h);
                    refresh(h);
                }
                adjust(slider((l as i16 as i32 - m) * W / rc.right.max(1)), false);
                return 0;
            }
            if msg == WM_MOUSEMOVE {
                if panel(h, |p| {
                    p.hot != id || (p.pair.is_some() && !p.motion.expanded)
                }) == Some(true)
                {
                    links::highlight(
                        h,
                        id == links::LINK || panel(h, |p| p.pair.is_some()).unwrap_or(false),
                    );
                    panel(h, |p| {
                        p.hot = id;
                        if p.pair.is_some() {
                            p.focus = 0;
                            p.motion.expand(true, now());
                        }
                        p.motion.hint = None;
                        p.motion.hover(id, ui::control_rect(p, id), now())
                    });
                    KillTimer(h, TIP);
                    if matches!(id, 30 | 31 | 1 | 8 | links::LINK)
                        && panel(h, |p| p.calculator()) == Some(true)
                    {
                        SetTimer(h, TIP, 430, None);
                    }
                    refresh(h);
                    let mut ev = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut ev);
                }
                SetCursor(LoadCursorW(
                    null_mut(),
                    if id > 0 {
                        IDC_HAND
                    } else if id == 0 {
                        IDC_SIZEALL
                    } else {
                        IDC_ARROW
                    },
                ));
            } else if id == 31
                && pos.0 > m + rc.right * 52 / W
                && panel(h, |p| {
                    p.calculator() && p.done && p.links.live.is_none() && p.result().is_ok()
                }) == Some(true)
            {
                panel(h, |p| p.links.drag = Some(POINT { x: pos.0, y: pos.1 }));
                SetCapture(h);
            } else if id == 9 {
                panel(h, |p| p.drag_start = Some(pos));
                SetCapture(h);
            } else if id == 0 && h != menu {
                ReleaseCapture();
                SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
            } else if id > 0 {
                KillTimer(h, TIP);
                panel(h, |p| {
                    p.motion.hint = None;
                    p.focus = 0;
                });
                action(h, id);
                if (10..30).contains(&id) {
                    let [x, y, w, ht] = ui::bounds(id, 0, false);
                    let dx = (l as i16 as f32 - m as f32) * W as f32 / rc.right.max(1) as f32
                        - x
                        - w / 2.;
                    let dy = ((l >> 16) as i16 as f32 - m as f32) * H as f32
                        / rc.bottom.max(1) as f32
                        - y
                        - ht / 2.;
                    panel(h, |p| p.motion.hold(id, dx, dy));
                    SetCapture(h);
                }
            }
        }
        0x2a3 => {
            links::highlight(h, false);
            KillTimer(h, TIP);
            panel(h, |p| {
                p.hot = -1;
                p.motion.hint = None;
                if p.pair.is_some() && p.focus == 0 {
                    p.motion.expand(false, now());
                }
                p.motion.hover(-1, [0.; 4], now())
            });
            refresh(h)
        }
        WM_KEYDOWN
            if matches!(w, 35 | 36 | 37 | 39)
                && panel(h, |p| p.page == 2 && p.focus == SLIDER) == Some(true) =>
        {
            let n = state(|a| a.strength);
            adjust(
                match w {
                    35 => 100,
                    36 => 0,
                    37 => n.saturating_sub(5),
                    _ => n + 5,
                },
                true,
            );
        }
        WM_KILLFOCUS => {
            panel(h, |p| {
                p.links.rename = None;
                if p.pair.is_some() {
                    p.focus = 0;
                    if p.hot < 0 {
                        p.motion.expand(false, now());
                    }
                }
            });
            refresh(h);
        }
        WM_KEYDOWN if panel(h, |p| p.links.rename.is_some()) == Some(true) => {
            if w == 27 {
                panel(h, |p| p.links.rename = None);
                refresh(h)
            }
            return 0;
        }
        WM_PASTE => paste_into(h),
        WM_KEYDOWN
            if w == VK_OEM_COMMA as usize
                && GetKeyState(17) < 0
                && l & (1 << 30) == 0
                && panel(h, |p| p.calculator()) == Some(true) =>
        {
            page(h, 2)
        }
        WM_KEYDOWN
            if w == 112
                && panel(h, |p| {
                    p.pair.is_none()
                        && !matches!(p.page, 3 | 5 | 6)
                        && !(p.page == 1 && p.book.confirm)
                }) == Some(true) =>
        {
            if l & (1 << 30) == 0 {
                if panel(h, |p| p.page) == Some(4) {
                    action(h, 3)
                } else {
                    page(h, 4)
                }
            }
        }
        WM_KEYDOWN
            if w == 67
                && l & (1 << 30) == 0
                && GetKeyState(17) < 0
                && panel(h, |p| p.pair.is_some() || p.calculator()) == Some(true) =>
        {
            copy(h, GetKeyState(16) < 0);
            refresh(h);
        }
        WM_KEYDOWN if w == 27 && l & (1 << 30) == 0 => action(h, 3),
        WM_KEYDOWN if (33..=40).contains(&w) && panel(h, |p| p.page) == Some(1) => {
            history::navigate(h, w)
        }
        WM_MOUSEWHEEL if panel(h, |p| p.page) == Some(6) => {
            action(h, if (w >> 16) as i16 > 0 { 92 } else { 93 })
        }
        WM_MOUSEWHEEL if panel(h, |p| p.page) == Some(1) => history::wheel(h, (w >> 16) as i16),
        WM_KEYDOWN if w == 78 && GetKeyState(17) < 0 && l & (1 << 30) == 0 => {
            extra(state(|a| a.last));
        }
        WM_KEYDOWN if w == 9 => {
            let prev = GetKeyState(16) < 0;
            panel(h, |p| {
                if p.pair.is_some() {
                    p.motion.expand(true, now());
                }
                let controls = ui::controls(p);
                let n = controls.len();
                if n == 0 {
                    return;
                }
                let i = controls.iter().position(|&x| x == p.focus);
                p.focus = controls[i.map_or(if prev { n - 1 } else { 0 }, |v| {
                    if prev {
                        (v + n - 1) % n
                    } else {
                        (v + 1) % n
                    }
                })]
            });
            refresh(h)
        }
        WM_KEYDOWN if panel(h, |p| p.calculator()) == Some(true) => match w {
            86 if GetKeyState(17) < 0 && l & (1 << 30) == 0 => paste_into(h),
            89 | 90 if GetKeyState(17) < 0 => {
                let redo = w == 89 || GetKeyState(16) < 0;
                panel(h, |p| p.undo(redo));
                links::commit(h);
                refresh(h)
            }
            37 | 39 | 36 | 35 => {
                panel(h, |p| p.pan(w));
                refresh(h)
            }
            80 if GetKeyState(17) < 0 && l & (1 << 30) == 0 => action(h, 8),
            46 => action(h, 11),
            113 => action(h, links::NAME),
            76 if GetKeyState(17) < 0 => action(h, links::LINK),
            _ => {}
        },
        WM_MOUSEWHEEL if panel(h, |p| p.calculator()) == Some(true) => {
            let delta = (w >> 16) as i16;
            panel(h, |p| p.pan(if delta > 0 { 37 } else { 39 }));
            refresh(h)
        }
        WM_CHAR => {
            if panel(h, |p| p.links.rename.is_some()) == Some(true) {
                panel(h, |p| links::rename(p, w));
                refresh(h);
                return 0;
            }
            let Some((focus, calc)) = panel(h, |p| (p.focus, p.page == 0 && p.pair.is_none()))
            else {
                return 0;
            };
            if GetKeyState(17) < 0 && GetKeyState(18) >= 0 {
                return 0;
            }
            if matches!(w, 13 | 32) && focus > 0 && !(calc && w == 13 && (10..=29).contains(&focus))
            {
                action(h, focus);
                if calc && (10..=29).contains(&focus) {
                    panel(h, |p| p.focus = focus);
                }
                return 0;
            }
            if !calc {
                return 0;
            }
            let k = match w {
                8 => 'b',
                13 | 61 => '=',
                44 | 46 => '.',
                37 | 40..=43 | 45 | 47..=57 => w as u8 as char,
                88 | 120 | 215 => '*',
                247 => '/',
                0x2212 => '-',
                99 | 67 => 'c',
                _ => return 0,
            };
            panel(h, |p| {
                p.focus = 0;
                p.input(k)
            });
            if k == '=' {
                links::commit(h);
                history::changed()
            }
            refresh(h)
        }
        _ if h == main && msg != 0 && msg == state(|a| a.taskbar) => tray(NIM_ADD),
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}
fn class_name() -> &'static str {
    if std::env::args().nth(1).as_deref() == Some("--smoke") {
        "SkysumSmokePanel"
    } else {
        "SkysumPanel"
    }
}
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null_mut());
        let arg = std::env::args().nth(1).unwrap_or_default();
        let preview = cfg!(feature = "film") && matches!(arg.as_str(), "--film" | "--stills");
        let startup_lock = if preview {
            None
        } else {
            instance::Startup::acquire()
        };
        let class = wide(class_name());
        let old = FindWindowW(class.as_ptr(), wide("Skysum").as_ptr());
        if !old.is_null() && !preview {
            if arg.is_empty() {
                let mut pid = 0;
                GetWindowThreadProcessId(old, &mut pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(old, LAUNCH, 0, 0);
            }
            return;
        }
        let icons =
            [1usize, 2, 3].map(|i| LoadImageW(instance, i as _, IMAGE_ICON, 48, 48, LR_SHARED));
        #[cfg(feature = "film")]
        if preview {
            film::draw(icons, arg == "--stills");
            return;
        }
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        wc.lpfnWndProc = Some(proc);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = icons[0];
        wc.style = 0;
        RegisterClassW(&wc);
        let testing = matches!(arg.as_str(), "--smoke" | "--idle-test");
        let mut primary = Panel::default();
        if !testing {
            primary.history = history::History::open(reg(PREF, "OldestFirst") == Some(1));
        }
        let h = window("Skysum", primary);
        if h.is_null() {
            return;
        }
        let menu = window(
            "Skysum menu",
            Panel {
                page: 3,
                ..Default::default()
            },
        );
        state(|a| {
            a.main = h;
            a.last = h;
            a.menu = menu;
            a.icons = icons;
            a.system_light = light("AppsUseLightTheme");
            a.theme = reg(PREF, "Theme").unwrap_or(0).min(3) as usize;
            a.strength = reg(PREF, "Transparency").unwrap_or(65).min(100);
            a.neutral = reg(PREF, "Neutral") == Some(1);
            a.start = startup(None);
            if !testing {
                a.updates = update::Manager::load()
            }
            a.taskbar = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            a.zoom = if testing {
                100
            } else {
                reg(PREF, "Zoom").unwrap_or(100).clamp(80, 180) as i32
            };
            a.testing = testing
        });
        drop(startup_lock);
        tray(NIM_ADD);
        update::schedule();
        if arg == "--updated" && state(|a| a.modern) {
            SetPropW(h, windows_sys::w!("SkysumReady"), h);
        }
        if arg != "--tray" && arg != "--idle-test" {
            launch(h)
        }
        if arg == "--smoke" {
            assert!(icons.iter().all(|i| !i.is_null()));
            assert!(state(|a| a.modern));
            for (expr, expected) in [("840+375.5", "1215.5"), ("24*68", "1632")] {
                for c in expr.chars() {
                    SendMessageW(h, WM_CHAR, c as usize, 0);
                }
                action(h, 8);
                assert_eq!(panel(h, |p| number(p.result().unwrap())).unwrap(), expected);
            }
            action(h, 30);
            let second = state(|a| a.last);
            assert_ne!(h, second);
            SendMessageW(second, WM_CHAR, 55, 0);
            assert_eq!(panel(second, |p| number(p.result().unwrap())).unwrap(), "7");
            assert_eq!(panel(h, |p| number(p.result().unwrap())).unwrap(), "1632");
            SendMessageW(second, WM_KEYDOWN, 112, 0);
            assert_eq!(panel(second, |p| p.page), Some(4));
            SendMessageW(second, WM_KEYDOWN, 27, 0);
            assert_eq!(panel(second, |p| p.page), Some(0));
            update::offer(second, update::Version::parse("1.1.0").unwrap());
            assert_eq!(panel(second, |p| p.page), Some(5));
            action(second, update::DAILY);
            action(second, 3);
            assert_eq!(panel(second, |p| p.page), Some(2));
            action(second, 3);
            links::open(second, Some(h));
            action(second, 99);
            assert_eq!(panel(second, |p| p.page), Some(6));
            action(second, 3);
            // Exercise the shared archive in memory only, including the
            // confirmation and recovery paths, without touching user data.
            action(second, 1);
            assert_eq!(panel(second, |p| p.history.read().count(0)), Some(2));
            action(second, history::SORT);
            action(second, history::ROW);
            assert_eq!(
                panel(second, |p| number(p.result().unwrap())).as_deref(),
                Some("1215.5")
            );
            action(second, 1);
            action(second, history::CLEAR);
            action(second, 3);
            assert_eq!(panel(second, |p| p.page), Some(1));
            action(second, history::CLEAR);
            action(second, history::CONFIRM);
            assert_eq!(panel(h, |p| p.history.read().empty()), Some(true));
            action(second, history::UNDO);
            assert_eq!(panel(h, |p| p.history.read().count(0)), Some(2));
            action(second, 3);
            assert_eq!(
                state(|a| a.panels.values().filter(|p| p.pair.is_some()).count()),
                2
            );
            action(second, links::NAME);
            for k in "KM\r".chars() {
                SendMessageW(second, WM_CHAR, k as usize, 0);
            }
            assert_eq!(
                panel(second, |p| p.links.title.clone()).as_deref(),
                Some("KM")
            );
            action(second, 11);
            SendMessageW(second, WM_CHAR, 55, 0);
            action(second, 29);
            action(second, links::LINK);
            assert_eq!(panel(second, |p| p.links.picker.ready), Some(true));
            action(second, 94);
            action(second, 94);
            action(second, 99);
            let dest = state(|a| {
                *a.panels
                    .iter()
                    .find(|(_, p)| p.links.live.is_some())
                    .unwrap()
                    .0
            });
            let total = || panel(dest, |p| p.pair.clone().unwrap().1).unwrap();
            assert_eq!(total(), "1639");
            SendMessageW(second, WM_CHAR, 56, 0);
            assert_eq!(total(), "1639");
            action(second, 29);
            assert_eq!(total(), "1640");
            let other = extra(second);
            SendMessageW(other, WM_CHAR, 53, 0);
            action(other, 29);
            action(dest, links::LINK);
            action(second, 103);
            action(second, 99);
            assert_eq!(total(), "1645");
            wires::smoke_button(dest, other);
            assert_eq!(total(), "1635");
            links::flip(dest, h);
            assert_eq!(total(), "-1629");
            links::flip(dest, h);
            action(dest, links::LINK);
            action(second, 116);
            action(second, 99);
            assert_eq!(total(), "1640");
            finish(other);
            action(dest, 104);
            let joined = state(|a| a.last);
            SendMessageW(joined, WM_CHAR, 54, 0);
            assert_eq!(total(), "1640");
            action(joined, 29);
            assert_eq!(total(), "1646");
            action(dest, links::LINK);
            action(second, 116);
            action(second, 99);
            assert_eq!(total(), "1640");
            finish(joined);
            action(dest, links::LINK);
            action(second, 97);
            action(second, 100);
            let third = state(|a| {
                *a.panels
                    .iter()
                    .find(|(_, p)| p.links.live.is_some() && p.pair.is_none())
                    .unwrap()
                    .0
            });
            assert_eq!(
                panel(third, |p| number(p.result().unwrap())).unwrap(),
                "13056"
            );
            links::highlight(third, true);
            assert_eq!(panel(h, |p| p.links.highlighted), Some(true));
            links::highlight(third, false);
            action(third, links::LINK);
            action(third, 101);
            assert_eq!(panel(third, |p| p.links.live.is_none()), Some(true));
            action(second, links::LINK);
            action(second, 100);
            let third = state(|a| {
                *a.panels
                    .iter()
                    .find(|(_, p)| p.links.live.is_some() && p.pair.is_none())
                    .unwrap()
                    .0
            });
            finish(second);
            assert_eq!(panel(third, |p| p.links.frozen), Some(true));
        }
        if state(|a| a.testing) {
            SetTimer(h, 97, 4400, None);
        }
        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
#[test]
fn workflow() {
    let mut p = Panel::default();
    for k in "220+35=12*2+255=".chars() {
        p.key(k)
    }
    assert_eq!(p.value(), "279");
    assert_eq!(p.history.len(), 2);
    for k in "c15*3n=".chars() {
        p.key(k)
    }
    assert_eq!(p.value(), "-45");
    for k in "c1/0=".chars() {
        p.key(k)
    }
    assert!(p.bad());
    p.key('7');
    assert_eq!(p.value(), "7");
    for &id in ui::controls(&p) {
        let [x, y, w, h] = ui::bounds(id, 0, false);
        assert_eq!(ui::hit(&p, (x + w / 2.) as i32, (y + h / 2.) as i32), id)
    }
}

#[test]
fn endpoints() {
    assert_eq!(slider(0), 0);
    assert_eq!(slider(160), 50);
    assert_eq!(slider(300), 100);
    let p = Panel {
        page: 2,
        ..Default::default()
    };
    for &id in ui::controls(&p) {
        let [x, y, w, h] = ui::bounds(id, 2, false);
        assert_eq!(ui::hit(&p, (x + w / 2.) as i32, (y + h / 2.) as i32), id)
    }
}

#[test]
fn daily_calculations() {
    for (keys, expected) in [
        ("45*-2=", "-90"),
        ("12/-3=", "-4"),
        ("45*-+2=", "47"),
        ("99.90+17%=", "116.883"),
        ("25*4=+10%=", "110"),
        ("20/0.0=4+3=", "7"),
        ("100-5%=", "95"),
        ("5+2n=", "3"),
    ] {
        let mut p = Panel::default();
        for k in keys.chars() {
            p.key(k)
        }
        assert!(!p.bad(), "{keys}");
        assert_eq!(p.value(), expected, "{keys}");
    }
}
#[test]
fn recall_results_and_history() {
    let mut p = Panel::default();
    p.insert("123.45");
    p.key('+');
    p.insert("-23.45");
    p.key('=');
    assert_eq!(p.value(), "100");
    for k in "1234567".chars() {
        p.key(k);
        p.key('=');
    }
    assert_eq!(p.history.len(), 8);
    p.page = 1;
    for row in 0..4 {
        assert_eq!(ui::hit(&p, 160, 120 + row * 67), 40 + row);
        assert_eq!(ui::hit(&p, 280, 120 + row * 67), 80 + row);
    }
    p.page = 2;
    assert_eq!(ui::hit(&p, 160, 177), SLIDER);
    assert!(!ui::controls(&p).contains(&44));
    for percent in 0..=100 {
        assert_eq!(slider(34 + (percent * 252 + 50) / 100), percent as u32);
    }
}

#[test]
fn display_changes_and_crowded_columns() {
    let desktop = RECT {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1040,
    };
    assert_eq!(constrain(900, 1200, 480, 705, desktop, 15), (-495, 320));
    assert_eq!(constrain(-2500, -480, 480, 705, desktop, 15), (-1905, 15));
    assert_eq!(constrain(-1200, 100, 480, 705, desktop, 15), (-1200, 100));
    let narrow = RECT {
        left: 0,
        top: 0,
        right: 600,
        bottom: 750,
    };
    assert_eq!(constrain(900, 1000, 800, 705, narrow, 15), (0, 30));
    let b = RECT {
        left: 270,
        top: 270,
        right: 590,
        bottom: 740,
    };
    let column = RECT {
        left: 0,
        top: 250,
        right: 260,
        bottom: 740,
    };
    let (x, y) = slot(b, narrow, 256, 40, 10, true, &[b, column]);
    for other in [b, column] {
        assert_eq!(overlap_area(x, y, 256, 40, 10, &other), 0);
    }
    let (x, y) = best_position(b, narrow, 10, false, &[b]);
    assert!(x >= 10 && x + 320 <= 590 && y >= 10 && y + 470 <= 740);
}

#[test]
fn typed_and_floating_results_round_trip() {
    let mut calc = Panel::default();
    for key in "840+375.5=".chars() {
        calc.key(key)
    }
    let mut other = Panel::default();
    other.paste(paste::unicode(&wide(&calc.copy_text(true).unwrap())));
    assert_eq!(other.value(), "1215.5");
    assert_eq!(calc.copy_text(false).unwrap(), "1215,5");
    let pill = Panel {
        pair: calc.save(),
        ..Default::default()
    };
    assert_eq!(pill.copy_text(false).unwrap(), "1215,5");
    assert_eq!(pill.copy_text(true).unwrap(), "840+375,5");
    other.key('+');
    other.insert("1632");
    other.key('=');
    assert_eq!(other.value(), "2847.5");
    assert_eq!(calc.value(), "1215.5");
    other.key('c');
    other.undo(false);
    assert_eq!(other.value(), "2847.5");
    for key in "1/0=".chars() {
        calc.key(key)
    }
    assert_eq!(calc.copy_text(false), Err(Problem::DivideByZero));
    assert_eq!(pill.copy_text(false).unwrap(), "1215,5");
}

#[test]
fn resizing_keeps_opposite_corner_and_aspect() {
    let r = RECT {
        left: 500,
        top: 500,
        right: 820,
        bottom: 970,
    };
    for left in [true, false] {
        for top in [true, false] {
            let drag = Resize {
                body: r,
                work: RECT {
                    left: 0,
                    top: 0,
                    right: 1600,
                    bottom: 1600,
                },
                start: POINT { x: 0, y: 0 },
                left,
                top,
                dpi: 96,
            };
            for (change, z) in [(-300, 80), (0, 100), (32, 110), (400, 180)] {
                let (x, y, w, h, zoom) = drag.adjust(POINT {
                    x: if left { -change } else { change },
                    y: change * H / W * if top { -1 } else { 1 },
                });
                assert_eq!(zoom, z);
                assert_eq!(if left { x + w } else { x }, if left { 820 } else { 500 });
                assert_eq!(if top { y + h } else { y }, if top { 970 } else { 500 });
                assert!((w * H - h * W).abs() <= W / 2);
            }
        }
    }
}
#[test]
fn toolbar_and_update_targets() {
    let mut p = Panel::default();
    assert_eq!(ui::hit(&p, 128, 29), links::LINK);
    for page in [0, 2, 6, 3, 5, 3] {
        p.page = page;
        if page == 5 {
            p.offer = update::Version::parse("1.0.0")
        }
        for &id in ui::controls(&p) {
            let [x, y, w, h] = ui::control_rect(&p, id).map(|v| v as i32);
            assert!(x + w <= W && y + h <= p.size().1);
            assert_eq!(ui::hit(&p, x + w / 2, y + h / 2), id)
        }
    }
}

#[test]
fn entry_before_equals() {
    let mut p = Panel::default();
    for (keys, display) in [
        ("12+", "12"),
        ("34", "34"),
        ("*5", "5"),
        ("c15/0", "0"),
        ("c5*-3", "-3"),
        ("c2+0.50", "0.50"),
    ] {
        for k in keys.chars() {
            p.key(k)
        }
        assert!(!p.done);
        assert_eq!(p.entry(), display)
    }
    p.key('=');
    assert!(p.done);
    assert_eq!(p.value(), "2.5");
    assert_eq!(BUTTON_CHARS, "%cb/789*456-123+n0.=");
}
