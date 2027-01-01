//! The notes page: a note on the left, your to-dos on the right, and the page where you pick when to be reminded of one.
//! Places are in points from the page's top left, as the C# island lays them out.

use crate::colour::{Rgb, WHITE};
use crate::draw::{Box, Canvas};
use crate::field::{leftwards, Field};
use crate::page::{Page, Spot, GREY};
use crate::reader::{self, Timed};
use crate::repeat::{next, Repeat, DAY};
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::timers::{self, FIELD_FILL, FILL1, FILL2, GREEN, HOVER, ORANGE, PICKED, SMALL, TYPED};
use crate::when;

pub const NOTE: Box = Box::new(22.4, 46.4, 292.0, 164.0);
/// The words in it, as far as they can be seen.
/// The same above the button at its foot, which is there as soon as there is something to read.
pub fn paper(p: &Page) -> Box { if p.note.string().trim().is_empty() { PAPER } else { Box { h: 116.0, ..PAPER } } }
fn roll(f: &Fonts) -> Box { let w = f.width("Teleprompter", SMALL) + 22.4; Box::new(305.6 - w, 177.6, w, 24.0) }
pub const PAPER: Box = Box::new(37.2, 57.6, 266.4, 144.0);
pub const FIELD: Box = Box::new(326.4, 46.4, 292.0, 30.4);
const WORDS: Box = Box::new(339.2, 53.6, 250.4, 16.8);
/// Everything on the right.
pub const SIDE: Box = Box::new(322.0, 44.0, 300.0, 168.0);
const LIST: Box = Box::new(326.4, 84.8, 292.0, 125.6);
const ROW: f64 = 28.0;
const TERTIARY: Rgb = [0.388, 0.388, 0.4];
pub const WRITTEN: Style = Style { face: Text, size: 13.0, weight: 400, side: Left };
const TIME: Style = Style { face: Text, size: 11.0, weight: 600, side: Left };
const SIGN: Style = Style { face: Icons, size: 8.0, weight: 400, side: Middle };
const QUICK: [&str; 4] = ["10 min", "1 hour", "3 hours", "Tomorrow"];
const REPEATS: [(&str, Option<Repeat>); 4] = [("Once", None), ("Daily", Some(Repeat::Daily)), ("Weekdays", Some(Repeat::Weekdays)), ("Weekly", Some(Repeat::Weekly))];
/// The day, the hour and the minutes: where they are.
const STEPS: [Box; 3] = [Box::new(326.4, 110.4, 127.2, 28.0), Box::new(459.2, 110.4, 83.2, 28.0), Box::new(548.8, 110.4, 68.8, 28.0)];

/// The page where you pick a time: for which to-do, the time so far, and how often.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Edit { pub which: usize, pub at: i64, pub repeat: Option<Repeat> }

impl Edit {
    pub fn new(p: &Page, which: usize, now: i64) -> Self {
        let t = &p.todos.list[which];
        let at = match (t.at, t.repeat, t.due()) { (Some(a), Some(r), _) => next(a, r, now), (_, _, Some(d)) if d > now => d, _ => now - now.rem_euclid(3600) + 3600 };
        Self { which, at: at - at.rem_euclid(60), repeat: t.repeat }
    }

    /// One step of the day, the hour or the minutes.
    pub fn step(&mut self, what: usize, by: i64, now: i64) {
        let (day, hour, minute) = (self.at.div_euclid(DAY), self.at.rem_euclid(DAY) / 3600, self.at.rem_euclid(3600) / 60);
        self.at = match what {
            0 => (day + by).max(now.div_euclid(DAY)) * DAY + self.at.rem_euclid(DAY),
            1 => day * DAY + (hour + by).rem_euclid(24) * 3600 + minute * 60,
            // to the next five minutes, staying inside the hour
            _ => day * DAY + hour * 3600 + if by > 0 { minute / 5 * 5 + 5 } else { (minute + 4) / 5 * 5 - 5 }.rem_euclid(60) * 60,
        };
    }

    /// The time, or nothing when it has passed. A repeating one just starts with the next round.
    pub fn time(&self, now: i64) -> Option<i64> { (self.at > now || self.repeat.is_some()).then_some(self.at) }
}

pub fn quick(i: usize, now: i64) -> i64 { [now + 600, now + 3600, now + 3 * 3600, now.div_euclid(DAY) * DAY + DAY + 9 * 3600][i] }
pub fn repeats(i: usize) -> Option<Repeat> { REPEATS[i].1 }

/// The time in what you type, unless you said it is not meant as one.
pub fn typed(p: &Page, now: i64) -> Option<Timed> { if p.keep_words { None } else { reader::read(&p.todo.string(), now) } }

/// The list, as far as it can be seen.
fn view(p: &Page) -> Box {
    let top = LIST.y + if p.timed.is_some() { 28.8 } else { 0.0 };
    let low = if p.todos.list.is_empty() { 210.4 } else { 186.4 };
    Box { y: top, h: low - top, ..LIST }
}
pub fn furthest(p: &Page) -> f64 { (p.todos.list.len() as f64 * ROW - view(p).h).max(0.0) }

/// How far to scroll so that this row can be seen.
pub fn show_row(p: &Page, i: usize) -> f64 { let y = i as f64 * ROW; p.todo_scroll.clamp((y + ROW - view(p).h).max(0.0), y).min(furthest(p)) }

/// What fits of a row in the list.
fn shown(p: &Page, i: usize) -> Option<Box> {
    let (v, y) = (view(p), view(p).y + i as f64 * ROW - p.todo_scroll);
    let (top, low) = (y.max(v.y), (y + ROW).min(v.y + v.h));
    (low - top > 1.0).then(|| Box { y: top, h: low - top, ..LIST })
}

fn time_of(p: &Page, i: usize, now: i64) -> Option<String> { let t = &p.todos.list[i]; t.due().filter(|_| !t.done).map(|d| if t.late(now) { "Late".into() } else { when::row_time(d, now) }) }

/// The row's own buttons: the time or the bell, and the cross. Nothing for the bell when it is done.
fn buttons(f: &Fonts, p: &Page, i: usize, now: i64) -> (Option<Box>, Box) {
    let y = view(p).y + i as f64 * ROW - p.todo_scroll + 4.0;
    let t = &p.todos.list[i];
    let w = time_of(p, i, now).map_or(20.0, |s| f.width(&s, TIME) + 9.6 + if t.repeat.is_some() { 9.6 + f.exact("  a", TIME) - f.exact("a", TIME) } else { 0.0 });
    let turn = |b: Box| if leftwards(&t.text.encode_utf16().collect::<Vec<_>>()) { Box { x: 2.0 * LIST.x + LIST.w - b.x - b.w, ..b } } else { b };
    ((!t.done).then(|| turn(Box::new(594.4 - w, y, w, 20.0))), turn(Box::new(594.4, y, 20.0, 20.0)))
}

fn later(f: &Fonts) -> Vec<Box> { let mut x = 326.4; QUICK.iter().map(|q| { let w = f.width(q, SMALL) + 20.0; let b = Box::new(x, 78.4, w, 24.0); x += w + 6.4; b }).collect() }
fn arrows(i: usize) -> [Box; 2] { let b = STEPS[i]; [Box::new(b.x + 0.8, 112.0, 20.0, 24.0), Box::new(b.x + b.w - 20.8, 112.0, 20.0, 24.0)] }
const OFTEN: Style = Style { size: 12.0, ..SMALL };

/// What can be pressed, and the part to draw again when the pointer comes or goes. What lies on top comes last.
pub fn places(f: &Fonts, p: &Page) -> Vec<(Spot, Box, Box)> {
    let now = when::local() as i64;
    let near = |b: Box| Box::new(b.x - 3.0, b.y - 3.0, b.w + 6.0, b.h + 6.0);
    let mut all = vec![(Spot::Note, NOTE, crate::page::NOWHERE)];
    if paper(p).h < PAPER.h { all.push((Spot::StartRoll, roll(f), near(roll(f)))); }
    if let Some(e) = &p.edit {
        let mut add = |s, b: Box| all.push((s, b, near(b)));
        add(Spot::Back, Box::new(322.4, 46.4, 24.0, 24.0));
        for (i, b) in later(f).into_iter().enumerate() { add(Spot::Quick(i), b); }
        for i in 0..3 { let [a, z] = arrows(i); add(Spot::Step(i, false), a); add(Spot::Step(i, true), z); }
        for i in 0..4 { add(Spot::Often(i), Box::new(328.0 + 72.0 * i as f64, 148.0, 72.0, 24.0)); }
        if p.todos.list[e.which].at.is_some() { add(Spot::Forget, Box::new(326.4, 184.8, f.width("Remove", OFTEN) + 8.0, 25.6)); }
        if e.time(now).is_some() { add(Spot::Set, set(f)); }
        return all;
    }
    all.push((Spot::Todo, FIELD, crate::page::NOWHERE));
    let b = Box::new(592.0, 50.4, 22.4, 22.4);
    all.push((Spot::AddTodo, b, near(b)));
    if p.timed.is_some() { let b = Box::new(592.0, 83.2, 22.4, 22.4); all.push((Spot::Words, b, near(b))); }
    for i in 0..p.todos.list.len() {
        let Some(row) = shown(p, i) else { continue };
        all.push((Spot::Tick(i), row, row));
        let (bell, cross) = buttons(f, p, i, now);
        // only as much of them as can be seen
        for (s, b) in [(Spot::Bell(i), bell), (Spot::Cross(i), Some(cross))] { if let Some(b) = b { let (top, low) = (b.y.max(row.y), (b.y + b.h).min(row.y + row.h)); if low > top { all.push((s, Box { y: top, h: low - top, ..b }, row)); } } }
    }
    if p.todos.list.iter().any(|t| t.done) { let w = f.width("Clear done", TIME) + 16.0; let b = Box::new(618.4 - w, 190.4, w, 20.0); all.push((Spot::Clear, b, near(b))); }
    all
}

fn set(f: &Fonts) -> Box { let w = f.width("Set reminder", OFTEN) + 22.4; Box::new(618.4 - w, 184.8, w, 25.6) }

/// The steppers turn with the wheel: which one lies there.
pub fn stepper(p: &Page, at: (f64, f64)) -> Option<usize> { p.edit.as_ref().and_then(|_| STEPS.iter().position(|b| b.holds(at))) }

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let blue = p.tone().unwrap_or(timers::BLUE);
    let edge = |on: bool, b: Box, round: f64| { c.fill(FIELD_FILL, 1.0, at(b), round); c.pen(at(b), round, 1.0); if on { c.outline(blue, at(b), round); } };

    edge(p.note.typing, NOTE, 16.0);
    if p.note.text.is_empty() { write("Write a note. It saves by itself.", WRITTEN, GREY, Box { h: 17.6, ..PAPER }); }
    if !p.note.text.is_empty() || p.note.typing { let _ = f.note(c, &p.note, WRITTEN, WHITE, blue, at(paper(p)), p.note_scroll); }
    if paper(p).h < PAPER.h { crate::asks::pill(c, f, p, Spot::StartRoll, roll(f), "Teleprompter", SMALL, (crate::timers::BUTTON, 1.0), WHITE, true); }

    let now = when::local() as i64;
    let icon = |s: Spot, b: Box, sign: &str, size: f64, ink: Rgb| c.sized(at(b), p.pressed(s), &|| {
        if p.over == Some(s) { c.fill(WHITE, HOVER, at(b), b.h / 2.0); }
        write(sign, Style { size, ..SIGN }, ink, b);
    });
    let pill = |s: Spot, b: Box, words: &str, style: Style, back: (Rgb, f64), ink: Rgb| c.sized(at(b), p.pressed(s), &|| c.dimmed(if p.over == Some(s) { 0.82 } else { 1.0 }, &|| {
        if back.1 > 0.0 { c.fill(back.0, back.1, at(b), b.h / 2.0); }
        write(words, Style { side: Middle, ..style }, ink, b);
    }));

    if let Some(e) = &p.edit {
        icon(Spot::Back, Box::new(322.4, 46.4, 24.0, 24.0), "\u{E72B}", 11.0, WHITE);
        write(&p.todos.list[e.which].text, Style { size: 13.0, weight: 600, ..TYPED }, WHITE, Box::new(350.4, 49.6, 268.0, 17.6));
        for (i, b) in later(f).into_iter().enumerate() { pill(Spot::Quick(i), b, QUICK[i], SMALL, (WHITE, FILL1), WHITE); }
        let words = [when::day_text(e.at, now), when::hour_text(e.at), format!(":{:02}", e.at.rem_euclid(3600) / 60)];
        for (i, b) in STEPS.into_iter().enumerate() {
            c.fill(WHITE, FILL2, at(b), 10.0);
            let [a, z] = arrows(i);
            icon(Spot::Step(i, false), a, "\u{E76B}", 9.0, WHITE);
            icon(Spot::Step(i, true), z, "\u{E76C}", 9.0, WHITE);
            write(&words[i], Style { size: 12.5, ..SMALL }, WHITE, Box::new(a.x + a.w, 116.0, z.x - a.x - a.w, 16.8));
        }
        c.fill(WHITE, FILL2, at(Box::new(326.4, 146.4, 292.0, 28.0)), 14.0);
        for (i, (name, r)) in REPEATS.iter().enumerate() {
            let b = Box::new(328.0 + 72.0 * i as f64, 148.0, 72.0, 24.0);
            if *r == e.repeat { c.fill(PICKED, 1.0, at(b), 12.0); }
            write(name, SMALL, if *r == e.repeat { WHITE } else { GREY }, b);
        }
        let mut x = 326.4;
        if p.todos.list[e.which].at.is_some() {
            let b = Box::new(x, 184.8, f.width("Remove", OFTEN) + 8.0, 25.6);
            pill(Spot::Forget, b, "Remove", OFTEN, (WHITE, 0.0), GREY);
            x += b.w + 9.6;
        }
        let can = e.time(now).is_some();
        if !can { write("That time has passed", Style { size: 11.5, ..TYPED }, ORANGE, Box::new(x, 190.4, 180.0, 15.2)); }
        c.dimmed(if can { 1.0 } else { 0.35 }, &|| pill(Spot::Set, set(f), "Set reminder", OFTEN, (WHITE, 1.0), [0.0; 3]));
        return;
    }

    edge(p.todo.typing, FIELD, 12.0);
    if p.todo.text.is_empty() { write("Add a to-do, like “Call Sam at 5”", TYPED, GREY, WORDS); }
    let _ = f.line(c, &p.todo, TYPED, WHITE, blue, at(WORDS));
    icon(Spot::AddTodo, Box::new(592.0, 50.4, 22.4, 22.4), "\u{E710}", 11.0, WHITE);
    if let Some(t) = &p.timed {
        let ink = if t.past { GREY } else { ORANGE };
        write("\u{EA8F}", Style { size: 12.0, ..SIGN }, ink, Box::new(337.6, 88.8, 12.0, 12.0));
        let often = match t.repeat { None => "", Some(Repeat::Daily) => ", every day", Some(Repeat::Weekdays) => ", every weekday", Some(Repeat::Weekly) => ", every week" };
        write(&(when::when_text(t.at, now) + if t.past { " has passed" } else { often }), Style { size: 12.0, side: Left, ..SMALL }, ink, Box::new(356.8, 86.4, 235.2, 16.0));
        icon(Spot::Words, Box::new(592.0, 83.2, 22.4, 22.4), "\u{E711}", 8.0, GREY);
    }

    let (v, all) = (view(p), &p.todos.list);
    if all.is_empty() { return write("Nothing to do", Style { side: Middle, size: 11.5, ..TYPED }, GREY, Box::new(v.x, v.y + (v.h - 15.2) / 2.0, v.w, 15.2)); }
    c.inside(at(v), &|| { for (i, t) in all.iter().enumerate().filter(|(i, _)| shown(p, *i).is_some()) {
        let y = v.y + i as f64 * ROW - p.todo_scroll;
        let over = matches!(p.over, Some(Spot::Tick(n) | Spot::Bell(n) | Spot::Cross(n)) if n == i);
        if over { c.fill(WHITE, FILL2, at(Box { y, h: ROW, ..LIST }), 9.0); }
        let turned = leftwards(&t.text.encode_utf16().collect::<Vec<_>>());
        let turn = |b: Box| if turned { Box { x: 2.0 * LIST.x + LIST.w - b.x - b.w, ..b } } else { b };
        let mark = turn(Box::new(333.6, y + 6.4, 16.0, 16.0));
        if t.done {
            c.fill(GREEN, 1.0, at(mark), 8.0);
            write("\u{E73E}", Style { size: 8.5, weight: 700, ..SIGN }, [0.0; 3], mark);
        } else { c.circle(TERTIARY, 1.5, at(mark)); }
        let (bell, cross) = buttons(f, p, i, now);
        let end = bell.map_or(594.4, |b| if turned { 594.4 - b.w } else { b.x });
        let words = turn(Box::new(358.4, y + 5.6, end - 6.4 - 358.4, 16.8));
        if t.done { let _ = f.crossed(c, &t.text, TYPED, GREY, at(words)); } else { write(&t.text, Style { side: if turned { Right } else { Left }, ..TYPED }, WHITE, words); }
        if over { icon(Spot::Cross(i), cross, "\u{E711}", 8.0, GREY); }
        let Some(b) = bell else { continue };
        let s = Spot::Bell(i);
        if let Some(time) = time_of(p, i, now) {
            let ink = if t.late(now) { ORANGE } else { GREY };
            c.sized(at(b), p.pressed(s), &|| c.dimmed(if p.over == Some(s) { 0.82 } else { 1.0 }, &|| {
                let inner = Box::new(b.x + 6.4, b.y + 3.2, b.w, 14.4);
                if t.repeat.is_some() {
                    write("\u{E8EE}", Style { size: 9.5, side: Left, ..SIGN }, ink, inner);
                    write(&format!("  {time}"), TIME, ink, Box { x: inner.x + 9.6, ..inner });
                } else { write(&time, TIME, ink, inner); }
            }));
        } else if over { icon(s, b, "\u{EA8F}", 12.0, GREY); }
    } });
    let done = all.iter().filter(|t| t.done).count();
    write(&if done == all.len() { "All done".into() } else { format!("{done} of {} done", all.len()) }, Style { size: 11.0, ..TYPED }, GREY, Box::new(328.0, 193.6, 200.0, 14.4));
    if done > 0 { let w = f.width("Clear done", TIME) + 16.0; pill(Spot::Clear, Box::new(618.4 - w, 190.4, w, 20.0), "Clear done", TIME, (WHITE, FILL1), GREY); }
}

/// Which letter lies under the pointer.
pub fn letter(f: &Fonts, field: &Field, x: f64) -> usize { f.letter(field, TYPED, WORDS, x).unwrap_or(field.text.len()) }

/// The notice about a to-do: how wide its first button is.
pub fn postpones(f: &Fonts, words: &str) -> f64 { (f.width(words, OFTEN) + 22.4).max(66.4) }
pub const LATER: Style = OFTEN;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::todos::Todos;

    fn page(n: usize) -> Page { let mut p = Page { tab: crate::page::Tab::Notes, ..Default::default() }; let mut t = Todos::default(); for i in 0..n { t.add(format!("To-do {i}"), None, None); } p.todos = t; p }

    #[test]
    fn the_list_scrolls_only_when_it_must() {
        assert_eq!((furthest(&page(0)), furthest(&page(3))), (0.0, 0.0));
        let mut p = page(9);
        assert!((furthest(&p) - (252.0 - 101.6)).abs() < 1e-6 && shown(&p, 3).is_some_and(|b| b.h < ROW) && shown(&p, 4).is_none());
        p.todo_scroll = furthest(&p);
        assert!(shown(&p, 8).is_some_and(|b| (b.y + b.h - 186.4).abs() < 1e-6) && shown(&p, 0).is_none());
    }

    #[test]
    fn everything_can_be_pressed_where_it_is() {
        let f = Fonts::new(1.25).unwrap();
        let mut p = page(9);
        let hit = |p: &Page, x, y| places(&f, p).into_iter().rev().find(|b| b.1.holds((x, y))).map(|b| b.0);
        assert_eq!([hit(&p, 100.0, 100.0), hit(&p, 400.0, 60.0), hit(&p, 602.0, 60.0), hit(&p, 400.0, 100.0), hit(&p, 604.0, 100.0), hit(&p, 584.0, 100.0), hit(&p, 400.0, 200.0)],
            [Some(Spot::Note), Some(Spot::Todo), Some(Spot::AddTodo), Some(Spot::Tick(0)), Some(Spot::Cross(0)), Some(Spot::Bell(0)), None]);
        p.todos.finish(0, 0);
        assert_eq!(hit(&p, 600.0, 200.0), Some(Spot::Clear));
        p.edit = Some(Edit::new(&p, 0, when::local() as i64));
        assert_eq!([hit(&p, 334.0, 58.0), hit(&p, 340.0, 90.0), hit(&p, 335.0, 124.0), hit(&p, 445.0, 124.0), hit(&p, 400.0, 160.0), hit(&p, 600.0, 198.0), hit(&p, 335.0, 198.0)],
            [Some(Spot::Back), Some(Spot::Quick(0)), Some(Spot::Step(0, false)), Some(Spot::Step(0, true)), Some(Spot::Often(1)), Some(Spot::Set), None]);
    }

    #[test]
    fn steps_stay_sensible() {
        let now = 155_000 * DAY + 13 * 3600 + 62;
        let mut e = Edit { which: 0, at: now - 62 + 23 * 60, repeat: None };
        let minute = |e: &Edit| e.at.rem_euclid(3600) / 60;
        e.step(2, 1, now); assert_eq!(minute(&e), 25);
        e.step(2, -1, now); assert_eq!(minute(&e), 20);
        for _ in 0..5 { e.step(2, -1, now); } assert_eq!((minute(&e), e.at.rem_euclid(DAY) / 3600), (55, 13));
        for _ in 0..14 { e.step(1, -1, now); } assert_eq!((e.at.rem_euclid(DAY) / 3600, e.at.div_euclid(DAY)), (23, 155_000));
        e.step(0, -1, now); assert_eq!(e.at.div_euclid(DAY), 155_000);
        e.step(1, 1, now); assert!(e.time(now).is_none());
        e.repeat = Some(Repeat::Daily); assert!(e.time(now).is_some());
        assert_eq!(quick(3, now), 155_001 * DAY + 9 * 3600);
    }
}
