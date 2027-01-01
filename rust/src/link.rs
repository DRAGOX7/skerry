//! Your phone in the tray: a code to scan, and what is going on while it is connected. Places are in points from the page's top left,
//! as the C# island lays them out.

use crate::colour::{Rgb, WHITE};
use crate::draw::{Box, Canvas};
use crate::options::CARD;
use crate::page::{Page, Spot, DARK, GREY};
use crate::phone::Now;
use crate::qr::Code;
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::timers::{FILL1, GREEN, ORANGE, SMALL, TYPED};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Wall { #[default] Open, /** Windows may be asking now. */ Asks, /** It keeps phones out. */ Shut }

#[derive(Default)]
pub struct Link {
    /// It is there instead of the shelf.
    pub open: bool,
    pub code: Option<Code>,
    pub problem: Option<&'static str>,
    pub phone: Option<&'static str>,
    /// How many files the phone can have, and how to say that.
    pub offer: (usize, String),
    pub now: Option<Now>,
    /// What happened last.
    pub says: String,
    pub wall: Wall,
}

const EDGE: usize = 3;
const TEXT: Style = Style { size: 12.0, ..TYPED };
const BUTTON: Style = Style { size: 12.0, ..SMALL };
const END: f64 = 618.4;

/// The dots are whole pixels, so that their edges stay sharp: how large one is, and the whole code.
fn dots(c: &Code, scale: f64) -> (f64, f64) { let side = (c.n + 2 * EDGE) as f64; let one = (150.0 * scale / side).floor().max(1.0) / scale; (one, one * side) }

fn buttons(f: &Fonts, l: &Link) -> Vec<(Spot, Box, &'static str)> {
    let mut all = vec![];
    let mut x = END;
    let mut add = |s, words: &'static str| { let w = f.width(words, BUTTON) + 22.4; x -= w; all.push((s, Box::new(x, 180.0, w, 28.0), words)); x -= 8.0; };
    add(Spot::PhoneEnd, "Done");
    if l.problem.is_some() { add(Spot::PhoneNew, "Try again"); } else if l.phone.is_some() { add(Spot::PhoneNew, "New code"); }
    if l.wall == Wall::Shut && l.phone.is_none() && l.problem.is_none() { let w = f.width("Open", SMALL) + 22.4; all.push((Spot::PhoneWall, Box::new(END - w, 99.2, w, 24.0), "Open")); }
    all
}

pub fn places(f: &Fonts, p: &Page) -> Vec<(Spot, Box, Box)> { buttons(f, &p.link).into_iter().map(|(s, b, _)| (s, b, Box::new(b.x - 3.0, b.y - 3.0, b.w + 6.0, b.h + 6.0))).collect() }

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let (left, l) = (c.edge(), &p.link);
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink: Rgb, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let mut x = 22.4;
    if l.problem.is_some() {} else if l.phone.is_some() {
        let b = Box::new(x, 52.8, 118.4, 150.4);
        c.fill(CARD, 1.0, at(b), 16.0);
        write("\u{E8EA}", Style { face: Icons, size: 46.0, weight: 400, side: Middle }, GREEN, b);
        x += 138.4;
    } else if let Some(k) = &l.code {
        let (one, side) = dots(k, c.scale);
        let whole = |v: f64| (v * c.scale).round() / c.scale;
        let b = Box::new(x, whole(128.4 - side / 2.0 - 6.0), side + 12.0, side + 12.0);
        c.fill(WHITE, 1.0, at(b), 16.0);
        let (x0, y0) = (whole(left + b.x + 6.0) + EDGE as f64 * one, whole(b.y + 6.0) + EDGE as f64 * one);
        for (r, row) in k.dark.chunks(k.n).enumerate() {
            // dots that lie next to each other are one bar
            let mut i = 0;
            while i < k.n { let from = i; while i < k.n && row[i] { i += 1; } if i > from { c.square([0.0; 3], Box::new(x0 + from as f64 * one, y0 + r as f64 * one, (i - from) as f64 * one, one)); } i += 1; }
        }
        x += side + 32.0;
    }
    let wide = END - x;
    let (title, text) = match (l.problem, l.phone) {
        (Some(w), _) => ("Can't connect a phone".into(), w.to_string()),
        (_, Some(n)) => (format!("{n} is connected"), format!("On offer: {}. Drop more files here at any time.", if l.offer.0 == 0 { "The shelf has no files" } else { &l.offer.1 })),
        _ => ("Scan with your phone's camera".into(), format!("Your phone must be on the same Wi-Fi. {}", if l.offer.0 == 0 { "It can send files here.".into() } else { format!("On offer: {}.", l.offer.1) })),
    };
    write(&title, Style { face: Display, size: 16.0, weight: 600, side: Left }, WHITE, Box::new(x, 50.4, wide, 21.6));
    let lines = f.lines(c, &text, TEXT, GREY, at(Box::new(x, 76.0, wide, 0.0)), 16.0, 2);
    let mut y = 84.0 + lines;
    if l.problem.is_none() && l.phone.is_none() && l.wall != Wall::Open {
        let small = Style { size: 11.5, ..TYPED };
        if l.wall == Wall::Shut { write("Windows Firewall is blocking phones. Allow Skerry there.", small, ORANGE, Box::new(x, y + 4.0, wide - 60.0, 15.2)); y += 32.0; } else { write("If Windows asks, choose Allow.", small, ORANGE, Box::new(x, y - 0.8, wide, 15.2)); y += 23.2; }
    }
    if let Some(n) = l.now.as_ref().filter(|_| l.problem.is_none()) {
        write(&format!("{} {}", if n.coming { "Getting" } else { "Sending" }, n.name), TEXT, WHITE, Box::new(x, y, wide, 16.0));
        let track = at(Box::new(x, y + 22.8, wide, 4.0));
        c.slider(Box { y: track.y - 5.0, h: 14.0, ..track }, 4.0, n.part, None, false, false, false);
    } else if l.problem.is_none() { write(&l.says, TEXT, WHITE, Box::new(x, y, wide, 16.0)); }
    write("Encrypted, straight over your Wi-Fi", Style { size: 11.0, ..TYPED }, DARK, Box::new(x, 186.4, 300.0, 14.4));
    for (s, b, words) in buttons(f, l) {
        let bare = s == Spot::PhoneNew;
        c.sized(at(b), p.pressed(s), &|| c.dimmed(if p.over == Some(s) { 0.82 } else { 1.0 }, &|| {
            if !bare { c.fill(WHITE, FILL1, at(b), b.h / 2.0); }
            write(words, if s == Spot::PhoneWall { SMALL } else { BUTTON }, if bare { GREY } else { WHITE }, b);
        }));
    }
}
