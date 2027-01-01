//! The timer page, its notice and the closed island's rings: where things are, and how they are drawn. Places are in points
//! from the page's top left, as the C# island lays them out.

use crate::clocks::{Again, down, up, Kind, Notice, MOST};
use crate::colour::{Rgb, WHITE};
use crate::draw::{Box, Canvas};
use crate::field::leftwards;
use crate::page::{Page, Spot, GREY};
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::{length, notes, when};

pub const PRESETS: [(&str, f64); 9] = [("30s", 30.0), ("1m", 60.0), ("3m", 180.0), ("5m", 300.0), ("10m", 600.0), ("15m", 900.0), ("25m", 1500.0), ("45m", 2700.0), ("1h", 3600.0)];
pub const FOCUS: [(f64, f64); 4] = [(15.0, 3.0), (25.0, 5.0), (45.0, 10.0), (50.0, 10.0)];
const KINDS: [(Kind, &str); 4] = [(Kind::Timer, "Timer"), (Kind::Focus, "Focus"), (Kind::Stopwatch, "Stopwatch"), (Kind::Alarm, "Alarm")];

pub const FIELD: Box = Box::new(362.4, 46.4, 256.0, 28.0);
const WORDS: Box = Box::new(376.0, 52.0, 214.0, 16.8);
/// Everything that counts.
pub const BODY: Box = Box::new(18.0, 78.0, 604.0, 106.0);
const CLOCK: Box = Box::new(67.2, 92.8, 0.0, 68.8);
/// The closed island's timer.
pub const PILL: (f64, f64) = (262.0, 30.0);

pub const ORANGE: Rgb = [1.0, 0.624, 0.039];
pub const GREEN: Rgb = [0.188, 0.82, 0.345];
pub const BLUE: Rgb = [0.039, 0.518, 1.0];
pub const FIELD_FILL: Rgb = [0.11, 0.11, 0.118];
pub const BUTTON: Rgb = [0.227, 0.227, 0.235];
pub const PICKED: Rgb = [0.282, 0.282, 0.29];
pub const DIM: f64 = 0.239;
pub const FILL1: f64 = 0.141;
pub const FILL2: f64 = 0.078;
pub const HOVER: f64 = 0.18;

const BIG: Style = Style { face: Display, size: 52.0, weight: 300, side: Left };
pub const SMALL: Style = Style { face: Text, size: 11.5, weight: 600, side: Middle };
pub const TYPED: Style = Style { face: Text, size: 12.5, weight: 400, side: Left };

/// The length you typed, if there is one.
fn typed(p: &Page) -> Option<f64> { length::read(&p.field.string()).1 }

/// The big clock shows the length that plus and minus change: nothing counts and you typed no length.
fn setting(p: &Page) -> bool { p.clocks.kind == Kind::Timer && !p.clocks.active() && typed(p).is_none() }

fn big(p: &Page) -> String {
    let (c, now) = (&p.clocks, when::utc());
    match c.kind {
        Kind::Alarm => when::say(c.alarm, true),
        Kind::Stopwatch => up(c.stopwatch.elapsed(now)),
        Kind::Focus => down(c.focus_left(now)),
        Kind::Timer => down(c.timers.first().map_or_else(|| typed(p).unwrap_or(c.length), |t| t.remaining(now))),
    }
}

/// Minutes with their colon, and seconds.
fn parts(s: &str) -> (&str, &str) { s.split_at(s.rfind(':').map_or(0, |i| i + 1)) }

fn several(p: &Page) -> bool { p.clocks.kind == Kind::Timer && p.clocks.timers.len() > 1 }

fn tile(p: &Page, i: usize) -> Box {
    let x = 22.4 + (i % 3) as f64 * 200.8;
    if p.clocks.timers.len() <= 3 { Box::new(x, 98.4, 194.4, 64.0) } else { Box::new(x, 82.4 + (i / 3) as f64 * 51.2, 194.4, 44.8) }
}

/// The notice's own page is narrower: this far in.
fn notice_left(n: &Notice) -> f64 { (crate::draw::OPEN.0 - n.wide()) / 2.0 }

fn notice_places(f: &Fonts, n: &Notice) -> Vec<(Spot, Box, bool)> {
    let end = notice_left(n) + n.wide();
    let mut all = vec![(Spot::Dismiss, Box::new(end - 57.6, 22.4, 40.0, 40.0), true)];
    if n.again.is_some() { all.push((if let Some(Again::Later(_)) = n.again { Spot::Done } else { Spot::Again }, Box::new(end - 105.6, 22.4, 40.0, 40.0), true)); }
    if let Some(Again::Later(words)) = &n.again { let w = notes::postpones(f, words); all.push((Spot::Later, Box::new(end - 113.6 - w, 22.4, w, 40.0), true)); }
    all
}

/// What can be pressed now.
pub fn places(f: &Fonts, p: &Page) -> Vec<(Spot, Box, bool)> { if let Some(n) = p.notice() { notice_places(f, n) } else { page_places(f, p) } }

/// Everything that can be pressed on the page, and whether it can be now. What lies on top comes last.
fn page_places(f: &Fonts, p: &Page) -> Vec<(Spot, Box, bool)> {
    let c = &p.clocks;
    let mut all = Vec::new();
    let mut x = 24.0;
    for (k, name) in KINDS { let w = f.width(name, SMALL) + 24.0; all.push((Spot::Kind(k), Box::new(x, 48.0, w, 24.0), true)); x += w; }

    if several(p) {
        for i in 0..c.timers.len() {
            let t = tile(p, i);
            all.push((Spot::Pause(i), Box::new(t.x + 12.0, t.y + t.h / 2.0 - 12.0, 24.0, 24.0), true));
            all.push((Spot::Remove(i), Box::new(t.x + 166.4, t.y + t.h / 2.0 - 11.2, 22.4, 22.4), true));
        }
    } else {
        let time = big(p);
        let w = f.width(&time, BIG);
        if c.kind != Kind::Stopwatch {
            all.push((Spot::Less, Box::new(22.4, 115.2, 30.4, 30.4), c.can_adjust()));
            all.push((Spot::More, Box::new(CLOCK.x + w + 13.6, 115.2, 30.4, 30.4), c.can_adjust()));
        }
        if setting(p) {
            // the nearer side counts, so the colon and the space around the digits work too
            let first = f.width(parts(&time).0, BIG);
            all.push((Spot::Minutes, Box { w: first, ..CLOCK }, true));
            all.push((Spot::Seconds, Box { x: CLOCK.x + first, w: w - first, ..CLOCK }, true));
        }
        all.push((Spot::Reset, Box::new(475.2, 96.0, 65.6, 65.6), c.can_reset()));
        all.push((Spot::Start, Box::new(552.8, 96.0, 65.6, 65.6), true));
    }

    let mut row = |names: &mut dyn Iterator<Item = (Spot, String)>, can| {
        let mut x = 22.4;
        for (s, name) in names { let w = f.width(&name, SMALL) + 20.0; all.push((s, Box::new(x, 186.4, w, 24.0), can)); x += w + 6.4; }
    };
    match c.kind {
        Kind::Timer => {
            row(&mut PRESETS.iter().enumerate().map(|(i, n)| (Spot::Chip(i), n.0.to_string())), !c.full());
            all.push((Spot::Field, FIELD, !c.full()));
            all.push((Spot::Add, Box::new(592.0, 48.8, 22.4, 22.4), !c.full()));
        }
        Kind::Focus if !c.active() && !c.on_break => row(&mut FOCUS.iter().enumerate().map(|(i, n)| (Spot::Focus(i), format!("{} / {}", n.0, n.1))), true),
        _ => {}
    }
    all
}

/// What the page counts, in words: as long as this stays the same there is nothing to draw.
pub fn shown(p: &Page) -> String {
    if several(p) { let now = when::utc(); p.clocks.timers.iter().map(|t| down(t.remaining(now)) + " ").collect() } else { big(p) }
}

/// Something ended.
pub fn notice(c: &Canvas, f: &Fonts, p: &Page) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink, b| { let _ = f.write(c, s, style, ink, at(b)); };
    if let Some(n) = &p.told {
        let all = notice_places(f, n);
        let start = notice_left(n);
        let low = if let Some(Again::Saver(l)) = n.again { Some(l) } else { None };
        let ink = if low.is_some() { crate::page::RED } else if n.rest { GREEN } else { ORANGE };
        let disc = Box::new(start + 17.6, 20.0, 44.0, 44.0);
        c.fill(ink, DIM, at(disc), 22.0);
        if let Some(l) = low { crate::widgets::battery(c, at(Box::new(disc.x + 8.0, disc.y + 15.0, 28.0, 14.0)), l, false); } else { write(n.sign, Style { face: Icons, size: 19.0, weight: 400, side: Middle }, ink, disc); }
        let small = matches!(n.again, Some(Again::Later(_)));
        let wide = all.last().unwrap().1.x - start - if small { 86.4 } else { 76.4 } - if all.len() == 1 { 4.0 } else { 0.0 };
        let size = if small { 14.5 } else { 17.0 };
        let title = Style { face: Display, size, weight: 600, side: Left };
        let two = if small { f.halves(&n.title, title, wide) } else { None };
        let top = if two.is_some() { 16.0 } else if small { 25.6 } else { 24.0 };
        write(&n.caption, Style { side: Left, size: 11.0, ..SMALL }, GREY, Box::new(start + 74.4, top, wide, 14.4));
        let side = if leftwards(&n.title.encode_utf16().collect::<Vec<_>>()) { Right } else { Left };
        let line = Box::new(start + 74.4, top + 14.4, wide, if small { 19.2 } else { 22.4 });
        let (one, rest) = two.as_ref().map_or((&n.title, None), |t| (&t.0, Some(&t.1)));
        write(one, Style { side, ..title }, WHITE, line);
        if let Some(rest) = rest { write(rest, Style { side, ..title }, WHITE, Box { y: line.y + line.h, ..line }); }
        for (s, b, _) in &all {
            c.sized(at(*b), p.pressed(*s), &|| {
                let round = b.w / 2.0;
                if let (Spot::Later, Some(Again::Later(words))) = (*s, &n.again) {
                    return c.dimmed(if p.over == Some(*s) { 0.82 } else { 1.0 }, &|| { c.fill(BUTTON, 1.0, at(*b), b.h / 2.0); write(words, notes::LATER, WHITE, *b); });
                }
                if *s == Spot::Done {
                    if p.over == Some(*s) { c.fill(WHITE, HOVER, at(*b), round); } else { c.fill(GREEN, 1.0, at(*b), round); }
                    return write("\u{E73E}", Style { face: Icons, size: 15.0, weight: 400, side: Middle }, [0.0; 3], *b);
                }
                let (sign, size, own) = if *s == Spot::Dismiss { ("\u{E711}", 14.0, WHITE) } else { (match n.again { Some(Again::Phase) => "\u{E768}", Some(Again::Show) => "\u{E8FD}", Some(Again::Saver(_)) => "\u{E863}", _ => "\u{E72C}" }, 15.0, ink) };
                if p.over == Some(*s) { c.fill(WHITE, HOVER, at(*b), round); } else if *s == Spot::Dismiss { c.fill(BUTTON, 1.0, at(*b), round); } else { c.fill(ink, DIM, at(*b), round); }
                write(sign, Style { face: Icons, size, weight: 400, side: Middle }, own, *b);
            });
        }
    }
}

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let k = &p.clocks;
    let all = page_places(f, p);
    let now = when::utc();

    // what lies behind the buttons
    if let [(_, a, _), _, _, (_, b, _), ..] = all[..] { c.fill(FIELD_FILL, 1.0, at(Box::new(a.x - 1.6, 46.4, b.x + b.w - a.x + 4.0, 28.0)), 14.0); }
    if several(p) {
        for (i, t) in k.timers.iter().enumerate() {
            let (b, tall) = (tile(p, i), k.timers.len() <= 3);
            c.fill(WHITE, FILL2, at(b), 14.0);
            c.ring(at(b).x + 24.0, b.y + b.h / 2.0, 13.75, t.share(now), ORANGE, DIM);
            let (one, two) = if tall { (Box::new(b.x + 48.0, b.y + 9.6, 116.0, 14.4), Box::new(b.x + 48.0, b.y + 24.0, 116.0, 29.6)) } else { (Box::new(b.x + 48.0, b.y + 4.0, 116.0, 14.4), Box::new(b.x + 48.0, b.y + 18.4, 116.0, 21.6)) };
            write(&t.label(), Style { face: Text, size: 11.0, weight: 400, side: Left }, GREY, one);
            write(&down(t.remaining(now)), Style { face: Display, size: if tall { 22.0 } else { 16.0 }, weight: 600, side: Left }, if t.ends.is_some() { WHITE } else { GREY }, two);
        }
    } else {
        let time = big(p);
        let b = Box { w: 400.0, ..CLOCK };
        if setting(p) {
            let (m, s) = parts(&time);
            let (m_ink, s_ink) = if p.pick_seconds { (GREY, WHITE) } else { (WHITE, GREY) };
            write(m, BIG, m_ink, b);
            write(s, BIG, s_ink, Box { x: b.x + f.exact(m, BIG), ..b });
        } else {
            write(&time, BIG, if k.kind == Kind::Alarm && k.alarm_at.is_some() { ORANGE } else if k.kind == Kind::Focus && k.on_break { GREEN } else { WHITE }, b);
        }
        if let (Kind::Timer, Some(name)) = (k.kind, k.timers.first().and_then(|t| t.name.as_ref())) {
            let x = CLOCK.x + f.width(&time, BIG) + 60.0;
            write(name, Style { face: Text, size: 15.0, weight: 600, side: Left }, GREY, Box::new(x, 120.0, 150.0, 20.0));
        }
    }

    for (s, b, can) in &all {
        let (s, b, own) = (*s, *b, at(*b));
        let (over, round) = (p.over == Some(s), b.h / 2.0);
        // a button with words, as PillButton: the pointer dims it
        let pill = |ink: Rgb, a: f64, words: &str, size: f64, tone: Rgb| c.dimmed(if !can { 0.35 } else if over { 0.82 } else { 1.0 }, &|| { c.fill(ink, a, own, round); write(words, Style { size, ..SMALL }, tone, b); });
        let icon = |sign: &str, size: f64, tone: Rgb, back: f64| c.dimmed(if *can { 1.0 } else { 0.35 }, &|| {
            if over { c.fill(WHITE, HOVER, own, round); } else if back > 0.0 { c.fill(WHITE, back, own, round); }
            write(sign, Style { face: Icons, size, weight: 400, side: Middle }, tone, b);
        });
        c.sized(own, p.pressed(s), &|| match s {
            Spot::Kind(kind) => {
                if kind == k.kind { c.fill(PICKED, 1.0, own, 12.0); }
                write(KINDS.iter().find(|n| n.0 == kind).unwrap().1, SMALL, if kind == k.kind { crate::skin::ON_PICKED } else { GREY }, b);
            }
            Spot::Less => icon("\u{E738}", 12.0, WHITE, FILL2),
            Spot::More => icon("\u{E710}", 12.0, WHITE, FILL2),
            Spot::Reset => pill(BUTTON, 1.0, "Reset", 13.0, WHITE),
            Spot::Start => {
                let (words, go) = if k.kind == Kind::Alarm { if k.alarm_at.is_some() { ("Cancel", false) } else { ("Set", true) } } else if k.runs() { ("Pause", false) } else { (if k.active() { "Resume" } else { "Start" }, true) };
                if go { pill(ORANGE, DIM, words, 13.0, ORANGE) } else { pill(WHITE, FILL1, words, 13.0, WHITE) }
            }
            Spot::Chip(i) => c.dimmed(if *can { 1.0 } else { 0.45 }, &|| pill(WHITE, FILL1, PRESETS[i].0, 11.5, WHITE)),
            Spot::Focus(i) => pill(WHITE, FILL1, &format!("{} / {}", FOCUS[i].0, FOCUS[i].1), 11.5, WHITE),
            Spot::Pause(i) => icon(if k.timers[i].ends.is_some() { "\u{E769}" } else { "\u{E768}" }, 9.0, ORANGE, 0.0),
            Spot::Remove(_) => icon("\u{E711}", 8.0, GREY, 0.0),
            Spot::Field => c.dimmed(if *can { 1.0 } else { 0.45 }, &|| field(c, f, p, own)),
            Spot::Add => c.dimmed(if *can { 1.0 } else { 0.45 / 0.35 }, &|| icon("\u{E710}", 11.0, WHITE, 0.0)),
            _ => {}
        });
    }

    if k.kind == Kind::Focus {
        let x = all.iter().rev().find(|a| matches!(a.0, Spot::Focus(_))).map_or(22.4, |a| a.1.x + a.1.w + 14.4);
        let done = k.done_today(when::local());
        let round = if k.long_break() { "Long break".into() } else if k.on_break { "Break".into() } else { format!("Round {} of {}", k.round % crate::clocks::ROUNDS + 1, crate::clocks::ROUNDS) };
        write(&if done > 0 { format!("{round}  ·  {done} done today") } else { round }, Style { face: Text, size: 12.0, weight: 400, side: Left }, if k.on_break { GREEN } else { GREY }, Box::new(x, 190.4, 240.0, 16.0));
    }
}

fn field(c: &Canvas, f: &Fonts, p: &Page, own: Box) {
    c.fill(FIELD_FILL, 1.0, own, 14.0);
    c.pen(own, 14.0, 1.0);
    if p.field.typing { c.outline(p.tone().unwrap_or(BLUE), own, 14.0); }
    let b = Box { x: WORDS.x + c.edge(), ..WORDS };
    if p.field.text.is_empty() {
        let n = p.clocks.timers.len();
        let hint = if n >= MOST { "6 timers is the most" } else if n > 0 { "Add another, like “Tea 5 min”" } else { "Add a timer, like “Tea 5 min”" };
        let _ = f.write(c, hint, TYPED, GREY, b);
    }
    let _ = f.line(c, &p.field, TYPED, WHITE, p.tone().unwrap_or(BLUE), b);
}

/// Which letter lies under the pointer.
pub fn letter(f: &Fonts, p: &Page, x: f64) -> usize { f.letter(&p.field, TYPED, WORDS, x).unwrap_or(p.field.text.len()) }

/// The closed island: a ring for each timer, the next one to end first, and its time. `left`: where it begins.
pub fn pill(c: &Canvas, f: &Fonts, p: &Page, left: f64, wide: f64, low: f64) {
    let (k, now) = (&p.clocks, when::utc());
    let Some(kind) = k.compact() else { return };
    let next = if kind == Kind::Timer { k.upcoming(now) } else { vec![] };
    let ink = if kind == Kind::Focus && k.on_break { GREEN } else { ORANGE };
    let ring = |i: usize, share, a| c.dimmed(a, &|| c.ring(left + 22.0 + i as f64 * 25.0, 14.8 + low, 8.75, share, ink, DIM));
    let time = match kind {
        Kind::Timer => { for (i, t) in next.iter().take(3).enumerate() { ring(i, t.share(now), if i == 0 || t.ends.is_some() { 1.0 } else { 0.45 }); } down(next[0].remaining(now)) }
        Kind::Focus => { ring(0, k.focus_share(now), 1.0); down(k.focus_left(now)) }
        _ => { let t = k.stopwatch.elapsed(now); ring(0, t % 60.0 / 60.0, 1.0); up(t) }
    };
    let bold = Style { face: Display, size: 14.0, weight: 600, side: Right };
    let _ = f.write(c, &time, bold, ink, Box::new(left + wide - 114.0, 6.4 + low, 100.0, 18.4));
    let rings = next.len().clamp(1, 3) as f64;
    let more = next.len().saturating_sub(3);
    if more > 0 { let _ = f.write(c, &format!("+{more}"), Style { size: 11.0, side: Left, ..SMALL }, GREY, Box::new(left + 11.4 + 25.0 * rings, 8.0 + low, 30.0, 14.4)); }
    // which one the time belongs to, in whatever room is left
    let Some(name) = next.first().and_then(|t| if next.len() > 1 { Some(t.label()) } else { t.name.clone() }) else { return };
    let room = wide - 12.0 - rings * 25.0 - if more > 0 { 22.0 } else { 0.0 } - 14.0 - if time.len() > 5 { 58.0 } else { 40.0 } - 16.0;
    if room < 30.0 { return; }
    let style = Style { face: Text, size: 12.0, weight: 400, side: Left };
    let w = f.width(&name, style).min(room);
    let _ = f.write(c, &name, style, GREY, Box::new(left + wide - 14.0 - f.width(&time, bold) - 7.2 - w, 7.2 + low, w + 0.5, 16.0));
}

/// The ring that stands for it in the bubble, and its colour.
pub fn ring(p: &Page) -> (f64, Rgb) {
    let (k, now) = (&p.clocks, when::utc());
    match k.compact() {
        Some(Kind::Timer) => (k.upcoming(now).first().map_or(0.0, |t| t.share(now)), ORANGE),
        Some(Kind::Focus) => (k.focus_share(now), ORANGE),
        _ => (k.stopwatch.elapsed(now) % 60.0 / 60.0, ORANGE),
    }
}

/// What the closed island says, in words.
pub fn pill_shown(p: &Page) -> String {
    let (k, now) = (&p.clocks, when::utc());
    match k.compact() { None => String::new(), Some(Kind::Timer) => k.upcoming(now).iter().map(|t| down(t.remaining(now)) + " ").collect(), Some(Kind::Focus) => down(k.focus_left(now)), _ => up(k.stopwatch.elapsed(now)) }
}
