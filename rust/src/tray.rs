//! The tray: files you keep at hand on the left, what you copied on the right. Places are in points from the page's top left,
//! as the C# island lays them out.

use crate::clips::{self, Clips, Sort, What, SORTS};
use crate::colour::{Rgb, WHITE};
use crate::{convert, link};
use crate::draw::{Box, Canvas};
use crate::field::Field;
use crate::options::CARD;
use crate::page::{Page, Spot, DARK, GREY, NOWHERE};
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::timers::{BLUE, BUTTON, FIELD_FILL, FILL1, FILL2, GREEN, HOVER, ORANGE, PICKED, SMALL};
use std::time::Instant;

pub const SHELF: Box = Box::new(20.0, 44.0, 316.0, 168.0);
/// Also what is there for your phone.
pub const SHELF_ALL: Box = Box::new(18.0, 39.0, 606.0, 176.0);
pub const COPIED: Box = Box::new(346.0, 44.0, 276.0, 168.0);
pub const FIELD: Box = Box::new(348.8, 47.2, 151.2, 22.4);
const WORDS: Box = Box::new(359.2, 51.2, 132.0, 15.2);
const ZONE: Box = Box::new(22.4, 70.4, 310.4, 140.0);
const FILES: Box = Box::new(28.0, 76.0, 299.2, 128.8);
const LIST: Box = Box::new(348.8, 75.2, 269.6, 135.2);
const ROW: f64 = 35.2;
const TILES: f64 = 80.0;
const ACROSS: [f64; 4] = [30.4, 105.6, 179.2, 254.4];

const SAYS: Style = Style { face: Text, size: 11.5, weight: 400, side: Left };
const NAME: Style = Style { size: 10.5, side: Middle, ..SAYS };
const CAPTION: Style = Style { size: 11.0, weight: 600, ..SAYS };
const SIGN: Style = Style { face: Icons, size: 11.0, weight: 400, side: Middle };

pub struct Turning { pub path: String, pub runs: bool, /** How far, 0 to 1, when that is known. */ pub part: Option<f64>, pub made: Option<std::result::Result<String, &'static str>> }

pub struct Tray {
    pub files: Vec<String>,
    pub files_scroll: f64,
    pub clips: Clips,
    pub clips_scroll: f64,
    pub search: Field,
    pub sort: Option<Sort>,
    /// The file whose buttons are shown.
    pub shown: Option<String>,
    /// Something hangs over the island.
    pub over: bool,
    /// One that is being made into another kind, and how that went.
    pub turning: Option<Turning>,
    /// Just copied again: its turn, and since when it says so.
    pub again: Option<(u64, Instant)>,
}

impl Default for Tray { fn default() -> Self { Self { files: vec![], files_scroll: 0.0, clips: Clips::default(), clips_scroll: 0.0, search: Field::sized(80, false), sort: None, shown: None, over: false, turning: None, again: None } } }

impl Tray {
    pub fn add(&mut self, files: Vec<String>) { for f in files { if !self.files.iter().any(|g| g.to_lowercase() == f.to_lowercase()) { self.files.push(f); } } }
    pub fn found(&self) -> Vec<usize> { self.clips.found(self.sort, &self.search.string()) }
    pub fn files_end(&self) -> f64 { (self.files.len().div_ceil(4) as f64 * TILES - FILES.h).max(0.0) }
    pub fn clips_end(&self) -> f64 { (self.found().len() as f64 * ROW - LIST.h).max(0.0) }
    pub fn busy(&self) -> bool { self.turning.as_ref().is_some_and(|t| t.runs) }
    /// Keeps both lists where there is something to see.
    pub fn settle(&mut self) { self.files_scroll = self.files_scroll.min(self.files_end()); self.clips_scroll = self.clips_scroll.min(self.clips_end()); }
}

fn tile(t: &Tray, i: usize) -> Box { Box::new(ACROSS[i % 4], 78.4 + (i / 4) as f64 * TILES - t.files_scroll, 70.4, 76.0) }
fn row(t: &Tray, i: usize) -> Box { Box::new(LIST.x, LIST.y + i as f64 * ROW - t.clips_scroll, LIST.w, 30.4) }
/// What can be seen of it.
fn cut(b: Box, v: Box) -> Option<Box> { let (top, low) = (b.y.max(v.y), (b.y + b.h).min(v.y + v.h)); (low - top > 1.0).then_some(Box { y: top, h: low - top, ..b }) }
fn corners(b: Box) -> [Box; 2] { [Box::new(b.x - 2.0, b.y - 2.0, 18.0, 18.0), Box::new(b.x + b.w - 16.0, b.y - 2.0, 18.0, 18.0)] }
/// A row of buttons.
fn buttons(f: &Fonts, x: f64, y: f64, all: impl Iterator<Item = (Spot, &'static str)>) -> Vec<(Spot, Box, &'static str)> { let mut x = x; all.map(|v| { let w = f.width(v.1, SMALL) + 20.0; let b = Box::new(x, y, w, 24.0); x += w + 6.4; (v.0, b, v.1) }).collect() }
fn verbs(f: &Fonts, path: &str) -> Vec<(Spot, Box, &'static str)> {
    let folder = std::path::Path::new(path).is_dir();
    let mut all = buttons(f, 32.0, 110.4, [(Spot::OpenFile, "Open"), (Spot::Share, "Share"), (Spot::ToPhone, "To phone"), (Spot::ShowFile, "Show in folder")].into_iter().filter(|v| !folder || v.0 != Spot::ToPhone));
    if !folder { all.extend(buttons(f, 33.6, 164.0, convert::targets(path).into_iter().enumerate().map(|(i, t)| (Spot::Target(i), t)))); }
    all
}
const EMPTY: Box = Box::new(310.4, 47.2, 22.4, 22.4);
fn phone(t: &Tray) -> Box { Box { x: if t.files.is_empty() { EMPTY.x } else { 288.0 }, ..EMPTY } }
const FORGET: Box = Box::new(596.0, 47.2, 22.4, 22.4);
const BACK: Box = Box::new(32.0, 78.4, 24.0, 24.0);
fn sorts(i: usize) -> Box { Box::new(504.0 + 22.4 * i as f64, 47.2, 22.4, 22.4) }

/// What can be pressed, and the part to draw again when the pointer comes or goes. What lies on top comes last.
pub fn places(f: &Fonts, p: &Page) -> Vec<(Spot, Box, Box)> {
    if p.link.open { return link::places(f, p); }
    let t = &p.tray;
    let near = |b: Box| Box::new(b.x - 3.0, b.y - 3.0, b.w + 6.0, b.h + 6.0);
    let mut all = vec![(Spot::Search, FIELD, NOWHERE)];
    let mut add = |s, b: Box, again| all.push((s, b, again));
    if !t.files.is_empty() { add(Spot::EmptyShelf, EMPTY, near(EMPTY)); }
    add(Spot::Phone, phone(t), near(phone(t)));
    if let Some(path) = &t.shown {
        add(Spot::FileBack, BACK, near(BACK));
        for (s, b, _) in verbs(f, path) { if !matches!(s, Spot::Target(_)) || !t.busy() { add(s, b, near(b)); } }
    } else {
        for i in 0..t.files.len() {
            let b = tile(t, i);
            let Some(seen) = cut(b, FILES) else { continue };
            add(Spot::File(i), seen, near(seen));
            for (s, c) in [Spot::FileMore(i), Spot::FileCross(i)].into_iter().zip(corners(b)) { if let Some(c) = cut(c, FILES) { add(s, c, near(seen)); } }
        }
    }
    for (i, s) in SORTS.iter().enumerate() { add(Spot::Sort(s.0), sorts(i), near(sorts(i))); }
    if !t.clips.list.is_empty() { add(Spot::ForgetClips, FORGET, near(FORGET)); }
    for (i, n) in t.found().into_iter().enumerate() { if let Some(b) = cut(row(t, i), LIST) { add(Spot::Clip(n), b, b); } }
    all
}

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    if p.link.open { return link::draw(c, f, p); }
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink: Rgb, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let (t, blue) = (&p.tray, p.tone().unwrap_or(BLUE));
    let icon = |s: Spot, b: Box, sign: &str, size: f64, ink: Rgb, back: Option<Rgb>| c.sized(at(b), p.pressed(s), &|| {
        if p.over == Some(s) { c.fill(WHITE, HOVER, at(b), b.h / 2.0); } else if let Some(k) = back { c.fill(k, 1.0, at(b), b.h / 2.0); }
        write(sign, Style { size, ..SIGN }, ink, b);
    });

    write("SHELF", CAPTION, GREY, Box::new(22.4, 51.2, 200.0, 14.4));
    if !t.files.is_empty() {
        let x = f.exact("SHELF  a", CAPTION) - f.exact("a", CAPTION);
        write(&t.files.len().to_string(), CAPTION, DARK, Box::new(22.4 + x, 51.2, 60.0, 14.4));
        icon(Spot::EmptyShelf, EMPTY, "\u{E74D}", 11.0, GREY, None);
    }
    icon(Spot::Phone, phone(t), "\u{E8EA}", 11.0, GREY, None);
    if let Some(path) = &t.shown {
        c.fill(CARD, 1.0, at(ZONE), 14.0);
        icon(Spot::FileBack, BACK, "\u{E72B}", 11.0, WHITE, None);
        write(clips::name(path), Style { size: 12.0, weight: 600, ..SAYS }, WHITE, Box::new(62.4, 82.4, 260.0, 16.0));
        let turning = t.turning.as_ref().filter(|u| u.path == *path);
        if verbs(f, path).iter().any(|v| matches!(v.0, Spot::Target(_))) {
            let (says, ink) = match turning { None => ("CONVERT TO".into(), GREY), Some(Turning { runs: true, part, .. }) => (part.map_or("CONVERTING…".into(), |k| format!("CONVERTING… {}%", (k * 100.0).round())), GREY), Some(Turning { made: Some(Ok(m)), .. }) => (format!("SAVED  {}", clips::name(m)), GREEN), Some(Turning { made: Some(Err(e)), .. }) => (e.to_string(), ORANGE), _ => ("CONVERT TO".into(), GREY) };
            write(&says, CAPTION, ink, Box::new(33.6, 144.8, 288.8, 14.4));
        }
        for (s, b, words) in verbs(f, path) { c.sized(at(b), p.pressed(s), &|| c.dimmed(if matches!(s, Spot::Target(_)) && t.busy() { 0.4 } else if p.over == Some(s) { 0.82 } else { 1.0 }, &|| { c.fill(WHITE, FILL1, at(b), b.h / 2.0); write(words, SMALL, WHITE, b); })); }
    } else {
        // on paper only the line is seen
        if !p.skin().paper() { c.fill(WHITE, 0.04, at(ZONE), 14.0); }
        c.dashed(if t.over { BLUE } else { BUTTON }, at(ZONE), 14.0);
        if t.files.is_empty() {
            write("\u{E896}", Style { size: 22.0, ..SIGN }, GREY, Box::new(166.4, 118.4, 22.4, 22.4));
            write("Drop files here", Style { side: Middle, ..SAYS }, GREY, Box::new(120.0, 147.2, 115.0, 15.2));
        }
        c.inside(at(FILES), &|| for (i, path) in t.files.iter().enumerate() {
            let b = tile(t, i);
            if cut(b, FILES).is_none() { continue; }
            let over = matches!(p.over, Some(Spot::File(n) | Spot::FileMore(n) | Spot::FileCross(n)) if n == i);
            if over { c.fill(WHITE, FILL2, at(b), 12.0); }
            if let Some(Some(i)) = p.icons.get(path) { c.stamp(&i.px, i.n, at(Box::new(b.x + 18.2, b.y + 4.0, 34.0, 34.0))); }
            let line = |s: &str, n: f64| write(s, NAME, WHITE, Box::new(b.x, b.y + 40.8 + 14.0 * n, b.w, 13.6));
            match f.halves(clips::name(path), NAME, b.w) { Some((a, z)) => { line(&a, 0.0); line(&z, 1.0); } None => line(clips::name(path), 0.0) }
            if over { let [m, x] = corners(b); icon(Spot::FileMore(i), m, "\u{E712}", 9.0, WHITE, Some(PICKED)); icon(Spot::FileCross(i), x, "\u{E711}", 8.0, WHITE, Some(PICKED)); }
        });
    }

    c.fill(FIELD_FILL, 1.0, at(FIELD), 10.0);
    c.pen(at(FIELD), 10.0, 1.0);
    if t.search.typing { c.outline(blue, at(FIELD), 10.0); }
    if t.search.text.is_empty() { write("Search clipboard", SAYS, GREY, WORDS); }
    let _ = f.line(c, &t.search, SAYS, WHITE, blue, at(WORDS));
    for (i, (s, sign)) in SORTS.iter().enumerate() { icon(Spot::Sort(*s), sorts(i), sign, 11.0, if t.sort == Some(*s) { blue } else { GREY }, None); }
    if !t.clips.list.is_empty() { icon(Spot::ForgetClips, FORGET, "\u{E74D}", 11.0, GREY, None); }

    let found = t.found();
    if found.is_empty() {
        let line = |s: &str, y: f64| write(s, Style { side: Middle, ..SAYS }, GREY, Box::new(LIST.x, y, LIST.w, 15.2));
        if t.clips.list.is_empty() { line("Copy something.", 127.2); line("It will stay here.", 142.4); } else { line("Nothing matches", 135.2); }
        return;
    }
    c.inside(at(LIST), &|| for (i, n) in found.iter().enumerate() {
        let (b, clip) = (row(t, i), &t.clips.list[*n]);
        if cut(b, LIST).is_none() { continue; }
        c.fill(WHITE, if p.over == Some(Spot::Clip(*n)) { HOVER } else { FILL2 }, at(b), 9.0);
        let sign = |s: &str| write(s, Style { size: 12.0, ..SIGN }, GREY, Box::new(b.x + 8.0, b.y + 9.6, 12.0, 12.0));
        match &clip.what {
            What::Picture(q) => c.thumb(&q.small, q.n, at(Box::new(b.x + 8.0, b.y + 4.0, 22.4, 22.4)), 5.0),
            What::Files(_) => sign("\u{E8B7}"),
            w => if let Some(k) = w.colour() {
                let s = at(Box::new(b.x + 8.0, b.y + 7.2, 16.0, 16.0));
                c.fill(k, 1.0, s, 8.0);
                c.dimmed(0.25, &|| c.circle(WHITE, 1.0, s));
            } else { sign(if w.sort() == Sort::Link { "\u{E71B}" } else { "\u{E8C8}" }) },
        }
        let again = t.again.is_some_and(|a| a.0 == clip.turn);
        write(&if again { "Copied".into() } else { clip.what.row() }, SAYS, if again { GREEN } else { WHITE }, Box::new(b.x + 33.6, b.y + 8.0, 228.0, 15.2));
    });
}

/// Which letter lies under the pointer.
pub fn letter(f: &Fonts, t: &Tray, x: f64) -> usize { f.letter(&t.search, SAYS, WORDS, x).unwrap_or(t.search.text.len()) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_can_be_pressed_where_it_is() {
        let f = Fonts::new(1.25).unwrap();
        let mut p = Page::default();
        let hit = |p: &Page, x, y| places(&f, p).into_iter().rev().find(|b| b.1.holds((x, y))).map(|b| b.0);
        assert_eq!([hit(&p, 320.0, 58.0), hit(&p, 607.0, 58.0), hit(&p, 400.0, 58.0), hit(&p, 60.0, 100.0)], [Some(Spot::Phone), None, Some(Spot::Search), None]);
        p.tray.add((0..9).map(|i| format!(r"C:\x\{i}")).chain([r"c:\X\3".into()]).collect());
        for i in 0..8 { let t = p.tray.clips.turn(); p.tray.clips.add(What::Words(format!("https://example.com/{i}")), t); }
        assert_eq!(p.tray.files.len(), 9);
        assert_eq!([hit(&p, 60.0, 110.0), hit(&p, 34.0, 82.0), hit(&p, 96.0, 82.0), hit(&p, 290.0, 190.0), hit(&p, 60.0, 207.0), hit(&p, 400.0, 90.0), hit(&p, 400.0, 108.0), hit(&p, 535.0, 58.0), hit(&p, 607.0, 58.0), hit(&p, 320.0, 58.0)],
            [Some(Spot::File(0)), Some(Spot::FileMore(0)), Some(Spot::FileCross(0)), Some(Spot::File(7)), None, Some(Spot::Clip(0)), None, Some(Spot::Sort(Sort::Link)), Some(Spot::ForgetClips), Some(Spot::EmptyShelf)]);
        (p.tray.files_scroll, p.tray.clips_scroll) = (999.0, 999.0);
        p.tray.settle();
        assert!((p.tray.files_scroll - 111.2).abs() < 1e-6 && (p.tray.clips_scroll - 146.4).abs() < 1e-6);
        assert_eq!([hit(&p, 60.0, 180.0), hit(&p, 400.0, 195.0)], [Some(Spot::File(8)), Some(Spot::Clip(7))]);
        p.tray.sort = Some(Sort::Words);
        p.tray.settle();
        assert_eq!((hit(&p, 400.0, 90.0), p.tray.clips_scroll), (None, 0.0));
        p.tray.shown = Some(r"C:\x\1".into());
        assert_eq!([hit(&p, 44.0, 90.0), hit(&p, 50.0, 120.0), hit(&p, 130.0, 120.0), hit(&p, 60.0, 180.0)], [Some(Spot::FileBack), Some(Spot::OpenFile), Some(Spot::Share), None]);
        assert_eq!([hit(&p, 170.0, 120.0), hit(&p, 250.0, 120.0), hit(&p, 299.0, 58.0)], [Some(Spot::ToPhone), Some(Spot::ShowFile), Some(Spot::Phone)]);
        p.tray.shown = Some(r"C:\x\a.bmp".into());
        assert_eq!([hit(&p, 50.0, 175.0), hit(&p, 100.0, 175.0)], [Some(Spot::Target(0)), Some(Spot::Target(1))]);
        p.tray.turning = Some(Turning { path: r"C:\x\a.bmp".into(), runs: true, part: None, made: None });
        assert_eq!(hit(&p, 50.0, 175.0), None);
    }
}
