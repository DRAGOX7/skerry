//! Long jobs: Windows' own copy window, read as a screen reader would; installers and other windows with a progress bar, read from the bar
//! itself; and what your scripts report on http://127.0.0.1:47823/job. Looks once a second. Unless such a window is there, only the list of
//! windows is read.

use crate::json;
use crate::loads::{Bell, Watch};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{BOOL, Result};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Threading::{GetCurrentProcessId, WaitForSingleObject};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Files, Install, /** Another app's dialog with a bar. */ Bar, Script }
/// A window that shows one. `part`: how far it is, when it says.
#[derive(Clone, PartialEq, Debug)]
pub struct Seen { pub window: isize, pub kind: Kind, pub title: String, pub detail: String, pub part: Option<f64> }

#[derive(Clone, PartialEq, Debug)]
enum Id { Window(isize), Script(String) }
pub struct Job { id: Id, pub kind: Kind, pub title: String, pub detail: String, pub part: Option<f64>, started: Instant, seen: Instant, moved: bool }

#[derive(Clone, PartialEq, Debug)]
pub struct Ended { pub title: String, pub says: &'static str, pub fine: bool }

/// Over in less than this: not worth showing. A script that stops reporting is over after so long.
const LASTS: Duration = Duration::from_millis(1500);
const SILENT: Duration = Duration::from_secs(120);

impl Job {
    /// Some dialogs have a bar that stands still: one of those counts once it has moved.
    fn counts(&self) -> bool { self.started.elapsed() >= LASTS && (self.kind != Kind::Bar || self.moved) }
}

#[derive(Default)]
pub struct Jobs(Vec<Job>);
impl Jobs {
    /// The oldest one, and how many there are.
    pub fn now(&self) -> Option<(&Job, usize)> { let all = || self.0.iter().filter(|j| j.counts()); all().min_by_key(|j| j.started).map(|j| (j, all().count())) }
    pub fn soon(&self) -> Option<Duration> { self.0.iter().filter_map(|j| LASTS.checked_sub(j.started.elapsed())).min() }
    pub fn forget_windows(&mut self) { self.0.retain(|j| matches!(j.id, Id::Script(_))); }

    /// What is there now. Returns what ended; one that was stopped part way says nothing.
    pub fn merge(&mut self, seen: Vec<Seen>) -> Vec<Ended> {
        let mut over = vec![];
        self.0.retain(|j| {
            let Id::Window(w) = j.id else { return true };
            if seen.iter().any(|s| s.window == w) { return true; }
            if j.counts() && j.part.is_none_or(|p| p >= 0.97) { over.push(Ended { title: if j.kind == Kind::Files { done(&j.title) } else { j.title.clone() }, says: if j.kind == Kind::Install { "Finished" } else { "Done" }, fine: true }); }
            false
        });
        for s in seen {
            match self.0.iter_mut().find(|j| j.id == Id::Window(s.window)) {
                Some(j) => { j.moved |= j.part != s.part; (j.title, j.detail, j.part) = (s.title, s.detail, s.part); }
                None => self.0.push(Job { id: Id::Window(s.window), kind: s.kind, title: s.title, detail: s.detail, part: s.part, started: Instant::now(), seen: Instant::now(), moved: false }),
            }
        }
        over
    }
    /// Lets go of scripts that stopped telling. True when there were any.
    pub fn tidy(&mut self) -> bool { let n = self.0.len(); self.0.retain(|j| matches!(j.id, Id::Window(_)) || j.seen.elapsed() < SILENT); self.0.len() != n }

    /// From a script: {"id": "build", "title": "Building", "progress": 0.4, "detail": "...", "state": "running", "done" or "failed"}.
    pub fn report(&mut self, body: &[u8]) -> Option<Ended> {
        let word = |n: &str| json::at(body, &[n]).and_then(json::text).filter(|t| !t.trim().is_empty());
        let (title, state) = (word("title"), word("state").unwrap_or_default().to_lowercase());
        let id = Id::Script(word("id").or(title.clone()).unwrap_or("job".into()));
        if state == "done" || state == "failed" {
            let j = self.0.remove(self.0.iter().position(|j| j.id == id)?);
            let fine = state == "done";
            return Some(Ended { title: title.unwrap_or(j.title), says: if fine { "Done" } else { "Failed" }, fine });
        }
        let now = Instant::now();
        let i = self.0.iter().position(|j| j.id == id).unwrap_or_else(|| {
            // it asked to be seen
            self.0.push(Job { id, kind: Kind::Script, title: "Working".into(), detail: String::new(), part: None, started: now.checked_sub(LASTS).unwrap_or(now), seen: now, moved: false });
            self.0.len() - 1
        });
        let j = &mut self.0[i];
        if let Some(t) = title { j.title = t.trim().into(); }
        j.part = json::at(body, &["progress"]).and_then(json::number).map(|p| (if p > 1.0 { p / 100.0 } else { p }).clamp(0.0, 1.0));
        j.detail = word("detail").map_or_else(|| detail(j.part, None), |d| d.trim().into());
        j.seen = now;
        None
    }
}

fn detail(part: Option<f64>, left: Option<&str>) -> String {
    let left = left.map(str::trim).filter(|l| !l.is_empty() && !l.to_lowercase().starts_with("calculat")).map(|l| { let mut c = l.chars(); let f = c.next().unwrap(); format!("{}{} left", f.to_lowercase(), c.as_str()) });
    [part.map(|p| format!("{}%", (p * 100.0).round())), left].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

const VERBS: [(&str, &str); 12] = [("Copying", "Copied"), ("Moving", "Moved"), ("Deleting", "Deleted"), ("Recycling", "Recycled"), ("Extracting", "Extracted"), ("Compressing", "Compressed"), ("Restoring", "Restored"), ("Emptying", "Emptied"),
    ("Discarding", ""), ("Applying", ""), ("Preparing", ""), ("Calculating", "")];
fn verb(s: &str) -> Option<&'static (&'static str, &'static str)> { let first = s.trim_start().split(|c: char| !c.is_alphanumeric() && c != '_').next()?; VERBS.iter().find(|v| v.0 == first) }
fn done(title: &str) -> String { verb(title).filter(|v| !v.1.is_empty()).map_or(title.into(), |v| format!("{}{}", v.1, &title.trim_start()[v.0.len()..])) }
/// "Copying 3 items from Here to There" says enough with "Copying 3 items".
fn short(s: &str) -> String {
    let words: Vec<&str> = s.split_whitespace().collect();
    let end = words.iter().skip(1).position(|w| *w == "from" || *w == "to").map_or(words.len(), |i| i + 1);
    let end = if end == words.len() && end > 1 && words[end - 1] == "in" { end - 1 } else { end };
    words[..end].join(" ")
}
fn percent(s: &str) -> Option<f64> {
    s.match_indices('%').find_map(|(i, _)| {
        let t = s[..i].trim_end();
        let from = t.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + t[i..].chars().next().unwrap().len_utf8());
        let n = &t[from..];
        n[n.len().saturating_sub(3)..].parse::<f64>().ok().map(|n| (n / 100.0).min(1.0))
    })
}

/// What the texts in the copy window say: each with the name Windows gives it, if any, and the window's title.
fn copy(window: isize, texts: &[(String, String)], title: &str) -> Option<Seen> {
    let by = |id: &str| texts.iter().find(|t| t.0 == id).map(|t| t.1.as_str());
    let start = by("eltStartText").or(texts.iter().find(|t| verb(&t.1).is_some()).map(|t| t.1.as_str())).filter(|s| !s.trim().is_empty())?;
    let part = by("eltSummary").and_then(percent).or_else(|| percent(title));
    let left = by("eltTimeRemaining").or(texts.iter().find(|t| t.1.to_lowercase().starts_with("about ")).map(|t| t.1.as_str()));
    Some(Seen { window, kind: Kind::Files, title: short(start), detail: detail(part, left), part })
}

// ---------------------------------------------------------------- windows

fn class(h: HWND) -> String { let mut b = [0u16; 64]; let n = unsafe { GetClassNameW(h, &mut b) }; String::from_utf16_lossy(&b[..n as usize]) }
/// As Windows remembers it: a program that hangs is not waited for.
fn text(h: HWND) -> String { let mut b = [0u16; 256]; let n = unsafe { InternalGetWindowText(h, &mut b) }; String::from_utf16_lossy(&b[..n.max(0) as usize]) }
/// Its own sign: a desktop that nobody looks at calls every window unseen.
fn style(h: HWND) -> u32 { unsafe { GetWindowLongW(h, GWL_STYLE) as u32 } }
fn shown(h: HWND) -> bool { style(h) & WS_VISIBLE.0 != 0 }

extern "system" fn add(h: HWND, all: LPARAM) -> BOOL { if shown(h) { unsafe { (*(all.0 as *mut Vec<HWND>)).push(h); } } true.into() }
fn windows(of: Option<HWND>) -> Vec<HWND> {
    let mut all: Vec<HWND> = vec![];
    let to = LPARAM(&mut all as *mut _ as isize);
    unsafe { match of { Some(h) => { let _ = EnumChildWindows(Some(h), Some(add), to); } None => { let _ = EnumWindows(Some(add), to); } } }
    all
}

fn read(auto: &mut Option<IUIAutomation>, h: HWND) -> Result<(String, Vec<(String, String)>)> { unsafe {
    if auto.is_none() { *auto = Some(CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?); }
    let a = auto.as_ref().unwrap();
    let e = a.ElementFromHandle(h)?;
    let all = e.FindAll(TreeScope_Descendants, &a.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_TextControlTypeId.0))?)?;
    let texts = (0..all.Length()?).filter_map(|i| { let t = all.GetElement(i).ok()?; Some((t.CurrentAutomationId().ok()?.to_string(), t.CurrentName().ok()?.to_string())) }).collect();
    Ok((e.CurrentName()?.to_string(), texts))
} }

fn bar(h: HWND, class_of: &str) -> Option<Seen> {
    // a page without a bar waits for you: nothing is going on
    let b = windows(Some(h)).into_iter().find(|c| class(*c).to_lowercase().contains("progress"))?;
    let title = text(h).trim().to_string();
    if title.is_empty() { return None; }
    let ask = |m: u32, w: usize| { let mut r = 0usize; (unsafe { SendMessageTimeoutW(b, m, WPARAM(w), LPARAM(0), SMTO_ABORTIFHUNG, 200, Some(&mut r)) }.0 != 0).then_some(r as isize as f64) };
    const RANGE: u32 = 0x407;
    const PLACE: u32 = 0x408;
    const RUNS: u32 = 0x08; // it only shows that something goes on
    let part = if style(b) & RUNS != 0 { None } else { (|| { let (low, high, at) = (ask(RANGE, 1)?, ask(RANGE, 0)?, ask(PLACE, 0)?); (high > low).then(|| ((at - low) / (high - low)).clamp(0.0, 1.0)) })() };
    let (small, sets) = (title.to_lowercase(), class_of != "#32770");
    Some(Seen { window: h.0 as isize, kind: if sets || small.contains("setup") || small.contains("install") { Kind::Install } else { Kind::Bar }, title, detail: detail(part, None), part })
}

const COPIES: &str = "OperationStatusWindow";
fn scan(auto: &mut Option<IUIAutomation>) -> Vec<Seen> {
    let mut all = vec![];
    let mut copies = false;
    for h in windows(None) {
        let c = class(h);
        if !matches!(c.as_str(), COPIES | "MsiDialogCloseClass" | "MsiDialogNoCloseClass" | "TWizardForm" | "#32770") { continue; }
        let mut who = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut who)); if who == GetCurrentProcessId() { continue; } }
        all.extend(if c == COPIES {
            copies = true;
            // plain texts first, which costs little. Windows draws its own, so those are asked for the long way
            let mut texts: Vec<_> = windows(Some(h)).into_iter().map(|t| (String::new(), text(t))).collect();
            let mut title = text(h);
            if !texts.iter().any(|t| verb(&t.1).is_some()) { if let Ok((name, more)) = read(auto, h) { title = name; texts.extend(more); } }
            copy(h.0 as isize, &texts, &title)
        } else { bar(h, &c) });
    }
    if !copies { *auto = None; }
    all
}

/// Tells what is there, once a second, as long as there is something or has just been.
pub fn watch(tell: impl Fn(Vec<Seen>) + Send + 'static) -> Option<Watch> {
    let stop = Arc::new(Bell::new().ok()?);
    let end = stop.clone();
    std::thread::Builder::new().stack_size(256 << 10).spawn(move || crate::com::with(|| {
        let (mut auto, mut there) = (None, false);
        loop {
            let seen = scan(&mut auto);
            if unsafe { WaitForSingleObject(end.0, 0) } == WAIT_OBJECT_0 { return; }
            if !seen.is_empty() || there { there = !seen.is_empty(); tell(seen); }
            if unsafe { WaitForSingleObject(end.0, 1000) } == WAIT_OBJECT_0 { return; }
        }
    })).ok()?;
    Some(Watch(stop))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(all: &[(&str, &str)]) -> Vec<(String, String)> { all.iter().map(|a| (a.0.into(), a.1.into())).collect() }
    fn win(window: isize, kind: Kind, part: Option<f64>) -> Seen { Seen { window, kind, title: "Copying 3 items".into(), detail: String::new(), part } }
    fn old(j: &mut Jobs) { for j in &mut j.0 { j.started -= LASTS; } }

    #[test]
    fn the_copy_window_in_words() {
        let s = copy(1, &t(&[("eltStartText", "Copying 1,204 items from "), ("eltSummary", "45% complete"), ("eltTimeRemaining", "About 2 minutes")]), "x").unwrap();
        assert_eq!((s.title.as_str(), s.detail.as_str(), s.part), ("Copying 1,204 items", "45% · about 2 minutes left", Some(0.45)));
        let s = copy(1, &t(&[("", "Moving 3 items from Here to There"), ("", "Calculating time")]), "7 % done").unwrap();
        assert_eq!((s.title.as_str(), s.detail.as_str()), ("Moving 3 items", "7%"));
        assert_eq!(copy(1, &t(&[("", "Deleting")]), "").unwrap().part, None);
        assert!(copy(1, &t(&[("", "Hello"), ("", "Copyingmore")]), "50%").is_none());
        assert_eq!([done("Copying 3 items"), done("Applying changes"), done("Report")], ["Copied 3 items", "Applying changes", "Report"]);
        assert_eq!([percent("é100%"), percent("no"), percent("%")], [Some(1.0), None, None]);
    }

    #[test]
    fn a_job_is_shown_after_a_moment_and_tells_its_end() {
        let mut j = Jobs::default();
        assert!(j.merge(vec![win(1, Kind::Files, Some(0.2))]).is_empty() && j.now().is_none() && j.soon().is_some());
        old(&mut j);
        assert_eq!(j.now().unwrap().1, 1);
        j.merge(vec![win(1, Kind::Files, Some(0.99)), win(2, Kind::Bar, Some(0.5))]);
        old(&mut j);
        assert_eq!(j.now().unwrap().1, 1, "a bar that stands still does not count");
        j.merge(vec![win(1, Kind::Files, Some(0.99)), win(2, Kind::Bar, Some(0.6))]);
        assert_eq!(j.now().unwrap().1, 2);
        assert_eq!(j.merge(vec![]), [Ended { title: "Copied 3 items".into(), says: "Done", fine: true }], "the other was stopped part way");
        assert!(j.now().is_none());
        j.merge(vec![win(3, Kind::Files, None)]);
        assert!(j.merge(vec![]).is_empty(), "over at once: nothing to tell");
    }

    #[test]
    fn scripts_report() {
        let mut j = Jobs::default();
        assert!(j.report(br#"{"id":"b","title":"Building","progress":40}"#).is_none());
        let now = j.now().map(|(j, n)| (j.title.clone(), j.detail.clone(), j.part, n));
        assert_eq!(now, Some(("Building".into(), "40%".into(), Some(0.4), 1)));
        j.report(br#"{"id":"b","progress":0.5,"detail":"linking"}"#);
        assert_eq!(j.now().map(|(j, _)| (j.title.as_str(), j.detail.as_str())), Some(("Building", "linking")));
        assert!(j.report(br#"{"id":"other","state":"done"}"#).is_none());
        assert_eq!(j.report(br#"{"id":"b","state":"failed"}"#), Some(Ended { title: "Building".into(), says: "Failed", fine: false }));
        j.report(b"{}");
        assert_eq!(j.now().unwrap().0.title, "Working");
        j.0[0].seen -= SILENT;
        assert!(j.tidy() && j.now().is_none() && !j.tidy());
    }
}
