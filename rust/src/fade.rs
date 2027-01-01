//! How the closed island's things and the open page change places (FadeIn and FadeOut in the C# island).

use crate::draw::Fade;
use std::time::Instant;

/// `still`: only the light changes, not the size.
pub struct Fader { pub still: bool, on: bool, from: Fade, since: Instant }

const IN: f64 = 0.52;
const WAIT: f64 = 0.07;
const OUT: f64 = 0.15;

impl Fader {
    pub fn new(on: bool) -> Self { Self { still: false, on, from: Fade { seen: on as u8 as f64, size: 1.0 }, since: Instant::now() - std::time::Duration::from_secs(9) } }

    pub fn turn(&mut self, on: bool, from_size: f64) {
        if on == self.on { return; }
        self.from = self.now();
        if on && self.from.seen < 0.004 { self.from = Fade { seen: 0.0, size: if self.still { 1.0 } else { from_size } }; }
        (self.on, self.since) = (on, Instant::now());
    }

    pub fn now(&self) -> Fade { self.after(self.since.elapsed().as_secs_f64()) }

    pub fn moving(&self) -> bool { self.since.elapsed().as_secs_f64() < if self.on { WAIT + IN } else { OUT } }

    fn after(&self, t: f64) -> Fade {
        if !self.on {
            let k = (t / OUT).min(1.0);
            return Fade { seen: self.from.seen * (1.0 - k * k * k), size: if self.still { self.from.size } else { self.from.size + (0.9 - self.from.size) * k } };
        }
        let t = t - WAIT;
        if t <= 0.0 { return self.from; }
        if t >= IN { return Fade { seen: 1.0, size: 1.0 }; }
        let left = 1.0 - (t / 0.34).min(1.0);
        // one soft swing past its size and back
        let u = 1.0 - t / IN;
        let swing = ((7.0 * u).exp() - 1.0) / (7f64.exp() - 1.0) * (std::f64::consts::TAU * 1.25 * u).sin();
        Fade { seen: self.from.seen + (1.0 - self.from.seen) * (1.0 - left * left * left), size: self.from.size + (1.0 - self.from.size) * (1.0 - swing) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_in_and_goes_out() {
        let mut f = Fader::new(false);
        f.turn(true, 0.88);
        let (a, b, c) = (f.after(0.0), f.after(0.2), f.after(1.0));
        assert_eq!((a.seen, a.size), (0.0, 0.88));
        assert!(b.seen > 0.5 && b.seen < 1.0 && b.size > 0.88 && b.size < 1.1);
        assert_eq!((c.seen, c.size), (1.0, 1.0));
        let mut g = Fader::new(true);
        g.turn(false, 0.9);
        assert!(g.after(0.0).seen == 1.0 && g.after(0.2).seen == 0.0);
    }
}
