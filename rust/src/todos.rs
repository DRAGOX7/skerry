//! To-dos and their reminders, without any drawing. A reminder is only let go once you answered it, so nothing is lost when the
//! PC sleeps or an alarm rings over it. Times are seconds on the clock of this place since 1601.

use crate::clocks::{Again, Notice};
use crate::repeat::{latest, next, Repeat, DAY};
use crate::when::{day_text, say, when_text};

pub const LONGEST: usize = 200;
/// Seconds at the PC before the notice makes way for the bell beside the island.
const STAYS: f64 = 45.0;
/// Later than this and the notice says from when it is.
const ON_TIME: i64 = 600;
/// A click counts from here on: the notice can appear under a pointer that is already clicking.
const ARMED: f64 = 0.5;

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Todo {
    pub text: String,
    pub done: bool,
    pub at: Option<i64>,
    pub repeat: Option<Repeat>,
    /// You asked to be told later. `at` keeps the real time, so a repeating one stays on its hour.
    pub later: Option<i64>,
    /// The notice for it has been shown.
    pub told: bool,
    id: u32,
}

impl Todo {
    pub fn due(&self) -> Option<i64> { self.later.or(self.at) }
    pub fn late(&self, now: i64) -> bool { self.told || self.due().is_some_and(|d| d <= now) }
    fn remind(&mut self, at: Option<i64>, repeat: Option<Repeat>) { (self.at, self.repeat, self.later, self.told) = (at, repeat.filter(|_| at.is_some()), None, false); }
}

#[derive(PartialEq, Debug)]
pub enum News { None, Changed, Tell { chime: bool }, Left }

#[derive(Default)]
pub struct Todos {
    pub list: Vec<Todo>,
    pub notice: Option<Notice>,
    /// Which one the notice is about, for how long it still stays, and how long it has been there.
    about: Option<u32>,
    left: f64,
    there: f64,
    /// Notices that closed without an answer, until you look at your to-dos.
    pub unseen: Vec<u32>,
    last: u32,
}

/// Minutes in words, for the button.
fn after(minutes: i64) -> String { if minutes < 60 { format!("In {minutes} min") } else { "In 1 hour".into() } }

impl Todos {
    /// New ones go above the finished ones, at the end of what is still open.
    pub fn add(&mut self, text: String, at: Option<i64>, repeat: Option<Repeat>) {
        self.last += 1;
        let i = self.list.iter().position(|t| t.done).unwrap_or(self.list.len());
        self.list.insert(i, Todo { text, at, repeat, id: self.last, ..Default::default() });
    }

    fn seen(&mut self, id: u32) { self.unseen.retain(|u| *u != id); }
    pub fn remove(&mut self, i: usize) { let t = self.list.remove(i); self.seen(t.id); }
    pub fn clear_done(&mut self) { self.list.retain(|t| !t.done); let there: Vec<u32> = self.list.iter().map(|t| t.id).collect(); self.unseen.retain(|u| there.contains(u)); }

    pub fn set(&mut self, i: usize, at: Option<i64>, repeat: Option<Repeat>, now: i64) {
        let at = at.map(|a| match repeat { Some(r) if a <= now || r == Repeat::Weekdays => next(a, r, if a <= now { now } else { a - 60 }), _ => a });
        self.list[i].remind(at, repeat);
        self.seen(self.list[i].id);
    }

    /// Ticks it off, or puts it back. A repeating one stays and waits for its next time: that is returned.
    pub fn finish(&mut self, i: usize, now: i64) -> Option<i64> {
        let t = &mut self.list[i];
        let id = t.id;
        let mut coming = None;
        if let (Some(at), Some(r), false) = (t.at, t.repeat, t.done) {
            // Ticked before its time: skip that one. Postponed past its time: the next one still counts.
            coming = Some(next(at, r, if at > now && t.later.is_none() { at } else { now }));
            t.remind(coming, Some(r));
        } else {
            t.done = !t.done;
            if !t.done && t.due().is_some_and(|d| d <= now) { t.told = true; } // back on the list, but its moment has gone
            t.later = None;
            self.list.sort_by_key(|t| t.done);
        }
        self.seen(id);
        coming
    }

    /// Tells you at this time instead. A repeating one keeps its own hour for the next round.
    pub fn postpone(&mut self, i: usize, at: i64) {
        let at = at - at.rem_euclid(60);
        let t = &mut self.list[i];
        if t.repeat.is_none() { t.at.get_or_insert(at); }
        (t.later, t.told) = (Some(at), false);
        let id = t.id;
        self.seen(id);
    }

    fn about(&self) -> Option<usize> { self.list.iter().position(|t| Some(t.id) == self.about) }
    fn close(&mut self) { (self.notice, self.about) = (None, None); }

    /// Something louder takes the notice's place: an unanswered one comes back afterwards.
    pub fn make_way(&mut self) { self.close(); }

    /// Done, later or left on the list. False when it was too soon.
    pub fn answer(&mut self, how: Answer, now: i64, minutes: i64) -> bool {
        if self.there < ARMED { return false; }
        let about = self.about();
        self.close();
        let Some(i) = about else { return true };
        match how {
            Answer::Done => { self.finish(i, now); }
            Answer::Later => self.postpone(i, now + minutes * 60),
            Answer::Leave => {
                let t = &mut self.list[i];
                match (t.at, t.repeat) { (Some(at), Some(r)) => t.remind(Some(next(at, r, now)), Some(r)), _ => t.told = true }
                let id = t.id;
                self.seen(id);
            }
        }
        true
    }

    /// `reads`: the pointer is on it or you are away, so it waits. `busy`: you type. `ringing`: something else is told. `looks`: you see the list.
    pub fn tick(&mut self, now: i64, passed: f64, reads: bool, busy: bool, ringing: bool, looks: bool, minutes: i64) -> News {
        let mut news = News::None;
        for t in &mut self.list {
            // Only the latest round of a repeating one matters: a week away does not give seven notices.
            if let (Some(at), Some(r), false) = (t.at, t.repeat, t.done || Some(t.id) == self.about) {
                if at > now { continue; }
                let l = latest(at, r, now);
                if l != at { t.remind(Some(l), Some(r)); let id = t.id; self.unseen.retain(|u| *u != id); news = News::Changed; }
            }
        }
        if self.notice.is_some() {
            self.there += passed;
            if self.about.is_none() || reads { return news; }
            self.left -= passed;
            if self.left > 0.0 { return news; }
            if let Some(i) = self.about() { self.list[i].told = true; if !looks { self.unseen.push(self.list[i].id); } }
            self.close();
            return News::Left;
        }
        if ringing { return news; }
        let mut due: Vec<(i64, usize)> = self.list.iter().enumerate().filter(|(_, t)| !t.done && !t.told).filter_map(|(i, t)| t.due().filter(|d| *d <= now).map(|d| (d, i))).collect();
        due.sort();
        let Some(&(first, i)) = due.first() else { return news };
        // not over the word you are typing, unless that takes long
        if busy && now - first < 120 { return news; }
        let missed: Vec<usize> = due.iter().filter(|d| now - d.0 > ON_TIME).map(|d| d.1).collect();
        self.there = 0.0;
        let tell = |caption, title, again| Notice { caption, title, sign: "\u{EA8F}", rest: false, again: Some(again), rings: false };
        if missed.len() > 1 {
            // several came up while the PC was off: one notice, not one after the other
            for i in &missed { self.list[*i].told = true; self.unseen.push(self.list[*i].id); }
            self.notice = Some(tell("WHILE YOU WERE AWAY".into(), format!("{} reminders came up", missed.len()), Again::Show));
            return News::Tell { chime: false };
        }
        let late = now - first > ON_TIME;
        let mut caption = if late { format!("REMINDER FROM {}", if first.div_euclid(DAY) == now.div_euclid(DAY) { say(first.div_euclid(60), true) } else { when_text(first, now).to_uppercase() }) } else { "REMINDER".into() };
        if due.len() > 1 { caption += &format!(", {} MORE AFTER THIS", due.len() - 1); }
        self.notice = Some(tell(caption, self.list[i].text.clone(), Again::Later(after(minutes))));
        (self.about, self.left) = (Some(self.list[i].id), STAYS);
        News::Tell { chime: !late }
    }

    /// Seconds until something has to be looked at.
    pub fn next(&self, now: i64) -> Option<i64> {
        self.list.iter().filter(|t| !t.done && !t.told).filter_map(|t| t.due()).map(|d| (d - now).max(0)).min()
    }

    /// The next one in the coming hours: when, and in words.
    pub fn coming(&self, now: i64, hours: i64) -> Option<(i64, String)> {
        let (d, t) = self.list.iter().filter(|t| !t.done && !t.told).filter_map(|t| t.due().map(|d| (d, t))).filter(|(d, _)| *d > now && d - now < hours * 3600).min_by_key(|a| a.0)?;
        let day = if d.div_euclid(DAY) == now.div_euclid(DAY) { String::new() } else { day_text(d, now) + " " };
        Some((d, format!("{}  {day}{}", t.text, say(d.div_euclid(60), true))))
    }

    pub fn save(&self) -> String {
        let n = |v: Option<i64>| v.map_or("-".into(), |v| v.to_string());
        self.list.iter().map(|t| format!("todo\t{}\t{}\t{}\t{}\t{}\t{}\n", t.done as u8, t.told as u8, n(t.at), n(t.later), t.repeat.map_or("-", |r| r.name()), t.text.replace(['\t', '\n', '\r'], " "))).collect()
    }

    /// Lines that make no sense are left out.
    pub fn load(text: &str) -> Self {
        let mut all = Self::default();
        for line in text.lines() {
            let p: Vec<&str> = line.splitn(7, '\t').collect();
            let ["todo", done, told, at, later, repeat, words] = p[..] else { continue };
            if words.trim().is_empty() { continue; }
            let n = |v: &str| v.parse::<i64>().ok().filter(|v| (0..300_000_000_000).contains(v));
            all.last += 1;
            let at = n(at);
            all.list.push(Todo { text: words.chars().take(LONGEST).collect(), done: done == "1", told: told == "1", at, later: n(later).filter(|_| at.is_some()), repeat: Repeat::known(repeat).filter(|_| at.is_some()), id: all.last });
        }
        all.list.sort_by_key(|t| t.done);
        all
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Answer { Done, Later, Leave }

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 155_000 * DAY + 12 * 3600;
    fn one(at: i64, r: Option<Repeat>) -> Todos { let mut t = Todos::default(); t.add("Call Sam".into(), Some(at), r); t }
    fn tick(t: &mut Todos, now: i64, passed: f64) -> News { t.tick(now, passed, false, false, false, false, 10) }

    #[test]
    fn a_reminder_is_told_and_answered() {
        let mut t = one(NOW, None);
        assert_eq!(tick(&mut t, NOW - 1, 1.0), News::None);
        assert_eq!(tick(&mut t, NOW, 1.0), News::Tell { chime: true });
        assert_eq!(t.notice.as_ref().unwrap().caption, "REMINDER");
        assert!(!t.answer(Answer::Done, NOW, 10)); // under a pointer that was already clicking
        tick(&mut t, NOW + 1, 1.0);
        assert!(t.answer(Answer::Later, NOW + 1, 10));
        assert_eq!((t.list[0].due(), t.list[0].at), (Some(NOW + 600), Some(NOW)));
        assert_eq!(tick(&mut t, NOW + 600, 1.0), News::Tell { chime: true });
        tick(&mut t, NOW + 601, 1.0);
        assert!(t.answer(Answer::Done, NOW + 601, 10) && t.list[0].done);
        assert_eq!(tick(&mut t, NOW + 900, 1.0), News::None);
    }

    #[test]
    fn without_an_answer_it_becomes_the_bell() {
        let mut t = one(NOW, None);
        tick(&mut t, NOW, 1.0);
        for _ in 0..100 { t.tick(NOW + 5, 1.0, true, false, false, false, 10); } // you are away
        assert!(t.notice.is_some());
        let n = (0..60).position(|_| tick(&mut t, NOW + 9, 1.0) == News::Left).unwrap();
        assert_eq!((n, t.unseen.len(), t.list[0].told), (44, 1, true));
        t.finish(0, NOW + 99);
        assert!(t.unseen.is_empty());
    }

    #[test]
    fn something_louder_only_delays_it() {
        let mut t = one(NOW, None);
        tick(&mut t, NOW, 1.0);
        t.make_way();
        assert_eq!(t.tick(NOW + 5, 1.0, false, false, true, false, 10), News::None);
        assert_eq!(tick(&mut t, NOW + 9, 1.0), News::Tell { chime: true });
        t.make_way();
        assert_eq!(t.tick(NOW + 20, 1.0, false, true, false, false, 10), News::None); // typing
        assert_eq!(t.tick(NOW + 121, 1.0, false, true, false, false, 10), News::Tell { chime: true });
    }

    #[test]
    fn many_missed_ones_are_one_notice() {
        let mut t = one(NOW - 9000, None);
        t.add("b".into(), Some(NOW - 8000), None);
        t.add("c".into(), Some(NOW + 8000), None);
        assert_eq!(tick(&mut t, NOW, 1.0), News::Tell { chime: false });
        assert_eq!((t.notice.as_ref().unwrap().title.as_str(), t.unseen.len()), ("2 reminders came up", 2));
        let mut t = one(NOW - 9000, None);
        assert_eq!(tick(&mut t, NOW, 1.0), News::Tell { chime: false });
        assert!(t.notice.unwrap().caption.starts_with("REMINDER FROM "));
    }

    #[test]
    fn repeating_ones_move_on() {
        let mut t = one(NOW, Some(Repeat::Daily));
        assert_eq!(t.finish(0, NOW - 60), Some(NOW + DAY)); // before its time: that one is skipped
        assert_eq!(t.finish(0, NOW + 5 * DAY + 60), Some(NOW + 6 * DAY));
        t.postpone(0, NOW + 6 * DAY + 125);
        assert_eq!((t.list[0].at, t.list[0].due()), (Some(NOW + 6 * DAY), Some(NOW + 6 * DAY + 120)));
        assert_eq!(tick(&mut t, NOW + 9 * DAY + 5, 1.0), News::Tell { chime: true });
        tick(&mut t, NOW + 9 * DAY + 6, 1.0);
        t.answer(Answer::Leave, NOW + 9 * DAY + 6, 10);
        assert_eq!((t.list[0].at, t.list[0].done), (Some(NOW + 10 * DAY), false));
    }

    #[test]
    fn finished_ones_sink_and_new_ones_come_before_them() {
        let mut t = Todos::default();
        for n in ["a", "b", "c"] { t.add(n.into(), None, None); }
        t.finish(0, NOW);
        t.add("d".into(), None, None);
        assert_eq!(t.list.iter().map(|t| t.text.as_str()).collect::<String>(), "bcda");
        t.clear_done();
        assert_eq!(t.list.len(), 3);
    }

    #[test]
    fn what_is_saved_comes_back() {
        let mut t = one(NOW, Some(Repeat::Weekly));
        t.add("x\ty\nz".into(), None, None);
        t.postpone(0, NOW + 3600);
        t.finish(1, NOW);
        let u = Todos::load(&t.save());
        assert_eq!((u.list[0].clone(), u.list[1].text.as_str(), u.list[1].done), (t.list[0].clone(), "x y z", true));
        assert_eq!(Todos::load("todo\t1\nnonsense\ntodo\t0\t0\t-5\tx\tday\tWords\n\0\ntodo\t0\t0\t-\t-\t-\t \n").list.len(), 1);
    }

    #[test]
    fn the_next_one_in_words() {
        let t = one(NOW + 3600, None);
        assert!(t.coming(NOW, 18).unwrap().1.starts_with("Call Sam  ") && t.coming(NOW + 3600, 18).is_none() && t.coming(NOW - 20 * 3600, 18).is_none());
        assert_eq!(t.next(NOW), Some(3600));
    }
}
