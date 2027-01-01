//! How much you have used Claude Code, counted from the logs it keeps on this PC. Only while its widget is shown.
//! Takes the time and the token counts from each reply; messages are not kept, shown or sent anywhere.

use crate::{json, when, zone};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const DAYS: usize = 7;

/// Tokens per day, today last.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Used { pub found: bool, pub days: [u64; DAYS], pub five: u64 }

#[derive(Default)]
struct Scan { read: HashMap<PathBuf, u64>, hours: HashMap<i64, u64>, seen: HashSet<u64>, buf: Vec<u8> }

pub struct Usage { folder: PathBuf, scan: Arc<Mutex<Scan>>, last: Arc<Mutex<(Option<Used>, f64, bool)>> }

impl Usage {
    pub fn new(folder: PathBuf) -> Self { Self { folder, scan: Default::default(), last: Default::default() } }
    pub fn used(&self) -> Option<Used> { self.last.lock().unwrap().0.clone() }

    /// Reads what was added since the last time, at most every 20 seconds. Calls `told` when there is something new to show.
    pub fn refresh(&self, told: impl FnOnce() + Send + 'static) {
        let now = when::utc();
        { let mut l = self.last.lock().unwrap(); if l.2 || (now - l.1).abs() < 20.0 { return; } l.2 = true; }
        let (scan, last, folder) = (self.scan.clone(), self.last.clone(), self.folder.clone());
        std::thread::spawn(move || {
            // the first time can be hundreds of megabytes: it stays out of the way of everything else
            use windows::Win32::System::Threading::*;
            unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST); }
            let used = scan.lock().unwrap().look(&folder, when::local() as i64);
            let mut l = last.lock().unwrap();
            let news = l.0.as_ref() != Some(&used);
            *l = (Some(used), when::utc(), false);
            drop(l);
            if news { told(); }
        });
    }
}

impl Scan {
    fn look(&mut self, folder: &Path, now: i64) -> Used {
        let since = (now.div_euclid(86400) - DAYS as i64 + 1) * 86400;
        self.hours.retain(|h, _| *h >= since);
        let found = folder.is_dir();
        self.folder(folder, since, 0);
        self.buf = Vec::new();
        let mut used = Used { found, ..Default::default() };
        for (h, n) in &self.hours {
            if let Some(d) = used.days.get_mut((h - since).div_euclid(86400) as usize) { *d += n; }
            if *h > now - 5 * 3600 { used.five += n; }
        }
        used
    }

    fn folder(&mut self, folder: &Path, since: i64, deep: u8) {
        for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (Ok(about), path) = (f.metadata(), f.path()) else { continue };
            if about.is_dir() { if deep < 8 { self.folder(&path, since, deep + 1); } continue; }
            if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("jsonl")) { continue; }
            let at = about.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
            if zone::from_utc(at + zone::UNIX, None) < since { continue; }
            let from = self.read.get(&path).copied().filter(|n| about.len() >= *n).unwrap_or(0); // shorter: written anew
            if about.len() == from { continue; }
            if let Ok(n) = self.file(&path, from, since) { self.read.insert(path, n); }
        }
    }

    /// How far it got: the end of the last complete line.
    fn file(&mut self, path: &Path, from: u64, since: i64) -> std::io::Result<u64> {
        let mut f = std::fs::File::open(path)?;
        f.seek(SeekFrom::Start(from))?;
        let mut buf = std::mem::take(&mut self.buf);
        if buf.is_empty() { buf.resize(1 << 18, 0); }
        let (mut have, mut done) = (0, from);
        loop {
            if have == buf.len() { buf.resize(have * 2, 0); } // one line can be several megabytes
            let n = match f.read(&mut buf[have..]) { Ok(0) | Err(_) => break, Ok(n) => n };
            let (mut line, mut look) = (0, have);
            have += n;
            while let Some(i) = buf[look..have].iter().position(|b| *b == b'\n') { self.count(&buf[line..look + i], since); line = look + i + 1; look = line; }
            if line > 0 { buf.copy_within(line..have, 0); have -= line; done += line as u64; }
        }
        self.buf = buf;
        Ok(done)
    }

    fn count(&mut self, line: &[u8], since: i64) {
        let has = |w: &[u8]| line.windows(w.len()).any(|x| x == w);
        if !has(b"\"type\":\"assistant\"") || !has(b"\"usage\":{") || json::at(line, &["type"]) != Some(b"\"assistant\"") { return; }
        let Some(at) = json::at(line, &["timestamp"]).and_then(json::text).and_then(|t| moment(&t)).map(|t| zone::from_utc(t, None)) else { return };
        if at < since { return; }
        let Some(m) = json::at(line, &["message"]) else { return };
        // one reply is logged once per part, and again in copied sessions: it counts once
        if let Some(id) = json::at(m, &["id"]).filter(|i| i.len() > 2 && i[0] == b'"') { if !self.seen.insert(id.iter().fold(14695981039346656037, |h, b| (h ^ *b as u64).wrapping_mul(1099511628211))) { return; } }
        // what is read from the cache is left out: it is the same text read again, and would drown everything else
        let n: f64 = ["input_tokens", "output_tokens", "cache_creation_input_tokens"].iter().filter_map(|k| json::at(m, &["usage", k]).and_then(json::number)).sum();
        *self.hours.entry(at.div_euclid(3600) * 3600).or_default() += n.max(0.0) as u64;
    }
}

/// "2026-03-09T13:20:11.123Z", in seconds since 1601.
fn moment(s: &str) -> Option<i64> {
    let n = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let mut t = when::day_of(n(0, 4)?, n(5, 7).filter(|m| (1..=12).contains(m))?, n(8, 10)?) * 86400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?;
    if let Some(i) = s.get(19..)?.find(['+', '-']) { let z = 19 + i; t -= (n(z + 1, z + 3)? * 60 + n(z + 4, z + 6).unwrap_or(0)) * if &s[z..=z] == "-" { -60 } else { 60 }; }
    Some(t)
}

pub fn short(n: u64) -> String {
    let f = n as f64;
    if n >= 1_000_000 { format!("{:.1}M", f / 1e6) } else if n >= 10_000 { format!("{:.0}K", f / 1e3) } else if n >= 1000 { format!("{:.1}K", f / 1e3) } else { n.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_pretend_logs() {
        let d = std::env::temp_dir().join("skerry-usage");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        let now = when::local() as i64 / 86400 * 86400 + 23 * 3600;
        let line = |back: i64, id: &str, n: u64| { let at = zone::to_utc(now - back, None); format!("{{\"type\":\"assistant\",\"message\":{{\"id\":\"{id}\",\"content\":[{{\"text\":\"\\\"usage\\\":{{\"}}],\"usage\":{{\"input_tokens\":{n},\"output_tokens\":5,\"cache_read_input_tokens\":999}}}},\"timestamp\":\"{}.123Z\"}}\n", when::stamp(at)) };
        let f = d.join("a/b/s.jsonl");
        std::fs::write(&f, line(60, "1", 100) + &line(60, "1", 100) + "{\"type\":\"user\"}\nnonsense\n" + &line(7 * 3600, "2", 1000) + &line(86400 * 2, "3", 7) + &line(86400 * 9, "4", 9) + "{\"half").unwrap();
        let mut s = Scan::default();
        let u = s.look(&d, now);
        assert_eq!((u.found, u.days, u.five), (true, [0, 0, 0, 0, 12, 0, 1110], 105));
        let old = std::fs::read_to_string(&f).unwrap();
        std::fs::write(&f, old + "\":1}\n" + &line(10, "5", 45)).unwrap(); // the rest of that line, and a new one
        assert_eq!(s.look(&d, now).days[6], 1160);
        assert_eq!(s.look(&d, now).days[6], 1160);
        assert_eq!(s.look(&d.join("none"), now).found, false);
    }

    #[test]
    fn short_numbers() {
        assert_eq!([0, 999, 1000, 9940, 10_400, 999_400, 1_234_567].map(short), ["0", "999", "1.0K", "9.9K", "10K", "999K", "1.2M"]);
        assert_eq!(moment("2026-03-09T13:20:11+02:00"), moment("2026-03-09T11:20:11Z"));
        assert!(moment("yesterday").is_none());
    }
}
