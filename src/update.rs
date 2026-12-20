//! Stable GitHub releases, explicit install and a pinned Ed25519 verification key.
use super::*;
use std::{
    ffi::c_void,
    ptr::null,
    sync::mpsc,
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Networking::WinHttp::*;
pub const DAILY: i32 = 86;
pub const CHECK: i32 = 87;
pub const LATER: i32 = 88;
pub const GET: i32 = 89;
pub const WAKE: usize = 19;
pub const POLL: usize = 20;
const DAY: u32 = 86400;
const REPO: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/");
const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32);
impl Version {
    pub fn parse(tag: &str) -> Option<Self> {
        let mut parts = tag.split('.');
        let mut v = 0;
        for _ in 0..3 {
            let s = parts.next()?;
            if s.len() > 3
                || s.is_empty()
                || (s.len() > 1 && s.starts_with('0'))
                || !s.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            v = v * 1000 + s.parse::<u32>().ok()?;
        }
        parts.next().is_none().then_some(Self(v))
    }
    fn location(url: &str) -> Option<Self> {
        let (base, tag) = url.rsplit_once('/')?;
        if !base.eq_ignore_ascii_case(concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/tag")) {
            return None;
        }
        Self::parse(tag.strip_prefix('v')?)
    }
    fn newer(self) -> bool {
        self.0 < 1_000_000_000 && Self::parse(CURRENT).is_some_and(|v| self > v)
    }
    fn download(self) -> String {
        format!("{REPO}download/v{self}/Skysum.exe")
    }
}
impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}.{}.{}",
            self.0 / 1_000_000,
            self.0 / 1000 % 1000,
            self.0 % 1000
        )
    }
}
struct Handle(*mut c_void);
impl Handle {
    fn new(h: *mut c_void) -> Option<Self> {
        if h.is_null() {
            None
        } else {
            Some(Self(h))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn get(host: &str, path: &str, limit: usize) -> Option<Vec<u8>> {
    unsafe {
        let session = Handle::new(WinHttpOpen(
            windows_sys::w!("Skysum"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 10000) == 0 {
            return None;
        }
        let conn = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            conn.0,
            windows_sys::w!("GET"),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH,
        ))?;
        let flags = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        let mut status = 0u32;
        let mut len = 4;
        if WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&flags as *const u32).cast(),
            4,
        ) == 0
            || WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
            || WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut len,
                null_mut(),
            ) == 0
            || status != 200
        {
            return None;
        }
        let mut buf = [0u8; 16384];
        let mut out = Vec::new();
        loop {
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut len) == 0
                || out.len() + len as usize > limit
            {
                return None;
            }
            if len == 0 {
                return Some(out);
            }
            out.extend_from_slice(&buf[..len as usize]);
        }
    }
}
#[derive(Debug)]
struct Release {
    version: Version,
    notes: Vec<String>,
}
fn parse_release(data: &[u8]) -> Option<Release> {
    let r: serde_json::Value = serde_json::from_slice(data).ok()?;
    if r["draft"] != false || r["prerelease"] != false {
        return None;
    }
    let version = Version::location(r["html_url"].as_str()?)?;
    if r["tag_name"] != format!("v{version}") {
        return None;
    }
    let assets = r["assets"].as_array()?;
    if version.newer()
        && !["Skysum.exe", "Skysum.exe.sig"].iter().all(|name| {
            assets
                .iter()
                .any(|a| a["name"] == *name && a["state"] == "uploaded")
        })
    {
        return None;
    }
    let notes = r["body"]
        .as_str()
        .unwrap_or_default()
        .lines()
        .filter_map(|s| s.trim().strip_prefix("- "))
        .take(4)
        .map(|s| s.chars().filter(|c| !c.is_control()).take(100).collect())
        .collect();
    Some(Release { version, notes })
}
fn latest() -> Option<Release> {
    let repo = env!("CARGO_PKG_REPOSITORY").strip_prefix("https://github.com/")?;
    parse_release(&get(
        "api.github.com",
        &format!("/repos/{repo}/releases/latest"),
        512 * 1024,
    )?)
}
fn verified(v: Version, exe: &[u8], sig: &[u8]) -> bool {
    use sha2::{Digest, Sha256};
    let Ok(key) = ed25519_dalek::VerifyingKey::from_bytes(include_bytes!("../update.pub")) else {
        return false;
    };
    let Ok(signature) = ed25519_dalek::Signature::from_slice(sig) else {
        return false;
    };
    let mut msg = format!("Skysum-windows-x64/v{v}\n").into_bytes();
    msg.extend_from_slice(&Sha256::digest(exe));
    key.verify_strict(&msg, &signature).is_ok()
}
fn package(v: Version) -> Option<Vec<u8>> {
    let url = v.download();
    let path = url.strip_prefix("https://github.com")?;
    let sig = get("github.com", &format!("{path}.sig"), 64)?;
    let exe = get("github.com", path, 8 * 1024 * 1024)?;
    verified(v, &exe, &sig).then_some(exe)
}
enum Reply {
    Check(Option<Release>),
    Install(Option<Vec<u8>>),
}
// Keep the running image until the replacement reports a working tray.
unsafe fn replace(exe: &[u8]) -> std::io::Result<()> {
    use std::{
        env, fs,
        io::{Error, Write},
        process::Command,
        thread,
        time::Duration,
    };
    let dest = env::current_exe()?;
    let pid = std::process::id();
    let tmp = dest.with_extension(format!("{pid}.new"));
    let old = dest.with_extension(format!("{pid}.previous"));
    let mut f = fs::File::create_new(&tmp)?;
    let write = f.write_all(exe).and_then(|_| f.sync_all());
    drop(f);
    if let Err(e) = write.and_then(|_| {
        if old.exists() {
            return Err(Error::other("Backup path occupied"));
        }
        fs::rename(&dest, &old)
    }) {
        let _ = fs::remove_file(tmp);
        return Err(e);
    }
    let main = state(|a| a.main);
    let result = (|| {
        fs::rename(&tmp, &dest)?;
        if SetWindowTextW(main, windows_sys::w!("Skysum restarting")) == 0 {
            return Err(Error::last_os_error());
        }
        let mut child = Command::new(&dest).arg("--updated").spawn()?;
        for _ in 0..100 {
            thread::sleep(Duration::from_millis(40));
            if matches!(child.try_wait(), Ok(Some(_))) {
                break;
            }
            let h = FindWindowW(windows_sys::w!("SkysumPanel"), windows_sys::w!("Skysum"));
            let mut id = 0;
            if !h.is_null()
                && GetWindowThreadProcessId(h, &mut id) != 0
                && id == child.id()
                && !GetPropW(h, windows_sys::w!("SkysumReady")).is_null()
            {
                return Ok(());
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        Err(Error::other("Startup failed"))
    })();
    if result.is_err() {
        SetWindowTextW(main, windows_sys::w!("Skysum"));
        if !tmp.exists() {
            fs::rename(&dest, &tmp)?
        }
        fs::rename(old, dest)?;
        let _ = fs::remove_file(tmp);
    } else {
        let _ = fs::remove_file(old);
    }
    result
}
unsafe fn install(v: Version) {
    let main = state(|a| a.main);
    let (send, recv) = mpsc::channel();
    if state(|a| a.testing || a.updates.status.busy || a.updates.status.available != Some(v)) {
        return;
    }
    state(|a| {
        a.updates.status.busy = true;
        a.updates.status.installing = true;
        a.updates.status.install_failed = false;
        a.updates.request = Some(recv);
    });
    if SetTimer(main, POLL, 120, None) == 0
        || std::thread::Builder::new()
            .spawn(move || {
                let _ = send.send(Reply::Install(package(v)));
            })
            .is_err()
    {
        installed(None)
    }
    repaint_all()
}
unsafe fn installed(bytes: Option<Vec<u8>>) {
    let main = state(|a| a.main);
    KillTimer(main, POLL);
    if bytes.is_some_and(|b| replace(&b).is_ok()) {
        tray(NIM_DELETE);
        PostQuitMessage(0);
        return;
    }
    state(|a| {
        let m = &mut a.updates;
        m.request = None;
        m.status.installing = false;
        m.status.busy = false;
        m.status.install_failed = true;
    });
    repaint_all()
}
#[derive(Clone, Copy, Default)]
pub struct Status {
    pub daily: bool,
    pub busy: bool,
    pub installing: bool,
    pub install_failed: bool,
    pub failed: bool,
    pub checked: u32,
    pub available: Option<Version>,
}
fn seconds() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as u32
}
fn remaining(t: u32, last: u32) -> u32 {
    if last == 0 || last > t {
        0
    } else {
        DAY.saturating_sub(t - last)
    }
}
impl Status {
    pub fn subtitle(self) -> String {
        if self.installing {
            return "Verifying update · Will restart".into();
        }
        if self.install_failed {
            return "Update failed · Try again".into();
        }
        if self.busy {
            return "Contacting GitHub…".into();
        }
        if self.failed {
            return "GitHub unavailable · Try again".into();
        }
        if let Some(v) = self.available {
            return format!("Version {v} available");
        }
        if self.checked == 0 {
            return "GitHub · Stable releases".into();
        }
        let age = seconds().saturating_sub(self.checked);
        if age < 60 {
            "Up to date · Checked just now".into()
        } else if age < 3600 {
            format!("Last checked {} min ago", age / 60)
        } else if age < DAY {
            format!("Last checked {} h ago", age / 3600)
        } else {
            format!("Last checked {} d ago", age / DAY)
        }
    }
    fn finish(&mut self, result: Option<Version>, time: u32) {
        self.busy = false;
        self.failed = result.is_none();
        if let Some(v) = result {
            self.checked = time;
            self.available = v.newer().then_some(v);
        }
    }
}
#[derive(Default)]
pub struct Manager {
    pub status: Status,
    last: u32,
    notes: Option<Release>,
    request: Option<mpsc::Receiver<Reply>>,
    manual: Option<HWND>,
}
impl Manager {
    pub unsafe fn load() -> Self {
        let last = reg(PREF, "UpdateAttempt").unwrap_or(0);
        let checked = reg(PREF, "UpdateChecked").unwrap_or(0);
        Self {
            status: Status {
                daily: reg(PREF, "DailyUpdates") != Some(0),
                checked,
                available: reg(PREF, "NewVersion").map(Version).filter(|v| v.newer()),
                failed: last > checked,
                ..Default::default()
            },
            last,
            ..Default::default()
        }
    }
}
pub unsafe fn schedule() {
    let (main, on, last) =
        state(|a| (a.main, !a.testing && a.updates.status.daily, a.updates.last));
    KillTimer(main, WAKE);
    if on {
        let delay = remaining(seconds(), last).max(10);
        SetTimer(main, WAKE, delay * 1000, None);
    }
}
pub unsafe fn wake() {
    if state(|a| a.updates.status.daily && remaining(seconds(), a.updates.last) == 0) {
        start(None)
    } else {
        schedule()
    }
}
pub fn cancel_prompt(h: HWND) {
    state(|a| {
        if a.updates.manual == Some(h) {
            a.updates.manual = None
        }
    })
}
unsafe fn start(manual: Option<HWND>) {
    let main = state(|a| a.main);
    let t = seconds();
    let launch = state(|a| {
        if a.testing {
            return false;
        }
        let m = &mut a.updates;
        if m.status.busy {
            if manual.is_some() {
                m.manual = manual
            }
            return false;
        }
        m.manual = manual;
        m.last = t;
        m.status.busy = true;
        true
    });
    if !launch {
        return;
    }
    save_pref("UpdateAttempt", t);
    schedule();
    let (send, recv) = mpsc::channel();
    state(|a| a.updates.request = Some(recv));
    if SetTimer(main, POLL, 120, None) == 0 {
        complete(None);
        return;
    }
    // No panel state, paths, results or clipboard data cross the thread boundary.
    if std::thread::Builder::new()
        .spawn(move || {
            let _ = send.send(Reply::Check(latest()));
        })
        .is_err()
    {
        complete(None)
    }
    repaint_all();
}
pub unsafe fn poll() {
    let response = state(|a| match a.updates.request.as_ref()?.try_recv() {
        Ok(v) => Some(v),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => Some(if a.updates.status.installing {
            Reply::Install(None)
        } else {
            Reply::Check(None)
        }),
    });
    match response {
        Some(Reply::Check(v)) => complete(v),
        Some(Reply::Install(b)) => installed(b),
        None => {}
    }
}
unsafe fn complete(release: Option<Release>) {
    let result = release.as_ref().map(|r| r.version);
    let (h, main, info) = state(|a| {
        let m = &mut a.updates;
        m.request = None;
        if release.is_some() {
            m.notes = release;
            m.status.install_failed = false;
        }
        m.status.finish(result, seconds());
        (m.manual.take(), a.main, m.status)
    });
    KillTimer(main, POLL);
    if result.is_some() {
        save_pref("UpdateChecked", info.checked);
        save_pref("NewVersion", info.available.map_or(0, |v| v.0));
        if let (Some(h), Some(v)) = (h, info.available) {
            if panel(h, |p| p.page == 2 && !p.motion.closing) == Some(true)
                && IsWindowVisible(h) != 0
            {
                offer(h, v);
            }
        }
    }
    repaint_all();
}
pub unsafe fn offer(h: HWND, v: Version) {
    let notes = state(|a| {
        a.updates
            .notes
            .as_ref()
            .filter(|r| r.version == v)
            .map(|r| r.notes.clone())
    });
    if notes.is_none() && !state(|a| a.testing) {
        page(h, 2);
        start(Some(h));
        return;
    }
    panel(h, |p| {
        p.offer = Some(v);
        p.notes = notes.unwrap_or_default()
    });
    page(h, 5);
    panel(h, |p| p.focus = LATER);
}
pub unsafe fn action(h: HWND, id: i32) {
    match id {
        DAILY => {
            let (on, test) = state(|a| {
                a.updates.status.daily = !a.updates.status.daily;
                (a.updates.status.daily, a.testing)
            });
            if !test {
                save_pref("DailyUpdates", on as u32)
            }
            panel(h, |p| {
                p.motion.turning = DAILY;
                p.motion.turn = Some(now())
            });
            schedule();
            refresh(h);
            repaint_all();
        }
        CHECK => {
            let info = state(|a| a.updates.status);
            if let Some(v) = info.available.filter(|_| !info.failed && !info.busy) {
                offer(h, v)
            } else {
                start(Some(h))
            }
        }
        GET => {
            let Some(v) = panel(h, |p| p.offer).flatten().filter(|v| v.newer()) else {
                return;
            };
            if state(|a| a.testing) {
                return;
            }
            install(v)
        }
        LATER => page(h, 2),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_stable_tags_from_this_repo() {
        let base = format!("{REPO}tag/v");
        assert_eq!(
            Version::location(&(base.clone() + "1.12.3"))
                .unwrap()
                .to_string(),
            "1.12.3"
        );
        assert!(Version::parse("0.10.0") > Version::parse("0.9.9"));
        for bad in [
            "0.7.0-rc1",
            "1.2",
            "1.2.3.4",
            "1.2.03",
            "1.2.+3",
            "1.2.3/window",
            "1.2.3?file",
            "1.2.3#tag",
            "1.2.3000",
        ] {
            assert_eq!(Version::location(&format!("{base}{bad}")), None)
        }
        let valid = format!("{base}1.0.0");
        for bad in [
            valid.replace("https:", "http:"),
            valid.replace("SkySum", "Other"),
            valid.replace("github.com", "github.com.example"),
        ] {
            assert_eq!(Version::location(&bad), None)
        }
        assert_eq!(
            Version::parse("1.2.3").unwrap().download(),
            format!("{REPO}download/v1.2.3/Skysum.exe")
        );
    }
    #[test]
    fn schedule_survives_restarts_and_clock_changes() {
        assert_eq!(remaining(50000, 0), 0);
        assert_eq!(remaining(50000, 49990), DAY - 10);
        assert_eq!(remaining(50000, 60000), 0);
        assert_eq!(remaining(60000 + DAY, 60000), 0);
    }
    #[test]
    fn no_downgrades_or_duplicate_offers() {
        let mut info = Status::default();
        for v in [Version::parse(CURRENT), Version::parse("0.1.0")] {
            info.finish(v, 80);
            assert_eq!(info.available, None)
        }
        let future = Version::parse("99.4.0");
        info.finish(future, 90);
        assert_eq!(info.available, future);
        info.finish(None, 100);
        assert!(info.failed);
        assert_eq!(info.checked, 90);
        info.finish(Version::parse(CURRENT), 120);
        assert!(!info.failed);
        assert_eq!(info.available, None)
    }
    #[test]
    #[ignore = "Explicit online check of the public release redirect only"]
    fn live_release_tag() {
        let v = latest().expect("Expected a stable tag on GitHub");
        println!("Latest stable tag: v{}", v.version);
    }
}

#[test]
fn only_complete_stable_offers() {
    let mut r = serde_json::json!({"draft":false,"prerelease":false,"html_url":format!("{REPO}tag/v99.1.2"),"tag_name":"v99.1.2","assets":[{"name":"Skysum.exe","state":"uploaded"},{"name":"Skysum.exe.sig","state":"uploaded"}],"body":"- Sizing\n- Updates"});
    let read = |r: &serde_json::Value| parse_release(r.to_string().as_bytes());
    assert_eq!(read(&r).unwrap().notes, ["Sizing", "Updates"]);
    r["draft"] = true.into();
    assert!(read(&r).is_none());
    r["draft"] = false.into();
    r["assets"][1]["state"] = "open".into();
    assert!(read(&r).is_none());
    assert!(!verified(Version(1), b"bad", &[0; 64]));
}
