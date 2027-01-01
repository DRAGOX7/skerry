//! The controls page: switches of Windows, and the apps, folders and links you open most. Places are in points from the page's
//! top left, as the C# island lays them out.

use crate::colour::{Rgb, WHITE};
use crate::draw::{Box, Canvas};
use crate::field::Field;
use crate::files::there;
use crate::options::CARD;
use crate::page::{Page, Spot, GREY, NOWHERE};
use crate::switches::{States, Switch};
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::timers::{BLUE, FIELD_FILL, FILL1, FILL2, HOVER, PICKED, SMALL, TYPED};

/// `Read` and `Pick`: text or a colour from the screen. `Into`: translates what you copied. `Open`: its page in Windows' settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Does { Turn(Switch), Awake, Shot, Read, Pick, Output, Mirror, Roll, Into, Todo, Focus, Hide, Open }
impl Does { /** It is on or off. */ fn turns(self) -> bool { matches!(self, Does::Turn(_) | Does::Awake | Does::Focus | Does::Hide) } }
pub struct Tile {
    pub does: Does,
    /// Its name in the file.
    pub id: &'static str,
    pub sign: &'static str,
    pub name: &'static str,
    /// Green when on, not blue.
    green: bool,
    pub page: Option<&'static str>,
    /// When it is off, or what it does.
    rests: &'static str,
    word: &'static str,
    pub about: &'static str,
}
#[allow(clippy::too_many_arguments)]
const fn tile(does: Does, id: &'static str, sign: &'static str, name: &'static str, green: bool, page: Option<&'static str>, rests: &'static str, word: &'static str, about: &'static str) -> Tile { Tile { does, id, sign, name, green, page, rests, word, about } }
pub const TILES: [Tile; 20] = [
    tile(Does::Turn(Switch::Wifi), "wifi", "\u{E701}", "Wi-Fi", false, Some("ms-settings:network-wifi"), "\u{E701}", "Off", ""),
    tile(Does::Turn(Switch::Bluetooth), "bluetooth", "\u{E702}", "Bluetooth", false, Some("ms-settings:bluetooth"), "\u{E702}", "Off", ""),
    tile(Does::Turn(Switch::Mic), "mic", "\u{E720}", "Microphone", true, Some("ms-settings:sound"), "\u{F781}", "Muted", ""),
    tile(Does::Turn(Switch::Dark), "dark", "\u{E708}", "Dark mode", false, Some("ms-settings:colors"), "\u{E708}", "Off", ""),
    tile(Does::Turn(Switch::Captions), "captions", "\u{E7F0}", "Live captions", true, Some("ms-settings:easeofaccess-closedcaptioning"), "\u{E7F0}", "Off", ""),
    tile(Does::Shot, "shot", "\u{F408}", "Screenshot", false, None, "\u{F408}", "Pick an area", "pick an area"),
    tile(Does::Open, "airplane", "\u{E709}", "Airplane mode", false, Some("ms-settings:network-airplanemode"), "\u{E709}", "Open settings", "open settings"),
    tile(Does::Open, "energy", "\u{E863}", "Energy saver", false, Some("ms-settings:batterysaver"), "\u{E863}", "Open settings", "open settings"),
    tile(Does::Awake, "awake", "\u{EC32}", "Keep awake", false, Some("ms-settings:powersleep"), "\u{EC32}", "Off", "no sleep, screen stays on"),
    tile(Does::Read, "ocr", "\u{E8E9}", "Copy text", false, None, "\u{E8E9}", "From the screen", "from the screen"),
    tile(Does::Pick, "colour", "\u{EF3C}", "Pick a colour", false, None, "\u{EF3C}", "From the screen", "from the screen"),
    tile(Does::Turn(Switch::Sound), "mute", "\u{E767}", "Sound", true, Some("ms-settings:sound"), "\u{E74F}", "Muted", ""),
    tile(Does::Output, "output", "\u{E7F6}", "Switch output", false, None, "\u{E7F6}", "Next speaker", "next speaker or headphones"),
    tile(Does::Mirror, "mirror", "\u{E722}", "Mirror", false, None, "\u{E722}", "Check your look", "check your look"),
    tile(Does::Roll, "prompter", "\u{E7BC}", "Teleprompter", false, None, "\u{E7BC}", "Reads your note", "rolls your note past"),
    tile(Does::Into, "translateclip", "\u{E8C1}", "Translate", false, None, "\u{E8C1}", "What you copied", "what you copied"),
    tile(Does::Todo, "todo", "\u{E73A}", "New to-do", false, None, "\u{E73A}", "Write it down", "write it down"),
    tile(Does::Focus, "focus", "\u{E823}", "Focus", false, None, "\u{E823}", "Start a session", ""),
    tile(Does::Hide, "hidden", "\u{E7B3}", "Private island", false, None, "\u{E7B3}", "Off", "left out of screen sharing"),
    tile(Does::Open, "bluelight", "\u{F08C}", "Night light", false, Some("ms-settings:nightlight"), "\u{F08C}", "Open settings", "open settings"),
];
pub const MOST: usize = 12;

#[derive(Clone, PartialEq, Debug)]
pub struct Short { pub name: String, pub target: String }

pub struct Controls {
    /// Those on the page, in your order.
    pub tiles: Vec<usize>,
    pub states: States,
    pub awake: bool,
    pub shorts: Vec<Short>,
    pub scroll: f64,
    /// You are adding one, and what you typed was no use.
    pub adds: bool,
    pub wrong: bool,
    pub link: Field,
}

impl Default for Controls { fn default() -> Self { Self { tiles: vec![0, 1, 2, 3, 8, 4, 11, 5], states: States::default(), awake: false, shorts: vec![], scroll: 0.0, adds: false, wrong: false, link: Field::sized(1000, false) } } }

impl Controls {
    pub fn save_tiles(&self) -> String { self.tiles.iter().map(|i| format!("{}\n", TILES[*i].id)).collect() }
    pub fn load_tiles(&mut self, text: &str) { self.tiles.clear(); for i in text.lines().filter_map(|l| TILES.iter().position(|t| t.id == l.trim())) { if self.tiles.len() < MOST && !self.tiles.contains(&i) { self.tiles.push(i); } } }
    fn rows(&self) -> usize { self.tiles.len().div_ceil(4) }
    pub fn size(&self) -> (f64, f64) { (crate::draw::OPEN.0, crate::draw::OPEN.1 + 52.0 * (self.rows() as f64 - 2.0).max(0.0)) }
    /// How far the row with your own things is from where two rows of switches leave it.
    fn low(&self) -> f64 { [-52.8, -25.6, 0.0, 52.8][self.rows().min(3)] }
    pub fn end(&self) -> f64 { (self.shorts.len() as f64 * PITCH - VIEW.w).max(0.0) }
    pub fn save(&self) -> String { self.shorts.iter().map(|s| format!("{}\t{}\n", s.name, s.target)).collect() }
    pub fn load(&mut self, text: &str) { self.shorts = text.lines().filter_map(|l| l.split_once('\t')).filter(|l| !l.1.trim().is_empty()).map(|l| Short { name: l.0.into(), target: l.1.into() }).collect(); }

    /// Adds what was typed or chosen. False when it leads nowhere.
    pub fn add(&mut self, typed: &str) -> bool {
        let Some(target) = target(typed) else { return false };
        if !self.shorts.iter().any(|s| s.target.to_lowercase() == target.to_lowercase()) { self.shorts.push(Short { name: name(&target), target }); }
        self.scroll = self.end();
        true
    }
}

fn web(t: &str) -> bool { t.to_lowercase().starts_with("http") }

/// What was typed as something Windows can open.
pub fn target(typed: &str) -> Option<String> {
    let s = typed.trim().trim_matches('"').trim();
    if s.is_empty() || s.contains(['\t', '\n', '\r']) { return None; }
    let s = expand(s);
    if there(&s) && (s.contains(['\\', '/', ':'])) { return Some(s); }
    let low = s.to_lowercase();
    if crate::clips::link(&s) && !low.starts_with("ftp:") || low.strip_prefix("ms-settings:").is_some_and(|r| !r.contains(char::is_whitespace)) { return Some(s); }
    // "youtube.com/feed": a web address without its https://
    let host = s.split(['/', '?', '#']).next()?;
    let good = |p: &str| !p.is_empty() && p.len() < 64 && !p.starts_with('-') && !p.ends_with('-') && p.chars().all(|c| c.is_alphanumeric() || c == '-');
    (!s.contains([' ', '\\', ':']) && host.contains('.') && host.split('.').all(good) && !host.split('.').all(|p| p.bytes().all(|b| b.is_ascii_digit()))).then(|| format!("https://{s}"))
}

pub fn expand(s: &str) -> String {
    use windows::{core::HSTRING, Win32::System::Environment::ExpandEnvironmentStringsW};
    let (s, mut b) = (HSTRING::from(s), vec![0u16; 4096]);
    let n = unsafe { ExpandEnvironmentStringsW(&s, Some(&mut b)) } as usize;
    if n == 0 || n > b.len() { s.to_string() } else { String::from_utf16_lossy(&b[..n - 1]) }
}

pub fn name(target: &str) -> String {
    if web(target) && let Some(host) = target.split("://").nth(1).and_then(|r| r.split(['/', '?', '#']).next()) { let h = host.to_lowercase(); return h.strip_prefix("www.").unwrap_or(&h).into(); }
    let n = crate::clips::name(target);
    let low = n.to_lowercase();
    [".lnk", ".exe", ".url"].iter().find(|e| low.ends_with(**e) && n.len() > 4).map_or(n, |_| &n[..n.len() - 4]).into()
}

/// Nothing: there is no such thing on this PC.
pub fn state(p: &Page, d: Does) -> Option<bool> { match d { Does::Turn(s) => p.controls.states[s as usize], Does::Awake => Some(p.controls.awake), Does::Focus => Some(p.clocks.focus.active()), Does::Hide => Some(p.set.on(crate::settings::Item::Capture)), _ => None } }

const ACROSS: [f64; 4] = [22.4, 172.8, 323.2, 474.4];
fn nth(i: usize) -> Box { Box::new(ACROSS[i % 4], 49.6 + 52.8 * (i / 4) as f64, 144.0, 46.4) }
pub fn top(p: &Page) -> Box { Box::new(20.0, 46.0, 602.0, 0.4 + 52.8 * p.controls.rows().max(1) as f64) }
fn down(p: &Page, b: Box) -> Box { Box { y: b.y + p.controls.low(), ..b } }
pub fn low(p: &Page) -> Box { down(p, Box::new(20.0, 158.0, 602.0, 54.0)) }
pub fn field(p: &Page) -> Box { down(p, FIELD) }
const VIEW: Box = Box::new(22.4, 160.0, 558.4, 49.6);
const PITCH: f64 = 77.6;
fn short(p: &Page, i: usize) -> Box { Box::new(22.4 + PITCH * i as f64 - p.controls.scroll, 160.8 + p.controls.low(), 73.6, 48.0) }
fn cross(b: Box) -> Box { Box::new(b.x + b.w - 16.0, b.y, 16.0, 16.0) }
/// What can be seen of it.
fn cut(b: Box) -> Option<Box> { let (a, z) = (b.x.max(VIEW.x), (b.x + b.w).min(VIEW.x + VIEW.w)); (z - a > 1.0).then_some(Box { x: a, w: z - a, ..b }) }
const PLUS: Box = Box::new(584.8, 168.0, 33.6, 33.6);
const FIELD: Box = Box::new(22.4, 169.6, 432.0, 30.4);
const WORDS: Box = Box::new(35.2, 176.8, 408.8, 16.8);
const BROWSE: Box = Box::new(460.8, 169.6, 72.0, 30.4);
const SAVE: Box = Box::new(539.2, 169.6, 44.8, 30.4);
const LEAVE: Box = Box::new(590.4, 170.4, 28.0, 28.0);

/// What can be pressed, and the part to draw again when the pointer comes or goes. What lies on top comes last.
pub fn places(p: &Page) -> Vec<(Spot, Box, Box)> {
    let near = |b: Box| Box::new(b.x - 3.0, b.y - 3.0, b.w + 6.0, b.h + 6.0);
    let mut all: Vec<_> = p.controls.tiles.iter().enumerate().map(|(n, i)| (Spot::Tile(*i), nth(n), near(nth(n)))).collect();
    if p.controls.adds {
        all.push((Spot::Link, field(p), NOWHERE));
        for (s, b) in [(Spot::Browse, BROWSE), (Spot::SaveShort, SAVE), (Spot::LeaveShort, LEAVE)].map(|a| (a.0, down(p, a.1))) { all.push((s, b, near(b))); }
        return all;
    }
    for i in 0..p.controls.shorts.len() {
        let b = short(p, i);
        let Some(seen) = cut(b) else { continue };
        all.push((Spot::Short(i), seen, seen));
        if let Some(c) = cut(cross(b)) { all.push((Spot::ShortCross(i), c, seen)); }
    }
    let plus = down(p, PLUS);
    all.push((Spot::AddShort, plus, near(plus)));
    all
}

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink: Rgb, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let (own, says) = (&p.controls, Style { size: 11.0, ..TYPED });
    for (n, i) in own.tiles.iter().enumerate() {
        let (i, t) = (*i, &TILES[*i]);
        let (b, on, turns) = (nth(n), state(p, t.does), t.does.turns());
        c.dimmed(if turns && on.is_none() { 0.5 } else { 1.0 }, &|| {
            if p.over == Some(Spot::Tile(i)) { c.fill(WHITE, FILL1, at(b), 15.0); } else { c.fill(CARD, 1.0, at(b), 15.0); }
            let ring = at(Box::new(b.x + 8.8, b.y + 8.0, 30.4, 30.4));
            if on == Some(true) { c.fill(p.tone().unwrap_or(if t.green { crate::skin::SWITCH_ON } else { BLUE }), 1.0, ring, 15.2); } else { c.fill(WHITE, FILL1, ring, 15.2); }
            write(if on == Some(false) { t.rests } else { t.sign }, Style { face: Icons, size: 14.0, weight: 400, side: Middle }, if on == Some(true) { crate::skin::ON_COLOUR } else { WHITE }, Box::new(b.x + 16.8, b.y + 16.0, 14.4, 14.4));
            write(t.name, Style { size: 12.0, weight: 600, ..TYPED }, WHITE, Box::new(b.x + 48.0, b.y + 8.0, 88.0, 16.0));
            write(if !turns { t.word } else { match on { Some(true) => "On", Some(false) => t.word, None => "Not available" } }, says, GREY, Box::new(b.x + 48.0, b.y + 24.0, 88.0, 14.4));
        });
    }

    let icon = |s: Spot, b: Box, sign: &str, size: f64, back: Option<(Rgb, f64)>| c.sized(at(b), p.pressed(s), &|| {
        if p.over == Some(s) { c.fill(WHITE, HOVER, at(b), b.h / 2.0); } else if let Some(k) = back { c.fill(k.0, k.1, at(b), b.h / 2.0); }
        write(sign, Style { face: Icons, size, weight: 400, side: Middle }, WHITE, b);
    });
    if own.adds {
        let blue = p.tone().unwrap_or(BLUE);
        let words_at = down(p, WORDS);
        c.fill(FIELD_FILL, 1.0, at(field(p)), 12.0);
        c.pen(at(field(p)), 12.0, 1.0);
        if own.link.typing { c.outline(blue, at(field(p)), 12.0); }
        if own.link.text.is_empty() { write(if own.wrong { "That isn't a link or a path that exists" } else { "Paste a link or a path" }, TYPED, GREY, words_at); }
        let _ = f.line(c, &own.link, TYPED, WHITE, blue, at(words_at));
        for (s, b, words, strong) in [(Spot::Browse, BROWSE, "Browse…", false), (Spot::SaveShort, SAVE, "Add", true)] {
            let b = down(p, b);
            c.sized(at(b), p.pressed(s), &|| c.dimmed(if p.over == Some(s) { 0.82 } else { 1.0 }, &|| {
                c.fill(WHITE, if strong { 1.0 } else { FILL1 }, at(b), b.h / 2.0);
                write(words, Style { size: 12.0, ..SMALL }, if strong { [0.0; 3] } else { WHITE }, b);
            }));
        }
        return icon(Spot::LeaveShort, down(p, LEAVE), "\u{E711}", 11.0, None);
    }
    if own.shorts.is_empty() { write("Add the apps, folders and links you open most", Style { size: 11.5, ..TYPED }, GREY, down(p, Box::new(26.4, 177.6, 540.0, 15.2))); }
    c.inside(at(down(p, VIEW)), &|| for (i, s) in own.shorts.iter().enumerate() {
        let b = short(p, i);
        if cut(b).is_none() { continue; }
        let over = matches!(p.over, Some(Spot::Short(n) | Spot::ShortCross(n)) if n == i);
        if over { c.fill(WHITE, FILL2, at(b), 12.0); }
        let low = if let Some(Some(k)) = p.icons.get(&s.target) { c.stamp(&k.px, k.n, at(Box::new(b.x + 25.8, b.y + 4.8, 22.0, 22.0))); 29.6 } else {
            write(if web(&s.target) { "\u{E774}" } else { "\u{E8A5}" }, Style { face: Icons, size: 17.0, weight: 400, side: Middle }, GREY, Box::new(b.x + 28.0, b.y + 7.2, 16.8, 16.8));
            27.2
        };
        write(&s.name, Style { size: 10.5, side: Middle, ..TYPED }, GREY, Box::new(b.x + 4.0, b.y + low, 65.6, 13.6));
        if over { icon(Spot::ShortCross(i), cross(b), "\u{E711}", 7.0, Some((PICKED, 1.0))); }
    });
    icon(Spot::AddShort, down(p, PLUS), "\u{E710}", 13.0, Some((WHITE, FILL2)));
}

/// Which letter lies under the pointer.
pub fn letter(f: &Fonts, own: &Controls, x: f64) -> usize { f.letter(&own.link, TYPED, WORDS, x).unwrap_or(own.link.text.len()) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_knows_what_can_be_opened() {
        let me = std::env::current_exe().unwrap().display().to_string();
        assert_eq!(target(&format!(" \"{me}\" ")), Some(me));
        assert!(target("%SystemRoot%").is_some_and(|t| t.contains(":\\")));
        for (t, to) in [("youtube.com/feed", "https://youtube.com/feed"), ("https://example.com", "https://example.com"), ("mailto:a@example.com", "mailto:a@example.com"), ("ms-settings:sound", "ms-settings:sound"), ("a-b.example.org?x=1", "https://a-b.example.org?x=1")] { assert_eq!(target(t).as_deref(), Some(to)); }
        for t in ["", "  ", "harbour", "harbour.", ".com", "two words.com", r"C:\no such\file.txt", "javascript:alert(1)", "file:///C:/x", "1.2.3.4", "a..b", "x\ty.com"] { assert_eq!(target(t), None, "{t}"); }
        assert_eq!([name("https://www.Example.com/a?b"), name(r"C:\x\Boat Plan.lnk"), name(r"C:\x\Winter berth\"), name(r"C:\x\a.txt"), name("ms-settings:sound")], ["example.com", "Boat Plan", "Winter berth", "a.txt", "ms-settings:sound"]);
    }

    #[test]
    fn shortcuts_are_kept_and_pressed_where_they_are() {
        let mut p = Page::default();
        for i in 0..9 { assert!(p.controls.add(&format!("site{i}.com"))); }
        assert!(p.controls.add("SITE3.com") && !p.controls.add("nothing") && p.controls.shorts.len() == 9);
        let mut again = Controls::default();
        again.load(&(p.controls.save() + "broken\nempty\t\n"));
        assert_eq!(again.shorts, p.controls.shorts);
        let hit = |p: &Page, x, y| places(p).into_iter().rev().find(|b| b.1.holds((x, y))).map(|b| b.0);
        assert!((p.controls.scroll - 140.0).abs() < 1e-6);
        p.controls.scroll = 0.0;
        assert_eq!([hit(&p, 60.0, 190.0), hit(&p, 90.0, 165.0), hit(&p, 575.0, 190.0), hit(&p, 600.0, 185.0), hit(&p, 60.0, 70.0), hit(&p, 540.0, 120.0)], [Some(Spot::Short(0)), Some(Spot::ShortCross(0)), Some(Spot::Short(7)), Some(Spot::AddShort), Some(Spot::Tile(0)), Some(Spot::Tile(5))]);
        // one row less and the rest moves up, a third one and it moves down
        p.controls.load_tiles("todo\nwifi\nnonsense\ntodo\n");
        assert_eq!((p.controls.tiles.clone(), p.controls.save_tiles(), p.controls.size().1), (vec![16, 0], "todo\nwifi\n".into(), 228.0));
        assert_eq!([hit(&p, 60.0, 70.0), hit(&p, 540.0, 70.0), hit(&p, 600.0, 160.0)], [Some(Spot::Tile(16)), None, Some(Spot::AddShort)]);
        p.controls.load_tiles(&TILES.map(|t| t.id.to_string() + "\n").concat());
        assert_eq!((p.controls.tiles.len(), p.controls.size().1, hit(&p, 600.0, 238.0)), (12, 280.0, Some(Spot::AddShort)));
        p.controls.load_tiles("");
        assert_eq!((hit(&p, 60.0, 70.0), hit(&p, 600.0, 132.0)), (None, Some(Spot::AddShort)));
        p.controls.tiles = Controls::default().tiles;
        p.controls.adds = true;
        assert_eq!([hit(&p, 60.0, 185.0), hit(&p, 500.0, 185.0), hit(&p, 560.0, 185.0), hit(&p, 600.0, 185.0)], [Some(Spot::Link), Some(Spot::Browse), Some(Spot::SaveShort), Some(Spot::LeaveShort)]);
    }
}
