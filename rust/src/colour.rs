//! Colours out of a cover, and the soft light they throw behind the song (ArtColor.cs and Glow.cs).

pub type Rgb = [f64; 3];
pub const WHITE: Rgb = [1.0; 3];

fn to_hsv([r, g, b]: Rgb) -> (f64, f64, f64) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 { 0.0 } else if max == r { ((g - b) / d) % 6.0 } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 } * 60.0;
    (if h < 0.0 { h + 360.0 } else { h }, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn from_hsv(h: f64, s: f64, v: f64) -> Rgb {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let (r, g, b) = match (h / 60.0) as i32 { 0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x), 3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x) };
    [r + v - c, g + v - c, b + v - c]
}

fn pixels(bgra: &[u8]) -> impl Iterator<Item = Rgb> + '_ { bgra.chunks_exact(4).map(|p| [p[2] as f64 / 255.0, p[1] as f64 / 255.0, p[0] as f64 / 255.0]) }

/// The cover's own colour, made strong enough for the bars, and a second one that goes with it. A grey cover gives white.
pub fn pair(bgra: &[u8]) -> (Rgb, Rgb) {
    let (mut sum, mut total) = ([0.0; 3], 0.0);
    for c in pixels(bgra) {
        let (_, s, v) = to_hsv(c);
        let weight = s * s * v.powf(1.5) + 0.002;
        for i in 0..3 { sum[i] += c[i] * weight; }
        total += weight;
    }
    if total == 0.0 { return (WHITE, WHITE); }
    let (hue, s, v) = to_hsv(sum.map(|x| x / total));
    if s < 0.12 { return (WHITE, WHITE); }
    let first = from_hsv(hue, (s * 1.25).clamp(0.45, 0.9), v.max(0.9));

    let (mut bins, mut all) = ([0.0; 12], 0.0);
    for c in pixels(bgra) {
        let (h, s, v) = to_hsv(c);
        let weight = s * s * v.powf(1.5);
        all += weight;
        let apart = (h - hue).abs() % 360.0;
        if apart.min(360.0 - apart) >= 35.0 { bins[(h / 30.0) as usize % 12] += weight; }
    }
    let best = (0..12).max_by(|&a, &b| bins[a].total_cmp(&bins[b])).unwrap();
    if bins[best] >= all * 0.12 { return (first, from_hsv(best as f64 * 30.0 + 15.0, 0.8, 0.95)); }
    let (h, s, v) = to_hsv(first);
    (first, from_hsv((h + 345.0) % 360.0, s, v))
}

/// How bright the light may get, so that words on it keep a contrast of 4.5 to 1.
const MOST: (f64, f64) = (0.042, 0.018);

/// The second colour beside one you chose yourself.
pub fn beside(c: Rgb) -> Rgb { let (h, s, v) = to_hsv(c); if s < 0.12 { c } else { from_hsv((h + 345.0) % 360.0, s, v) } }

pub fn luminance(c: Rgb) -> f64 {
    let l = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
}

fn dim(c: Rgb, most: f64) -> Rgb {
    if luminance(c) <= most { return c; }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..16 { let k = (lo + hi) / 2.0; if luminance(c.map(|v| v * k)) > most { hi = k } else { lo = k } }
    c.map(|v| v * lo)
}

/// The same colour mixed with white until small numbers in it can be read on the light.
pub fn readable(c: Rgb) -> Rgb {
    let need = 4.6 * (MOST.0 + 0.05) - 0.05;
    (0..=25).map(|i| c.map(|v| v + (1.0 - v) * i as f64 * 0.04)).find(|&m| luminance(m) >= need).unwrap_or(WHITE)
}

/// The light, w by h pixels: a strong one beside the cover and a fainter one further right, both gone before the edges.
pub fn glow(near: Rgb, far: Rgb, w: usize, h: usize, scale: f64) -> Vec<u8> {
    let (near, far) = (dim(near, MOST.0).map(|v| v as f32 * 255.0), dim(far, MOST.1).map(|v| v as f32 * 255.0));
    let (wide, high, scale) = (w as f32 / scale as f32, h as f32 / scale as f32, scale as f32);
    let light = |dx: f32, dy: f32, left: f32, right: f32, up: f32, down: f32| {
        let (dx, dy) = (dx / if dx < 0.0 { left } else { right }, dy / if dy < 0.0 { up } else { down });
        let d = 1.0 - dx * dx - dy * dy;
        if d <= 0.0 { 0.0 } else { d.powf(2.2) }
    };
    let mut px = vec![0u8; w * h * 4];
    let mut noise = 0x9E37_79B9u32;
    for (y, row) in px.chunks_exact_mut(w * 4).enumerate() {
        let py = (y as f32 + 0.5) / scale;
        let t = ((py - 4.0) / 56.0).clamp(0.0, 1.0);
        let up = t * t * (3.0 - 2.0 * t);
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let at = (x as f32 + 0.5) / scale;
            let a = light(at - 146.0, py - 134.0, 146.0, 440.0, 134.0, high - 134.0) * up;
            let b = light(at - 430.0, py - 160.0, 340.0, wide - 430.0, 150.0, high - 160.0) * up * (1.0 - a);
            // a little noise hides the steps between dark shades, which would show as rings
            noise ^= noise << 13; noise ^= noise >> 17; noise ^= noise << 5;
            let n = (noise >> 8) as f32 / 16_777_216.0;
            if a + b <= 0.0 || x == 0 || x == w - 1 { continue; } // the outermost columns would spill over the island's edge
            for i in 0..3 { p[i] = (near[2 - i] * a + far[2 - i] * b + n) as u8; }
            p[3] = 255; // it lies on black
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dark_blue_cover_gives_clear_blue_bars() {
        let (c, _) = pair(&[120, 40, 20, 255].repeat(16));
        assert!((c[2] - 0.9).abs() < 0.01 && c[0] < 0.12 && c[1] > c[0] && c[1] < 0.5, "{c:?}");
    }

    #[test]
    fn a_grey_cover_gives_white_bars() { assert_eq!(pair(&[90, 90, 90, 255].repeat(16)), (WHITE, WHITE)); }

    #[test]
    fn a_second_colour_in_the_cover_is_found() {
        let (_, far) = pair(&[[200, 40, 20, 255].repeat(12), [20, 40, 220, 255].repeat(6)].concat());
        let (h, ..) = to_hsv(far);
        assert!((h - 15.0).abs() < 1.0 || (h - 225.0).abs() < 1.0, "{h}");
    }

    #[test]
    fn words_stay_readable_on_the_light() {
        for hue in (0..360).step_by(15) {
            let c = from_hsv(hue as f64, 0.9, 0.95);
            let brightest = glow(c, c, 640, 228, 1.0).chunks_exact(4).map(|p| luminance([p[2] as f64 / 255.0, p[1] as f64 / 255.0, p[0] as f64 / 255.0])).fold(0.0, f64::max);
            let contrast = (luminance(readable(c)) + 0.05) / (brightest + 0.05);
            assert!(contrast >= 4.5, "hue {hue}: {contrast}");
        }
    }

    #[test]
    fn the_light_is_gone_at_the_top_edge() { assert!(glow(WHITE, WHITE, 640, 228, 1.0)[..640 * 4 * 3].iter().all(|&v| v <= 1 || v == 255)); }
}
