//! What you have to hand in, made out of a Moodle calendar link. Moodle's calendar/export_execute.php says what is in it.

use crate::ics::Event;
use crate::{web, zone};
use std::collections::HashSet;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Due { pub id: String, pub title: String, /** The short code when the course has one ("AI445"), else its name. */ pub course: String, pub name: String, /** On this PC's clock, exactly as Moodle has it. */ pub at: i64, pub done: bool, /** 1: the early reminder came. 2: the last one came. */ pub told: u8 }

impl Due {
    /// The time to show. "Friday 0:00" is the end of Thursday, and reading it as Friday costs you the assignment.
    pub fn shown(&self) -> i64 { if self.at.rem_euclid(86400) == 0 { self.at - 60 } else { self.at } }
}

/// A missed one stays this long, so you see that it was missed.
pub const KEEP_LATE: i64 = 86400;

fn path(url: &str) -> Option<&str> { let p = web::parts(url)?.2; Some(p.split('?').next().unwrap()) }
fn ends(url: &str, page: &str) -> bool { path(url).is_some_and(|p| p.to_ascii_lowercase().ends_with(page)) }

pub fn is_moodle(url: &str) -> bool { ends(url, "/calendar/export_execute.php") }
/// The page where the link is made, which is easily copied instead of the link.
pub fn is_export_page(url: &str) -> bool { ends(url, "/calendar/export.php") }

/// Moodle puts a time span in the link, and "this week" is its first choice. This asks for the next 60 days of everything instead.
pub fn widen(url: &str) -> String {
    if !is_moodle(url) { return url.into(); }
    let url = url.split('#').next().unwrap();
    let (page, query) = url.split_once('?').unwrap_or((url, ""));
    let mut parts: Vec<_> = query.split('&').filter(|p| !p.is_empty()).collect();
    let custom = parts.contains(&"preset_time=custom"); // the university's own span, usually longer
    parts.retain(|p| !p.starts_with("preset_what=") && (custom || !p.starts_with("preset_time=")));
    parts.push("preset_what=all");
    if !custom { parts.push("preset_time=recentupcoming"); }
    format!("{page}?{}", parts.join("&"))
}

/// The day in Moodle's own calendar, without the secret part of the link.
pub fn page_for(url: &str, d: &Due) -> Option<String> {
    if !is_moodle(url) { return None; }
    let page = url.split(['?', '#']).next()?;
    Some(format!("{}/view.php?view=day&time={}", &page[..page.rfind('/')?], zone::to_utc(d.at, None) - zone::UNIX))
}

fn tidy(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }

/// Its short code if it begins with one, and its whole name.
pub fn course_of(s: &str) -> (String, String) {
    let s = tidy(s);
    let b = s.as_bytes();
    let run = |from: usize, f: fn(&u8) -> bool| b[from.min(b.len())..].iter().take_while(|c| f(c)).count();
    let letters = run(0, u8::is_ascii_alphabetic);
    let from = letters + matches!(b.get(letters), Some(b' ' | b'-')) as usize;
    let digits = run(from, u8::is_ascii_digit);
    let more = run(from + digits, u8::is_ascii_alphanumeric);
    let code = (1..=6).contains(&letters) && (2..=4).contains(&digits) && (more == 0 || more == 1);
    (if code { s[..from + digits + more].to_ascii_uppercase() } else { s.clone() }, s)
}

fn cut(title: &str, end: &str) -> Option<String> {
    let n = title.len().checked_sub(end.len())?;
    (title.get(n..)?.eq_ignore_ascii_case(end) && title[..n].ends_with(' ')).then(|| title[..n].trim_end().to_string())
}

pub fn from(events: &[Event], now: i64) -> Vec<Due> {
    let mut all = Vec::new();
    for e in events {
        let mut title = tidy(&e.title);
        if ["opens", "is due to be graded"].iter().any(|w| cut(&title, w).is_some()) || e.start < now - KEEP_LATE { continue; }
        let mut extension = false;
        if let Some((t, x)) = [("is due", false), ("is due (extension)", true), ("closes", false), ("should be completed", false)].iter().find_map(|(w, x)| Some((cut(&title, w)?, *x))) { (title, extension) = (t, x); }
        let (course, name) = course_of(&e.group);
        // an all-day entry is for the whole day, so it ends when the day does
        let at = if e.all_day { (e.start.div_euclid(86400) + 1) * 86400 } else { e.start };
        all.push((Due { id: if e.id.is_empty() { format!("{}|{}", e.start, e.title) } else { e.id.clone() }, title, course, name, at, done: false, told: 0 }, extension));
    }
    // more time just for you: your own date counts, and the one for everybody else goes
    for i in 0..all.len() {
        if !all[i].1 { continue; }
        let mine = all[i].0.clone();
        let theirs: Vec<_> = (0..all.len()).filter(|j| !all[*j].1 && all[*j].0.title == mine.title && !all[*j].0.id.is_empty() && (mine.name.is_empty() || all[*j].0.name == mine.name)).collect();
        if let (true, [one]) = (mine.name.is_empty(), &theirs[..]) { let o = all[*one].0.clone(); (all[i].0.course, all[i].0.name) = (o.course, o.name); }
        if theirs.len() == 1 || !mine.name.is_empty() { for j in theirs { all[j].0.id.clear(); } }
    }
    let (mut same, mut ids) = (HashSet::new(), HashSet::new());
    let mut out: Vec<_> = all.into_iter().map(|d| d.0).filter(|d| !d.id.is_empty() && same.insert((d.title.clone(), d.name.clone(), d.at)) && ids.insert(d.id.clone())).collect();
    out.sort_by_key(|d| d.at);
    out
}

/// The new list, with what you ticked off and what was already said. A changed date is said again.
pub fn merge(old: &[Due], mut fresh: Vec<Due>) -> Vec<Due> {
    for d in &mut fresh { if let Some(o) = old.iter().find(|o| o.id == d.id) { d.done = o.done; d.told = if o.at == d.at { o.told } else { 0 }; } }
    fresh
}

/// 1 or 2 when it is time for that reminder, else 0. When both are due, only the last one counts.
pub fn stage(d: &Due, now: i64, first_hours: i64, last_hours: i64) -> u8 {
    let left = d.at - now;
    if d.done || left <= 0 { 0 }
    else if last_hours > 0 && left <= last_hours * 3600 { if d.told < 2 { 2 } else { 0 } }
    else if first_hours > 0 && left <= first_hours * 3600 && d.told < 1 { 1 }
    else { 0 }
}

/// How they are kept, so they are there without internet too.
pub fn save(all: &[Due]) -> String { all.iter().map(|d| format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\n", d.at, d.done as u8, d.told, d.id.replace('\t', " "), d.course, d.name, d.title)).collect() }
pub fn load(s: &str) -> Vec<Due> {
    s.lines().filter_map(|l| { let c: Vec<_> = l.splitn(7, '\t').collect(); let [at, done, told, id, course, name, title] = c[..] else { return None }; Some(Due { at: at.parse().ok()?, done: done == "1", told: told.parse().ok()?, id: id.into(), course: course.into(), name: name.into(), title: title.into() }) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(title: &str, group: &str, start: i64, id: &str) -> Event { Event { title: title.into(), group: group.into(), start, end: start, id: id.into(), ..Default::default() } }
    const D: i64 = 155_000 * 86400;

    #[test]
    fn links() {
        let u = "https://m.example.org/calendar/export_execute.php?userid=1&authtoken=x&preset_what=all&preset_time=weeknow";
        assert!(is_moodle(u) && !is_export_page(u) && is_export_page("https://m.example.org/calendar/export.php?"));
        assert_eq!(widen(u), "https://m.example.org/calendar/export_execute.php?userid=1&authtoken=x&preset_what=all&preset_time=recentupcoming");
        assert_eq!(widen("https://m.example.org/calendar/export_execute.php?a=1&preset_time=custom&preset_what=user"), "https://m.example.org/calendar/export_execute.php?a=1&preset_time=custom&preset_what=all");
        assert_eq!(widen("https://x.example/a.ics?b"), "https://x.example/a.ics?b");
        let p = page_for(u, &Due { at: zone::from_utc(zone::UNIX + 1_800_000_000, None), ..Default::default() }).unwrap();
        assert_eq!(p, "https://m.example.org/calendar/view.php?view=day&time=1800000000");
        assert!(!p.contains("authtoken"));
    }

    #[test]
    fn courses() {
        for (s, code) in [("AI445 Deep  Learning", "AI445"), ("cs 101", "CS 101"), ("Math-201a: x", "MATH-201A"), ("Physics", "Physics"), ("ABCDEFG12", "ABCDEFG12"), ("CS1", "CS1"), ("CS12345", "CS12345"), ("CS101ab", "CS101ab"), ("", "")] { assert_eq!(course_of(s).0, code); }
    }

    #[test]
    fn reads_what_moodle_writes() {
        let all = from(&[e("Quiz 1 opens", "CS101", D, "1"), e("Quiz 1 closes", "CS101", D + 60, "2"), e("Essay is due", "AI445 Ethics", D + 90, "3"), e("Essay is due (extension)", "", D + 900, "4"), e("Old is due", "", D - 90000, "5"), e("Essay is due to be graded", "", D, "6"), e("Lab", "", D, "7"), e("Lab", "", D, "8")], D);
        let short: Vec<_> = all.iter().map(|d| (d.title.as_str(), d.course.as_str(), d.at - D)).collect();
        assert_eq!(short, [("Lab", "", 0), ("Quiz 1", "CS101", 60), ("Essay", "AI445", 900)]);
        assert_eq!(load(&save(&all)), all);
    }

    #[test]
    fn says_it_twice() {
        let mut d = Due { at: D + 20 * 3600, ..Default::default() };
        assert_eq!(stage(&d, D, 24, 3), 1);
        d.told = 1;
        assert_eq!([stage(&d, D, 24, 3), stage(&d, D + 18 * 3600, 24, 3), stage(&d, D + 21 * 3600, 24, 3), stage(&d, D + 18 * 3600, 24, 0)], [0, 2, 0, 0]);
        let moved = merge(&[Due { id: "a".into(), at: 5, told: 2, done: true, ..Default::default() }], vec![Due { id: "a".into(), at: 6, ..Default::default() }]);
        assert!(moved[0].done && moved[0].told == 0);
        assert_eq!(Due { at: D, ..Default::default() }.shown(), D - 60);
    }
}
