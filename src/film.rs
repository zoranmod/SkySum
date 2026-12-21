//! Synthetic fixtures for local motion review. No desktop pixels are used.
use super::*;
unsafe fn frame(name: &str, p: &Panel, icons: [HICON; 3], theme: usize, time: f64) {
    let (w, h) = p.size();
    let dc = GetDC(null_mut());
    let m = 48;
    let (tw, th) = (2 * w + 2 * m, 2 * h + 2 * m);
    let scratch = Scratch::acquire(null_mut(), dc, (2 * w, 2 * h), (tw, th));
    ReleaseDC(null_mut(), dc);
    let mut canvas = scratch.expect("Preview surface");
    let pose = p.motion.frame(time);
    let strength = match name {
        "solid" => 0,
        "clear" => 100,
        _ => 65,
    };
    let is_light = theme == 1 || (theme == 0 && light("AppsUseLightTheme"));
    let style = ui::Appearance {
        icons,
        theme,
        light: is_light,
        strength,
        neutral: name == "mono",
        autostart: false,
        updates: update::Status {
            daily: true,
            ..Default::default()
        },
    };
    ui::render(
        canvas.source.dc,
        canvas.source.pixels(),
        p,
        style,
        pose,
        Rows::ALL,
    );
    GdiFlush();
    let rect = pose.rect_px(2 * w, 2 * h, m);
    let layout = edge::Layout {
        rect,
        crop: ui::pill_rect(p, pose, rect),
        clip: RECT {
            left: -tw,
            top: -th,
            right: tw,
            bottom: th,
        },
        margin: m,
    };
    assert!(edge::composite(
        &mut canvas,
        layout,
        p.pair.is_some(),
        style,
        Rows::ALL
    ));
    let data = canvas.target.pixels();
    let bytes =
        std::slice::from_raw_parts_mut(data.as_mut_ptr().cast::<u8>(), std::mem::size_of_val(data));
    if pose.show < 1. {
        let alpha = (pose.show * 255.).round() as u16;
        for v in bytes.iter_mut() {
            *v = ((u16::from(*v) * alpha + 127) / 255) as u8;
        }
    }
    std::fs::write(format!("{name}.bgra"), bytes).expect("Write preview");
}
pub unsafe fn draw(icons: [HICON; 3], stills: bool) {
    let mut p = Panel {
        expr: "1240+385.5+96".into(),
        done: true,

        glass: glass::Glass::sample(W, H),
        ..Default::default()
    };
    frame("light", &p, icons, 1, 500.);
    frame("mono", &p, icons, 2, 500.);

    frame("oled", &p, icons, 3, 500.);
    frame("solid", &p, icons, 2, 500.);
    frame("panel", &p, icons, 2, 500.);
    frame("clear", &p, icons, 2, 500.);
    let mut pill = Panel {
        pair: Some(("840+375.5".into(), "1215.5".into())),
        glass: glass::Glass::sample(PW, PH),
        ..Default::default()
    };
    let mut example = Panel {
        page: 6,
        glass: glass::Glass::sample(W, H),
        ..Default::default()
    };
    let mut group = links::Link::new((1..=4).map(|i| i as HWND).collect());
    group.negative[3] = true;
    example.links.picker = links::Picker {
        link: group.clone(),
        rows: [
            ("Materials", "840"),
            ("Labour", "375.5"),
            ("Delivery", "96"),
            ("Deposit", "200"),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (k, v))| links::Row {
            id: (i + 1) as HWND,
            name: k.into(),
            amount: v.into(),
        })
        .collect(),
        ready: true,
        ..Default::default()
    };
    example.links.picker.buttons();
    frame("link", &example, icons, 2, 500.);
    example.page = 0;
    example.expr = "840+375.5".into();
    example.links.title = "Costs".into();
    frame("entry", &example, icons, 2, 500.);
    pill.links.live = Some(group);
    pill.pair = Some(("840+375.5+96-200".into(), "1111.5".into()));
    frame("shared", &pill, icons, 2, 500.);
    pill.links.live = None;
    pill.pair = Some(("840+375.5".into(), "1215.5".into()));
    frame("one", &pill, icons, 2, 500.);
    pill.pair = Some(("24*68".into(), "1632".into()));
    frame("two", &pill, icons, 2, 500.);
    pill.motion.expand(true, 0.);
    frame("expanded", &pill, icons, 2, 500.);
    frame("pill-light", &pill, icons, 1, 500.);
    pill.pair = Some((
        "-999999999999999.123456789".into(),
        "-999999999999999.123456789".into(),
    ));
    frame("longpill", &pill, icons, 2, 500.);
    pill.motion = Default::default();
    for (id, name) in [(1, "clock"), (30, "new"), (8, "pop"), (31, "copy")] {
        p.hot = id;
        p.motion.hover(id, ui::bounds(id, 0, false), 0.);
        p.motion.hint = Some(450.);
        frame(name, &p, icons, 2, 600.);
    }
    p.hot = -1;
    p.motion = Default::default();
    p.page = 4;
    frame("shortcuts", &p, icons, 2, 500.);
    p.page = 1;
    frame("empty", &p, icons, 2, 500.);
    p.history.example("1240+385.5+96", 0, 16, 42);
    p.history.example("680*1.17", 0, 14, 18);
    p.history.example("2880/12", 1, 19, 5);
    p.history.example("1450-235", 1, 9, 32);
    frame("history", &p, icons, 2, 500.);
    p.book.copied = Some(1);
    p.copied = true;
    frame("history-copy", &p, icons, 2, 500.);
    p.copied = false;
    frame("history-light", &p, icons, 1, 500.);
    p.book.confirm = true;
    frame("history-confirm", &p, icons, 2, 500.);
    p.book.confirm = false;
    p.page = 2;
    frame("settings", &p, icons, 2, 500.);
    frame("settings-light", &p, icons, 1, 500.);
    frame("settings-system", &p, icons, 0, 500.);
    frame("settings-oled", &p, icons, 3, 500.);
    for id in [45, 48, 49, 46] {
        p.motion.hover(id, ui::bounds(id, 2, false), 0.);
        frame(&format!("hover{id}"), &p, icons, 1, 500.);
    }
    p.page = 3;
    p.motion = Default::default();
    p.motion.hover(52, ui::bounds(52, 3, false), 0.);
    frame("menu", &p, icons, 2, 500.);
    p.motion = Default::default();
    p.offer = update::Version::parse("1.1.0");
    frame("menu-update", &p, icons, 2, 500.);
    p.page = 5;
    p.notes = vec![
        "Improved keyboard navigation".into(),
        "Smoother animation for results".into(),
        "Better layout on small screens".into(),
    ];
    frame("offer", &p, icons, 2, 500.);
    p.offer = None;
    p.page = 0;
    p.motion = Default::default();
    p.expr = "18/(3-3)".into();
    frame("error", &p, icons, 2, 500.);
    p.expr = "(1240+385.5)*1.17".into();
    frame("formula", &p, icons, 2, 500.);
    p.expr = "-999999999999999.123456789".into();
    frame("long", &p, icons, 2, 500.);
    if stills {
        return;
    }
    p.expr = "1240+385.5".into();
    p.motion = Default::default();
    pill.pair = Some(("1240+385.5+96".into(), "1721.5".into()));

    let mut second = Panel {
        glass: glass::Glass::sample(W, H),
        ..Default::default()
    };

    std::fs::create_dir_all("frames").unwrap();
    p.motion.appear = Some(0.);
    pill.motion.appear = Some(2800.);
    pill.motion.direction = [1., 0.];
    pill.motion.pill = true;
    second.motion.appear = Some(3900.);
    second.motion.direction = [1., 0.];
    for i in 0..360 {
        let t = i as f64 * 1000. / 60.;
        let id = match i {
            20 => links::LINK,
            38 => 1,
            54 => 14,
            64 => 15,
            74 => 16,
            82 => 25,
            99 => 16,
            115 => 20,
            130 => 29,
            149 => 8,
            199 => 30,
            239 => -1,
            264 => 15,
            287 => 17,
            312 => 23,
            336 => 29,
            354 => -1,
            _ => 0,
        };
        let a = if i >= 260 { &mut second } else { &mut p };
        if id != 0 {
            a.motion.hover(id, ui::bounds(id, 0, false), t);
        }
        if [90, 105, 121, 139, 270, 294, 319, 343].contains(&i) {
            let id = a.motion.target;
            a.motion.tap(id, t);
            a.key(BUTTON_CHARS.as_bytes()[(id - 10) as usize] as char);
            if id == 29 {
                a.motion.reveal = Some(t)
            }
        }
        if i == 168 {
            p.save();
        }
        if i <= 257 {
            frame(&format!("frames/p{i}"), &p, icons, 2, t)
        }
        if i == 204 || i == 280 {
            pill.motion.expand(true, t);
        }
        if i == 248 || i == 326 {
            pill.motion.expand(false, t);
            pill.motion.hover(-1, [0.; 4], t);
        }
        if i == 221 {
            pill.motion.hover(31, [0.; 4], t);
        }
        if i == 231 {
            pill.copied = true;
            pill.motion.check = Some(t);
        }
        if i == 279 {
            pill.copied = false;
        }
        if i == 301 {
            pill.motion.hover(3, [0.; 4], t);
        }
        if i >= 168 {
            frame(&format!("frames/r{i}"), &pill, icons, 2, t)
        }
        if i >= 234 {
            frame(&format!("frames/s{i}"), &second, icons, 2, t)
        }
        if i == 79 {
            frame("hover", &p, icons, 2, t)
        }
    }
}
