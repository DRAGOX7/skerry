//! What coding agents show: their line on the closed island, what they ask you, and their page. Places are in points from the
//! page's top left, as the C# island lays them out.

use crate::agents::{Agents, Ask, Pill, Session, Shown, State, What};
use crate::colour::{Rgb, WHITE};
use crate::draw::{Box, Canvas};
use crate::field::leftwards;
use crate::options::CARD;
use crate::page::{clock, Page, Spot, DARK, GREY, NOWHERE};
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::timers::{BLUE, BUTTON, FIELD_FILL, FILL1, GREEN, HOVER, ORANGE, SMALL, TYPED};
use crate::when;

const BLACK: Rgb = [0.0; 3];
const RAISED: Rgb = [0.173, 0.173, 0.18];
const CHOSEN: Rgb = [0.149, 0.196, 0.247];
const STRONG: Style = Style { size: 12.0, ..SMALL };
const NAME: Style = Style { face: Text, size: 13.0, weight: 600, side: Left };
const THIN: Style = Style { size: 11.5, ..TYPED };
const ICON: Style = Style { face: Icons, size: 14.0, weight: 400, side: Middle };
pub const CODE: Style = Style { face: Mono, size: 11.5, weight: 400, side: Left };
const QUESTION: Style = Style { face: Display, size: 15.0, weight: 600, side: Left };

fn near(b: Box) -> Box { Box::new(b.x - 3.0, b.y - 3.0, b.w + 6.0, b.h + 6.0) }
fn turned(s: &str) -> bool { leftwards(&s.encode_utf16().collect::<Vec<_>>()) }
fn way(s: &str, style: Style) -> Style { if turned(s) { Style { side: Right, ..style } } else { style } }

/// A button with words.
pub fn pill(c: &Canvas, f: &Fonts, p: &Page, s: Spot, b: Box, words: &str, style: Style, back: (Rgb, f64), ink: Rgb, can: bool) {
    let own = Box { x: b.x + c.edge(), ..b };
    c.sized(own, p.pressed(s), &|| c.as_one(if !can { 0.35 } else if p.over == Some(s) { 0.82 } else { 1.0 }, &|| {
        if back.1 > 0.0 { c.fill(back.0, back.1, own, b.h / 2.0); }
        let _ = f.write(c, words, Style { side: Middle, ..style }, ink, own);
    }));
}
/// A round button with a sign.
pub fn icon(c: &Canvas, f: &Fonts, p: &Page, s: Spot, b: Box, sign: &str, size: f64, ink: Rgb) {
    let own = Box { x: b.x + c.edge(), ..b };
    c.sized(own, p.pressed(s), &|| { if p.over == Some(s) { c.fill(WHITE, HOVER, own, b.h / 2.0); } let _ = f.write(c, sign, Style { size, ..ICON }, ink, own); });
}

/// Two things on one line: the first as it is, the second as far as there is room.
pub fn pair(c: &Canvas, f: &Fonts, one: (&str, Style, Rgb), two: (&str, Style, Rgb), at: Box) {
    let _ = f.write(c, one.0, one.1, one.2, at);
    let w = f.exact(&format!("{}  ", one.0), one.1);
    if !two.0.is_empty() && w + 12.0 < at.w { let _ = f.write(c, two.0, two.1, two.2, Box { x: at.x + w, w: at.w - w, ..at }); }
}

// ---------------------------------------------------------------- the line on the closed island

/// How wide it is: done, waiting for you, or at work.
pub fn wide(p: &Pill) -> f64 { if p.done { 380.0 } else if p.s.state == State::Waiting { 444.0 } else { 420.0 } }

fn says(p: &Pill) -> (String, String) {
    let waits = !p.done && p.s.state == State::Waiting;
    (if p.done { "Done".into() } else if p.s.activity.is_empty() { "Working…".into() } else { p.s.activity.clone() }, if waits { "Needs you".into() } else { clock(p.s.lasts(when::utc())) })
}
pub fn line_shown(p: &Page) -> String { p.agents.pill.as_ref().map_or(String::new(), |l| { let (a, t) = says(l); format!("{}{a}{t}{}", l.s.name(), l.active) }) }

/// The sign at the left, which moves: a part of its own to draw again.
pub const SIGN: Box = Box::new(11.0, 4.0, 24.0, 24.0);
fn sign(c: &Canvas, f: &Fonts, p: &Page, l: &Pill, left: f64, low: f64) {
    let (x, y) = (left, low);
    if l.done {
        let b = Box::new(x + 12.8, y + 7.2, 17.6, 17.6);
        c.fill(GREEN, 1.0, b, 8.8);
        let _ = f.write(c, "\u{E73E}", Style { size: 10.0, weight: 700, ..ICON }, BLACK, b);
    } else if l.s.state == State::Waiting {
        let k = if p.beats == 0 { 1.0 } else { 0.675 + 0.325 * (p.beats as f64 * 0.1 * std::f64::consts::PI / 0.8).cos() };
        c.dimmed(k, &|| c.fill(ORANGE, 1.0, Box::new(x + 16.8, y + 11.2, 9.6, 9.6), 4.8));
    } else {
        // the spark turns around the middle of its own box, a little under the line's
        let b = Box::new(x + 16.0, y + 5.2, 14.4, 21.6);
        c.turned(b, p.beats as f64 * 15.0, &|| { let _ = f.write(c, "✳", Style { face: Symbol, size: 16.0, weight: 400, side: Middle }, ORANGE, Box { x: b.x - 4.0, w: b.w + 8.0, ..b }); });
    }
}

/// `left`: where the island begins. `low`: how much lower its middle is than usual.
pub fn line(c: &Canvas, f: &Fonts, p: &Page, left: f64, wide: f64, low: f64) {
    let Some(l) = &p.agents.pill else { return };
    sign(c, f, p, l, left, low);
    let (does, time) = says(l);
    let big = Style { size: 13.0, side: Right, ..NAME };
    let end = left + wide - 14.0;
    let _ = f.write(c, &time, big, if l.done { GREEN } else { ORANGE }, Box::new(end - 100.0, 7.2 + low, 100.0, 17.6));
    let mut room = end - f.width(&time, big) - 10.0;
    if !l.done && l.active > 1 {
        let n = l.active.to_string();
        let b = Box::new(room - 7.2 - f.width(&n, Style { size: 10.5, ..SMALL }).max(5.6), 8.0 + low, 0.0, 16.0);
        let b = Box { x: b.x - 5.2, w: room - b.x + 3.0, ..b };
        c.fill(WHITE, FILL1, b, 8.0);
        let _ = f.write(c, &n, Style { size: 10.5, ..SMALL }, WHITE, b);
        room = b.x - 8.0;
    }
    let style = Style { size: 12.5, ..NAME };
    pair(c, f, (l.s.name(), style, WHITE), (&does, TYPED, GREY), Box::new(left + 40.8, 8.0 + low, room - left - 40.8, 16.8));
}

/// Only its sign again.
pub fn sign_again(c: &Canvas, f: &Fonts, p: &Page, left: f64, low: f64) { if let Some(l) = &p.agents.pill { sign(c, f, p, l, left, low); } }

// ---------------------------------------------------------------- it wants to do something

pub const MAY: (f64, f64) = (460.0, 178.0);
const M: f64 = 89.6;
pub const DETAIL: Box = Box::new(M + 20.0, 37.6, 420.0, 88.8);
const CODE_AT: Box = Box::new(M + 29.6, 44.0, 400.0, 76.8);

/// The words of it, a little narrower beside a scroll bar. And how high they are.
fn detail(f: &Fonts, a: &Agents) -> (Box, f64) {
    let h = f.high(&a.detail, CODE, CODE_AT.w).0;
    if h <= CODE_AT.h + 0.5 { return (CODE_AT, h); }
    let b = Box { w: CODE_AT.w - 8.0, ..CODE_AT };
    (b, f.high(&a.detail, CODE, b.w).0)
}

/// The handle of a thin scroll bar at the right of this box.
fn handle(b: Box, x: f64, all: f64, scroll: f64) -> Option<Box> { (all > b.h + 0.5).then(|| Box::new(x, b.y + scroll / all * b.h, 4.0, (b.h * b.h / all).max(12.0))) }

fn may_places(f: &Fonts, a: &Agents, s: &Shown, long: bool) -> Vec<(Spot, Box, bool)> {
    let ready = a.ready();
    vec![(Spot::AskLater, Box::new(M + 20.0, 136.0, f.width(&format!("Answer in {}", s.who), STRONG), 28.0), true), (Spot::Deny, Box::new(M + 276.0, 136.0, 72.0, 28.0), ready), (Spot::Allow, Box::new(M + 356.0, 136.0, 84.0, 28.0), ready && !long)]
}

pub fn may(c: &Canvas, f: &Fonts, p: &Page) {
    let Some((s, What::May { action, long, .. })) = p.agents.shown.as_ref().map(|s| (s, &s.what)) else { return };
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink, b| { let _ = f.write(c, s, style, ink, at(b)); };
    write("\u{EA18}", ICON, ORANGE, Box::new(M + 20.0, 13.6, 14.4, 14.4));
    let count = if p.agents.may() > 1 { format!("1 of {}", p.agents.may()) } else { String::new() };
    let side = if count.is_empty() { 0.0 } else { f.width(&count, THIN) + 10.0 };
    write(&count, Style { side: Right, ..THIN }, GREY, Box::new(M + 340.0, 13.6, 100.0, 15.2));
    pair(c, f, (&format!("{} wants to {action}", s.who), NAME, WHITE), (&s.project, Style { weight: 400, ..NAME }, GREY), at(Box::new(M + 42.4, 12.0, 397.6 - side, 17.6)));
    c.fill(FIELD_FILL, 1.0, at(DETAIL), 10.0);
    let (b, high) = detail(f, &p.agents);
    let _ = f.note(c, &p.agents.detail, CODE, WHITE, BLUE, at(b), p.agents.scroll);
    if let Some(h) = handle(CODE_AT, CODE_AT.x + CODE_AT.w - 1.0, high, p.agents.scroll) { c.fill(WHITE, 0.4, at(h), 2.0); }
    let all = may_places(f, &p.agents, s, *long);
    pill(c, f, p, Spot::AskLater, all[0].1, &format!("Answer in {}", s.who), STRONG, (BLACK, 0.0), GREY, true);
    if *long { write("Too long to check here", Style { side: Right, ..THIN }, ORANGE, Box::new(M + 126.0, 142.4, 140.0, 15.2)); }
    pill(c, f, p, Spot::Deny, all[1].1, "Deny", STRONG, (BUTTON, 1.0), WHITE, all[1].2);
    pill(c, f, p, Spot::Allow, all[2].1, "Allow once", STRONG, (GREEN, 1.0), BLACK, all[2].2);
}

// ---------------------------------------------------------------- it asks you to choose

pub const QUIZ: f64 = 520.0;
const Q: f64 = 80.0;
const TOP: f64 = 36.0;
/// The title line, the box for your own answer, the buttons and the space around them.
const AROUND: f64 = 125.6;

struct Plan { text: Vec<String>, rows: Vec<(Box, Vec<String>, Vec<String>)>, high: f64, all: f64, view: Box }

fn laid(f: &Fonts, s: &Shown, wide: f64) -> Option<Plan> {
    let q = s.item()?;
    let text = f.wrap(&crate::agents::reveal(&q.text), QUESTION, wide, 40);
    let mut y = text.len() as f64 * 20.0 + 8.8;
    let words = wide - 24.0 - if q.many { 26.4 } else { 0.0 };
    let rows = q.options.iter().map(|(label, more)| {
        let (a, b) = (f.wrap(&crate::agents::reveal(label), NAME, words, 20), if more.is_empty() { vec![] } else { f.wrap(&crate::agents::reveal(more), THIN, words, 2) });
        let h = 15.2 + 17.6 * a.len() as f64 + if b.is_empty() { 0.0 } else { 0.8 + 16.0 * b.len() as f64 };
        let r = Box::new(Q - 20.0 + 20.0, y, wide, h);
        y += h + 6.4;
        (r, a, b)
    }).collect();
    let all = (y.ceil() + AROUND).clamp(140.0, 430.0);
    Some(Plan { text, rows, high: y, all, view: Box::new(Q, TOP, 480.0, all - 83.2 - 4.0 - TOP) })
}
fn plan(f: &Fonts, s: &Shown) -> Option<Plan> { let one = laid(f, s, 480.0)?; if one.high > one.view.h + 2.5 { laid(f, s, 472.0) } else { Some(one) } }

pub fn high(f: &Fonts, s: &Shown) -> f64 { plan(f, s).map_or(140.0, |p| p.all) }
fn own(all: f64) -> Box { Box::new(Q, all - 83.2, 480.0, 32.0) }
fn own_words(all: f64) -> Box { let b = own(all); Box::new(b.x + 12.8, b.y + 7.2, b.w - 22.0, 16.8) }
pub fn letter(f: &Fonts, a: &Agents, x: f64) -> usize { f.letter(&a.own, TYPED, own_words(a.shown.as_ref().map_or(0.0, |s| s.high)), x).unwrap_or(a.own.text.len()) }

fn quiz_places(f: &Fonts, a: &Agents, s: &Shown) -> Vec<(Spot, Box, bool)> {
    let Some(p) = plan(f, s) else { return vec![] };
    let (mut all, y) = (vec![], p.all - 42.4);
    for (i, (r, ..)) in p.rows.iter().enumerate() {
        let (top, end) = ((p.view.y + r.y - a.scroll).max(p.view.y), (p.view.y + r.y + r.h - a.scroll).min(p.view.y + p.view.h));
        if end > top { all.push((Spot::Option(i), Box { y: top, h: end - top, ..*r }, true)); }
    }
    all.push((Spot::Own, own(p.all), true));
    all.push((Spot::AskLater, Box::new(Q, y, f.width(&format!("Answer in {}", s.who), STRONG), 28.0), true));
    if s.at > 0 { all.push((Spot::Before, Box::new(Q + 332.0, y, 64.0, 28.0), true)); }
    if a.can_send() || s.item().is_some_and(|i| i.many) { all.push((Spot::Send, Box::new(Q + 404.0, y, 76.0, 28.0), a.can_send())); }
    all
}

pub fn quiz(c: &Canvas, f: &Fonts, p: &Page) {
    let a = &p.agents;
    let Some((s, What::Choose { items, .. })) = a.shown.as_ref().map(|s| (s, &s.what)) else { return };
    let (Some(q), Some(l)) = (s.item(), plan(f, s)) else { return };
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink, b| { let _ = f.write(c, s, style, ink, at(b)); };
    write("\u{E897}", ICON, ORANGE, Box::new(Q, 13.6, 14.4, 14.4));
    let count = if items.len() > 1 { format!("{} of {}", s.at + 1, items.len()) } else { String::new() };
    let side = if count.is_empty() { 0.0 } else { f.width(&count, THIN) + 10.0 };
    write(&count, Style { side: Right, ..THIN }, GREY, Box::new(Q + 380.0, 13.6, 100.0, 15.2));
    let small = Style { size: 12.0, ..TYPED };
    pair(c, f, (&format!("{} asks", s.who), small, GREY), (&s.project, small, DARK), at(Box::new(Q + 22.4, 12.8, 457.6 - side, 16.0)));
    c.inside(at(l.view), &|| {
        let y = l.view.y - a.scroll;
        for (i, t) in l.text.iter().enumerate() { write(t, way(&q.text, QUESTION), WHITE, Box::new(Q, y + 20.0 * i as f64, l.rows.first().map_or(480.0, |r| r.0.w), 20.0)); }
        for (i, (r, label, more)) in l.rows.iter().enumerate() {
            let (b, on) = (Box { y: y + r.y, ..*r }, s.ticked.get(i) == Some(&true));
            if b.y + b.h < l.view.y || b.y > l.view.y + l.view.h { continue; }
            c.fill(if on { CHOSEN } else if p.over == Some(Spot::Option(i)) { RAISED } else { FIELD_FILL }, 1.0, at(b), 12.0);
            let x = if q.many { write(if on { "\u{E73A}" } else { "\u{E739}" }, Style { size: 15.0, ..ICON }, if on { c.accent_or(p.tone()) } else { GREY }, Box::new(b.x + 12.0, b.y + (b.h - 15.2) / 2.0, 15.2, 15.2)); b.x + 38.4 } else { b.x + 12.0 };
            let (w, name) = (b.x + b.w - 12.0 - x, way(&q.options[i].0, NAME));
            for (n, t) in label.iter().enumerate() { write(t, name, WHITE, Box::new(x, b.y + 7.2 + 17.6 * n as f64, w, 17.6)); }
            let low = b.y + 8.0 + 17.6 * label.len() as f64;
            for (n, t) in more.iter().enumerate() { write(t, Style { side: name.side, ..THIN }, GREY, Box::new(x, low + 16.0 * n as f64, w, 16.0)); }
        }
    });
    if let Some(h) = handle(l.view, Q + 476.0, l.high, a.scroll) { c.fill(WHITE, 0.4, at(h), 2.0); }
    let b = own(l.all);
    c.fill(FIELD_FILL, 1.0, at(b), 12.0);
    c.pen(at(b), 12.0, 1.0);
    if a.own.typing { c.outline(p.tone().unwrap_or(BLUE), at(b), 12.0); }
    if a.own.text.is_empty() { write("Or type your own answer", TYPED, GREY, own_words(l.all)); }
    let _ = f.line(c, &a.own, TYPED, WHITE, p.tone().unwrap_or(BLUE), at(own_words(l.all)));
    for (spot, b, can) in quiz_places(f, a, s) {
        match spot {
            Spot::AskLater => pill(c, f, p, spot, b, &format!("Answer in {}", s.who), STRONG, (BLACK, 0.0), GREY, true),
            Spot::Before => pill(c, f, p, spot, b, "Back", STRONG, (BUTTON, 1.0), WHITE, true),
            Spot::Send => pill(c, f, p, spot, b, if s.at + 1 == items.len() { "Send" } else { "Next" }, STRONG, (GREEN, 1.0), BLACK, can),
            _ => {}
        }
    }
}

/// What can be pressed on what is asked now, and the part to draw again.
pub fn ask_places(f: &Fonts, p: &Page) -> Vec<(Spot, Box, Box)> {
    let Some(s) = &p.agents.shown else { return vec![] };
    let all = match &s.what { What::May { long, .. } => may_places(f, &p.agents, s, *long), What::Choose { .. } => quiz_places(f, &p.agents, s) };
    all.into_iter().filter(|a| a.2).map(|(s, b, _)| (s, b, match s { Spot::Own => NOWHERE, Spot::Option(_) => b, _ => near(b) })).collect()
}
/// What the wheel moves there, and how far it can go.
pub fn rolls(f: &Fonts, a: &Agents) -> Option<(Box, f64)> {
    let s = a.shown.as_ref()?;
    Some(match &s.what { What::May { .. } => (DETAIL, (detail(f, a).1 - CODE_AT.h).max(0.0)), What::Choose { .. } => { let p = plan(f, s)?; (Box { w: 482.0, ..p.view }, (p.high - p.view.h).max(0.0)) } })
}
/// Where your own answer is typed.
pub fn own_part(a: &Agents) -> Box { own(a.shown.as_ref().map_or(140.0, |s| s.high)) }

// ---------------------------------------------------------------- the page

pub const LIST: Box = Box::new(18.0, 42.0, 604.0, 170.0);
const VIEW: Box = Box::new(22.4, 78.4, 596.0, 132.0);
const GAP: f64 = 6.4;

/// With nothing connected there is nothing to list, so the page starts with connecting.
fn first(a: &Agents) -> bool { !a.links.claude && !a.links.codex && a.all.is_empty() }
pub fn sets_up(a: &Agents) -> bool { a.setup || first(a) }

fn trouble(a: &Agents) -> Option<String> { a.problem.as_ref().map(|e| format!("Couldn't change the settings: {e}")).or(a.deaf.then(|| format!("Port {} is in use by another program, so agents can't report here.", crate::agents::PORT))) }
/// Each session's row, from the top of the list.
fn rows(a: &Agents) -> Vec<Box> { let mut y = 0.0; a.listed().iter().map(|s| { let h = if s.prompt.is_empty() { 50.4 } else { 66.4 }; let b = Box::new(VIEW.x, y, VIEW.w, h); y += h + GAP; b }).collect() }
fn content(f: &Fonts, a: &Agents) -> f64 {
    if sets_up(a) { 121.6 + trouble(a).map_or(0.0, |t| 8.0 + 15.2 * f.wrap(&t, THIN, 580.0, 4).len() as f64) } else { rows(a).last().map_or(0.0, |b| b.y + b.h + GAP) }
}
pub fn furthest(f: &Fonts, a: &Agents) -> f64 { (content(f, a) - VIEW.h).max(0.0) }

struct Link { at: Box, on: bool, can: bool, name: &'static str, says: &'static str, connect: Spot, rows: Vec<(Spot, &'static str, bool)> }
fn links(f: &Fonts, a: &Agents) -> [Link; 2] {
    let (l, half) = (a.links, (VIEW.w - if content(f, a) > VIEW.h { 8.0 } else { 0.0 }) / 2.0);
    let see = "See what it's doing and when it needs you.";
    [
        Link { at: Box::new(VIEW.x, 0.0, half - 4.0, 121.6), on: l.claude, can: true, name: "Claude Code", says: if l.claude { "Connected. New sessions show up here." } else { see }, connect: Spot::LinkClaude, rows: vec![(Spot::LinkQuestions, "Answer its questions here", l.questions), (Spot::LinkAsks, "Allow or deny here", l.asks)] },
        Link { at: Box::new(VIEW.x + half + 4.0, 0.0, half - 4.0, 92.8), on: l.codex, can: l.codex || l.codex_there, name: "Codex", says: if l.codex { "Now type /hooks in Codex and trust these." } else if l.codex_there { see } else { "Codex isn't on this PC yet." }, connect: Spot::LinkCodex, rows: vec![(Spot::LinkCodexAsks, "Allow or deny here", l.codex_asks)] },
    ]
}
impl Link {
    fn button(&self, f: &Fonts) -> (Box, &'static str) { let t = if self.on { "Disconnect" } else { "Connect" }; let w = f.width(t, SMALL) + 22.4; (Box::new(self.at.x + self.at.w - 12.0 - w, 8.8, w, 24.0), t) }
    fn switch(&self, i: usize) -> Box { Box::new(self.at.x + self.at.w - 58.4, 59.2 + 28.8 * i as f64, 46.4, 24.0) }
}
fn setup(f: &Fonts) -> [(&'static str, Box); 2] { ["Connections", "Done"].map(|t| { let w = f.width(t, SMALL) + 22.4; (t, Box::new(618.4 - w, 47.2, w, 24.0)) }) }
fn review(f: &Fonts, a: &Ask) -> (&'static str, f64) { let t = if let What::Choose { .. } = a.what { "Answer" } else { "Review" }; (t, f.width(t, SMALL) + 22.4) }

pub fn places(f: &Fonts, p: &Page) -> Vec<(Spot, Box, Box)> {
    let (a, mut all) = (&p.agents, vec![]);
    if !first(a) { let b = setup(f)[a.setup as usize].1; all.push((Spot::Links, b, near(b))); }
    let mut add = |s: Spot, b: Box| {
        let b = Box { y: VIEW.y + b.y - a.list, ..b };
        let (top, end) = (b.y.max(VIEW.y), (b.y + b.h).min(VIEW.y + VIEW.h));
        // the edge of what scrolls must not be painted over
        if end > top { let n = near(b); let (y, low) = (n.y.max(VIEW.y), (n.y + n.h).min(VIEW.y + VIEW.h)); all.push((s, Box { y: top, h: end - top, ..b }, Box { y, h: low - y, ..n })); }
    };
    if sets_up(a) {
        for l in links(f, a) {
            if l.can { add(l.connect, l.button(f).0); }
            if l.on { for (i, r) in l.rows.iter().enumerate() { add(r.0, l.switch(i)); } }
        }
        return all;
    }
    for (i, (s, b)) in a.listed().into_iter().zip(rows(a)).enumerate() {
        let cross = s.state != State::Working;
        if cross { add(Spot::ClearOne(i), Box::new(588.0, b.y + 6.4, 22.4, 22.4)); }
        if let Some(q) = a.asked_by(&s.id) { let w = review(f, q).1; add(Spot::Review(i), Box::new(if cross { 583.2 } else { 606.4 } - w, b.y + 8.0, w, 24.0)); }
    }
    all
}

/// What counts on the page.
pub fn counted(p: &Page) -> String { if sets_up(&p.agents) { return String::new(); } let now = when::utc(); p.agents.all.iter().filter(|s| matches!(s.state, State::Working | State::Waiting)).map(|s| clock(s.lasts(now)) + " ").collect() }

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let (a, left) = (&p.agents, c.edge());
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink, b| { let _ = f.write(c, s, style, ink, at(b)); };
    write("CODING AGENTS", Style { size: 11.0, ..NAME }, GREY, Box::new(22.4, 52.0, 400.0, 14.4));
    if !first(a) { let (t, b) = setup(f)[a.setup as usize]; pill(c, f, p, Spot::Links, b, t, SMALL, (WHITE, FILL1), GREY, true); }
    let y = VIEW.y - a.list;
    if sets_up(a) {
        return c.inside(at(VIEW), &|| {
            for l in links(f, a) {
                let b = Box { y, ..l.at };
                c.fill(CARD, 1.0, at(b), 14.0);
                write(l.name, Style { size: 13.5, ..NAME }, WHITE, Box::new(b.x + 14.4, y + 12.0, 190.0, 17.6));
                let (own, t) = l.button(f);
                pill(c, f, p, l.connect, Box { y: y + own.y, ..own }, t, SMALL, (WHITE, FILL1), if l.on { GREY } else { ORANGE }, l.can);
                write(l.says, THIN, GREY, Box::new(b.x + 14.4, y + 36.0, b.w - 26.4, 15.2));
                for (i, (s, name, on)) in l.rows.iter().enumerate() {
                    let own = l.switch(i);
                    c.dimmed(if l.on { 1.0 } else { 0.4 }, &|| {
                        write(name, TYPED, WHITE, Box::new(b.x + 14.4, y + own.y + 3.2, 210.0, 16.8));
                        pill(c, f, p, *s, Box { y: y + own.y, ..own }, if *on { "On" } else { "Off" }, SMALL, (WHITE, FILL1), if *on { GREEN } else { GREY }, l.on);
                    });
                }
            }
            if let Some(t) = trouble(a) { f.lines(c, &t, THIN, ORANGE, at(Box::new(26.4, y + 129.6, 580.0, 15.2)), 15.2, 4); }
            if let Some(h) = handle(VIEW, 614.4, content(f, a), a.list) { c.fill(WHITE, 0.4, at(h), 2.0); }
        });
    }
    if a.all.is_empty() {
        write("✳", Style { face: Symbol, size: 22.0, weight: 400, side: Middle }, ORANGE, Box::new(22.4, 104.0, 596.0, 29.6));
        write("No agents running", Style { face: Display, size: 14.0, weight: 600, side: Middle }, WHITE, Box::new(22.4, 140.0, 596.0, 18.4));
        let who = match (a.links.claude, a.links.codex) { (true, true) => "Claude Code or Codex", (_, true) => "Codex", _ => "Claude Code" };
        return write(&format!("Start a new session in {who} and it shows up here and on the island."), Style { side: Middle, ..THIN }, GREY, Box::new(22.4, 161.6, 596.0, 15.2));
    }
    let now = when::utc();
    c.inside(at(VIEW), &|| for (i, (s, r)) in a.listed().into_iter().zip(rows(a)).enumerate() {
        let b = Box { y: y + r.y, ..r };
        if b.y + b.h < VIEW.y || b.y > VIEW.y + VIEW.h { continue; }
        row(c, f, p, s, i, b, now);
    });
}

fn row(c: &Canvas, f: &Fonts, p: &Page, s: &Session, i: usize, b: Box, now: f64) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let waits = s.state == State::Waiting;
    if waits { c.fill(ORANGE, 0.141, at(b), 14.0); } else { c.fill(CARD, 1.0, at(b), 14.0); }
    match s.state {
        State::Working => write("✳", Style { face: Symbol, size: 15.0, weight: 400, side: Left }, ORANGE, Box::new(b.x + 13.6, b.y + 11.2, 20.0, 20.0)),
        State::Waiting => c.fill(ORANGE, 1.0, at(Box::new(b.x + 14.4, b.y + 11.2, 9.6, 9.6)), 4.8),
        State::Done => { let d = Box::new(b.x + 13.6, b.y + 11.2, 16.0, 16.0); c.fill(GREEN, 1.0, at(d), 8.0); write("\u{E73E}", Style { size: 9.0, weight: 700, ..ICON }, BLACK, d); }
        State::Idle => c.fill(DARK, 1.0, at(Box::new(b.x + 14.4, b.y + 11.2, 8.0, 8.0)), 4.0),
    }
    let mut end = 606.4;
    if s.state != State::Working { icon(c, f, p, Spot::ClearOne(i), Box::new(588.0, b.y + 6.4, 22.4, 22.4), "\u{E711}", 9.0, GREY); end = 582.4; }
    if let Some(q) = p.agents.asked_by(&s.id) {
        let (t, w) = review(f, q);
        let own = Box::new(if end < 600.0 { 583.2 } else { 606.4 } - w, b.y + 8.0, w, 24.0);
        pill(c, f, p, Spot::Review(i), own, t, SMALL, (ORANGE, 1.0), BLACK, true);
        end = own.x;
    } else if s.state != State::Idle {
        let (t, style) = (clock(s.lasts(now)), Style { side: Right, ..STRONG });
        f.even(|| write(&t, style, if s.state == State::Done { GREEN } else { ORANGE }, Box::new(end - 80.0, b.y + 8.8, 80.0, 16.0)));
        end -= f.width(&t, style);
    }
    let w = end - 10.0 - (b.x + 37.6);
    let own = |y: f64, h: f64| at(Box::new(b.x + 37.6, b.y + y, w, h));
    pair(c, f, (if s.project.is_empty() { "Session" } else { &s.project }, NAME, WHITE), (&s.agent, THIN, GREY), own(8.0, 17.6));
    let _ = f.write(c, &if waits { format!("Needs you · {}", s.activity) } else { s.activity.clone() }, THIN, if waits { ORANGE } else { GREY }, own(27.2, 15.2));
    if !s.prompt.is_empty() { f.slanted(|| { let _ = f.write(c, &format!("“{}”", s.prompt), Style { size: 11.0, ..TYPED }, DARK, own(44.8, 14.4)); }); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::Line;

    fn asks(t: &str, question: bool) -> Agents { let mut a = Agents::default(); assert!(a.ask("claude", t.as_bytes(), question, Line::none(1), 1.0)); a.settle(); a }

    #[test]
    fn a_question_is_as_high_as_in_the_other_island() {
        let f = Fonts::new(1.25).unwrap();
        let t = r#"{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Which tide table should the page open with?","options":[{"label":"Today (Recommended)","description":"Opens on the day it is now, with the next high water marked"},{"label":"The whole week","description":"A table of seven days. Longer, and it needs to scroll on a small screen; the curve would then sit under it"},{"label":"Ask each time"}]}]}}"#;
        let mut a = asks(t, true);
        let s = a.shown.as_ref().unwrap();
        let p = plan(&f, s).unwrap();
        assert!((p.all - 321.6).abs() < 0.9, "{}", p.all);
        assert_eq!(p.rows.iter().map(|r| ((r.0.y + TOP) * 10.0).round() / 10.0).collect::<Vec<_>>(), [64.8, 120.8, 192.8]);
        a.shown.as_mut().unwrap().high = p.all;
        let page = Page { agents: a, ..Default::default() };
        assert_eq!(ask_places(&f, &page).iter().map(|a| a.0).collect::<Vec<_>>(), [Spot::Option(0), Spot::Option(1), Spot::Option(2), Spot::Own, Spot::AskLater]);
        // a very long one scrolls
        let long = format!(r#"{{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"AskUserQuestion","tool_input":{{"questions":[{{"question":"{}","options":[{}]}}]}}}}"#, "Why? ".repeat(60), (0..12).map(|i| format!(r#"{{"label":"{i}","description":"x"}}"#)).collect::<Vec<_>>().join(","));
        let a = asks(&long, true);
        let p = plan(&f, a.shown.as_ref().unwrap()).unwrap();
        assert!(p.all == 430.0 && p.rows[0].0.w == 472.0 && rolls(&f, &a).unwrap().1 > 300.0);
    }

    #[test]
    fn what_is_too_long_cannot_be_allowed() {
        let f = Fonts::new(1.0).unwrap();
        let t = |n: usize| format!(r#"{{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"Bash","tool_input":{{"command":"{}"}}}}"#, "x ".repeat(n));
        for (n, can) in [(10, true), (4000, false)] {
            let mut a = asks(&t(n), false);
            assert_eq!(ask_places(&f, &Page { agents: asks(&t(n), false), ..Default::default() }).len(), 1, "not before it is armed");
            a.armed = std::time::Instant::now();
            assert_eq!(ask_places(&f, &Page { agents: a, ..Default::default() }).iter().any(|s| s.0 == Spot::Allow), can);
        }
    }
}
