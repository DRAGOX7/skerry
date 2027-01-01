//! The looks. Everything in the island is written in the colours of the black look; the others say here what becomes of each of
//! them. So a page is drawn by the same lines on black, on fabric and on white paper.

use crate::colour::Rgb;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Skin { #[default] Black, Suit, Spark, Sketch, Colony, Glass, Pixel, Neon, Doodle, Retro, Window, Sticker, Ink }

/// Its name, what it is, the circle for it, the drawing inside that (in a box of 36 by 36), and whether that is filled or drawn in lines.
pub struct Sign { pub name: &'static str, pub detail: &'static str, pub circle: u32, pub drawing: &'static str, pub ink: u32, pub filled: bool }

/// White that stays white on a coloured button, and white on what is picked.
pub const ON_COLOUR: Rgb = [1.0, 0.9985, 1.0];
pub const ON_PICKED: Rgb = [0.9985, 1.0, 1.0];
/// The pill behind the tab you are on: as dark as a button there, and ink on paper.
pub const PICKED: f64 = 0.1425;
/// A switch that is on.
pub const SWITCH_ON: Rgb = [0.188, 0.82, 0.3492];

/// What something is for, on the light looks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone { Text, OnText, Secondary, Tertiary, Body, Nav, Fill1, Fill2, Hover, Track, Thumb, Page, Card, Field, Inset, Lift, Raised, Button, Knob, Chosen, Off, Picked, PickedPart, OnPicked, Dash, Shade, Edge, Hard, Orange, OrangeDim, RedDim, Green, GreenDim, Blue, BlueDim, Red, Accent, SwitchOn }
use Tone::*;
const TONES: usize = SwitchOn as usize + 1;

/// On white paper.
const WHITE: [u32; TONES] = [0xFF0A0A0A, 0xFFFFFFFF, 0xFF4A4A4F, 0xFF5F5F64, 0xFF2E2E32, 0xFF2E2E32, 0x1C000000, 0x10000000, 0x26000000, 0x33000000, 0x80000000,
    0xFFFFFFFF, 0xFFFFFFFF, 0xFFF1F1EE, 0xFFEBEBE7, 0xFFE4E4DF, 0xFFE4E4DF, 0xFFE4E4DF, 0xFFD6D6D0, 0xFFD9E6F7, 0xFFA9A9A6, 0xFF0A0A0A, 0xFF0A0A0A, 0xFFFFFFFF, 0xFF68686D, 0xFF0A0A0A, 0xFF0A0A0A, 0xFF33322E,
    0xFF944800, 0x33FF9F0A, 0x33FF453A, 0xFF176E2F, 0x3330D158, 0xFF0A58C2, 0x260A84FF, 0xFFBE241A, 0xFF0A58C2, 0xFF0A0A0A];
/// What is different on cream, on grey, and on white with rose ink.
const CREAM: [(Tone, u32); 24] = [(Text, 0xFF33322E), (OnText, 0xFFFBF4E8), (Secondary, 0xFF56544B), (Tertiary, 0xFF625F55), (Body, 0xFF403F3A), (Nav, 0xFF403F3A), (Page, 0xFFFBF4E8), (Card, 0xFFFFFCF5), (Field, 0xFFF3EBDC), (Inset, 0xFFEFE6D5),
    (Lift, 0xFFEADFCB), (Raised, 0xFFEADFCB), (Button, 0xFFEADFCB), (Knob, 0xFFD9CDB6), (Chosen, 0xFFE6DBC4), (Off, 0xFFA8A294), (Picked, 0xFF33322E), (PickedPart, 0xFF33322E), (OnPicked, 0xFFFBF4E8), (Dash, 0xFF68655B), (Shade, 0xFF33322E), (Edge, 0xFF33322E), (SwitchOn, 0xFF33322E), (Hard, 0xFF33322E)];
const PLAIN: [(Tone, u32); 28] = [(Text, 0xFF10131C), (Secondary, 0xFF3B3D46), (Tertiary, 0xFF484A53), (Body, 0xFF24262E), (Nav, 0xFF24262E), (Fill1, 0xFFD5D3CE), (Fill2, 0x18000000), (Page, 0xFFD5D3CE), (Card, 0xFFF4F3F0), (Field, 0xFFFFFFFF), (Inset, 0xFFE3E1DD),
    (Lift, 0xFFD5D3CE), (Raised, 0xFFC9C7C1), (Button, 0xFFD5D3CE), (Knob, 0xFFB9B7B1), (Chosen, 0xFFC9D6F2), (Off, 0xFF8B8983), (Picked, 0xFF1E4DB7), (PickedPart, 0xFF1E4DB7), (Dash, 0xFF55575E), (Shade, 0xFF10131C), (Edge, 0xFF10131C), (SwitchOn, 0xFF1E4DB7),
    (Orange, 0xFF7D3D00), (Green, 0xFF125C26), (Blue, 0xFF1E4DB7), (Red, 0xFFA01B13), (Accent, 0xFF1E4DB7)];
const CANDY: [(Tone, u32); 32] = [(Text, 0xFF702A45), (Secondary, 0xFF874360), (Tertiary, 0xFF904D69), (Body, 0xFF7A3450), (Nav, 0xFF7A3450), (Fill1, 0xFFFDDFEA), (Fill2, 0x26F396B8), (Hover, 0x40F396B8), (Track, 0x33A8506F), (Thumb, 0xFFD58FA9), (Field, 0xFFFFF7FA),
    (Inset, 0xFFFEEBF2), (Lift, 0xFFFDDFEA), (Raised, 0xFFFDDFEA), (Button, 0xFFFDDFEA), (Knob, 0xFFF8CADC), (Chosen, 0xFFD6E7FC), (Off, 0xFFCDA6B5), (Picked, 0xFFFBC4D8), (PickedPart, 0xFFFBC4D8), (OnPicked, 0xFF702A45), (Dash, 0xFFA8506F), (Shade, 0xFF702A45),
    (Edge, 0xFFA8506F), (SwitchOn, 0xFFD35C88), (Accent, 0xFFB03468), (Orange, 0xFF8A4200), (Green, 0xFF1B6B33), (Blue, 0xFF2A58A8), (Red, 0xFFB01E32), (Hard, 0xFFF9C4D9), (Page, 0xFFFFFFFF)];
/// What stands on the blue title bar has colours of its own, and so has the tab on the pastel one.
const ON_BLUE: [(Tone, u32); 10] = [(Text, 0xFFFFFFFF), (Secondary, 0xFFE6ECFC), (Shade, 0xFFFFFFFF), (Fill2, 0x33FFFFFF), (Hover, 0x40FFFFFF), (Picked, 0xFFD5D3CE), (OnPicked, 0xFF10131C), (Red, 0xFFFFB3AB), (Green, 0xFF9BE8AE), (Accent, 0xFFFFFFFF)];

/// The colours of the black look and what they are for. Those with their own strength first.
const SOLID: [(Rgb, Tone); 20] = [([1.0; 3], Text), (ON_PICKED, OnPicked), ([0.557, 0.557, 0.576], Secondary), ([0.388, 0.388, 0.4], Tertiary), ([0.82, 0.82, 0.839], Body), ([0.78, 0.78, 0.8], Nav), ([0.0784, 0.0784, 0.0863], Card), ([0.11, 0.11, 0.118], Field),
    ([0.141, 0.141, 0.149], Inset), ([0.141; 3], Inset), ([0.165, 0.165, 0.173], Lift), ([0.173, 0.173, 0.18], Raised), ([0.227, 0.227, 0.235], Button), ([0.282, 0.282, 0.29], PickedPart), ([0.149, 0.196, 0.247], Chosen), ([0.224, 0.224, 0.239], Off), (SWITCH_ON, SwitchOn),
    ([1.0, 0.624, 0.039], Orange), ([0.188, 0.82, 0.345], Green), ([1.0, 0.271, 0.227], Red)];
const PALE: [(f64, Tone); 8] = [(PICKED, Picked), (0.141, Fill1), (0.078, Fill2), (0.18, Hover), (0.239, Track), (0.2, Track), (0.4, Thumb), (0.55, Shade)];

pub const fn rgb(v: u32) -> Rgb { [(v >> 16 & 255) as f64 / 255.0, (v >> 8 & 255) as f64 / 255.0, (v & 255) as f64 / 255.0] }
pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) }
fn same(a: Rgb, b: Rgb) -> bool { a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.0009) }
pub fn light(c: Rgb) -> f64 { let l = |v: f64| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }; 0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2]) }
pub fn contrast(a: Rgb, b: Rgb) -> f64 { let (a, b) = (light(a), light(b)); (a.max(b) + 0.05) / (a.min(b) + 0.05) }

/// The glass shows what is really behind it, so that its greys have to be lighter.
pub static LIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub const PINK: Rgb = rgb(0xFF4A96);
pub const CYAN: Rgb = rgb(0x46D6FF);
pub const AMBER: Rgb = rgb(0xFFB04C);

impl Skin {
    pub const ALL: [Self; 13] = [Self::Black, Self::Suit, Self::Spark, Self::Sketch, Self::Colony, Self::Glass, Self::Pixel, Self::Neon, Self::Doodle, Self::Retro, Self::Window, Self::Sticker, Self::Ink];
    pub fn of(n: i64) -> Self { Self::ALL[(n as usize).min(12)] }

    /// On light paper. A window with a title bar.
    pub fn paper(self) -> bool { matches!(self, Self::Doodle | Self::Retro | Self::Window | Self::Sticker) }
    pub fn titled(self) -> bool { matches!(self, Self::Retro | Self::Window | Self::Sticker) }
    /// There is a picture under the words.
    pub fn clothed(self) -> bool { !matches!(self, Self::Black | Self::Ink) }
    pub fn fabric(self) -> bool { matches!(self, Self::Suit | Self::Spark) }
    /// A message hangs below the closed island.
    pub fn hangs(self) -> bool { self.fabric() || self == Self::Ink }
    /// The light of the song fills the page.
    pub fn glows(self) -> bool { matches!(self, Self::Black | Self::Ink) }

    pub fn now(self, t: Tone) -> u32 {
        let own: &[(Tone, u32)] = match self { Self::Retro => &CREAM, Self::Window => &PLAIN, Self::Sticker => &CANDY, _ => &[] };
        own.iter().find(|o| o.0 == t).map_or(WHITE[t as usize], |o| o.1)
    }
    pub fn of_tone(self, t: Tone) -> Rgb { rgb(self.now(t)) }

    /// Small grey words, and smaller ones.
    fn greys(self) -> (u32, u32) {
        match self {
            Self::Glass if LIVE.load(std::sync::atomic::Ordering::Relaxed) => (0xE2E5EB, 0xD4D8DF),
            Self::Suit | Self::Spark => (0xC9C1C4, 0xA89FA3),
            Self::Sketch => (0x8E8E93, 0x808085),
            Self::Colony => (0xB0AEAC, 0x96969C),
            Self::Glass | Self::Pixel => (0xC9CDD6, 0xB4B9C3),
            Self::Neon => (0xD2C8CE, 0xB6ABB2),
            _ => (0x8E8E93, 0x636366),
        }
    }

    /// What it is for, or what becomes of it when it is for nothing in particular.
    fn what(self, c: Rgb, a: f64, writes: bool) -> Result<Tone, (Rgb, f64)> {
        let what = if same(c, ON_COLOUR) { return Err(([1.0; 3], a)); } else if same(c, [0.0; 3]) { if a < 0.9 { return Err((c, a)); } if writes { OnText } else { Page } }
            else if same(c, [1.0; 3]) && a < 0.9 { match PALE.iter().find(|p| (p.0 - a).abs() < 0.0012) { Some(p) => p.1, None => return Err(([0.0; 3], a * 0.8)) } }
            else if let Some(s) = SOLID.iter().find(|s| same(c, s.0)) { s.1 } else if same(c, crate::timers::BLUE) { Accent } else { return Err((if a > 0.9 { self.fit(c) } else { c }, a)) };
        Ok(if a < 0.3 { match what { Orange => OrangeDim, Green => GreenDim, Red => RedDim, Accent => BlueDim, w => w } } else { what })
    }
    /// It is the back of something to press, which has a line around it on paper.
    pub fn button(self, c: Rgb, a: f64) -> bool { matches!(self.what(c, a, false), Ok(Fill1 | Hover | Button | Text | OrangeDim | GreenDim | RedDim | BlueDim | Orange | Green | Red | Accent | Chosen | Raised)) || a > 0.9 && self.what(c, a, false).is_err() }

    /// What a colour of the black look becomes here. `writes`: it is for words or a line, not for an area. `bar`: on a title bar.
    pub fn tone(self, c: Rgb, a: f64, writes: bool, bar: bool) -> (Rgb, f64) {
        if matches!(self, Self::Black | Self::Ink) { return (c, a); }
        if !self.paper() {
            let (secondary, tertiary) = self.greys();
            return if same(c, SOLID[2].0) { (rgb(secondary), a) } else if same(c, SOLID[3].0) { (rgb(tertiary), a) } else { (c, a) };
        }
        let what = match self.what(c, a, writes) { Ok(w) => w, Err(own) => return own };
        let v = bar.then(|| match self { Self::Window => ON_BLUE.iter().find(|o| o.0 == what).map(|o| o.1), Self::Sticker if what == Picked => Some(0xFFFFFFFF), _ => None }).flatten().unwrap_or_else(|| self.now(what));
        (rgb(v), (v >> 24) as f64 / 255.0)
    }

    /// A colour you chose, made dark enough on paper to read words in it.
    pub fn fit(self, mut c: Rgb) -> Rgb {
        if self.paper() { let page = self.of_tone(Page); for _ in 0..30 { if contrast(c, page) >= 4.6 { break; } c = c.map(|v| v * 0.93); } }
        c
    }

    /// The colour of the bars beside the song, when it does not come from the cover or from you.
    pub fn accent(self) -> Option<Rgb> {
        Some(match self {
            Self::Black | Self::Ink => return None,
            Self::Window => self.of_tone(Blue), Self::Sticker => self.of_tone(Accent), Self::Neon => CYAN, Self::Pixel => rgb(0xFFE1A0), Self::Glass => rgb(0xF4F6FA),
            Self::Colony => rgb(0xE09A5C), Self::Sketch => rgb(0xF2F2F2), Self::Spark => rgb(0x7FE3FF), Self::Suit => rgb(0xECEAEC), s => s.of_tone(Text),
        })
    }
    /// The bar of the song, and the times beside it where they have a colour.
    pub fn song(self) -> Option<Rgb> { match self { Self::Neon => Some(mix(PINK, [1.0; 3], 0.18)), Self::Colony => Some(rgb(0xE09A5C)), _ => None } }
    pub fn times(self) -> Option<Rgb> { (self == Self::Colony).then_some(rgb(0xE09A5C)) }
    /// The clock, when you have chosen no colour for it.
    pub fn clock(self) -> Option<Rgb> { match self { Self::Window => Some(self.of_tone(Blue)), Self::Sticker => Some(self.of_tone(Accent)), Self::Neon => Some(PINK), _ => None } }

    /// How round the island is, large and small, where a look has a shape of its own.
    pub fn round(self) -> Option<(f64, f64)> { match self { Self::Retro => Some((15.0, 10.0)), Self::Window => Some((0.0, 0.0)), Self::Sticker => Some((18.0, 13.0)), _ => None } }

    /// How much wider the gap between the music and what is beside it is.
    pub fn gap(self) -> f64 { match self { Self::Retro => 14.0, Self::Window | Self::Sticker => 6.0, _ => 0.0 } }
    /// How far what is beside the music moves in from above and below.
    pub fn inset(self) -> (f64, f64) { match self { Self::Window => (5.0, 2.0), Self::Sticker => (7.0, 7.0), _ => (0.0, 0.0) } }

    pub fn sign(self) -> Sign {
        let s = |name, detail, circle, drawing, ink, filled| Sign { name, detail, circle, drawing, ink, filled };
        match self {
            Self::Black => s("Black", "Plain black", 0x000000, "", 0, true),
            Self::Suit => s("Suit", "Red and navy fabric with a raised web", 0xA61B29, "M18,3 V33 M3,18 H33 M7.4,7.4 L28.6,28.6 M28.6,7.4 L7.4,28.6 M18,13 Q19.5,15 21.5,14.5 Q21,16.5 23,18 Q21,19.5 21.5,21.5 Q19.5,21 18,23 Q16.5,21 14.5,21.5 Q15,19.5 13,18 Q15,16.5 14.5,14.5 Q16.5,15 18,13 M18,8 Q21,11.5 25,11 Q24.5,15 28,18 Q24.5,21 25,25 Q21,24.5 18,28 Q15,24.5 11,25 Q11.5,21 8,18 Q11.5,15 11,11 Q15,11.5 18,8", 0xF4E9EA, false),
            Self::Spark => s("Spark", "A black suit with a red web, and sparks that crackle on the beat", 0x0B0B0D, "M21,5 L10,20 H17 L14,31 L26,15 H19 Z", 0xE8283F, true),
            Self::Sketch => s("Sketch", "Black, drawn in pencil: strokes fan out on the beat", 0x19191B, "M9,27 L11.5,20 L23,8.5 L27.5,13 L16,24.5 Z M11.5,20 L16,24.5 M20,11.5 L24.5,16 M19,28 C22,26 24,29 28,26", 0xF2F2F2, false),
            Self::Colony => s("Colony", "Dark armour with a hanging bat; bats fly out when it opens, and a thrown blade brings each message", 0x202125, "M18,16.5 L19.2,16.2 L20.3,13 L21.5,16.8 L23.8,16.2 L27,14 L32.5,10.8 L31.2,15 L31.5,19 L28,18.8 L25.8,21.7 L22.9,20.8 L20.3,22.8 L18,26 L15.7,22.8 L13.1,20.8 L10.2,21.7 L8,18.8 L4.5,19 L4.8,15 L3.5,10.8 L9,14 L12.2,16.2 L14.5,16.8 L15.7,13 L16.8,16.2 Z", 0xE09A5C, true),
            Self::Glass => s("Glass", "Clear glass: what is behind it shows through; light glints across it when it opens and when a message comes", 0x2F4A6E, "M11,8.5 H25 A3.5,3.5 0 0 1 28.5,12 V24 A3.5,3.5 0 0 1 25,27.5 H11 A3.5,3.5 0 0 1 7.5,24 V12 A3.5,3.5 0 0 1 11,8.5 Z M12.5,21 L20,13 M16.5,23.5 L24.5,15", 0xF4F7FC, false),
            Self::Pixel => s("Pixel", "A pixel city that follows the time of day; its windows light up with the music", 0x1C3F6B, "M8,28 V17 H14 V28 Z M15,28 V11 H21 V28 Z M22,28 V19 H28 V28 Z M24,8 H27 V11 H24 Z", 0xFFE1A0, true),
            Self::Neon => s("Neon", "A neon sign on a brick wall: it flickers on when it opens and glows with the beat", 0x1D1115, "M11,9 H25 A4,4 0 0 1 29,13 V23 A4,4 0 0 1 25,27 H11 A4,4 0 0 1 7,23 V13 A4,4 0 0 1 11,9 Z M13,22 V18 M18,22 V14 M23,22 V17", 0xFF6FAE, false),
            Self::Doodle => s("Doodle", "Ink on white paper: thick, wobbly lines that shake a little with the music", 0xFFFFFF, "M9,10 L27,8.5 L28.5,26 L8,27.5 Z M13,22 L16,15 L19,21 L23,13.5", 0x0A0A0A, false),
            Self::Retro => s("Retro", "A cream window from an old desktop: bold outlines, a hard shadow and a cover drawn in dots", 0xFBF4E8, "M8,10.5 H28 V26 H8 Z M8,15 H28 M10.4,12.8 H11 M13,12.8 H13.6 M23,15 V26 M29.6,12.5 V27.6 H10", 0x33322E, false),
            Self::Window => s("Window", "A grey window from the nineties: a blue title bar, raised buttons and a level meter for the music", 0x3F8C8C, "M8,10 H28 V13 H8 Z M8,14 H28 V26.5 H8 Z", 0xE4E2DD, true),
            Self::Sticker => s("Sticker", "White paper with a pink grid and rose outlines, and a cat on the cover that nods with the music", 0xFDD3E2, "M10,24 V11.5 L14.6,15.6 H21.4 L26,11.5 V24 Q18,29.5 10,24 Z M15,20 V21.4 M21,20 V21.4", 0xA8506F, false),
            Self::Ink => s("Ink", "Living black ink that drips and grabs your pointer", 0xECECEF, "M18,6 C21,13 26.5,17 26.5,22.5 C26.5,27.2 22.7,30.5 18,30.5 C13.3,30.5 9.5,27.2 9.5,22.5 C9.5,17 15,13 18,6 Z", 0x0B0B0D, true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words can be read on every light look: on its page, its cards and its buttons.
    #[test]
    fn words_stand_out_on_paper() {
        for s in Skin::ALL.into_iter().filter(|s| s.paper()) {
            for ink in [Text, Secondary, Tertiary, Body, Nav, Orange, Green, Blue, Red, Accent] { for back in [Page, Card, Field] {
                let k = contrast(s.of_tone(ink), s.of_tone(back));
                assert!(k >= 4.4, "{s:?}: {ink:?} on {back:?} {k:.2}");
            } }
            assert!(contrast(s.of_tone(OnPicked), s.of_tone(Picked)) > 4.4, "{s:?} picked");
            for c in [[1.0, 0.624, 0.039], [0.25, 0.78, 0.88], [1.0, 0.84, 0.04]] { assert!(contrast(s.fit(c), s.of_tone(Page)) >= 4.5, "{s:?}"); }
        }
    }

    #[test]
    fn the_black_look_is_left_alone() {
        for (c, _) in SOLID { assert_eq!(Skin::Black.tone(c, 1.0, true, false), (c, 1.0)); assert_eq!(Skin::Ink.tone(c, 0.141, false, true), (c, 0.141)); }
        assert_eq!(Skin::Suit.tone([0.557, 0.557, 0.576], 1.0, true, false).0, rgb(0xC9C1C4));
        assert_eq!(Skin::Window.tone([1.0; 3], 1.0, true, true).0, [1.0; 3]);
        assert_eq!(Skin::Window.tone([1.0; 3], 1.0, true, false).0, rgb(0x10131C));
        assert_eq!(Skin::Doodle.tone([1.0; 3], PICKED, false, false), (rgb(0x0A0A0A), 1.0));
        assert_eq!(Skin::Doodle.tone([1.0; 3], 0.141, false, false), ([0.0; 3], 28.0 / 255.0));
    }
}
