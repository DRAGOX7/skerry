//! The Rooftops look: a small city under a dithered sky that follows the clock, with a cat on the roof. The windows are the
//! visualizer. One spot of the drawing is two points, so a whole picture is only a few ten thousand spots. What stands still is kept;
//! only the lights, the stars and the cat are drawn again. Behind words every colour is darkened.

use crate::cloth::{Cloth, Cut, BUTTONS, PAGE, WORDS};
use crate::colour::Rgb;
use crate::skin::{light, mix, rgb, Skin};

const SKY: usize = 0;
const GLOW: usize = 1;
const FAR: usize = 2;
const HOUSE: usize = 3;
const ROOF: usize = 4;
const LIGHT: usize = 5;
const CLOUD: usize = 6;
const CAT: usize = 7;
const CAT_DARK: usize = 8;

/// From which hour: the sky, the horizon, the far houses, the houses, the roof, the lights and the clouds.
const DAY: [(f64, [u32; 7]); 8] = [
    (0.0, NIGHT), (4.8, NIGHT),
    (6.5, [0x33305F, 0xE08A6C, 0x7C5478, 0x4F3C62, 0x1A1530, 0xFFE2A0, 0xF0B49A]),
    (8.5, NOON), (16.0, NOON),
    (18.3, [0x2A1E4E, 0xE2703F, 0x84405A, 0x4E2C52, 0x150E26, 0xFFD27A, 0xF09A6A]),
    (20.2, NIGHT), (24.0, NIGHT),
];
const NIGHT: [u32; 7] = [0x070D22, 0x1C3F6B, 0x0E2344, 0x12294A, 0x050914, 0xFFE9A8, 0x1A3358];
const NOON: [u32; 7] = [0x1F5C94, 0x7FB9D6, 0x5A97B8, 0x32698F, 0x12324A, 0xFFF6D8, 0xD8ECF2];

fn dark(hour: f64) -> bool { !(6.0..=19.0).contains(&hour) }

fn palette(hour: f64) -> [Rgb; 9] {
    let i = (0..DAY.len() - 1).rev().find(|i| DAY[*i].0 <= hour).unwrap_or(0);
    let t = ((hour - DAY[i].0) / (DAY[i + 1].0 - DAY[i].0)).clamp(0.0, 1.0);
    std::array::from_fn(|k| match k { CAT => rgb(0xE0904C), CAT_DARK => rgb(0x9A5428), _ => mix(rgb(DAY[i].1[k]), rgb(DAY[i + 1].1[k]), t) })
}

/// The same colour, but no brighter than this.
fn under(c: Rgb, most: f64) -> Rgb {
    if light(c) <= most { return c; }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..12 { let m = (lo + hi) / 2.0; if light(c.map(|v| v * m)) > most { hi = m; } else { lo = m; } }
    c.map(|v| v * lo)
}

/// How much of the light behind words each colour may take: the near houses stay darker than the far ones, as in the open.
const SHARE: [f64; 9] = [0.7, 1.0, 0.65, 0.42, 1.0, 1.0, 0.8, 1.0, 0.5];
/// Behind words the clouds and the houses take on the colour of the sky; only darkened they would look like mud.
fn veiled(c: &[Rgb; 9], k: usize, most: f64) -> Rgb {
    let own = if matches!(k, CLOUD | FAR | HOUSE) { mix(c[k], c[if k == CLOUD { GLOW } else { SKY }], 0.5) } else { c[k] };
    under(own, most * SHARE[k])
}

const BAYER: [f64; 16] = [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0];
fn dither(x: i32, y: i32) -> f64 { (BAYER[((y & 3) * 4 + (x & 3)) as usize] + 0.5) / 16.0 }
fn chance(n: f64) -> f64 { let s = (n * 127.1 + 3.7).sin() * 43758.5453; s - s.floor() }

const CAT_ART: [&str; 7] = ["X...X.....", "XXXXX.....", "XoXoX.....", "XXXXXXXX..", ".XXXXXXXX.", ".XXdXXdXX.", ".XX.XX.XX."];
const SMALL_CAT: [&str; 4] = ["X.X...", "XXX...", "XXXXX.", ".X..X."];
const PUFF: [&str; 3] = ["....XXXX......", "..XXXXXXXX.XX.", "XXXXXXXXXXXXXX"];

/// How wide and high the island is, the hour, and whether the bars stand at its right.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame { pub wide: f64, pub high: f64, pub hour: f64, pub beside: bool }
/// What moves.
#[derive(Clone, Copy, Default)]
pub struct Moves { /** The four bars, while music plays. */ pub levels: Option<[f64; 4]>, pub time: f64, /** 0 to 1 while lights run out over the city. */ pub wave: Option<f64>, pub blink: bool }

struct Window { x: i32, y: i32, size: i32, house: i32, up: f64, luck: f64 }

pub struct City {
    cut: Cut, scale: f64, w: i32, h: i32, cell: f64,
    still: Vec<u32>, front: Vec<u32>,
    /// 0 in the open, 1 behind words, 2 behind large buttons.
    quiet: Vec<u8>,
    windows: Vec<Window>, stars: Vec<(i32, i32, f64)>,
    /// Each colour in the open, behind words and behind buttons.
    inks: [[u32; 9]; 3],
    kept: Option<Frame>,
    left: i32, wide: i32, ground: i32, cat: Option<(i32, i32)>, large: bool,
}

/// One spot in points: about two, and always a whole number of pixels.
pub fn cell(scale: f64) -> f64 { (2.0 * scale).round_ties_even().max(1.0) / scale }

impl City {
    pub fn new(cut: Cut, scale: f64) -> Self {
        // wide enough for the curves beside the notch
        let size: (f64, f64) = match cut { Cut::Home => (676.0, 228.0), Cut::Page => (916.0, 420.0), Cut::Message => (420.0, 80.0), _ => (676.0, 88.0) };
        let cell = cell(scale);
        let w = (size.0 / cell).ceil() as i32;
        let (w, h) = (w + (w & 1), (size.1 / cell).ceil() as i32);
        let n = (w * h) as usize;
        Self { cut, scale, w, h, cell, still: vec![0; n], front: vec![0; n], quiet: vec![0; n], windows: vec![], stars: vec![], inks: [[0; 9]; 3], kept: None, left: 0, wide: 0, ground: 0, cat: None, large: false }
    }

    pub fn draw(&mut self, f: Frame, m: Moves, floats: bool, turn: u32) -> Cloth {
        if self.kept != Some(f) { self.kept = Some(f); self.build(f); }
        self.front.copy_from_slice(&self.still);
        for i in 0..self.stars.len() { let (x, y, luck) = self.stars[i]; if chance(luck * 97.0 + (m.time * 1.5 + luck * 9.0).floor()) > 0.12 { self.spot(false, x, y, if luck > 0.8 { LIGHT } else { CLOUD }); } }
        let (late, half) = (dark(f.hour) || !(7.0..=17.0).contains(&f.hour), self.wide as f64 / 2.0);
        for i in 0..self.windows.len() {
            let w = &self.windows[i];
            let out = ((w.x - self.left) as f64 - half).abs() / half;
            let on = if m.wave.is_some_and(|v| out < v * 1.5 && out > v * 1.5 - 0.5) { w.luck > 0.1 }
                // each house follows one of the bars, and no two quite alike
                else if let Some(l) = m.levels { w.up <= (l[(w.house % 4) as usize] * (0.75 + 0.5 * chance(w.house as f64 + 71.0))).clamp(0.12, 1.0) && w.luck > 0.18 }
                else { w.luck > if late { 0.62 } else { 0.93 } };
            if on { let (x, y, s) = (w.x, w.y, w.size); self.block(false, x, y, s, s, LIGHT); }
        }
        if let Some(at) = self.cat { self.draw_cat(at, m); }
        Cloth { skin: Skin::Pixel, cut: self.cut, scale: self.scale, floats, tall: 0.0, wide: self.w as usize, high: self.h as usize, px: self.front.clone(), cell: self.cell, turn }
    }

    fn spot(&mut self, still: bool, x: i32, y: i32, c: usize) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h { return; }
        let at = (y * self.w + x) as usize;
        let ink = self.inks[self.quiet[at] as usize][c];
        (if still { &mut self.still } else { &mut self.front })[at] = ink;
    }
    fn block(&mut self, still: bool, x: i32, y: i32, w: i32, h: i32, c: usize) { for j in 0..h { for i in 0..w { self.spot(still, x + i, y + j, c); } } }
    fn roof(&mut self, x: i32, y: i32, w: i32, h: i32) { self.block(true, x, y, w, h, ROOF); }
    /// A spot of the cat, which is never dimmed: it sits where there are no words.
    fn own(&mut self, x: i32, y: i32, c: usize) { if x >= 0 && y >= 0 && x < self.w && y < self.h { self.front[(y * self.w + x) as usize] = self.inks[0][c]; } }

    /// What stands still: which spots lie behind words, then the sky, the sun or moon, clouds, houses and the roof in front.
    fn build(&mut self, f: Frame) {
        let c = palette(f.hour);
        let most = match self.cut { Cut::Home => WORDS, Cut::Small => BUTTONS, _ => PAGE };
        let solid = crate::paper::solid;
        for i in 0..9 { self.inks[0][i] = solid(c[i]); self.inks[1][i] = solid(veiled(&c, i, most)); self.inks[2][i] = solid(veiled(&c, i, BUTTONS)); }
        self.wide = ((f.wide / self.cell).round() as i32).min(self.w);
        self.left = (self.w - self.wide) / 2;
        self.ground = ((f.high / self.cell).round() as i32).clamp(4, self.h);
        self.large = self.ground > 44;
        self.quieten(f);

        // the sky: two colours, with more and more of the lower one towards the horizon
        let horizon = self.ground - if self.large { 14 } else { 2 };
        for y in 0..self.h {
            let more = (y as f64 / horizon as f64).min(1.0).powf(1.6) * 0.95;
            for x in 0..self.w { self.spot(true, x, y, if dither(x, y) < more { GLOW } else { SKY }); }
        }
        self.stars.clear();
        if dark(f.hour) { for i in 0..self.wide / if self.large { 5 } else { 12 } {
            let i = i as f64;
            self.stars.push((self.left + (chance(i) * self.wide as f64) as i32, (chance(i + 500.0) * horizon as f64 * 0.7) as i32, chance(i + 900.0)));
        } }
        self.sun_or_moon(f.hour, horizon);
        if !dark(f.hour) && self.ground > 24 { for i in 0..3 {
            // they drift: across the sky in about four hours
            let u = (f.hour / 4.0 + i as f64 * 0.37) % 1.0;
            let (x, y) = (self.left + (u * (self.wide + 28) as f64) as i32 - 14, (horizon as f64 * (0.12 + 0.13 * chance(i as f64 + 40.0))) as i32);
            for (j, l) in PUFF.iter().enumerate() { for (i, c) in l.bytes().enumerate() { if c != b'.' { self.spot(true, x + i as i32, y + j as i32, CLOUD); } } }
        } }
        if self.large { self.row(FAR, 0.30, 0.34, 300, horizon, false); }
        self.windows.clear();
        let (low, more) = if self.large { (0.17, 0.30) } else { (0.22, 0.50) };
        self.row(HOUSE, low, more, 0, horizon, true);

        // the roof in front, with a water tank and an aerial
        let (w, h) = (self.w, self.h);
        self.roof(0, horizon, w, h - horizon);
        self.cat = None;
        if self.large {
            let tank = self.left + (self.wide as f64 * 0.245) as i32;
            for (x, y, w, h) in [(0, 9, 11, 7), (2, 11, 7, 2), (1, 2, 1, 2), (9, 2, 1, 2)] { self.roof(tank + x, horizon - y, w, h); }
            let aerial = self.left + (self.wide as f64 * 0.955) as i32;
            for (x, y, w, h) in [(0, 13, 1, 13), (-4, 13, 9, 1), (-2, 10, 5, 1)] { self.roof(aerial + x, horizon - y, w, h); }
            if self.cut == Cut::Home { self.cat = Some((self.w / 2 + (102.0 / self.cell) as i32, horizon - CAT_ART.len() as i32)); }
        } else if self.cut == Cut::Small { self.cat = Some((self.left + (self.wide as f64 * 0.64) as i32, horizon - SMALL_CAT.len() as i32)); }
    }

    /// Where words and buttons are, everything is darker. Around them bright and dark spots mix, as the sky does.
    fn quieten(&mut self, f: Frame) {
        let some = matches!(self.cut, Cut::Home | Cut::Small);
        self.quiet.fill(!some as u8);
        if !some { return; }
        let middle = self.w as f64 * self.cell / 2.0;
        let mut all: Vec<([f64; 4], u8)> = vec![];
        if self.cut == Cut::Home { for (x, y, w, h, kind) in [(16.0, 8.0, 608.0, 30.0, 1), (138.0, 46.0, 322.0, 125.0, 1), (464.0, 44.0, 162.0, 176.0, 1), (222.0, 172.0, 176.0, 38.0, 2)] { let x = x + middle - 320.0; all.push(([x, y, x + w, y + h], kind)); } }
        else if f.beside { all.push(([middle + f.wide / 2.0 - 44.0, 0.0, middle + f.wide / 2.0, f.high], 1)); }
        for y in 0..self.h { for x in 0..self.w {
            let (px, py) = ((x as f64 + 0.5) * self.cell, (y as f64 + 0.5) * self.cell);
            let (mut near, mut kind) = (99.0, 0);
            for (r, its) in &all {
                let far = (r[0] - px).max(px - r[2]).max(0.0).hypot((r[1] - py).max(py - r[3]).max(0.0)) / self.cell;
                if far < near { (near, kind) = (far, *its); }
            }
            self.quiet[(y * self.w + x) as usize] = if near == 0.0 || near / 5.0 < dither(x, y) { kind } else { 0 };
        } }
    }

    fn sun_or_moon(&mut self, hour: f64, horizon: i32) {
        let sun = (6.0..18.8).contains(&hour);
        let u = if sun { (hour - 6.0) / 12.8 } else { (hour + 24.0 - 18.8) % 24.0 / 11.2 };
        let arc = (std::f64::consts::PI * u).sin();
        let r: i32 = if self.cut == Cut::Home { 6 } else if self.large { 9 } else if self.ground > 24 { 5 } else { 3 };
        // with the music page open the free sky is above the cover
        let (cx, cy) = if self.cut == Cut::Home { (self.w / 2 + ((-288.0 + u * 76.0) / self.cell) as i32, ((62.0 - 6.0 * arc) / self.cell) as i32) }
            else { (self.left + (self.wide as f64 * (0.36 + u * 0.22)) as i32, (horizon as f64 * (0.80 - 0.56 * arc)) as i32) };
        for y in -r..=r { for x in -r..=r {
            if cy + y < 0 || cy + y >= self.h || cx + x < 0 || cx + x >= self.w || x * x + y * y > r * r + 1 { continue; }
            let behind = self.quiet[((cy + y) * self.w + cx + x) as usize] == 1;
            let spots = !sun && r > 4 && ((x + 3).pow(2) + (y + 2).pow(2) < 7 || (x - 3).pow(2) + (y - 3).pow(2) < 5);
            self.spot(true, cx + x, cy + y, if behind || spots { CLOUD } else { LIGHT });
        } }
    }

    /// A row of houses from one side to the other, from `low` to `low + more` of the island's height.
    fn row(&mut self, c: usize, low: f64, more: f64, seed: i32, horizon: i32, windows: bool) {
        // counted from the middle, so that the houses stay where they are when the island grows
        let (step, high, size) = if self.large { (4, 5, 2) } else { (2, 2, 1) };
        for side in [-1, 1] {
            let (mut x, mut i) = (0, seed + if side < 0 { 100 } else { 0 });
            while x < self.w / 2 + 40 {
                let n = i as f64;
                let (w, h) = (((14.0 + chance(n + 20.0) * 16.0) * if self.large { 1.0 } else { 0.5 }) as i32, (self.ground as f64 * (low + chance(n + 40.0) * more)) as i32);
                let left = self.w / 2 + if side < 0 { -x - w } else { x };
                self.block(true, left, horizon - h, w - 1, h, c);
                if windows {
                    let mut row = 0;
                    while row * high < h - size - 1 {
                        let mut k = 0;
                        while k * step < w - step {
                            self.windows.push(Window { x: left + if self.large { 2 } else { 1 } + k * step, y: horizon - size - 1 - row * high, size, house: i, up: ((row + 1) * high) as f64 / h.max(1) as f64, luck: chance(n * 31.0 + row as f64 * 7.3 + k as f64 * 1.7) });
                            k += 1;
                        }
                        row += 1;
                    }
                }
                x += w;
                i += 1;
            }
        }
    }

    fn draw_cat(&mut self, (cx, cy): (i32, i32), m: Moves) {
        let art: &[&str] = if self.large { &CAT_ART } else { &SMALL_CAT };
        for (j, l) in art.iter().enumerate() { for (i, c) in l.bytes().enumerate() {
            if c != b'.' { self.own(cx + i as i32, cy + j as i32, match c { b'd' => CAT_DARK, b'o' => if m.blink { CAT_DARK } else { ROOF }, _ => CAT }); }
        } }
        // the tail stands up behind it and sways with the music
        let (long, x, y) = if self.large { (6, 9, 4) } else { (2, 5, 2) };
        for k in 0..long {
            let sway = if m.levels.is_some() { (m.time * 4.0 + k as f64 * 0.5).sin() * k as f64 * 0.45 } else { k as f64 * 0.3 };
            self.own(cx + x + sway.round_ties_even() as i32, cy + y - k, if k == long - 1 { CAT_DARK } else { CAT });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn day(hour: f64) -> Frame { Frame { wide: 640.0, high: 228.0, hour, beside: false } }

    #[test]
    fn it_is_drawn_at_every_hour() {
        for cut in Cut::ALL { for scale in [1.0, 1.25, 1.75] { for h in 0..24 { let c = City::new(cut, scale).draw(day(h as f64), Moves::default(), false, 0); assert_eq!(c.px.len(), c.wide * c.high); assert!(c.px.iter().all(|p| p >> 24 == 255)); } } }
    }

    #[test]
    fn words_can_be_read_over_it() {
        // white on it is at least 4.5 to 1 behind words, at the brightest hour too
        for h in [0.0, 6.5, 12.0, 18.3] {
            let mut c = City::new(Cut::Page, 1.25);
            let a = c.draw(Frame { wide: 640.0, high: 300.0, hour: h, beside: false }, Moves { levels: Some([1.0; 4]), ..Default::default() }, false, 0);
            let most = a.px.iter().map(|p| light(rgb(p & 0xFF_FFFF))).fold(0.0, f64::max);
            assert!(most < 0.05, "{h}: {most}");
        }
    }

    #[test]
    fn louder_music_lights_more_windows() {
        let mut c = City::new(Cut::Home, 1.25);
        let mut lit = |v: f64| { let p = c.draw(day(21.0), Moves { levels: Some([v; 4]), ..Default::default() }, false, 0).px; let still = c.still.clone(); p.iter().zip(&still).filter(|(a, b)| a != b).count() };
        assert!(lit(0.9) > lit(0.3) * 2);
    }
}
