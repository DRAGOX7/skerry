//! Makes the square code a phone's camera reads. Enough of the standard for a web address of up to 106 letters.

/// Versions 1 to 6 at error correction M: bytes of data, bytes of correction per block, blocks.
const SIZES: [(usize, usize, usize); 6] = [(16, 10, 1), (28, 16, 1), (44, 26, 1), (64, 18, 2), (86, 24, 2), (108, 16, 4)];

/// How many dots wide it is, and which are dark, row after row. Without the white edge that has to go around it.
#[derive(Clone, PartialEq, Debug)]
pub struct Code { pub n: usize, pub dark: Vec<bool> }

struct Plan { n: usize, dark: Vec<bool>, fixed: Vec<bool> }

impl Plan {
    /// A dot that every code has.
    fn set(&mut self, r: i32, c: i32, on: bool) {
        let n = self.n as i32;
        if r >= 0 && c >= 0 && r < n && c < n { let i = (r * n + c) as usize; (self.dark[i], self.fixed[i]) = (on, true); }
    }

    fn mask(&mut self, m: usize) {
        for r in 0..self.n { for c in 0..self.n {
            let i = r * self.n + c;
            let turn = match m {
                0 => (r + c) % 2 == 0, 1 => r % 2 == 0, 2 => c % 3 == 0, 3 => (r + c) % 3 == 0, 4 => (r / 2 + c / 3) % 2 == 0,
                5 => r * c % 2 + r * c % 3 == 0, 6 => (r * c % 2 + r * c % 3) % 2 == 0, _ => ((r + c) % 2 + r * c % 3) % 2 == 0,
            };
            if !self.fixed[i] && turn { self.dark[i] ^= true; }
        } }
    }

    fn format(&mut self, m: usize) {
        let mut rem = m as u32; // correction M is 00 in front of the mask
        for _ in 0..10 { rem = rem << 1 ^ (rem >> 9) * 0x537; }
        let bits = ((m as u32) << 10 | rem) ^ 0x5412;
        let (b, n) = (|i: i32| bits >> i & 1 != 0, self.n as i32);
        for i in 0..6 { self.set(i, 8, b(i)); }
        self.set(7, 8, b(6)); self.set(8, 8, b(7)); self.set(8, 7, b(8));
        for i in 9..15 { self.set(8, 14 - i, b(i)); }
        for i in 0..8 { self.set(8, n - 1 - i, b(i)); }
        for i in 8..15 { self.set(n - 15 + i, 8, b(i)); }
        self.set(n - 8, 8, true);
    }

    /// How much it looks like its own fixed parts.
    fn penalty(&self) -> i32 {
        let (n, d) = (self.n, &self.dark);
        let mut p = 0;
        for turn in [false, true] { for a in 0..n {
            let at = |b: usize| if turn { d[b * n + a] } else { d[a * n + b] };
            let mut run = 1;
            for b in 1..=n {
                if b < n && at(b) == at(b - 1) { run += 1; continue; }
                if run >= 5 { p += run - 2; }
                run = 1;
            }
            // anything that looks like a corner square
            for b in 0..n - 10 { if matches!((0..11).fold(0, |v, i| v << 1 | at(b + i) as u32), 0b10111010000 | 0b00001011101) { p += 40; } }
        } }
        for r in 0..n - 1 { for c in 0..n - 1 { let i = r * n + c; if d[i] == d[i + 1] && d[i] == d[i + n] && d[i] == d[i + n + 1] { p += 3; } } }
        let (on, all) = (d.iter().filter(|d| **d).count() as i32, (n * n) as i32);
        p + (on * 20 - all * 10).abs() / all * 10
    }
}

/// Nothing: too long for this code.
pub fn make(text: &str) -> Option<Code> {
    let v = SIZES.iter().position(|s| s.0 - 2 >= text.len())?;
    let all = codewords(text.as_bytes(), SIZES[v]);
    let n = 21 + 4 * v;
    let mut p = Plan { n, dark: vec![false; n * n], fixed: vec![false; n * n] };
    let end = n as i32;
    for i in 0..end { p.set(6, i, i % 2 == 0); p.set(i, 6, i % 2 == 0); }
    for (r, c) in [(3, 3), (3, end - 4), (end - 4, 3)] { for y in -4i32..=4 { for x in -4i32..=4 { p.set(r + y, c + x, !matches!(x.abs().max(y.abs()), 2 | 4)); } } }
    if v > 0 { for y in -2i32..=2 { for x in -2i32..=2 { p.set(end - 7 + y, end - 7 + x, x.abs().max(y.abs()) != 1); } } }
    p.format(0);

    // the data goes up and down in pairs of columns, from the right
    let (mut bit, mut right) = (0, end - 1);
    while right >= 1 {
        if right == 6 { right = 5; }
        for step in 0..end {
            let r = if (right + 1) & 2 == 0 { end - 1 - step } else { step };
            for c in [right, right - 1] {
                let i = (r * end + c) as usize;
                if p.fixed[i] { continue; }
                if bit < all.len() * 8 { p.dark[i] = all[bit / 8] >> (7 - bit % 8) & 1 != 0; }
                bit += 1;
            }
        }
        right -= 2;
    }

    // one of eight patterns is laid over it: the one that looks least like the fixed parts reads best
    let mut best = (i32::MAX, 0);
    for m in 0..8 { p.mask(m); p.format(m); let q = p.penalty(); if q < best.0 { best = (q, m); } p.mask(m); }
    p.mask(best.1);
    p.format(best.1);
    Some(Code { n, dark: p.dark })
}

fn times(x: u8, y: u8) -> u8 { (0..8).rev().fold(0u32, |z, i| z << 1 ^ (z >> 7) * 0x11D ^ (y as u32 >> i & 1) * x as u32) as u8 }

fn codewords(text: &[u8], (size, ec, blocks): (usize, usize, usize)) -> Vec<u8> {
    let mut bits = vec![];
    let mut add = |value: usize, n: usize| for i in (0..n).rev() { bits.push(value >> i & 1 != 0); };
    add(4, 4);
    add(text.len(), 8);
    for b in text { add(*b as usize, 8); }
    add(0, (size * 8 - 12 - text.len() * 8).min(4));
    let mut data: Vec<u8> = bits.chunks(8).map(|c| (0..8).fold(0, |v, i| v << 1 | c.get(i).is_some_and(|b| *b) as u8)).collect();
    for pad in [0xEC, 0x11].into_iter().cycle() { if data.len() >= size { break; } data.push(pad); }

    // bytes of correction (Reed-Solomon), worked out per block; then the blocks are woven together
    let mut divisor = vec![0u8; ec];
    divisor[ec - 1] = 1;
    let mut root = 1;
    for _ in 0..ec { for j in 0..ec { divisor[j] = times(divisor[j], root) ^ divisor.get(j + 1).copied().unwrap_or(0); } root = times(root, 2); }
    let each = size / blocks;
    let extra: Vec<Vec<u8>> = data.chunks(each).map(|b| {
        let mut rem = vec![0u8; ec];
        for x in b { let f = x ^ rem[0]; rem.rotate_left(1); rem[ec - 1] = 0; for (r, d) in rem.iter_mut().zip(&divisor) { *r ^= times(*d, f); } }
        rem
    }).collect();
    (0..each).flat_map(|i| data.chunks(each).map(move |b| b[i])).chain((0..ec).flat_map(|i| extra.iter().map(move |b| b[i]))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A number for the whole picture, to compare with what other programs make.
    fn sum(c: &Code) -> u64 { c.dark.iter().fold(0xcbf2_9ce4_8422_2325, |h, d| (h ^ *d as u64).wrapping_mul(0x100_0000_01b3)) }

    #[test]
    fn corners_and_size_are_as_the_standard_says() {
        for (len, n) in [(1, 21), (14, 21), (15, 25), (26, 25), (42, 29), (62, 33), (84, 37), (106, 41)] {
            let c = make(&"x".repeat(len)).unwrap();
            assert_eq!(c.n, n);
            for (r, col) in [(0, 0), (0, n - 7), (n - 7, 0)] { for i in 0..7 { assert!(c.dark[r * n + col + i] && c.dark[(r + i) * n + col]); } assert!(!c.dark[(r + 1) * n + col + 1] && c.dark[(r + 3) * n + col + 3]); }
        }
        assert_eq!(make(&"x".repeat(107)), None);
        assert_ne!(sum(&make("a").unwrap()), sum(&make("b").unwrap()));
    }

    /// For a comparison with the C# island: SKERRY_QR names a file with a text on each line; each code is written beside it.
    #[test]
    fn writes_codes_to_compare() {
        let Ok(f) = std::env::var("SKERRY_QR") else { return };
        let out: String = std::fs::read_to_string(&f).unwrap().lines().map(|l| { let c = make(l).unwrap(); c.dark.chunks(c.n).map(|r| r.iter().map(|d| if *d { '#' } else { '.' }).collect::<String>() + "\n").collect::<String>() + "\n" }).collect();
        std::fs::write(f + ".out", out).unwrap();
    }
}
