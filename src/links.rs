//! A group owns an ordered selection of independent source windows.
//! Only confirmed fixed-point amounts participate, never intermediate input.
use super::*;
pub const LINK: i32 = 90;
pub const NAME: i32 = 91;
#[derive(Default, Clone)]
pub struct Link {
    pub src: Vec<HWND>,
    pub negative: Vec<bool>,
    pub op: usize,
}
impl Link {
    pub fn new(src: Vec<HWND>) -> Self {
        Self {
            negative: vec![false; src.len()],
            src,
            op: 0,
        }
    }
    fn toggle(&mut self, h: HWND) {
        if let Some(i) = self.src.iter().position(|&s| s == h) {
            self.src.remove(i);
            self.negative.remove(i);
        } else {
            self.src.push(h);
            self.negative.push(false)
        }
        if self.src.len() != 2 {
            self.op = 0
        }
    }
    fn flip(&mut self, h: HWND) {
        if self.op >= 2 {
            return;
        }
        if let Some(i) = self.src.iter().position(|&s| s == h) {
            self.negative[i] = !self.negative[i]
        }
    }
    fn pair(&self, v: &[String]) -> Result<(String, String), Problem> {
        if v.len() < 2 || v.len() != self.src.len() {
            return Err(Problem::Incomplete);
        }
        let expr = if self.op >= 2 {
            if v.len() != 2 {
                return Err(Problem::Incomplete);
            }
            format!(
                "({}){}({})",
                v[0],
                if self.op == 2 { '*' } else { '/' },
                v[1]
            )
        } else {
            let mut e = String::new();
            let mut sum = 0i128;
            for (i, n) in v.iter().enumerate() {
                let neg = self.negative[i];
                let x = evaluate(n)?;
                sum = sum
                    .checked_add(if neg { -x } else { x })
                    .ok_or(Problem::OutOfRange)?;
                if neg ^ n.starts_with('-') {
                    e.push('-')
                } else if i != 0 {
                    e.push('+')
                }
                e.push_str(n.trim_start_matches('-'))
            }
            // A large group can exceed the editor's line or intermediate limits.
            // Preserve its exact total without truncating a single operand.
            if e.len() > MAX_EXPR || evaluate(&e) != Ok(sum) {
                number(sum)
            } else {
                e
            }
        };
        let amount = number(evaluate(&expr)?);
        Ok((expr, amount))
    }
}
#[derive(Default)]
pub struct Row {
    pub id: HWND,
    pub name: String,
    pub amount: String,
}
#[derive(Default)]
pub struct Picker {
    pub keys: Vec<i32>,
    pub link: Link,
    pub output: HWND,
    pub rows: Vec<Row>,
    pub offset: usize,
    pub ready: bool,
    pub error: Option<Problem>,
}
#[derive(Default)]
pub struct Data {
    pub title: String,
    pub join: HWND,
    pub rename: Option<String>,
    pub confirmed: Option<String>,
    pub live: Option<Link>,
    pub frozen: bool,
    pub highlighted: bool,
    pub picker: Picker,
    pub drag: Option<POINT>,
}
fn compute(a: &App, l: &Link) -> Option<Result<(String, String), Problem>> {
    let nums = l
        .src
        .iter()
        .map(|h| {
            let p = a.panels.get(h)?;
            if p.links.live.is_some() || p.motion.closing || p.pair.is_some() {
                return None;
            }
            p.links.confirmed.clone()
        })
        .collect::<Option<Vec<_>>>()?;
    Some(l.pair(&nums))
}
impl Picker {
    pub fn buttons(&mut self) {
        self.keys = vec![92, 93, 103, 102];
        for i in 0..self.rows.len().saturating_sub(self.offset).min(4) as i32 {
            self.keys.extend([110 + i, 114 + i])
        }
        if self.link.src.len() == 2 {
            self.keys.extend(94..=98)
        }
        self.keys.extend([99, 100]);
        if !self.output.is_null() {
            self.keys.push(101)
        }
        self.keys.push(3)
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
pub unsafe fn highlight(h: HWND, on: bool) {
    if let Some(link) = panel(h, |p| p.links.live.clone()).flatten() {
        for id in &link.src {
            if panel(*id, |p| {
                std::mem::replace(&mut p.links.highlighted, on) != on
            }) == Some(true)
            {
                refresh(*id)
            }
        }
        if on {
            wires::show(h, None)
        }
    }
}
pub unsafe fn flip(dest: HWND, source: HWND) {
    let Some(mut l) = panel(dest, |p| p.links.live.clone()).flatten() else {
        return;
    };
    if !l.src.contains(&source) || l.op >= 2 {
        return;
    }
    l.flip(source);
    if let Some(Ok(pair)) = state(|a| compute(a, &l)) {
        panel(dest, |p| write(p, l, pair));
        refresh(dest);
        wires::show(dest, Some(source))
    }
}
pub unsafe fn add(dest: HWND) {
    let Some(first) = panel(dest, |p| {
        p.links
            .live
            .as_ref()
            .filter(|l| l.op == 0)
            .and_then(|l| l.src.first().copied())
    })
    .flatten() else {
        return;
    };
    let new = extra(first);
    panel(new, |p| p.links.join = dest);
    refresh(new)
}
unsafe fn attach(dest: HWND, source: HWND) {
    let Some(mut l) = panel(dest, |p| p.links.live.clone()).flatten() else {
        return;
    };
    if l.op != 0 || l.src.contains(&source) || dest == source {
        return;
    }
    l.toggle(source);
    if let Some(Ok(pair)) = state(|a| compute(a, &l)) {
        panel(dest, |p| write(p, l, pair));
        refresh(dest);
        wires::show(dest, Some(source));
    } else {
        open(dest, None)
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
                let l = p.links.live.as_ref()?;
                if !l.src.contains(&h) {
                    return None;
                }
                Some((dest, l.clone(), compute(a, l)?))
            })
            .collect::<Vec<_>>()
    });
    for (dest, l, res) in affected {
        let valid = res.is_ok();
        panel(dest, |p| match res {
            Ok(pair) => write(p, l, pair),
            Err(_) => freeze(p),
        });
        refresh(dest);
        if valid {
            wires::show(dest, Some(h))
        } else {
            wires::clear()
        }
    }
    if let Some(dest) = panel(h, |p| {
        if p.done && p.result().is_ok() {
            std::mem::take(&mut p.links.join)
        } else {
            null_mut()
        }
    })
    .filter(|d| !d.is_null())
    {
        attach(dest, h)
    }
    refresh_pickers();
}
pub unsafe fn closed(h: HWND) {
    wires::clear();
    let affected = state(|a| {
        let mut list = vec![];
        for (&id, p) in &mut a.panels {
            if p.links.live.as_ref().is_some_and(|l| l.src.contains(&h)) {
                freeze(p);
                list.push(id)
            }
            if p.links.picker.link.src.contains(&h) || p.links.picker.output == h {
                p.links.picker = Picker::default();
                list.push(id)
            }
            if p.links.join == h {
                p.links.join = null_mut();
                list.push(id)
            }
            p.links.highlighted = false;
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
unsafe fn refresh_pickers() {
    for host in visible_panels() {
        if panel(host, |p| p.page) == Some(6) {
            populate(host)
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
    let list = sources();
    state(|a| {
        let Some(host) = a.panels.get(&h) else { return };
        let l = &host.links.picker.link;
        let result = compute(a, l);
        let mut ids = l.src.clone();
        for id in list {
            if !ids.contains(&id) {
                ids.push(id)
            }
        }
        let rows = ids
            .into_iter()
            .filter_map(|id| {
                let p = a.panels.get(&id)?;
                Some(Row {
                    id,
                    name: if p.links.title.is_empty() {
                        "Skysum".into()
                    } else {
                        p.links.title.clone()
                    },
                    amount: p.links.confirmed.clone().unwrap_or_default(),
                })
            })
            .collect::<Vec<_>>();
        let picker = &mut a.panels.get_mut(&h).unwrap().links.picker;
        picker.ready = picker.link.src.len() >= 2 && result.is_some();
        picker.error = result.and_then(Result::err);
        picker.offset = picker.offset.min(rows.len().saturating_sub(1) / 4 * 4);
        picker.rows = rows;
        picker.buttons();
    });
    refresh(h)
}
pub unsafe fn open(h: HWND, other: Option<HWND>) {
    wires::clear();
    let existing = panel(h, |p| p.links.live.clone()).flatten();
    let host = if panel(h, |p| p.pair.is_some()) == Some(true) {
        let Some(&id) = existing.as_ref().and_then(|l| l.src.first()) else {
            return;
        };
        id
    } else {
        h
    };
    let out = if existing.is_some() { h } else { null_mut() };
    let link = existing.unwrap_or_else(|| {
        let mut selected = vec![h];
        if let Some(second) = other.or_else(|| {
            sources()
                .into_iter()
                .find(|&k| k != h && panel(k, |p| p.links.confirmed.is_some()) == Some(true))
        }) {
            selected.push(second)
        }
        Link::new(selected)
    });
    panel(host, |p| {
        p.links.picker = Picker {
            link,
            output: out,
            ..Default::default()
        }
    });
    page(host, 6);
    populate(host);
    SetForegroundWindow(host);
}
pub unsafe fn handle(h: HWND, id: i32) {
    let Some((mut l, out)) = panel(h, |p| (p.links.picker.link.clone(), p.links.picker.output))
    else {
        return;
    };
    match id {
        3 => {
            page(h, 0);
            return;
        }
        92 | 93 => {
            panel(h, |p| {
                let k = &mut p.links.picker;
                k.offset = if id == 92 {
                    k.offset.saturating_sub(4)
                } else {
                    k.offset + 4
                }
            });
        }
        94 if l.src.len() == 2 => {
            l.src.swap(0, 1);
        }
        95..=98 if l.src.len() == 2 => {
            l.op = if id >= 97 { (id - 95) as usize } else { 0 };
            l.negative = vec![false, id == 96];
        }
        102 => {
            page(h, 0);
            if !out.is_null()
                && panel(out, |p| p.links.live.as_ref().is_some_and(|l| l.op == 0)) == Some(true)
            {
                add(out)
            } else {
                extra(h);
            }
            return;
        }
        103 => {
            let list = sources();
            for id in list {
                if !l.src.contains(&id) && panel(id, |p| p.links.confirmed.is_some()) == Some(true)
                {
                    l.toggle(id)
                }
            }
        }
        110..=117 => {
            let Some(k) = panel(h, |p| {
                let pick = &p.links.picker;
                pick.rows
                    .get(pick.offset + ((id - 110) % 4) as usize)
                    .map(|r| r.id)
            })
            .flatten() else {
                return;
            };
            if id >= 114 || !l.src.contains(&k) {
                l.toggle(k)
            } else {
                l.flip(k)
            }
            // Keep row positions stable as entries are selected or removed.
            panel(h, |p| {
                let pick = &mut p.links.picker;
                pick.link = l;
                pick.buttons();
                let result = &pick.link;
                pick.ready = result.src.len() >= 2
                    && result.src.iter().all(|id| {
                        pick.rows
                            .iter()
                            .any(|r| r.id == *id && !r.amount.is_empty())
                    });
            });
            let status = state(|a| compute(a, &a.panels[&h].links.picker.link));
            panel(h, |p| p.links.picker.error = status.and_then(Result::err));
            refresh(h);
            return;
        }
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
            let Some(Ok(pair)) = state(|a| compute(a, &l)) else {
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
                wires::show(out, None);
                return;
            }
            let mut p = Panel::default();
            if pill {
                p.pair = Some(Default::default())
            } else {
                p.links.title = "Total".into()
            }
            let anchor = l.src[0];
            write(&mut p, l, pair);
            let dest = window(if pill { "Result" } else { "Calculator" }, p);
            if dest.is_null() {
                return;
            }
            page(h, 0);
            adjacent(anchor, dest, pill);
            if !out.is_null() {
                hide(out)
            }
            wires::show(dest, None);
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
    if panel(dest, |p| {
        p.pair.is_some() && p.links.live.as_ref().is_some_and(|l| l.op == 0)
    }) == Some(true)
    {
        attach(dest, h);
        return;
    }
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
    fn arithmetic() {
        let mut l = Link::new(vec![null_mut(); 2]);
        let v = ["8".into(), "3".into()];
        for (i, expected) in ["11", "5", "24", "2.666666667"].iter().enumerate() {
            l.negative[1] = i == 1;
            l.op = if i > 1 { i } else { 0 };
            assert_eq!(l.pair(&v).unwrap().1, *expected)
        }
        assert_eq!(
            l.pair(&["1".into(), "0".into()]),
            Err(Problem::DivideByZero)
        );
    }
    #[test]
    fn groups() {
        let mut l = Link::new(vec![null_mut(); 4]);
        l.negative[3] = true;
        assert_eq!(
            l.pair(&["1127".into(), "1246".into(), "240".into(), "500".into()])
                .unwrap()
                .1,
            "2113"
        );
        assert_eq!(
            l.pair(&["0.1".into(), "0.2".into(), "-1".into(), "-1".into()])
                .unwrap()
                .1,
            "0.3"
        );
        let l = Link::new(vec![null_mut(); 300]);
        assert_eq!(l.pair(&vec!["0.01".into(); 300]).unwrap().1, "3")
    }
}
