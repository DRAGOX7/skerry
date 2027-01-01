//! The widgets page: eight cards in the order you like, and the way to move them around. Places are in points from the page's top
//! left, as the C# island lays them out.

use crate::camera::Sight;
use crate::colour::{Rgb, WHITE};
use crate::draw::{Box, Canvas, OPEN};
use crate::skin::ON_COLOUR;
use crate::due::{self, Due};
use crate::ics::Event;
use crate::online::{when_text, Calendar, Which};
use crate::options::{Section, CARD};
use crate::page::{Page, Spot, DARK, GREY, NOWHERE, RED};
use crate::prayer::{self, Next, Times, Way};
use crate::pulse::{self, Battery};
use crate::settings::Item;
use crate::sky::{self, Place, Sky};
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::timers::{BLUE, BUTTON, FILL1, GREEN, HOVER, ORANGE, SMALL, TYPED};
use crate::usage::{self, Used};
use crate::{when, zone};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Widget { Weather, Pc, Mirror, Next, Due, Prayer, Usage, Battery }
/// Its name in the file, its sign and name, a word about it, and how wide it has to be.
pub const ALL: [(Widget, &str, &str, &str, &str, f64); 8] = [
    (Widget::Weather, "weather", "\u{E9CA}", "Weather", "now and five days ahead", 226.0),
    (Widget::Pc, "pc", "\u{E7F4}", "This PC", "processor, memory, network", 140.0),
    (Widget::Mirror, "mirror", "\u{E722}", "Mirror", "your camera, takes the free space", 150.0),
    (Widget::Next, "next", "\u{E787}", "Up next", "your calendar", 200.0),
    (Widget::Due, "due", "\u{E7BE}", "Deadlines", "what to hand in, from Moodle", 236.0),
    (Widget::Prayer, "prayer", "\u{E708}", "Prayer times", "the next one and today's five", 232.0),
    (Widget::Usage, "usage", "\u{E943}", "Claude Code use", "tokens, read on this PC", 158.0),
    (Widget::Battery, "battery", "\u{E83F}", "Battery", "", 108.0),
];
impl Widget { pub fn wide(self) -> f64 { ALL[self as usize].5 } }

const GAP: f64 = 8.0;
const TOP: f64 = 46.4;
const HIGH: f64 = 164.0;
const SIDE: f64 = 22.4;
/// Wider than this it would cover too much of what is under it.
const WIDEST: f64 = 804.0;
/// The edge fades out this far while there is more on that side.
const FADE: f64 = 56.0;
/// Moving them: how high the row is, how large they are at most, and how long one glides.
const ROW: f64 = 134.4;
const SMALLER: f64 = 0.8;
const GLIDE: f64 = 0.24;
/// A ticked deadline stays a moment, so that a slip can be taken back.
const STAYS: u64 = 6;

/// Held by the pointer: one on the page, or one from the row of those that are not.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Grab { pub which: Widget, tray: bool, pub moved: bool, start: (f64, f64), part: (f64, f64), slot: Option<usize>, asked: bool }

#[derive(Clone, Copy)]
struct Tile { which: Widget, from: [f64; 3], to: [f64; 3], since: Option<Instant> }
impl Tile {
    /// Where it is now, and its size.
    fn now(&self) -> [f64; 3] {
        let Some(t) = self.since else { return self.to };
        let k = 1.0 - (1.0 - (t.elapsed().as_secs_f64() / GLIDE).min(1.0)).powi(3);
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k)
    }
    fn go(&mut self, to: [f64; 3], glide: bool) { if to == self.to { return; } (self.from, self.to, self.since) = (self.now(), to, glide.then(Instant::now)); }
}

#[derive(Default)]
pub struct Edit { pub order: Vec<Widget>, pub grab: Option<Grab>, tiles: Vec<Tile>, lines: usize }

pub struct Board {
    pub shown: Vec<Widget>,
    pub scroll: f64,
    pub glide: Option<(f64, f64, Instant)>,
    pub large: bool,
    pub edit: Option<Edit>,
    /// The screen's width in points, and its scale.
    pub screen: f64,
    pub scale: f64,
    pub still: bool,
    pub sky: Option<Result<Sky, &'static str>>,
    pub city: Option<Place>,
    pub pulse: pulse::Now,
    pub battery: Battery,
    /// Nothing: the camera is off.
    pub mirror: Option<Sight>,
    pub meetings: Calendar,
    pub moodle: Calendar,
    pub dues: Vec<Due>,
    pub just: Vec<(String, Instant)>,
    pub praying: Option<Place>,
    pub times: Times,
    pub next: Next,
    pub used: Option<Used>,
    /// Now, on this PC's clock, in seconds since 1601, and the same everywhere.
    pub now: i64,
    pub utc: i64,
}

impl Default for Board {
    fn default() -> Self {
        Self { shown: vec![Widget::Weather, Widget::Pc, Widget::Mirror], scroll: 0.0, glide: None, large: false, edit: None, screen: 1280.0, scale: 1.0, still: false, sky: None, city: None, pulse: Default::default(), battery: Default::default(), mirror: None,
            meetings: Calendar::new(Which::Meetings), moodle: Calendar::new(Which::Moodle), dues: vec![], just: vec![], praying: None, times: Times::default(), next: Default::default(), used: None, now: 0, utc: 0 }
    }
}

impl Board {
    pub fn save(&self) -> String { self.shown.iter().map(|w| format!("{}\n", ALL[*w as usize].1)).collect() }
    pub fn load(&mut self, text: &str) {
        self.shown.clear();
        for l in text.lines() { if let Some(a) = ALL.iter().find(|a| a.1 == l.trim()) { if !self.shown.contains(&a.0) { self.shown.push(a.0); } } }
    }

    /// It is on the page, also while the page is being arranged.
    pub fn has(&self, w: Widget) -> bool { !(self.large && w != Widget::Mirror) && self.edit.as_ref().map_or(&self.shown, |e| &e.order).contains(&w) }

    fn most(&self) -> f64 { WIDEST.min(self.screen - 40.0).max(OPEN.0) }
    fn on_page(&self) -> Vec<Widget> { if self.large { vec![Widget::Mirror] } else { self.shown.clone() } }
    fn need(&self) -> f64 { let s = self.on_page(); s.iter().map(|w| w.wide()).sum::<f64>() + GAP * (s.len() as f64 - 1.0) }

    pub fn size(&self) -> (f64, f64) {
        if self.large { return (OPEN.0, 400.0); }
        if let Some(e) = &self.edit { return (self.most(), if e.lines > 1 { 308.0 } else { 272.0 }); }
        ((self.need() + 44.0).clamp(OPEN.0, self.most()), OPEN.1)
    }
    fn room(&self) -> f64 { self.size().0 - 44.0 }
    fn view(&self) -> Box { Box::new(SIDE, TOP, self.room(), if self.large { 336.0 } else { HIGH }) }
    /// Everything but the tabs.
    pub fn part(&self) -> Box { let (w, h) = self.size(); Box::new(12.0, 40.0, w - 24.0, h - 50.0) }

    /// The cards side by side, from 0. What is left over goes to the mirror, where space does the most good.
    fn cards(&self) -> Vec<(Widget, f64, f64)> {
        let show = self.on_page();
        let spare = (self.room() - self.need()).max(0.0);
        let mut x = 0.0;
        show.iter().map(|&w| {
            let more = if show.contains(&Widget::Mirror) { if w == Widget::Mirror { spare } else { 0.0 } } else { spare / show.len() as f64 };
            let wide = ((w.wide() + more) * self.scale).floor() / self.scale;
            let at = x;
            x += wide + GAP;
            (w, at, wide)
        }).collect()
    }
    pub fn furthest(&self) -> f64 { self.cards().last().map_or(0.0, |c| c.1 + c.2 - self.room()).max(0.0) }

    /// How large the mirror's picture is, in pixels.
    pub fn glass(&self) -> Option<(u32, u32)> {
        let c = self.cards().into_iter().find(|c| c.0 == Widget::Mirror).filter(|_| self.edit.is_none())?;
        Some(((c.2 * self.scale).round() as u32, (self.view().h * self.scale).round() as u32))
    }
    pub fn mirror_part(&self) -> Option<Box> { let c = self.cards().into_iter().find(|c| c.0 == Widget::Mirror)?; let v = self.view(); let x = v.x + c.1 - self.scroll; let (a, z) = (x.max(v.x), (x + c.2).min(v.x + v.w)); (z > a).then_some(Box { x: a, w: z - a, ..v }) }

    pub fn scroll_to(&mut self, to: f64, glide: bool) -> bool {
        let to = to.clamp(0.0, self.furthest());
        self.glide = None;
        if to == self.scroll { return false; }
        if glide && !self.still { self.glide = Some((self.scroll, to, Instant::now())); } else { self.scroll = to; }
        true
    }

    /// Brings the next one that is cut off on that side into view, clear of the fade.
    pub fn arrow(&mut self, right: bool) {
        let (view, all) = (self.room(), self.cards());
        let to = if right { all.iter().find(|c| c.1 + c.2 > self.scroll + view - FADE + 1.0).map_or(f64::MAX, |c| c.1 + c.2 - view + FADE) } else { all.iter().rev().find(|c| c.1 < self.scroll + FADE - 1.0).map_or(0.0, |c| c.1 - FADE) };
        self.scroll_to(to, true);
    }

    /// Moves what glides. True while there is something to draw.
    pub fn step(&mut self) -> bool {
        let mut any = false;
        if let Some((a, z, t)) = self.glide {
            let k = (t.elapsed().as_secs_f64() / 0.32).min(1.0);
            self.scroll = a + (z - a) * (1.0 - (1.0 - k).powi(3));
            if k >= 1.0 { self.glide = None; }
            any = true;
        }
        if let Some(e) = &mut self.edit { for t in &mut e.tiles { if let Some(s) = t.since { any = true; if s.elapsed().as_secs_f64() >= GLIDE { t.since = None; } } } }
        any
    }

    // -------------------------------------------------------- moving them around

    pub fn arrange(&mut self, f: &Fonts) {
        if self.edit.is_some() { return; }
        let from: Vec<_> = self.cards().iter().map(|c| Tile { which: c.0, from: [0.0; 3], to: [c.1 - self.scroll, 0.0, 1.0], since: None }).collect();
        (self.large, self.glide) = (false, None);
        self.edit = Some(Edit { order: self.shown.clone(), grab: None, tiles: from, lines: 1 });
        self.settle(f, true);
    }

    /// True when the page has another order now.
    pub fn arranged(&mut self, keep: bool) -> bool {
        let Some(e) = self.edit.take() else { return false };
        (self.scroll, self.glide) = (0.0, None);
        let news = keep && e.order != self.shown;
        if news { self.shown = e.order; }
        news
    }

    /// The row as it would be if you let go now.
    fn row(&self, slot: Option<usize>) -> Vec<Widget> {
        let e = self.edit.as_ref().unwrap();
        let mut row = e.order.clone();
        if let Some(g) = e.grab.filter(|g| g.moved) { row.retain(|w| *w != g.which); if let Some(s) = slot { row.insert(s.min(row.len()), g.which); } }
        row
    }

    /// All of them are in view while you move them: a little smaller than usual, and smaller still when there are many.
    fn fit(&self, row: &[Widget]) -> (f64, f64) {
        let (gaps, need, room) = (GAP * (row.len() as f64 - 1.0).max(0.0), row.iter().map(|w| w.wide()).sum::<f64>(), self.room());
        let scale = if need == 0.0 { SMALLER } else { SMALLER.min((room - gaps) / need) };
        (scale, (room - need * scale - gaps) / 2.0)
    }

    fn at_slot(&self, slot: usize) -> f64 {
        let (row, g) = (self.row(Some(slot)), self.edit.as_ref().unwrap().grab.unwrap());
        let (scale, x) = self.fit(&row);
        x + row[..slot].iter().map(|w| w.wide() * scale + GAP).sum::<f64>() + g.which.wide() * scale / 2.0
    }

    /// Sends every tile to its place, and works out how many lines those that are not on the page take.
    fn settle(&mut self, f: &Fonts, glide: bool) {
        let g = self.edit.as_ref().unwrap().grab;
        let row = self.row(g.and_then(|g| g.slot));
        let (scale, mut x) = self.fit(&row);
        let (y, glide) = ((ROW - HIGH * scale) / 2.0, glide && !self.still);
        let held = g.filter(|g| g.moved).map(|g| g.which);
        let lines = self.tray(f).last().map_or(1, |t| if t.1.y > 230.0 { 2 } else { 1 });
        let e = self.edit.as_mut().unwrap();
        e.lines = lines;
        e.tiles.retain(|t| row.contains(&t.which) || held == Some(t.which));
        for &w in &row {
            let to = [x, y, scale];
            x += w.wide() * scale + GAP;
            if held == Some(w) { continue; }
            match e.tiles.iter_mut().find(|t| t.which == w) { Some(t) => t.go(to, glide), None => e.tiles.push(Tile { which: w, from: to, to, since: None }) }
        }
    }

    /// The pointer goes down on one. `at` is in points of the page.
    pub fn take(&mut self, which: Widget, tray: bool, at: (f64, f64)) {
        let at = (at.0 - SIDE, at.1 - TOP);
        let Some(e) = &mut self.edit else { return };
        let part = e.tiles.iter().find(|t| t.which == which && !tray).map_or((0.5, 0.5), |t| { let n = t.now(); ((at.0 - n[0]) / (which.wide() * n[2]), (at.1 - n[1]) / (HIGH * n[2])) });
        e.grab = Some(Grab { which, tray, moved: false, start: at, part, slot: None, asked: false });
    }

    pub fn carry(&mut self, f: &Fonts, at: (f64, f64)) -> bool {
        let at = (at.0 - SIDE, at.1 - TOP);
        let Some(mut g) = self.edit.as_ref().and_then(|e| e.grab) else { return false };
        if !g.moved {
            if (at.0 - g.start.0).hypot(at.1 - g.start.1) < 4.0 { return false; } // a click isn't a drag
            g.moved = true;
        }
        let e = self.edit.as_mut().unwrap();
        e.grab = Some(g);
        if !e.tiles.iter().any(|t| t.which == g.which) { e.tiles.push(Tile { which: g.which, from: [0.0; 3], to: [0.0; 3], since: None }); }
        let at = (at.0.clamp(0.0, self.room()), at.1.max(0.0));
        let scale = self.fit(&self.row(Some(0))).0;
        let (w, h) = (g.which.wide() * scale, HIGH * scale);
        let middle = at.0 + (0.5 - g.part.0) * w;
        let slot = (at.1 < ROW + 10.0).then(|| { let n = self.row(None).len(); (0..=n).min_by(|a, b| (self.at_slot(*a) - middle).abs().total_cmp(&(self.at_slot(*b) - middle).abs())).unwrap_or(0) });
        let news = slot != g.slot || !g.asked;
        (g.slot, g.asked) = (slot, true);
        self.edit.as_mut().unwrap().grab = Some(g);
        if news { self.settle(f, true); }
        // exactly under the pointer, held where you took it
        let e = self.edit.as_mut().unwrap();
        if let Some(t) = e.tiles.iter_mut().find(|t| t.which == g.which) { t.go([at.0 - g.part.0 * w, at.1 - g.part.1 * h, scale], false); }
        true
    }

    /// Let go, or lost (then it goes back to where it was).
    pub fn drop_it(&mut self, f: &Fonts, lost: bool) {
        let Some(g) = self.edit.as_ref().and_then(|e| e.grab) else { return };
        let row = if lost { None } else { Some(self.row(g.slot)) };
        let e = self.edit.as_mut().unwrap();
        e.grab = None;
        if let (Some(r), true) = (row, g.moved) { e.order = r; } else if g.tray && !lost { e.order.push(g.which); }
        self.settle(f, true);
    }

    pub fn off(&mut self, f: &Fonts, which: Widget) { if let Some(e) = &mut self.edit { e.order.retain(|w| *w != which); e.grab = None; self.settle(f, true); } }

    /// Those that are not on the page.
    fn tray(&self, f: &Fonts) -> Vec<(Widget, Box)> {
        let Some(e) = &self.edit else { return vec![] };
        let (room, mut x, mut y) = (self.room() - 132.8 - 12.0, 0.0, 216.0);
        ALL.iter().filter(|a| !e.order.contains(&a.0)).map(|a| {
            let w = f.width(a.3, SMALL12) + 43.2;
            if x > 0.0 && x + w + 6.4 > room { (x, y) = (0.0, y + 36.8); }
            let b = Box::new(SIDE + x, y, w, 30.4);
            x += w + 6.4;
            (a.0, b)
        }).collect()
    }
    fn answers(&self) -> [(Spot, Box); 2] { let r = SIDE + self.room(); [(Spot::Undo, Box::new(r - 132.8, 216.0, 64.0, 30.4)), (Spot::Keep, Box::new(r - 60.8, 216.0, 60.8, 30.4))] }

    // -------------------------------------------------------- what they show

    /// Not done yet, soonest first, and those you ticked a moment ago. A missed one stays for a day.
    pub fn rows(&self) -> Vec<usize> {
        if !self.moodle.on() { return vec![]; }
        let mut all: Vec<_> = (0..self.dues.len()).filter(|&i| { let d = &self.dues[i]; if d.done { self.just.iter().any(|j| j.0 == d.id && j.1.elapsed().as_secs() < STAYS) } else { d.at > self.now - due::KEEP_LATE } }).collect();
        all.sort_by_key(|&i| self.dues[i].at);
        all
    }
    pub fn finish(&mut self, i: usize, done: bool) {
        let Some(d) = self.dues.get_mut(i) else { return };
        d.done = done;
        let id = d.id.clone();
        self.just.retain(|j| j.0 != id && j.1.elapsed().as_secs() < STAYS);
        if done { self.just.push((id, Instant::now())); }
    }

    pub fn pray(&mut self, way: Option<Way>) { self.next = way.map(|w| self.times.look(&w, self.now, self.utc)).unwrap_or_default(); }

    /// What comes first in the coming hours: a meeting or something to hand in. When, and in words.
    pub fn coming(&self, hours: i64) -> Option<(i64, String)> {
        let within = |t: i64| t > self.now && t - self.now < hours * 3600;
        let e = self.meetings.upcoming(self.now).into_iter().find(|e| !e.all_day && e.start - self.now < hours * 3600).map(|e| (e.start, format!("{}  {}", e.title, when_text(e, self.now))));
        let d = self.rows().into_iter().map(|i| &self.dues[i]).find(|d| !d.done && within(d.at)).map(|d| {
            let t = d.shown();
            (d.at, format!("{}, due {}{}", d.title, if t.div_euclid(86400) == self.now.div_euclid(86400) { "" } else { "tomorrow " }, when::say(t.div_euclid(60), true)))
        });
        match (e, d) { (Some(e), Some(d)) => Some(if d.0 < e.0 { d } else { e }), (e, d) => e.or(d) }
    }
}

pub fn due_text(d: &Due, now: i64) -> String { when::when_text(d.shown(), now) }
pub fn due_line(d: &Due, now: i64) -> String {
    let mut at = due_text(d, now);
    if d.at <= now { at = format!("was due {}", at.replace("Today", "today").replace("Yesterday", "yesterday")); }
    if !d.course.is_empty() { return format!("{}, {at}", d.course); }
    at[..1].to_uppercase() + &at[1..]
}
/// Red in the last day, orange in the last three.
pub fn due_colour(d: &Due, now: i64) -> Option<Rgb> { let h = (d.at - now) as f64 / 3600.0; if h <= 24.0 { Some(RED) } else if h <= 72.0 { Some(ORANGE) } else { None } }

/// The time of a prayer on this PC's clock.
pub fn clock_of(at: i64) -> (i64, String) { let here = zone::from_utc(at, None); (here, when::say(here.div_euclid(60), true)) }

const SMALL12: Style = Style { size: 12.0, side: Left, ..SMALL };
const T11: Style = Style { size: 11.0, ..TYPED };
const T115: Style = Style { size: 11.5, ..TYPED };
const B115: Style = Style { weight: 600, ..T115 };
const TITLE: Style = Style { face: Display, size: 14.0, weight: 600, side: Left };
fn icon(size: f64) -> Style { Style { face: Icons, size, weight: 400, side: Middle } }

/// How far the page's own middle is from where a page of the usual width has it.
pub fn shift(p: &Page) -> f64 { (p.board.size().0 - OPEN.0) / 2.0 }
fn pencil(p: &Page) -> Box { crate::page::pencil(p) }
fn arrows(v: Box) -> [Box; 2] { [Box::new(v.x, 113.6, 30.4, 30.4), Box::new(v.x + v.w - 30.4, 113.6, 30.4, 30.4)] }

fn events(b: &Board) -> Vec<&Event> { b.meetings.upcoming(b.now).into_iter().filter(|e| !e.all_day).take(3).collect() }

/// What can be pressed on a card, measured from its left side.
fn on_card(f: &Fonts, p: &Page, w: Widget, wide: f64) -> Vec<(Spot, Box)> {
    let b = &p.board;
    let whole = Box::new(0.0, TOP, wide, b.view().h);
    let pill = |words: &str, y: f64, h: f64, s: Style| Box::new(14.4, y, f.width(words, Style { side: Middle, ..s }) + 22.4, h);
    match w {
        Widget::Weather => vec![(Spot::Sky, whole)],
        Widget::Prayer => vec![(Spot::To(Section::Prayer), whole)],
        Widget::Mirror => vec![(Spot::Mirror, whole), (Spot::Larger, Box::new(wide - 36.0, 54.4, 28.0, 28.0))],
        Widget::Next if !b.meetings.on() => vec![(Spot::To(Section::Calendar), pill("Connect a calendar", 80.0 + 16.0 * f.wrap(NEXT_OFF, SMALL12P, wide - 28.0, 3).len() as f64 + 7.2, 24.0, B115))],
        Widget::Next => events(b).first().filter(|e| e.join.is_some()).map(|_| (Spot::Join, pill("Join", 121.6, 24.0, B115))).into_iter().collect(),
        Widget::Due => {
            let rows = b.rows();
            if let Some((words, button)) = due_words(b, rows.len()) { return button.map(|s| (Spot::To(Section::Calendar), pill(s, 77.6 + 16.0 * f.wrap(words, SMALL12P, wide - 28.0, 3).len() as f64 + 8.0, 26.0, SMALL12))).into_iter().collect(); }
            rows.into_iter().take(3).enumerate().flat_map(|(n, i)| {
                let y = 77.6 + 36.8 * n as f64;
                let open = b.moodle.url.as_ref().is_some_and(|u| due::page_for(u, &b.dues[i]).is_some());
                [Some((Spot::DueTick(i), Box::new(10.4, y + 6.4, 24.0, 24.0))), open.then_some((Spot::DueOpen(i), Box::new(40.0, y + 2.4, wide - 54.4, 31.2)))]
            }).flatten().collect()
        }
        _ => vec![],
    }
}

const SMALL12P: Style = Style { size: 12.0, ..TYPED };
const NEXT_OFF: &str = "See your next meeting here, and join it with one click.";

/// Instead of rows: what to say, and the button under it.
fn due_words(b: &Board, rows: usize) -> Option<(&'static str, Option<&'static str>)> {
    if !b.moodle.on() { return Some(("What you have to hand in, from your university's Moodle.", Some("Connect Moodle"))); }
    if rows > 0 { return None; }
    if let Some(e) = b.moodle.error { return Some((e, Some("Settings"))); }
    (!b.moodle.loaded).then_some(("Loading…", None))
}

/// What can be pressed, and the part to draw again when the pointer comes or goes. What lies on top comes last.
pub fn places(f: &Fonts, p: &Page) -> Vec<(Spot, Box, Box)> {
    let near = |b: Box| Box::new(b.x - 3.0, b.y - 3.0, b.w + 6.0, b.h + 6.0);
    let (b, mut all) = (&p.board, vec![]);
    if let Some(e) = &b.edit {
        for t in &e.tiles {
            let [x, y, s] = t.now();
            let card = Box::new(SIDE + x, TOP + y, t.which.wide() * s, HIGH * s);
            all.push((Spot::Take(t.which), card, NOWHERE));
            if e.grab.is_none_or(|g| g.which != t.which || !g.moved) { let k = cross(card); all.push((Spot::Off(t.which), k, near(k))); }
        }
        for (w, k) in b.tray(f) { all.push((Spot::Lend(w), k, near(k))); }
        for (s, k) in b.answers() { all.push((s, k, near(k))); }
        return all;
    }
    if !b.large { all.push((Spot::Arrange, pencil(p), near(pencil(p)))); }
    let v = b.view();
    if b.shown.is_empty() { all.push((Spot::Arrange, v, NOWHERE)); }
    for (w, x, wide) in b.cards() {
        for (s, k) in on_card(f, p, w, wide) {
            let x = v.x + x - b.scroll + k.x;
            let (a, z) = (x.max(v.x), (x + k.w).min(v.x + v.w));
            if z - a < 1.0 { continue; }
            let seen = Box { x: a, w: z - a, ..k };
            all.push((s, seen, if matches!(s, Spot::Sky | Spot::Mirror | Spot::DueOpen(_)) || s == Spot::To(Section::Prayer) { NOWHERE } else { near(seen) }));
        }
    }
    let (l, r) = hints(b);
    for (on, k, s) in [(l, arrows(v)[0], Spot::Earlier), (r, arrows(v)[1], Spot::Further)] { if on { all.push((s, k, near(k))); } }
    all
}

/// The widget under the pointer: the right button leads to its settings.
fn hints(b: &Board) -> (bool, bool) { (b.scroll > 2.0, b.scroll < b.furthest() - 2.0) }
fn cross(card: Box) -> Box { Box::new(card.x + card.w - 16.8, card.y - 7.2, 24.0, 24.0) }

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink: Rgb, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let b = &p.board;
    let blue = p.tone().unwrap_or(BLUE);
    let button = |s: Spot, k: Box, sign: &str, size: f64, back: Option<(Rgb, f64)>, ink: Rgb| c.sized(at(k), p.pressed(s), &|| {
        if let Some(q) = back { c.fill(q.0, q.1, at(k), k.h / 2.0); }
        if p.over == Some(s) { c.fill(WHITE, HOVER, at(k), k.h / 2.0); }
        write(sign, icon(size), ink, k);
    });

    if let Some(e) = &b.edit {
        let row = Box::new(SIDE, TOP, b.room(), ROW);
        if b.row(e.grab.and_then(|g| g.slot)).is_empty() { c.dashed(DARK, at(row), 18.0); write("Drag a widget here", Style { side: Middle, ..SMALL12P }, GREY, row); }
        let held = e.grab.filter(|g| g.moved);
        if let Some(g) = held && let Some(s) = g.slot {
            let r = b.row(Some(s));
            let scale = b.fit(&r).0;
            let (w, h) = (g.which.wide() * scale, HIGH * scale);
            let k = at(Box::new(SIDE + b.at_slot(s) - w / 2.0, TOP + (ROW - h) / 2.0, w, h));
            c.fill(CARD, 1.0, k, 18.0 * scale);
            c.dashed(blue, k, 18.0 * scale);
        }
        let tile = |t: &Tile| {
            let ([x, y, s], w) = (t.now(), t.which.wide());
            let own = held.is_some_and(|g| g.which == t.which);
            // drawn at its usual size and made smaller around its middle
            let k = at(Box::new(SIDE + x + w * (s - 1.0) / 2.0, TOP + y + HIGH * (s - 1.0) / 2.0, w, HIGH));
            c.sized(k, s, &|| { card(c, f, p, t.which, k); c.dashed(if own { blue } else { DARK }, k, 18.0); });
            if !own { button(Spot::Off(t.which), cross(Box::new(SIDE + x, TOP + y, w * s, HIGH * s)), "\u{E711}", 10.0, Some((BUTTON, 1.0)), WHITE); }
        };
        for t in e.tiles.iter().filter(|t| held.is_none_or(|g| g.which != t.which)) { tile(t); }
        let chips = b.tray(f);
        let leaving = held.is_some_and(|g| !g.tray && g.slot.is_none());
        write(if leaving { "Let go to take it off the page" } else if chips.is_empty() { "Drag to move. Everything is on the page." } else { "Drag to move. Drag one up to add it, or click it." }, T115, if leaving { ORANGE } else { GREY }, Box::new(SIDE + 1.6, 192.8, b.room() - 1.6, 15.2));
        for (w, k) in chips {
            let s = Spot::Lend(w);
            c.sized(at(k), p.pressed(s), &|| c.dimmed(if held.is_some_and(|g| g.which == w) { 0.35 } else if p.over == Some(s) { 0.82 } else { 1.0 }, &|| {
                c.fill(WHITE, FILL1, at(k), k.h / 2.0);
                write(ALL[w as usize].2, icon(13.0), WHITE, Box::new(k.x + 11.2, k.y + 8.8, 13.6, 12.8));
                write(ALL[w as usize].3, SMALL12, WHITE, Box::new(k.x + 32.0, k.y + 7.2, k.w - 32.0, 16.0));
            }));
        }
        for ((s, k), words) in b.answers().into_iter().zip(["Cancel", "Done"]) {
            c.sized(at(k), p.pressed(s), &|| c.dimmed(if p.over == Some(s) { 0.82 } else { 1.0 }, &|| {
                if s == Spot::Keep { c.fill(blue, 1.0, at(k), k.h / 2.0); } else { c.fill(WHITE, FILL1, at(k), k.h / 2.0); }
                write(words, Style { side: Middle, ..SMALL12 }, WHITE, k);
            }));
        }
        if let Some(t) = held.and_then(|g| e.tiles.iter().find(|t| t.which == g.which)) { tile(t); }
        return;
    }

    if !b.large && p.flash.is_none() { c.bar.set(c.skin.titled()); button(Spot::Arrange, pencil(p), "\u{E70F}", 13.0, None, GREY); c.bar.set(false); }
    let v = b.view();
    if b.on_page().is_empty() { return write("No widgets yet. Click to choose some.", Style { side: Middle, ..SMALL12P }, GREY, Box::new(v.x, 120.0, v.w, 16.0)); }
    c.inside(at(v), &|| for (w, x, wide) in b.cards() {
        let k = Box::new(v.x + x - b.scroll, TOP, wide, v.h);
        if k.x < v.x + v.w && k.x + k.w > v.x { card(c, f, p, w, at(k)); }
    });
    let (l, r) = hints(b);
    let a = arrows(v);
    if l { c.shade_side(at(Box { w: FADE, ..v }), true); button(Spot::Earlier, a[0], "\u{E76B}", 12.0, Some((BUTTON, 1.0)), WHITE); }
    if r { c.shade_side(at(Box { x: v.x + v.w - FADE, w: FADE, ..v }), false); button(Spot::Further, a[1], "\u{E76C}", 12.0, Some((BUTTON, 1.0)), WHITE); }
}

/// One card, at its usual height. `k` is where it is in the window.
fn card(c: &Canvas, f: &Fonts, p: &Page, w: Widget, k: Box) {
    let b = &p.board;
    let at = |x: f64, y: f64, w: f64, h: f64| Box::new(k.x + x, k.y - TOP + y, w, h);
    let write = |s: &str, style, ink: Rgb, at| { let _ = f.write(c, s, style, ink, at); };
    let blue = p.tone().unwrap_or(BLUE);
    let wide = k.w - 28.8;
    let edits = b.edit.is_some();
    c.fill(CARD, 1.0, k, 18.0);
    let caption = |s: &str| write(s, Style { size: 11.0, side: Left, ..SMALL }, GREY, at(14.4, 58.4, wide, 14.4));
    let pill = |s: Spot, back: (Rgb, f64), ink: Rgb, words: &str, style: Style| if let Some((_, q)) = on_card(f, p, w, k.w).into_iter().find(|o| o.0 == s) {
        let q = at(q.x, q.y, q.w, q.h);
        c.sized(q, if edits { 1.0 } else { p.pressed(s) }, &|| c.dimmed(if p.over == Some(s) { 0.82 } else { 1.0 }, &|| { c.fill(back.0, back.1, q, q.h / 2.0); write(words, Style { side: Middle, ..style }, ink, q); }));
    };
    match w {
        Widget::Weather => {
            caption("WEATHER");
            let (sign, temp, says, range) = match &b.sky {
                _ if !p.set.on(Item::Weather) => ("", "Off".into(), "Weather is off. Right-click to change it", String::new()),
                None => ("", "…".into(), b.city.as_ref().map_or("Finding your location", |c| &c.name), String::new()),
                Some(Err(e)) => ("", "—".into(), *e, String::new()),
                Some(Ok(s)) => { let (g, d) = sky::describe(s.code, s.day); (g, degrees(s.temp), d, format!("H {}  L {}", degrees(s.high), degrees(s.low))) }
            };
            let lines = f.wrap(says, B115, 85.6, 5).len() as f64;
            let y = 132.4 - (54.4 + 15.2 * lines) / 2.0;
            let x = if sign.is_empty() { 6.0 } else { let w = f.width(sign, Style { face: Symbol, size: 22.0, weight: 400, side: Left }); write(sign, Style { face: Symbol, size: 22.0, weight: 400, side: Left }, WHITE, at(14.4, y + 4.0, 40.0, 29.6)); w + 6.4 };
            write(&temp, Style { face: Display, size: 28.0, weight: 600, side: Left }, WHITE, at(14.4 + x, y, 90.0, 37.6));
            let h = f.lines(c, says, B115, WHITE, at(14.4, y + 39.6, 85.6, 0.0), 15.2, 5);
            write(&range, T115, GREY, at(14.4, y + 39.6 + h, 85.6, 15.2));
            if let (Some(Ok(s)), true) = (&b.sky, p.set.on(Item::Weather)) {
                for (i, d) in s.ahead.iter().take(5).enumerate() {
                    let y = 74.4 + 23.2 * i as f64;
                    write(&when::short_day(d.day), T115, GREY, at(108.0, y, 40.0, 15.2));
                    write(sky::describe(d.code, true).0, Style { face: Symbol, side: Middle, ..T115 }, WHITE, at(142.0, y, 22.0, 15.2));
                    write(&degrees(d.high), Style { side: Right, ..T115 }, WHITE, at(159.6, y, 30.0, 15.2));
                    write(&degrees(d.low), Style { side: Right, ..T115 }, GREY, at(182.0, y, 30.0, 15.2));
                }
            }
        }
        Widget::Pc => {
            caption("THIS PC");
            let n = &b.pulse;
            for (y, name, says, share) in [(82.4, "Processor", format!("{:.0}%", n.cpu * 100.0), n.cpu), (124.0, "Memory", format!("{:.1} GB", n.used), n.memory)] {
                write(name, T115, GREY, at(14.4, y, wide, 15.2));
                f.even(|| write(&says, Style { side: Right, ..B115 }, WHITE, at(14.4, y, wide, 15.2)));
                c.slider(at(14.4, y + 11.2, wide, 16.0), 4.0, share, None, false, false, false);
            }
            let (down, up) = n.net.map_or(("↓ —".into(), "↑ —".into()), |(d, u)| (format!("↓ {}/s", pulse::size(d)), format!("↑ {}/s", pulse::size(u))));
            f.even(|| { write(&down, T11, GREY, at(14.4, 169.6, wide, 14.4)); write(&up, T11, GREY, at(14.4, 184.0, wide, 14.4)); });
        }
        Widget::Mirror => {
            if let (Some(Sight::Live(s)), false) = (&b.mirror, edits) { c.film(&s.px, s.w, s.h, k, 18.0); } else {
                let words = match &b.mirror { _ if edits => HINT, None => HINT, Some(Sight::Failed(e)) => e, Some(Sight::Still) => "No live picture. Your camera may be covered or turned off.", _ => "Starting camera…" };
                let style = Style { side: Middle, ..T115 };
                let lines = f.wrap(words, style, k.w - 20.0, 5).len() as f64;
                let y = k.y + (k.h - 28.8 - 15.2 * lines) / 2.0;
                write("\u{E722}", icon(22.0), WHITE, Box::new(k.x, y, k.w, 22.4));
                f.lines(c, words, style, GREY, Box::new(k.x + 10.0, y + 28.8, k.w - 20.0, 0.0), 15.2, 5);
            }
            if !edits {
                let q = at(k.w - 36.0, 54.4, 28.0, 28.0);
                c.sized(q, p.pressed(Spot::Larger), &|| { c.fill([0.0; 3], 0.55, q, 14.0); if p.over == Some(Spot::Larger) { c.fill(WHITE, HOVER, q, 14.0); } write(if b.large { "\u{E73F}" } else { "\u{E740}" }, icon(12.0), ON_COLOUR, q); });
            }
        }
        Widget::Next => {
            caption("UP NEXT");
            if !b.meetings.on() {
                f.lines(c, NEXT_OFF, SMALL12P, GREY, at(14.4, 80.0, k.w - 28.0, 0.0), 16.0, 3);
                return pill(Spot::To(Section::Calendar), (WHITE, FILL1), WHITE, "Connect a calendar", B115);
            }
            let all = events(b);
            let Some(e) = all.first() else {
                let fine = b.meetings.loaded && b.meetings.error.is_none();
                write(b.meetings.error.unwrap_or(if fine { "Nothing coming up" } else { "Loading…" }), Style { size: 13.0, ..TITLE }, WHITE, at(14.4, 80.0, wide, 17.6));
                if fine { write(&b.meetings.upcoming(b.now).first().map_or("in the next week".into(), |e| format!("Today: {}", e.title)), T115, GREY, at(14.4, 99.2, wide, 15.2)); }
                return;
            };
            write(&e.title, TITLE, WHITE, at(14.4, 80.0, wide, 18.4));
            let place = e.place.lines().next().filter(|_| !e.place.contains("://")).map(|l| l.trim()).filter(|l| !l.is_empty()).map_or(String::new(), |l| format!(", {l}"));
            write(&(when_text(e, b.now) + &place), T115, if e.start - b.now < 900 { RED } else { GREY }, at(14.4, 99.2, wide, 15.2));
            pill(Spot::Join, (GREEN, 1.0), [0.0; 3], "Join", B115);
            for (i, e) in all[1..].iter().enumerate() { write(&format!("{}  {}", when_text(e, b.now), e.title), T115, GREY, at(14.4, if all[0].join.is_some() { 154.4 } else { 123.2 } + 18.4 * i as f64, wide, 15.2)); }
        }
        Widget::Due => {
            caption("DEADLINES");
            let rows = b.rows();
            if let Some((words, _)) = due_words(b, rows.len()) {
                f.lines(c, words, SMALL12P, GREY, at(14.4, 77.6, k.w - 28.0, 0.0), 16.0, 3);
                return pill(Spot::To(Section::Calendar), (WHITE, FILL1), WHITE, if b.moodle.on() { "Settings" } else { "Connect Moodle" }, SMALL12);
            }
            if rows.is_empty() { write("Nothing to hand in", TITLE, WHITE, at(14.4, 77.6, wide, 18.4)); return write("in the next 60 days", T115, GREY, at(14.4, 96.0, wide, 15.2)); }
            if rows.len() > 3 { write(&format!("{} more", rows.len() - 3), Style { side: Right, ..T11 }, GREY, at(14.4, 58.4, wide, 14.4)); }
            for (n, &i) in rows.iter().take(3).enumerate() {
                let (d, y, s) = (&b.dues[i], 77.6 + 36.8 * n as f64, Spot::DueTick(i));
                let q = at(10.4, y + 6.4, 24.0, 24.0);
                c.sized(q, if edits { 1.0 } else { p.pressed(s) }, &|| { if p.over == Some(s) { c.fill(WHITE, HOVER, q, 12.0); } write(if d.done { "\u{E73E}" } else { "\u{EA3A}" }, icon(15.0), if d.done { GREEN } else { DARK }, q); });
                let (title, bold) = (at(40.0, y + 2.4, k.w - 54.4, 16.8), Style { weight: 600, ..TYPED });
                if d.done { let _ = f.crossed(c, &d.title, bold, DARK, title); } else { write(&d.title, bold, WHITE, title); }
                write(&due_line(d, b.now), T11, if d.done || d.at <= b.now { GREY } else { due_colour(d, b.now).unwrap_or(GREY) }, at(40.0, y + 19.2, k.w - 54.4, 14.4));
            }
        }
        Widget::Prayer => {
            caption("PRAYER");
            let on = b.praying.is_some();
            let next = b.next.next.filter(|_| on);
            let (name, time, left) = match next { Some(n) => { let (here, t) = clock_of(n.at); (prayer::name(n.i, here), t, prayer::until(n.at - b.utc)) } None if on => ("—", String::new(), "The sun doesn't rise or set there today".into()), None => ("", String::new(), "Click to choose your city".into()) };
            let room = if next.is_some() { 119.2 } else { 203.2 };
            let y = 132.4 - (46.4 + 15.2 * f.wrap(&left, B115, room, 3).len() as f64) / 2.0;
            write(name, Style { face: Display, size: 19.0, weight: 600, side: Left }, WHITE, at(14.4, y, room, 25.6));
            write(&time, TYPED, GREY, at(14.4, y + 26.4, room, 16.8));
            f.lines(c, &left, B115, if next.is_some() { blue } else { GREY }, at(14.4, y + 46.4, room, 0.0), 15.2, 3);
            if let (Some(n), Some(today)) = (next, b.next.today) {
                for (i, t) in today.into_iter().enumerate() {
                    let (here, says) = clock_of(t);
                    let (y, own, past) = (74.4 + 23.2 * i as f64, t == n.at, t < n.at);
                    let style = if own { B115 } else { T115 };
                    write(prayer::name(i, here), style, if own { blue } else if past { DARK } else { GREY }, at(133.6, y, 60.0, 15.2));
                    write(&says, Style { side: Right, ..style }, if own { blue } else if past { DARK } else { WHITE }, at(158.4, y, 60.0, 15.2));
                }
            }
        }
        Widget::Usage => {
            caption("CLAUDE CODE");
            let (today, note) = match &b.used { None => ("…".into(), "Counting your week".into()), Some(u) if !u.found => ("—".into(), "Claude Code isn't used on this PC".into()), Some(u) => (usage::short(u.days[usage::DAYS - 1]), format!("tokens today, {} in the last 5 hours", usage::short(u.five))) };
            write(&today, Style { face: Display, size: 26.0, weight: 600, side: Left }, WHITE, at(14.4, 76.8, wide, 34.4));
            f.lines(c, &note, T11, GREY, at(14.4, 108.8, wide, 0.0), 14.8, 2);
            if let Some(u) = b.used.as_ref().filter(|u| u.found) {
                let (most, step) = (u.days.iter().max().copied().unwrap_or(0).max(1) as f64, (wide + 4.0) / usage::DAYS as f64);
                for (i, d) in u.days.iter().enumerate() { let h = (36.0 * *d as f64 / most).max(3.2); c.fill(if i + 1 == usage::DAYS { blue } else { DARK }, 1.0, at(14.4 + step * i as f64, 198.4 - h, step - 4.0, h), 3.0_f64.min(h / 2.0)); }
            }
        }
        Widget::Battery => {
            write("BATTERY", Style { size: 11.0, side: Left, ..SMALL }, GREY, at(12.8, 58.4, k.w - 25.6, 14.4));
            let says = b.battery.says();
            let lines = f.wrap(&says, T11, k.w - 25.6, 4).len() as f64;
            let y = 133.6 - (52.8 + 14.4 * lines) / 2.0 + if b.battery.level.is_none() { -10.0 } else { 0.0 };
            if let Some(l) = b.battery.level { battery(c, at(12.8, y, 33.6, 16.8), l, b.battery.charging); }
            write(&b.battery.level.map_or("AC".into(), |l| format!("{:.0}%", l * 100.0)), Style { face: Display, size: 24.0, weight: 600, side: Left }, WHITE, at(12.8, y + 20.0, k.w - 25.6, 32.0));
            f.lines(c, &says, T11, GREY, at(12.8, y + 52.8, k.w - 25.6, 0.0), 14.4, 4);
        }
    }
}

const HINT: &str = "Mirror\nClick to check your look";
pub fn degrees(v: f64) -> String { format!("{:.0}°", v.round_ties_even() + 0.0) }

/// A battery lying on its side, filled as far as it is.
pub fn battery(c: &Canvas, k: Box, level: f64, charging: bool) {
    let (w, h) = (k.w, k.h);
    let at = |x: f64, y: f64, w: f64, h: f64| Box::new(k.x + x, k.y + y, w, h);
    let (nub, thick, r) = (w * 0.07, (h * 0.09).max(1.0), h * 0.28);
    let body = w - nub - 1.0;
    c.line(WHITE, 0.55, thick, at(thick / 2.0, thick / 2.0, body - thick, h - thick), r);
    c.fill(WHITE, 0.55, at(body + 0.5, h * 0.32, nub, h * 0.36), nub / 2.0);
    let pad = thick + h * 0.09;
    let ink = if charging { GREEN } else if level <= 0.2 { RED } else { WHITE };
    if level > 0.0 { c.fill(ink, 1.0, at(pad, pad, ((body - 2.0 * pad) * level).max(1.5), h - 2.0 * pad), r * 0.6); }
    if charging {
        let (x, y, s) = (k.x + body / 2.0, k.y + h / 2.0, h * 0.5);
        c.corners(&[(0.15, -1.0), (-0.45, 0.12), (-0.02, 0.12), (-0.15, 1.0), (0.45, -0.12), (0.02, -0.12)].map(|q| (x + q.0 * s, y + q.1 * s)), h * 0.06);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonts() -> Fonts { Fonts::new(1.25).unwrap() }
    fn all() -> Board { Board { shown: ALL.iter().map(|a| a.0).collect(), scale: 1.25, still: true, ..Default::default() } }

    #[test]
    fn the_page_grows_for_four_and_then_scrolls() {
        for (i, a) in ALL.iter().enumerate() { assert_eq!(a.0 as usize, i); }
        let mut b = Board { scale: 1.25, still: true, ..Default::default() };
        assert_eq!(b.size(), (640.0, 228.0));
        let c = b.cards();
        assert!((c[2].1 + c[2].2 - 596.0).abs() < 1.0 && c[0].2 <= 226.0 && c[2].2 > 200.0); // the mirror takes what is left
        b.shown.push(Widget::Next);
        assert_eq!(b.size().0, 784.0);
        b.screen = 700.0;
        assert_eq!(b.size().0, 660.0);
        let mut b = all();
        assert_eq!((b.size().0, b.has(Widget::Due)), (804.0, true));
        assert!((b.furthest() - 744.8).abs() < 2.0, "{}", b.furthest());
        b.arrow(true);
        assert!(b.scroll > 0.0);
        let first = b.scroll;
        b.arrow(false);
        assert!(b.scroll < first);
        assert!(b.scroll_to(9999.0, false) && b.scroll == b.furthest() && !b.scroll_to(9999.0, false));
        b.large = true;
        assert_eq!((b.size(), b.cards().len(), b.has(Widget::Due)), ((640.0, 400.0), 1, false));
    }

    #[test]
    fn the_order_is_kept() {
        let mut b = all();
        let s = b.save();
        b.load(&format!("due\nnonsense\ndue\n\n{s}"));
        assert_eq!((b.shown[0], b.shown.len()), (Widget::Due, 8));
        b.load("");
        assert!(b.shown.is_empty() && b.size().0 == 640.0 && b.furthest() == 0.0);
    }

    #[test]
    fn they_are_moved_added_and_taken_off() {
        let f = fonts();
        let mut b = Board { scale: 1.25, still: true, ..Default::default() };
        b.arrange(&f);
        assert_eq!(b.size(), (804.0, 272.0));
        let middle = |b: &Board, w: Widget| { let t = b.edit.as_ref().unwrap().tiles.iter().find(|t| t.which == w).unwrap().now(); (SIDE + t[0] + w.wide() * t[2] / 2.0, TOP + t[1] + 60.0) };
        // the first to the end
        let (from, to) = (middle(&b, Widget::Weather), middle(&b, Widget::Mirror));
        b.take(Widget::Weather, false, from);
        assert!(!b.carry(&f, (from.0 + 2.0, from.1)) && b.carry(&f, (to.0 + 60.0, to.1)));
        b.drop_it(&f, false);
        assert_eq!(b.edit.as_ref().unwrap().order, [Widget::Pc, Widget::Mirror, Widget::Weather]);
        // a click on one below adds it, a drag puts it where you like
        let chip = |b: &Board, w: Widget| b.tray(&f).into_iter().find(|t| t.0 == w).map(|t| (t.1.x + 9.0, t.1.y + 9.0)).unwrap();
        let k = chip(&b, Widget::Due);
        b.take(Widget::Due, true, k);
        b.drop_it(&f, false);
        let k = chip(&b, Widget::Battery);
        b.take(Widget::Battery, true, k);
        let first = middle(&b, Widget::Pc);
        b.carry(&f, (first.0 - 60.0, first.1));
        b.drop_it(&f, false);
        assert_eq!(b.edit.as_ref().unwrap().order, [Widget::Battery, Widget::Pc, Widget::Mirror, Widget::Weather, Widget::Due]);
        // down and out, once lost and once for real
        for (lost, left) in [(true, 5), (false, 4)] {
            let m = middle(&b, Widget::Mirror);
            b.take(Widget::Mirror, false, m);
            b.carry(&f, (m.0, 240.0));
            b.drop_it(&f, lost);
            assert_eq!(b.edit.as_ref().unwrap().order.len(), left);
        }
        b.off(&f, Widget::Pc);
        assert!(b.arranged(true) && b.shown == [Widget::Battery, Widget::Weather, Widget::Due]);
        b.arrange(&f);
        b.off(&f, Widget::Due);
        assert!(!b.arranged(false) && b.shown.len() == 3);
        b.shown.clear();
        b.arrange(&f);
        assert_eq!(b.size().1, 308.0); // two lines
    }

    #[test]
    fn deadlines_in_order_and_ticked() {
        let now = 155_000 * 86400 + 12 * 3600;
        let d = |id: &str, at: i64| Due { id: id.into(), title: id.into(), at, ..Default::default() };
        let mut b = Board { now, dues: vec![d("late", now - 3600), d("gone", now - 90000), d("far", now + 5 * 86400), d("near", now + 3600)], ..Default::default() };
        assert!(b.rows().is_empty());
        b.moodle.follow(Some("https://x/calendar/export_execute.php?a".into()));
        assert_eq!(b.rows(), [0, 3, 2]);
        assert_eq!((b.coming(18).unwrap().0, due_colour(&b.dues[2], now), due_colour(&b.dues[3], now)), (now + 3600, None, Some(RED)));
        b.finish(3, true);
        assert_eq!(b.rows(), [0, 3, 2]); // it stays a moment
        assert!(b.coming(18).is_none() && due_line(&b.dues[0], now).starts_with("Was due today"));
        b.finish(3, false);
        assert!(!b.dues[3].done && b.just.is_empty());
    }

    #[test]
    fn everything_to_press_is_on_the_page() {
        let f = fonts();
        let mut p = Page { tab: crate::page::Tab::Widgets, board: all(), ..Default::default() };
        for scroll in [0.0, 300.0, 9999.0] {
            p.board.scroll_to(scroll, false);
            for (s, b, _) in places(&f, &p) { assert!(b.x >= 22.0 && b.x + b.w <= p.size().0 - 21.0 && b.w > 0.0, "{s:?}"); }
        }
        p.board.arrange(&f);
        assert!(places(&f, &p).iter().filter(|s| matches!(s.0, Spot::Off(_))).count() == 8);
    }
}
