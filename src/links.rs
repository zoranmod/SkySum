//! Each result depends on exactly two independent calculators. All handles
//! are owned by the UI thread and forgotten before a source is destroyed.
use super::*;
pub const LINK: i32 = 90;
pub const NAME: i32 = 91;
#[derive(Clone, Copy, Default)]
pub struct Link {
    pub src: [HWND; 2],
    pub op: usize,
}
#[derive(Default)]
pub struct Picker {
    pub link: Link,
    pub output: HWND,
    pub labels: [String; 2],
    pub values: [String; 2],
    pub error: Option<Problem>,
    pub ready: bool,
}
#[derive(Default)]
pub struct Data {
    pub title: String,
    pub rename: Option<String>,
    pub confirmed: Option<String>,
    pub live: Option<Link>,
    pub frozen: bool,
    pub highlighted: bool,
    pub picker: Picker,
    pub drag: Option<POINT>,
}
impl Link {
    fn expression(self, values: &[String; 2]) -> String {
        let right = if values[1].starts_with('-') {
            format!("({})", values[1])
        } else {
            values[1].clone()
        };
        format!("{}{}{right}", values[0], ['+', '-', '*', '/'][self.op])
    }
    fn pair(self, values: &[String; 2]) -> Result<(String, String), Problem> {
        let e = self.expression(values);
        let n = number(evaluate(&e)?);
        Ok((e, n))
    }
}
fn write(p: &mut Panel, link: Link, pair: (String, String)) {
    p.links.live = Some(link);
    p.links.frozen = false;
    p.notice = None;
    p.copied = false;
    p.links.confirmed = None;
    if p.pair.is_some() {
        p.pair = Some(pair)
    } else {
        p.expr = pair.0;
        p.done = true;
        p.scroll = 0;
        p.edits = Default::default()
    }
    p.motion.reveal = Some(now());
}
fn freeze(p: &mut Panel) {
    if p.links.live.take().is_some() {
        p.links.frozen = true;
        if p.pair.is_none() {
            p.links.confirmed = p.result().ok().map(number)
        }
    }
}
pub fn edit(p: &mut Panel) {
    p.links.live = None;
    p.links.frozen = false;
}
fn values(a: &App, l: Link) -> Option<[String; 2]> {
    let [x, y] = l.src;
    if x == y {
        return None;
    }
    let get = |h| {
        let p = a.panels.get(&h)?;
        if p.links.live.is_some() || p.motion.closing {
            return None;
        }
        p.links.confirmed.clone()
    };
    Some([get(x)?, get(y)?])
}
pub unsafe fn highlight(h: HWND, on: bool) {
    if let Some(link) = panel(h, |p| p.links.live).flatten() {
        for source in link.src {
            if panel(source, |p| {
                std::mem::replace(&mut p.links.highlighted, on) != on
            }) == Some(true)
            {
                refresh(source)
            }
        }
    }
}
pub unsafe fn commit(h: HWND) {
    let affected = state(|a| {
        let Some(p) = a.panels.get_mut(&h) else {
            return vec![];
        };
        if !p.done || p.links.live.is_some() || p.pair.is_some() {
            return vec![];
        }
        let Ok(v) = p.result() else { return vec![] };
        let s = number(v);
        if p.links.confirmed.as_ref() == Some(&s) {
            return vec![];
        }
        p.links.confirmed = Some(s);
        p.links.frozen = false;
        a.panels
            .iter()
            .filter_map(|(&dest, p)| {
                let l = p.links.live?;
                if !l.src.contains(&h) {
                    return None;
                }
                Some((dest, l, l.pair(&values(a, l)?)))
            })
            .collect::<Vec<_>>()
    });
    for (dest, l, res) in affected {
        panel(dest, |p| match res {
            Ok(pair) => write(p, l, pair),
            Err(_) => freeze(p),
        });
        refresh(dest)
    }
    let pickers = state(|a| {
        a.panels
            .iter()
            .filter_map(|(&k, p)| {
                (p.page == 6 && p.links.picker.link.src.contains(&h)).then_some(k)
            })
            .collect::<Vec<_>>()
    });
    for host in pickers {
        populate(host)
    }
}
pub unsafe fn closed(h: HWND) {
    let affected = state(|a| {
        let mut list = vec![];
        for (&id, p) in &mut a.panels {
            if p.links.live.is_some_and(|l| l.src.contains(&h)) {
                freeze(p);
                list.push(id)
            }
            if p.links.picker.link.src.contains(&h) || p.links.picker.output == h {
                p.links.picker = Picker::default();
                list.push(id)
            }
        }
        list
    });
    for id in affected {
        if panel(id, |p| p.page) == Some(6) {
            page(id, 0)
        } else {
            refresh(id)
        }
    }
}
unsafe fn sources() -> Vec<HWND> {
    let mut v = visible_panels();
    v.retain(|&id| {
        panel(id, |p| {
            p.pair.is_none() && p.page != 3 && !p.motion.closing && p.links.live.is_none()
        }) == Some(true)
    });
    v.sort_by_key(|&id| edge::body(id).left);
    v
}
unsafe fn populate(h: HWND) {
    state(|a| {
        let l = a.panels[&h].links.picker.link;
        let labels = l.src.map(|id| {
            a.panels
                .get(&id)
                .map(|p| {
                    if p.links.title.is_empty() {
                        "Skysum".to_owned()
                    } else {
                        p.links.title.clone()
                    }
                })
                .unwrap_or_else(|| "New calculator".into())
        });
        let nums = values(a, l);
        let amounts = l.src.map(|id| {
            a.panels
                .get(&id)
                .and_then(|p| p.links.confirmed.clone())
                .unwrap_or_default()
        });
        let picker = &mut a.panels.get_mut(&h).unwrap().links.picker;
        picker.labels = labels;
        picker.ready = nums.is_some();
        picker.values = amounts;
        picker.error = if picker.ready {
            l.pair(&picker.values).err()
        } else {
            None
        };
    });
    refresh(h)
}
pub unsafe fn open(h: HWND, other: Option<HWND>) {
    let existing = panel(h, |p| p.links.live).flatten();
    let host = if panel(h, |p| p.pair.is_some()) == Some(true) {
        let Some(l) = existing else { return };
        l.src[0]
    } else {
        h
    };
    let l = existing.unwrap_or_else(|| Link {
        src: [
            h,
            other
                .or_else(|| sources().into_iter().find(|&id| id != h))
                .unwrap_or_default(),
        ],
        op: 0,
    });
    panel(host, |p| {
        p.links.picker = Picker {
            link: l,
            output: if existing.is_some() { h } else { null_mut() },
            ..Default::default()
        }
    });
    page(host, 6);
    populate(host);
    SetForegroundWindow(host);
}
pub unsafe fn handle(h: HWND, id: i32) {
    let Some((mut l, out)) = panel(h, |p| (p.links.picker.link, p.links.picker.output)) else {
        return;
    };
    match id {
        3 => {
            page(h, 0);
            return;
        }
        92 | 93 => {
            let i = (id - 92) as usize;
            if l.src[i].is_null() {
                page(h, 0);
                extra(h);
                return;
            }
            let list = sources()
                .into_iter()
                .filter(|&k| k != l.src[1 - i])
                .collect::<Vec<_>>();
            if list.is_empty() {
                page(h, 0);
                extra(h);
                return;
            }
            l.src[i] = list[list
                .iter()
                .position(|k| *k == l.src[i])
                .map_or(0, |j| (j + 1) % list.len())];
        }
        94 => l.src.swap(0, 1),
        95..=98 => l.op = (id - 95) as usize,
        101 => {
            if !out.is_null() {
                panel(out, edit);
                commit(out);
                refresh(out)
            }
            page(h, 0);
            return;
        }
        99 | 100 => {
            let Some(Ok(pair)) = state(|a| values(a, l).map(|v| l.pair(&v))) else {
                populate(h);
                return;
            };
            let pill = id == 99;
            if !out.is_null()
                && panel(out, |p| p.links.live.is_some() && !p.motion.closing) != Some(true)
            {
                page(h, 0);
                return;
            }
            if !out.is_null() && panel(out, |p| p.pair.is_some()) == Some(pill) {
                panel(out, |p| write(p, l, pair));
                page(h, 0);
                refresh(out);
                return;
            }
            let mut p = Panel::default();
            if pill {
                p.pair = Some(Default::default())
            } else {
                p.links.title = "Total".into()
            }
            write(&mut p, l, pair);
            let dest = window(if pill { "Result" } else { "Calculator" }, p);
            if dest.is_null() {
                return;
            }
            page(h, 0);
            adjacent(l.src[0], dest, pill);
            if !out.is_null() {
                hide(out)
            }
            return;
        }
        _ => return,
    }
    panel(h, |p| p.links.picker.link = l);
    populate(h)
}
pub unsafe fn drop_result(h: HWND, mut pt: POINT) {
    ClientToScreen(h, &mut pt);
    let dest = WindowFromPoint(pt);
    if h != dest && sources().contains(&dest) {
        open(h, Some(dest))
    }
}
pub fn rename(p: &mut Panel, k: usize) {
    let Some(text) = &mut p.links.rename else {
        return;
    };
    match k {
        8 => {
            text.pop();
        }
        13 => {
            p.links.title = text.trim().to_string();
            p.links.rename = None
        }
        27 => p.links.rename = None,
        _ => {
            if let Some(c) =
                char::from_u32(k as u32).filter(|c| !c.is_control() && text.chars().count() < 12)
            {
                text.push(c)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn link_arithmetic() {
        let mut l = Link::default();
        for (i, expected) in ["11", "5", "24", "2.666666667"].iter().enumerate() {
            l.op = i;
            assert_eq!(l.pair(&["8".into(), "3".into()]).unwrap().1, *expected)
        }
        assert_eq!(
            l.pair(&["3".into(), "0".into()]),
            Err(Problem::DivideByZero)
        );
    }
}
