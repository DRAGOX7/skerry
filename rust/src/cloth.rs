//! The still pictures that lie under the words on most looks: knitted fabric, pencil paper, armour. Each is worked out once, away
//! from the island's own thread, and is only copied from then on. Wherever there are words it is kept dark enough to read them.

use crate::skin::Skin;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Which piece: the closed island with nothing to read, with words, a message, the music page, every other page.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cut { Small, Words, Message, Home, Page }
impl Cut {
    #[cfg(test)]
    pub const ALL: [Self; 5] = [Self::Small, Self::Words, Self::Message, Self::Home, Self::Page];
    pub fn size(self) -> (f64, f64) { match self { Self::Small | Self::Words => (640.0, 64.0), Self::Message => (420.0, 80.0), Self::Home => (640.0, 228.0), Self::Page => (880.0, 420.0) } }
}

/// One piece. Its middle lies on the island's middle, its top on the island's top.
pub struct Cloth { pub skin: Skin, pub cut: Cut, pub scale: f64, pub floats: bool, pub tall: f64, pub wide: usize, pub high: usize, pub px: Vec<u32>, /** How many points one of its spots is wide. */ pub cell: f64, /** Another number: another picture. */ pub turn: u32 }

/// What a piece depends on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Want { pub skin: Skin, pub cut: Cut, pub scale: f64, pub floats: bool, /** How high the page is, for the looks that draw a window on it. */ pub tall: f64 }

pub fn paint(w: Want) -> Cloth {
    let (size, px) = match w.skin {
        Skin::Suit | Skin::Spark => knit(w),
        Skin::Sketch => grain(w),
        Skin::Colony => armour(w),
        _ => crate::paper::paint(w),
    };
    Cloth { skin: w.skin, cut: w.cut, scale: w.scale, floats: w.floats, tall: w.tall, wide: size.0, high: size.1, px, cell: 1.0 / w.scale, turn: 0 }
}

/// Chance that is the same every time, so that a picture looks the same again.
pub struct Chance(u64);
impl Chance {
    pub fn new(seed: u64) -> Self { let mut c = Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x2545_F491_4F6C_DD1D); c.next(); c.next(); c }
    /// From 0 to 1.
    pub fn next(&mut self) -> f64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as f64 / (1u64 << 53) as f64 }
    pub fn below(&mut self, n: usize) -> usize { ((self.next() * n as f64) as usize).min(n - 1) }
}

pub fn colour(r: f64, g: f64, b: f64) -> u32 { 0xFF00_0000 | (r.clamp(0.0, 255.0) as u32) << 16 | (g.clamp(0.0, 255.0) as u32) << 8 | b.clamp(0.0, 255.0) as u32 }
pub fn smooth(a: f64, b: f64, x: f64) -> f64 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
pub fn mix(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }

/// Works on rows in bands of 16, on half of the processor's cores. `what` gets the first row of a band and the band.
pub fn bands(w: usize, h: usize, what: impl Fn(usize, &mut [u32]) + Sync) -> Vec<u32> {
    let mut px = vec![0u32; w * h];
    let all: Vec<_> = px.chunks_mut(w * 16).enumerate().map(|(i, c)| std::sync::Mutex::new(Some((i * 16, c)))).collect();
    let next = AtomicUsize::new(0);
    let hands = (std::thread::available_parallelism().map_or(2, |n| n.get()) / 2).clamp(1, 8).min(all.len());
    let work = || while let Some(one) = all.get(next.fetch_add(1, Relaxed)) { if let Some((y, band)) = one.lock().unwrap().take() { what(y, band); } };
    std::thread::scope(|s| { for _ in 1..hands { s.spawn(work); } work(); });
    drop(all);
    px
}

pub fn pixels((w, h): (f64, f64), scale: f64) -> (usize, usize) { ((w * scale).round() as usize, (h * scale).round() as usize) }

// ---------------------------------------------------------------- pencil paper

/// Near-black with a fine grain, a little cloudy, and now and then a pale fleck. One spot for each pixel, so the grain stays sharp.
fn grain(k: Want) -> ((usize, usize), Vec<u32>) {
    let (w, h) = pixels(k.cut.size(), k.scale);
    ((w, h), bands(w, h, |y0, band| for (i, row) in band.chunks_mut(w).enumerate() {
        let y = y0 + i;
        let (mut r, v) = (Chance::new((y * 7919 + k.cut as usize * 104_729 + 11) as u64), y as f64 / k.scale);
        for (x, p) in row.iter_mut().enumerate() {
            let u = x as f64 / k.scale;
            let cloud = 1.6 * (u * 0.021 + v * 0.013).sin() + 1.2 * (u * 0.047 - v * 0.031 + 1.7).sin() + 0.8 * (u * 0.09 + v * 0.07 + 4.1).sin();
            let fine = (r.next() + r.next() + r.next() - 1.5) * 9.0;
            let fleck = if r.next() < 0.0035 { 10.0 + r.next() * 14.0 } else { 0.0 };
            let g = (9.0 + cloud + fine + fleck).clamp(0.0, 38.0);
            *p = colour(g, g, g);
        }
    }))
}

// ---------------------------------------------------------------- armour

type Shape = Vec<(f64, f64)>;
struct Plate { all: Shape, from: (f64, f64), to: (f64, f64) }
impl Plate {
    fn new(all: Shape) -> Self { let (f, t) = all.iter().fold(((1e9, 1e9), (-1e9, -1e9)), |(f, t): ((f64, f64), (f64, f64)), p| ((f.0.min(p.0), f.1.min(p.1)), (t.0.max(p.0), t.1.max(p.1)))); Self { all, from: f, to: t } }
    /// How far a spot is from its edge: more than 0 inside.
    fn depth(&self, x: f64, y: f64) -> f64 {
        if x < self.from.0 - 6.0 || x > self.to.0 + 6.0 || y < self.from.1 - 6.0 || y > self.to.1 + 6.0 { return -1e9; }
        let (mut inside, mut best, mut j) = (false, 1e9f64, self.all.len() - 1);
        for i in 0..self.all.len() {
            let (p, q) = (self.all[i], self.all[j]);
            if (p.1 > y) != (q.1 > y) && x < (q.0 - p.0) * (y - p.1) / (q.1 - p.1) + p.0 { inside = !inside; }
            best = best.min(away(x, y, p, q));
            j = i;
        }
        if inside { best.sqrt() } else { -best.sqrt() }
    }
}
/// How far a spot is from a line, squared.
fn away(x: f64, y: f64, a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len > 0.0 { (((x - a.0) * dx + (y - a.1) * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
    (x - a.0 - dx * t).powi(2) + (y - a.1 - dy * t).powi(2)
}

/// A dark bar across the top with a notch hanging from it, a soft charcoal plate with a lighter chest piece, a wide bat of our own
/// drawing pressed faintly into it, thin seams, hatched panels in the lower corners and a thin light rim.
fn armour(k: Want) -> ((usize, usize), Vec<u32>) {
    let cut = k.cut;
    // a message lies on the piece for words too: it is taller than usual
    let (wide, tall) = if cut == Cut::Words { (640.0, 150.0) } else { cut.size() };
    let (w, h) = pixels((wide, tall), k.scale);
    let mid = wide / 2.0;
    let (home, page) = (cut == Cut::Home, cut == Cut::Page);
    let open = home || page;
    let (mut recessed, mut hatched, mut seams) = (vec![], vec![], vec![]);
    let both = |list: &mut Vec<Plate>, p: &[(f64, f64)]| { list.push(Plate::new(p.to_vec())); list.push(Plate::new(p.iter().map(|q| (wide - q.0, q.1)).collect())); };
    let mut seam = |a: (f64, f64), b: (f64, f64)| { seams.push((a, b)); seams.push(((wide - a.0, a.1), (wide - b.0, b.1))); };
    // the right half of the bat, from the top of the head round to the tail; the left is its mirror
    const HALF: [(f64, f64); 14] = [(0.0, -2.5), (2.0, -3.0), (4.0, -8.5), (6.0, -2.0), (9.5, -3.0), (15.0, -8.0), (25.0, -13.5), (23.0, -6.0), (23.5, 1.0), (17.5, 0.5), (13.5, 5.5), (8.5, 4.0), (4.0, 7.5), (0.0, 13.0)];
    let bat_at = |cx: f64, cy: f64, s: f64| Plate::new(HALF.iter().map(|p| (cx + p.0 * s, cy + p.1 * s)).chain(HALF[1..13].iter().rev().map(|p| (cx - p.0 * s, cy + p.1 * s))).collect());
    let (mut chest, mut notch, mut bat) = (None, None, None);
    if open {
        let (x, x2, y) = if home { (116.0, 62.0, 134.0) } else { (160.0, 86.0, 214.0) };
        chest = Some((Plate::new(vec![(mid - x, 50.0), (mid + x, 50.0), (mid + x2, y), (mid - x2, y)]), y));
        notch = Some(Plate::new(vec![(mid - 80.0, 39.0), (mid + 80.0, 39.0), (mid + 70.0, 50.0), (mid - 70.0, 50.0)]));
        bat = Some(if home { bat_at(mid, 128.0, 6.0) } else { bat_at(mid, 205.0, 8.5) });
    }
    match cut {
        Cut::Home => {
            both(&mut recessed, &[(-4.0, 94.0), (13.0, 108.0), (13.0, 142.0), (-4.0, 156.0)]);
            both(&mut hatched, &[(-4.0, 100.0), (8.0, 111.0), (8.0, 139.0), (-4.0, 150.0)]);
            both(&mut hatched, &[(48.0, 212.0), (146.0, 212.0), (166.0, 232.0), (68.0, 232.0)]);
            for (a, b) in [((28.0, 40.0), (6.0, 96.0)), ((27.0, 196.0), (48.0, 212.0)), ((48.0, 212.0), (4.0, 150.0)), ((146.0, 212.0), (196.0, 212.0)), ((196.0, 212.0), (216.0, 220.0)), ((216.0, 220.0), (320.0, 220.0)), ((mid - 116.0, 50.0), (mid - 190.0, 92.0)),
                ((mid + 292.0, 42.0), (mid + 304.0, 62.0)), ((mid + 304.0, 62.0), (mid + 284.0, 196.0)), ((mid + 284.0, 196.0), (mid + 262.0, 232.0))] { seam(a, b); }
        }
        Cut::Page => {
            both(&mut hatched, &[(mid - 290.0, 340.0), (mid - 180.0, 340.0), (mid - 146.0, 424.0), (mid - 262.0, 424.0)]);
            for (a, b) in [((mid - 180.0, 340.0), (mid - 110.0, 340.0)), ((mid - 110.0, 340.0), (mid - 70.0, 366.0)), ((mid - 70.0, 366.0), (mid, 366.0)), ((mid - 160.0, 50.0), (mid - 270.0, 110.0))] { seam(a, b); }
        }
        Cut::Message => {
            both(&mut hatched, &[(-4.0, 56.0), (34.0, 56.0), (52.0, 84.0), (-4.0, 84.0)]);
            for (a, b) in [((34.0, 56.0), (4.0, 14.0)), ((96.0, 76.0), (124.0, 68.0)), ((124.0, 68.0), (wide / 2.0, 68.0))] { seam(a, b); }
        }
        Cut::Words => {
            both(&mut hatched, &[(mid - 214.0, 60.0), (mid - 180.0, 60.0), (mid - 162.0, 86.0), (mid - 214.0, 86.0)]);
            for (a, b) in [((mid - 162.0, 76.0), (mid - 120.0, 70.0)), ((mid - 120.0, 70.0), (mid, 70.0))] { seam(a, b); }
        }
        Cut::Small => {
            bat = Some(bat_at(mid, 17.0, 1.15));
            both(&mut hatched, &[(mid - 128.0, -4.0), (mid - 100.0, -4.0), (mid - 72.0, 34.0), (mid - 100.0, 34.0)]);
            for (a, b) in [((mid - 66.0, -4.0), (mid - 46.0, 24.0)), ((mid - 46.0, 24.0), (mid - 20.0, 34.0))] { seam(a, b); }
        }
    }
    // the island's own outline, for the rim: round at the bottom, and at the top too when it floats
    let (corner, top) = if k.floats { (42.0, 0.0) } else { (30.0, -80.0) };
    let rim = |x: f64, y: f64| {
        let (qx, qy) = ((x - mid).abs() - (mid - corner), (y - (top + tall) / 2.0).abs() - ((tall - top) / 2.0 - corner));
        corner - qx.max(0.0).hypot(qy.max(0.0)) - qx.max(qy).min(0.0)
    };
    let spot = |x: f64, y: f64| {
        let mut v = 29.0 - 7.0 * ((y - 40.0) / (tall - 40.0)).clamp(0.0, 1.0) + 9.0 * (-((x - mid) / (wide * 0.27)).powi(2) - ((y - 66.0) / 90.0).powi(2)).exp();
        if let Some((c, low)) = &chest { let d = c.depth(x, y); if d > 0.0 { v += 7.0 * (1.0 - (y - 50.0) / (low - 50.0)).clamp(0.0, 1.0) + if d < 1.2 { 4.0 } else { 0.0 }; } }
        if let Some(b) = &bat {
            let d = b.depth(x, y);
            if d > 0.0 { v = v - if page { 3.0 } else { 8.0 } + 3.0 * (-d / 6.0).exp(); }
            if d.abs() < 0.8 { v += if page { 4.0 } else { 8.0 }; } else if d <= -0.8 && d > -5.0 { v -= 3.0 * (1.0 + d / 5.0); }
        }
        for p in &recessed { let d = p.depth(x, y); if d > 0.0 { v = 17.0; } if d.abs() < 0.8 { v = 52.0; } }
        for p in &hatched {
            let d = p.depth(x, y);
            if d > 0.0 { v = if (x + if x < mid { y } else { -y } + 4000.0) % 5.4 < 2.4 { 33.0 } else { 16.0 }; }
            if d.abs() < 0.8 { v = 54.0; } else if d <= -0.8 && d > -4.0 { v *= 0.75; }
        }
        // a groove with a lit lip
        for &(a, b) in &seams { let d = away(x, y, a, b); if d < 0.49 { v = 10.0; } else if d < 2.89 { v += 11.0; } }
        if open {
            // the bar along the top, its lit lower edge, and the notch under it
            if y < 40.0 { v = 17.0 - 3.0 * (y / 40.0); } else if y < 48.0 { v *= 0.72 + 0.28 * (y - 40.0) / 8.0; }
            if (39.4..40.6).contains(&y) { v = 54.0; }
            if y >= 40.6 { let d = notch.as_ref().map_or(-9.0, |n| n.depth(x, y)); if d > 0.0 { v = 19.0; } if d.abs() < 0.8 { v = 56.0; } }
        }
        if home { let d = rim(x, y); if d < 1.5 { v = 66.0 - 20.0 * (y / tall).clamp(0.0, 1.0); } else if d < 9.0 { v *= 0.8 + 0.2 * (d - 1.5) / 7.5; } }
        v
    };
    ((w, h), bands(w, h, |y0, band| for (i, row) in band.chunks_mut(w).enumerate() {
        let py = y0 + i;
        let mut noise = Chance::new((py * 7919 + cut as usize * 31 + 3) as u64);
        let brushed = Chance::new((py * 31 + 5) as u64).next() - 0.5; // the grain of the metal runs sideways
        for (qx, p) in row.iter_mut().enumerate() {
            let sum: f64 = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].iter().map(|o| spot((qx as f64 + o.0) / k.scale, (py as f64 + o.1) / k.scale)).sum();
            let g = (sum / 4.0 + brushed * 1.4 + (noise.next() - 0.5) * 2.2).clamp(0.0, 72.0);
            *p = colour(g * 0.98 + 0.5, g * 1.01 + 0.5, g * 1.07 + 0.5);
        }
    }))
}

// ---------------------------------------------------------------- knitted fabric with a raised web

/// The brightest the fabric may be behind small words, behind everything on a page, and behind large buttons.
pub const WORDS: f64 = 0.055;
pub const PAGE: f64 = 0.033;
pub const BUTTONS: f64 = 0.11;

/// Everything but the size and the quiet places is in half points.
struct Pattern { high: f64, x: f64, y: f64, first: f64, grow: f64, reach: f64, cord: f64, turn: f64, head: f64, lamp: (f64, f64, f64), spokes: usize, /** Red on the left, navy on the right. */ seam: bool, spark: bool, quiet: Vec<([f64; 4], f64)> }

fn pattern(k: Want) -> Pattern {
    let f = k.floats;
    let spark = k.skin == Skin::Spark;
    let mut p = match k.cut {
        // the web comes out from behind the cover, and a seam runs between the music and the calendar
        Cut::Home => Pattern { high: 228.0, x: 149.0, y: 258.0, spokes: 18, first: 25.4, grow: 1.36, reach: 900.0, cord: 2.5, turn: 0.02, head: if f { 10.0 } else { 58.0 }, lamp: (-40.0, -190.0, 430.0), seam: true, spark,
            quiet: vec![([22.0, 12.0, 596.0, 24.0], WORDS), ([140.0, 46.0, 316.0, 124.0], WORDS), ([220.0, 174.0, 180.0, 34.0], BUTTONS), ([468.0, 44.0, 154.0, 170.0], PAGE)] },
        // words can be anywhere, so it is dark all over
        Cut::Page => Pattern { high: 420.0, x: 880.0, y: -40.0, spokes: 26, first: 30.0, grow: 1.40, reach: 1000.0, cord: 2.4, turn: 0.01, head: if f { 10.0 } else { 46.0 }, lamp: (700.0, -190.0, 430.0), seam: false, spark, quiet: vec![([0.0, 0.0, 880.0, 420.0], PAGE)] },
        Cut::Message => Pattern { high: 80.0, x: 420.0, y: -26.0, spokes: 15, first: 30.0, grow: 1.50, reach: 560.0, cord: 2.2, turn: 0.03, head: 1.0, lamp: (300.0, -180.0, 300.0), seam: false, spark, quiet: vec![([62.0, 12.0, 344.0, 56.0], 0.04)] },
        _ => Pattern { high: 64.0, x: 640.0, y: -34.0, spokes: 20, first: 40.0, grow: 1.46, reach: 620.0, cord: 2.2, turn: 0.01, head: if f { 1.0 } else { 10.0 }, lamp: (580.0, -120.0, 260.0), seam: false, spark, quiet: if k.cut == Cut::Words { vec![([0.0, 0.0, 640.0, 64.0], PAGE)] } else { vec![] } },
    };
    if spark { p.seam = false; p.cord *= 0.6; }
    p
}

// The spokes are not evenly spread, or it looks like a target and not like a web.
const UNEVEN: [f64; 18] = [-0.133, -0.084, 0.096, 0.026, -0.13, -0.021, -0.007, -0.109, 0.075, -0.124, -0.035, 0.005, -0.022, 0.028, 0.076, 0.146, -0.069, 0.048];
const SAG: f64 = 0.17;
fn round(x: f64) -> f64 { (1.0 - x * x).clamp(0.0, 1.0).sqrt() }
/// It bows out around the words, as the panel on a suit does.
fn seam_at(y: f64) -> f64 { 919.0 - 150.0 * ((y - 215.0) / 240.0).abs().powi(3) }

/// A fine six-sided knit: 1 in the middle of a stitch.
fn stitch(x: f64, y: f64) -> f64 {
    const P: f64 = 4.6;
    const Q: f64 = P * 1.732_050_8;
    let mut best = 9.0f64;
    for o in [0.0, 0.5] { let (a, b) = (x / P + o, y / Q + o); let (a, b) = (a - a.floor() - 0.5, (b - b.floor() - 0.5) * 1.732_050_8); best = best.min(a * a + b * b); }
    (1.0 - best.sqrt() / 0.58).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Default)]
struct Spot { height: f32, line: f32, cord: f32, side: f32, quiet: f32, most: f32, stitch: f32 }

fn look(p: &Pattern, edges: &[f64], x: f64, y: f64) -> Spot {
    use std::f64::consts::PI;
    // how close the nearest words are: 0 on them, 1 well away from them
    let (mut far, mut most) = (1.0f64, 1.2f64);
    for &([l, t, w, h], limit) in &p.quiet {
        let (dx, dy) = ((l * 2.0 - x).max(x - (l + w) * 2.0).max(0.0), (t * 2.0 - y).max(y - (t + h) * 2.0).max(0.0));
        let k = smooth(0.0, 34.0, dx.hypot(dy));
        far = far.min(k);
        most = most.min(mix(limit.ln(), 1.2f64.ln(), k).exp());
    }
    let still = mix(0.34, 1.0, far);
    // the web: straight spokes, and rings that hang a little between them
    let (dx, dy) = (x - p.x, y - p.y);
    let r = dx.hypot(dy) + 1e-3;
    let mut a = dy.atan2(dx) / (2.0 * PI) + p.turn;
    a = (a - edges[0]) - (a - edges[0]).floor() + edges[0];
    let mut i = (((a - edges[0]) * p.spokes as f64) as usize).min(p.spokes - 1);
    while i > 0 && a < edges[i] { i -= 1; }
    while i < p.spokes - 1 && a >= edges[i + 1] { i += 1; }
    let (lo, hi) = (edges[i], edges[i + 1]);
    let t = (a - lo) / (hi - lo);
    let spoke = if r < p.first * 0.6 { 99.0 } else { r * ((a - lo).min(hi - a) * 2.0 * PI).min(PI / 2.0).sin() };
    let k2 = (r / (1.0 - SAG * 4.0 * t * (1.0 - t)) / p.first).ln() / p.grow.ln();
    let slope = 4.0 * SAG * (1.0 - 2.0 * t) / ((hi - lo) * 2.0 * PI).max(0.05);
    let ring = if k2 < -0.5 { 99.0 } else { (k2 - k2.round()).abs() * p.grow.ln() * r / (1.0 + slope * slope).sqrt() };
    let side = if p.seam { seam_at(y) - x } else { 999.0 };
    let cord = p.cord * mix(1.0, 0.62, smooth(150.0, p.reach, r));
    let line = if side > 2.0 { (spoke / 1.08).min(ring) / cord } else { 99.0 };
    let stitch = stitch(x, y);
    let red = smooth(-0.6, 0.6, side);
    let puff = 1.0 - (-spoke.min(ring).min(40.0) / 9.0).exp();
    let fold = 5.0 * ((x * 0.0071 + y * 0.0113 + 0.6).sin() + 0.7 * (x * 0.0167 - y * 0.0093 + 2.1).sin() + 0.5 * (x * 0.0049 - y * 0.0211).sin());
    let height = round(line.min(1.0)) * cord * mix(0.35, 1.0, still) + puff * 2.6 * mix(0.4, 1.0, still) * red + round((side.abs() / 3.2).min(1.0)) * 3.2 + stitch * 0.62 * mix(0.4, 1.0, still) + fold;
    Spot { height: height as f32, line: line as f32, cord: cord as f32, side: side as f32, quiet: still as f32, most: most as f32, stitch: stitch as f32 }
}

fn lin(c: u32) -> [f64; 3] { [16, 8, 0].map(|s| ((c >> s & 255) as f64 / 255.0).powf(2.2)) }

fn knit(k: Want) -> ((usize, usize), Vec<u32>) {
    let p = pattern(k);
    let (w, h) = pixels(k.cut.size(), k.scale);
    let fine = if k.scale < 1.6 { 2 } else { 1 }; // the cords are thin: on an ordinary display they need smoothing
    let (ww, hh) = (w * fine, h * fine);
    let step = 2.0 / (k.scale * fine as f64); // half points from one spot to the next
    let mut edges: Vec<f64> = (0..p.spokes).map(|i| (i as f64 + UNEVEN[i % UNEVEN.len()]) / p.spokes as f64).collect();
    edges.push(edges[0] + 1.0);
    // nd, nt, rd, rt: the navy or black side and the red side, deep and lit; then the cords, the shine and the warm sheen
    let inks = if p.spark { [0x030304, 0x16171B, 0x030304, 0x16171B, 0x5A0C16, 0x8A8E9C, 0xC81E32] } else { [0x0A1226, 0x24467F, 0x3A060B, 0xE0141F, 0x15161B, 0xF2F4FF, 0xFF6A5E] }.map(lin);
    let light = |rows: [&[Spot]; 3], ix: usize, iy: usize| -> [f64; 3] {
        let s = rows[1][ix];
        let (l, m) = (ix.saturating_sub(1), (ix + 1).min(ww - 1));
        let down = (iy + 1).min(hh - 1) - iy.saturating_sub(1);
        let (nx, ny) = (-(rows[1][m].height - rows[1][l].height) as f64 / ((m - l) as f64 * step), -(rows[2][ix].height - rows[0][ix].height) as f64 / (down as f64 * step));
        let nz = 1.0 / (nx * nx + ny * ny + 1.0).sqrt();
        let (nx, ny) = (nx * nz, ny * nz);
        let (x, y) = ((ix as f64 + 0.5) * step, (iy as f64 + 0.5) * step);
        let lamp = |lx: f64, ly: f64, lz: f64| {
            let (lx, ly) = (lx - x, ly - y);
            let q = 1.0 / (lx * lx + ly * ly + lz * lz).sqrt();
            let (lx, ly, lz) = (lx * q, ly * q, lz * q);
            let hz = lz + 1.0;
            let e = 1.0 / (lx * lx + ly * ly + hz * hz).sqrt();
            ((nx * lx + ny * ly + nz * lz).max(0.0), ((nx * lx + ny * ly + nz * hz) * e).max(0.0))
        };
        let (dif, spec) = lamp(p.lamp.0, p.lamp.1, p.lamp.2);
        let (spec, sheen) = (spec.powi(46), lamp(p.lamp.0 + 60.0, p.lamp.1, p.lamp.2 * 1.2).1.powi(9));
        let (line, cord, side, still) = (s.line as f64, s.cord as f64, s.side as f64, s.quiet as f64);
        let (cx, cy) = (x - p.x + 30.0, (y - p.y) * 1.2);
        let fall = (-(cx.hypot(cy) / (p.reach * 0.44)).powf(1.5)).exp();
        let (red, kr, kn) = (smooth(-0.6, 0.6, side), fall * 0.95 + 0.03, smooth(480.0, 60.0, (y - p.high * 0.3).abs() + 60.0) * 0.55);
        let (knit, rim) = (0.5 + 0.5 * (s.stitch as f64).powf(0.6), (-(line - 1.0).clamp(0.0, 9.0) * cord / 3.2).exp());
        let shade = if line > 1.0 { 1.0 - 0.55 * rim * mix(0.4, 1.0, still) } else { 1.0 };
        let dark = (1.15 - line).clamp(0.0, 1.0).sqrt().max((1.2 - side.abs() / 3.2).clamp(0.0, 1.0));
        let cover = dark * mix(0.72, 1.0, still);
        let (white, warm, lit) = (spec * mix(0.10, 1.5, dark) * mix(0.12, 1.0, still) * mix(0.35, 1.0, fall), sheen * 0.05 * fall * (1.0 - dark), dif * 1.25 + 0.05);
        let top = mix(0.02, 1.0, smooth(0.0, p.head, y)); // black where it meets the edge of the screen
        let c: [f64; 3] = std::array::from_fn(|i| (mix(mix(mix(inks[0][i], inks[1][i], kn), mix(inks[2][i], inks[3][i], kr), red) * knit * shade, inks[4][i], cover) * lit + inks[5][i] * white + inks[6][i] * warm) * top);
        // never brighter than the words on it allow. It levels off slowly, so the web can still be seen
        let (bright, most) = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2], s.most as f64);
        if most < 1.0 && bright > 1e-6 { let k = most * (1.0 - (-bright / most).exp()) / bright; c.map(|v| v * k) } else { c }
    };
    ((w, h), bands(w, h, |y0, band| {
        // three rows of spots at a time: the light needs to know how steep it is
        let row = |iy: usize| -> Vec<Spot> { let y = (iy as f64 + 0.5) * step; (0..ww).map(|x| look(&p, &edges, (x as f64 + 0.5) * step, y)).collect() };
        let first = y0 * fine;
        let mut three = [row(first.saturating_sub(1)), row(first), row((first + 1).min(hh - 1))];
        let mut sums = vec![[0.0f64; 3]; w];
        for (i, out) in band.chunks_mut(w).enumerate() {
            let py = y0 + i;
            sums.fill([0.0; 3]);
            for j in 0..fine {
                let iy = py * fine + j;
                if iy != first { three.rotate_left(1); if iy + 1 < hh { three[2] = row(iy + 1); } else { let last = three[1].clone(); three[2] = last; } }
                for ix in 0..ww { let c = light([&three[0], &three[1], &three[2]], ix, iy); for (s, v) in sums[ix / fine].iter_mut().zip(c) { *s += v; } }
            }
            let mut noise = Chance::new((py * 7919 + 7) as u64);
            let n = (fine * fine) as f64;
            // a little noise hides the steps between dark shades
            for (p, s) in out.iter_mut().zip(&sums) { let mut byte = |v: f64| (v / n).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + noise.next(); let (b, g, r) = (byte(s[2]), byte(s[1]), byte(s[0])); *p = colour(r, g, b); }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_can_be_painted() {
        for skin in Skin::ALL.into_iter().filter(|s| s.clothed()) { for cut in Cut::ALL {
            let t = std::time::Instant::now();
            let c = paint(Want { skin, cut, scale: 1.25, floats: false, tall: 300.0 });
            println!("{skin:?} {cut:?} {}x{} {:.1} ms", c.wide, c.high, t.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(c.px.len(), c.wide * c.high);
            assert!(c.px.iter().all(|p| p >> 24 == 255), "{skin:?} {cut:?} has a hole");
        } }
    }

    /// Words on the dark looks stay readable: what is behind them is never bright.
    #[test]
    fn it_is_dark_behind_words() {
        for skin in [Skin::Suit, Skin::Spark, Skin::Sketch, Skin::Colony] {
            let c = paint(Want { skin, cut: Cut::Page, scale: 1.0, floats: false, tall: 300.0 });
            let light = |v: u32| { let v = v as f64 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
            let most = c.px.iter().map(|p| 0.2126 * light(p >> 16 & 255) + 0.7152 * light(p >> 8 & 255) + 0.0722 * light(p & 255)).fold(0.0, f64::max);
            assert!(most < 0.06, "{skin:?} {most}");
        }
    }
}
