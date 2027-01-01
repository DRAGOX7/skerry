//! The Ink look: a black liquid that lives on the island. The island, its drips, the tendrils and a hanging message are one surface
//! that melts together, worked out again for every picture while it moves. Only the wet edge is drawn; further in the island is black
//! already. It is measured in points from the island's upper middle, and shown in a window of its own above the island, which lets
//! clicks through. It comes to rest when nobody does anything with it.

use crate::air::Air;
use crate::draw::Room;
use crate::page::{Front, Tab, COVER};
use crate::settings::Item;
use crate::spring::Spring;
use crate::Island;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};

type P = (f64, f64);
/// Left, top, right, bottom.
type Rect = (f64, f64, f64, f64);

fn dist(x: f64, y: f64) -> f64 { x.hypot(y) }
fn smooth(a: f64, b: f64, x: f64) -> f64 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn between(x: f64, a: f64, b: f64) -> f64 { x.max(a).min(b) }

/// What the island is doing at this moment.
#[derive(Clone, Copy, Default)]
pub struct Scene {
    pub x0: f64, pub x1: f64, pub low: f64, pub round: f64,
    pub floats: bool, pub open: bool,
    /// Shrunk to a thin line, with no ink at all.
    pub line: bool,
    /// May move by itself.
    pub alive: bool,
    /// "Still" in Settings: no movement of its own, ever.
    pub still: bool,
    pub message: Option<Rect>, pub cover: Option<Rect>,
    /// How far a message has come down, and how fast.
    pub hang: f64, pub hang_speed: f64,
    pub pointer: Option<P>,
    /// How loud the low notes are, 0 to 1.
    pub beat: f64,
    /// How many seconds the ropes hold a pointer that rests outside.
    pub patience: f64,
}

struct Drip { at: f64, small_at: f64, length: f64, small: f64, thick: f64, period: f64, phase: f64, len: Spring, sway: Spring }
struct Finger { path: [f64; 8], radii: [f64; 4], wait: f64, grown: Spring }
/// A rope from the island's edge to the pointer: where along the edge, how late it starts, where on the pointer it holds, how much
/// strain it bears. `torn`: since it broke, with how it lay at that moment.
struct Arm { at: f64, wait: f64, round: f64, breaks: f64, gone: bool, grown: Spring, torn: f64, root: P, mid: P, back: Spring }
struct Fall { x: f64, y: f64, r: f64, v: f64 }
struct Wave { x: f64, y: f64, age: f64 }

/// A row of circles that get thicker and thinner: a drip, a tendril, a neck.
const MOST: usize = 18;
#[derive(Clone)]
struct Strand { n: usize, x: [f32; MOST], y: [f32; MOST], r: [f32; MOST], /** One over the square of each part's length. */ short: [f32; MOST], blend: f32, left: f32, top: f32, right: f32, low: f32 }

pub struct Ink {
    drips: [Drip; 5], fingers: [Finger; 4], arms: [Arm; 6],
    open: Spring, there: Spring, swell: Spring, hand: [Spring; 2], root: [Spring; 2], creep: [Spring; 4],
    falls: Vec<Fall>, waves: Vec<Wave>,
    time: f64, pace: f64, stir: f64, last: P, beat: f64, hold: f64,
    grabbed: f64, tired: f64, strain: f64, speed: f64,
    last_pointer: Option<P>, broke_at: P, last_far: f64,
    was_open: bool, held: bool, started: bool, grab: bool, flat: bool, spent: bool,
    /// The last rope broke; whoever reads it clears it.
    pub snapped: bool,
    cover: Rect, s: Scene,
    under: Vec<Strand>, over: Vec<Strand>,
}

impl Default for Ink {
    fn default() -> Self {
        let sp = |e| Spring::new(0.0, e);
        let drip = |at, small_at, length, small, thick, period, phase| Drip { at, small_at, length, small, thick, period, phase, len: sp(0.05), sway: sp(0.05) };
        let finger = |path, radii, wait| Finger { path, radii, wait, grown: sp(0.004) };
        let arm = |at, wait, round, breaks| Arm { at, wait, round, breaks, gone: false, grown: sp(0.004), torn: 9.0, root: (0.0, 0.0), mid: (0.0, 0.0), back: sp(0.004) };
        Self {
            // where they are is counted from the nearer side: minus means from the right
            drips: [drip(46.0, 27.0, 30.0, 8.0, 1.0, 7.5, 0.35), drip(78.0, 44.0, 9.0, 0.0, 0.75, 99.0, 0.0), drip(-42.0, -25.0, 44.0, 13.0, 1.1, 10.5, 0.0), drip(-74.0, -44.0, 12.0, 0.0, 0.8, 99.0, 0.0), drip(-232.0, -60.0, 7.0, 0.0, 0.7, 99.0, 0.0)],
            // over the cover, from its lower left corner: curves of four points, and how thick they are along the way
            fingers: [finger([-11.0, 26.0, -5.0, -8.0, -9.0, -36.0, 10.0, -70.0], [13.0, 8.5, 5.5, 1.2], 0.10), finger([-8.0, 24.0, 8.0, -6.0, 14.0, -26.0, 36.0, -50.0], [13.0, 8.0, 5.0, 1.2], 0.02),
                finger([-2.0, 26.0, 20.0, 4.0, 34.0, -6.0, 64.0, -24.0], [13.0, 8.0, 5.0, 1.2], 0.06), finger([0.0, 30.0, 30.0, 22.0, 52.0, 14.0, 86.0, 12.0], [12.0, 7.5, 4.5, 1.0], 0.14)],
            arms: [arm(-1.0, 0.07, 3.6, 0.66), arm(-0.56, 0.02, 2.7, 0.86), arm(-0.17, 0.0, 1.9, 9.0), arm(0.22, 0.03, 1.1, 0.93), arm(0.62, 0.05, 0.3, 0.79), arm(1.0, 0.09, -0.7, 0.73)],
            open: sp(0.004), there: sp(0.004), swell: sp(0.01), hand: [sp(0.05), sp(0.05)], root: [sp(0.05), sp(0.05)], creep: [sp(0.05), sp(0.05), sp(0.05), sp(0.05)],
            falls: vec![], waves: vec![], time: 11.0, pace: 0.0, stir: 0.0, last: (0.0, 0.0), beat: 0.0, hold: 0.0, grabbed: 0.0, tired: 0.0, strain: 0.0, speed: 0.0,
            last_pointer: None, broke_at: (0.0, 0.0), last_far: 0.0, was_open: false, held: false, started: false, grab: false, flat: false, spent: false, snapped: false,
            cover: (0.0, 0.0, 0.0, 0.0), s: Scene::default(), under: vec![], over: vec![],
        }
    }
}

impl Ink {
    /// The ropes have the pointer: the island waits for what happens.
    pub fn holding(&self) -> bool { self.grab && self.s.open }
    /// 0 while it holds easily, 1 when the last rope breaks.
    pub fn strain(&self) -> f64 { if self.grab { self.strain } else { 0.0 } }

    /// Something touched it here: a ring runs through it, and what hangs jumps.
    pub fn touch(&mut self, (x, y): P) {
        if self.s.still { return; }
        self.ring(x, y);
        for d in &mut self.drips { d.len.velocity += 90.0 * d.thick; }
    }
    fn ring(&mut self, x: f64, y: f64) { if self.waves.len() > 3 { self.waves.remove(0); } self.waves.push(Wave { x, y, age: 0.0 }); }

    fn springs(&mut self) -> Vec<&mut Spring> {
        let mut all: Vec<&mut Spring> = vec![&mut self.open, &mut self.there, &mut self.swell];
        all.extend(self.hand.iter_mut().chain(&mut self.root).chain(&mut self.creep));
        for d in &mut self.drips { all.extend([&mut d.len, &mut d.sway]); }
        all.extend(self.fingers.iter_mut().map(|f| &mut f.grown));
        for a in &mut self.arms { all.extend([&mut a.grown, &mut a.back]); }
        all
    }

    fn start(&mut self, s: &Scene) {
        (self.started, self.last, self.was_open, self.held) = (true, (s.x0, s.low), s.open, false);
        self.open.snap(s.open as u8 as f64);
        for d in &mut self.drips { d.len.configure(0.6, 0.40); d.sway.configure(0.8, 0.30); }
        for c in &mut self.creep { c.configure(0.55, 0.62); }
        for f in &mut self.fingers { f.grown.configure(0.62, 0.62); }
        self.open.configure(0.42, 1.0); self.there.configure(0.40, 1.0); self.swell.configure(0.34, 0.62);
        for h in &mut self.hand { h.configure(0.15, 0.74); }
        for r in &mut self.root { r.configure(0.34, 0.85); }
        for a in &mut self.arms { a.grown.configure(0.26, 0.8); a.back.configure(0.34, 0.42); }
    }

    /// Moves everything on. False once there is nothing left to move.
    pub fn step(&mut self, dt: f64, s: Scene) -> bool {
        self.s = s;
        if !self.started { self.start(&s); }
        if let Some(c) = s.cover { self.cover = c; }
        let alive = s.alive && !s.still;
        self.pace += (alive as u8 as f64 - self.pace) * (1.0 - (-dt * 3.0).exp());
        if s.still || !alive && self.pace < 0.02 { self.pace = 0.0; }
        self.time += dt * self.pace;
        self.beat += (if alive { s.beat } else { 0.0 } - self.beat) * (1.0 - (-dt * 14.0).exp());
        if !alive && self.beat < 0.01 { self.beat = 0.0; }

        // how fast the island itself moves: what hangs on it stays behind for a moment, and the surface gets restless
        let (vx, vy) = if dt > 0.0 { ((s.x0 - self.last.0) / dt, (s.low - self.last.1) / dt) } else { (0.0, 0.0) };
        if self.flat && (self.root[1].target - self.last.1).abs() < 2.0 { self.root[1].value += s.low - self.last.1; self.root[1].target = s.low; }
        else if !self.flat { let by = (s.x0 - self.last.0) * if self.root[0].target < (s.x0 + s.x1) / 2.0 { 1.0 } else { -1.0 }; self.root[0].value += by; self.root[0].target += by; }
        self.last = (s.x0, s.low);
        self.stir = (if s.still { 0.0 } else { ((vx.abs() + vy.abs()) / 900.0).min(1.0) }).max(self.stir * (-dt * 3.2).exp());
        if self.stir < 0.01 { self.stir = 0.0; }

        self.open.target = s.open as u8 as f64;
        self.there.target = !s.line as u8 as f64;
        let changed = s.open != self.was_open;
        if changed && self.grab { self.release(); } // the edge moves away by itself: that is no reason to break
        self.was_open = s.open;

        self.drip(dt, alive, vx, vy);

        // along the top of the screen; they draw back a little before they go out
        let room = (440.0 + s.x0.max(-s.x1) - 6.0).max(0.0);
        for i in 0..4 {
            let lower = i % 2 == 1;
            let want = if s.floats || s.line { 0.0 } else { room.min(if s.open { if lower { 52.0 } else { 98.0 } } else if lower { 26.0 } else { 52.0 } * if i < 2 { 1.0 } else { 1.08 }) };
            if changed && !s.still { self.creep[i].velocity = if s.open { -260.0 - 70.0 * i as f64 } else { 160.0 }; }
            self.creep[i].target = want * (1.0 + 0.07 * (self.time * 0.6 + i as f64 * 1.7).sin());
        }

        // fingers on the cover; they let go of it while the pointer is there
        let holds = s.cover.is_some() && s.open;
        if holds != self.held { (self.held, self.hold) = (holds, 0.0); }
        self.hold += dt;
        let near = !s.still && matches!((s.cover, s.pointer), (Some(c), Some(p)) if p.0 >= c.0 - 6.0 && p.0 <= c.2 + 6.0 && p.1 >= c.1 - 6.0 && p.1 <= c.3 + 6.0);
        for (i, f) in self.fingers.iter_mut().enumerate() {
            let want = if !holds { 0.0 } else if near { 0.30 } else { 1.0 + 0.035 * (self.time * 1.1 + i as f64 * 1.9).sin() };
            if want > 0.0 && f.grown.target == 0.0 && !s.still { if self.hold < 0.18 + f.wait { continue; } f.grown.velocity = -1.4; }
            f.grown.target = want;
        }

        self.reach(dt);

        self.falls.retain_mut(|f| { f.v += 760.0 * dt; f.y += f.v * dt; f.r -= dt * 5.5; f.r >= 0.5 && !s.still });
        self.waves.retain_mut(|w| { w.age += dt; w.age <= 1.3 });
        let mut moving = false;
        for a in &mut self.arms { a.torn = (a.torn + dt).min(9.0); moving |= a.torn < 0.4; }
        for sp in self.springs() { if s.still { let t = sp.target; sp.snap(t); } else { moving |= sp.step(dt); } }
        moving || self.pace > 0.0 || self.stir > 0.0 || self.beat > 0.0 || !self.falls.is_empty() || !self.waves.is_empty() || holds && self.hold < 0.5 && !s.still
    }

    fn drip_x(&self, i: usize) -> f64 {
        let (d, half) = (&self.drips[i], (self.s.x1 - self.s.x0) / 2.0);
        let at = d.small_at + (d.at - d.small_at) * self.open.value.clamp(0.0, 1.0);
        if at > 0.0 { self.s.x0 + at.min(half) } else { self.s.x1 + at.max(-half) }
    }

    /// The drips: they fill slowly until the neck gives way, lag behind the island, and lean towards the pointer.
    fn drip(&mut self, dt: f64, alive: bool, vx: f64, vy: f64) {
        let s = self.s;
        for i in 0..self.drips.len() {
            let x = self.drip_x(i);
            let d = &mut self.drips[i];
            let mut length = if s.line { 0.0 } else if s.open { d.length } else if s.message.is_none() { d.small } else { d.small * 0.4 };
            let (tip, mut aim) = (s.low + d.len.value, 0.9 * (self.time * 0.9 + i as f64 * 2.1).sin() * self.pace);
            if alive && length > 20.0 {
                d.phase += dt / d.period;
                let full = ((d.phase - 0.35) / 0.65).clamp(0.0, 1.0);
                length *= 1.0 + 0.55 * full * full;
                if d.phase >= 1.0 {
                    self.falls.push(Fall { x: x + d.sway.value, y: tip, r: 3.5 * d.thick, v: 30.0 });
                    d.phase = 0.0;
                    d.len.value *= 0.72;
                    d.len.velocity = -260.0;
                }
            }
            if !s.still {
                d.len.value = (d.len.value - vy * dt * 0.30).clamp(0.0, 90.0);
                d.sway.value = (d.sway.value - vx * dt * 0.30 * if d.at > 0.0 { 1.0 } else { -1.0 }).clamp(-18.0, 18.0);
                // out of the way of the ropes
                if self.flat && length < 20.0 { length *= 1.0 - self.swell.value.clamp(0.0, 1.0) * smooth(64.0, 40.0, (x - self.root[0].value).abs()); }
                if let Some(p) = s.pointer.filter(|_| length > 4.0) {
                    let pull = smooth(100.0, 18.0, dist(p.0 - x, p.1 - tip));
                    aim += ((p.0 - x) * 0.55).clamp(-15.0, 15.0) * pull;
                    length += (p.1 - tip).clamp(-6.0, 20.0) * pull * if s.open { 1.0 } else { 0.4 };
                }
            }
            (d.len.target, d.sway.target) = (length, aim);
        }
    }

    /// Near the pointer the edge swells. Once the pointer is beyond it, ropes from along the edge take hold of it and stretch, until it
    /// has gone too far: then they break one after the other, one half springs back and the other dries up on the pointer. They also
    /// tire of a pointer that only rests there. Whoever just hurries away is left alone.
    fn reach(&mut self, dt: f64) {
        let s = self.s;
        let Some(p) = s.pointer.filter(|_| !s.still && !s.line) else {
            self.swell.target = 0.0;
            self.last_pointer = None;
            if self.grab { self.tear_all(); }
            return;
        };
        let moved = self.last_pointer.map_or(0.0, |w| dist(p.0 - w.0, p.1 - w.1));
        self.last_pointer = Some(p);
        if dt > 0.0 { self.speed = (moved / dt).max(self.speed * (-dt * 12.0).exp()); } // at once when it starts, a moment later when it stops
        let (mut x, mut y, size) = (between(p.0, s.x0, s.x1), between(p.1, 0.0, s.low), if s.open { 1.0 } else { 0.5 });
        let outside = x != p.0 || y != p.1;
        let (left, right, low, up) = (x - s.x0, s.x1 - x, s.low - y, if s.floats { y } else { 1e3 });
        let d = if outside { dist(p.0 - x, p.1 - y) } else { left.min(right).min(low).min(up) };
        if outside { self.flat = (p.1 - y).abs() >= (p.0 - x).abs(); } else {
            self.flat = d == low || d == up;
            if d == low { y = s.low; } else if d == up { y = 0.0; } else { x = if d == left { s.x0 } else { s.x1 }; }
        }
        // not out of the round corners, where there is nothing to hold on to
        let (spread, middle) = (40.0 * size, (s.x0 + s.x1) / 2.0);
        if self.flat { x = between(x, (s.x0 + spread * 0.8).min(middle), (s.x1 - spread * 0.8).max(middle)); }
        else { y = between(y, (spread * 0.9).min(s.low), (s.low - s.round * 0.6 - spread * 0.5).max(0.0)); }

        if self.swell.value < 0.03 && !self.grab { self.root[0].snap(x); self.root[1].snap(y); }
        (self.root[0].target, self.root[1].target) = (x, y);
        let far = self.limit();
        if !outside || d > far * 1.6 || dist(p.0 - self.broke_at.0, p.1 - self.broke_at.1) > 120.0 { self.spent = false; }
        if !self.grab && !self.spent && outside && d < far * 0.72 && self.speed < 800.0 {
            self.grab = true;
            (self.grabbed, self.tired, self.strain, self.last_far) = (0.0, 0.0, 0.0, d);
            self.hand[0].snap(p.0); self.hand[1].snap(p.1);
            for a in &mut self.arms { a.grown.snap(0.0); a.gone = false; }
        } else if self.grab && !outside { self.release(); }

        self.grabbed += dt;
        if self.grab {
            // playing with them tires them far less than lying still in front of them, and coming closer gives them strength
            self.tired = (self.tired + dt * if self.speed > 25.0 { 0.3 } else { 1.0 } - (self.last_far - d).max(0.0) * 0.02).max(0.0);
            self.last_far = d;
            let worn = self.tired / s.patience.max(0.5);
            self.strain += ((d / far).max(if worn < 0.45 { 0.0 } else { 0.6 + 0.4 * (worn - 0.45) / 0.55 }) - self.strain) * (1.0 - (-dt * 26.0).exp());
            if d > far || worn >= 1.0 { self.tear_all(); }
            else { for i in 0..self.arms.len() {
                let (gone, breaks) = (self.arms[i].gone, self.arms[i].breaks);
                if !gone && self.strain > breaks { self.arms[i].gone = true; self.tear(i); }
                else if gone && self.strain < breaks - 0.12 { self.arms[i].gone = false; } // close again: it reaches out once more
            } }
        }
        for (i, a) in self.arms.iter_mut().enumerate() { a.grown.target = if !self.grab || a.gone || !s.open && !matches!(i, 1 | 2 | 4) { 0.0 } else if self.grabbed > a.wait { 1.0 } else { a.grown.target }; }
        (self.hand[0].target, self.hand[1].target) = p;
        self.swell.target = if outside { if self.grab { 1.0 } else { smooth(far * 1.5, far * 0.7, d) * 0.7 } } else { smooth(44.0, 8.0, d) * 0.75 };
    }

    /// How far a rope stretches.
    fn limit(&self) -> f64 { if self.s.open { 84.0 } else { 36.0 } }
    /// They slide back without breaking.
    fn release(&mut self) { self.grab = false; for a in &mut self.arms { a.grown.target = 0.0; } }
    /// The last of them breaks.
    fn tear_all(&mut self) {
        (self.grab, self.spent, self.snapped) = (false, true, true);
        self.broke_at = (self.hand[0].target, self.hand[1].target);
        for i in 0..self.arms.len() { self.tear(i); }
        let (x, y) = (self.root[0].value, self.root[1].value);
        self.ring(x, y);
    }
    fn tear(&mut self, i: usize) {
        if self.arms[i].grown.value > 0.4 {
            let ((rx, ry), (ex, ey), (x, y)) = (self.ends(i).0, self.ends(i).1, (self.root[0].value, self.root[1].value));
            let a = &mut self.arms[i];
            let at = 0.48 + 0.14 * (a.at * 7.0).sin();
            a.mid = (rx + (ex - rx) * at - x, ry + (ey - ry) * at - y);
            a.root = (rx - x, ry - y);
            a.torn = 0.0;
            a.back.snap(1.0);
            (a.back.velocity, a.back.target) = (-9.0, 0.0);
        }
        self.arms[i].grown.snap(0.0);
    }
    /// Where a rope starts on the edge, and where it holds the pointer.
    fn ends(&self, i: usize) -> (P, P) {
        let (a, mut rx, mut ry) = (&self.arms[i], self.root[0].value, self.root[1].value);
        let spread = if self.s.open { 40.0 } else { 20.0 } * a.at;
        if self.flat { rx = between(rx + spread, (self.s.x0 + 9.0).min(rx), (self.s.x1 - 9.0).max(rx)); } else { ry += spread * 0.8; }
        let hold = if self.s.open { 4.0 } else { 2.0 }; // close enough to be one drop on the pointer
        ((rx, ry), (self.hand[0].value + a.round.cos() * hold, self.hand[1].value + a.round.sin() * hold))
    }

    // ------------------------------------------------------------ shape

    fn shape(&mut self) {
        let (mut under, mut over) = (std::mem::take(&mut self.under), std::mem::take(&mut self.over));
        under.clear(); over.clear();
        let (s, open, there) = (self.s, self.open.value.clamp(0.0, 1.0), self.there.value.clamp(0.0, 1.0));
        if there >= 0.02 {
            for (i, d) in self.drips.iter().enumerate() {
                let len = d.len.value.max(0.0) * there;
                if len < 0.6 { continue; }
                let (x, size) = (self.drip_x(i), (0.62 + 0.38 * open) * d.thick);
                let bead = (3.7 * size).min(0.8 + len * 0.22);
                let neck = bead.min((3.2 - len * 0.032).clamp(1.15, 3.0) * size);
                let (sway, root) = (d.sway.value * (len / 24.0).min(1.0), (8.5 * size).min(1.0 + len * 0.30));
                under.push(curve([x, s.low - root * (0.3 + 0.4 * (len / 26.0).min(1.0)), x, s.low + len * 0.3, x + sway * 0.3, s.low + len * 0.6, x + sway, s.low + len], &[root, neck * 1.25, neck, bead], 11.0 * size, 1.0, 1.0, 14));
            }
            for f in &self.falls { let tail = (f.v * 0.035).min(16.0); under.push(curve([f.x, f.y - tail, f.x, f.y - tail * 0.6, f.x, f.y - tail * 0.3, f.x, f.y], &[0.4, f.r * 0.6, f.r], 3.0, 1.0, 1.0, 7)); }
            for i in 0..4 {
                let (len, thick) = (self.creep[i].value, (0.62 + 0.38 * open) * there);
                if len < 2.0 { continue; }
                let (x, way, sag) = (if i < 2 { s.x0 } else { s.x1 }, if i < 2 { -1.0 } else { 1.0 }, (self.time * 0.7 + i as f64).sin() * 1.2);
                under.push(if i % 2 == 1 { curve([x - way * 5.0, 8.0 * thick, x + way * len * 0.3, 12.0 * thick, x + way * len * 0.6, 3.0 + sag, x + way * len, 8.0 + sag], &[9.0, 4.4, 2.4, 0.9], 12.0, 1.0, thick, 14) }
                    else { curve([x - way * 8.0, 0.0, x + way * len * 0.3, 3.5 + sag, x + way * len * 0.65, -0.5, x + way * len, 1.5], &[13.0, 6.0, 3.2, 0.8], 14.0, 1.0, thick, 14) });
            }
            self.ropes(&mut under, 0.55 + 0.45 * open);

            if let Some((mx, my, mr, mb)) = s.message {
                let (cx, k, gap, pull) = ((s.x0 + s.x1) / 2.0, s.hang.clamp(0.0, 1.0), my - s.low, (s.hang_speed * 1.6).clamp(-5.0, 16.0));
                if gap > 0.0 { under.push(curve([cx, s.low - 2.0, cx, s.low + gap * 0.3, cx, s.low + gap * 0.7, cx, my + 3.0], &[9.0 - 2.0 * k, 10.0 - 7.4 * k, 10.0 - 7.4 * k, 9.0 - k], 13.0, 1.0, 1.0, 14)); }
                for (at, len) in [(0.56, 13.0), (0.24, 5.0), (0.80, 4.0)] {
                    let (l, x) = ((len + pull * len / 13.0) * k, mx + (mr - mx) * at);
                    if l > 1.0 { under.push(curve([x, mb - 3.0, x, mb + l * 0.4, x, mb + l * 0.7, x, mb + l], &[(2.0 + l * 0.4).min(6.5), 2.0, 1.5, (1.0 + l * 0.15).min(2.7)], 9.0, 1.0, 1.0, 14)); }
                }
            }

            let (mut hold, left, bottom) = (0.0f64, self.cover.0, self.cover.3);
            for f in &self.fingers {
                let g = f.grown.value;
                hold = hold.max(g);
                if g < 0.02 { continue; }
                let p = std::array::from_fn(|i| f.path[i] + if i % 2 == 0 { left } else { bottom });
                over.push(curve(p, &f.radii, 9.0, g.min(1.12), (0.35 + g * 0.65).min(1.0) * (1.0 + 0.14 * self.beat), 18));
            }
            if hold > 0.02 {
                // the pool they come out of, and what runs along under the cover
                let (g, low) = (hold.min(1.0), s.low - 4.0);
                over.push(curve([s.x0 + 9.0, bottom - 14.0, s.x0 + 11.0, bottom + 8.0, left - 4.0, bottom + 22.0, left + 18.0, bottom + 33.0], &[0.5, 8.0, 13.0, 9.0], 10.0, 1.0, g, 14));
                over.push(curve([left, bottom + 32.0, left + 40.0, low - 6.0, left + 80.0, low - 4.0, left + 136.0, low + 1.0], &[11.0, 7.5, 5.0, 1.0], 10.0, 1.0, g, 14));
            }
        }
        (self.under, self.over) = (under, over);
    }

    fn ropes(&self, under: &mut Vec<Strand>, build: f64) {
        let (s, (hx, hy), (x, y)) = (self.s, (self.hand[0].value, self.hand[1].value), (self.root[0].value, self.root[1].value));
        for (i, a) in self.arms.iter().enumerate() {
            let g = a.grown.value.min(1.0);
            if g > 0.03 {
                let ((rx, ry), (ex, ey)) = self.ends(i);
                let worn = smooth(if a.breaks > 1.0 { 0.75 } else { a.breaks - 0.22 }, a.breaks.min(1.0), self.strain);
                let len = dist(ex - rx, ey - ry);
                let thin = (1.40 - 0.50 * len / (self.limit() + 20.0)).clamp(0.7, 1.3) * build;
                let bow = (self.time * 2.1 + a.at * 5.0).sin() * 2.2 + a.at * len * 0.10 + (self.time * 47.0 + a.at * 9.0).sin() * 1.5 * worn;
                // away from the edge first, then round to the pointer
                let sign = |v: f64| if v == 0.0 { 0.0 } else { v.signum() };
                let (nx, ny, bx, by) = if self.flat { (0.0, sign(ey - ry), bow, 0.0) } else { (sign(ex - rx), 0.0, 0.0, bow) };
                let mid = thin * (1.0 - 0.48 * worn);
                let mut rope = curve([rx, ry, rx + nx * len * 0.38 + bx, ry + ny * len * 0.38 + by, ex + (rx - ex) * 0.34, ey + (ry - ey) * 0.34, ex, ey],
                    &[6.6 * thin * (len / 44.0).clamp(0.55, 1.0), 3.3 * thin * (len / 44.0).clamp(0.7, 1.0), 2.1 * mid, 1.9 * mid, 2.7 * build], 14.0 * build, g, 1.0, 18);
                if len > 16.0 { swelling(&mut rope, 0.22 + 0.62 * ((self.time * 0.42 + a.round * 0.37 + 9.0) % 1.0), 1.25 * build); }
                under.push(rope);
            }
            if a.torn < 0.30 {
                // the half on the pointer draws together into a drop, and that is gone at once
                let left = 1.0 - a.torn / 0.30;
                let (pull, hx, hy, fat) = (left.powi(3), hx + a.round.cos() * 3.0 * left, hy + a.round.sin() * 3.0 * left, left.sqrt());
                let (wx, wy) = ((x + a.mid.0 - hx) * pull, (y + a.mid.1 - hy) * pull);
                let cap = (30.0 / dist(wx, wy).max(1.0)).min(1.0);
                let (wx, wy) = (wx * cap, wy * cap);
                under.push(curve([hx + wx, hy + wy, hx + wx * 0.6, hy + wy * 0.6, hx + wx * 0.3, hy + wy * 0.3, hx, hy], &[0.2, 0.9 * fat, 1.6 * fat, 2.6 * fat], 6.0, 1.0, 1.0, 10));
            }
            let back = a.back.value;
            if a.torn < 9.0 && back > 0.02 {
                // and the one that springs back
                let inset = ((s.x1 - s.x0) / 2.0).min(14.0);
                let (rx, ry) = (between(x + a.root.0, s.x0 + inset, s.x1 - inset), (y + a.root.1).min(s.low));
                let (tx, ty, curl, size) = (rx + (a.mid.0 - a.root.0) * back, ry + (a.mid.1 - a.root.1) * back, (1.0 - back) * a.at * 9.0, build * (back * 2.2).min(1.0));
                under.push(curve([rx, ry, rx + (tx - rx) * 0.4, ry + (ty - ry) * 0.4, tx - (tx - rx) * 0.25 + curl, ty - (ty - ry) * 0.25, tx, ty], &[4.6 * size, 2.0 * size, 1.5 * size, 2.6 * size], 10.0 * size + 0.5, 1.0, 1.0, 10));
            }
        }
    }

    // ------------------------------------------------------------ light

    /// Slow currents: where the surface is thicker, where it is wetter, and how the light on it wanders.
    fn current(&self, x: f64, y: f64) -> Flow {
        // as it was measured, from the left of a window 880 wide
        let (x, t) = (x + 440.0, self.time);
        let (a, b, c) = ((x * 0.041 + t * 0.55 + 1.3 * (y * 0.027 - t * 0.21).sin()).sin(), (x * 0.019 - t * 0.37 + y * 0.045 + 2.0).sin(), ((x + y) * 0.083 + t * 0.8).sin());
        Flow([(0.5 + 0.5 * a * b) * (1.0 + 3.4 * self.stir + 1.9 * self.beat), (0.46 + 0.34 * b + 0.26 * a * c).clamp(0.05, 1.0), 0.10 * b + 0.05 * c, 0.09 * a - 0.04 * c, 1.0 + 0.28 * a].map(|v| v as f32))
    }

    /// Draws this moment. `at`: where the island's upper middle lies in the picture, in points. `dusk`: how dark the page is.
    /// What was drawn last has to be empty again. Returns what there is to see now.
    pub fn draw(&mut self, px: &mut [u32], w: usize, scale: f64, at: P, dusk: f64) -> Option<RECT> {
        self.shape();
        let there = self.there.value.clamp(0.0, 1.0) as f32;
        if there <= 0.02 { return None; }
        let this = &*self;
        let bands: Vec<_> = px.chunks_mut(w * TILE).enumerate().map(|b| std::sync::Mutex::new(Some(b))).collect();
        let next = AtomicUsize::new(0);
        let work = || {
            let (mut desk, mut seen) = (Desk::new(), None);
            while let Some(b) = bands.get(next.fetch_add(1, Relaxed)) {
                let Some((row, band)) = b.lock().unwrap().take() else { continue };
                for col in 0..w.div_ceil(TILE) { this.square(&mut desk, band, w, col, row, scale as f32, (at.0 as f32, at.1 as f32), there, &mut seen); }
                if dusk > 0.0 { this.darken(band, w, row, scale, at, dusk, &mut seen); }
            }
            seen
        };
        // one more hand for a large picture
        let hands = if px_count(w, bands.len()) > 300_000 { 2 } else { 1 };
        std::thread::scope(|s| { let others: Vec<_> = (1..hands).map(|_| s.spawn(work)).collect(); let mine = work(); others.into_iter().fold(mine, |a, o| both(a, o.join().unwrap_or(None))) })
    }

    /// The page goes darker as the ropes give way: this is how you see that it is about to close. It lies under the ink.
    fn darken(&self, band: &mut [u32], w: usize, row: usize, scale: f64, at: P, dusk: f64, seen: &mut Option<RECT>) {
        let s = &self.s;
        let (x0, x1) = (((s.x0 + at.0) * scale).round().max(0.0) as usize, (((s.x1 + at.0) * scale).round() as usize).min(w));
        for (j, line) in band.chunks_exact_mut(w).enumerate() {
            let y = ((row * TILE + j) as f64 + 0.5) / scale - at.1;
            if y < 0.0 || y > s.low { continue; }
            let (up, r) = (if s.floats { 0.0 } else { -4000.0 }, s.round.min((s.x1 - s.x0) / 2.0));
            for (x, p) in line[x0..x1].iter_mut().enumerate() {
                let inside = boxed((((x0 + x) as f64 + 0.5) / scale - at.0) as f32, y as f32, (s.x0 as f32, up as f32, s.x1 as f32, s.low as f32), r as f32);
                let (a, all) = ((*p >> 24) as f64, dusk * (inside as f64 * scale + 0.5).clamp(0.0, 1.0));
                *p = *p & 0xFF_FFFF | ((a + (255.0 - a) * all + 0.5) as u32) << 24;
            }
            *seen = both(*seen, Some(RECT { left: x0 as i32, top: (row * TILE + j) as i32, right: x1 as i32, bottom: (row * TILE + j + 1) as i32 }));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn square(&self, desk: &mut Desk, band: &mut [u32], w: usize, col: usize, row: usize, scale: f32, at: (f32, f32), there: f32, seen: &mut Option<RECT>) {
        let s = &self.s;
        let st = 1.0 / scale;
        let (step, high) = (TILE as f32 * st, band.len() / w);
        let (around, bx, by) = (step * 0.75, col as f32 * step - at.0, row as f32 * step - at.1);
        let (x0, x1, up, lo) = (s.x0 as f32, s.x1 as f32, if s.floats { 0.0 } else { -4000.0 }, s.low as f32);
        let (body, rad, open) = ((x0, up, x1, lo), (s.round as f32).min((x1 - x0).min(lo - up) / 2.0), self.open.value.clamp(0.0, 1.0) as f32);
        let round = 9.0 + 3.5 * open;
        let hung = s.message.map(|m| ((m.0 as f32, m.1 as f32, m.2 as f32, m.3 as f32), ((m.3 - m.1) as f32 / 2.0).min(30.0)));

        let mut mid = boxed(bx + step / 2.0, by + step / 2.0, body, rad);
        if let Some((m, r)) = hung { mid = mid.max(boxed(bx + step / 2.0, by + step / 2.0, m, r)); }
        pick(&self.under, &mut desk.under, bx, by, step);
        pick(&self.over, &mut desk.over, bx, by, step);
        let (edge, over) = (mid < 17.0 + around * 0.9 && (mid > -8.0 - around || !desk.under.is_empty()), !desk.over.is_empty());
        if !edge && !over { return; }

        let c = |x: f32, y: f32| self.current(x as f64, y as f64);
        let (c00, c10, c01, c11) = (c(bx, by), c(bx + step, by), c(bx, by + step), c(bx + step, by + step));
        let swell = self.swell.value.max(0.0) as f32 * (2.6 + 3.2 * open) * there;
        let (hx, hy, wide) = (self.root[0].value as f32, self.root[1].value as f32, 22.0 + 22.0 * open);
        let Desk { own, a, fa, b, fb, under: du, over: dv } = desk;
        let xs: Row = std::array::from_fn(|i| bx + (i as f32 - 0.5) * st);
        let us: Row = std::array::from_fn(|i| (i as f32 - 0.5) / TILE as f32);
        // whole rows at a time, so that the processor can work on several points at once
        for j in 0..WIDE {
            let (v, y) = ((j as f32 - 0.5) / TILE as f32, by + (j as f32 - 0.5) * st);
            let row = |all: &mut [f32]| -> *mut Row { all[j * WIDE..][..WIDE].as_mut_ptr() as *mut Row };
            // five tables, each with its own memory
            let (own, a, fa, b, fb) = unsafe { (&mut *row(own), &mut *row(a), &mut *row(fa), &mut *row(b), &mut *row(fb)) };
            for i in 0..WIDE { own[i] = boxed(xs[i], y, body, rad); }
            if edge {
                // only what shapes the surface is needed for every point; the rest waits until there is light to work out
                let along = |p: &Flow, q: &Flow, k: usize| p.0[k] + (q.0[k] - p.0[k]) * v;
                let (sl, sr, rl, rr) = (along(&c00, &c01, 0), along(&c10, &c11, 0), along(&c00, &c01, 4), along(&c10, &c11, 4));
                let (mut d, mut ro): (Row, Row) = (*own, std::array::from_fn(|i| round * (rl + (rr - rl) * us[i])));
                if let Some((m, r)) = hung { for i in 0..WIDE { let m = boxed(xs[i], y, m, r); own[i] = larger(d[i], m); melt(&mut d[i], &mut ro[i], m, 10.0 * (rl + (rr - rl) * us[i]), 8.0); } }
                for i in 0..WIDE { d[i] += (sl + (sr - sl) * us[i]) * there; }
                if swell > 0.05 { let sy = (y - hy) / wide; for i in 0..WIDE { let sx = (xs[i] - hx) / wide; let k = larger(1.0 - sx * sx - sy * sy, 0.0); d[i] += swell * k * k; } }
                for w in &self.waves {
                    let (wy, age) = (y - w.y as f32, w.age as f32);
                    let fades = (-age * 2.2).exp();
                    for i in 0..WIDE {
                        let wx = xs[i] - w.x as f32;
                        let away = (wx * wx + wy * wy).sqrt() - age * 430.0;
                        if away.abs() < 46.0 { let bell = 1.0 - away * away / 2116.0; d[i] += (away * 0.14).sin() * bell * bell * 3.4 * fades; }
                    }
                }
                let flat = ro;
                for p in du.iter() { melt_in(&mut d, &mut ro, &self.under[p.0], p, &xs, y); }
                // inside the island the surface keeps its own roundness, whatever grows out of it there
                for i in 0..WIDE { a[i] = d[i]; fa[i] = ro[i] + (larger(flat[i], ro[i]) - ro[i]) * soft(-5.0, 3.0, own[i]); }
            }
            if over {
                let (mut d, mut ro): (Row, Row) = ([-1e3; WIDE], [4.0; WIDE]);
                for p in dv.iter() { melt_in(&mut d, &mut ro, &self.over[p.0], p, &xs, y); }
                (*b, *fb) = (d, ro);
            }
        }

        let levels = levels();
        let level = |v: f32| levels[(v.clamp(0.0, 1.0) * 2048.0) as usize] as f32;
        let (mut left, mut right, mut top, mut low) = (i32::MAX, -1, i32::MAX, -1);
        for j in 1..=TILE.min(high) {
            let v = (j as f32 - 0.5) / TILE as f32;
            let (fl, fr) = (c00.to(&c01, v), c10.to(&c11, v));
            for i in 1..=TILE {
                let x = col * TILE + i - 1;
                if x >= w { break; }
                let n = j * WIDE + i;
                let (mut c, mut alpha) = ([0.0f32; 3], 0.0f32);
                let flow = || fl.to(&fr, (i as f32 - 0.5) / TILE as f32);
                if edge && a[n] > -6.0 {
                    let cover = (a[n] * scale + 0.5).clamp(0.0, 1.0);
                    // solid at the edge, only light further in: what is written there stays as it is
                    alpha = (cover * (1.0 - soft(3.0, 9.0, own[n]))).max(if own[n] > -1.0 { 0.0 } else { soft(-6.0, 0.0, a[n]) * 0.16 });
                    if cover > 0.0 && a[n] < fa[n] { c = light(a[n], fa[n], scale, (a[n + 1] - a[n - 1]) / (2.0 * st), (a[n + WIDE] - a[n - WIDE]) / (2.0 * st), &flow()).map(|v| level(v) * cover); }
                }
                if over && b[n] > -9.0 {
                    let cover = (b[n] * scale + 0.5).clamp(0.0, 1.0);
                    let shade = cover.max(soft(-9.0, 0.0, b[n]) * 0.42) * (own[n] + 1.0).clamp(0.0, 1.0); // never beyond the island
                    let cover = cover.min(shade);
                    c = c.map(|v| v * (1.0 - shade));
                    alpha = alpha * (1.0 - shade) + shade;
                    if cover > 0.0 { let l = light(b[n], fb[n], scale, (b[n + 1] - b[n - 1]) / (2.0 * st), (b[n + WIDE] - b[n - WIDE]) / (2.0 * st), &flow()); for k in 0..3 { c[k] += level(l[k]) * cover; } }
                }
                let c = c.map(|v| (v * there + 0.5) as u32);
                let all = ((alpha * there * 255.0 + 0.5) as u32).max(c[0]).max(c[1]).max(c[2]).min(255);
                if all == 0 { continue; }
                band[(j - 1) * w + x] = all << 24 | c[0] << 16 | c[1] << 8 | c[2];
                let (x, y) = (x as i32, (row * TILE + j - 1) as i32);
                (left, right, top, low) = (left.min(x), right.max(x), top.min(y), low.max(y));
            }
        }
        if right >= 0 { *seen = both(*seen, Some(RECT { left, top, right: right + 1, bottom: low + 1 })); }
    }
}

const TILE: usize = 16;
const WIDE: usize = TILE + 2;
fn px_count(w: usize, bands: usize) -> usize { w * bands * TILE }

fn both(a: Option<RECT>, b: Option<RECT>) -> Option<RECT> {
    match (a, b) { (Some(a), Some(b)) => Some(RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }), (a, b) => a.or(b) }
}

fn levels() -> &'static [u8; 2049] {
    static L: std::sync::OnceLock<[u8; 2049]> = std::sync::OnceLock::new();
    L.get_or_init(|| std::array::from_fn(|i| (255.0 * (i as f64 / 2048.0).powf(1.0 / 2.2)).round() as u8))
}

/// A curve of four points, and how thick it is along the way. `until`: how much of it there is.
fn curve(p: [f64; 8], radii: &[f64], blend: f64, until: f64, size: f64, n: usize) -> Strand {
    let mut s = Strand { n, x: [0.0; MOST], y: [0.0; MOST], r: [0.0; MOST], short: [0.0; MOST], blend: blend as f32, left: f32::MAX, top: f32::MAX, right: f32::MIN, low: f32::MIN };
    for i in 0..n {
        let v = i as f64 / (n - 1) as f64;
        let (u, o) = (v * until, 1.0 - v * until);
        let (a, b, c, d) = (o * o * o, 3.0 * o * o * u, 3.0 * o * u * u, u * u * u);
        let w = v * (radii.len() - 1) as f64;
        let k = (w as usize).min(radii.len() - 2);
        let w = w - k as f64;
        let (x, y, r) = ((a * p[0] + b * p[2] + c * p[4] + d * p[6]) as f32, (a * p[1] + b * p[3] + c * p[5] + d * p[7]) as f32, ((radii[k] + (radii[k + 1] - radii[k]) * w * w * (3.0 - 2.0 * w)) * size) as f32);
        (s.x[i], s.y[i], s.r[i]) = (x, y, r);
        (s.left, s.right, s.top, s.low) = (s.left.min(x - r), s.right.max(x + r), s.top.min(y - r), s.low.max(y + r));
        if i > 0 { let (vx, vy) = (x - s.x[i - 1], y - s.y[i - 1]); s.short[i - 1] = 1.0 / (vx * vx + vy * vy).max(1e-5); }
    }
    s
}

/// A drop that runs along a strand.
fn swelling(s: &mut Strand, at: f64, much: f64) {
    for i in 0..s.n {
        let off = (i as f64 / (s.n - 1) as f64 - at) / 0.085;
        let ends = ((at - 0.2).min(0.86 - at) * 9.0).min(1.0);
        s.r[i] += (much * ends.max(0.0) * (-off * off).exp()) as f32;
    }
    let much = much as f32;
    s.left -= much; s.right += much; s.top -= much; s.low += much;
}

type Row = [f32; WIDE];
// one step for the processor each, unlike those that look for what is not a number
#[inline(always)]
fn larger(a: f32, b: f32) -> f32 { if a > b { a } else { b } }
#[inline(always)]
fn smaller(a: f32, b: f32) -> f32 { if a < b { a } else { b } }

#[inline(always)]
fn soft(a: f32, b: f32, x: f32) -> f32 { let t = smaller(larger((x - a) / (b - a), 0.0), 1.0); t * t * (3.0 - 2.0 * t) }

/// How deep inside a box with round corners a point is.
#[inline(always)]
fn boxed(x: f32, y: f32, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32) -> f32 {
    let (dx, dy) = (larger(x0 + r - x, x - (x1 - r)), larger(y0 + r - y, y - (y1 - r)));
    let (ox, oy) = (larger(dx, 0.0), larger(dy, 0.0));
    r - (ox * ox + oy * oy).sqrt() - smaller(larger(dx, dy), 0.0)
}

/// Two surfaces melt together where they meet. The second number is how round the surface is there.
#[inline(always)]
fn melt(a: &mut f32, fa: &mut f32, b: f32, fb: f32, k: f32) {
    let (w, h) = (smaller(larger(0.5 + 0.5 * (b - *a) / k, 0.0), 1.0), larger(k - (*a - b).abs(), 0.0) / k);
    let more = h * h * k * 0.25;
    *a = larger(*a, b) + more;
    *fa += (fb - *fa) * w + more; // what grows deeper gets rounder too, or the middle of it would be flat
}

/// Which strand, and the part of it that matters for one square.
struct Piece(usize, usize, usize);

/// Melts a strand into a row of points. It flows widely where it leaves the edge and stays a rope of its own further out.
fn melt_in(a: &mut Row, fa: &mut Row, s: &Strand, p: &Piece, xs: &Row, y: f32) {
    let (mut best, mut round, mut along): (Row, Row, Row) = ([-1e3; WIDE], [4.0; WIDE], [0.0; WIDE]);
    for k in p.1..p.2.min(MOST - 1) {
        let (x0, y0, r0, short) = (s.x[k], y - s.y[k], s.r[k], s.short[k]);
        let (vx, vy, more) = (s.x[k + 1] - x0, s.y[k + 1] - s.y[k], s.r[k + 1] - r0);
        for i in 0..WIDE {
            let px = xs[i] - x0;
            let u = smaller(larger((px * vx + y0 * vy) * short, 0.0), 1.0);
            let (ex, ey, r) = (px - u * vx, y0 - u * vy, r0 + more * u);
            let d = r - (ex * ex + ey * ey).sqrt();
            let better = d > best[i];
            best[i] = if better { d } else { best[i] };
            round[i] = if better { r } else { round[i] };
            along[i] = if better { k as f32 + u } else { along[i] };
        }
    }
    let part = 1.5 / (s.n - 1) as f32;
    for i in 0..WIDE {
        let (mut d, mut ro) = (a[i], fa[i]);
        melt(&mut d, &mut ro, best[i], larger(round[i], 0.6), s.blend * (1.0 - 0.72 * smaller(along[i] * part, 1.0)));
        let far = a[i] - best[i] > s.blend; // too far away to matter
        a[i] = if far { a[i] } else { d };
        fa[i] = if far { fa[i] } else { ro };
    }
}

fn pick(all: &[Strand], into: &mut Vec<Piece>, x: f32, y: f32, step: f32) {
    into.clear();
    for (k, s) in all.iter().enumerate() {
        let far = s.blend.max(4.0) + 1.0;
        if s.left - far > x + step || s.right + far < x || s.top - far > y + step || s.low + far < y { continue; }
        let (mut from, mut to) = (usize::MAX, 0);
        for i in 0..s.n - 1 {
            let r = s.r[i].max(s.r[i + 1]) + far;
            if s.x[i].min(s.x[i + 1]) - r > x + step || s.x[i].max(s.x[i + 1]) + r < x || s.y[i].min(s.y[i + 1]) - r > y + step || s.y[i].max(s.y[i + 1]) + r < y { continue; }
            from = from.min(i);
            to = i + 1;
        }
        if to > 0 { into.push(Piece(k, from, to)); }
    }
}

/// How thick the surface is, how wet, which way the light wanders, and how round it is.
struct Flow([f32; 5]);
impl Flow { #[inline(always)] fn to(&self, o: &Flow, t: f32) -> Flow { Flow(std::array::from_fn(|i| self.0[i] + (o.0[i] - self.0[i]) * t)) } }

/// The light on one point, by how far the surface leans there and which way: a long soft window above, a narrow one on the left, a
/// little coming back from below and the right, and a cold edge that keeps the outline visible in front of something dark. It is wet
/// in some places and only smooth in others, so the shine breaks off and begins again.
fn light(depth: f32, round: f32, scale: f32, gx: f32, gy: f32, f: &Flow) -> [f32; 3] {
    // on something thin the steep part is narrower than a point of the screen, and light on it would break into dashes
    let e = (depth / round).max((0.8 / (round * scale)).clamp(0.02, 0.45)).min(1.0);
    if e >= 1.0 { return [0.0; 3]; }
    // where two ropes meet the surface has no clear lean, and light there would be only specks
    let clear = soft(0.30, 0.85, gx * gx + gy * gy);
    if clear <= 0.0 { return [0.0; 3]; }
    let (slope, fade, wet) = ((1.0 - e) / (e * (2.0 - e)).sqrt(), ((1.0 - e) * 3.0).min(1.0), f.0[1]);
    let (nx, ny) = (-gx * slope + f.0[2] * fade, -gy * slope + f.0[3] * fade);
    let q = 1.0 / (nx * nx + ny * ny + 1.0).sqrt();
    let (nx, ny) = (nx * q, ny * q);
    let lean = (nx * nx + ny * ny).sqrt();
    let to = 1.0 / lean.max(1e-4);
    let (dx, dy) = (nx * to, ny * to);
    let (above, left, right, below) = (soft(0.15, 0.85, -dy), soft(0.40, 0.95, -dx), soft(0.45, 0.95, dx), soft(0.25, 0.90, dy));
    let shine = 0.10 + 1.05 * wet * wet;
    let (line, thin, edge) = (soft(0.40, 0.58, lean) * soft(0.86, 0.70, lean), soft(0.46, 0.56, lean) * soft(0.74, 0.62, lean), soft(0.86, 0.93, lean) * soft(1.0, 0.95, lean));
    // something thin takes its light from one side only; lit all round, it would look drawn with a pen
    let body = soft(2.2, 7.5, round);
    let (below, right) = (below * (0.25 + 0.75 * body), right * (0.15 + 0.85 * body));
    let white = (line * above * shine * 0.85 + line * left * (0.07 + 0.62 * wet * wet) + thin * below * shine * 0.50 + thin * right * (0.06 + 0.20 * wet) + edge * (above * 0.10 + left * 0.06) * wet) * clear;
    let m = lean * lean;
    let (sheen, rim) = (m * (0.006 + 0.016 * wet) * (1.0 - 0.4 * below), m * m * m * m * (0.026 + 0.019 * body));
    [white * 0.90 + sheen * 0.62 + rim * 0.50, white * 0.94 + sheen * 0.74 + rim * 0.62, white + sheen + rim]
}

struct Desk { own: Vec<f32>, a: Vec<f32>, fa: Vec<f32>, b: Vec<f32>, fb: Vec<f32>, under: Vec<Piece>, over: Vec<Piece> }
impl Desk { fn new() -> Self { let v = || vec![0.0; WIDE * WIDE]; Self { own: v(), a: v(), fa: v(), b: v(), fb: v(), under: vec![], over: vec![] } } }

// ---------------------------------------------------------------- on the island

/// The ink as the island wears it.
#[derive(Default)]
pub struct Worn {
    ink: Option<std::boxed::Box<Ink>>, pub air: Option<Air>,
    /// Since the last picture, until when it stays awake, when the pointer last moved, and until when it stays dark after the ropes broke.
    due: f64, clock: f64, until: f64, moved: f64, bye: f64,
    pointer: P, looked: P, dusk: f64, calm: bool, lies: [f64; 7], seen: Option<(Front, Tab, bool, bool, i64)>,
    /// For the tests: how many pictures there were, and how long they took.
    pub drawn: usize, pub spent: f64,
}

impl Worn {
    /// The ropes have hold of the pointer: the island stays open until they break or slide back.
    pub fn holds(&self) -> bool { self.ink.as_ref().is_some_and(|i| i.holding()) }
    pub fn touch(&mut self, at: P) { if let Some(i) = &mut self.ink { i.touch(at); self.until = self.until.max(self.clock + 2.0); self.calm = false; } }
    /// Back above the island.
    pub fn raise(&self) -> Option<windows::Win32::Foundation::HWND> {
        let a = self.air.as_ref()?;
        unsafe { let _ = SetWindowPos(a.window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        Some(a.window)
    }
}

impl Island {
    /// One step of the ink. Returns when the next is due.
    pub fn live_ink(&mut self, dt: f64) -> Result<Option<Duration>> {
        if self.gone { self.ink.air = None; self.ink.calm = false; return Ok(Some(Duration::from_secs(1))); }
        let (front, motion) = (self.page.front(), self.page.set.get(Item::Motion));
        let (still, line, floats, open) = (self.still || motion == 2, self.page.is_line(), self.page.floats(), !matches!(front, Front::Closed) && !self.page.hung() && (front != Front::Brief || self.height.target > 50.0));
        let (w, h, r) = (self.width.value.max(0.0), self.height.value.max(0.0), self.round.value.max(1.0));
        let pointer = self.ink_pointer();
        let k = &mut self.ink;
        k.clock += dt;
        let now = k.clock;
        let state = Some((front, self.page.tab, line, floats, motion));
        if k.ink.is_none() { k.ink = Some(Default::default()); k.seen = None; }
        if k.seen != state { k.seen = state; k.until = k.until.max(now + if open { 9.0 } else { 1.2 }); k.calm = false; }

        let [hang, _, high] = &self.hang;
        let shape = ![&self.width, &self.height, &self.top, hang, high].iter().all(|s| s.settled());
        let far = if open { 150.0 } else { 62.0 };
        let near = |p: P| p.0.abs() < w / 2.0 + far && p.1 < h + far;
        let mut at = pointer.filter(|_| !still);
        if let Some(p) = at {
            let close = near(p) && self.ghost.whole();
            // while everything rests, only this looks whether the pointer comes near
            if close && dist(p.0 - k.looked.0, p.1 - k.looked.1) > 0.8 { k.moved = now; k.until = k.until.max(now + if open { 9.0 } else { 1.2 }); k.calm = false; }
            (k.looked, k.pointer) = (p, p);
            if !close { at = None; }
        }
        let (rest, busy) = (now > k.until, now - k.moved < 1.2);
        k.due += dt;
        let wait = if busy { 0.012 } else { 0.028 };
        // it must never be behind the island's own outline
        if !shape && !k.calm && k.due < wait - 0.001 { return Ok(Some(Duration::from_secs_f64(wait - k.due))); }
        let (scale, veil) = (self.canvas.scale, self.canvas.veil);
        let lies = [w, h, r, self.top.value, hang.value, high.value, scale + veil as f64 * 10.0];
        if k.calm && rest && lies == k.lies && k.air.is_some() { k.due = 0.0; return Ok(Some(Duration::from_millis(100))); }
        let step = k.due.min(0.05);
        k.due = 0.0;

        let cover = (self.open && front == Front::Page && self.page.tab == Tab::Home && self.page.has_bars()).then(|| { let x = -self.page.size().0 / 2.0 + COVER.x; (x, COVER.y, x + COVER.w, COVER.y + COVER.h) });
        let message = (hang.value > 0.01).then(|| {
            let t = hang.value.clamp(0.0, 1.0);
            let (mw, mh) = (40.0 + (crate::messages::POP - 40.0) * t, 14.0 + (high.value - 14.0) * t);
            let y = h - mh + (crate::draw::THREAD + mh) * hang.value;
            (-mw / 2.0, y, mw / 2.0, y + mh)
        });
        let loud = if open && self.page.song.playing && self.sound.is_some() { ((self.bars[0] + self.bars[1]) / 2.0).clamp(0.0, 1.0) } else { 0.0 };
        let s = Scene { x0: -w / 2.0, x1: w / 2.0, low: h, round: r, floats, open, line, alive: !rest, still, message, cover, hang: hang.value, hang_speed: hang.velocity, pointer: at, beat: loud, patience: 1.1 + self.page.set.get(Item::Closes) as f64 * 0.004 };

        let began = Instant::now();
        let ink = k.ink.as_mut().unwrap();
        let moving = ink.step(step, s);
        if std::mem::take(&mut ink.snapped) && self.closes.is_some() {
            // that was the goodbye: it closes at once
            k.bye = now + 0.4;
            self.closes = Some(Instant::now());
        }
        let strain = if ink.holding() { ink.strain() } else if now < k.bye && !self.inside { 1.0 } else { 0.0 };
        let v = ((strain - 0.58) / 0.42).clamp(0.0, 1.0);
        let want = 0.66 * v * v * (3.0 - 2.0 * v);
        k.dusk += (want - k.dusk) * 0.35;
        if (k.dusk - want).abs() < 0.01 { k.dusk = want; }

        // how far the ropes, the drips and the tendrils may go
        let (ww, hh) = (w.max(self.width.target), h.max(self.height.target));
        let down = if hang.value > 0.0 || hang.target > 0.0 { crate::draw::THREAD * 1.4 + high.value.max(high.target) + 20.0 } else { 0.0 };
        let (beside, below) = if open || w > 400.0 { (116.0, 150.0) } else { (64.0, 64.0) };
        let (room, up) = (Room(ww + 2.0 * beside, hh + down + below), self.canvas.up);
        if k.air.as_ref().is_none_or(|a| a.canvas.scale != scale || a.canvas.up != up || !a.canvas.room.holds(room) || !shape && !open && a.canvas.room != room) {
            k.air = None;
            k.air = Some(Air::new(scale, room, up, self.page.set.on(Item::Capture))?);
        }
        let a = k.air.as_mut().unwrap();
        a.canvas.veil = veil;
        let (wide, high) = (a.canvas.size.cx as usize, a.canvas.size.cy);
        let middle = a.canvas.wide / 2.0;
        let px = a.canvas.picture_mut();
        if let Some(r) = a.dirty { for y in r.top..r.bottom { px[y as usize * wide + r.left as usize..y as usize * wide + r.right as usize].fill(0); } }
        let now_there = k.ink.as_mut().unwrap().draw(px, wide, scale, (middle, up), k.dusk);
        let part = both(a.dirty, now_there).map(|r| RECT { bottom: r.bottom.min(high), ..r });
        let new = std::mem::replace(&mut a.rests, 1.0) == 0.0;
        a.dirty = now_there;
        k.spent += began.elapsed().as_secs_f64();
        k.drawn += 1;
        k.calm = rest && !moving && k.dusk == 0.0;
        k.lies = lies;
        let calm = k.calm;
        let place = self.place_of(&self.ink.air.as_ref().unwrap().canvas);
        let a = self.ink.air.as_ref().unwrap();
        a.canvas.show(a.window, place, if new { None } else { part })?;
        if new { a.appear(); }
        Ok(Some(if calm { Duration::from_millis(100) } else { Duration::from_secs_f64(wait) }))
    }

    /// The pointer, in points from the island's upper middle.
    fn ink_pointer(&self) -> Option<P> {
        if self.aside.is_some() && !self.ghost.pretend { return None; }
        let (p, _) = self.pointer()?;
        let (at, c) = (self.at(), &self.canvas);
        Some(((p.x - at.x) as f64 / c.scale - c.wide / 2.0, (p.y - at.y) as f64 / c.scale - c.up))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn page() -> Scene { Scene { x0: -320.0, x1: 320.0, low: 228.0, round: 30.0, open: true, alive: true, patience: 2.4, cover: Some((-298.0, 77.0, -194.0, 181.0)), ..Default::default() } }
    fn run(i: &mut Ink, s: Scene, secs: f64) -> bool { let mut m = true; for _ in 0..(secs * 60.0) as usize { m = i.step(1.0 / 60.0, s); } m }
    fn picture(i: &mut Ink) -> (Vec<u32>, Option<RECT>) { let mut px = vec![0; 1090 * 480]; let r = i.draw(&mut px, 1090, 1.25, (436.0, 0.0), 0.0); (px, r) }

    #[test]
    fn it_comes_to_rest() {
        let mut i = Ink::default();
        assert!(run(&mut i, page(), 3.0), "it lives while the island is open");
        assert!(!run(&mut i, Scene { alive: false, ..page() }, 8.0));
        let a = picture(&mut i).0;
        i.step(1.0 / 60.0, Scene { alive: false, ..page() });
        assert!(a == picture(&mut i).0);
    }

    #[test]
    fn still_means_still() {
        let mut i = Ink::default();
        let s = Scene { still: true, pointer: Some((0.0, 250.0)), ..page() };
        assert!(!i.step(0.016, s) && !i.step(0.016, s) && !i.holding());
        assert!(picture(&mut i).1.is_some());
    }

    #[test]
    fn the_ropes_take_hold_and_break() {
        let mut i = Ink::default();
        run(&mut i, page(), 1.0);
        let at = |y: f64| Scene { pointer: Some((0.0, y)), ..page() };
        run(&mut i, at(220.0), 0.2);
        run(&mut i, at(250.0), 0.3);
        assert!(i.holding() && !i.snapped);
        run(&mut i, at(215.0), 0.2);
        assert!(!i.holding() && !i.snapped, "back on the island they only slide back");
        run(&mut i, at(250.0), 0.3);
        run(&mut i, at(330.0), 0.1);
        assert!(!i.holding() && i.snapped);
        // and they tire of a pointer that only rests there
        let mut i = Ink::default();
        run(&mut i, at(250.0), 1.0);
        assert!(i.holding());
        run(&mut i, at(250.0), 2.5);
        assert!(i.snapped);
    }

    #[test]
    fn how_long_a_picture_takes() {
        let mut i = Ink::default();
        run(&mut i, page(), 2.0);
        let (mut px, t) = (vec![0; 1090 * 480], Instant::now());
        for _ in 0..60 { i.step(0.016, page()); i.draw(&mut px, 1090, 1.25, (436.0, 0.0), 0.0); px.fill(0); }
        println!("{:.2} ms a picture", t.elapsed().as_secs_f64() * 1000.0 / 60.0);
    }

    #[test]
    fn what_is_written_stays_free() {
        let mut i = Ink::default();
        run(&mut i, page(), 2.0);
        let (px, r) = picture(&mut i);
        let r = r.unwrap();
        assert!(r.bottom > 285 && r.left < 145);
        let at = |x: f64, y: f64| px[((y * 1.25) as usize) * 1090 + ((x + 436.0) * 1.25) as usize];
        assert_eq!(at(0.0, 110.0), 0);
        assert_eq!(at(200.0, 60.0), 0);
        assert_eq!(at(0.0, 226.0) >> 24, 255);
        assert!(px.iter().all(|p| (p >> 16 & 255).max(p >> 8 & 255).max(p & 255) <= p >> 24), "no light stronger than the ink it lies on");
    }
}
