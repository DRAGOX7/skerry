//! Windows' own list of notifications. Windows only tells installed apps that it changed, so this watches the folder it lives in
//! and then asks Windows for the list; the file itself is never opened. Nothing is saved: a message lives here for as long as it is in that list.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

/// `at`: seconds since 1970.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Message { pub id: u32, pub app_id: String, pub app: String, pub title: String, pub body: String, pub at: i64 }

/// Older ones were there before: they are listed, but not announced.
const FRESH: i64 = 90;

trait Source { fn ask(&mut self); fn allowed(&mut self) -> bool; fn read(&mut self) -> Option<Vec<Message>>; fn remove(&mut self, id: u32); }

/// When to look again. Reading the list can itself change the file (Windows keeps its own notes in there). Taking such a change for
/// news means reading without end, and Windows' notification service works for every reading. So a change that comes with a reading
/// of ours waits, longer each time nothing new was found; any other change is still looked at soon. All in milliseconds.
#[derive(Default)]
pub struct Pace { read: i64, soon: Option<i64>, outside: i64, echoes: u32, nothing: u32 }

impl Pace {
    fn new(now: i64) -> Self { Self { read: now - 60_000, outside: now - 60_000, soon: Some(now), ..Default::default() } }

    fn changed(&mut self, now: i64) {
        let echo = now - self.read < 300;
        if !echo { if now - self.outside > 20_000 { self.nothing = 0; } self.outside = now; }
        let at = now + if echo { (2000 << self.echoes.min(3)).min(15_000) } else { (120 << self.nothing.min(5)).min(3000) };
        if self.soon.is_none_or(|s| s > at) { self.soon = Some(at); }
    }

    /// The list was read. `news`: it was another one than before.
    fn read(&mut self, now: i64, news: bool) {
        self.read = now;
        if news { (self.echoes, self.nothing) = (0, 0); } else { self.echoes += 1; self.nothing += 1; }
    }

    /// In case a change goes unseen, every 15 seconds.
    fn next(&self) -> i64 { self.soon.unwrap_or(i64::MAX).min(self.read.max(0) + 15_000) }
}

enum Order { Look, Remove(u32), Stop }

#[derive(Default)]
struct Shared { list: Vec<Message>, fresh: Vec<Message>, allowed: bool, news: bool }

pub struct Feed { orders: Sender<Order>, bell: Arc<Bell>, now: Arc<Mutex<Shared>> }

/// Wakes the thread. Closed when nobody needs it any more.
struct Bell(HANDLE);
unsafe impl Send for Bell {}
unsafe impl Sync for Bell {}
impl Drop for Bell { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }

impl Feed {
    /// `pretend`: reads a made-up list in this folder and removes nothing real.
    pub fn start(pretend: Option<Option<PathBuf>>, told: impl Fn() + Send + 'static) -> Option<Self> {
        let bell = Arc::new(Bell(unsafe { CreateEventW(None, false, false, None) }.ok()?));
        let (orders, given) = channel();
        let now = Arc::new(Mutex::new(Shared { allowed: true, ..Default::default() }));
        let (shared, wake) = (now.clone(), bell.clone());
        let _ = std::thread::Builder::new().name("feed".into()).stack_size(256 << 10).spawn(move || crate::com::with(|| {
            match pretend {
                Some(d) => { let folder = d.clone(); work(&mut Pretend { folder: d, at: HashMap::new(), gone: vec![] }, folder, given, &wake, &shared, told) }
                None => work(&mut Windows::default(), std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Notifications")), given, &wake, &shared, told),
            }
        }));
        Some(Self { orders, bell, now })
    }

    fn order(&self, o: Order) { let _ = self.orders.send(o); unsafe { let _ = SetEvent(self.bell.0); } }
    pub fn look(&self) { self.order(Order::Look); }
    pub fn remove(&self, id: u32) { self.now.lock().unwrap().list.retain(|m| m.id != id); self.order(Order::Remove(id)); }
    pub fn allowed(&self) -> bool { self.now.lock().unwrap().allowed }

    /// The list, newest first, and what came since the last time, oldest first. Nothing when nothing changed.
    pub fn take(&self) -> Option<(Vec<Message>, Vec<Message>)> { let mut n = self.now.lock().unwrap(); std::mem::take(&mut n.news).then(|| (n.list.clone(), std::mem::take(&mut n.fresh))) }
}

impl Drop for Feed { fn drop(&mut self) { self.order(Order::Stop); } }

fn clock() -> i64 { unsafe { windows::Win32::System::SystemInformation::GetTickCount64() as i64 } }

fn work(from: &mut dyn Source, folder: Option<PathBuf>, orders: Receiver<Order>, bell: &Bell, shared: &Mutex<Shared>, told: impl Fn()) {
    from.ask();
    let watch = folder.filter(|f| f.is_dir()).and_then(|f| unsafe { FindFirstChangeNotificationW(&HSTRING::from(f.as_path()), false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE) }.ok());
    let handles: Vec<HANDLE> = [Some(bell.0), watch].into_iter().flatten().collect();
    let (mut pace, mut first) = (Pace::new(clock()), true);
    let mut known: Vec<u32> = vec![];
    'all: loop {
        let now = clock();
        if now >= pace.next() {
            pace.soon = None;
            let allowed = from.allowed();
            let mut news = false;
            if let Some(mut list) = from.read() {
                list.sort_by_key(|m| std::cmp::Reverse(m.at));
                let here = crate::when::utc() as i64;
                let mut fresh: Vec<_> = list.iter().filter(|m| !first && !known.contains(&m.id) && here - m.at < FRESH).cloned().collect();
                fresh.reverse();
                news = list.len() != known.len() || list.iter().any(|m| !known.contains(&m.id));
                known = list.iter().map(|m| m.id).collect();
                let mut s = shared.lock().unwrap();
                if news || first || s.allowed != allowed { (s.news, s.list, s.allowed) = (true, list, allowed); s.fresh.append(&mut fresh); drop(s); told(); }
                first = false;
            }
            pace.read(clock(), news);
        }
        let wait = (pace.next() - clock()).clamp(1, 15_000) as u32;
        let woken = unsafe { WaitForMultipleObjects(&handles, false, wait) };
        if woken.0 == WAIT_OBJECT_0.0 + 1 {
            pace.changed(clock());
            std::thread::sleep(Duration::from_millis(40)); // they come in swarms
            if unsafe { FindNextChangeNotification(handles[1]) }.is_err() { std::thread::sleep(Duration::from_secs(1)); }
        }
        while let Ok(o) = orders.try_recv() {
            match o {
                Order::Look => pace.soon = Some(clock()),
                Order::Remove(id) => { from.remove(id); known.retain(|k| *k != id); }
                Order::Stop => break 'all,
            }
        }
    }
    if let Some(w) = watch { unsafe { let _ = FindCloseChangeNotification(w); } }
}

/// Off in Windows' own settings means that no app's messages exist at all.
pub fn windows_shows() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\PushNotifications"), w!("ToastEnabled"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) != ERROR_SUCCESS || v != 0 }
}

#[derive(Default)]
struct Windows { seen: HashMap<(u32, i64), Message> }

fn one(n: &UserNotification, id: u32, ticks: i64) -> windows::core::Result<Option<Message>> {
    let text: Vec<String> = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?.GetTextElements()?.into_iter().filter_map(|t| Some(clean(&t.Text().ok()?.to_string()))).filter(|t| !t.is_empty()).collect();
    let Some((title, rest)) = text.split_first() else { return Ok(None) };
    let info = n.AppInfo();
    let app_id = info.as_ref().ok().and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default();
    let app = info.ok().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| clean(&s.to_string())).filter(|s| !s.is_empty()).unwrap_or("Windows".into());
    Ok(Some(Message { id, app_id, app, title: title.clone(), body: rest.join(" "), at: ticks / 10_000_000 - crate::zone::UNIX }))
}

impl Source for Windows {
    fn ask(&mut self) { if !self.allowed() { let _ = UserNotificationListener::Current().and_then(|l| l.RequestAccessAsync()).and_then(|a| a.join()); } }
    fn allowed(&mut self) -> bool { UserNotificationListener::Current().and_then(|l| l.GetAccessStatus()).is_ok_and(|s| s == UserNotificationListenerAccessStatus::Allowed) }
    fn read(&mut self) -> Option<Vec<Message>> {
        let all = UserNotificationListener::Current().and_then(|l| l.GetNotificationsAsync(NotificationKinds::Toast)).and_then(|a| a.join()).ok()?;
        let mut now = HashMap::new();
        for n in all {
            let (Ok(id), Ok(at)) = (n.Id(), n.CreationTime()) else { continue };
            let key = (id, at.UniversalTime);
            // one that cannot be read must not hide the others
            if let Some(m) = self.seen.remove(&key).or_else(|| one(&n, id, at.UniversalTime).ok()?) { now.insert(key, m); }
        }
        self.seen = now;
        Some(self.seen.values().cloned().collect())
    }
    fn remove(&mut self, id: u32) { let _ = UserNotificationListener::Current().and_then(|l| l.RemoveNotification(id)); }
}

/// messages.txt: a number, the app's id and name, the title, the text and how many seconds ago, with tabs between them.
struct Pretend { folder: Option<PathBuf>, at: HashMap<u32, i64>, gone: Vec<u32> }

impl Pretend { fn note(&self, what: &str) { if let Some(d) = &self.folder { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("done.log")) { let _ = writeln!(f, "{what}"); } } } }

impl Source for Pretend {
    fn ask(&mut self) {}
    fn allowed(&mut self) -> bool { !self.folder.as_ref().is_some_and(|d| d.join("not-allowed").exists()) }
    fn read(&mut self) -> Option<Vec<Message>> {
        let text = std::fs::read_to_string(self.folder.as_ref()?.join("messages.txt")).unwrap_or_default();
        let now = crate::when::utc() as i64;
        Some(text.lines().filter_map(|l| {
            let c: Vec<_> = l.split('\t').collect();
            let [id, app_id, app, title, body, ago] = c[..] else { return None };
            let id = id.parse().ok()?;
            let at = *self.at.entry(id).or_insert(now - ago.parse::<i64>().ok()?);
            Some(Message { id, app_id: app_id.into(), app: app.into(), title: clean(title), body: clean(body), at })
        }).filter(|m| !self.gone.contains(&m.id)).collect())
    }
    fn remove(&mut self, id: u32) { self.gone.push(id); self.note(&format!("remove {id}")); }
}

// ---------------------------------------------------------------- what they say

/// Without the characters that can't be seen but can reorder or hide text, and without line breaks.
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let c = if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c };
        if c.is_control() || matches!(c, '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{2060}' | '\u{FEFF}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}') || c == ' ' && out.ends_with(' ') { continue; }
        out.push(c);
    }
    let t = out.trim();
    if t.encode_utf16().count() <= 400 { return t.into(); }
    let mut n = 0;
    t.chars().take_while(|c| { n += c.len_utf16(); n <= 400 }).collect::<String>() + "…"
}

/// What a digit of any script stands for.
fn digit(c: char) -> Option<u32> {
    const ZEROS: [u32; 18] = [0x30, 0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xE50, 0xED0, 0xF20, 0x1040, 0xFF10];
    ZEROS.iter().find_map(|z| (c as u32).checked_sub(*z).filter(|d| *d < 10))
}

fn speaks_of_codes(s: &str) -> bool {
    if ["رمز", "كود", "تحقق", "كلمة المرور", "تأكيد"].iter().any(|w| s.contains(w)) { return true; }
    let low = s.to_lowercase();
    let words: Vec<(usize, &str)> = low.split(|c: char| !c.is_alphanumeric() && c != '_').map(|w| (w.as_ptr() as usize - low.as_ptr() as usize, w)).filter(|w| !w.1.is_empty()).collect();
    words.iter().enumerate().any(|(i, (at, w))| matches!(*w, "code" | "otp" | "passcode" | "password" | "pin" | "security" | "2fa" | "login" | "signin") || w.starts_with("verif") || w.starts_with("auth")
        || matches!(*w, "log" | "sign") && low[at + w.len()..].starts_with(' ') && words.get(i + 1).is_some_and(|n| n.1 == "in" && n.0 == at + w.len() + 1))
}

/// The one-time code in a message such as "482 913 is your verification code".
pub fn code_in(title: &str, body: &str) -> Option<String> {
    if !speaks_of_codes(&format!("{title}\n{body}")) { return None; }
    let s: Vec<char> = body.chars().collect();
    let at = |i: usize| s.get(i).copied().unwrap_or('\n');
    let num = |i: usize| digit(at(i)).is_some();
    let ends = |i: usize| !(num(i) || matches!(at(i), ':' | '/' | '%') || matches!(at(i), '.' | ',' | '-') && num(i + 1));
    let run = |i: usize| (i..).take_while(|&j| num(j)).count();
    let mut i = 0;
    while i < s.len() {
        let free = i == 0 || digit(s[i - 1]).is_none() && !".,:/+-$€£#*".contains(s[i - 1]);
        let mut found = None;
        if free {
            let first = if s[i].is_ascii_uppercase() && at(i + 1) == '-' { i + 2 } else { i };
            let n = run(first);
            if n == 3 && matches!(at(first + 3), ' ' | '-') && run(first + 4) >= 3 && ends(first + 7) { found = Some((first, first + 7)); } else if (4..=8).contains(&n) && ends(first + n) { found = Some((first, first + n)); }
        }
        let Some((a, z)) = found else { i += 1; continue };
        i = z;
        let code: String = s[a..z].iter().filter_map(|c| digit(*c)).map(|d| char::from(b'0' + d as u8)).collect();
        if code.len() == 4 && (1990..=2099).contains(&code.parse::<u32>().unwrap_or(0)) { continue; } // a year
        return Some(code);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_found_and_other_numbers_are_not() {
        for (t, b, c) in [("Mail", "482 913 is your verification code", Some("482913")), ("Bank", "Your code: G-123456.", Some("123456")), ("x", "رمز التحقق ٤٨٢٩١٣", Some("482913")), ("Sign in", "Use 2024 or 5531", Some("5531")),
            ("Shop", "Your code saves $4500", None), ("Post", "Parcel 482913 is here", None), ("Code", "at 12:3456 or 123456789", None), ("PIN", "1234,5", None), ("log in", "777-888", Some("777888")), ("log  in", "7777", None), ("decode", "7777", None)] {
            assert_eq!(code_in(t, b).as_deref(), c, "{t} {b}");
        }
        assert_eq!(clean(" a\u{202E}b\r\n\tc  d\u{7} "), "ab c d");
        assert_eq!(clean(&"🙂".repeat(300)).chars().count(), 201);
    }

    #[test]
    fn the_same_as_todays_app() { // SKERRY_TEXTS: words and what the app itself made of them
        let Ok(d) = std::env::var("SKERRY_TEXTS") else { return };
        let read = |n: &str| std::fs::read_to_string(format!("{d}/{n}")).unwrap();
        let (ours, theirs) = (read("texts.txt"), read("texts.out"));
        let mut n = 0;
        for (a, b) in ours.lines().zip(theirs.lines()) {
            let a: String = a.replace("\\n", "\n").replace("\\t", "\t").replace("\\r", "\r");
            let (t, x) = a.split_once('\u{1}').unwrap();
            assert_eq!(format!("{}\u{1}{}\u{1}{}", clean(t), clean(x), code_in(&clean(t), &clean(x)).unwrap_or("-".into())), b, "{a:?}");
            n += 1;
        }
        println!("{n} texts the same");
    }

    /// The mistake of 1.15.0: it took the changes of its own reading for news.
    #[test]
    fn it_never_reads_without_end() {
        let mut p = Pace::new(0);
        let (mut now, mut reads) = (0, 0);
        while now < 60_000 { now = now.max(p.next()); p.soon = None; p.read(now + 5, false); reads += 1; p.changed(now + 30); }
        assert!(reads <= 8, "{reads} times a minute");
        // a file that is written all the time by others
        let (mut p, mut reads) = (Pace::new(0), 0);
        for now in (0..60_000).step_by(50) { if now >= p.next() { p.soon = None; p.read(now, false); reads += 1; } p.changed(now + 1); }
        assert!(reads < 30, "{reads}");
        // a message after some quiet is seen at once
        let mut p = Pace::new(0);
        for t in [0, 15_000, 30_000] { p.soon = None; p.read(t, false); }
        p.changed(40_000);
        assert_eq!(p.next(), 40_120);
    }

    #[test]
    fn a_new_message_is_told_once() {
        let d = std::env::temp_dir().join(format!("skerry-feed-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let put = |s: &str| std::fs::write(d.join("messages.txt"), s).unwrap();
        put("1\ta\tMail\tOld\tone\t5\n");
        let (tell, told) = channel();
        let f = Feed::start(Some(Some(d.clone())), move || { let _ = tell.send(()); }).unwrap();
        told.recv_timeout(Duration::from_secs(5)).unwrap();
        let (list, fresh) = f.take().unwrap();
        assert_eq!((list.len(), fresh.len()), (1, 0)); // it was there before
        std::thread::sleep(Duration::from_millis(400));
        put("1\ta\tMail\tOld\tone\t5\n2\tb\tChat\tNew\ttwo\t0\n");
        told.recv_timeout(Duration::from_secs(5)).unwrap();
        let (list, fresh) = f.take().unwrap();
        assert_eq!((list[0].title.as_str(), fresh.len(), fresh[0].id), ("New", 1, 2));
        f.remove(2);
        assert!(told.recv_timeout(Duration::from_millis(600)).is_err());
        drop(f);
        std::thread::sleep(Duration::from_millis(200));
        assert!(std::fs::read_to_string(d.join("done.log")).unwrap().contains("remove 2"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
