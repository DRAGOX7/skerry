//! What sits beside your music: the calendar, a clock, the weather, your deadlines or the next prayer, and choosing one of them.
//! The same facts as the widgets, in less space. Places are in points from the page's top left, as the C# island lays them out.

use crate::skin::{Skin, ON_COLOUR};
use crate::colour::{Rgb, WHITE};
use crate::draw::{Box, Canvas};
use crate::options::Section;
use crate::page::{Page, Spot, Tab, DARK, GREY, NOWHERE};
use crate::settings::Item;
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::timers::{BLUE, FILL1, SMALL, TYPED};
use crate::widgets::{clock_of, degrees, due_colour, due_line, Widget};
use crate::{prayer, sky};

/// Its sign and its name, in the order of the setting.
pub const ALL: [(&str, &str); 5] = [("\u{E787}", "Calendar"), ("\u{E823}", "Clock"), ("\u{E753}", "Weather"), ("\u{E7BE}", "Deadlines"), ("\u{E708}", "Prayer times")];
pub const CLOCK: i64 = 1;
pub const WEATHER: i64 = 2;
pub const DUE: i64 = 3;
pub const PRAYER: i64 = 4;

/// You are choosing. `grab`: the one you hold, where you took hold of it and where it is now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Edit { pub pick: i64, pub grab: Option<Grab> }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Grab { pub which: usize, pub from: (f64, f64), pub at: (f64, f64), pub moved: bool }
impl Grab { pub fn over(&self) -> bool { self.moved && self.at.0 > HOST.x - 18.0 } }

/// What is beside the music now, also while you are choosing.
pub fn now(p: &Page) -> i64 { p.side.map_or(p.set.get(Item::Side), |e| e.pick) }

pub const HOST: Box = Box::new(468.0, 46.4, 150.4, 164.0);
/// All that changes while you choose.
pub const PART: Box = Box::new(18.0, 39.0, 612.0, 181.0);
const X: f64 = 469.6;
const WIDE: f64 = 148.8;
const MIDDLE: f64 = 128.4;
const EDGE: Box = Box::new(457.6, 40.0, 170.4, 178.4);
const DONE: Box = Box::new(22.4, 180.0, 60.8, 30.4);
const CANCEL: Box = Box::new(91.2, 180.0, 64.0, 30.4);
const NAME: Style = Style { size: 12.0, ..SMALL };
const HEAD: Style = Style { face: Display, size: 15.0, weight: 600, side: Left };

fn chips(f: &Fonts) -> Vec<Box> {
    let (mut x, mut y) = (22.4, 98.4);
    ALL.iter().map(|a| {
        let w = f.width(a.1, NAME) + 43.2;
        if x > 22.4 && x + w > 450.4 { (x, y) = (22.4, y + 36.8); }
        let b = Box::new(x, y, w, 30.4);
        x += w + 6.4;
        b
    }).collect()
}

pub fn places(f: &Fonts, p: &Page) -> Vec<(Spot, Box, Box)> {
    let near = |b: Box| Box::new(b.x - 3.0, b.y - 3.0, b.w + 6.0, b.h + 6.0);
    if p.side.is_none() {
        let s = match now(p) { WEATHER => Spot::Sky, DUE | PRAYER => Spot::SideOpen, _ => return vec![] };
        return vec![(s, HOST, NOWHERE)];
    }
    chips(f).into_iter().enumerate().map(|(i, b)| (Spot::SidePick(i), b, near(b))).chain([(Spot::SideDone, DONE, near(DONE)), (Spot::SideCancel, CANCEL, near(CANCEL))]).collect()
}

/// Where a click on it leads.
pub fn leads(p: &Page) -> Result<Tab, Section> {
    if now(p) == PRAYER { return Err(Section::Prayer); }
    if p.board.moodle.on() && p.board.shown.contains(&Widget::Due) { Ok(Tab::Widgets) } else { Err(Section::Calendar) }
}

/// Everything but the calendar, which the music page draws itself.
pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink: Rgb, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let (b, blue) = (&p.board, p.tone().unwrap_or(BLUE));
    match now(p) {
        CLOCK => {
            let y = MIDDLE - if p.coming.is_some() { 101.6 } else { 80.0 } / 2.0;
            let (style, ink) = p.clock_style(50.0, Left);
            let (style, b) = (Style { size: 50.0 * (62.0 / f.tall(style)).min(1.0), ..style }, Box::new(X - 1.6, y, WIDE + 20.0, 62.0));
            if c.skin == Skin::Neon { c.glowing(ink, 18.0, &|k| write(&p.when.time, style, k, b)); } else { write(&p.when.time, style, ink, b); }
            write(&p.when.date, Style { size: 13.0, ..TYPED }, GREY, Box::new(X, y + 62.4, WIDE, 17.6));
            if let Some((s, _)) = &p.coming { write(s, Style { size: 11.5, weight: 600, ..TYPED }, WHITE, Box::new(X, y + 86.4, WIDE, 15.2)); }
        }
        WEATHER => {
            let (sign, temp, says, range) = match &b.sky {
                _ if !p.set.on(Item::Weather) => ("", "Off".into(), "Weather is off. Right-click to change it", String::new()),
                None => ("", "…".into(), b.city.as_ref().map_or("Finding your location", |c| &c.name), String::new()),
                Some(Err(e)) => ("", "—".into(), *e, String::new()),
                Some(Ok(s)) => { let (g, d) = sky::describe(s.code, s.day); (g, degrees(s.temp), d, format!("H {}  L {}", degrees(s.high), degrees(s.low))) }
            };
            let bold = Style { size: 13.0, weight: 600, ..TYPED };
            let lines = f.wrap(says, bold, WIDE, 3).len() as f64;
            let y = MIDDLE - (73.6 + 17.2 * lines) / 2.0;
            let symbol = Style { face: Symbol, size: 28.0, weight: 400, side: Left };
            write(sign, symbol, WHITE, Box::new(X, y + 8.0, 60.0, 37.6));
            write(&temp, Style { face: Display, size: 40.0, weight: 300, side: Left }, WHITE, Box::new(X + if sign.is_empty() { 0.0 } else { f.width(sign, symbol) } + 8.0, y, 120.0, 53.6));
            f.lines(c, says, bold, WHITE, at(Box::new(X, y + 56.0, WIDE, 0.0)), 17.2, 3);
            write(&range, Style { size: 12.0, ..TYPED }, GREY, Box::new(X, y + 57.6 + 17.2 * lines, WIDE, 16.0));
        }
        DUE => {
            let rows = b.rows();
            let text = Style { size: 12.0, ..TYPED };
            if rows.is_empty() {
                let says = if !b.moodle.on() { "Click to connect your university's Moodle" } else { b.moodle.error.unwrap_or(if b.moodle.loaded { "Nothing to hand in" } else { "Loading…" }) };
                let y = MIDDLE - (27.2 + 16.0 * f.wrap(says, text, WIDE, 4).len() as f64) / 2.0;
                write("Deadlines", HEAD, WHITE, Box::new(X, y, WIDE, 20.0));
                f.lines(c, says, text, GREY, at(Box::new(X, y + 27.2, WIDE, 0.0)), 16.0, 4);
                return;
            }
            let n = rows.len().min(3) as f64;
            let y = MIDDLE - (27.2 + 31.2 * n + 7.2 * (n - 1.0)) / 2.0;
            write("Deadlines", HEAD, WHITE, Box::new(X, y, WIDE, 20.0));
            for (i, d) in rows.iter().take(3).map(|i| &b.dues[*i]).enumerate() {
                let y = y + 27.2 + 38.4 * i as f64;
                write(&d.title, Style { weight: 600, ..TYPED }, WHITE, Box::new(X, y, WIDE, 16.8));
                write(&due_line(d, b.now).split(" · ").next().unwrap_or(""), Style { size: 11.0, ..TYPED }, if d.at <= b.now { GREY } else { due_colour(d, b.now).unwrap_or(GREY) }, Box::new(X, y + 16.8, WIDE, 14.4));
            }
        }
        PRAYER => {
            let next = b.next.next.filter(|_| b.praying.is_some());
            let (name, time, says) = match next { Some(n) => { let (here, t) = clock_of(n.at); (prayer::name(n.i, here), t, prayer::until(n.at - b.utc)) } None if b.praying.is_some() => ("—", String::new(), "The sun doesn't rise or set there today".into()), None => ("", String::new(), "Click to choose your city".into()) };
            let bold = Style { weight: 600, ..TYPED };
            let y = MIDDLE - (65.6 + 16.8 * f.wrap(&says, bold, WIDE, 3).len() as f64) / 2.0;
            write(name, HEAD, WHITE, Box::new(X, y, WIDE, 20.0));
            write(&time, Style { face: Display, size: 34.0, weight: 300, side: Left }, WHITE, Box::new(X - 0.8, y + 20.0, WIDE, 45.6));
            f.lines(c, &says, bold, if next.is_some() { blue } else { GREY }, at(Box::new(X, y + 65.6, WIDE, 0.0)), 16.8, 3);
        }
        _ => {}
    }
}

/// The choice itself, in place of the music.
pub fn choose(c: &Canvas, f: &Fonts, p: &Page, e: &Edit) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink: Rgb, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let blue = p.tone().unwrap_or(BLUE);
    c.dashed(if e.grab.is_some_and(|g| g.over()) { blue } else { DARK }, at(EDGE), 18.0);
    write("Beside your music", Style { face: Display, size: 16.0, weight: 600, side: Left }, WHITE, Box::new(22.4, 46.4, 428.0, 21.6));
    write("Drag one across, or click it.", Style { size: 12.0, ..TYPED }, GREY, Box::new(22.4, 70.4, 428.0, 16.0));
    for (s, b, words) in [(Spot::SideDone, DONE, "Done"), (Spot::SideCancel, CANCEL, "Cancel")] {
        c.sized(at(b), p.pressed(s), &|| c.dimmed(if p.over == Some(s) { 0.82 } else { 1.0 }, &|| { if s == Spot::SideDone { c.fill(blue, 1.0, at(b), 15.2); } else { c.fill(WHITE, FILL1, at(b), 15.2); } write(words, NAME, if s == Spot::SideDone { ON_COLOUR } else { WHITE }, b); }));
    }
    let chip = |i: usize, b: Box| {
        let s = Spot::SidePick(i);
        c.sized(at(b), p.pressed(s), &|| c.dimmed(if p.over == Some(s) { 0.82 } else { 1.0 }, &|| {
            if i as i64 == e.pick { c.fill(blue, 1.0, at(b), 15.2); } else { c.fill([0.141; 3], 1.0, at(b), 15.2); }
            write(ALL[i].0, Style { face: Icons, size: 13.0, weight: 400, side: Middle }, WHITE, Box::new(b.x + 11.2, b.y + 8.8, 13.6, 12.8));
            write(ALL[i].1, Style { side: Left, ..NAME }, WHITE, Box::new(b.x + 32.0, b.y + 7.2, b.w - 32.0, 16.0));
        }));
    };
    let all = chips(f);
    let held = e.grab.filter(|g| g.moved);
    for (i, b) in all.iter().enumerate() { if held.is_none_or(|g| g.which != i) { chip(i, *b); } }
    if let Some(g) = held { let b = all[g.which]; chip(g.which, Box { x: b.x + g.at.0 - g.from.0, y: b.y + g.at.1 - g.from.1, ..b }); }
}
