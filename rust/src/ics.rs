//! Reads a calendar (.ics) as Google, Outlook, Apple and Moodle hand it out: its events of the days asked for, with repeats
//! worked out. Times are seconds since 1601 on the clock of this PC.

use crate::when::{date_of, day_of};
use crate::zone::{self, Zone};
use std::collections::HashSet;

const DAY: i64 = 86400;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Event { pub title: String, pub start: i64, pub end: i64, pub all_day: bool, pub join: Option<String>, pub place: String, /** The calendar's own name for it. */ pub id: String, /** Its category: in Moodle that is the course. */ pub group: String }

#[derive(Clone, PartialEq)]
enum Clock { Utc, Of(std::boxed::Box<Zone>) }

#[derive(Default)]
struct Raw { uid: String, group: String, title: String, place: String, text: String, url: String, conference: String, rule: Option<String>, start: Option<i64>, end: Option<i64>, length: Option<i64>, all_day: bool, cancelled: bool, clock: Option<Clock>, except: HashSet<i64>, replaces: Option<i64> }

fn utc(t: i64, c: &Clock) -> i64 { match c { Clock::Utc => t, Clock::Of(z) => zone::to_utc(t, Some(z)) } }

impl Raw {
    fn here(&self, t: i64) -> i64 { match &self.clock { Some(c) if !self.all_day => zone::from_utc(utc(t, c), None), _ => t } }

    /// The end can be in another time zone than the start (a flight). This puts it on the start's clock.
    fn on_clock(&mut self, t: i64, c: Option<Clock>) -> i64 {
        if self.start.is_none() { if self.clock.is_none() { self.clock = c; } return t; }
        match (&c, &self.clock) { (Some(a), Some(b)) if a != b => { let u = utc(t, a); match b { Clock::Utc => u, Clock::Of(z) => zone::from_utc(u, Some(z)) } } _ => t }
    }
}

/// Long lines are cut by bytes, also through the middle of an Arabic letter: joined before the letters are read.
pub fn whole(b: &[u8]) -> String {
    let (mut o, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let eol = if b[i] == b'\n' { 1 } else if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') { 2 } else { 0 };
        if eol > 0 && matches!(b.get(i + eol), Some(b' ' | b'\t')) { i += eol + 1; continue; }
        o.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(o.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&o)).into_owned()
}

/// A date, or a date with a time.
fn time(v: &str) -> Option<(i64, bool)> {
    let v = v.trim();
    let only = v.chars().count() == 8;
    let v = v.trim_end_matches(['Z', 'z']);
    let b = v.as_bytes();
    if b.len() != if only { 8 } else { 15 } || !only && b[8] != b'T' || b.iter().enumerate().any(|(i, c)| i != 8 && !c.is_ascii_digit()) { return None; }
    let n = |a: usize, z: usize| v[a..z].parse::<i64>().unwrap();
    let (y, m, d) = (n(0, 4), n(4, 6), n(6, 8));
    let day = day_of(y, m.clamp(1, 12), d);
    if y < 1602 || date_of(day) != (y, m, d) { return None; }
    if only { return Some((day * DAY, true)); }
    let (h, mi, s) = (n(9, 11), n(11, 13), n(13, 15));
    (h < 24 && mi < 60 && s < 60).then_some((day * DAY + h * 3600 + mi * 60 + s, false))
}

/// Nothing: whatever clock this PC is on.
fn clock(value: &str, id: Option<&str>) -> Option<Clock> {
    if value.ends_with('Z') { return Some(Clock::Utc); }
    let id = id.filter(|i| !i.is_empty())?;
    if id.eq_ignore_ascii_case("utc") || id.eq_ignore_ascii_case("etc/utc") { return Some(Clock::Utc); }
    zone::named(id).map(|z| Clock::Of(std::boxed::Box::new(z)))
}

fn plain(s: &str) -> String { s.replace("\\n", "\n").replace("\\N", "\n").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\").trim().to_string() }

/// "P1DT2H30M", "PT45M", "P2W".
fn length(v: &str) -> Option<i64> {
    let (back, v) = match v.strip_prefix('-') { Some(v) => (-1, v), None => (1, v) };
    let (mut all, mut n, mut late) = (0i64, None::<i64>, false);
    for c in v.strip_prefix('P')?.chars() {
        if let Some(d) = c.to_digit(10) { n = Some(n.unwrap_or(0).checked_mul(10)?.checked_add(d as i64)?); continue; }
        if c == 'T' { late = true; continue; }
        all = all.checked_add(n.take()?.checked_mul(match (c, late) { ('W', _) => 7 * DAY, ('D', false) => DAY, ('H', true) => 3600, ('M', true) => 60, ('S', true) => 1, _ => return None })?)?;
        if c == 'W' { break; }
    }
    Some(back * all)
}

fn read(r: &mut Raw, line: &str) {
    // NAME;PARAM=x;PARAM="a:b":value
    let mut quoted = false;
    let Some(colon) = line.find(|c| { if c == '"' { quoted = !quoted; } c == ':' && !quoted }) else { return };
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut head = head.split(';');
    let name = head.next().unwrap().to_ascii_uppercase();
    let id = head.find_map(|p| p.get(..5).is_some_and(|k| k.eq_ignore_ascii_case("TZID=")).then(|| p[5..].trim_matches('"')));
    match name.as_str() {
        "UID" => r.uid = value.into(),
        "CATEGORIES" => r.group = plain(value),
        "SUMMARY" => r.title = plain(value),
        "LOCATION" => r.place = plain(value),
        "DESCRIPTION" => r.text = plain(value),
        "URL" => r.url = value.into(),
        "X-GOOGLE-CONFERENCE" | "X-MICROSOFT-SKYPETEAMSMEETINGURL" | "X-MICROSOFT-ONLINEMEETINGCONFLINK" => r.conference = value.into(),
        "STATUS" => r.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
        "RRULE" => r.rule = Some(value.into()),
        "DTSTART" => if let Some((t, day)) = time(value) { (r.start, r.all_day, r.clock) = (Some(t), day, clock(value, id)); },
        "DTEND" => if let Some((t, _)) = time(value) { r.end = Some(r.on_clock(t, clock(value, id))); },
        "DURATION" => if let Some(n) = length(value) { r.length = Some(n); },
        "EXDATE" => for x in value.split(',') { if let Some((t, _)) = time(x) { let t = r.on_clock(t, clock(x, id)); r.except.insert(t); } },
        "RECURRENCE-ID" => if let Some((t, _)) = time(value) { r.replaces = Some(r.on_clock(t, clock(value, id))); },
        _ => {}
    }
}

/// Links to known meeting services only, since anyone can put a link in an invitation.
fn join_link(r: &Raw) -> Option<String> { [&r.conference, &r.url, &r.place, &r.text].into_iter().find_map(|s| meeting(s)) }

fn meeting(s: &str) -> Option<String> {
    const KNOWN: [&str; 8] = ["zoom.us", "zoomgov.com", "meet.google.com", "teams.microsoft.com", "teams.live.com", "webex.com", "whereby.com", "meet.jit.si"];
    let low = s.to_ascii_lowercase();
    low.match_indices("https://").find_map(|(i, _)| {
        let rest = &s[i + 8..];
        let slash = rest.find('/')?;
        let host = &low[i + 8..i + 8 + slash];
        let fits = host.split('.').all(|l| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')) && KNOWN.iter().any(|k| host.strip_suffix(k).is_some_and(|h| h.is_empty() || h.ends_with('.')));
        let path = &rest[slash + 1..];
        let end = path.find(|c: char| c.is_whitespace() || "<>\"'\\)".contains(c)).unwrap_or(path.len());
        (fits && end > 0).then(|| s[i..i + 8 + slash + 1 + end].trim_end_matches(['.', ',', '>']).to_string())
    })
}

const CODES: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];
fn weekday(day: i64) -> i64 { (day + 1).rem_euclid(7) } // 1601 began on a Monday

struct Rule { freq: String, every: i64, count: i64, until: Option<i64>, days: Vec<(i64, i64)>, month_days: Vec<i64>, months: Vec<i64>, pos: i64, week_start: i64 }

fn rule(r: &Raw, s: &str) -> Rule {
    let s = s.to_uppercase();
    let of = |k: &str| s.split(';').filter_map(|p| p.split_once('=')).find(|p| p.0 == k).map(|p| p.1);
    let numbers = |k| of(k).unwrap_or("").split(',').filter_map(|x| x.parse::<i64>().ok()).filter(|n| *n != 0).collect::<Vec<_>>();
    Rule {
        freq: of("FREQ").unwrap_or("").into(),
        every: of("INTERVAL").and_then(|n| n.parse::<i32>().ok()).filter(|n| *n > 0).unwrap_or(1) as i64,
        count: of("COUNT").and_then(|n| n.parse::<i32>().ok()).map_or(i64::MAX, |n| n as i64),
        until: of("UNTIL").and_then(|u| time(u).map(|(t, day)| if day { t + DAY - 1 } else if let (true, Some(Clock::Of(z))) = (u.ends_with('Z'), &r.clock) { zone::from_utc(t, Some(z)) } else { t })),
        days: of("BYDAY").unwrap_or("").split(',').filter_map(|x| { let n = x.len().checked_sub(2)?; Some((CODES.iter().position(|c| Some(*c) == x.get(n..))? as i64, x[..n].parse().unwrap_or(0))) }).collect(),
        month_days: numbers("BYMONTHDAY"),
        months: numbers("BYMONTH").into_iter().filter(|m| (1..=12).contains(m)).collect(),
        pos: of("BYSETPOS").and_then(|p| p.parse().ok()).unwrap_or(0),
        week_start: of("WKST").and_then(|w| CODES.iter().position(|c| *c == w)).unwrap_or(1) as i64,
    }
}

fn in_month(y: i64, m: i64, r: &Rule, start_day: i64) -> Vec<i64> {
    let first = day_of(y, m, 1);
    let len = if m == 12 { 31 } else { day_of(y, m + 1, 1) - first };
    let mut list = Vec::new();
    for (day, nth) in &r.days {
        let all: Vec<_> = (first..first + len).filter(|d| weekday(*d) == *day).collect();
        if *nth == 0 { list.extend(&all); } else if nth.unsigned_abs() as usize <= all.len() { list.push(if *nth > 0 { all[*nth as usize - 1] } else { all[all.len() - nth.unsigned_abs() as usize] }); }
    }
    if r.days.is_empty() {
        let own = [start_day];
        for md in if r.month_days.is_empty() { &own[..] } else { &r.month_days } { let d = if *md > 0 { *md } else { len + 1 + md }; if (1..=len).contains(&d) { list.push(first + d - 1); } } // the 31st simply does not happen in a short month
    }
    list.sort_unstable();
    list.dedup();
    let n = r.pos.unsigned_abs() as usize;
    if r.pos != 0 && n <= list.len() { return vec![if r.pos > 0 { list[n - 1] } else { list[list.len() - n] }]; }
    list
}

/// Goes through the days a rule names, in order, until `each` has seen enough.
fn candidates(start: i64, r: &Rule, last: i64, each: &mut dyn FnMut(i64) -> bool) {
    let (first, clock) = (start.div_euclid(DAY), start.rem_euclid(DAY));
    let ((y, m, start_day), last_day) = (date_of(first), last.div_euclid(DAY));
    let fits = |mo: i64| r.months.is_empty() || r.months.contains(&mo);
    match r.freq.as_str() {
        "DAILY" => { let mut d = first; while d * DAY + clock <= last { if (r.days.is_empty() || r.days.iter().any(|x| x.0 == weekday(d))) && fits(date_of(d).1) && !each(d * DAY + clock) { return; } d += r.every; } }
        "WEEKLY" => {
            let from = |d: i64| (d - r.week_start).rem_euclid(7);
            let mut week = first - from(weekday(first));
            let mut on: Vec<_> = if r.days.is_empty() { vec![from(weekday(first))] } else { r.days.iter().map(|x| from(x.0)).collect() };
            on.sort_unstable();
            on.dedup();
            while week <= last_day { for o in &on { if !each((week + o) * DAY + clock) { return; } } week += 7 * r.every; }
        }
        "MONTHLY" => {
            let mut at = y * 12 + m - 1;
            let end = { let (y, m, _) = date_of(last_day); y * 12 + m - 1 };
            while at <= end { let (y, m) = (at.div_euclid(12), at.rem_euclid(12) + 1); if fits(m) { for d in in_month(y, m, r, start_day) { if !each(d * DAY + clock) { return; } } } at += r.every; }
        }
        "YEARLY" => {
            let mut months = if r.months.is_empty() { vec![m] } else { r.months.clone() };
            months.sort_unstable();
            let (mut y, end) = (y, date_of(last_day).0);
            while y <= end { for m in &months { for d in in_month(y, *m, r, start_day) { if !each(d * DAY + clock) { return; } } } y += r.every; }
        }
        _ => { each(start); }
    }
}

fn occurrences(r: &Raw, start: i64, from: i64, to: i64) -> Vec<i64> {
    let Some(text) = r.rule.as_ref().filter(|_| r.replaces.is_none()) else { return if r.except.contains(&start) { vec![] } else { vec![start] } };
    let rule = rule(r, text);
    // the days asked for are on this PC's clock and the rule runs on the event's own; a day either side covers any difference
    let last = rule.until.unwrap_or(i64::MAX).min(to + DAY);
    let (mut out, mut given) = (vec![], 0);
    candidates(start, &rule, last, &mut |d| {
        if d < start { return true; }
        given += 1;
        if d > last || given > rule.count { return false; }
        if d >= from - DAY && !r.except.contains(&d) { out.push(d); }
        true
    });
    out
}

/// All events that touch this span, the soonest first.
pub fn parse(ics: &str, from: i64, to: i64) -> Vec<Event> {
    let (mut raws, mut now, mut nested) = (Vec::new(), None::<Raw>, 0);
    for line in ics.split('\n').map(|l| l.trim_end_matches('\r')) {
        if line == "BEGIN:VEVENT" { (now, nested) = (Some(Raw::default()), 0); continue; }
        let Some(r) = &mut now else { continue };
        if line == "END:VEVENT" { raws.extend(now.take().filter(|r| r.start.is_some())); }
        else if line.starts_with("BEGIN:") { nested += 1; } // alarms inside the event have their own fields
        else if line.starts_with("END:") { nested -= 1; }
        else if nested == 0 { read(r, line); }
    }
    // changed instances of a repeating event replace the original one on that day
    let replaced: HashSet<_> = raws.iter().filter_map(|r| Some((r.uid.clone(), r.here(r.replaces?)))).collect();
    let mut all = Vec::new();
    for r in raws.iter().filter(|r| !r.cancelled) {
        let start = r.start.unwrap();
        let length = r.length.or(r.end.map(|e| e - start)).unwrap_or(if r.all_day { DAY } else { 0 }).max(0);
        for s in occurrences(r, start, from - length, to) {
            let here = r.here(s);
            if r.replaces.is_none() && replaced.contains(&(r.uid.clone(), here)) { continue; }
            let end = if r.all_day { here + length } else { r.here(s + length) };
            if end < from || here > to { continue; }
            all.push(Event { title: if r.title.is_empty() { "Busy".into() } else { r.title.clone() }, start: here, end, all_day: r.all_day, join: join_link(r), place: r.place.clone(), id: r.uid.clone(), group: r.group.clone() });
        }
    }
    all.sort_by_key(|e| e.start);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::when::stamp;

    #[test]
    fn the_same_as_todays_app() { // SKERRY_ICS: calendars and what the app itself made of them
        let Ok(folder) = std::env::var("SKERRY_ICS") else { return };
        let (mut files, mut events, mut twice) = (0, 0, 0);
        for f in std::fs::read_dir(&folder).unwrap().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "ics")) {
            let theirs = std::fs::read_to_string(f.with_extension("out")).unwrap();
            let (from, to) = (day_of(2026, 3, 1) * DAY, day_of(2027, 4, 5) * DAY);
            let ours: String = parse(&whole(&std::fs::read(&f).unwrap()), from, to).iter().map(|e| format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\n", stamp(e.start), stamp(e.end), e.all_day as u8, e.title.replace('\n', "|"), e.join.as_deref().unwrap_or("-"), e.place.replace('\n', "|"), e.group)).collect();
            assert_eq!(ours.lines().count(), theirs.lines().count(), "{f:?}");
            // in the hour that comes twice in autumn this takes the first one, as the standard for calendars says; the app takes the second
            let hour = |l: &str| l.split('\t').map(|c| if c.len() == 19 { let n = |a: usize, z: usize| c[a..z].parse::<i64>().unwrap(); (day_of(n(0, 4), n(5, 7), n(8, 10)) * DAY + n(11, 13) * 3600 + n(14, 16) * 60 + n(17, 19)).to_string() } else { c.into() }).collect::<Vec<_>>();
            for (a, b) in ours.lines().zip(theirs.lines()).filter(|(a, b)| a != b) {
                let (x, y) = (hour(a), hour(b));
                assert!(x[2..] == y[2..] && (0..2).all(|i| { let d = y[i].parse::<i64>().unwrap() - x[i].parse::<i64>().unwrap(); d == 0 || d == 3600 }), "{f:?}\n{a}\n{b}");
                twice += 1;
            }
            files += 1; events += ours.lines().count();
        }
        println!("{files} calendars, {events} events the same, {twice} of them in an hour that comes twice");
        assert!(twice * 200 < events);
    }

    #[test]
    fn a_small_calendar() {
        let s = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Team\\, wee\r\n kly\r\nDTSTART:20260302T090000\r\nDTEND:20260302T093000\r\nRRULE:FREQ=WEEKLY;COUNT=3\r\nEXDATE:20260309T090000\r\nDESCRIPTION:see https://evil.example/zoom.us/x and https://us02web.zoom.us/j/1?a=b.\r\nBEGIN:VALARM\r\nDESCRIPTION:no\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:a\r\nRECURRENCE-ID:20260316T090000\r\nDTSTART:20260316T140000\r\nDURATION:PT45M\r\nEND:VEVENT\r\nEND:VCALENDAR";
        let all = parse(&whole(s.as_bytes()), day_of(2026, 3, 1) * DAY, day_of(2026, 4, 1) * DAY);
        let short: Vec<_> = all.iter().map(|e| (e.title.as_str(), stamp(e.start), (e.end - e.start) / 60)).collect();
        assert_eq!(short, [("Team, weekly", "2026-03-02T09:00:00".into(), 30), ("Busy", "2026-03-16T14:00:00".into(), 45)]);
        assert_eq!(all[0].join.as_deref(), Some("https://us02web.zoom.us/j/1?a=b"));
    }

    #[test]
    fn only_known_meetings() {
        for (s, yes) in [("https://meet.google.com/abc", true), ("https://notzoom.us/j", false), ("https://zoom.us.evil.example/j", false), ("http://zoom.us/j", false), ("https://zoom.us/", false), ("x HTTPS://A.Webex.com/m y", true), ("https://me@zoom.us/x", false)] { assert_eq!(meeting(s).is_some(), yes, "{s}"); }
    }

    #[test]
    fn nonsense_does_no_harm() {
        let line = "RRULE:FREQ=MONTHLY;INTERVAL=2147483647;BYDAY=-9MO,XX,é,5SU;BYSETPOS=-99;UNTIL=99991231\nDTSTART:99990101T000000\nDTSTART:16020101\nDURATION:P99999999999999999999D\nDTEND:20260230\nEXDATE:,,Z\nSUMMARY";
        for l in line.lines() { for m in line.lines() { let _ = parse(&format!("BEGIN:VEVENT\n{l}\n{m}\nEND:VEVENT"), 0, day_of(2030, 1, 1) * DAY); } }
    }
}
