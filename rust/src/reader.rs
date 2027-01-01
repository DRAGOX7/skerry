//! Finds a time in what you type: "call Sam tomorrow at 5", "pay rent in 2 hours", "water the plants every Friday", and the
//! same in Arabic. Careful on purpose: a to-do that merely has a number in it is left alone. The patterns are the C# island's.
//! Times are seconds on the clock of this place since 1601.

use crate::pattern::{Found, Pattern};
use crate::repeat::{next, Repeat, DAY};
use crate::when::{day_of, date_of};

const IN: &str = r"(?<!\w)in\s+(?:(?<half>half\s+an\s+hour)|(?<quarter>a\s+quarter\s+of\s+an\s+hour)|(?<n>an?|one|two|three|four|five|six|seven|eight|nine|ten|fifteen|twenty|thirty|\d+(?:\.\d+)?)\s*(?<u>minutes?|mins?|hours?|hrs?|days?|weeks?|(?<=\d)[mh])(?:(?<andhalf>\s+and\s+a\s+half)|\s+(?:and\s+)?(?<n2>\d+)\s*(?:minutes?|mins?|m))?)(?![\w'])";
const AR_IN: &str = r"(?<!\w)بعد\s+(?:(?<half>نصف?)\s+ساعه|(?<quarter>ربع)\s+ساعه|(?:(?<n>\d+|خمسه?|عشره?|ثلاثه?|تلات|اربعه?)\s*)?(?<u>دقيقتين|دقيقه|دقائق|دقايق|ساعتين|ساعه|ساعات|يومين|يوم|ايام|اسبوعين|اسبوع|اسابيع)(?<andhalf>\s+ونصف?)?)(?!\w)(?!\s+ال)";
const EVERY_WORD: &str = r"(?<!\w)every\s+(?:(?<wd>weekday|work\s*day)|(?<day>day)|(?<week>week)|(?<d>monday|tuesday|wednesday|thursday|friday|saturday|sunday|mon|tues?|wed|thu(?:rs?)?|fri|sat|sun))(?![\w'])|(?<!\w)every\s+(?=(?:morning|afternoon|evening|night)(?![\w']))";
const EVERY_TAIL: &str = r"(?<!\w)(?:(?<wd>(?:on\s+)?weekdays)|(?<day>daily|everyday)|(?<week>weekly))(?=\s*$|\s+(?:at|@)\s|\s+\d)";
const AR_EVERY: &str = r"(?<!\w)(?:كل\s+(?:يوم\s+)?(?<d>الاحد|الاثنين|التنين|الثلاثاء|الثلاثا|التلاتا|الاربعاء|الاربعا|الخميس|الجمعه|السبت)|(?<day>كل\s+يوم|يوميً?اً?)|(?<week>كل\s+اسبوع|اسبوعيً?اً?))(?!\w)";
const TOMORROW: &str = r"(?<!\w)(?<!(?:for|after|before|until|till|since|from)\s)(?:tomorrow|tomorow|tommorow|tmrw|tmr)(?![\w'])|(?<!\w)(?<!(?:بعد|قبل)\s)(?:بكرا|بكره|باكر|غدً?ا?ً?)(?!\w)";
const AFTER: &str = r"(?<!\w)(?:the\s+)?day\s+after\s+tomorrow(?![\w'])|(?<!\w)بعد\s+(?:بكرا|بكره|غدً?ا?ً?)(?!\w)";
const TODAY: &str = r"(?<!\w)today(?![\w'])|(?<!\w)اليوم(?!\w)";
const TONIGHT: &str = r"(?<!\w)tonight(?![\w'])|(?<!\w)الليله(?!\w)";
const NEXT_WEEK: &str = r"(?<!\w)next\s+week(?![\w'])|(?<!\w)الاسبوع\s+(?:الجاي|القادم)(?!\w)";
const WEEKDAY: &str = r"(?<!\w)(?<!(?:for|after|before|until|till|since|from)\s)(?:(?<sure>on|by|this|next)\s+(?<d>monday|tuesday|wednesday|thursday|friday|saturday|sunday|mon|tues?|wed|thu(?:rs?)?|fri|sat|sun)|(?<d>monday|tuesday|wednesday|thursday|friday|saturday|sunday))(?![\w'])|(?<!\w)(?<!(?:بعد|قبل)\s(?:يوم\s)?)(?:(?<sure>يوم)\s+)?(?<d>الاحد|الاثنين|التنين|الثلاثاء|الثلاثا|التلاتا|الاربعاء|الاربعا|الخميس|الجمعه|السبت)(?!\w)";
const DATE: &str = r"(?<!\w)(?:on\s+|by\s+)?(?:(?<n>\d{1,2})(?:st|nd|rd|th)?\s+(?:of\s+)?(?<mon>jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)|(?<mon>jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\s+(?<n>\d{1,2})(?:st|nd|rd|th)?)(?![\w'])";
const CLOCK_AP: &str = r"(?<![\w:.])(?:(?:at|by)\s+|@\s*)?(?<h>\d{1,2})(?:[:.](?<m>[0-5]\d))?\s*(?:(?<am>a\.?m)|(?<pm>p\.?m))(?!\w)\.?";
const CLOCK_AT: &str = r"(?<!\w)(?:at\s+|@\s*)(?<h>\d{1,2}):(?<m>[0-5]\d)(?![\w:])";
const HOUR_AT: &str = r"(?<!\w)(?:at\s+|@\s*)(?<h>\d{1,2})(?=\s*$|\s*[,;!?]|\.(?!\d)|\s+(?:o'?clock|on|today|tonight|tomorrow|tmrw|tmr|every|daily|weekly|in\s+the|about|with|for|and|to|next|this|monday|tuesday|wednesday|thursday|friday|saturday|sunday)(?!\w))(?:\s+o'?clock)?";
const CLOCK: &str = r"(?<![\w:./])(?<h>\d{1,2}):(?<m>[0-5]\d)(?![\w:])";
const AR_CLOCK: &str = r"(?<!\w)(?:(?:ع|على)\s*)?(?:ال|عال)ساعه\s*(?<h>\d{1,2}|واحده|وحده|ثنتين|تنتين|ثلاثه|تلاته|اربعه|خمسه|سته|سبعه|ثمانيه|تمانيه|تسعه|عشره|احدعش|اثنعش|اطنعش)(?::(?<m>[0-5]\d))?(?:\s+(?<q>ونصف?|وربع|وثلث|وتلت|الا\s+ربع|الا\s+ثلث|الا\s+تلت))?(?:\s*(?:(?<am>صباحً?ا?ً?|الصبح|ص)|(?<pm>مساءً?ا?|المساء|المسا|العصر|المغرب|العشاء|العشا|بالليل|م)|(?<noon>الظهر|ظهرً?ا?ً?)))?(?!\w)";
const AR_CLOCK_AP: &str = r"(?<![\w:./])(?<h>\d{1,2})(?::(?<m>[0-5]\d))?\s*(?:(?<am>صباحً?ا?ً?|الصبح|ص)|(?<pm>مساءً?ا?|المساء|المسا|العصر|المغرب|العشاء|العشا|بالليل|م)|(?<noon>الظهر|ظهرً?ا?ً?))(?!\w)";
const NAMED: &str = r"(?<!\w)(?:at\s+)?(?:(?<noon>noon|midday)|(?<mid>midnight))(?![\w'])";
const PART: &str = r"(?:(?<!\w)(?:in\s+the|this|at)\s+|(?<=(?:tomorrow|tmrw|day|every)\s+))(?<part>morning|afternoon|evening|night)(?![\w'])";
const AR_PART: &str = r"(?<!\w)(?<part>الصبح|الظهر|العصر|المغرب|المساء|المسا|بالليل)(?!\w)";
const LEAD: &str = r"^\s*(?:(?:please\s+)?remind\s+me\s+(?:to\s+|about\s+)?|ذكرني\s+(?:ان\s+|أن\s+|إن\s+|ب)?)";

/// What was found. `rest`: the to-do without the words about time.
#[derive(Clone, PartialEq, Debug)]
pub struct Timed { pub at: i64, pub repeat: Option<Repeat>, pub rest: String, pub past: bool }

fn lower(c: char) -> char { let mut l = c.to_lowercase(); match (l.next(), l.next()) { (Some(one), None) => one, _ => c } }

/// As many letters as before, so that places still fit: small letters, 0-9, one spelling for each Arabic letter.
fn plain(c: char) -> char {
    match c {
        '٠'..='٩' => (b'0' + (c as u32 - '٠' as u32) as u8) as char,
        'أ' | 'إ' | 'آ' => 'ا',
        'ى' => 'ي',
        'ة' => 'ه',
        '’' => '\'',
        _ => lower(c),
    }
}

fn number(s: &str) -> Option<f64> {
    Some(match s {
        "a" | "an" | "one" | "واحده" | "وحده" | "" => 1.0, "two" | "ثنتين" | "تنتين" => 2.0, "three" | "ثلاث" | "ثلاثه" | "تلات" | "تلاته" => 3.0,
        "four" | "اربع" | "اربعه" => 4.0, "five" | "خمس" | "خمسه" => 5.0, "six" | "سته" => 6.0, "seven" | "سبعه" => 7.0, "eight" | "ثمانيه" | "تمانيه" => 8.0,
        "nine" | "تسعه" => 9.0, "ten" | "عشر" | "عشره" => 10.0, "احدعش" => 11.0, "اثنعش" | "اطنعش" => 12.0, "fifteen" => 15.0, "twenty" => 20.0, "thirty" => 30.0,
        _ => return s.parse().ok(),
    })
}

/// Sunday is 0.
fn weekday(s: &str) -> i64 {
    match s {
        "الاحد" => 0, "الاثنين" | "التنين" => 1, "الخميس" => 4, "الجمعه" => 5, "السبت" => 6,
        _ if s.starts_with("الارب") => 3,
        _ if !s.is_ascii() => 2,
        _ => match &s[..2] { "mo" => 1, "tu" => 2, "we" => 3, "th" => 4, "fr" => 5, "sa" => 6, _ => 0 },
    }
}

#[derive(Clone, Copy)]
struct Time { h: f64, m: f64, pm: Option<bool>, exact: bool }

fn hm(h: f64, m: f64) -> i64 { ((h * 60.0 + m) * 60.0) as i64 }

/// Which 5 is meant on a day that is not today: 5 in the afternoon, but 9 in the morning.
fn later(t: Time, part: Option<&str>) -> i64 {
    if t.exact { return hm(t.h, t.m); }
    let h = t.h % 12.0;
    if let Some(pm) = t.pm { return hm(if pm { h + 12.0 } else { h }, t.m); }
    match part {
        Some("morning" | "الصبح") => hm(h, t.m),
        None => hm(if h < 7.0 { h + 12.0 } else { h }, t.m),
        Some("night" | "بالليل") => hm(if h < 5.0 { h + 24.0 } else { h + 12.0 }, t.m), // 1 at night is after midnight
        _ => hm(h + 12.0, t.m),
    }
}

fn hour_of(part: Option<&str>) -> Option<i64> {
    Some(3600 * match part? { "morning" | "الصبح" => 9, "الظهر" => 12, "afternoon" => 14, "العصر" => 16, "evening" | "المغرب" | "المساء" | "المسا" => 18, "night" | "بالليل" => 20, _ => return None })
}

/// Today: the next time the clock says that, but nobody means 4 in the morning without saying so.
fn soonest(t: Time, part: Option<&str>, day: i64, now: i64) -> Option<i64> {
    if t.exact || t.pm.is_some() || part.is_some() { return Some(day + later(t, part)).filter(|a| *a > now); }
    [t.h % 12.0, t.h % 12.0 + 12.0].into_iter().filter(|h| *h >= 7.0).map(|h| day + hm(h, t.m)).find(|a| *a > now)
}

struct Reader { s: Vec<char>, cuts: Vec<(usize, usize)> }

impl Reader {
    /// A word is used once: "every Friday" is not also a Friday.
    fn take(&mut self, all: &[&str]) -> Option<Found> {
        for p in all {
            let (p, mut from) = (Pattern::new(p), 0);
            while let Some(f) = p.find(&self.s, from) {
                if !self.cuts.iter().any(|c| f.from < c.1 && c.0 < f.to) { self.cuts.push((f.from, f.to)); return Some(f); }
                from = f.to;
            }
        }
        None
    }

    /// Outside: nothing sensible. Inside: no time.
    fn time(&mut self, any: bool) -> Option<Option<Time>> {
        if let Some(n) = self.take(&[NAMED]) { return Some(Some(Time { h: if n.has("mid") { 24.0 } else { 12.0 }, m: 0.0, pm: None, exact: true })); }
        let m = match self.take(&[CLOCK_AP, AR_CLOCK, AR_CLOCK_AP, CLOCK_AT, HOUR_AT]) {
            Some(m) => m,
            None => {
                let Some(m) = Pattern::new(CLOCK).find(&self.s, 0) else { return Some(None) };
                let h = m.get("h");
                // "John 3:16" is not a time. "15:30" is, and so is "tomorrow 3:30".
                if !any && !h.starts_with('0') && h.parse::<u32>().is_ok_and(|h| h < 13) { return Some(None); }
                self.cuts.push((m.from, m.to));
                m
            }
        };
        let raw = m.get("h");
        let (h, q) = (number(raw)?, m.get("q"));
        let mut min = if m.has("m") { number(m.get("m"))? } else { 0.0 };
        if !q.is_empty() { min = if q.starts_with("الا") { if q.contains("ربع") { -15.0 } else { -20.0 } } else if q.contains("ربع") { 15.0 } else if q.contains("نص") { 30.0 } else { 20.0 }; }
        if h > 23.0 { return None; }
        let mut pm = if m.has("am") { Some(false) } else if m.has("pm") { Some(true) } else if m.has("noon") { Some(h == 12.0 || h < 6.0) } else { None };
        if h > 12.0 { pm = None; }
        Some(Some(Time { h, m: min, pm, exact: h > 12.0 || h == 0.0 || raw.chars().count() == 2 && raw.starts_with('0') && pm.is_none() }))
    }

    fn part(&mut self, all: &[&str]) -> Option<String> { self.take(all).map(|f| f.get("part").to_string()) }

    fn at_edge(&self, f: &Found) -> bool {
        self.s[..f.from].iter().all(|c| c.is_whitespace()) || self.s[f.to..].iter().all(|c| " .!،,".contains(*c))
    }

    fn done(mut self, text: &str, at: i64, repeat: Option<Repeat>, now: i64) -> Option<Timed> {
        const LAST: i64 = 3_067_671 * DAY; // the end of the year 9999
        if !(0..LAST).contains(&at) { return None; }
        let mut rest: Vec<char> = text.chars().collect();
        self.cuts.sort_by(|a, b| b.cmp(a));
        for (a, b) in self.cuts { rest.splice(a..b, [' ']); }
        let small: Vec<char> = rest.iter().map(|c| lower(*c)).collect();
        if let Some(f) = Pattern::new(LEAD).find(&small, 0) { rest.drain(f.from..f.to); }
        let rest: String = rest.into_iter().collect();
        let mut left = String::new();
        for c in rest.chars() { if !c.is_whitespace() { left.push(c); } else if !left.ends_with(' ') { left.push(' '); } }
        let left = left.replace(" ,", ",");
        let left = left.trim_matches(|c| " ,،-–:;".contains(c));
        (!left.is_empty()).then(|| Timed { at, repeat, rest: left.into(), past: at <= now })
    }
}

/// Nothing when there is no time in it.
pub fn read(text: &str, now: i64) -> Option<Timed> {
    if text.trim().is_empty() || text.encode_utf16().count() > 300 { return None; }
    let mut r = Reader { s: text.chars().map(plain).collect(), cuts: vec![] };
    let today = now.div_euclid(DAY) * DAY;

    // "in two hours"
    if let Some(g) = r.take(&[IN, AR_IN]) {
        let u = g.get("u");
        let mut n = if g.has("half") { 0.5 } else if g.has("quarter") { 0.25 } else { number(g.get("n"))? * if u.ends_with("ين") { 2.0 } else { 1.0 } };
        if g.has("andhalf") { n += 0.5; }
        let (minutes, days, weeks) = (u.starts_with('m') || u.starts_with("دق"), u.starts_with('d') || matches!(u, "يوم" | "يومين" | "ايام"), u.starts_with('w') || u.starts_with("اس"));
        if !days && !weeks {
            let more = if g.has("n2") { number(g.get("n2"))? } else { 0.0 };
            let at = now.saturating_add(((n * if minutes { 1.0 } else { 60.0 } + more) * 60.0 + 1e-6) as i64);
            return r.done(text, at - at.rem_euclid(60), None, now); // on the minute, so the list and the notice say the same time
        }
        let day = today.saturating_add(((n * if weeks { 7.0 } else { 1.0 }).round_ties_even() as i64).saturating_mul(DAY));
        let hour = r.time(true)?;
        return r.done(text, day.saturating_add(hour.map_or(9 * 3600, |t| later(t, None))), None, now);
    }

    // how often, which day, what time
    let (mut repeat, mut on, mut day, mut is_today, mut tonight, mut sure) = (None, None, None, false, false, true);
    if let Some(e) = r.take(&[EVERY_WORD, EVERY_TAIL, AR_EVERY]) {
        if e.has("d") { on = Some(weekday(e.get("d"))); repeat = Some(Repeat::Weekly); } else { repeat = Some(if e.has("wd") { Repeat::Weekdays } else if e.has("week") { Repeat::Weekly } else { Repeat::Daily }); }
    }
    if on.is_none() {
        if r.take(&[AFTER]).is_some() { day = Some(today + 2 * DAY); }
        else if r.take(&[TOMORROW]).is_some() { day = Some(today + DAY); }
        else if r.take(&[TONIGHT]).is_some() { day = Some(today); (is_today, tonight) = (true, true); }
        else if r.take(&[TODAY]).is_some() { day = Some(today); is_today = true; }
        else if r.take(&[NEXT_WEEK]).is_some() { day = Some(today + 7 * DAY); }
        else if let Some(d) = r.take(&[DATE]) {
            let name: String = d.get("mon").chars().take(3).collect();
            let month = "janfebmaraprmayjunjulaugsepoctnovdec".find(&name)? as i64 / 3 + 1;
            let (year, n) = (date_of(today / DAY).0, d.get("n").parse::<i64>().ok()?);
            if n < 1 || date_of(day_of(year, month, n)) != (year, month, n) { return None; }
            let mut at = day_of(year, month, n);
            // the 29th of February becomes the 28th in a year without one
            if at < today / DAY { at = day_of(year + 1, month, n); if date_of(at).1 != month { at -= 1; } }
            day = Some(at * DAY);
        }
        else if let Some(d) = r.take(&[WEEKDAY]) { on = Some(weekday(d.get("d"))); sure = d.has("sure") || r.at_edge(&d); }
    }

    let has_day = day.is_some() || on.is_some() || repeat.is_some();
    let time = r.time(has_day)?;
    let mut part = r.part(&[PART]).or_else(|| if has_day { r.part(&[AR_PART]) } else { None });
    if tonight { part = part.or(Some("night".into())); }
    if time.is_none() && part.is_none() && (!has_day || is_today || !sure) { return None; } // "Finish this today" has no time to remind you at
    let part = part.as_deref();

    let first = |r: Repeat| if r == Repeat::Weekly { Repeat::Daily } else { r };
    let mut at;
    if day.is_some() || on.is_some() {
        let t = match time { None => Some(hour_of(part).unwrap_or(9 * 3600)), Some(t) if on.is_some() || !is_today => Some(later(t, part)), _ => None };
        if let Some(on) = on {
            at = today + (on - (today / DAY + 1)).rem_euclid(7) * DAY + t?;
            if at <= now { at += 7 * DAY; }
        } else {
            let day = day?;
            at = match (t, time) { (Some(t), _) => day + t, (None, Some(t)) => soonest(t, part, day, now).unwrap_or(day + later(t, part)), _ => return None };
        }
        if let Some(r) = repeat { at = next(at - DAY, first(r), at - 60); }
    } else if let Some(r) = repeat {
        // the first one is the next time that hour comes round
        at = today + time.map_or(hour_of(part).unwrap_or(9 * 3600), |t| later(t, part));
        if at <= now || r == Repeat::Weekdays { at = next(at - DAY, first(r), now); }
    } else if let Some(t) = time {
        at = soonest(t, part, today, now).unwrap_or(today + DAY + later(t, part));
    } else {
        at = today + hour_of(part)?;
        if at <= now { at += DAY; }
    }
    r.done(text, at, repeat, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::when::stamp;

    // Wednesday the 10th of March 2027
    fn at(s: &str) -> Option<(String, Option<Repeat>, String)> { read(s, (day_of(2027, 3, 10)) * DAY + 10 * 3600 + 20 * 60 + 30).map(|t| (stamp(t.at), t.repeat, t.rest)) }
    fn is(s: &str, when: &str, repeat: Option<Repeat>, rest: &str) { assert_eq!(at(s), Some((when.into(), repeat, rest.into())), "{s}"); }

    #[test]
    fn times_people_type() {
        is("Call Sam tomorrow at 5", "2027-03-11T17:00:00", None, "Call Sam");
        is("Pay rent in 2 hours", "2027-03-10T12:20:00", None, "Pay rent");
        is("water the plants every Friday", "2027-03-12T09:00:00", Some(Repeat::Weekly), "water the plants");
        is("remind me to stretch every day at 9:15", "2027-03-11T09:15:00", Some(Repeat::Daily), "stretch");
        is("اتصل بأحمد بكرا الساعة 5", "2027-03-11T17:00:00", None, "اتصل بأحمد");
        is("Boat papers 5 May", "2027-05-05T09:00:00", None, "Boat papers");
    }

    #[test]
    fn words_that_are_no_time() { for s in ["Buy 3 apples", "John 3:16", "Finish this today", "slides for tomorrow", "", "at 5", "x in 99999999 weeks", "Room 12:45", "x on 30 Feb"] { assert_eq!(at(s), None, "{s}"); } }

    /// SKERRY_WHEN: a file with what the C# island makes of many sentences.
    #[test]
    fn the_same_as_the_other_island() {
        let Ok(file) = std::env::var("SKERRY_WHEN") else { return };
        let (mut good, mut bad) = (0, 0);
        for line in std::fs::read_to_string(file).unwrap().lines().skip(1) {
            let p: Vec<&str> = line.split('\t').collect();
            let n = |a: usize, b: usize| p[0][a..b].parse::<i64>().unwrap();
            let now = day_of(n(0, 4), n(5, 7), n(8, 10)) * DAY + n(11, 13) * 3600 + n(14, 16) * 60 + n(17, 19);
            let mine = read(p[1], now).map_or("-".into(), |t| format!("{}\t{}\t{}\t{}", stamp(t.at), t.repeat.map_or("-", |r| r.name()), t.rest, if t.past { "True" } else { "False" }));
            if mine == p[2..].join("\t") { good += 1; } else { bad += 1; if bad < 25 { println!("{line}\n    {mine}"); } }
        }
        println!("{good} the same, {bad} not");
        assert_eq!(bad, 0);
    }

    /// It reads again after every letter.
    #[test]
    fn long_words_do_not_hold_it_up() {
        for s in ["z".repeat(200), "in 5 ".repeat(40), "every ".repeat(33), " ".repeat(199) + "x", "كل يوم ".repeat(28), "1".repeat(200), "بعد ".repeat(50)] {
            read(&s, 0);
            let t = std::time::Instant::now();
            for _ in 0..10 { read(&s, 13_000_000_000); }
            let ms = t.elapsed().as_secs_f64() * 100.0;
            println!("{:.1} ms, the same, for {}", ms, s.chars().take(6).collect::<String>());
            assert!(ms < 40.0);
        }
    }
}
