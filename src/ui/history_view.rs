use super::*;
use history::{CANCEL, CLEAR, CONFIRM, COPY, NEXT, PREV, SORT};

pub(super) unsafe fn draw(
    px: &mut Raster<'_>,
    c: &Canvas,
    a: &Panel,
    t: Palette,
    light: bool,
    f: motion::Frame,
) {
    let log = a.history.read();
    let page = a.book.page;
    let muted = mix(t.text, t.bg, 62);
    let red = rgb(if light { 0xad202d } else { 0xff898c });
    let blue = rgb(if light { 0x1357a3 } else { 0xaad2ff });
    let ink = |id| {
        if a.focus == id || f.target == id {
            t.text
        } else {
            muted
        }
    };
    let hover = |px: &mut Raster, modal: bool| {
        let danger = |id| matches!(id, CLEAR | CONFIRM);
        if f.glow > 0.01 && f.rect[2] > 0. && matches!(f.target, CANCEL | CONFIRM) == modal {
            let col = if danger(f.target) { red } else { t.text };
            px.card(
                f.rect,
                8.,
                (col, (f.glow * 24.) as u32),
                (col, (f.glow * 27.) as u32),
                0.,
                false,
            );
        }
        if a.focus > 0 && matches!(a.focus, CANCEL | CONFIRM) == modal {
            px.card(
                history::bounds(a, a.focus),
                8.,
                (0, 0),
                (if danger(a.focus) { red } else { t.text }, 200),
                0.,
                false,
            );
        }
    };
    px.card(
        [0., 418., 320., 52.],
        0.,
        (0, if light { 8 } else { 26 }),
        (0, 0),
        0.,
        false,
    );
    px.card([1., 418., 318., 1.], 0.5, (t.text, 24), (0, 0), 0., false);
    let mut start = 0;
    for (_, _, y, top, bottom) in log.rows(page) {
        if top {
            start = y - 4
        }
        if bottom {
            px.card(
                [13., start as f32, 294., (y + 71 - start) as f32],
                12.,
                (
                    if light { t.surface } else { t.text },
                    if light { 150 } else { 15 },
                ),
                (t.text, 24),
                0.,
                false,
            );
        }
    }
    for (_, _, y, top, _) in log.rows(page) {
        if !top {
            px.card(
                [26., y as f32, 268., 1.],
                0.5,
                (t.text, 30),
                (0, 0),
                0.,
                false,
            )
        }
    }
    hover(px, false);
    px.icon(1, 29., 29., 1., t.text);
    let (title, color) = if a.notice.is_some() {
        ("Copy failed", red)
    } else if a.copied {
        ("Copied", blue)
    } else {
        ("History", t.text)
    };
    c.label(title, (49, 29, 126), 16, true, color, 0);
    if !log.empty() {
        px.icon(
            if log.oldest { 67 } else { SORT },
            203.,
            29.,
            0.8,
            ink(SORT),
        );
        c.label(
            if log.oldest {
                "Oldest first"
            } else {
                "Newest first"
            },
            (217, 29, 81),
            13,
            false,
            ink(SORT),
            DT_CENTER,
        );
    }
    if log.empty() {
        px.icon(1, 160., 172., 1.5, muted);
        c.label(
            if log.error.is_some() {
                "History unavailable"
            } else {
                "No calculations yet"
            },
            (14, 213, 292),
            15,
            true,
            t.text,
            DT_CENTER,
        );
        c.label(
            log.error
                .unwrap_or("Press Enter or = to save a calculation."),
            (12, 239, 296),
            13,
            false,
            muted,
            DT_CENTER,
        );
        if log.can_undo() {
            c.label("Undo clear", (100, 280, 120), 13, true, blue, DT_CENTER)
        }
    }
    let today = history::today();
    for (i, e, y, top, _) in log.rows(page) {
        if top {
            let date = e.date;
            c.label(e.heading(today), (21, y - 19, 142), 12, true, t.text, 0);
            let label = format!(
                "{:02}. {:02}. {}.",
                date % 100,
                date / 100 % 100,
                date / 10000
            );
            c.label(&label, (169, y - 19, 130), 12, false, muted, DT_RIGHT);
        }
        let y = y + (f.rise(i) + 2. * f.page).round() as i32;
        c.label(&pretty(&e.expr), (26, y + 20, 183), 13, false, muted, 0);
        let amount = pretty(&e.result);
        c.label(
            &amount,
            (26, y + 43, 193),
            amount_size(&amount, 190, 20),
            true,
            t.text,
            0,
        );
        c.label(
            &format!("{:02}:{:02}", e.hour, e.minute),
            (214, y + 32, 39),
            12,
            false,
            muted,
            DT_RIGHT,
        );
        let copied = a.copied && a.book.copied == Some(i);
        let id = COPY + i as i32;
        let hovered = f.target == id;
        let sz = if copied {
            0.68 + 0.32 * f.check
        } else if hovered {
            0.85 + 0.06 * f.icon
        } else {
            0.85
        };
        px.icon(
            if copied { 32 } else { 31 },
            282.,
            y as f32 + 33.,
            sz,
            if copied || hovered { blue } else { ink(id) },
        );
    }
    if log.can_clear() {
        px.symbol(
            CLEAR,
            29.,
            444.,
            0.86,
            red,
            if f.target == CLEAR { f.icon } else { 0. },
        );
        c.label("Clear all", (44, 444, 60), 13, true, red, 0);
    }
    if log.pages() > 1 {
        let prev = if page > 0 {
            ink(PREV)
        } else {
            mix(t.bg, t.text, 80)
        };
        let next = if page + 1 < log.pages() {
            ink(NEXT)
        } else {
            mix(t.bg, t.text, 80)
        };
        px.icon(33, 123., 444., 0.78, prev);
        px.icon(NEXT, 209., 444., 0.78, next);
        c.label(
            &format!("{}/{}", page + 1, log.pages()),
            (137, 444, 58),
            12,
            false,
            muted,
            DT_CENTER,
        );
    }
    px.icon(33, 241., 444., 0.79, ink(3));
    c.label("Back", (251, 444, 44), 13, true, t.text, DT_CENTER);
    if let Some(message) = log.error.filter(|_| !log.empty()) {
        // Never silently suggest persistence if the archive cannot be updated.
        GdiFlush();
        px.card(
            [16., 12., 165., 34.],
            8.,
            (t.surface, 256),
            (red, 80),
            0.,
            false,
        );
        c.label(message, (18, 29, 161), 12, true, red, DT_CENTER);
    }
    if a.book.confirm {
        GdiFlush();
        px.card([0., 0., 320., 470.], 0., (0, 142), (0, 0), 0., false);
        px.card(
            [20., 160., 280., 147.],
            13.,
            (t.surface, 256),
            (t.text, 40),
            0.,
            false,
        );
        for (id, col) in [(CANCEL, t.text), (CONFIRM, red)] {
            px.card(history::bounds(a, id), 8., (col, 23), (col, 39), 0., false);
        }
        hover(px, true);
        px.icon(CLEAR, 188., 271., 0.83, red);
        c.label("Clear all history?", (37, 186, 248), 16, true, t.text, 0);
        c.label(
            "Remove all saved calculations",
            (37, 212, 248),
            13,
            false,
            t.muted,
            0,
        );
        c.label("from this device?", (37, 230, 248), 13, false, t.muted, 0);
        c.label("Cancel", (37, 271, 118), 13, true, t.text, DT_CENTER);
        c.label("Clear all", (202, 271, 68), 13, true, red, 0);
    }
}
