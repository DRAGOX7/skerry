//! Timers, focus sessions, the stopwatch and the alarm, without any drawing. Times are seconds: `now` since 1970 in UTC,
//! `here` on the clock of this place (so an alarm at 7:00 stays at 7:00 when the time zone changes).

use crate::length;

pub const MOST: usize = 6;
pub const ROUNDS: u32 = 4;
/// A timer that ended longer ago than this does not ring any more: the PC was off.
const ON_TIME: f64 = 600.0;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Kind { #[default] Timer, Focus, Stopwatch, Alarm }

#[derive(Clone, PartialEq, Debug)]
pub struct Countdown { pub name: Option<String>, pub length: f64, pub ends: Option<f64>, pub left: f64 }

impl Countdown {
    pub fn remaining(&self, now: f64) -> f64 { self.ends.map_or(self.left, |e| e - now).max(0.0) }
    /// How much is left, 1 to 0.
    pub fn share(&self, now: f64) -> f64 { (self.remaining(now) / self.length).clamp(0.0, 1.0) }
    pub fn label(&self) -> String { self.name.clone().unwrap_or_else(|| length::text(self.length)) }
    pub fn start(&mut self, now: f64) { if self.ends.is_none() { self.ends = Some(now + self.left); } }
    pub fn pause(&mut self, now: f64) { if self.ends.is_some() { self.left = self.remaining(now); self.ends = None; } }
}

/// Counts up. Focus and the stopwatch have one each.
#[derive(Clone, Default)]
pub struct Watch { since: Option<f64>, had: f64 }

impl Watch {
    pub fn elapsed(&self, now: f64) -> f64 { self.had + self.since.map_or(0.0, |s| (now - s).max(0.0)) }
    pub fn runs(&self) -> bool { self.since.is_some() }
    pub fn active(&self) -> bool { self.since.is_some() || self.had > 0.0 }
    fn start(&mut self, now: f64) { self.since.get_or_insert(now); }
    fn pause(&mut self, now: f64) { self.had = self.elapsed(now); self.since = None; }
    fn reset(&mut self) { *self = Self::default(); }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Again {
    Timer(f64, Option<String>),
    Phase,
    /// A reminder: tell me later, with the words on that button.
    Later(String),
    /// Opens the list.
    Show,
    /// The battery, this full: opens the energy saver.
    Saver(f64),
}

/// Something ended: what the island says about it until you answer.
#[derive(Clone, PartialEq, Debug)]
pub struct Notice { pub caption: String, pub title: String, pub sign: &'static str, pub rest: bool, pub again: Option<Again>, pub rings: bool }

impl Notice {
    /// How wide the island is for it.
    pub fn wide(&self) -> f64 { if matches!(self.again, Some(Again::Later(_))) { 500.0 } else { 400.0 } }
}

pub struct Clocks {
    pub kind: Kind,
    /// The length on the big clock while no timer is set.
    pub length: f64,
    pub timers: Vec<Countdown>,
    pub stopwatch: Watch,
    pub focus: Watch,
    pub focus_minutes: f64,
    pub break_minutes: f64,
    pub on_break: bool,
    /// Focus sessions finished since the last long break.
    pub round: u32,
    /// The day, and how many were finished on it.
    done: (i64, u32),
    /// Minutes after midnight.
    pub alarm: i64,
    pub alarm_at: Option<f64>,
    pub notice: Option<Notice>,
    notice_at: f64,
    /// They ended and you have not dismissed them yet.
    ended: Vec<Countdown>,
    about_ended: bool,
}

/// How a time of day is written here: minutes after midnight, and the day when it was not today.
pub type Say<'a> = &'a dyn Fn(i64, bool) -> String;

impl Default for Clocks {
    fn default() -> Self {
        Self { kind: Kind::Timer, length: 300.0, timers: vec![], stopwatch: Watch::default(), focus: Watch::default(), focus_minutes: 25.0, break_minutes: 5.0, on_break: false, round: 0,
            done: (0, 0), alarm: 420, alarm_at: None, notice: None, notice_at: 0.0, ended: vec![], about_ended: false }
    }
}

impl Clocks {
    pub fn full(&self) -> bool { self.timers.len() >= MOST }

    pub fn add(&mut self, length: f64, name: Option<String>, now: f64) -> Result<(), String> {
        if length > length::LONGEST { return Err("A timer can be up to 24 hours".into()); }
        if self.full() { return Err(format!("{MOST} timers is the most")); }
        self.timers.push(Countdown { name, length, ends: Some(now + length), left: length });
        // the big clock goes up and down by whole minutes, so it only remembers those
        if length % 60.0 == 0.0 && (60.0..=10800.0).contains(&length) { self.length = length; }
        Ok(())
    }

    /// Running ones first, then by what is left.
    pub fn upcoming(&self, now: f64) -> Vec<&Countdown> {
        let mut all: Vec<_> = self.timers.iter().collect();
        all.sort_by(|a, b| (a.ends.is_none(), a.remaining(now)).partial_cmp(&(b.ends.is_none(), b.remaining(now))).unwrap());
        all
    }

    fn watch(&mut self) -> &mut Watch { if self.kind == Kind::Focus { &mut self.focus } else { &mut self.stopwatch } }

    // What is picked on the page. For Timer this means all of them together.
    pub fn runs(&self) -> bool { match self.kind { Kind::Timer => self.timers.iter().any(|t| t.ends.is_some()), Kind::Focus => self.focus.runs(), Kind::Stopwatch => self.stopwatch.runs(), Kind::Alarm => self.alarm_at.is_some() } }
    pub fn active(&self) -> bool { match self.kind { Kind::Timer => !self.timers.is_empty(), Kind::Focus => self.focus.active(), Kind::Stopwatch => self.stopwatch.active(), Kind::Alarm => self.alarm_at.is_some() } }
    pub fn can_reset(&self) -> bool { self.active() || self.kind == Kind::Focus && (self.on_break || self.round > 0) }
    pub fn can_adjust(&self) -> bool { match self.kind { Kind::Stopwatch => false, Kind::Focus => !self.active() && !self.on_break, _ => !self.active() } }

    /// The large button, once there is something to start or stop.
    pub fn toggle(&mut self, now: f64, here: f64) {
        match self.kind {
            Kind::Alarm => self.alarm_at = if self.alarm_at.is_some() { None } else {
                let at = (here / 86400.0).floor() * 86400.0 + self.alarm as f64 * 60.0;
                Some(if at <= here { at + 86400.0 } else { at })
            },
            Kind::Timer => { let run = !self.runs(); for t in &mut self.timers { if run { t.start(now) } else { t.pause(now) } } }
            _ => { let w = self.watch(); if w.runs() { w.pause(now) } else { w.start(now) } }
        }
    }

    pub fn reset(&mut self) {
        match self.kind {
            Kind::Alarm => self.alarm_at = None,
            Kind::Timer => self.timers.clear(),
            Kind::Stopwatch => self.stopwatch.reset(),
            // back to the start of a session; a second press also forgets the rounds
            Kind::Focus => {
                if !self.focus.active() && !self.on_break || self.long_break() { self.round = 0; }
                self.focus.reset();
                self.on_break = false;
            }
        }
    }

    /// Plus and minus.
    pub fn adjust(&mut self, by: f64, seconds: bool) {
        if !self.can_adjust() { return; }
        match self.kind {
            Kind::Alarm => self.alarm = (self.alarm + 5 * by as i64).rem_euclid(1440),
            Kind::Focus => self.focus_minutes = (self.focus_minutes + 5.0 * by).clamp(5.0, 120.0),
            _ => { let to = self.length + by * if seconds { 5.0 } else { 60.0 }; if to >= 5.0 { self.length = to.min(10800.0); } }
        }
    }

    pub fn long_break(&self) -> bool { self.on_break && self.round >= ROUNDS }
    fn phase(&self) -> f64 { 60.0 * if self.on_break { self.break_minutes * if self.long_break() { 3.0 } else { 1.0 } } else { self.focus_minutes } }
    pub fn focus_left(&self, now: f64) -> f64 { (self.phase() - self.focus.elapsed(now)).max(0.0) }
    /// How much of the session is left, 1 to 0.
    pub fn focus_share(&self, now: f64) -> f64 { (self.focus_left(now) / self.phase()).clamp(0.0, 1.0) }
    pub fn done_today(&self, here: f64) -> u32 { if self.done.0 == (here / 86400.0) as i64 { self.done.1 } else { 0 } }

    /// What the closed island shows: something moving before something paused, and timers first. None: nothing goes on.
    pub fn compact(&self) -> Option<Kind> {
        let runs = [(self.timers.iter().any(|t| t.ends.is_some()), Kind::Timer), (self.focus.runs(), Kind::Focus), (self.stopwatch.runs(), Kind::Stopwatch)];
        let there = [(!self.timers.is_empty(), Kind::Timer), (self.focus.active(), Kind::Focus), (self.stopwatch.active(), Kind::Stopwatch)];
        runs.into_iter().chain(there).find(|k| k.0).map(|k| k.1)
    }

    /// Something is due at some moment, so somebody has to keep looking.
    pub fn next_end(&self, now: f64, here: f64) -> Option<f64> {
        let timers = self.timers.iter().filter(|t| t.ends.is_some()).map(|t| t.remaining(now));
        let focus = self.focus.runs().then(|| self.focus_left(now));
        timers.chain(focus).chain(self.alarm_at.map(|a| (a - here).max(0.0))).min_by(f64::total_cmp)
    }

    /// When what is counted next reads differently.
    pub fn next_change(&self, now: f64) -> Option<f64> {
        let timers = self.timers.iter().filter(|t| t.ends.is_some()).map(|t| t.remaining(now).fract());
        let focus = self.focus.runs().then(|| self.focus_left(now).fract());
        let watch = self.stopwatch.runs().then(|| 1.0 - self.stopwatch.elapsed(now).fract());
        timers.chain(focus).chain(watch).min_by(f64::total_cmp)
    }

    fn tell(&mut self, notice: Notice, now: f64) { (self.notice, self.notice_at, self.about_ended) = (Some(notice), now, false); }

    /// Whatever has ended by now. True when there is a new notice, or something to save.
    pub fn tick(&mut self, now: f64, here: f64, say: Say) -> bool {
        let mut news = false;
        if self.focus.runs() && self.focus_left(now) <= 0.0 {
            self.focus.reset();
            if self.on_break { if self.long_break() { self.round = 0; } self.on_break = false; } else {
                self.round += 1;
                self.on_break = true;
                self.done = ((here / 86400.0) as i64, self.done_today(here) + 1);
            }
            let (rest, minutes) = (self.on_break, self.phase() / 60.0);
            let title = if self.long_break() { format!("Take a long break, {minutes} min") } else if rest { format!("Take {minutes} minutes") } else { "Ready to focus?".into() };
            self.tell(Notice { caption: if rest { "FOCUS DONE" } else { "BREAK OVER" }.into(), title, sign: if rest { "\u{E708}" } else { "\u{E768}" }, rest, again: Some(Again::Phase), rings: true }, now);
            news = true;
        }
        if self.alarm_at.is_some_and(|a| here >= a) {
            self.alarm_at = None;
            self.tell(Notice { caption: "ALARM".into(), title: say((here / 60.0) as i64 % 1440, true), sign: "\u{EA8F}", rest: false, again: None, rings: true }, now);
            news = true;
        }

        let mut done: Vec<_> = self.timers.iter().filter(|t| t.ends.is_some_and(|e| e <= now)).cloned().collect();
        self.timers.retain(|t| t.ends.is_none_or(|e| e > now));
        done.sort_by(|a, b| a.ends.partial_cmp(&b.ends).unwrap());
        let more = !done.is_empty();
        self.ended.append(&mut done);
        if self.ended.is_empty() { return news; }
        let fresh = self.ended.iter().any(|t| now - t.ends.unwrap() < ON_TIME);
        if let Some(n) = &self.notice {
            // An alarm that is ringing goes first. So does any notice when these ended long ago.
            if self.about_ended { if !more { return news; } } else if n.rings || !fresh { return news || more; }
        }
        let notice = self.about(now, here, fresh, say);
        self.tell(notice, now);
        self.about_ended = true;
        true
    }

    fn about(&self, now: f64, here: f64, rings: bool, say: Say) -> Notice {
        let short = |t: &Countdown, most: usize| { let l = t.label(); if l.chars().count() <= most { l } else { format!("{}…", l.chars().take(most - 1).collect::<String>().trim_end()) } };
        let late = self.ended.iter().all(|t| now - t.ends.unwrap() > 60.0);
        let (caption, title) = match &self.ended[..] {
            [one] => {
                let at = one.ends.unwrap() - now + here;
                let length = one.name.is_none().then(|| length::text(one.length).to_uppercase() + " TIMER");
                let caption = if late { format!("{} ENDED AT {}", length.unwrap_or("TIMER".into()), say(at as i64 / 60 , (at / 86400.0) as i64 == (here / 86400.0) as i64)) } else { length.unwrap_or("TIME'S UP".into()) };
                (caption, one.name.clone().unwrap_or("Time's up".into()))
            }
            all => (if late { "THESE TIMERS HAVE ENDED" } else { "TIME'S UP" }.into(),
                if all.len() == 2 { short(&all[0], 15) + ", " + &short(&all[1], 15) } else { format!("{} and {} more", short(&all[0], 18), all.len() - 1) }),
        };
        Notice { caption, title, sign: "\u{E916}", rest: false, again: if let [one] = &self.ended[..] { Some(Again::Timer(one.length, one.name.clone())) } else { None }, rings }
    }

    /// You answered the notice. `again`: with its other button. False: too soon after another timer joined it, that click was not about the new one.
    pub fn answer(&mut self, again: bool, now: f64) -> bool {
        if self.about_ended && self.ended.len() > 1 && now - self.notice_at < 0.5 { return false; }
        let Some(n) = self.notice.take() else { return false };
        if self.about_ended { self.ended.clear(); self.about_ended = false; } // timers an alarm rang over are still waiting
        match n.again.filter(|_| again) {
            Some(Again::Timer(length, name)) => { let _ = self.add(length, name, now); }
            Some(Again::Phase) => { self.focus.reset(); self.focus.start(now); }
            _ => {}
        }
        true
    }

    /// Kept in a file, so that timers go on counting while the island is closed.
    pub fn save(&self) -> String {
        let mut s = format!("focus\t{}\t{}\ndone\t{}\t{}\nalarm\t{}\t{}\n", self.focus_minutes, self.break_minutes, self.done.0, self.done.1, self.alarm, self.alarm_at.map_or("-".into(), |a| a.to_string()));
        // one that ended and was not dismissed is told again
        for t in self.ended.iter().chain(&self.timers) { s += &format!("timer\t{}\t{}\t{}\t{}\n", t.length, t.ends.map_or("-".into(), |e| e.to_string()), t.left, t.name.as_deref().unwrap_or("").replace(['\t', '\n'], " ")); }
        s
    }

    pub fn load(text: &str, here: f64, say: Say) -> Self {
        let mut c = Self::default();
        for line in text.lines() {
            let p: Vec<&str> = line.split('\t').collect();
            let n = |i: usize| p.get(i).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
            match p[0] {
                "focus" => { c.focus_minutes = n(1).unwrap_or(25.0).clamp(5.0, 120.0); c.break_minutes = n(2).unwrap_or(5.0).clamp(1.0, 60.0); }
                "done" => c.done = (n(1).unwrap_or(0.0) as i64, n(2).unwrap_or(0.0) as u32),
                "alarm" => { c.alarm = (n(1).unwrap_or(420.0) as i64).rem_euclid(1440); c.alarm_at = n(2); }
                "timer" if c.timers.len() < MOST => if let Some(length) = n(1).filter(|l| *l > 0.0 && *l <= length::LONGEST) {
                    let (ends, left) = (n(2), n(3).unwrap_or(0.0));
                    if ends.is_some() || left > 0.0 { c.timers.push(Countdown { name: p.get(4).filter(|s| !s.is_empty()).map(|s| s.to_string()), length, ends, left }); }
                },
                _ => {}
            }
        }
        // it came and went while the island was closed: say so quietly instead of ringing hours late
        if let Some(at) = c.alarm_at.filter(|a| here - a > ON_TIME) {
            c.alarm_at = None;
            c.notice = Some(Notice { caption: "MISSED ALARM".into(), title: say(at as i64 / 60, (at / 86400.0) as i64 == (here / 86400.0) as i64), sign: "\u{EA8F}", rest: false, again: None, rings: false });
        }
        c
    }
}

/// Counting down rounds up, so that it ends on 0:00.
pub fn down(t: f64) -> String { up((t - 0.001).ceil()) }

pub fn up(t: f64) -> String {
    let s = t.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: f64 = 86400.0 * 1000.0 + 12.0 * 3600.0; // noon
    fn say(m: i64, today: bool) -> String { format!("{}{}:{:02}", if today { "" } else { "day " }, m / 60 % 24, m % 60) }

    #[test]
    fn a_timer_ends_once_and_can_go_again() {
        let mut c = Clocks::default();
        c.add(300.0, Some("Tea".into()), 1000.0).unwrap();
        assert_eq!((down(c.timers[0].remaining(1000.0)), c.compact(), c.tick(1299.9, HERE, &say)), ("5:00".into(), Some(Kind::Timer), false));
        assert!(c.tick(1300.0, HERE, &say) && c.timers.is_empty() && !c.tick(1300.2, HERE, &say));
        let n = c.notice.clone().unwrap();
        assert_eq!((n.caption.as_str(), n.title.as_str(), n.rings), ("TIME'S UP", "Tea", true));
        assert!(c.answer(true, 1301.0) && c.notice.is_none());
        assert_eq!((c.timers.len(), c.timers[0].remaining(1301.0), c.timers[0].name.as_deref()), (1, 300.0, Some("Tea")));
    }

    #[test]
    fn several_timers_share_a_notice() {
        let mut c = Clocks::default();
        for (l, n) in [(60.0, None), (61.0, Some("Egg")), (62.0, None)] { c.add(l, n.map(String::from), 0.0).unwrap(); }
        assert!(c.tick(60.0, HERE, &say));
        assert_eq!(c.notice.as_ref().unwrap().caption, "1 MIN TIMER");
        assert!(c.tick(61.0, HERE, &say));
        assert_eq!((c.notice.clone().unwrap().title, c.answer(false, 61.2)), ("1 min, Egg".into(), false)); // that click was about the first
        assert!(c.tick(62.0, HERE, &say));
        assert_eq!((c.notice.clone().unwrap().title, c.answer(false, 63.0), c.tick(64.0, HERE, &say)), ("1 min and 2 more".into(), true, false));
    }

    #[test]
    fn six_is_the_most_and_a_day_the_longest() {
        let mut c = Clocks::default();
        assert!(c.add(90000.0, None, 0.0).is_err());
        for _ in 0..6 { c.add(90.0, None, 0.0).unwrap(); }
        assert!(c.add(60.0, None, 0.0).is_err() && c.length == 300.0);
    }

    #[test]
    fn pausing_keeps_what_is_left() {
        let mut c = Clocks::default();
        c.add(100.0, None, 0.0).unwrap();
        c.add(50.0, None, 0.0).unwrap();
        assert_eq!(c.upcoming(10.0)[0].length, 50.0);
        c.timers[1].pause(10.0);
        assert_eq!((c.upcoming(10.0)[0].length, c.timers[1].remaining(500.0)), (100.0, 40.0));
        c.toggle(20.0, HERE); // one still ran: all pause
        assert!(!c.runs() && c.next_end(20.0, HERE).is_none());
        c.toggle(30.0, HERE);
        assert_eq!((c.timers[0].remaining(30.0), c.next_end(30.0, HERE)), (80.0, Some(40.0)));
    }

    #[test]
    fn focus_goes_round_to_a_long_break() {
        let mut c = Clocks { kind: Kind::Focus, ..Default::default() };
        let mut t = 0.0;
        c.toggle(t, HERE);
        for round in 1..=4 {
            t += 1500.0;
            assert!(c.tick(t, HERE, &say) && c.on_break && c.round == round && c.done_today(HERE) == round);
            assert_eq!(c.notice.as_ref().unwrap().title, if round == 4 { "Take a long break, 15 min" } else { "Take 5 minutes" });
            c.answer(true, t);
            t += c.phase();
            assert!(c.tick(t, HERE, &say) && !c.on_break);
            c.answer(true, t);
        }
        assert_eq!((c.round, c.done_today(HERE + 86400.0)), (0, 0));
    }

    #[test]
    fn the_alarm_rings_at_its_time_or_tells_it_was_missed() {
        let mut c = Clocks { kind: Kind::Alarm, ..Default::default() };
        c.toggle(0.0, HERE);
        assert_eq!(c.alarm_at, Some(HERE + 19.0 * 3600.0)); // seven is over: tomorrow
        let kept = c.save();
        assert!(c.tick(0.0, HERE + 19.0 * 3600.0, &say) && c.alarm_at.is_none());
        assert_eq!(c.notice.as_ref().map(|n| (n.caption.as_str(), n.title.as_str())), Some(("ALARM", "7:00")));
        let late = Clocks::load(&kept, HERE + 86400.0, &say);
        assert_eq!(late.notice.map(|n| (n.caption, n.title, n.rings)), Some(("MISSED ALARM".into(), "7:00".into(), false)));
    }

    #[test]
    fn what_is_saved_comes_back() {
        let mut c = Clocks::default();
        c.add(300.0, Some("Tea\tpot".into()), 1000.0).unwrap();
        c.add(60.0, None, 1000.0).unwrap();
        c.timers[1].pause(1010.0);
        c.focus_minutes = 45.0;
        let mut d = Clocks::load(&c.save(), HERE, &say);
        c.timers[0].name = Some("Tea pot".into());
        assert_eq!((&d.timers, d.focus_minutes), (&c.timers, 45.0));
        // it ended while the island was closed, long ago: told, without ringing
        assert!(d.tick(1300.0 + 7200.0, HERE, &say));
        let n = d.notice.unwrap();
        assert_eq!((n.caption.as_str(), n.rings), ("TIMER ENDED AT 10:00", false));
        assert_eq!(Clocks::load("timer\tx\nnonsense\ntimer\t-5\t1\t1\talarm", HERE, &say).timers.len(), 0);
    }

    #[test]
    fn plus_and_minus_stay_in_bounds() {
        let mut c = Clocks::default();
        c.length = 60.0;
        c.adjust(-1.0, false);
        assert_eq!(c.length, 60.0);
        c.adjust(-1.0, true);
        assert_eq!(c.length, 55.0);
        c.kind = Kind::Alarm; c.alarm = 0; c.adjust(-1.0, false);
        assert_eq!(c.alarm, 1435);
    }
}
