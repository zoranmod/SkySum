use super::*;
use std::time::Instant;
pub type Box4 = [f32; 4];
pub fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
// Subtract f64 timestamps before converting the short animation interval to f32.
pub fn now() -> f64 {
    static CLOCK: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    CLOCK.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.
}
#[derive(Default, Clone, Copy)]
pub struct Frame {
    pub unfold: f32,
    pub icon: f32,
    pub hint: f32,
    pub check: f32,
    pub entry: f32,
    pub spread: f32,
    pub switch: f32,
    pub turning: i32,
    pub offset: [f32; 2],
    pub scale: f32,
    pub page: f32,

    pub rect: Box4,
    pub glow: f32,
    pub target: i32,
    pub pressure: [f32; 20],
    pub waves: [f32; 20],
    pub origin: [[f32; 2]; 20],
    pub digit: f32,
    pub show: f32,
    pub closing: bool,
    pub busy: bool,
    pub lift: f32,
}
#[derive(Default)]
pub struct Motion {
    pub direction: [f32; 2],
    pub pill: bool,
    pub expanded: bool,
    pub phase: f32,
    pub phase_at: f64,
    pub change: Option<f64>,
    pub turn: Option<f64>,
    pub turning: i32,
    pub hover_id: i32,
    pub hint: Option<f64>,
    pub check: Option<f64>,

    pub reduced: bool,
    pub from: Box4,
    pub to: Box4,
    pub alpha: f32,
    pub target: i32,
    pub hover_at: f64,
    pub clicks: [Option<f64>; 20],
    pub pulses: [Option<f64>; 20],
    pub origins: [[f32; 2]; 20],
    pub held: Option<usize>,
    pub digit: Option<f64>,
    pub appear: Option<f64>,
    pub closing: bool,
    pub reveal: Option<f64>,
}
impl Motion {
    fn phase_at(&self, t: f64) -> f32 {
        if self.reduced {
            return self.expanded as u8 as f32;
        }
        let dt = (t - self.phase_at).max(0.) as f32;
        (self.phase + if self.expanded { dt / 160. } else { -dt / 420. }).clamp(0., 1.)
    }
    pub fn expand(&mut self, on: bool, t: f64) {
        if self.expanded != on {
            self.phase = self.phase_at(t);
            self.phase_at = t;
            self.expanded = on;
        }
    }
    pub fn hover(&mut self, id: i32, rect: Box4, time: f64) {
        let f = self.frame(time);
        let jump = id > 0
            && (matches!(id, 3 | 49 | 54) != matches!(self.hover_id, 3 | 49 | 54)
                || id == 31
                || self.hover_id == 31
                || id == SLIDER
                || self.hover_id == SLIDER
                || (rect[1] - f.rect[1]).abs() > 90.
                || (rect[2] - f.rect[2]).abs() > 90.);
        if id > 0 {
            self.hover_id = id;
        }
        self.from = if jump || f.glow <= 0.01 { rect } else { f.rect };
        self.to = if id > 0 { rect } else { self.from };
        self.alpha = if jump { 0. } else { f.glow };
        self.target = id;
        self.hover_at = time;
    }
    pub fn tap(&mut self, id: i32, t: f64) {
        if (10..30).contains(&id) {
            let i = (id - 10) as usize;
            self.clicks[i] = Some(t);
            self.pulses[i] = Some(t);
            self.origins[i] = [0., 0.];
            if matches!(id,14..=16|18..=20|22..=24|26..=28) {
                self.digit = Some(t)
            }
        }
    }
    pub fn hold(&mut self, id: i32, x: f32, y: f32) {
        let i = (id - 10) as usize;
        self.origins[i] = [x, y];
        self.held = Some(i);
    }
    pub fn release(&mut self, t: f64) {
        if let Some(i) = self.held.take() {
            if let Some(s) = self.clicks[i] {
                self.clicks[i] = Some(s.max(t - 55.))
            }
        }
    }
    pub fn frame(&self, t: f64) -> Frame {
        let t = if self.reduced { f64::MAX } else { t };
        let dt = (t - self.hover_at).max(0.) as f32;
        let on = self.target > 0;
        let k = ease(dt / 120.);
        let a = ease(dt / if on { 90. } else { 120. });
        let age = |time: Option<f64>, span: f32| {
            time.map_or(1., |at| ((t - at) as f32 / span).clamp(0., 1.))
        };
        let waves = std::array::from_fn(|i| age(self.pulses[i], 260.));
        let digit = age(self.digit, 115.);
        let pressure = std::array::from_fn(|i| {
            let u = age(self.clicks[i], 200.) * 200.;
            if u < 55. {
                ease(u / 55.)
            } else if self.held == Some(i) && !self.reduced {
                1.
            } else {
                1. - ease((u - 55.) / 145.)
            }
        });
        let sideways = self.direction != [0., 0.];
        let duration = if self.closing {
            110.
        } else if self.pill {
            255.
        } else if sideways {
            230.
        } else {
            175.
        };
        let progress = age(self.appear, duration);
        let enter = 1. - ease(progress);
        let close = progress * progress;
        let back = if self.pill {
            1.26
        } else if sideways {
            0.84
        } else {
            0.35
        };
        let tail = if self.closing {
            close * 0.6
        } else {
            enter - back * progress * (1. - progress).powi(2)
        };
        let dist = if self.pill { 24. } else { 20. };
        let offset = if sideways {
            [
                self.direction[0] * dist * tail,
                self.direction[1] * dist * tail,
            ]
        } else {
            [0., 9. * tail]
        };
        let scale = 1.
            - tail
                * if self.pill {
                    0.135
                } else if sideways {
                    0.065
                } else {
                    0.04
                };
        let show = if self.closing {
            1. - close
        } else {
            ease(progress * 1.42)
        };
        let turn = age(self.turn, 140.);
        let change = age(self.change, 215.);
        let entry = if self.closing {
            1.
        } else {
            age(self.appear, 280.)
        };
        let icon = if self.reduced || !on {
            0.
        } else {
            (std::f32::consts::PI * (dt / 255.).clamp(0., 1.))
                .sin()
                .max(0.)
        };
        let lift = age(self.reveal, 180.);
        let hint = age(self.hint, 120.);
        let check = age(self.check, 135.);
        let u = self.phase_at(t);
        Frame {
            unfold: u * u * (3. - 2. * u),
            entry,
            offset,
            scale,
            icon,
            hint: if self.hint.is_some() { ease(hint) } else { 0. },
            check: ease(check),
            switch: ease(turn),
            turning: self.turning,
            spread: change,
            page: 1. - ease(change),
            rect: std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k),
            glow: self.alpha * (1. - a) + if on { a } else { 0. },
            target: if on { self.target } else { self.hover_id },
            pressure,
            waves,
            origin: self.origins,
            digit: 1. - ease(digit),
            show,
            closing: self.closing,
            busy: pressure
                .iter()
                .enumerate()
                .any(|(i, v)| *v > 0. && self.held != Some(i))
                || u != self.expanded as u8 as f32
                || dt < 120.
                || (matches!(
                    self.target,
                    1 | 2 | 8 | 30 | 46 | 52 | SHORTCUTS | crate::links::LINK
                ) && dt < 255.)
                || hint < 1.
                || check < 1.
                || turn < 1.
                || change < 1.
                || entry < 1.
                || progress < 1.
                || waves.iter().any(|v| *v < 1.)
                || show < 1.
                || lift < 1.,
            lift: 1. - ease(lift),
        }
    }
}
pub unsafe fn reduced() -> bool {
    let mut on = 1i32;
    SystemParametersInfoW(
        SPI_GETCLIENTAREAANIMATION,
        0,
        (&mut on as *mut i32).cast(),
        0,
    );
    on == 0
}
#[test]
fn continuous_glide() {
    let mut m = Motion::default();
    m.hover(12, [10.; 4], 0.);
    m.hover(13, [50.; 4], 100.);
    let x = m.frame(156.).rect[0];
    assert!(x > 10. && x < 50.);
    m.hover(14, [80.; 4], 156.);
    assert_eq!(m.frame(156.).rect[0], x);
    m.tap(29, 200.);
    assert!(m.frame(420.).busy);
    assert!(!m.frame(601.).busy);
    m.reduced = true;
    assert!(!m.frame(210.).busy);
}

#[test]
fn key_lifecycle() {
    let mut m = Motion::default();
    m.tap(14, 0.);
    m.hold(14, 4., 2.);
    assert!(m.frame(35.).pressure[4] > 0.6);
    assert_eq!(m.frame(500.).pressure[4], 1.);
    assert!(!m.frame(500.).busy);
    m.release(500.);
    assert!(m.frame(535.).busy);
    assert_eq!(m.frame(535.).waves[4], 1.);
    m.tap(15, 520.);
    assert!(m.frame(530.).pressure[4] > 0. && m.frame(530.).pressure[5] > 0.);
    assert!(!m.frame(800.).busy);
    m.reduced = true;
    assert_eq!(m.frame(36.).pressure[4], 0.);
}

impl Frame {
    pub fn rect_px(self, w: i32, h: i32, m: i32) -> [i32; 4] {
        let dw = (w as f32 * self.scale).round() as i32;
        let dh = (h as f32 * self.scale).round() as i32;
        let dx = (self.offset[0] * m as f32 / 24.).round() as i32;
        let dy = (self.offset[1] * m as f32 / 24.).round() as i32;
        [m + (w - dw) / 2 + dx, m + (h - dh) / 2 + dy, dw, dh]
    }
    pub fn rise(self, i: usize) -> f32 {
        let time = self.entry.min(self.spread) * 245.;
        6. * (1. - ease((time - i as f32 * 15.) / 155.))
    }
}
#[test]
fn popup_motion() {
    for pill in [false, true] {
        for direction in [[1., 0.], [-1., 0.], [0., 1.], [0., -1.]] {
            let mut m = Motion {
                appear: Some(0.),
                direction,
                pill,
                ..Default::default()
            };
            let (w, h) = if pill { (PW, PH) } else { (320, 470) };
            for t in 0..300 {
                let f = m.frame(t as f64);
                let [x, y, u, v] = f.rect_px(w, h, 24);
                assert!(x >= 0 && y >= 0 && x + u <= w + 48 && y + v <= h + 48);
            }
            assert!(!m.frame(301.).busy);
            m.reduced = true;
            assert_eq!(m.frame(0.).rect_px(w, h, 24), [24, 24, w, h]);
            assert!(!m.frame(0.).busy);
        }
    }
}

#[test]
fn reversible_pill() {
    let mut m = Motion::default();
    m.expand(true, 500.);
    assert_eq!(m.frame(580.).unfold, 0.5);
    m.expand(false, 580.);
    assert_eq!(m.frame(580.).unfold, 0.5);
    assert_eq!(m.frame(790.).unfold, 0.);
    m.reduced = true;
    m.expand(true, 810.);
    assert_eq!(m.frame(810.).unfold, 1.);
}

#[test]
fn long_running_tray_clock() {
    let t = 60. * 24. * 3600. * 1000.;
    let mut m = Motion::default();
    m.tap(14, t);
    m.hover(22, [0.; 4], t);
    assert!(m.frame(t + 15.).pressure[4] > 0.);
    assert!(m.frame(t + 30.).pressure[4] > m.frame(t + 15.).pressure[4]);
    assert!(!m.frame(t + 300.).busy);
}
