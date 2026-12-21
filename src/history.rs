//! A single, bounded history shared by the calculators on the UI thread.
//! Only confirmed expressions and UTC timestamps go to disk. Reloads run
//! through the calculator parser, never through a shell or scripting engine.
use super::*;
use std::{
    cell::Ref,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    ptr::null,
    rc::Rc,
};
use windows_sys::Win32::{
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
    System::{
        SystemInformation::GetSystemTimeAsFileTime,
        Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    },
};

pub const LIMIT: usize = 500;
const MAX_FILE: u64 = 128 * 1024;
pub const SORT: i32 = 60;
pub const CLEAR: i32 = 61;
pub const CANCEL: i32 = 62;
pub const CONFIRM: i32 = 63;
pub const PREV: i32 = 64;
pub const NEXT: i32 = 65;
pub const UNDO: i32 = 66;
pub const ROW: i32 = 40;
pub const COPY: i32 = 80;
pub const FORGET: usize = 18;

#[derive(Default)]
pub struct View {
    pub page: usize,
    pub confirm: bool,
    pub copied: Option<usize>,
    wheel: i32,
}
#[derive(Clone, Default)]
pub struct History(Rc<RefCell<Log>>);

pub struct Entry {
    stamp: u64,
    pub date: u32,
    weekday: u16,
    pub hour: u16,
    pub minute: u16,
    pub expr: String,
    pub result: String,
}
#[derive(Default)]
pub struct Log {
    entries: Vec<Entry>,
    starts: Vec<usize>,
    undo: Vec<Entry>,
    path: Option<PathBuf>,
    pub oldest: bool,
    pub error: Option<&'static str>,
    blocked: bool,
}
fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}
fn timestamp() -> u64 {
    unsafe {
        let mut t = zeroed();
        GetSystemTimeAsFileTime(&mut t);
        ticks(t)
    }
}
fn local(stamp: u64) -> Option<SYSTEMTIME> {
    let f = FILETIME {
        dwHighDateTime: (stamp >> 32) as u32,
        dwLowDateTime: stamp as u32,
    };
    unsafe {
        let mut utc = zeroed();
        let mut local = zeroed();
        (FileTimeToSystemTime(&f, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(null(), &utc, &mut local) != 0)
            .then_some(local)
    }
}
fn day(t: &SYSTEMTIME) -> u32 {
    u32::from(t.wYear) * 10000 + u32::from(t.wMonth) * 100 + u32::from(t.wDay)
}
pub fn today() -> u32 {
    local(timestamp()).as_ref().map_or(0, day)
}
fn relative_day(date: u32, today: u32) -> Option<&'static str> {
    if date == today {
        return Some("Today");
    }
    let year = date / 10000;
    let month = date / 100 % 100;
    let d = date % 100;
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let next = if d < days {
        date + 1
    } else if month == 12 {
        (year + 1) * 10000 + 101
    } else {
        year * 10000 + (month + 1) * 100 + 1
    };
    (next == today).then_some("Yesterday")
}
impl Entry {
    pub fn heading(&self, today: u32) -> &'static str {
        const DAYS: [&str; 7] = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        relative_day(self.date, today).unwrap_or(DAYS[self.weekday as usize])
    }
    fn new(stamp: u64, expr: String, result: String) -> Option<Self> {
        let t = local(stamp)?;
        Some(Self {
            stamp,
            date: day(&t),
            weekday: t.wDayOfWeek,
            hour: t.wHour,
            minute: t.wMinute,
            expr,
            result,
        })
    }
}

// Use the current Windows user's DPAPI key. A failed decrypt must never
// trigger an automatic replacement of the existing archive.
fn protect(bytes: &[u8], seal: bool) -> io::Result<Vec<u8>> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_FILE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    unsafe {
        let mut out: CRYPT_INTEGER_BLOB = zeroed();
        let ok = if seal {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if out.pbData.is_null() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(data)
    }
}
fn decode(data: &[u8]) -> Option<Vec<Entry>> {
    let mut lines = std::str::from_utf8(data).ok()?.lines();
    if lines.next()? != "SS1" {
        return None;
    }
    let mut items = Vec::new();
    for line in lines {
        let (time, expr) = line.split_once(' ')?;
        if items.len() >= LIMIT || expr.is_empty() || expr.len() > MAX_EXPR || !expr.is_ascii() {
            return None;
        }
        let result = number(evaluate(expr).ok()?);
        items.push(Entry::new(time.parse().ok()?, expr.to_owned(), result)?);
    }
    items.sort_by_key(|e| std::cmp::Reverse(e.stamp));
    Some(items)
}
fn read_file(path: &Path) -> io::Result<Vec<Entry>> {
    let f = match fs::File::open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        other => other?,
    };
    let mut buf = Vec::new();
    f.take(MAX_FILE + 1).read_to_end(&mut buf)?;
    decode(&protect(&buf, false)?).ok_or_else(|| io::ErrorKind::InvalidData.into())
}
fn persist(path: &Path, items: &[Entry]) -> io::Result<()> {
    if items.is_empty() {
        return match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        };
    }
    let mut plain = b"SS1\n".to_vec();
    for e in items {
        writeln!(plain, "{} {}", e.stamp, e.expr)?
    }
    let data = protect(&plain, true)?;
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let temp = path.with_extension(format!("{}.{}.tmp", std::process::id(), timestamp()));
    let mut f = fs::File::create_new(&temp)?;
    let result = (|| {
        f.write_all(&data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
impl History {
    pub fn open(oldest: bool) -> Self {
        let path = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("Skysum").join("history.dat"));
        Self::load(path, oldest)
    }
    fn load(path: Option<PathBuf>, oldest: bool) -> Self {
        let mut log = Log {
            path,
            oldest,
            ..Default::default()
        };
        if let Some(path) = &log.path {
            match read_file(path) {
                Ok(items) => log.entries = items,
                Err(_) => {
                    log.blocked = true;
                    log.error = Some("Cannot read saved history")
                }
            }
        } else {
            log.error = Some("Session only")
        }
        log.paginate();
        Self(Rc::new(RefCell::new(log)))
    }
    pub fn read(&self) -> Ref<'_, Log> {
        self.0.borrow()
    }
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.read().entries.len()
    }
    pub fn expression(&self, i: usize) -> Option<String> {
        self.read().entry(i).map(|e| e.expr.clone())
    }
    pub fn record(&self, expr: &str, result: &str) {
        if let Some(e) = Entry::new(timestamp(), expr.to_owned(), result.to_owned()) {
            let mut log = self.0.borrow_mut();
            log.insert(e);
            log.save();
        }
    }
    #[cfg(feature = "film")]
    pub fn example(&self, expr: &str, days_ago: u64, hour: u16, minute: u16) {
        let mut t = local(timestamp()).unwrap();
        t.wHour = hour;
        t.wMinute = minute;
        unsafe {
            let mut f = zeroed();
            assert_ne!(
                windows_sys::Win32::System::Time::SystemTimeToFileTime(&t, &mut f),
                0
            );
            let stamp = ticks(f) - days_ago * 864_000_000_000;
            let date = FILETIME {
                dwLowDateTime: stamp as u32,
                dwHighDateTime: (stamp >> 32) as u32,
            };
            assert_ne!(FileTimeToSystemTime(&date, &mut t), 0);
            self.0.borrow_mut().insert(Entry {
                stamp,
                date: day(&t),
                weekday: t.wDayOfWeek,
                hour,
                minute,
                expr: expr.to_owned(),
                result: number(evaluate(expr).unwrap()),
            });
        }
    }
}
impl Log {
    fn insert(&mut self, e: Entry) {
        self.undo.clear();
        self.entries
            .retain(|old| old.date != e.date || old.expr != e.expr);
        let at = self.entries.partition_point(|old| old.stamp > e.stamp);
        self.entries.insert(at, e);
        self.entries.truncate(LIMIT);
        self.paginate();
    }
    fn save(&mut self) {
        if self.blocked {
            return;
        }
        if let Some(p) = &self.path {
            self.error = persist(p, &self.entries).err().map(|_| "History not saved");
        }
    }
    fn clear(&mut self) {
        if let Some(p) = &self.path {
            if persist(p, &[]).is_err() {
                self.error = Some("Could not clear history");
                return;
            }
        }
        self.blocked = false;
        self.error = None;
        self.undo = std::mem::take(&mut self.entries);
        self.paginate();
    }
    pub fn entry(&self, i: usize) -> Option<&Entry> {
        let n = if self.oldest {
            self.entries.len().checked_sub(i.checked_add(1)?)?
        } else {
            i
        };
        self.entries.get(n)
    }
    fn paginate(&mut self) {
        self.starts.clear();
        let (mut last, mut y) = (0, 0);
        for i in 0..self.entries.len() {
            let date = self.entry(i).unwrap().date;
            let same = last == date;
            if i == 0 || y + 67 + if same { 0 } else { 45 } > 355 {
                self.starts.push(i);
                y = 36 + 67;
            } else {
                y += 67 + if same { 0 } else { 45 }
            }
            last = date;
        }
    }
    pub fn pages(&self) -> usize {
        self.starts.len()
    }
    pub fn start(&self, page: usize) -> usize {
        self.starts.get(page).copied().unwrap_or(0)
    }
    pub fn count(&self, page: usize) -> usize {
        self.starts.get(page).map_or(0, |&n| {
            self.starts
                .get(page + 1)
                .copied()
                .unwrap_or(self.entries.len())
                - n
        })
    }
    pub fn rows(&self, page: usize) -> impl Iterator<Item = (usize, &Entry, i32, bool, bool)> {
        let (mut prev, mut y) = (0, 57);
        let first = self.start(page);
        let count = self.count(page);
        (0..count).map(move |i| {
            let e = self.entry(first + i).unwrap();
            let top = prev != e.date;
            if top {
                y += if i == 0 { 32 } else { 45 }
            }
            let bottom =
                i + 1 == count || self.entry(first + i + 1).is_none_or(|n| n.date != e.date);
            let pos = y;
            prev = e.date;
            y += 67;
            (i, e, pos, top, bottom)
        })
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn can_clear(&self) -> bool {
        !self.empty() || self.blocked
    }
}

pub fn controls(p: &Panel) -> &'static [i32] {
    if p.book.confirm {
        return &[CANCEL, CONFIRM];
    }
    let log = p.history.read();
    if log.empty() {
        return if log.can_undo() {
            &[3, UNDO]
        } else if log.can_clear() {
            &[3, CLEAR]
        } else {
            &[3]
        };
    }
    // Each page has one to four pairs of independently focusable controls.
    let n = log.count(p.book.page) * 2;
    if log.pages() > 1 {
        const PAGED: [i32; 13] = [SORT, PREV, NEXT, CLEAR, 3, 40, 80, 41, 81, 42, 82, 43, 83];
        &PAGED[..5 + n]
    } else {
        const SINGLE: [i32; 11] = [SORT, CLEAR, 3, 40, 80, 41, 81, 42, 82, 43, 83];
        &SINGLE[..3 + n]
    }
}

pub fn bounds(p: &Panel, id: i32) -> motion::Box4 {
    match id {
        SORT => [180., 12., 126., 34.],
        CLEAR => [11., 426., 98., 36.],
        3 => [224., 426., 84., 36.],
        CANCEL => [37., 253., 118., 36.],
        CONFIRM => [165., 253., 118., 36.],
        PREV => [109., 428., 28., 32.],
        NEXT => [195., 428., 28., 32.],
        UNDO => [100., 262., 120., 36.],
        ROW..=43 | COPY..=83 => {
            let copy = id >= COPY;
            let i = (id - if copy { COPY } else { ROW }) as usize;
            let log = p.history.read();
            let Some((_, _, y, _, _)) = log.rows(p.book.page).nth(i) else {
                return [0.; 4];
            };
            if copy {
                [264., y as f32 + 15., 36., 36.]
            } else {
                [17., y as f32 + 3., 245., 61.]
            }
        }
        _ => [0.; 4],
    }
}

fn reset(p: &mut Panel) {
    p.hot = -1;
    p.focus = 0;
    p.book.copied = None;
    p.copied = false;
    p.notice = None;
    p.motion.hover(-1, [0.; 4], now());
    p.motion.alpha = 0.;
    p.motion.change = Some(now());
}
pub unsafe fn changed() {
    let mut refresh_list = Vec::new();
    state(|a| {
        for (&h, p) in &mut a.panels {
            p.book = View::default();
            if p.page == 1 {
                reset(p);
                refresh_list.push(h)
            }
        }
    });
    for h in refresh_list {
        refresh(h)
    }
}
pub unsafe fn forget(h: HWND) {
    KillTimer(h, FORGET);
    if panel(h, |p| {
        let mut log = p.history.0.borrow_mut();
        let pending = log.can_undo();
        log.undo = Vec::new();
        pending
    }) == Some(true)
    {
        changed()
    }
}

pub unsafe fn navigate(h: HWND, key: usize) {
    panel(h, |p| {
        if p.book.confirm {
            return;
        }
        let last = p.history.read().pages().saturating_sub(1);
        let page = match key {
            36 => 0,
            35 => last,
            33 | 37 | 38 => p.book.page.saturating_sub(1),
            _ => (p.book.page + 1).min(last),
        };
        if page != p.book.page {
            p.book.page = page;
            reset(p)
        }
    });
    refresh(h);
}
pub unsafe fn wheel(h: HWND, delta: i16) {
    let steps = panel(h, |p| {
        if p.book.confirm {
            return 0;
        }
        p.book.wheel += i32::from(delta);
        let steps = p.book.wheel / 120;
        p.book.wheel %= 120;
        steps
    })
    .unwrap_or_default();
    for _ in 0..steps.abs().min(10) {
        navigate(h, if steps > 0 { 33 } else { 34 })
    }
}
pub unsafe fn handle(h: HWND, id: i32) {
    let Some((history, page_no, confirm)) =
        panel(h, |p| (p.history.clone(), p.book.page, p.book.confirm))
    else {
        return;
    };
    if confirm {
        match id {
            3 | CANCEL => {
                panel(h, |p| {
                    reset(p);
                    p.book.confirm = false;
                });
                refresh(h);
            }
            CONFIRM => {
                history.0.borrow_mut().clear();
                let main = state(|a| a.main);
                if history.read().can_undo() && SetTimer(main, FORGET, 6000, None) == 0 {
                    history.0.borrow_mut().undo.clear();
                }
                changed();
            }
            _ => {}
        }
        return;
    }
    match id {
        3 => page(h, 0),
        SORT => {
            let oldest = {
                let mut log = history.0.borrow_mut();
                log.oldest = !log.oldest;
                log.paginate();
                log.oldest
            };
            if !state(|a| a.testing) {
                save_pref("OldestFirst", oldest as u32)
            }
            changed();
        }
        PREV => navigate(h, 33),
        NEXT => navigate(h, 34),
        CLEAR if history.read().can_clear() => {
            panel(h, |p| {
                reset(p);
                p.book.confirm = true;
                p.focus = CANCEL;
            });
            refresh(h)
        }
        UNDO if history.read().can_undo() => {
            let mut log = history.0.borrow_mut();
            log.entries = std::mem::take(&mut log.undo);
            log.paginate();
            log.save();
            drop(log);
            KillTimer(state(|a| a.main), FORGET);
            changed();
        }
        ROW..=43 | COPY..=83 => {
            let copy = id >= COPY;
            let i = (id - if copy { COPY } else { ROW }) as usize;
            let log = history.read();
            if i >= log.count(page_no) {
                return;
            }
            let at = log.start(page_no) + i;
            if copy {
                let text = log.entry(at).unwrap().result.replace('.', ",");
                drop(log);
                let result = clipboard::write(h, &text);
                panel(h, |p| {
                    p.copied = result.is_ok();
                    p.book.copied = result.is_ok().then_some(i);
                    p.motion.check = result.is_ok().then(now);
                    p.notice = result.err();
                });
                if result.is_ok() {
                    SetTimer(h, COPIED, 950, None);
                }
                refresh(h);
            } else {
                drop(log);
                panel(h, |p| p.recall(at));
                links::commit(h);
                page(h, 0);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn archive(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "skysum-test-{name}-{}-{}.dat",
            std::process::id(),
            timestamp()
        ))
    }
    #[test]
    fn saved_expressions_survive_restart_and_clear() {
        let file = archive("restore");
        let h = History::load(Some(file.clone()), false);
        h.record("1240+385.5+96", "1721.5");
        h.record("1/3*3", "1");
        assert_eq!(h.read().error, None);
        drop(h);
        let bytes = fs::read(&file).unwrap();
        assert!(!bytes.windows(6).any(|w| w == b"385.5+"));
        let h = History::load(Some(file.clone()), true);
        assert_eq!(h.len(), 2);
        assert_eq!(h.expression(0).as_deref(), Some("1240+385.5+96"));
        assert_eq!(h.read().entry(1).unwrap().result, "1");
        h.0.borrow_mut().clear();
        assert!(!file.exists());
        assert!(h.read().can_undo());
        let reopened = History::load(Some(file), false);
        assert_eq!(reopened.len(), 0);
        assert!(!reopened.read().can_undo());
    }
    #[test]
    fn unreadable_archive_is_not_silently_overwritten() {
        let path = archive("unreadable");
        let bytes = b"not a saved archive";
        fs::write(&path, bytes).unwrap();
        let h = History::load(Some(path.clone()), false);
        h.record("1+3", "4");
        assert!(h.read().blocked);
        assert_eq!(h.len(), 1);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        h.0.borrow_mut().clear();
        assert!(!path.exists());
        assert!(!h.read().blocked);
    }
    #[test]
    fn malformed_records_rejected() {
        let time = timestamp();
        for line in ["1/0", "1+#", "(", "", "((4", "1\t3", "1 1", "⌘"] {
            assert!(
                decode(format!("SS1\n{time} {line}\n").as_bytes()).is_none(),
                "{line}"
            );
        }
        assert!(decode(b"SS2\n").is_none());
        assert!(decode(b"SS1\n18446744073709551615 1\n").is_none());
        assert!(decode(format!("SS1\n{}", format!("{time} 1\n").repeat(501)).as_bytes()).is_none());
    }
    #[test]
    fn date_boundaries() {
        assert_eq!(relative_day(20261220, 20261220), Some("Today"));
        for (a, b) in [
            (20261231, 20270101),
            (20260430, 20260501),
            (20240229, 20240301),
            (20260228, 20260301),
            (21000228, 21000301),
        ] {
            assert_eq!(relative_day(a, b), Some("Yesterday"));
        }
        assert_eq!(relative_day(20240228, 20240301), None);
    }
    #[test]
    fn same_day_duplicates_move_to_front_and_windows_share_recall() {
        let mut a = Panel::default();
        let mut b = Panel {
            history: a.history.clone(),
            ..Default::default()
        };
        for k in "100+5%=1/0=7=100+5%=".chars() {
            a.key(k)
        }
        assert_eq!(b.history.len(), 2);
        b.recall(0);
        assert_eq!(b.value(), "105");
        b.key('+');
        b.key('1');
        b.key('=');
        assert_eq!(a.history.len(), 3);
        assert_eq!(a.value(), "105");
        a.recall(0);
        assert_eq!(a.value(), "106");
    }
    #[test]
    fn all_pages_fit_and_every_row_has_two_separate_actions() {
        let mut p = Panel {
            page: 1,
            ..Default::default()
        };
        let stamp = timestamp();
        for i in 0..515 {
            let mut log = p.history.0.borrow_mut();
            let value = i.to_string();
            let when = stamp - (515 - i) * 864_000_000_000;
            log.insert(Entry::new(when, value.clone(), value).unwrap());
        }
        assert_eq!(p.history.len(), 500);
        assert_eq!(p.history.expression(0).as_deref(), Some("514"));
        for oldest in [true, false] {
            let mut log = p.history.0.borrow_mut();
            log.oldest = oldest;
            log.paginate();
            drop(log);
            let log = p.history.read();
            let mut total = 0;
            for page in 0..log.pages() {
                p.book.page = page;
                assert!((1..=4).contains(&log.count(page)));
                for (_, e, y, _, _) in log.rows(page) {
                    assert!(y >= 89 && y + 71 < 418);
                    assert_eq!(
                        e.result,
                        if oldest { 15 + total } else { 514 - total }.to_string()
                    );
                    total += 1;
                }
                for &id in controls(&p) {
                    let [x, y, w, h] = bounds(&p, id);
                    assert_eq!(ui::hit(&p, (x + w / 2.) as i32, (y + h / 2.) as i32), id);
                }
            }
            assert_eq!(total, 500);
        }
        p.book.confirm = true;
        assert_eq!(controls(&p), [CANCEL, CONFIRM]);
        assert_eq!(ui::hit(&p, 282, 120), -1);
        assert_eq!(ui::hit(&p, 53, 444), -1);
        assert_eq!(ui::hit(&p, 222, 271), CONFIRM);
    }
    #[test]
    fn repeated_days_are_not_deduplicated_across_dates() {
        let mut log = Log::default();
        let now = timestamp();
        for age in [2, 1, 0] {
            log.insert(
                Entry::new(now - age * 864_000_000_000, "45*2".into(), "90".into()).unwrap(),
            );
        }
        assert_eq!(log.entries.len(), 3);
    }
}
