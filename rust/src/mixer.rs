//! The sound page: how loud, how bright, where the sound goes, and each app. Places are in points from the page's top left,
//! as the C# island lays them out.

use crate::colour::{Rgb, WHITE};
use crate::draw::{Box, Canvas};
use crate::options::CARD;
use crate::page::{Page, Spot, GREY};
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::timers::{FILL2, HOVER};
use crate::volume::Do;

/// Everything on the page.
pub const ALL: Box = Box::new(20.0, 44.0, 602.0, 168.0);
const MUTE: Box = Box::new(24.8, 46.4, 25.6, 25.6);
const DEVICE: Box = Box::new(52.8, 46.4, 142.4, 25.6);
const MASTER: Box = Box::new(203.2, 50.4, 376.0, 17.6);
const BRIGHT: Box = Box::new(203.2, 80.0, 376.0, 17.6);
const ROW: f64 = 30.4;

const NAME: Style = Style { face: Text, size: 12.0, weight: 400, side: Left };
const STRONG: Style = Style { weight: 600, ..NAME };
const SIGN: Style = Style { face: Icons, size: 12.0, weight: 400, side: Middle };

fn card(p: &Page) -> Box { let y = if p.mix.bright.is_some() { 105.6 } else { 80.0 }; Box::new(22.4, y, 596.0, 210.4 - y) }
fn view(p: &Page) -> Box { let c = card(p); Box::new(32.0, c.y + 6.4, 576.0, c.h - 12.0) }
fn rows(p: &Page) -> usize { p.mix.outputs.as_ref().map_or_else(|| p.mix.apps.as_ref().map_or(0, |a| a.len()), |o| o.len()) }
pub fn furthest(p: &Page) -> f64 { (rows(p) as f64 * ROW - view(p).h).max(0.0) }
fn row(p: &Page, i: usize) -> f64 { view(p).y + i as f64 * ROW - p.mix_scroll }
fn seen(p: &Page, i: usize) -> bool { let (v, y) = (view(p), row(p, i)); y + ROW > v.y + 1.0 && y < v.y + v.h - 1.0 }

fn slider(p: &Page, s: Spot) -> Box { match s { Spot::Master => MASTER, Spot::Bright => BRIGHT, Spot::App(i) => Box::new(208.0, row(p, i) + 7.2, 366.0, 16.0), _ => MASTER } }

/// How far along a slider the pointer is.
pub fn along(p: &Page, s: Spot, x: f64) -> f64 { let b = slider(p, s); ((x - b.x) / b.w).clamp(0.0, 1.0) }
pub fn order(s: Spot, v: f64) -> Do { match s { Spot::Bright => Do::Bright(v), Spot::App(i) => Do::App(i, v), _ => Do::Volume(v) } }

/// What can be pressed. What lies on top comes last.
pub fn places(p: &Page) -> Vec<(Spot, Box)> {
    if !p.mix.known { return vec![]; }
    let v = view(p);
    let fits = |b: Box| { let (top, low) = (b.y.max(v.y), (b.y + b.h).min(v.y + v.h)); (low > top).then_some(Box { y: top, h: low - top, ..b }) };
    let mut all = vec![(Spot::Mute, MUTE), (Spot::Device, DEVICE), (Spot::Master, MASTER)];
    if p.mix.bright.is_some() { all.push((Spot::Bright, BRIGHT)); }
    let list = (0..rows(p)).filter(|i| seen(p, *i));
    if p.mix.outputs.is_some() { all.extend(list.filter_map(|i| fits(Box { y: row(p, i), h: ROW, ..v }).map(|b| (Spot::Output(i), b)))); }
    else { all.extend(list.flat_map(|i| [(Spot::App(i), slider(p, Spot::App(i))), (Spot::Hush(i), Box::new(582.4, row(p, i) + 2.4, 25.6, 25.6))]).filter_map(|(s, b)| fits(b).map(|b| (s, b)))); }
    all
}

pub fn loud(v: f64, muted: bool) -> &'static str { if muted || v <= 0.001 { "\u{E74F}" } else if v < 0.34 { "\u{E993}" } else if v < 0.67 { "\u{E994}" } else { "\u{E995}" } }

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink: Rgb, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let m = &p.mix;
    if m.name.is_empty() { return; } // the first look takes a moment
    let held = |s: Spot, v: f64| p.level.filter(|l| l.0 == s).map_or(v, |l| l.1);
    let bar = |s: Spot, v: f64, tall: f64| {
        let b = at(slider(p, s));
        c.slider(b, tall, v, None, p.over == Some(s) || p.level.is_some_and(|l| l.0 == s), true, false);
    };
    let icon = |s: Spot, b: Box, sign: &str, size: f64| c.sized(at(b), p.pressed(s), &|| {
        if p.over == Some(s) { c.fill(WHITE, HOVER, at(b), b.h / 2.0); }
        write(sign, Style { size, ..SIGN }, WHITE, b);
    });
    let percent = |v: f64| format!("{}%", (v * 100.0).round_ties_even());
    let number = Style { side: Right, ..NAME };

    let (v, dragged) = (held(Spot::Master, m.volume), p.level.is_some_and(|l| l.0 == Spot::Master));
    let quiet = m.muted && !dragged;
    icon(Spot::Mute, MUTE, loud(v, quiet), 14.0);
    if p.over == Some(Spot::Device) { c.fill(WHITE, FILL2, at(DEVICE), 8.0); }
    write(&m.name, STRONG, WHITE, Box::new(59.2, 51.2, 119.2, 16.0));
    write(if m.outputs.is_some() { "\u{E70E}" } else { "\u{E70D}" }, Style { size: 9.0, ..SIGN }, GREY, Box::new(183.2, 55.2, 8.8, 8.8));
    bar(Spot::Master, v, 8.0);
    f.even(|| write(&if quiet { "Muted".into() } else { percent(v) }, number, GREY, Box::new(573.2, 51.2, 46.0, 16.0)));
    if let Some(b) = m.bright {
        let v = held(Spot::Bright, b);
        write("\u{E706}", Style { size: 14.0, ..SIGN }, WHITE, Box::new(30.4, 81.6, 14.4, 14.4));
        write("Brightness", STRONG, WHITE, Box::new(59.2, 80.8, 134.4, 16.0));
        bar(Spot::Bright, v, 8.0);
        f.even(|| write(&percent(v), number, GREY, Box::new(573.2, 80.8, 46.0, 16.0)));
    }

    c.fill(CARD, 1.0, at(card(p)), 14.0);
    let view = view(p);
    let says = |s: &str| write(s, Style { size: 11.5, ..NAME }, GREY, Box::new(34.0, view.y + 6.4, 500.0, 15.2));
    c.inside(at(view), &|| {
        if let Some(outputs) = &m.outputs {
            if outputs.is_empty() { says("No speakers or headphones found"); }
            for (i, o) in outputs.iter().enumerate().filter(|(i, _)| seen(p, *i)) {
                let y = row(p, i);
                if p.over == Some(Spot::Output(i)) { c.fill(WHITE, FILL2, at(Box { y, h: ROW, ..view }), 9.0); }
                write("\u{E7F5}", Style { size: 13.0, side: Left, ..SIGN }, WHITE, Box::new(38.4, y + 8.8, 28.0, 12.8));
                write(&o.name, Style { size: 12.5, ..if o.current { STRONG } else { NAME } }, WHITE, Box::new(66.4, y + 6.4, 515.2, 16.8));
                if o.current || m.refused == Some(i) { write(if o.current { "\u{E73E}" } else { "\u{E7BA}" }, SIGN, WHITE, Box::new(589.6, y + 9.6, 12.0, 12.0)); }
            }
            return;
        }
        let Some(apps) = &m.apps else { return };
        if apps.is_empty() { says("No apps are playing sound"); }
        for (i, a) in apps.iter().enumerate().filter(|(i, _)| seen(p, *i)) {
            let y = row(p, i);
            if let Some(px) = &a.icon { c.stamp(px, crate::volume::ICON, at(Box::new(32.0, y + 6.4, 18.0, 18.0))); } else { write("\u{E7F5}", SIGN, GREY, Box::new(32.0, y + 9.6, 12.0, 12.0)); }
            write(&a.name, NAME, WHITE, Box::new(59.2, y + 7.2, 138.4, 16.0));
            c.as_one(if a.muted { 0.4 } else { 1.0 }, &|| bar(Spot::App(i), held(Spot::App(i), a.volume), 6.0));
            icon(Spot::Hush(i), Box::new(582.4, y + 2.4, 25.6, 25.6), if a.muted { "\u{E74F}" } else { "\u{E767}" }, 12.0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::volume::App;

    #[test]
    fn everything_can_be_pressed_where_it_is() {
        let mut p = Page::default();
        assert!(places(&p).is_empty()); // nothing is known yet
        p.mix.known = true;
        p.mix.apps = Some(vec![App::default(); 6]);
        p.mix.bright = Some(0.5);
        let hit = |p: &Page, x, y| places(p).into_iter().rev().find(|b| b.1.holds((x, y))).map(|b| b.0);
        assert_eq!([hit(&p, 36.0, 58.0), hit(&p, 100.0, 58.0), hit(&p, 300.0, 58.0), hit(&p, 300.0, 90.0), hit(&p, 300.0, 127.0), hit(&p, 595.0, 157.0), hit(&p, 300.0, 208.0)],
            [Some(Spot::Mute), Some(Spot::Device), Some(Spot::Master), Some(Spot::Bright), Some(Spot::App(0)), Some(Spot::Hush(1)), None]);
        assert!((furthest(&p) - (182.4 - 92.8)).abs() < 1e-6);
        p.mix_scroll = furthest(&p);
        assert_eq!(hit(&p, 300.0, 190.0), Some(Spot::App(5)));
        p.mix.bright = None;
        p.mix_scroll = 0.0;
        assert_eq!((hit(&p, 300.0, 101.0), along(&p, Spot::Master, 391.2), along(&p, Spot::App(0), -9.0)), (Some(Spot::App(0)), 0.5, 0.0));
        p.mix.outputs = Some(vec![Default::default(); 2]);
        assert_eq!((hit(&p, 300.0, 100.0), hit(&p, 300.0, 160.0), furthest(&p)), (Some(Spot::Output(0)), None, 0.0));
    }
}
