//! The teleprompter: rolls your note past at the top of the screen, right under the camera, so that you look at people while you
//! read. Places are in points from the page's top left, as the C# island lays them out.

use crate::asks::{icon, pill};
use crate::colour::WHITE;
use crate::draw::{Box, Canvas};
use crate::field::Field;
use crate::page::{Page, Spot, GREY};
use crate::settings::{Item, Settings};
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::timers::{BUTTON, GREEN, SMALL, TYPED};
use std::time::{Duration, Instant};

pub const SIZE: (f64, f64) = (620.0, 176.0);
const VIEW: Box = Box::new(35.2, 8.0, 568.0, 128.0);
/// The same with room for a pixel more, without the island's round corners.
pub const PART: Box = Box::new(34.0, 8.0, 570.4, 128.0);
/// The first line starts just under the camera, inside the clear part.
const BEGINS: f64 = 18.0;
/// A moment to look up before it rolls.
const WAITS: Duration = Duration::from_millis(1500);

pub struct Roll { pub on: bool, pub runs: bool, pub y: f64, pub text: Field, pub last: Instant, pub starts: Option<Instant> }
impl Default for Roll { fn default() -> Self { Self { on: false, runs: false, y: 0.0, text: Field::sized(20000, true), last: Instant::now(), starts: None } } }

pub fn style(s: &Settings) -> Style { Style { face: Display, size: s.get(Item::PrompterSize) as f64, weight: 600, side: Middle } }
fn high(f: &Fonts, p: &Page) -> f64 { f.high(&p.roll.text, style(&p.set), VIEW.w).0 }
/// The last line stays where it can be read.
fn end(f: &Fonts, p: &Page) -> f64 { (style(&p.set).size * 1.4 - high(f, p)).min(0.0) }

impl Roll {
    pub fn start(&mut self, note: &str) {
        self.text.fill(note.trim());
        (self.on, self.runs, self.y, self.starts) = (true, false, 0.0, Some(Instant::now() + WAITS));
    }
    pub fn run(&mut self, on: bool) { (self.runs, self.last, self.starts) = (on && self.on, Instant::now(), None); }
}

pub fn to(f: &Fonts, p: &mut Page, y: f64) -> bool { let y = y.clamp(end(f, p), 0.0); std::mem::replace(&mut p.roll.y, y) != y }

/// A step on its way. True when it moved.
pub fn step(f: &Fonts, p: &mut Page) -> bool {
    if p.roll.starts.is_some_and(|t| Instant::now() >= t) { p.roll.run(p.roll.y == 0.0); return true; }
    if !p.roll.runs { return false; }
    let passed = std::mem::replace(&mut p.roll.last, Instant::now()).elapsed().as_secs_f64().min(0.1);
    to(f, p, p.roll.y - p.set.get(Item::PrompterSpeed) as f64 * passed);
    if p.roll.y <= end(f, p) { p.roll.run(false); }
    true
}

/// Other letters, at the same place in the text.
pub fn letters(f: &Fonts, p: &mut Page, size: i64) {
    let at = p.roll.y / high(f, p).max(1.0);
    p.set.set(Item::PrompterSize, size);
    let y = at * high(f, p);
    to(f, p, y);
}

fn hides(p: &Page) -> &'static str { if p.set.on(Item::Capture) { "Hidden when sharing" } else { "Seen when sharing" } }

pub fn places(f: &Fonts, p: &Page) -> Vec<(Spot, Box)> {
    let w = f.width(hides(p), SMALL) + 22.4;
    vec![(Spot::RollText, Box { x: 10.0, y: 0.0, w: 620.0, h: 136.0 }), (Spot::RollPlay, Box::new(27.2, 139.2, 28.0, 28.0)), (Spot::RollBack, Box::new(55.2, 139.2, 28.0, 28.0)), (Spot::Slower, Box::new(92.8, 140.0, 25.6, 25.6)), (Spot::Faster, Box::new(156.8, 140.0, 25.6, 25.6)), (Spot::Smaller, Box::new(192.0, 140.0, 25.6, 25.6)), (Spot::Bigger, Box::new(244.0, 140.0, 25.6, 25.6)), (Spot::RollHide, Box::new(576.8 - w, 140.8, w, 24.0)), (Spot::RollClose, Box::new(583.2, 139.2, 28.0, 28.0))]
}

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let _ = f.note(c, &p.roll.text, style(&p.set), WHITE, WHITE, at(VIEW), -(p.roll.y + BEGINS));
    c.veil_down(at(Box { x: PART.x, w: PART.w, h: VIEW.h * 0.22, ..VIEW }), 0.75, 0.0);
    c.veil_down(at(Box { x: PART.x, w: PART.w, y: VIEW.y + VIEW.h * 0.6, h: VIEW.h * 0.4 }), 0.0, 0.875);
    let small = Style { size: 11.5, side: Middle, ..TYPED };
    for (t, x, w) in [("Speed", 116.0, 43.2), ("Size", 215.2, 31.2)] { let _ = f.write(c, t, small, GREY, at(Box::new(x, 145.6, w, 15.2))); }
    for (s, b) in places(f, p) {
        let (sign, size) = match s {
            Spot::RollPlay => (if p.roll.runs { "\u{E769}" } else { "\u{E768}" }, 13.0),
            Spot::RollBack => ("\u{E892}", 12.0),
            Spot::Slower | Spot::Smaller => ("\u{E738}", 10.0),
            Spot::Faster | Spot::Bigger => ("\u{E710}", 10.0),
            Spot::RollClose => ("\u{E711}", 11.0),
            Spot::RollHide => { pill(c, f, p, s, b, hides(p), SMALL, (BUTTON, 1.0), if p.set.on(Item::Capture) { GREEN } else { WHITE }, true); continue; }
            _ => continue,
        };
        icon(c, f, p, s, b, sign, size, WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_rolls_to_the_last_line_and_stops() {
        let f = Fonts::new(1.25).unwrap();
        let mut p = Page::default();
        p.roll.start(" one\ntwo\nthree\nfour\nfive\nsix ");
        assert_eq!((f.high(&p.roll.text, style(&p.set), 568.0), end(&f, &p)), ((192.0, 32.0), -158.4));
        assert!(!step(&f, &mut p) && p.roll.y == 0.0, "it waits first");
        p.roll.run(true);
        p.roll.last = Instant::now() - Duration::from_millis(50);
        assert!(step(&f, &mut p) && p.roll.y < -1.6 && p.roll.y > -3.5, "{}", p.roll.y);
        to(&f, &mut p, -96.0);
        letters(&f, &mut p, 44);
        assert_eq!((p.set.get(Item::PrompterSize), p.roll.y), (44, -(59.0 * 3.0)));
        to(&f, &mut p, -9999.0);
        assert!(step(&f, &mut p) && !p.roll.runs);
        p.roll.start("x");
        assert_eq!(end(&f, &p), 0.0);
    }
}
