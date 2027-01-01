//! Four light looks, a brick wall and frosted glass, as still pictures: what lies under the words there.

use crate::cloth::{bands, colour, pixels, Chance, Cut, Want};
use crate::colour::Rgb;
use crate::skin::{mix, rgb, Skin, AMBER, CYAN, PINK};

/// The height of the bar behind the tabs.
pub const BAR: f64 = 40.0;

/// A picture that boxes are painted on, in points.
struct Sheet { w: usize, h: usize, scale: f64, px: Vec<u32> }
pub fn solid(c: Rgb) -> u32 { colour(c[0] * 255.0 + 0.5, c[1] * 255.0 + 0.5, c[2] * 255.0 + 0.5) }
fn parts(v: u32) -> Rgb { rgb(v & 0xFF_FFFF) }

impl Sheet {
    fn new((wide, high): (f64, f64), scale: f64, c: Rgb) -> Self { let (w, h) = pixels((wide, high), scale); Self { w, h, scale, px: vec![solid(c); w * h] } }

    /// On whole pixels, so that its edges are hard. `only`: not every pixel in it.
    fn part(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: Rgb, only: impl Fn(usize, usize) -> bool) {
        let at = |v: f64, most: usize| ((v * self.scale).round().max(0.0) as usize).min(most);
        for j in at(y0, self.h)..at(y1, self.h) { for i in at(x0, self.w)..at(x1, self.w) { if only(i, j) { self.px[j * self.w + i] = solid(c); } } }
    }
    fn fill(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: Rgb) { self.part(x0, y0, x1, y1, c, |_, _| true); }

    /// With round corners and smooth edges.
    fn round(&mut self, (x0, y0, x1, y1): (f64, f64, f64, f64), r: f64, c: Rgb) {
        let (s, cx, cy, hx, hy) = (self.scale, (x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
        for j in ((y0 * s) as i64 - 1).max(0) as usize..((y1 * s) as usize + 2).min(self.h) { for i in ((x0 * s) as i64 - 1).max(0) as usize..((x1 * s) as usize + 2).min(self.w) {
            let (dx, dy) = (((i as f64 + 0.5) / s - cx).abs() - hx, ((j as f64 + 0.5) / s - cy).abs() - hy);
            let far = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
            let k = (0.5 - far * s).clamp(0.0, 1.0); // how much of the pixel is inside
            if k > 0.0 { let p = &mut self.px[j * self.w + i]; *p = solid(mix(parts(*p), c, k)); }
        } }
    }
}

pub fn paint(k: Want) -> ((usize, usize), Vec<u32>) {
    match k.skin { Skin::Neon => wall(k), _ => { let s = sheet(k); ((s.w, s.h), s.px) } }
}

/// One dot of the shading on the cream look, in whole pixels.
pub fn cell(scale: f64) -> usize { ((1.6 * scale).round() as usize).max(1) }

fn sheet(k: Want) -> Sheet {
    let cut = k.cut;
    let bar = matches!(cut, Cut::Home | Cut::Page);
    // the piece for words is taller than usual: a message lies on it too, and a long question on the one with a grid
    let size = if cut == Cut::Words { (640.0, if k.skin == Skin::Sticker { 420.0 } else { 150.0 }) } else { cut.size() };
    let mid = size.0 / 2.0;
    match k.skin {
        // a grey band behind the tabs whose lower edge was cut by hand
        Skin::Doodle => {
            let mut s = Sheet::new(size, k.scale, [1.0; 3]);
            if bar { for i in 0..s.w {
                let x = (i as f64 + 0.5) / k.scale;
                let end = (39.0 + 2.6 * (x * 0.011 + 0.6).sin() + 1.5 * (x * 0.029 + 2.1).sin() + 0.5 * (x * 0.11).sin()) * k.scale;
                for j in 0..s.h.min(end.ceil() as usize) {
                    let part = (end - j as f64).min(1.0); // the last spot is only partly covered, which keeps the edge smooth
                    let v = (255.0 - 35.0 * part).round();
                    s.px[j * s.w + i] = colour(v, v, v - 3.0 * part);
                }
            } }
            s
        }
        // cream, with a line under the bar; the scroll bar beside the music shows how far the song is
        Skin::Retro => {
            let (ink, mut s) = (rgb(0x33322E), Sheet::new(size, k.scale, rgb(0xFBF4E8)));
            if bar { s.fill(0.0, BAR, size.0, BAR + 2.0, ink); }
            if cut == Cut::Home {
                let (x, top, foot, n) = (mid + SCROLL.0, BAR + 2.0, k.tall, cell(k.scale));
                s.part(x, top + 16.0, x + 16.0, foot - 16.0, ink, |i, j| (i / n + j / n) % 2 == 0);
                s.fill(x - 2.0, top, x, foot, ink);
                s.fill(x + 16.0, top, x + 18.0, foot, ink);
                s.fill(x, top + 16.0, x + 16.0, top + 17.4, ink);
                s.fill(x, foot - 17.4, x + 16.0, foot - 16.0, ink);
                for n in 0..5 { let n = n as f64; s.fill(x + 7.0 - n, top + 5.0 + n, x + 9.0 + n, top + 6.0 + n, ink); s.fill(x + 7.0 - n, foot - 6.0 - n, x + 9.0 + n, foot - 5.0 - n, ink); }
            }
            s
        }
        // grey, with a blue title bar and a sunken panel
        Skin::Window => {
            let mut s = Sheet::new(size, k.scale, rgb(0xD5D3CE));
            if bar { s.fill(0.0, 0.0, size.0, BAR, rgb(0x1E4DB7)); s.fill(0.0, 4.0, size.0, 6.0, rgb(0x3E6DD8)); }
            if cut == Cut::Home {
                let (x0, x1, y0, y1) = (mid + 135.0, mid + 307.0, 47.0, k.tall - 12.0);
                s.fill(x0 - 2.0, y0 - 2.0, x1 + 2.0, y1 + 2.0, rgb(0x10131C));
                s.fill(x0, y0, x1, y1, rgb(0x8B8983));
                s.fill(x0 + 2.0, y0 + 2.0, x1, y1, [1.0; 3]);
                s.fill(x0 + 2.0, y0 + 2.0, x1 - 2.0, y1 - 2.0, rgb(0xF4F3F0));
            }
            s
        }
        // white with a pink grid, a pastel bar and a small blue window
        Skin::Sticker => {
            let mut s = Sheet::new(size, k.scale, [1.0; 3]);
            let (line, pink, grid) = (rgb(0xA8506F), rgb(0xFBC4D8), rgb(0xFCE4EE));
            let (step, thick, top) = (((22.0 * k.scale).round() as i64).max(4), ((1.3 * k.scale).round() as i64).max(1), if bar { (BAR * k.scale).round() as i64 } else { 0 });
            for j in 0..s.h as i64 { for i in 0..s.w as i64 {
                let (a, b) = ((i - s.w as i64 / 2).rem_euclid(step), (j - top).rem_euclid(step)); // counted from the middle, the same on both sides
                let c = if j < top {
                    let k = i as f64 / s.w as f64 * 2.0;
                    let lilac = rgb(0xE4E2F8); // mint and pink alone would meet in grey
                    if k < 0.5 { mix(rgb(0xBFEFE4), lilac, k * 2.0) } else if k < 1.0 { mix(lilac, pink, k * 2.0 - 1.0) } else { mix(pink, rgb(0xFFF0CB), k - 1.0) }
                } else if a < thick || b < thick && j >= top + thick { grid } else { continue };
                s.px[j as usize * s.w + i as usize] = solid(c);
            } }
            if bar { s.round((-9.0, BAR, size.0 + 9.0, BAR + 2.0), 0.0, line); }
            if cut == Cut::Home {
                let (x0, x1, y0, y1) = (mid + 134.0, mid + 304.0, 47.0, k.tall - 13.0);
                s.round((x0 + 2.0, y0 + 3.0, x1 + 6.0, y1 + 6.0), 12.0, rgb(0xF9C4D9));
                s.round((x0 - 2.0, y0 - 2.0, x1 + 2.0, y1 + 2.0), 12.0, line);
                s.round((x0, y0, x1, y1), 10.0, rgb(0xC4DDFA));
                s.round((x0 + 3.4, y0 + 3.4, x1 - 3.4, y1 - 3.4), 7.6, line);
                s.round((x0 + 5.0, y0 + 5.0, x1 - 5.0, y1 - 5.0), 6.0, [1.0; 3]);
            }
            s
        }
        _ => Sheet::new(size, k.scale, [0.0; 3]),
    }
}
/// The scroll bar of the cream look: its left edge from the middle of the island, its width.
pub const SCROLL: (f64, f64) = (124.0, 16.0);

/// Dark bricks with the light of the sign resting on them, dark enough everywhere to read words on.
fn wall(k: Want) -> ((usize, usize), Vec<u32>) {
    let size = if k.cut == Cut::Words { (640.0, 150.0) } else { k.cut.size() };
    let (w, h) = pixels(size, k.scale);
    let (home, page) = (k.cut == Cut::Home, k.cut == Cut::Page);
    let (bw, bh, joint) = if home || page { (30.0, 12.0, 1.3) } else { (15.0, 6.0, 0.9) };
    let most: f64 = if page { 0.020 } else { 0.034 };
    // where light falls: middle, reach, colour, strength
    let lamps = if home { vec![(520.0, 60.0, 190.0, PINK, 0.26), (300.0, 190.0, 170.0, CYAN, 0.16), (80.0, 110.0, 150.0, AMBER, 0.10)] } else if page { vec![(size.0 * 0.82, 30.0, 300.0, PINK, 0.15), (size.0 * 0.22, 330.0, 300.0, CYAN, 0.09)] } else { vec![(size.0 / 2.0, 14.0, 170.0, PINK, 0.20)] };
    let hash = |a: i64, b: i64| { let n = (a as i32).wrapping_mul(374_761_393).wrapping_add((b as i32).wrapping_mul(668_265_263)) as u32; let n = (n ^ n >> 13).wrapping_mul(1_274_126_177); ((n ^ n >> 16) & 0xFFFF) as f64 / 65535.0 };
    let linear = |v: f64| (v / 255.0).powf(2.2);
    ((w, h), bands(w, h, |y0, band| for (n, line) in band.chunks_mut(w).enumerate() {
        let j = y0 + n;
        let y = (j as f64 + 0.5) / k.scale;
        let row = (y / bh).floor();
        for (i, p) in line.iter_mut().enumerate() {
            let x = (i as f64 + 0.5) / k.scale;
            let shifted = x + (row as i64 % 2) as f64 * bw / 2.0;
            let col = (shifted / bw).floor();
            let (in_x, in_y) = (shifted - col * bw, y - row * bh);
            // the paint, and how much light it takes
            let (mut c, takes) = if in_x < joint || in_y < joint { ([10.0, 6.0, 8.0], 0.45) } else {
                let (q, grain) = (hash(col as i64, row as i64), (hash(i as i64 + 911, j as i64 + 57) - 0.5) * 3.2);
                let up = if in_y < joint + 1.1 { [5.0, 3.5, 4.0] } else { [0.0; 3] }; // light catches the upper edge of a brick
                ([29.0 + q * 13.0 + grain + up[0], 17.0 + q * 7.0 + grain + up[1], 19.0 + q * 8.0 + grain + up[2]], 0.8 + 0.35 * q)
            };
            for (lx, ly, reach, ink, strength) in &lamps {
                let d = (x - lx).hypot(y - ly) / reach;
                if d < 1.0 { let k = (1.0 - d) * (1.0 - d) * strength * takes; for (c, i) in c.iter_mut().zip(ink) { *c += i * 255.0 * k; } }
            }
            let c: Rgb = c.map(|v: f64| v.clamp(0.0, 255.0));
            let bright = 0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2]);
            let k = if bright > most { (most / bright).powf(1.0 / 2.2) } else { 1.0 };
            *p = colour(c[0] * k, c[1] * k, c[2] * k);
        }
    }))
}

// ---------------------------------------------------------------- frosted glass

/// The desktop picture and where the island is over it, all in pixels of the screen. `style`: how Windows lays it there, 10 fills it,
/// 6 fits it, 2 stretches it, 0 leaves it as large as it is.
pub struct Scene { pub wall: Option<(Vec<u32>, usize, usize)>, pub plain: Rgb, pub style: i32, pub screen: (f64, f64), pub at: (f64, f64) }

impl Scene {
    /// The colour behind a spot of the screen.
    fn look(&self) -> impl Fn(f64, f64) -> [f64; 3] + Sync + '_ {
        let (ww, wh) = self.wall.as_ref().map_or((1.0, 1.0), |w| (w.1 as f64, w.2 as f64));
        let (fx, fy) = (self.screen.0 / ww, self.screen.1 / wh);
        let (kx, ky) = match self.style { 2 => (fx, fy), 6 => (fx.min(fy), fx.min(fy)), 0 => (1.0, 1.0), _ => (fx.max(fy), fx.max(fy)) };
        let (ox, oy) = ((self.screen.0 - ww * kx) / 2.0, (self.screen.1 - wh * ky) / 2.0);
        let plain = self.plain.map(|v| v * 255.0);
        move |x, y| {
            let (u, v) = ((x - ox) / kx, (y.max(0.0) - oy) / ky);
            match &self.wall { Some((px, w, h)) if u >= 0.0 && v >= 0.0 && (u as usize) < *w && (v as usize) < *h => { let p = px[v as usize * w + u as usize]; [(p >> 16 & 255) as f64, (p >> 8 & 255) as f64, (p & 255) as f64] }, _ => plain }
        }
    }
}

/// Three box blurs, which is as good as a soft one. Each runs along the row with a sum, whatever its width.
fn soften(grid: &mut Vec<[f64; 3]>, w: usize, h: usize, r: usize) {
    let n = (2 * r + 1) as f64;
    for _ in 0..3 { for across in [true, false] {
        let (len, lines, step, next) = if across { (w, h, 1, w) } else { (h, w, w, 1) };
        let old = grid.clone();
        for l in 0..lines {
            let at = |i: i64| old[l * next + i.clamp(0, len as i64 - 1) as usize * step];
            let mut sum = [0.0; 3];
            for i in -(r as i64)..=r as i64 { let p = at(i); for c in 0..3 { sum[c] += p[c]; } }
            for i in 0..len { grid[l * next + i * step] = sum.map(|v| v / n); let (a, b) = (at(i as i64 - r as i64), at(i as i64 + r as i64 + 1)); for c in 0..3 { sum[c] += b[c] - a[c]; } }
        }
    } }
}

fn bright(c: [f64; 3]) -> f64 { crate::skin::light(c.map(|v| v / 255.0)) }

/// The part of the desktop picture behind the island, frosted, bent a little near the edge as a lens would, with a light rim.
pub fn frost(k: Want, scene: &Scene) -> ((usize, usize), Vec<u32>) {
    let size = if k.cut == Cut::Words { (640.0, 150.0) } else { k.cut.size() };
    let (w, h) = pixels(size, k.scale);
    const CELL: f64 = 4.0;
    const MARGIN: f64 = 32.0;
    // small and blurred: one cell for every 4 points, with a margin for the bending
    let (gw, gh) = (((size.0 + 2.0 * MARGIN) / CELL) as usize + 2, ((size.1 + 2.0 * MARGIN) / CELL) as usize + 2);
    let (left, top, behind) = (scene.at.0 - size.0 / 2.0 * k.scale, scene.at.1, scene.look());
    let mut grid: Vec<[f64; 3]> = (0..gw * gh).map(|i| {
        let mut sum = [0.0; 3];
        for s in 0..9 { let (x, y) = (((i % gw) as f64 * CELL - MARGIN + (s % 3) as f64 * CELL / 3.0) * k.scale + left, ((i / gw) as f64 * CELL - MARGIN + (s / 3) as f64 * CELL / 3.0) * k.scale + top); let c = behind(x, y); for n in 0..3 { sum[n] += c[n] / 9.0; } }
        sum
    }).collect();
    soften(&mut grid, gw, gh, 2);
    let corner = match k.cut { Cut::Home | Cut::Page => if k.floats { 42.0 } else { 30.0 }, Cut::Words => 26.0, _ => size.1 / 2.0 };
    let (above, mid) = (if k.floats { 0.0 } else { -80.0 }, size.0 / 2.0);
    let rim = |x: f64, y: f64| { let (qx, qy) = ((x - mid).abs() - (mid - corner), (y - (above + size.1) / 2.0).abs() - ((size.1 - above) / 2.0 - corner)); corner - qx.max(0.0).hypot(qy.max(0.0)) - qx.max(qy).min(0.0) };
    let sample = |fx: f64, fy: f64| -> [f64; 3] {
        let (fx, fy) = (fx.clamp(0.0, gw as f64 - 1.001), fy.clamp(0.0, gh as f64 - 1.001));
        let (x, y, tx, ty) = (fx as usize, fy as usize, fx.fract(), fy.fract());
        std::array::from_fn(|c| (grid[y * gw + x][c] * (1.0 - tx) + grid[y * gw + x + 1][c] * tx) * (1.0 - ty) + (grid[(y + 1) * gw + x][c] * (1.0 - tx) + grid[(y + 1) * gw + x + 1][c] * tx) * ty)
    };
    let home = k.cut == Cut::Home;
    ((w, h), bands(w, h, |y0, band| for (n, line) in band.chunks_mut(w).enumerate() {
        let j = y0 + n;
        let mut noise = Chance::new((j * 7919 + k.cut as usize * 31 + 11) as u64);
        for (i, p) in line.iter_mut().enumerate() {
            let (x, y) = ((i as f64 + 0.5) / k.scale, (j as f64 + 0.5) / k.scale);
            // a lens near the edge: what is behind is drawn in from further out, on the page whose size never changes
            let (mut sx, mut sy, mut light) = (x, y, 0.0);
            if home {
                let d = rim(x, y);
                if d < 18.0 {
                    let (nx, ny) = (rim(x + 1.0, y) - rim(x - 1.0, y), rim(x, y + 1.0) - rim(x, y - 1.0));
                    let (l, bend) = (nx.hypot(ny) + 1e-9, (1.0 - d / 18.0).powi(2) * 16.0);
                    (sx, sy) = (x - nx / l * bend, y - ny / l * bend);
                    light = if d < 1.3 { 0.55 + 0.25 * (ny / l).max(0.0) } else if d < 3.5 { 0.10 * (1.0 - (d - 1.3) / 2.2) } else { 0.0 };
                }
            }
            let c = sample((sx + MARGIN) / CELL, (sy + MARGIN) / CELL);
            let grey = (c[0] + c[1] + c[2]) / 3.0;
            let sheen = 6.0 * (-y / (size.1 * 0.35)).exp(); // a faint light from above
            let c: [f64; 3] = std::array::from_fn(|i| (grey + (c[i] - grey) * 1.35).clamp(0.0, 255.0) * 0.55 + sheen + if i == 2 { 2.0 } else { 0.0 });
            let b = bright(c);
            let dark = if b > 0.032 { (0.032 / b).powf(1.0 / 2.2) } else { 1.0 };
            let grain = (noise.next() - 0.5) * 2.2;
            let c = c.map(|v| { let v = v * dark; v + (255.0 - v) * light + grain + 0.5 });
            *p = colour(c[0], c[1], c[2]);
        }
    }))
}

/// Clear glass: the desktop picture behind the island, softened only a little, so that what is there can still be made out. One spot for
/// each point. Darkest where the picture is bright, so that white words stay readable. `at`: the left upper corner in pixels of the screen.
pub fn clear((w, h): (usize, usize), scale: f64, at: (f64, f64), scene: &Scene) -> Vec<u32> {
    let behind = scene.look();
    let mut grid: Vec<[f64; 3]> = (0..w * h).map(|i| behind(((i % w) as f64 + 0.5) * scale + at.0, ((i / w) as f64 + 0.5) * scale + at.1)).collect();
    soften(&mut grid, w, h, 3);
    grid.iter().map(|c| {
        let grey = (c[0] + c[1] + c[2]) / 3.0;
        let c = c.map(|v| (grey + (v - grey) * 1.2).clamp(0.0, 255.0) * 0.56);
        let b = bright(c);
        let k = if b > 0.135 { (0.135 / b).powf(1.0 / 2.2) } else { 1.0 };
        colour(c[0] * k + 0.5, c[1] * k + 0.5, c[2] * k + 0.5)
    }).collect()
}

// ---------------------------------------------------------------- covers

/// The order in which the dots of a 4 by 4 patch turn dark.
const ORDER: [usize; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

/// A cover (`n` pixels across, blue first) as the look draws it: in ink dots, or in large pixels. Each dot is a whole number of pixels.
pub fn cover(skin: Skin, px: &[u8], n: usize, scale: f64) -> Option<Vec<u8>> {
    let big = n as f64 / scale > 50.0;
    let dot = match skin { Skin::Retro => if big { 2.0 } else { 1.0 }, Skin::Window => if big { 4.0 } else { 2.0 }, _ => return None };
    let cell = ((dot * scale).round() as usize).max(1);
    let m = n.div_ceil(cell);
    // what is under each dot, on average
    let small: Vec<[f64; 3]> = (0..m * m).map(|i| {
        let (mut sum, mut all) = ([0.0; 3], 0.0);
        for y in i / m * cell..((i / m + 1) * cell).min(n) { for x in i % m * cell..((i % m + 1) * cell).min(n) { let o = (y * n + x) * 4; for c in 0..3 { sum[c] += px[o + c] as f64; } all += 1.0; } }
        sum.map(|v| v / f64::max(all, 1.0))
    }).collect();
    let put = |what: &dyn Fn(usize, usize) -> u32| (0..n * n).flat_map(|i| what(i % n / cell, i / n / cell).to_le_bytes()).collect();
    if skin == Skin::Window { return Some(put(&|a, b| { let c = small[b * m + a]; colour(c[2] + 0.5, c[1] + 0.5, c[0] + 0.5) })); }
    let light: Vec<f64> = small.iter().map(|c| (0.114 * c[0] + 0.587 * c[1] + 0.299 * c[2]) / 255.0).collect();
    // its darkest parts become ink and its lightest paper, or a dark cover would be one black square
    let mut sorted = light.clone();
    sorted.sort_by(f64::total_cmp);
    let (low, high) = (sorted[sorted.len() * 4 / 100], sorted[sorted.len() * 96 / 100]);
    let span = (high - low).max(0.12);
    Some(put(&|a, b| { let l = 0.04 + 0.92 * ((light[b * m + a] - low) / span).clamp(0.0, 1.0); if l > (ORDER[b % 4 * 4 + a % 4] as f64 + 0.5) / 16.0 { 0xFFFBF4E8 } else { 0xFF33322E } }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dark_cover_still_has_light_dots() {
        let px: Vec<u8> = (0..130 * 130).flat_map(|i| { let v = (i % 130 / 5) as u8; [v, v, v, 255] }).collect();
        let dots = cover(Skin::Retro, &px, 130, 1.25).unwrap();
        let light = dots.chunks(4).filter(|p| p[0] > 200).count() as f64 / 16900.0;
        assert!((0.3..0.7).contains(&light), "{light}");
        assert!(cover(Skin::Window, &px, 130, 1.25).is_some() && cover(Skin::Suit, &px, 130, 1.25).is_none());
    }

    #[test]
    fn the_glass_stays_dark_over_a_white_picture() {
        let s = Scene { wall: Some((vec![0xFFFFFFFF; 400], 20, 20)), plain: [0.0; 3], style: 10, screen: (1920.0, 1080.0), at: (960.0, 0.0) };
        let clear = clear((60, 40), 1.25, (600.0, 0.0), &s);
        for p in clear { assert!(crate::skin::contrast([1.0; 3], rgb(p & 0xFFFFFF)) > 5.0); }
        let (_, px) = frost(Want { skin: Skin::Glass, cut: Cut::Page, scale: 1.0, floats: false, tall: 300.0 }, &s);
        for p in px { assert!(crate::skin::contrast([1.0; 3], rgb(p & 0xFFFFFF)) > 11.0); }
    }
}
