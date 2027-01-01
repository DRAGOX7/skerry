//! What your apps tell you: the list, a new one on the closed island, and the short notices of meetings, deadlines and prayers.
//! Places are in points from the page's top left, as the C# island lays them out.

use crate::colour::{Rgb, WHITE};
use crate::draw::{Box, Canvas, OPEN};
use crate::feed::{code_in, Message};
use crate::field::leftwards;
use crate::options::{Section, CARD};
use crate::page::{Page, Spot, GREY, NOWHERE};
use crate::settings::Item;
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::skin::{rgb, Skin, Tone, ON_COLOUR};
use crate::timers::{BLUE, FILL1, HOVER, PICKED, SMALL, TYPED};
use crate::when;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Inbox {
    /// Windows' own list, newest first.
    pub list: Vec<Message>,
    pub scroll: f64,
    /// Every app that ever told you something: its id, its name, and whether you want to hear from it.
    pub apps: Vec<(String, String, bool)>,
    /// Those you have not seen yet.
    pub missed: Vec<u32>,
    /// Windows lets the island read them, and shows any at all.
    pub blocked: bool,
    pub off: bool,
    /// An app uses your camera or microphone: someone may be looking at your screen.
    pub call: bool,
}

const MOST: usize = 50;
const TOP: f64 = 78.4;

impl Inbox {
    pub fn muted(&self, m: &Message) -> bool { self.apps.iter().any(|a| a.0 == m.app_id && !a.2) }
    pub fn listed(&self) -> Vec<&Message> { self.list.iter().filter(|m| !self.muted(m)).take(MOST).collect() }

    /// As tall as its messages, up to four and a hint of the next.
    pub fn size(&self) -> (f64, f64) { (OPEN.0, match self.listed().len() { 0..=2 => 228.0, 3 => 254.0, 4 => 308.0, _ => 330.0 }) }
    fn view(&self) -> Box { Box::new(22.4, TOP, 596.0, self.size().1 - 18.0 - TOP) }
    pub fn part(&self) -> Box { Box::new(18.0, 42.0, 604.0, self.size().1 - 46.0) }

    /// Each row: where it is on the page, before anything is cut off.
    fn rows(&self) -> Vec<Box> {
        let mut y = TOP - self.scroll;
        self.listed().iter().map(|m| { let h = if m.body.is_empty() { 46.4 } else { 48.0 }; let b = Box::new(22.4, y, 596.0, h); y += h + 6.4; b }).collect()
    }
    pub fn furthest(&self) -> f64 { let v = self.view(); self.rows().last().map_or(0.0, |b| (b.y + b.h + self.scroll - TOP - v.h).max(0.0)) }

    /// Remembers an app the first time it tells you something. True when it was new.
    pub fn learn(&mut self, m: &Message) -> bool {
        if m.app_id.is_empty() || self.apps.iter().any(|a| a.0 == m.app_id) { return false; }
        self.apps.push((m.app_id.clone(), m.app.clone(), true));
        self.apps.sort_by_key(|a| a.1.to_lowercase());
        true
    }
    pub fn save(&self) -> String { self.apps.iter().map(|a| format!("{}\t{}\t{}\n", a.0, a.1.replace('\t', " "), a.2 as u8)).collect() }
    pub fn load(&mut self, text: &str) { self.apps = text.lines().filter_map(|l| { let c: Vec<_> = l.split('\t').collect(); (c.len() == 3 && !c[0].is_empty()).then(|| (c[0].into(), c[1].into(), c[2] != "0")) }).collect(); }

    /// Read in the app itself: it takes its message out of the list, so it is no longer missed.
    pub fn sort_out(&mut self) { let there: Vec<u32> = self.list.iter().filter(|m| !self.muted(m)).map(|m| m.id).collect(); self.missed.retain(|i| there.contains(i)); self.scroll = self.scroll.min(self.furthest()); }

    /// How much a new one may say: everything, who it is from, or only the app.
    pub fn shows(&self, p: &crate::settings::Settings) -> i64 { let s = p.get(Item::NotifyShows); if s == 0 && self.private(p) { 1 } else { s } }
    pub fn private(&self, p: &crate::settings::Settings) -> bool { self.call && p.on(Item::CallPrivate) }
}

/// The name of an app's icon among all icons.
pub fn icon_of(id: &str) -> String { format!("shell:AppsFolder\\{id}") }

pub fn shorten(s: &str, most: usize) -> String { if s.chars().count() <= most { s.into() } else { s.chars().take(most).collect::<String>() + "…" } }

// ---------------------------------------------------------------- on the closed island

/// A new message, or a short notice. It goes by itself.
#[derive(Clone)]
pub enum Brief { Message(Pop), Word(Word) }
#[derive(Clone)]
pub struct Shown { pub what: Brief, pub until: Instant, /** It can appear under a pointer that is already clicking. */ pub armed: Instant, /** The island is a pill. */ pub floats: bool, /** How high the title bar is that the look gives it. */ pub bar: f64, /** The cross is up there. */ pub close: bool, /** It hangs this far down. */ pub down: f64 }

#[derive(Clone)]
pub struct Pop { /** Its cross is in the title bar. */ pub close: bool, pub m: Message, pub more: usize, pub shows: i64, pub lines: usize }
#[derive(Clone, PartialEq, Debug)]
pub enum Reason { Meeting(String), Due(Vec<String>), Prayer, /** Text that was read from the screen. */ Found(String), /** A file. */ Place(String), Plain }
#[derive(Clone)]
pub struct Word { pub sign: &'static str, pub ink: Option<Rgb>, pub title: String, pub detail: String, pub acts: Vec<(Spot, &'static str)>, /** A small one is as wide as it needs. */ pub wide: f64, pub why: Reason }

impl Shown {
    pub fn new(what: Brief, secs: f64) -> Self { let now = Instant::now(); Self { what, floats: false, bar: 0.0, close: false, down: 0.0, until: now + Duration::from_secs_f64(secs), armed: now + Duration::from_millis(600) } }
    /// Its size, how round it is, and its ears.
    /// `closed`: how large you want the closed island, which short notices follow.
    pub fn shape(&self, closed: (f64, f64)) -> ((f64, f64), f64, f64) { let (mut s, r, ear) = self.bare(closed); if let Brief::Message(_) = self.what { s.1 += self.bar; } (s, r, ear) }
    fn bare(&self, (k, more): (f64, f64)) -> ((f64, f64), f64, f64) { if self.floats { return match &self.what { Brief::Message(p) => ((POP, if p.lines > 1 { 76.0 } else { 60.0 }), 30.0, 0.0), Brief::Word(w) => ((crate::draw::slim(w.wide) * k, 32.0 + more), (32.0 + more) / 2.0, 0.0) }; }
        match &self.what { Brief::Message(p) => ((POP, if p.lines > 1 { 76.0 } else { 60.0 }), 26.0, 10.0), Brief::Word(w) => { let h = if w.wide < 400.0 { 32.0 } else { 34.0 } + more; ((w.wide * k, h), h / 2.0 - 1.0, 7.0) } } }
}

pub const POP: f64 = 420.0;
pub const BAR: f64 = 25.0;
const NAME: Style = Style { weight: 600, size: 13.0, ..TYPED };
const BODY: Style = Style { size: 12.0, ..TYPED };
const APP: Style = Style { size: 11.0, ..TYPED };
const PILL: Style = Style { size: 12.0, ..SMALL };
const PALE: Rgb = [0.82, 0.82, 0.839];
fn sign(size: f64) -> Style { Style { face: Icons, size, weight: 400, side: Middle } }
fn turned(s: &str) -> bool { leftwards(&s.encode_utf16().collect::<Vec<_>>()) }

impl Pop {
    pub fn new(f: &Fonts, m: Message, more: usize, shows: i64, close: bool) -> Self {
        let mut p = Self { close, m, more, shows, lines: 1 };
        p.lines = f.wrap(p.body(), BODY, p.room(f), 2).len();
        p
    }
    fn title(&self) -> &str { if self.shows == 2 { &self.m.app } else { &self.m.title } }
    fn body(&self) -> &str { if self.shows == 0 { &self.m.body } else { "New notification" } }
    /// The app's name only where the icon might not say it.
    fn app(&self) -> &str { if self.shows == 2 || self.m.title.to_lowercase() == self.m.app.to_lowercase() { "" } else { &self.m.app } }
    pub fn code(&self) -> Option<String> { if self.shows == 0 { code_in(&self.m.title, &self.m.body) } else { None } }

    /// The code, how many more there are, and the cross, from its left side.
    fn side(&self, f: &Fonts) -> (Option<Box>, Option<Box>, Box) {
        let h = if self.lines > 1 { 76.0 } else { 60.0 };
        let at = |x: f64, w: f64, high: f64| Box::new(x, (h - high) / 2.0, w, high);
        let cross = at(POP - if self.close { 9.6 } else { 37.6 }, 25.6, 25.6);
        let mut x = cross.x;
        let more = (self.more > 0).then(|| { let w = (f.width(&format!("+{}", self.more), MORE) + 12.8).max(20.0); x -= w + 3.2; at(x, w, 20.0) });
        let code = self.code().map(|c| { let w = f.width(&format!("Copy {c}"), PILL) + 22.4; x -= w + if more.is_some() { 6.4 } else { 9.6 }; at(x, w, 28.0) });
        (code, more, cross)
    }
    fn room(&self, f: &Fonts) -> f64 { let (c, m, x) = self.side(f); c.or(m).unwrap_or(x).x - 58.4 - 10.4 }
}
const MORE: Style = Style { size: 11.0, ..SMALL };

fn acts(w: &Word, (wide, high): (f64, f64)) -> Vec<(Spot, Box)> { let n = w.acts.len(); w.acts.iter().enumerate().map(|(i, a)| (a.0, Box::new((OPEN.0 + wide) / 2.0 - 8.0 - 25.6 * (n - i) as f64 + 1.6, (high - 24.0) / 2.0 - 0.2, 24.0, 24.0))).collect() }

/// As wide as its few words need, and never narrower than the island at rest.
pub fn narrow(f: &Fonts, w: &Word) -> f64 { (70.0 + f.width(&w.title, Style { weight: 600, ..TYPED }) + f.width(&w.detail, BODY)).ceil().clamp(190.0, 340.0) }

/// What can be pressed on what the closed island tells now.
pub fn brief_places(f: &Fonts, b: &Shown, closed: (f64, f64)) -> Vec<(Spot, Box)> {
    let size = b.shape(closed).0;
    let from = (OPEN.0 - size.0) / 2.0;
    match &b.what {
        Brief::Message(p) => {
            let (code, _, cross) = p.side(f);
            let mut all = vec![(Spot::OpenPop, Box::new(from, b.down, POP, size.1))];
            for (s, k) in [(Spot::PopCode, code), (Spot::PopCross, Some(cross))] { if let Some(k) = k { all.push((s, if b.close && s == Spot::PopCross { Box::new(from + POP - 26.0, 4.2, 20.0, 17.0) } else { Box { x: k.x + from, y: k.y + b.bar + b.down, ..k } })); } }
            all
        }
        Brief::Word(w) => acts(w, size),
    }
}

/// The title bar of a message: the app's name, and the dots or the button of a window.
fn bar(c: &Canvas, f: &Fonts, p: &Page, from: f64, m: &Pop, close: bool) {
    c.bar.set(true);
    let edge = c.skin.of_tone(Tone::Edge);
    let b = Box::new(from, 0.0, POP, BAR);
    match c.skin { Skin::Window => c.block(b.x + 2.4, 2.4, b.x + b.w - 2.4, BAR - 2.0, c.skin.of_tone(Tone::Picked)), Skin::Sticker => { let g = c.form; c.within_form(g, &|| c.block(b.x, 0.0, b.x + b.w, BAR - 2.0, rgb(0xFBC4D8))); } _ => {} }
    c.block(b.x + 1.2, BAR - 2.0, b.x + b.w - 1.2, BAR, edge);
    let middle = c.skin == Skin::Retro;
    let _ = f.write(c, &m.m.app, Style { face: Display, size: 12.0, weight: 600, side: if middle { Middle } else { Left } }, WHITE, Box::new(from + if middle { 60.0 } else { 14.0 }, if middle { -0.2 } else { 1.0 }, POP - 120.0, BAR - 2.0));
    for i in 0..3 {
        let x = if middle { from + 13.6 + 13.6 * i as f64 } else { from + POP - 22.4 - 13.6 * (2 - i) as f64 };
        let at = Box::new(x, (BAR - 2.0 - 9.6) / 2.0, 9.6, 9.6);
        match c.skin { Skin::Sticker => { c.plain(rgb([0xFFE9A3, 0xC5EFB4, 0xC4DDFA][i]), 1.0, at, 4.0); c.ring_of(edge, 1.4, at); } Skin::Retro => if i == 0 { c.plain(edge, 1.0, at, 4.0) } else { c.ring_of(edge, 1.4, at) }, _ => {} }
    }
    c.bar.set(false);
    if close {
        let k = Box::new(from + POP - 26.0, 4.2, 20.0, 17.0);
        c.sized(k, p.pressed(Spot::PopCross), &|| {
            c.block(k.x, k.y, k.x + k.w, k.y + k.h, c.skin.of_tone(Tone::Page));
            c.raised(k, 0.0);
            c.strokes(&[vec![(k.x + 7.0, k.y + 5.5), (k.x + 13.0, k.y + 11.5)], vec![(k.x + 13.0, k.y + 5.5), (k.x + 7.0, k.y + 11.5)]], edge, 1.0, 1.6);
        });
    }
}

pub fn brief(c: &Canvas, f: &Fonts, p: &Page, b: &Shown) {
    let left = c.edge();
    let blue = p.tone().unwrap_or(BLUE);
    let size = b.shape(p.closed()).0;
    let from = left + (OPEN.0 - size.0) / 2.0;
    let at = |x: f64, y: f64, w: f64, h: f64| Box::new(from + x, y, w, h);
    let write = |s: &str, style, ink: Rgb, at| { let _ = f.write(c, s, style, ink, at); };
    match &b.what {
        Brief::Message(m) => {
            let high = size.1 - b.bar;
            let low = (b.bar - 0.8).max(0.0);
            let at = |x: f64, y: f64, w: f64, h: f64| at(x, y + low, w, h);
            if b.bar > 0.0 { bar(c, f, p, from, m, b.close); }
            let doodle = c.skin == Skin::Doodle;
            let (code, more, cross) = m.side(f);
            let room = m.room(f);
            let icon = at(14.4, (high - 33.6) / 2.0, 33.6, 33.6);
            if let Some(Some(k)) = p.icons.get(&icon_of(&m.m.app_id)) { c.stamp(&k.px, k.n, icon); } else { write("\u{EA8F}", sign(20.0), WHITE, icon); }
            let y = if m.body().is_empty() { 20.8 } else { 12.8 };
            let right = turned(if m.shows == 0 && !m.body().is_empty() { m.body() } else { m.title() });
            // the label of the hand-drawn look has black around the word
            let room = if doodle { room - 8.0 } else { room };
            let wide = if m.app().is_empty() || b.bar > 0.0 { 0.0 } else { (f.width(m.app(), APP) + 1.0).min(120.0) };
            let (name, app) = if right { (at(58.4 + wide + 8.0, y, room - wide - 8.0, 17.6), at(58.4, y + 2.4, wide, 14.4)) } else { (at(58.4, y, room - wide - 8.0, 17.6), at(58.4 + room - wide, y + 2.4, wide, 14.4)) };
            write(m.title(), Style { side: if right { Right } else { Left }, face: if doodle { Display } else { Text }, ..NAME }, WHITE, name);
            if doodle && wide > 0.0 { c.tag(Box { x: app.x - 8.0, y: app.y - 1.0, w: app.w + 16.0, h: app.h + 3.0 }); }
            if b.bar == 0.0 { write(m.app(), Style { face: if doodle { Display } else { Text }, ..APP }, if doodle { ON_COLOUR } else { GREY }, app); }
            f.lines(c, m.body(), Style { side: if turned(m.body()) { Right } else { Left }, ..BODY }, PALE, at(58.4, 31.2, m.room(f), 0.0), 16.0, 2);
            let own = |k: Box| Box { x: k.x + from, y: k.y + low, ..k };
            if let Some(k) = code { let k = own(k); c.sized(k, p.pressed(Spot::PopCode), &|| c.dimmed(if p.over == Some(Spot::PopCode) { 0.82 } else { 1.0 }, &|| { c.fill(WHITE, 1.0, k, k.h / 2.0); write(&format!("Copy {}", m.code().unwrap_or_default()), PILL, [0.0; 3], k); })); }
            if let Some(k) = more { let k = own(k); c.fill(PICKED, 1.0, k, k.h / 2.0); write(&format!("+{}", m.more), MORE, WHITE, k); }
            if b.close { return; }
            let k = own(cross);
            c.sized(k, p.pressed(Spot::PopCross), &|| { if p.over == Some(Spot::PopCross) { c.fill(WHITE, HOVER, k, k.h / 2.0); } write("\u{E711}", sign(11.0), GREY, k); });
        }
        Brief::Word(w) => {
            let low = (size.1 - 34.0) / 2.0 + if w.wide < 400.0 { 0.6 } else { 0.0 };
            // some signs are wide
            let own = f.width(w.sign, sign(14.0)).max(14.0);
            write(w.sign, sign(14.0), w.ink.unwrap_or(blue), at(14.4, 9.6 + low, own + 0.4, 14.4));
            let name = 24.4 + own;
            let end = size.0 - 22.0 - if w.acts.is_empty() { 0.0 } else { 25.6 * w.acts.len() as f64 - 1.6 };
            let d = f.width(&w.detail, BODY).min(200.0);
            let gap = if w.detail.is_empty() { 0.0 } else { 10.4 };
            write(&w.title, Style { weight: 600, ..TYPED }, WHITE, at(name, 8.0 + low, end - d - gap - name, 16.8));
            f.even(|| write(&w.detail, Style { side: Right, ..BODY }, GREY, at(end - d - 1.0, 8.8 + low, d + 1.0, 16.0)));
            for ((s, k), a) in acts(w, size).into_iter().zip(&w.acts) {
                let k = Box { x: k.x + left, ..k };
                c.sized(k, p.pressed(s), &|| { if p.over == Some(s) { c.fill(WHITE, HOVER, k, 12.0); } write(a.1, sign(12.0), WHITE, k); });
            }
        }
    }
}

// ---------------------------------------------------------------- the list

const CLEAR: Box = Box::new(554.4, 47.2, 64.0, 24.0);

/// The small buttons at the end of a row, seen while the pointer is on it.
fn verbs(p: &Page, i: usize, m: &Message) -> Vec<(Spot, &'static str)> {
    let code = !p.inbox.private(&p.set) && code_in(&m.title, &m.body).is_some();
    [(code, Spot::RowCode(i), "\u{E8C8}"), (!m.app_id.is_empty(), Spot::RowMute(i), "\u{E7ED}"), (true, Spot::RowCross(i), "\u{E711}")].into_iter().filter(|v| v.0).map(|v| (v.1, v.2)).collect()
}
fn verb(row: Box, n: usize, all: usize) -> Box { Box::new(row.x + row.w - 8.0 - 26.4 * (all - n) as f64, row.y + (row.h - 26.0) / 2.0, 26.0, 26.0) }
fn cut(b: Box, v: Box) -> Option<Box> { let (a, z) = (b.y.max(v.y), (b.y + b.h).min(v.y + v.h)); (z - a > 1.0).then_some(Box { y: a, h: z - a, ..b }) }

/// What can be pressed, and the part to draw again when the pointer comes or goes. What lies on top comes last.
pub fn places(p: &Page) -> Vec<(Spot, Box, Box)> {
    let (b, v) = (&p.inbox, p.inbox.view());
    let list = b.listed();
    if list.is_empty() || !p.set.on(Item::Notify) { return if p.set.on(Item::Notify) { vec![] } else { vec![(Spot::To(Section::Notify), Box::new(22.4, 78.0, 596.0, 132.0), NOWHERE)] }; }
    let mut all = vec![(Spot::ClearAll, CLEAR, Box::new(CLEAR.x - 3.0, CLEAR.y - 3.0, 70.0, 30.0))];
    for (i, (m, r)) in list.iter().zip(b.rows()).enumerate() {
        let Some(seen) = cut(r, v) else { continue };
        all.push((Spot::Read(i), seen, seen));
        let own = verbs(p, i, m);
        for (n, (s, _)) in own.iter().enumerate() { if let Some(k) = cut(verb(r, n, own.len()), v) { all.push((*s, k, seen)); } }
    }
    all
}

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink: Rgb, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let b = &p.inbox;
    write("NOTIFICATIONS", Style { side: Left, ..MORE }, GREY, Box::new(22.4, 52.0, 300.0, 14.4));
    let list = b.listed();
    if list.is_empty() || !p.set.on(Item::Notify) {
        let (title, says) = if !p.set.on(Item::Notify) { ("Notifications are off here", "Click to turn them on") } else if b.off { ("Nothing new", "Notifications are turned off in Windows Settings") }
            else if b.blocked { ("Nothing new", "Windows doesn't let the island read them. See Settings > Privacy & security > Notifications") } else { ("Nothing new", "What your apps tell you shows up here") };
        write("\u{EA8F}", sign(22.0), GREY, Box::new(22.4, 112.0, 596.0, 22.4));
        write(title, Style { face: Display, size: 14.0, weight: 600, side: Middle }, WHITE, Box::new(22.4, 140.8, 596.0, 18.4));
        return write(says, Style { size: 11.5, side: Middle, ..TYPED }, GREY, Box::new(22.4, 161.6, 596.0, 15.2));
    }
    c.sized(at(CLEAR), p.pressed(Spot::ClearAll), &|| c.dimmed(if p.over == Some(Spot::ClearAll) { 0.82 } else { 1.0 }, &|| { c.fill(WHITE, FILL1, at(CLEAR), 12.0); write("Clear all", SMALL, WHITE, CLEAR); }));
    let v = b.view();
    let now = when::local() as i64;
    c.inside(at(v), &|| for (i, (m, r)) in list.iter().zip(b.rows()).enumerate() {
        if cut(r, v).is_none() { continue; }
        c.fill(CARD, 1.0, at(r), 14.0);
        let icon = Box::new(r.x + 11.2, r.y + 8.8, 26.0, 26.0);
        if let Some(Some(k)) = p.icons.get(&icon_of(&m.app_id)) { c.stamp(&k.px, k.n, at(icon)); } else { write("\u{EA8F}", sign(16.0), GREY, Box { y: icon.y - 1.0, ..icon }); }
        let own = verbs(p, i, m);
        let over = matches!(p.over, Some(Spot::Read(n) | Spot::RowCode(n) | Spot::RowMute(n) | Spot::RowCross(n)) if n == i);
        let here = m.at + crate::zone::UNIX;
        let here = crate::zone::from_utc(here, None);
        let time = if here.div_euclid(86400) == now.div_euclid(86400) { when::say(here.div_euclid(60), true) } else { when::short_day(here.div_euclid(86400)) };
        let end = if over { r.w - 8.0 - 26.4 * own.len() as f64 - 8.0 } else { r.w - 12.0 - f.width(&time, APP) - 10.4 };
        let line = |y: f64, h: f64| Box::new(r.x + 48.0, r.y + y, end - 48.0, h);
        let says = if b.private(&p.set) { "Hidden while your camera or microphone is on" } else { &m.body };
        write(&m.title, Style { weight: 600, side: Left, ..TYPED }, WHITE, line(if says.is_empty() { 14.4 } else { 7.2 }, 16.8));
        write(says, Style { size: 11.5, side: Left, ..TYPED }, GREY, line(24.8, 15.2));
        if !over { ago(c, f, &time, at(Box::new(r.x + r.w - 92.0, r.y + (r.h - 14.4) / 2.0, 80.0, 14.4))); }
        else { for (n, (s, g)) in own.iter().enumerate() { let k = verb(r, n, own.len()); c.sized(at(k), p.pressed(*s), &|| { if p.over == Some(*s) { c.fill(WHITE, HOVER, at(k), 13.0); } write(g, sign(11.0), WHITE, k); }); } }
    });
    if b.scroll < b.furthest() - 2.0 { c.shade(at(Box::new(v.x, v.y + v.h - 24.0, v.w, 24.0)), 0.9); }
}

fn ago(c: &Canvas, f: &Fonts, time: &str, at: Box) { let _ = f.write(c, time, Style { side: Right, ..APP }, GREY, at); }

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: u32, app: &str, title: &str, body: &str) -> Message { Message { id, app_id: app.into(), app: app.to_uppercase(), title: title.into(), body: body.into(), at: 0 } }

    #[test]
    fn the_list_grows_and_scrolls() {
        let mut b = Inbox::default();
        assert_eq!((b.size().1, b.furthest()), (228.0, 0.0));
        for i in 0..8 { b.list.push(m(i, "a", "T", if i == 3 { "" } else { "body" })); if i == 2 { assert_eq!(b.size().1, 254.0); } if i == 3 { assert_eq!(b.size().1, 308.0); } }
        assert_eq!(b.size().1, 330.0);
        assert!((b.furthest() - (8.0 * 54.4 - 1.6 - 6.4 - 233.6)).abs() < 0.01, "{}", b.furthest());
        b.apps = vec![("a".into(), "A".into(), false)];
        b.missed = vec![1, 2];
        b.scroll = 100.0;
        b.sort_out();
        assert!(b.listed().is_empty() && b.missed.is_empty() && b.scroll == 0.0);
    }

    #[test]
    fn apps_are_learnt_once_and_kept() {
        let mut b = Inbox::default();
        assert!(b.learn(&m(1, "zed", "", "")) && !b.learn(&m(2, "zed", "", "")) && b.learn(&m(3, "boat", "", "")) && !b.learn(&m(4, "", "", "")));
        b.apps[1].2 = false;
        let mut again = Inbox::default();
        again.load(&(b.save() + "broken\n\tx\t1\n"));
        assert_eq!(again.apps, b.apps);
        assert_eq!((again.apps[0].0.as_str(), again.muted(&m(1, "zed", "", ""))), ("boat", true));
    }

    #[test]
    fn a_pop_up_says_as_much_as_you_like() {
        let f = Fonts::new(1.25).unwrap();
        let one = m(1, "mail", "Your code", "482 913 is your verification code");
        let all = Pop::new(&f, one.clone(), 2, 0, false);
        assert_eq!((all.code().as_deref(), all.lines, all.app()), (Some("482913"), 1, "MAIL"));
        let places = |p: Pop| brief_places(&f, &Shown::new(Brief::Message(p), 5.0), (1.0, 0.0)).into_iter().map(|s| s.0).collect::<Vec<_>>();
        assert_eq!(places(all), [Spot::OpenPop, Spot::PopCode, Spot::PopCross]);
        let who = Pop::new(&f, one.clone(), 0, 1, false);
        assert_eq!((who.title(), who.body(), who.code()), ("Your code", "New notification", None));
        let app = Pop::new(&f, one, 0, 2, false);
        assert_eq!((app.title(), app.body(), app.app()), ("MAIL", "New notification", ""));
        assert_eq!(Pop::new(&f, m(2, "x", "T", &"many words in a row ".repeat(12)), 0, 0, false).lines, 2);
    }

    #[test]
    fn rows_have_their_own_buttons() {
        let mut p = Page { tab: crate::page::Tab::Messages, ..Default::default() };
        p.inbox.list = vec![m(1, "mail", "Your code", "482 913 is your verification code"), m(2, "", "Tide", "high")];
        let at = |p: &Page, x: f64, y: f64| places(p).into_iter().rev().find(|b| b.1.holds((x, y))).map(|b| b.0);
        assert_eq!([at(&p, 100.0, 100.0), at(&p, 545.0, 102.0), at(&p, 572.0, 102.0), at(&p, 598.0, 102.0), at(&p, 572.0, 156.0), at(&p, 590.0, 60.0)], [Some(Spot::Read(0)), Some(Spot::RowCode(0)), Some(Spot::RowMute(0)), Some(Spot::RowCross(0)), Some(Spot::Read(1)), Some(Spot::ClearAll)]);
        p.inbox.call = true;
        assert_eq!(at(&p, 545.0, 102.0), Some(Spot::Read(0)));
        p.set.set(Item::Notify, 0);
        assert_eq!(at(&p, 300.0, 150.0), Some(Spot::To(Section::Notify)));
    }
}
