//! What the widgets fetch: the weather, a city you type, and your two calendars. Each on a thread of its own that ends with it.

use crate::ics::{self, Event};
use crate::sky::{self, Place, Sky};
use crate::web::{self, Fail};
use crate::when;
use crate::{lyrics, translate};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Which { Meetings, Moodle }
/// What a place is looked up for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum For { Weather, Prayer }

pub enum Got { Sky(Result<Sky, &'static str>, (bool, Option<Place>)), Place(For, Result<Place, &'static str>), Events(Which, u32, Result<Vec<Event>, Bad>), Words(u32, translate::Said), /** The words of this song, or no connection. */ Lyrics(u32, Result<lyrics::Lines, ()>) }

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bad { pub says: &'static str, pub dead: bool }

/// `pretend`: nothing reaches the internet. The weather and cities are asked at SKERRY_WEB, calendars only on this PC.
pub struct Net { tell: Sender<Got>, got: Receiver<Got>, wake: Arc<dyn Fn() + Send + Sync>, pretend: Option<Option<PathBuf>>, pub sky_busy: bool }

const PATIENCE: Duration = Duration::from_secs(12);
const MOST: usize = 20 << 20;

fn here(url: &str) -> bool { web::parts(url).is_some_and(|p| matches!(p.0, "127.0.0.1" | "localhost" | "[::1]")) }

fn fetch(url: &str, patience: Duration, most: usize, pretends: bool) -> Result<Vec<u8>, Fail> { web::get(&place(url, pretends)?, patience, most) }

/// Where it is really asked: a test asks a server of its own.
fn place(url: &str, pretends: bool) -> Result<String, Fail> {
    if !pretends || here(url) { return Ok(url.into()); }
    let base = std::env::var("SKERRY_WEB").ok().filter(|b| here(b)).ok_or(Fail::Away)?;
    if !url.contains("open-meteo.com") && !url.contains("mymemory") && !url.contains("lrclib.net") { return Err(Fail::Away); }
    Ok(format!("{base}{}", web::parts(url).ok_or(Fail::Away)?.2))
}

impl Net {
    pub fn new(pretend: Option<Option<PathBuf>>, wake: impl Fn() + Send + Sync + 'static) -> Self { let (tell, got) = channel(); Self { tell, got, wake: Arc::new(wake), pretend, sky_busy: false } }
    pub fn next(&self) -> Option<Got> { self.got.try_recv().ok() }

    fn go(&self, work: impl FnOnce(bool) -> Got + Send + 'static) {
        let (tell, wake, pretends) = (self.tell.clone(), self.wake.clone(), self.pretend.is_some());
        std::thread::spawn(move || {
            let Some(g) = crate::com::with(|| work(pretends)) else { return };
            let _ = tell.send(g);
            wake();
        });
    }

    pub fn sky(&mut self, city: Option<Place>, fahrenheit: bool) {
        if std::mem::replace(&mut self.sky_busy, true) { return; }
        self.go(move |pretends| Got::Sky(whereabouts(&city, pretends).and_then(|p| {
            let b = fetch(&sky::address(p.lat, p.lon, fahrenheit), PATIENCE, 1 << 20, pretends).map_err(|_| "Weather unavailable")?;
            sky::read(&b).ok_or("Weather unavailable")
        }), (fahrenheit, city)));
    }

    pub fn city(&self, name: String, what: For) { self.go(move |pretends| Got::Place(what, fetch(&sky::city_address(&name), PATIENCE, 1 << 20, pretends).map_err(|_| sky::OFFLINE).and_then(|b| sky::read_city(&b)))); }
    /// It says what is wrong in the same words as what is right, whatever the page's own number.
    pub fn words(&self, text: String, to: usize, turn: u32) {
        self.go(move |pretends| Got::Words(turn, match place(&translate::address(&text, to), pretends).and_then(|u| web::talk(&u, PATIENCE, 1 << 20)) {
            Ok((status, b)) => if !b.starts_with(b"{") && matches!(status, 403 | 429) { translate::Said::wrong(translate::LIMIT) } else { translate::read(&b, to) },
            Err(Fail::Slow) => translate::Said::wrong("The translation service did not answer. Try again."),
            Err(Fail::Away) => translate::Said::wrong("No connection"),
            Err(_) => translate::Said::wrong("Translation failed"),
        }));
    }
    pub fn lyrics(&self, s: &crate::media::Song, turn: u32) {
        let (title, artist, album, length) = (s.title.clone(), s.artist.clone(), s.album.clone(), s.length);
        self.go(move |pretends| Got::Lyrics(turn, lyrics::find(&title, &artist, &album, length, |u| fetch(u, PATIENCE, 4 << 20, pretends))));
    }
    pub fn locate(&self, what: For) { self.go(move |pretends| Got::Place(what, whereabouts(&None, pretends))); }

    fn events(&self, which: Which, turn: u32, url: String) {
        self.go(move |pretends| Got::Events(which, turn, {
            let patience = if which == Which::Moodle { Duration::from_secs(40) } else { PATIENCE };
            fetch(&url, patience, MOST, pretends).map_err(|_| AWAY).and_then(|b| read(&b, when::local() as i64, if which == Which::Moodle { 400 } else { 8 }))
        }));
    }
}

fn whereabouts(city: &Option<Place>, pretends: bool) -> Result<Place, &'static str> {
    if let Some(c) = city { return Ok(c.clone()); }
    if pretends { Ok(Place { name: "Where you are".into(), lat: 51.48, lon: 0.0, country: "GB".into() }) } else { sky::here() }
}

const AWAY: Bad = Bad { says: "Calendar unavailable", dead: false };

fn read(b: &[u8], now: i64, days: i64) -> Result<Vec<Event>, Bad> {
    let text = ics::whole(b);
    // what Moodle says about a link that stopped working, and about a calendar with nothing in it
    if text.starts_with("Invalid authentication") { return Err(Bad { says: "This link no longer works. Copy a new one", dead: true }); }
    if text.starts_with("bad serialization") { return Ok(vec![]); }
    if !text.contains("BEGIN:VCALENDAR") { return Err(Bad { says: "That link isn't a calendar", dead: false }); }
    // a download that broke off must not look like a calendar with fewer things in it
    if !text.trim_end().ends_with("END:VCALENDAR") { return Err(AWAY); }
    Ok(ics::parse(&text, now - 30 * 3600, now + days * 86400))
}

/// The address to download. Plain http is refused, since the link is a secret.
pub fn normal(typed: &str) -> Result<String, &'static str> {
    let s = typed.trim();
    let s = if s.get(..9).is_some_and(|w| w.eq_ignore_ascii_case("webcal://")) { format!("https://{}", &s[9..]) } else { s.to_string() };
    let bad = s.contains(|c: char| c.is_whitespace() || c.is_control());
    match web::parts(&s) {
        Some((_, _, _, safe)) if !bad && (safe || here(&s)) => Ok(s),
        Some((_, _, _, false)) if !bad => Err("Use a link that starts with https, so nobody can read it on the way"),
        _ => Err("That isn't a calendar link"),
    }
}

/// Upcoming events from a private link. Only read: nothing is sent back.
pub struct Calendar { which: Which, pub url: Option<String>, pub events: Vec<Event>, pub error: Option<&'static str>, pub loaded: bool, next: Option<Instant>, busy: bool, turn: u32 }

impl Calendar {
    pub fn new(which: Which) -> Self { Self { which, url: None, events: vec![], error: None, loaded: false, next: None, busy: false, turn: 0 } }
    pub fn on(&self) -> bool { self.url.is_some() }
    pub fn follow(&mut self, url: Option<String>) { let turn = self.turn + 1; *self = Self { url, turn, ..Self::new(self.which) }; }

    /// Can be called often: it only downloads when the last copy is old.
    pub fn refresh(&mut self, net: &Net) {
        let Some(url) = self.url.clone().filter(|_| !self.busy && self.next.is_none_or(|n| Instant::now() >= n)) else { return };
        self.busy = true;
        net.events(self.which, self.turn, url);
    }

    /// True when it was for the link that is used now.
    pub fn take(&mut self, turn: u32, got: Result<Vec<Event>, Bad>) -> bool {
        if turn != self.turn { return false; }
        self.busy = false;
        let mins = match got {
            Ok(e) => { (self.events, self.error, self.loaded) = (e, None, true); if self.which == Which::Moodle { 30 } else { 10 } }
            Err(b) => { self.error = Some(b.says); if b.dead { 30 } else { 1 } } // the last good copy stays, and it tries again soon
        };
        self.next = Some(Instant::now() + Duration::from_secs(mins * 60));
        true
    }

    /// Still going or coming up, soonest first. Those that last all day only today, and last.
    pub fn upcoming(&self, now: i64) -> Vec<&Event> {
        let mut all: Vec<_> = self.events.iter().filter(|e| e.end > now && (!e.all_day || e.start.div_euclid(86400) <= now.div_euclid(86400))).collect();
        all.sort_by_key(|e| (e.all_day, e.start));
        all
    }
}

/// "in 5 min", "Now, until 11:00", "Tomorrow 09:00", "Sun 15:00"
pub fn when_text(e: &Event, now: i64) -> String {
    let time = |t: i64| when::say(t.div_euclid(60), true);
    if e.all_day { return "All day".into(); }
    if e.start <= now { return format!("Now, until {}", time(e.end)); }
    let mins = (e.start - now + 59) / 60;
    if mins < 60 { return format!("in {mins} min"); }
    match e.start.div_euclid(86400) - now.div_euclid(86400) { 0 => time(e.start), 1 => format!("Tomorrow {}", time(e.start)), _ => when::say(e.start.div_euclid(60), false) }
}

/// Your links are secrets: encrypted by Windows for you alone, on this PC.
pub fn lock(s: &str) -> Option<String> { crypt(s.as_bytes(), true).map(|b| b.iter().map(|b| format!("{b:02x}")).collect()) }
pub fn unlock(s: &str) -> Option<String> {
    let s = s.trim().as_bytes();
    let b: Option<Vec<u8>> = s.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
    String::from_utf8(crypt(&b.filter(|b| !b.is_empty())?, false)?).ok()
}
fn crypt(b: &[u8], lock: bool) -> Option<Vec<u8>> {
    let (from, mut to) = (CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as _ }, CRYPT_INTEGER_BLOB::default());
    unsafe {
        if lock { CryptProtectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()? } else { CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()? }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(to.pbData as _)));
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::when::day_of;

    #[test]
    fn links_are_checked_and_locked() {
        assert_eq!(normal(" webcal://a.example/x.ics ").as_deref(), Ok("https://a.example/x.ics"));
        assert!(normal("http://a.example/x").unwrap_err().starts_with("Use a link") && normal("http://127.0.0.1:81/x").is_ok());
        for t in ["", "nonsense", "ftp://a", "https://a b", "file:///x"] { assert_eq!(normal(t), Err("That isn't a calendar link")); }
        let l = lock("https://a.example/secret").unwrap();
        assert!(!l.contains("example") && unlock(&l).as_deref() == Some("https://a.example/secret") && unlock("zz").is_none() && unlock("").is_none() && unlock("0102").is_none());
    }

    #[test]
    fn what_a_server_answers() {
        let now = day_of(2026, 3, 9) * 86400 + 13 * 3600;
        let r = |s: &str| read(s.as_bytes(), now, 8);
        assert!(r("Invalid authentication").unwrap_err().dead && r("<html>").unwrap_err().says == "That link isn't a calendar" && r("BEGIN:VCALENDAR\nBEGIN:VEV").unwrap_err() == AWAY && r("bad serialization").unwrap().is_empty());
        let e = r("BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20260309T132000\nDTEND:20260309T140000\nSUMMARY:Tide\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART;VALUE=DATE:20260309\nSUMMARY:Holiday\nEND:VEVENT\nEND:VCALENDAR\n").unwrap();
        let mut c = Calendar::new(Which::Meetings);
        c.follow(Some("https://x".into()));
        assert!(!c.take(0, Ok(vec![])) && c.take(1, Ok(e)));
        let up = c.upcoming(now);
        assert_eq!((up.len(), up[0].title.as_str(), when_text(up[0], now), when_text(up[1], now)), (2, "Tide", "in 20 min".into(), "All day".into()));
        assert!(c.take(1, Err(AWAY)) && c.events.len() == 2 && c.error.is_some()); // the last copy stays
        assert!(when_text(c.upcoming(now + 1500)[0], now + 1500).starts_with("Now, until ") && c.upcoming(now + 86400).is_empty());
    }

    #[test]
    fn a_test_copy_stays_off_the_internet() { assert_eq!(fetch("https://example.com/x", PATIENCE, 10, true), Err(Fail::Away)); }
}
