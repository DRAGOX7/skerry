//! What quick search finds: how well a name fits, sums, links, Windows' settings, your apps and the names of your files.
//! Nothing here leaves the PC.

use std::collections::HashSet;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}};
use std::time::{Duration, Instant};
use windows::Win32::Globalization::{NormalizationD, NormalizeString};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;
use windows::core::{GUID, HSTRING};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { App, Setting, Action, Copied, File, Folder, Sum, Link, Web }

/// One line. `target` is what opening it needs: an app's name for Windows, a path, a link, an action, or which copied thing.
#[derive(Clone, PartialEq, Debug)]
pub struct Hit { pub kind: Kind, pub name: String, pub detail: String, pub target: String, pub score: f64, pub sign: &'static str }
impl Hit {
    pub fn new(kind: Kind, name: impl Into<String>, detail: impl Into<String>, target: impl Into<String>, score: f64) -> Self {
        let sign = match kind { Kind::App => "\u{E71D}", Kind::Setting | Kind::Action => "\u{E713}", Kind::Copied => "\u{E8C8}", Kind::File => "\u{E7C3}", Kind::Folder => "\u{E8B7}", Kind::Sum => "\u{E8EF}", Kind::Link => "\u{E71B}", Kind::Web => "\u{E774}" };
        Self { kind, name: name.into(), detail: detail.into(), target: target.into(), score, sign }
    }
    /// The name under which a pick is counted. Files, sums and copied things are not: they would leave a trace of what you looked for.
    pub fn key(&self) -> Option<String> { match self.kind { Kind::App => Some(format!("app:{}", self.target)), Kind::Setting => Some(format!("set:{}", self.target)), Kind::Action => Some(format!("do:{}", self.target)), _ => None } }
    /// The name of its picture, if Windows has one for it.
    pub fn icon(&self) -> Option<String> {
        match self.kind {
            Kind::App => Some(format!("shell:AppsFolder\\{}", self.target)),
            Kind::Folder => Some("type:".into()),
            Kind::File => Some(match Path::new(&self.target).extension().map(|e| e.to_string_lossy().to_lowercase()) { Some(e) if matches!(&*e, "exe" | "lnk" | "ico" | "url") => self.target.clone(), Some(e) => format!("type:.{e}"), None => "type:.".into() }),
            _ => None,
        }
    }
}

// ------------------------------------------------------------------ fitting

/// Without accents and Arabic letter variants, so "cafe" finds "Café" and "احمد" finds "أحمد".
pub fn fold(s: &str) -> String {
    if s.is_ascii() { return s.into(); }
    let wide: Vec<u16> = s.encode_utf16().collect();
    let mut b = vec![0u16; wide.len() * 4 + 16];
    let n = unsafe { NormalizeString(NormalizationD, &wide, Some(&mut b)) };
    let apart = if n > 0 { String::from_utf16_lossy(&b[..n as usize]) } else { s.into() };
    apart.chars().filter_map(|c| match c {
        // marks above and below letters, signs that only steer, and the stretching line
        '\u{300}'..='\u{36F}' | '\u{483}'..='\u{487}' | '\u{591}'..='\u{5BD}' | '\u{610}'..='\u{61A}' | '\u{64B}'..='\u{65F}' | '\u{670}' | '\u{6D6}'..='\u{6DC}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}' | 'ـ' => None,
        'ة' => Some('ه'),
        'ى' => Some('ي'),
        '٠'..='٩' => Some((b'0' + (c as u32 - '٠' as u32) as u8) as char),
        _ => Some(c),
    }).collect()
}

fn low(c: char) -> char { if c.is_ascii() { c.to_ascii_lowercase() } else { c.to_lowercase().next().unwrap_or(c) } }

/// What you typed, ready to be compared with many names.
pub struct Want { all: Vec<char>, words: Vec<Vec<char>> }
impl Want {
    pub fn new(typed: &str) -> Self {
        let f = fold(typed.trim());
        Self { all: f.trim().chars().map(low).collect(), words: f.split(' ').filter(|w| !w.is_empty()).map(|w| w.chars().map(low).collect()).collect() }
    }
    pub fn len(&self) -> usize { self.all.len() }

    /// 0 for no match, up to 100 for exactly that.
    pub fn score(&self, name: &str) -> f64 { if name.is_ascii() { self.fits(name, &mut vec![]) } else { self.fits(&fold(name), &mut vec![]) } }

    /// The same for a name that was folded already. `s` is only room to work in.
    fn fits(&self, name: &str, s: &mut Vec<char>) -> f64 {
        if self.all.is_empty() || name.is_empty() { return 0.0; }
        s.clear();
        s.extend(name.chars());
        let q = &self.all[..];
        let shorter = (5.0 - s.len() as f64 / 12.0).max(0.0); // of two equal matches the shorter name is the likelier one
        let starts = s.len() >= q.len() && s.iter().zip(q).all(|(a, b)| low(*a) == *b);
        if starts && s.len() == q.len() { return 100.0; }
        let at = inside(s, q);
        // "exam" is likelier to mean "Past exam" than "example"
        if starts { return if at == 3 { 91.0 } else { 82.0 } + shorter; }
        if at >= 2 { return if at == 3 { 87.0 } else { 77.0 } + shorter; }
        if self.words.len() > 1 { return match self.words.iter().map(|w| inside(s, w)).min() { Some(2..) => 70.0 + shorter, Some(1) => 40.0 + shorter, _ => 0.0 }; }
        if q.len() >= 2 && initials(s, q) { return 62.0 + shorter; }
        if at == 1 && q.len() >= 2 { 44.0 + shorter } else { 0.0 } // one letter inside a word says nothing
    }
}

fn word_start(s: &[char], i: usize) -> bool {
    i == 0 || !s[i - 1].is_alphanumeric() || s[i - 1].is_lowercase() && s[i].is_uppercase() || s[i].is_numeric() != s[i - 1].is_numeric()
}

/// 0: not there. 1: somewhere inside a word. 2: at the start of a word. 3: a whole word.
fn inside(s: &[char], part: &[char]) -> u8 {
    let mut best = 0;
    if part.len() > s.len() { return 0; }
    for i in 0..=s.len() - part.len() {
        if low(s[i]) != part[0] || !s[i..].iter().zip(part).all(|(a, b)| low(*a) == *b) { continue; }
        let end = i + part.len();
        best = best.max(if !word_start(s, i) { 1 } else if end >= s.len() || !s[end].is_alphanumeric() { 3 } else { 2 });
        if best == 3 { break; }
    }
    best
}

fn initials(s: &[char], q: &[char]) -> bool {
    let mut firsts = (0..s.len()).filter(|i| s[*i].is_alphanumeric() && word_start(s, *i)).map(|i| low(s[i]));
    q.iter().all(|c| firsts.next() == Some(*c))
}

// ------------------------------------------------------------------ sums and links

/// Works out a sum: + - * / ^ ( ) and per cent, also written × ÷ and "15% of 80".
pub fn sum(text: &str) -> Option<f64> {
    let s: String = fold(text).to_lowercase().replace(" of ", "*").chars().filter(|c| *c != ' ').map(|c| match c { '×' => '*', '÷' => '/', '−' => '-', c => c }).collect();
    let s = s.trim_end_matches('=');
    if !(3..=200).contains(&s.len()) || !s.is_ascii() || !s.contains(|c: char| c.is_ascii_digit()) || !s[1..].contains(['+', '-', '*', '/', '^', '%']) || date(s) { return None; }
    // a comma that does not split thousands: not sure what is meant
    for (i, _) in s.match_indices(',') { if s[i + 1..].bytes().take_while(u8::is_ascii_digit).count() != 3 { return None; } }
    let s = s.replace(',', "");
    let mut w = Work { s: s.as_bytes(), i: 0, deep: 0 };
    let v = w.sum();
    (w.i == s.len() && v.is_finite()).then_some(v)
}

fn date(s: &str) -> bool {
    ['-', '/'].iter().any(|c| { let p: Vec<_> = s.split(*c).collect(); p.len() == 3 && p.iter().all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit())) && p[1].len() <= 2 && (p[0].len() == 4 && p[2].len() <= 2 || p[0].len() <= 2 && p[2].len() == 4) })
}

struct Work<'a> { s: &'a [u8], i: usize, deep: u32 }
impl Work<'_> {
    fn next(&self) -> u8 { self.s.get(self.i).copied().unwrap_or(0) }
    fn sum(&mut self) -> f64 { let mut v = self.product(); while let op @ (b'+' | b'-') = self.next() { self.i += 1; let r = self.product(); v = if op == b'+' { v + r } else { v - r }; } v }
    fn product(&mut self) -> f64 { let mut v = self.signed(); while let op @ (b'*' | b'/') = self.next() { self.i += 1; let r = self.signed(); v = if op == b'*' { v * r } else { v / r }; } v }
    fn signed(&mut self) -> f64 {
        self.deep += 1;
        let v = if self.deep > 100 { f64::NAN } else if self.next() == b'-' { self.i += 1; -self.signed() } else {
            let mut v = self.atom();
            while self.next() == b'%' { self.i += 1; v /= 100.0; }
            if self.next() == b'^' { self.i += 1; v = v.powf(self.signed()); }
            v
        };
        self.deep -= 1;
        v
    }
    fn atom(&mut self) -> f64 {
        if self.next() == b'(' { self.i += 1; let v = self.sum(); if self.next() != b')' { return f64::NAN; } self.i += 1; return v; }
        let from = self.i;
        while matches!(self.next(), b'0'..=b'9' | b'.') { self.i += 1; }
        std::str::from_utf8(&self.s[from..self.i]).ok().and_then(|t| t.parse().ok()).unwrap_or(f64::NAN)
    }
}

/// Without the commas between thousands: for pasting.
pub fn plain(v: f64) -> String {
    if v != 0.0 && !(1e-6..=1e15).contains(&v.abs()) { return format!("{v:.5e}").replace("e-", "E-").replace('e', "E+"); }
    let s = format!("{v:.8}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
pub fn show(v: f64) -> String {
    let s = plain(v);
    if s.contains('E') { return s; }
    let (sign, rest) = s.strip_prefix('-').map_or(("", &*s), |r| ("-", r));
    let (whole, part) = rest.split_once('.').map_or((rest, String::new()), |(w, p)| (w, format!(".{p}")));
    let n = whole.len();
    sign.to_string() + &whole.char_indices().flat_map(|(i, c)| (i > 0 && (n - i) % 3 == 0).then_some(',').into_iter().chain([c])).collect::<String>() + &part
}

const ENDS: [&str; 18] = ["com", "org", "net", "edu", "gov", "io", "dev", "app", "ai", "co", "jo", "me", "tv", "uk", "de", "fr", "sa", "ae"];
/// The address, when that is what you typed.
pub fn link(s: &str) -> Option<String> {
    if s.contains(char::is_whitespace) { return None; }
    let small = s.to_lowercase();
    if let Some(r) = small.strip_prefix("http://").or(small.strip_prefix("https://")) { return r.starts_with(|c: char| c.is_alphanumeric()).then(|| s.into()); }
    let host = small.split(['/', '?', '#']).next()?;
    let (host, port) = host.split_once(':').map_or((host, None), |(h, p)| (h, Some(p)));
    if port.is_some_and(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) { return None; }
    let parts: Vec<_> = host.split('.').collect();
    let named = parts.len() >= 2 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_'));
    (named && (parts[0] == "www" && parts.len() >= 3 || ENDS.contains(parts.last()?) || parts.last() == Some(&"eg"))).then(|| format!("https://{s}"))
}

// ------------------------------------------------------------------ Windows' settings

/// Their pages, with the other words people use for them.
pub const PAGES: [(&str, &str, &str); 59] = [
    ("Wi-Fi", "network-wifi", "wifi wireless internet network"), ("Internet and network", "network-status", "connection ethernet ip"), ("VPN", "network-vpn", "private"), ("Mobile hotspot", "network-mobilehotspot", "share internet tethering"),
    ("Airplane mode", "network-airplanemode", "flight offline"), ("Bluetooth and devices", "bluetooth", "headphones pair connect airpods"), ("Printers and scanners", "printers", "print scan"), ("Mouse", "mousetouchpad", "pointer speed cursor"),
    ("Touchpad", "devices-touchpad", "gestures trackpad"), ("Typing", "typing", "autocorrect keyboard spelling"), ("Your phone", "mobile-devices", "phone link android iphone"), ("Cameras", "camera", "webcam"),
    ("Display", "display", "screen monitor resolution scale brightness"), ("Night light", "nightlight", "warm blue light eyes"), ("Sound", "sound", "volume speaker microphone audio output input"), ("Volume mixer", "apps-volume", "sound per app"),
    ("Windows notifications", "notifications", "messages alerts banners"), ("Do not disturb", "quiethours", "focus silent quiet"), ("Power and battery", "powersleep", "sleep energy saver"), ("Battery use", "batterysaver-usagedetails", "drain"),
    ("Storage", "storagesense", "disk space full clean"), ("Multitasking", "multitasking", "snap desktops alt tab"), ("Clipboard", "clipboard", "copy paste history"), ("Remote Desktop", "remotedesktop", "rdp"),
    ("About this PC", "about", "specs memory ram processor name version"), ("Developer settings", "developers", "developer mode terminal"), ("Background", "personalization-background", "wallpaper desktop picture"), ("Colours", "personalization-colors", "colors dark mode light accent theme"),
    ("Themes", "themes", "personalise personalize"), ("Lock screen", "lockscreen", "picture"), ("Taskbar", "taskbar", "icons bottom bar"), ("Start menu", "personalization-start", "pinned"),
    ("Fonts", "fonts", "typeface install"), ("Installed apps", "appsfeatures", "uninstall remove programs"), ("Default apps", "defaultapps", "browser open with"), ("Startup apps", "startupapps", "boot slow start with windows"),
    ("Your account", "yourinfo", "user profile picture microsoft"), ("Sign-in options", "signinoptions", "password pin fingerprint face hello"), ("Email and accounts", "emailandaccounts", "mail"), ("Family and other users", "otherusers", "add user"),
    ("Date and time", "dateandtime", "clock timezone"), ("Language and region", "regionlanguage", "keyboard arabic english layout input"), ("Speech", "speech", "voice"), ("Game Bar", "gaming-gamebar", "xbox record"),
    ("Game Mode", "gaming-gamemode", "performance"), ("Text size", "easeofaccess-display", "bigger larger font accessibility"), ("Magnifier", "easeofaccess-magnifier", "zoom"), ("Captions", "easeofaccess-closedcaptioning", "subtitles"),
    ("Narrator", "easeofaccess-narrator", "screen reader"), ("Colour filters", "easeofaccess-colorfilter", "color blind"), ("Camera privacy", "privacy-webcam", "permission allow"), ("Microphone privacy", "privacy-microphone", "permission allow"),
    ("Location", "privacy-location", "gps permission"), ("Windows Security", "windowsdefender", "antivirus virus firewall defender"), ("Find my device", "findmydevice", "lost"), ("Windows Update", "windowsupdate", "updates upgrade restart"),
    ("Troubleshoot", "troubleshoot", "fix problem"), ("Recovery", "recovery", "reset factory"), ("Activation", "activation", "licence license key"),
];

// ------------------------------------------------------------------ apps

/// Every app that Start knows: its name, and what Windows calls it.
pub fn apps() -> Vec<(String, String)> {
    let read = || -> windows::core::Result<Vec<(String, String)>> { unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from("shell:AppsFolder"), None)?;
        let all: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems as *const GUID)?;
        let name = |i: &IShellItem, form| -> Option<String> { let p = i.GetDisplayName(form).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s.filter(|s| !s.trim().is_empty()) };
        let mut list = vec![];
        loop {
            let (mut one, mut n) = ([None], 0);
            if all.Next(&mut one, Some(&mut n)).is_err() || n != 1 { break; }
            let Some(i) = one[0].take() else { break };
            if let (Some(a), Some(b)) = (name(&i, SIGDN_NORMALDISPLAY), name(&i, SIGDN_PARENTRELATIVEPARSING)) { list.push((a, b)); }
        }
        Ok(list)
    } };
    read().unwrap_or_default()
}

/// Not the app itself, but something that came with it.
pub fn aside(name: &str, id: &str) -> bool {
    let n = name.to_lowercase();
    id.to_lowercase().starts_with("http") || ["uninstall", "readme", "read me", "release notes", "documentation", "website", "license", "manual"].iter().any(|w| n.contains(w)) || n.split(|c: char| !c.is_alphanumeric()).any(|w| w == "help")
}

// ------------------------------------------------------------------ files

/// Where a name lies among all of them, its folder, when it was changed, and whether it is a folder itself.
struct Entry { at: u32, long: u16, is_folder: bool, folder: u32, changed: u64 }
#[derive(Default)]
struct List { names: String, files: Vec<Entry>, folders: Vec<PathBuf> }

/// The names of the files in your own folders. Windows has an index for this, but it only answers while its search service
/// runs, and many people switch that off. Read when you open search, kept in memory only, and let go a little later.
#[derive(Default)]
pub struct Names { list: Mutex<List>, pub reading: AtomicBool, turn: AtomicU32, read: Mutex<Option<Instant>> }

const MOST: usize = 200_000;
const SKIP: [&str; 7] = ["node_modules", "bin", "obj", "venv", "__pycache__", "site-packages", "$recycle.bin"];

fn places() -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = [FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Videos, FOLDERID_Music, FOLDERID_Documents].iter().filter_map(|id| unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(Into::into)
    }).collect();
    all.extend(std::env::var_os("OneDrive").map(PathBuf::from));
    all
}

impl Names {
    fn held(&self) -> std::sync::MutexGuard<'_, List> { self.list.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn count(&self) -> usize { self.held().files.len() }
    /// It was read less than two minutes ago.
    pub fn fresh(&self) -> bool { self.count() > 0 && self.read.lock().is_ok_and(|r| r.is_some_and(|t| t.elapsed() < Duration::from_secs(120))) }
    pub fn forget(&self) { self.turn.fetch_add(1, Relaxed); *self.held() = List::default(); }

    /// Reads them all. Tells you now and then that there are more.
    pub fn walk(&self, only: Option<PathBuf>, more: &dyn Fn()) {
        if self.fresh() || self.reading.swap(true, Relaxed) { return; }
        let (turn, first) = (self.turn.load(Relaxed), self.count() == 0);
        let (mut new, mut told) = (List::default(), Instant::now());
        let mut seen: HashSet<String> = HashSet::new(); // the desktop is often inside OneDrive
        let key = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
        let mut count = 0;
        'all: for place in only.map_or_else(places, |p| vec![p]) {
            let mut todo = std::collections::VecDeque::new();
            if seen.insert(key(&place)) { todo.push_back(place); }
            while let Some(folder) = todo.pop_front() {
                if count >= MOST || self.turn.load(Relaxed) != turn { break 'all; }
                let Ok(read) = std::fs::read_dir(&folder) else { continue };
                let here: Vec<_> = read.flatten().filter_map(|e| {
                    let (name, about) = (e.file_name().to_string_lossy().into_owned(), e.metadata().ok()?); // Windows gave it with the name
                    let (a, is_folder) = (about.file_attributes(), about.file_attributes() & 0x10 != 0);
                    // hidden, the system's own, or leading elsewhere
                    (a & 0x406 == 0 && !name.starts_with('.') && !name.starts_with("~$") && !(is_folder && SKIP.contains(&&*name.to_lowercase()))).then(|| (name, is_folder, about.last_write_time()))
                }).collect();
                count += here.len();
                for (name, ..) in here.iter().filter(|h| h.1) { let p = folder.join(name); if seen.insert(key(&p)) { todo.push_back(p); } }
                let add = |l: &mut List| {
                    l.folders.push(folder.clone());
                    for (name, is_folder, changed) in &here {
                        let at = l.names.len() as u32;
                        l.names += name;
                        l.files.push(Entry { at, long: name.len() as u16, is_folder: *is_folder, folder: l.folders.len() as u32 - 1, changed: *changed });
                    }
                };
                // nothing to show yet: let them be found as they come in
                if first { let mut l = self.held(); if self.turn.load(Relaxed) == turn { add(&mut l); } } else { add(&mut new); }
                if told.elapsed().as_millis() > 300 { told = Instant::now(); if first { more(); } }
            }
        }
        if self.turn.load(Relaxed) == turn {
            if !first { *self.held() = new; } else { let mut l = self.held(); l.names.shrink_to_fit(); l.files.shrink_to_fit(); }
            if let Ok(mut r) = self.read.lock() { *r = Some(Instant::now()); }
        }
        self.reading.store(false, Relaxed);
        more();
    }

    /// The best matches.
    pub fn find(&self, want: &Want, most: usize) -> Vec<Hit> {
        if want.len() < 2 { return vec![]; }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) + 11644473600.0;
        let l = self.held();
        let (mut room, mut hits) = (vec![], vec![]);
        for (i, e) in l.files.iter().enumerate() {
            let name = &l.names[e.at as usize..][..e.long as usize];
            let s = if name.is_ascii() { want.fits(name, &mut room) } else { want.fits(&fold(name), &mut room) };
            if s == 0.0 { continue; }
            let days = ((now - e.changed as f64 / 1e7) / 86400.0).max(0.0);
            hits.push((s + 12.0 / (1.0 + days / 14.0), e.changed, i)); // what you worked on lately is likelier what you want
        }
        hits.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
        hits.into_iter().take(most).map(|(s, _, i)| {
            let e = &l.files[i];
            let (name, folder) = (&l.names[e.at as usize..][..e.long as usize], &l.folders[e.folder as usize]);
            Hit::new(if e.is_folder { Kind::Folder } else { Kind::File }, name, folder.file_name().map_or(folder.to_string_lossy(), |n| n.to_string_lossy()), folder.join(name).to_string_lossy(), s)
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn score(name: &str, typed: &str) -> f64 { Want::new(typed).score(name) }

    #[test]
    fn the_likelier_name_comes_first() {
        let order = ["exam", "Exam plan", "Past exam", "Example", "An example", "Reexamine", "Nothing"];
        let s: Vec<f64> = order.iter().map(|n| score(n, "exam")).collect();
        assert!(s.windows(2).all(|w| w[0] > w[1]), "{s:?}");
        assert_eq!((s[0], s[6]), (100.0, 0.0));
        assert!(score("Visual Studio Code", "vsc") > 60.0 && score("Visual Studio Code", "code vis") > 70.0 && score("PowerPoint", "point") > 77.0 && score("Notepad", "p") == 0.0);
    }

    #[test]
    fn accents_and_arabic_letters_do_not_matter() {
        assert_eq!((score("Café", "cafe"), score("أحمد", "احمد"), score("مدرسة", "مدرسه"), score("ملف ٣", "ملف 3")), (100.0, 100.0, 100.0, 100.0));
        assert_eq!(fold("Ünïted"), "United");
    }

    #[test]
    fn sums_are_worked_out() {
        let ok = |s: &str| sum(s).map(show);
        for (s, v) in [("12*7", "84"), ("2+3*4", "14"), ("(2+3)*4", "20"), ("15% of 80", "12"), ("2^10", "1,024"), ("-3+5", "2"), ("1,000/8", "125"), ("10÷4", "2.5"), ("0.1+0.2", "0.3"), ("1/3", "0.33333333"), ("2^3^2", "512"), ("50%", "0.5"), ("999999*9=", "8,999,991"), ("٣+٤", "7")] { assert_eq!(ok(s).as_deref(), Some(v), "{s}"); }
        for s in ["12", "2027-01-01", "1/2/2027", "1,5+2", "1/0", "abc", "-", "(1+2", "3++4", "c++", "1-2-"] { assert_eq!(ok(s), None, "{s}"); }
        assert_eq!(ok(&("(".repeat(150) + "1+1")), None);
        assert_eq!((plain(1024.0), show(-1234567.5), show(2e20)), ("1024".into(), "-1,234,567.5".into(), "2.00000E+20".into()));
    }

    #[test]
    fn links_are_known() {
        for (s, l) in [("example.com", "https://example.com"), ("www.a.xyz/b?c", "https://www.a.xyz/b?c"), ("http://a.b", "http://a.b"), ("just.edu.jo", "https://just.edu.jo"), ("a.io:8080/x", "https://a.io:8080/x")] { assert_eq!(link(s).as_deref(), Some(l)); }
        for s in ["example", "notes.txt", "a b.com", ".com", "www.com.", "file://x", "http://"] { assert_eq!(link(s), None, "{s}"); }
    }

    #[test]
    fn names_of_files_are_read_and_forgotten() {
        let d = std::env::temp_dir().join(format!("skerry-names-{}", std::process::id()));
        for f in ["Harbour", "node_modules", ".git"] { std::fs::create_dir_all(d.join(f)).unwrap(); }
        for f in ["Harbour/Harbour notes.docx", "Harbour plan.txt", "node_modules/harbour.js", ".git/harbour", "~$harbour.docx", "other.txt"] { std::fs::write(d.join(f), "").unwrap(); }
        let n = Names::default();
        n.walk(Some(d.clone()), &|| {});
        let found = |q: &str| n.find(&Want::new(q), 9).into_iter().map(|h| h.name).collect::<Vec<_>>();
        assert_eq!((n.count(), found("harbour"), found("h")), (4, vec!["Harbour".to_string(), "Harbour plan.txt".into(), "Harbour notes.docx".into()], vec![]));
        assert!(n.fresh());
        n.forget();
        assert_eq!(n.count(), 0);
        let _ = std::fs::remove_dir_all(d);
    }

    /// Only counts what this PC has.
    #[test]
    fn this_pc_has_apps() {
        let t = Instant::now();
        let all = crate::com::with(apps).unwrap();
        println!("{} apps in {} ms", all.len(), t.elapsed().as_millis());
        assert!(all.len() > 5);
    }

    #[test]
    fn many_names_are_quick() {
        let n = Names::default();
        { let mut l = n.held(); l.folders.push("C:\\a".into()); for i in 0..200_000u32 { let s = format!("Some longer file name {i}.docx"); let at = l.names.len() as u32; l.names += &s; l.files.push(Entry { at, long: s.len() as u16, is_folder: false, folder: 0, changed: 0 }); } }
        let t = Instant::now();
        assert_eq!(n.find(&Want::new("name 1999"), 7).len(), 7);
        println!("200,000 names in {} ms", t.elapsed().as_millis());
    }
}
