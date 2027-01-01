//! The looks that live: a tube that flickers on, lines drawn again and again, sparks and pencil strokes along the edge, and bats.
//! Between those moments nothing moves and nothing is drawn. What flies around the island has a window of its own, which is only
//! there while something flies.

use crate::air::Air;
use crate::cloth::Chance;
use crate::colour::Rgb;
use crate::draw::{join, Room};
use crate::dress::{outline, Form, Outline};
use crate::messages::Brief;
use crate::page::Front;
use crate::settings::Item;
use crate::skin::{rgb, Skin};
use crate::Island;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The tube's light at rest, and how long switching on takes.
pub const REST: f64 = 0.86;
const LIGHTS: f64 = 1.05;
/// Seconds between two drawings by hand, and how long it lives after something happened.
const DRAWS: f64 = 0.25;
const LIVES: f64 = 1.4;
/// How often what flies is drawn.
const FRAME: f64 = 1.0 / 32.0;
/// The window of what flies goes this long after the last of it.
const KEPT: f64 = 6.0;
/// The blade takes so long.
const THROWN: f64 = 0.55;

pub const BAT: &str = "M -2.4,0 L -1.2,0 L -1.2,3.4 L -2.4,3.4 Z M 1.2,0 L 2.4,0 L 2.4,3.4 L 1.2,3.4 Z M 0,3 C 4,3 7,4.5 7.5,8 L 8.8,5.4 L 8.3,9.6 C 8.1,14 5.6,19 2.6,21.2 L 0,21.8 L -2.6,21.2 C -5.6,19 -8.1,14 -8.3,9.6 L -8.8,5.4 L -7.5,8 C -7,4.5 -4,3 0,3 Z M 0,20.4 C 2.7,20.4 3.5,22.4 3.1,23.9 L 3.8,27.4 L 1.7,25.6 C 0.8,26 -0.8,26 -1.7,25.6 L -3.8,27.4 L -3.1,23.9 C -3.5,22.4 -2.7,20.4 0,20.4 Z M 0,5.2 C 2.2,10 2.2,15.5 0.4,20 C 1.4,15.5 1.4,10 0,5.2 Z";
const BLADE: &str = "M -26,-9 C -19,-7 -10,-7 -4,-3 L -3,-10 L -0.8,-5 L 0.8,-5 L 3,-10 L 4,-3 C 10,-7 19,-7 26,-9 C 23,-3 21,2 17,7 C 15,2 11,1 9,5 C 7,1 3,2 0,11 C -3,2 -7,1 -9,5 C -11,1 -15,2 -17,7 C -21,2 -23,-3 -26,-9 Z M -1.6,0 A 1.6,1.6 0 1 0 1.6,0 A 1.6,1.6 0 1 0 -1.6,0 Z";
pub const WING: (Rgb, Rgb) = (rgb(0x0E0F13), rgb(0xAEB5C1));

type P = (f64, f64);
fn add(a: P, b: P, k: f64) -> P { (a.0 + b.0 * k, a.1 + b.1 * k) }
fn turn(v: P, by: f64) -> P { let (s, c) = by.sin_cos(); (v.0 * c - v.1 * s, v.0 * s + v.1 * c) }

struct Bolt { at: f64, long: f64, life: f64, age: f64, sway: f64, forks: usize, seed: u64, /** A brush mark, not a fan of pencil lines. */ brush: bool }
struct Flyer { home: P, out: P, age: f64, life: f64, phase: f64, size: f64, reach: f64, sweep: f64, flap: f64, bent: f64, side: f64, /** Where on the edge it lives, as a share of it. */ place: Option<f64> }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Blade { Comes, Stuck, Goes }

pub struct Life {
    pub turn: usize, pub lit: [f64; 3], pub halo: f64,
    /// What was drawn last of the light, since when it is being switched on, and how long the hand goes on drawing.
    shown: f64, began: Option<f64>, left: f64, due: f64,
    clock: f64, seen_at: Option<Instant>, blink_at: f64, level: f64, beat_at: f64, idle_at: f64,
    bolts: Vec<Bolt>, flyers: Vec<Flyer>,
    blade: Option<(Blade, f64, P, P)>, trail: Vec<P>,
    /// It comes with the blade.
    waiting: Option<(Brief, f64)>,
    was: Option<Front>, was_open: bool,
    chance: Chance, pub air: Option<Air>,
    /// For the tests: how often something happened.
    pub count: usize,
}
impl Default for Life {
    fn default() -> Self {
        let seed = std::time::UNIX_EPOCH.elapsed().map_or(1, |t| t.as_nanos() as u64);
        Self { turn: 0, lit: [1.0; 3], halo: REST, shown: REST, began: None, left: 0.0, due: 0.0, clock: 0.0, seen_at: None, blink_at: 6.0, level: 0.0, beat_at: 0.0, idle_at: 8.0, bolts: vec![], flyers: vec![], blade: None, trail: vec![], waiting: None, was: None, was_open: false, chance: Chance::new(seed), air: None, count: 0 }
    }
}


/// A tube starting: dark, a short flash, dark again, then it catches. One flash and no more, because quick flashing is hard on
/// some people's eyes.
fn starting(t: f64) -> f64 { if t < 0.08 { 0.12 } else if t < 0.16 { 0.75 } else if t < 0.32 { 0.18 } else { (0.55 + (t - 0.32) * 1.6).min(1.0) } }

impl Life {
    fn lives(&self) -> bool { !self.bolts.is_empty() || !self.flyers.is_empty() || matches!(self.blade, Some((Blade::Comes | Blade::Goes, ..))) }

    fn bolt(&mut self, skin: Skin, at: f64, long: f64, life: f64, forks: usize, brush: bool) {
        if self.bolts.len() > 9 { self.bolts.remove(0); }
        // pencil lines linger a little longer than electricity
        let life = if skin == Skin::Sketch { life + 0.25 } else { life };
        let (sway, seed) = (self.chance.next() * 6.3, (self.chance.next() * 1e9) as u64);
        self.bolts.push(Bolt { at, long, life, age: 0.0, sway, forks, seed, brush });
        self.count += 1;
    }

    /// Sparks from one place, or from all round when there is none.
    fn jolt(&mut self, skin: Skin, line: &Outline, from: Option<P>, n: usize) {
        let start = from.map_or_else(|| self.chance.next() * line.length, |p| line.nearest(p));
        for i in 0..n {
            let spread = if from.is_none() { line.length / n as f64 * i as f64 } else { (i as f64 - (n - 1) as f64 / 2.0) * 46.0 };
            let (a, b, c, d) = (self.chance.next(), self.chance.next(), self.chance.next(), self.chance.below(3));
            self.bolt(skin, start + spread + (a - 0.5) * 30.0, 42.0 + b * 62.0, 0.26 + c * 0.16, 1 + d, skin == Skin::Sketch && i % 2 == 0);
        }
    }

    fn launch(&mut self, at: P, normal: P, strength: f64, place: Option<f64>) {
        if self.flyers.len() > 14 { self.flyers.remove(0); }
        let c = &mut self.chance;
        let bent = (c.next() - 0.5) * 1.1;
        self.flyers.push(Flyer { home: add(at, normal, 4.0), out: turn(normal, bent), bent, place, age: 0.0, side: if c.next() < 0.5 { 1.0 } else { -1.0 }, life: 1.0 + c.next() * 0.5, phase: c.next() * 6.3, size: (11.0 + c.next() * 5.0) * strength, reach: 36.0 + c.next() * 38.0, sweep: 24.0 + c.next() * 30.0, flap: 10.0 + c.next() * 4.0 });
        self.count += 1;
    }

    /// Bats out of the island: from where it was clicked, or from all round. `hung`: where one hangs, which goes first.
    fn swarm(&mut self, line: &Outline, from: Option<P>, n: usize, hung: Option<P>) {
        let start = from.map_or_else(|| self.chance.next() * line.length, |p| line.nearest(p));
        for i in 0..n {
            let along = if from.is_none() { start + line.length / n as f64 * i as f64 } else { start + (i as f64 - (n - 1) as f64 / 2.0) * 28.0 } + (self.chance.next() - 0.5) * 20.0;
            if let (Some(h), 0) = (hung, i) { self.launch(h, (0.0, 1.0), 1.0, None); continue; }
            let share = along.rem_euclid(line.length) / line.length;
            let (p, k) = line.at(share * line.length);
            // the island may still be growing: the bat keeps to its place on the edge as it does
            self.launch(p, k, 1.0, Some(share));
        }
    }

    fn sparks(&mut self, line: &Outline) -> (Vec<Vec<P>>, f64) {
        let (mut all, mut strongest) = (vec![], 0.0f64);
        for b in &self.bolts {
            let (left, grow) = (1.0 - b.age / b.life, (b.age / 0.05).min(1.0));
            strongest = strongest.max(left);
            // out from its middle, then it dies away
            let (half, mid) = (b.long * grow / 2.0, b.at + b.long / 2.0 + (b.age * 9.0 + b.sway).sin() * 6.0);
            let n = ((half * 2.0 / 3.5) as usize).max(3);
            let mut now: Vec<P> = vec![];
            for i in 0..=n {
                let u = i as f64 / n as f64;
                let (p, k) = line.at(mid - half + half * 2.0 * u);
                // it zigzags: out and back in sharp steps, more in the middle than at its ends
                let off = 3.0 + (2.0 + 8.0 * self.chance.next()) * (std::f64::consts::PI * u).sin() * if i % 2 == 0 { 1.0 } else { -0.2 };
                now.push(add(p, k, off));
            }
            all.push(now);
            for _ in 0..b.forks {
                // a short fork that leaps off the edge
                let (p, k) = line.at(mid + (self.chance.next() - 0.5) * half * 1.4);
                let reach = (11.0 + self.chance.next() * 18.0) * left;
                let mut way = vec![add(p, k, 2.0)];
                for _ in 0..3 { let q = add(*way.last().unwrap(), k, reach / 3.0); way.push(add(q, (-k.1, k.0), (self.chance.next() - 0.5) * reach * 0.7)); }
                all.push(way);
            }
        }
        (all, (strongest.powf(0.35) * (0.82 + 0.18 * self.chance.next())).clamp(0.0, 1.0))
    }

    /// A fan of pencil lines out from the edge, or a grey brush zigzag beside it. Each is the same drawing from start to end.
    fn strokes(&self, line: &Outline) -> (Vec<Vec<P>>, Vec<Vec<P>>, f64) {
        let (mut pencil, mut brush, mut strongest) = (vec![], vec![], 0.0f64);
        for b in &self.bolts {
            let mut r = Chance::new(b.seed);
            let t = (b.age / 0.12).min(1.0);
            let grow = 1.0 - (1.0 - t) * (1.0 - t);
            strongest = strongest.max(1.0 - b.age / b.life);
            if !b.brush {
                let n = 3 + (b.long / 22.0) as usize;
                for i in 0..n {
                    let (p, k) = line.at(b.at + (i as f64 / (n - 1) as f64 - 0.5) * b.long * 0.8 + (r.next() - 0.5) * 6.0);
                    let way = turn(k, (r.next() - 0.5) * 0.7);
                    let (reach, a) = ((14.0 + r.next() * 26.0) * grow, add(p, k, 3.0));
                    pencil.push(vec![a, add(a, way, reach)]);
                    // a second, shorter stroke beside it, as pencil lines go
                    if r.next() < 0.5 { let c = add(a, (-way.1, way.0), 1.8); pencil.push(vec![add(c, way, 2.0), add(c, way, reach * 0.6 + 2.0)]); }
                }
            } else {
                let (p, k) = line.at(b.at);
                let along = (-k.1, k.0);
                let (out, step, zigs) = (9.0 + r.next() * 8.0, 8.0 + r.next() * 3.0, 5 + r.below(2));
                let shown = (((zigs + 1) as f64 * grow).ceil() as usize).max(2);
                let start = add(add(p, k, out), along, -step * zigs as f64 / 2.0);
                brush.push((0..shown).map(|i| add(add(start, along, step * i as f64), k, if i % 2 == 1 { 6.0 } else { 0.0 })).collect());
            }
        }
        (pencil, brush, strongest.max(0.0).powf(0.6).min(1.0))
    }

    fn bats(&mut self, line: &Outline) -> Vec<Vec<P>> {
        let mut all = vec![];
        for f in &mut self.flyers {
            if let Some(s) = f.place { let (p, k) = line.at(s * line.length); (f.home, f.out) = (add(p, k, 4.0), turn(k, f.bent)); }
            // out from the edge and back again, swinging to one side on the way
            let u = f.age / f.life;
            let arc = (std::f64::consts::PI * u).sin();
            let at = add(add(f.home, f.out, f.reach * arc), (-f.out.1, f.out.0), f.side * f.sweep * arc * (1.0 - 2.0 * u) * 1.4);
            let at = (at.0, at.1 + (f.age * 7.0 + f.phase).sin() * 3.0);
            let s = f.size * (0.45 + 0.55 * arc);
            if s >= 2.5 { all.push(bat(at, s, (f.age * f.flap * std::f64::consts::TAU + f.phase).sin())); }
        }
        all
    }
}

/// A bat seen from below, wings at `w`: 1 up, -1 down. `s` is half its span.
fn bat(at: P, s: f64, w: f64) -> Vec<P> {
    // from between the ears, out along the front of the wing to its tip, then back along the scalloped edge to the tail
    let left = [(-0.04, -0.22), (-0.08, -0.36), (-0.13, -0.19), (-0.22, -0.16), (-0.46, -0.30 - 0.28 * w), (-0.72, -0.24 - 0.40 * w), (-1.0, -0.10 - 0.50 * w), (-0.84, 0.10 + 0.08 * w), (-0.72, -0.01 + 0.07 * w), (-0.58, 0.20 + 0.05 * w), (-0.45, 0.05 + 0.04 * w), (-0.31, 0.25 + 0.02 * w), (-0.17, 0.15), (-0.07, 0.30)];
    let all = std::iter::once((0.0, -0.20)).chain(left).chain([(0.0, 0.24)]).chain(left.into_iter().rev().map(|p| (-p.0, p.1)));
    all.map(|p| (at.0 + p.0 * s, at.1 + p.1 * s)).collect()
}

impl Island {
    /// Whether anything may live just now.
    fn may_live(&self) -> bool { !self.still && self.page.set.get(Item::Motion) != 2 && !self.gone && !self.page.is_line() && self.ghost.whole() && self.height.value > 8.0 }
    fn form(&self) -> Form { Form { w: self.width.value, h: self.height.value, r: self.round.value, ear: self.ear.value } }
    fn playing(&self) -> bool { self.page.song.playing && self.sound.is_some() }

    /// You clicked the island here, in the window's points.
    pub fn touched(&mut self, at: (f64, f64)) {
        let skin = self.page.skin();
        if skin == Skin::Ink { self.ink.touch((at.0 - self.canvas.wide / 2.0, at.1)); return; }
        if !matches!(skin, Skin::Spark | Skin::Sketch | Skin::Colony) || !self.may_live() { return; }
        let (line, at) = (outline(0.0, self.form(), self.page.floats(), false), (at.0 - self.canvas.wide / 2.0, at.1));
        if line.length < 20.0 { return; }
        if skin == Skin::Colony { self.life.swarm(&line, Some(at), 3, None); } else { self.life.jolt(skin, &line, Some(at), 3); }
    }

    /// A message waits for the blade that brings it. True: it waits.
    pub fn held_back(&mut self, what: &Brief, secs: f64) -> bool {
        if self.page.skin() != Skin::Colony || !self.may_live() || self.page.brief.is_some() || self.page.front() != Front::Closed { return false; }
        if !matches!(self.life.blade, Some((Blade::Comes, ..))) {
            let hit = (0.0, self.height.value.max(8.0) - 2.0);
            self.life.blade = Some((Blade::Comes, 0.0, (-418.0, hit.1 + 58.0), hit));
            self.life.trail.clear();
            self.life.count += 1;
        }
        self.life.waiting = Some((what.clone(), secs));
        true
    }

    /// Everything that lives, once a turn. Returns when it wants to be looked at again, if anything moves.
    pub fn live(&mut self) -> Result<Option<Duration>> {
        let now = Instant::now();
        let dt = self.life.seen_at.map_or(0.0, |t| (now - t).as_secs_f64().min(0.3));
        let next = self.lives_on(dt);
        // after a rest time begins again
        self.life.seen_at = if matches!(next, Ok(Some(_))) { Some(now) } else { None };
        next
    }

    fn lives_on(&mut self, dt: f64) -> Result<Option<Duration>> {
        let skin = self.page.skin();
        let (front, open) = (self.page.front(), self.open);
        let was = self.life.was.replace(front);
        let was_open = std::mem::replace(&mut self.life.was_open, open);
        if matches!(skin, Skin::Black | Skin::Suit | Skin::Glass | Skin::Retro | Skin::Window | Skin::Sticker | Skin::Ink) { self.life.air = None; if skin == Skin::Ink { return self.live_ink(dt); } return Ok(None); }
        let free = self.may_live();
        let opened = open && !was_open || was.is_some_and(|w| w != front) && !matches!(front, Front::Page | Front::Closed);
        self.life.clock += dt;
        let low = if self.playing() { (self.bars[0] + self.bars[1]) / 2.0 } else { 0.0 };
        match skin {
            Skin::Neon => return self.live_tube(dt, free, opened, low),
            Skin::Pixel => return self.live_city(dt, free, opened || was.is_some_and(|w| w != front) && front == Front::Brief),
            Skin::Doodle => {
                if opened && free { self.life.left = LIVES; }
                self.life.left = (self.life.left - dt).max(0.0);
                if !free || self.life.left <= 0.0 && !self.playing() { self.life.due = 0.0; return Ok(None); }
                self.life.due += dt;
                if self.life.due >= DRAWS {
                    self.life.due = 0.0;
                    self.life.turn = (self.life.turn + 1) % 5;
                    self.life.count += 1;
                    self.canvas.turn = self.life.turn;
                    if !self.moving() { self.whole()?; }
                }
                return Ok(Some(Duration::from_secs_f64((DRAWS - self.life.due).max(0.01))));
            }
            Skin::Spark | Skin::Sketch | Skin::Colony => {}
            _ => return Ok(None),
        }

        let form = self.form();
        let line = outline(0.0, form, self.page.floats(), false);
        if free && line.length > 20.0 {
            let colony = skin == Skin::Colony;
            if opened { if colony { if open && !was_open { self.life.swarm(&line, None, 7, Some((form.w * 0.26, 42.0))); } } else { self.life.jolt(skin, &line, None, 5); } }
            // a beat that stands out, not every loud moment
            if low > 0.62 && low > self.life.level + 0.12 && self.life.clock - self.life.beat_at > if colony { 1.0 } else { 0.3 } {
                self.life.beat_at = self.life.clock;
                if colony { self.life.swarm(&line, None, 1, None); } else { let at = self.life.chance.next() * line.length; self.life.bolt(skin, at, 40.0 + 70.0 * low, 0.20 + 0.10 * low, if low > 0.8 { 2 } else { 1 }, false); }
            }
            // now and then one by itself, while the island is open; closed it rests completely
            if self.life.clock >= self.life.idle_at {
                self.life.idle_at = self.life.clock + 6.0 + self.life.chance.next() * 8.0;
                if open { if colony { self.life.swarm(&line, None, 1, None); } else { let (at, long) = (self.life.chance.next() * line.length, 28.0 + self.life.chance.next() * 24.0); self.life.bolt(skin, at, long, 0.18, 1, false); } }
            }
        }
        self.life.level += (low - self.life.level) * (dt * 8.0).min(1.0);
        // the message has gone: the blade pulls free
        if matches!(self.life.blade, Some((Blade::Stuck, ..))) && self.page.brief.is_none() {
            let hit = self.life.blade.as_ref().unwrap().3;
            self.life.blade = free.then_some((Blade::Goes, 0.0, hit, (418.0, hit.1 + 62.0)));
            self.life.trail.clear();
        }
        if !free { self.life.bolts.clear(); self.life.flyers.clear(); if let Some((Blade::Comes, ..)) = self.life.blade { self.strike()?; } }
        for b in &mut self.life.bolts { b.age += dt; }
        for f in &mut self.life.flyers { f.age += dt; }
        self.life.bolts.retain(|b| b.age < b.life);
        self.life.flyers.retain(|f| f.age < f.life);
        if let Some((stage @ (Blade::Comes | Blade::Goes), age, ..)) = &mut self.life.blade { *age += dt; if *age >= THROWN { if *stage == Blade::Comes { self.strike()?; } else { self.life.blade = None; } } }
        self.fly(skin, &line, dt)?;
        Ok(if self.life.lives() { Some(Duration::from_secs_f64((FRAME - self.life.due).max(0.002))) } else if self.life.air.is_some() || open { Some(Duration::from_millis(250)) } else { None })
    }

    /// The blade strikes: bats startle out from where it hit, and the message opens.
    fn strike(&mut self) -> Result<()> {
        let Some((_, _, _, hit)) = self.life.blade else { return Ok(()) };
        self.life.blade = Some((Blade::Stuck, 0.0, hit, hit));
        self.life.trail.clear();
        if self.may_live() { for i in 0..3 { let k = i as f64 - 1.0; self.life.launch((hit.0 + k * 14.0, hit.1), (k * 0.5, 1.0), 0.85, None); } }
        if let Some((what, secs)) = self.life.waiting.take() { self.brief_now(what, secs)?; }
        if self.page.brief.is_none() { self.life.blade = None; } // it had gone before the blade got there
        Ok(())
    }

    /// The light of the sign.
    fn live_tube(&mut self, dt: f64, free: bool, opened: bool, low: f64) -> Result<Option<Duration>> {
        let l = &mut self.life;
        if opened && free { l.began = Some(0.0); l.count += 1; }
        let mut again = false;
        if let Some(t) = &mut l.began {
            *t += dt;
            let t = *t;
            let lit = if free && t < LIGHTS { [starting(t), starting(t - 0.22), starting(t - 0.11)] } else { l.began = None; [1.0; 3] };
            again = lit != l.lit;
            l.lit = lit;
        }
        let to = if free && self.page.song.playing && self.sound.is_some() { 0.66 + 0.34 * ((low - 0.25) / 0.6).clamp(0.0, 1.0) } else { REST };
        l.halo += (to - l.halo) * (dt * if to > l.halo { 22.0 } else { 7.0 }).min(1.0);
        if (to - l.halo).abs() <= 0.01 { l.halo = to; }
        // small steps of a soft light are not seen
        again |= (l.halo - l.shown).abs() > 0.045 || l.halo == REST && l.shown != REST;
        l.due += dt;
        let moves = l.began.is_some() || l.halo != to;
        if again && l.due >= FRAME - 0.004 {
            (l.due, l.shown) = (0.0, l.halo);
            (self.canvas.lit, self.canvas.halo_now) = (l.lit, l.halo);
            if !self.moving() { self.whole()?; }
        }
        Ok(moves.then(|| Duration::from_secs_f64((FRAME - self.life.due).clamp(0.004, FRAME))))
    }

    /// The city: its windows are the visualizer, about twelve pictures a second while music plays. Otherwise it is a still picture,
    /// drawn again every five minutes as the light changes.
    fn live_city(&mut self, dt: f64, free: bool, opened: bool) -> Result<Option<Duration>> {
        let bars = match self.page.front() { Front::Closed => self.page.shut == crate::front::Shut::On(crate::front::Mode::Music), Front::Page => self.page.tab == crate::page::Tab::Home, _ => false };
        let (now, l, m) = (self.life.clock, &mut self.life, &mut self.wardrobe.moves);
        if opened && free { m.wave = Some(0.0); l.count += 1; }
        let was = (m.wave.is_some(), m.levels.is_some(), m.blink);
        if let Some(w) = &mut m.wave { *w += dt / 0.9; if *w >= 1.0 || !free { m.wave = None; } }
        let plays = free && self.page.song.playing && self.sound.is_some() && bars;
        m.levels = plays.then_some(self.bars);
        let moves = plays || m.wave.is_some();
        m.time = if moves { now } else { 0.0 };
        // now and then the cat blinks while the music page is open
        if m.blink { m.blink = now > l.blink_at + 0.2; if !m.blink { l.blink_at = now + 4.0 + l.chance.next() * 5.0; } } else { m.blink = free && self.open && bars && now > l.blink_at; }
        l.due += dt;
        let ends = was != (m.wave.is_some(), m.levels.is_some(), m.blink);
        if moves && l.due >= 1.0 / 12.0 - 0.004 || ends { l.due = 0.0; l.count += 1; self.wardrobe.fresh = true; if !self.moving() { self.whole()?; } }
        else if crate::wardrobe::hour(&self.kept_in) != self.wardrobe.drawn_at() && !self.moving() { self.whole()?; }
        let wait = if moves { (1.0 / 12.0 - self.life.due).max(0.004) } else if self.open { if self.wardrobe.moves.blink { 0.2 } else { 0.5 } } else { 20.0 };
        Ok(Some(Duration::from_secs_f64(wait)))
    }

    /// Draws what flies, in its own window.
    fn fly(&mut self, skin: Skin, line: &Outline, dt: f64) -> Result<()> {
        if !self.life.lives() && self.life.air.as_ref().is_none_or(|a| a.dirty.is_none()) {
            if let Some(a) = &mut self.life.air { a.rests += dt; if a.rests > KEPT { self.life.air = None; } }
            return Ok(());
        }
        self.life.due += dt;
        if self.life.due < FRAME - 0.002 { return Ok(()); }
        self.life.due = 0.0;
        let pad: (f64, f64) = if skin == Skin::Colony { (150.0, 130.0) } else { (52.0, 52.0) };
        let (wide, high) = (self.width.value.max(self.width.target), self.height.value.max(self.height.target));
        let (scale, up) = (self.canvas.scale, if self.page.floats() { pad.1.min(60.0) } else { 0.0 });
        // the blade comes from further away than the closed island is wide
        let room = Room((wide + 2.0 * pad.0).max(if skin == Skin::Colony { 900.0 } else { 0.0 }), high + pad.1);
        if self.life.air.as_ref().is_none_or(|a| a.canvas.scale != scale || a.canvas.up != up || !a.canvas.room.holds(room)) { self.life.air = Some(Air::new(scale, room, up, self.page.set.on(Item::Capture))?); }
        let mid = self.life.air.as_ref().unwrap().canvas.wide / 2.0;
        let over = |all: Vec<Vec<P>>| -> Vec<Vec<P>> { all.into_iter().map(|l| l.into_iter().map(|p| (p.0 + mid, p.1)).collect()).collect() };
        enum Shape { Sparks(Vec<Vec<P>>, f64), Pencil(Vec<Vec<P>>, Vec<Vec<P>>, f64), Bats(Vec<Vec<P>>, Option<(P, f64, Vec<P>)>) }
        let mut points: Vec<P> = vec![];
        let shape = match skin {
            Skin::Spark => { let (a, k) = self.life.sparks(line); let a = over(a); points.extend(a.iter().flatten()); Shape::Sparks(a, k) }
            Skin::Sketch => { let (a, b, k) = self.life.strokes(line); let (a, b) = (over(a), over(b)); points.extend(a.iter().chain(&b).flatten()); Shape::Pencil(a, b, k) }
            _ => {
                let bats = over(self.life.bats(line));
                points.extend(bats.iter().flatten());
                let blade = if let Some((stage @ (Blade::Comes | Blade::Goes), age, from, to)) = self.life.blade {
                    let t = (age / THROWN).min(1.0);
                    let e = if stage == Blade::Comes { 1.0 - (1.0 - t).powf(2.2) } else { t * t };
                    // a curved flight: up from below on the way in, down and away on the way out
                    let by = ((from.0 + to.0) / 2.0, from.1.max(to.1) + 34.0);
                    let a = 1.0 - e;
                    let at = (mid + a * a * from.0 + 2.0 * a * e * by.0 + e * e * to.0, a * a * from.1 + 2.0 * a * e * by.1 + e * e * to.1);
                    self.life.trail.push(at);
                    if self.life.trail.len() > 7 { self.life.trail.remove(0); }
                    points.extend(&self.life.trail);
                    points.extend([(at.0 - 30.0, at.1 - 30.0), (at.0 + 30.0, at.1 + 30.0)]);
                    Some((at, age * 720.0 * if stage == Blade::Comes { 1.0 } else { -1.0 }, self.life.trail.clone()))
                } else { None };
                Shape::Bats(bats, blade)
            }
        };
        let place = self.place_of(&self.life.air.as_ref().unwrap().canvas);
        let a = self.life.air.as_mut().unwrap();
        a.rests = 0.0;
        let c = &a.canvas;
        let now = (!points.is_empty()).then(|| {
            let far = |f: fn(f64, f64) -> f64, k: fn(&P) -> f64, from: f64| points.iter().map(k).fold(from, f);
            let (x0, x1, y0, y1) = (far(f64::min, |p| p.0, 1e9), far(f64::max, |p| p.0, -1e9), far(f64::min, |p| p.1, 1e9), far(f64::max, |p| p.1, -1e9));
            c.pixels(crate::draw::Box::new(x0 - 9.0, y0 - 9.0, x1 - x0 + 18.0, y1 - y0 + 18.0))
        }).filter(|r| r.right > r.left && r.bottom > r.top);
        let all = match (a.dirty, now) { (Some(a), Some(b)) => join(a, b), (Some(a), None) | (None, Some(a)) => a, _ => return Ok(()) };
        let first = a.dirty.is_none();
        c.only(all, &|| match &shape {
            Shape::Sparks(a, k) => c.as_one(*k, &|| for (ink, seen, thick) in [(rgb(0x7FE3FF), 80.0 / 255.0, 13.0), (rgb(0x7FE3FF), 224.0 / 255.0, 5.0), ([1.0; 3], 1.0, 2.2)] { c.strokes(a, ink, seen, thick); }),
            Shape::Pencil(a, b, k) => c.as_one(*k, &|| { c.strokes(b, rgb(0x8C8C8C), 1.0, 5.5); c.strokes(a, rgb(0xF4F4F4), 1.0, 1.3); }),
            Shape::Bats(bats, blade) => {
                if let Ok(g) = c.paths(bats, true) { c.flood(&g, WING.0, 1.0); c.trace(&g, WING.1, 1.0, 0.9, true); }
                if let Some((at, turned, trail)) = blade {
                    c.strokes(std::slice::from_ref(trail), rgb(0xD5DAE2), 140.0 / 255.0, 3.5);
                    c.turned(crate::draw::Box::new(at.0, at.1, 0.0, 0.0), *turned, &|| if let Ok(g) = c.drawing(BLADE, *at, 1.0) { c.flood(&g, rgb(0x1A1D23), 1.0); c.trace(&g, rgb(0xF0F3F8), 1.0, 1.3, true); });
                }
            }
        })?;
        a.dirty = now;
        c.show(a.window, place, if first { None } else { Some(all) })?;
        unsafe {
            if now.is_none() { let _ = ShowWindow(a.window, SW_HIDE); } else if first { let _ = SetWindowPos(a.window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge() -> Outline { outline(0.0, Form { w: 640.0, h: 228.0, r: 30.0, ear: 14.0 }, false, false) }

    #[test]
    fn sparks_stay_near_the_edge() {
        let mut l = Life::default();
        l.jolt(Skin::Spark, &edge(), None, 5);
        for b in &mut l.bolts { b.age = b.life / 2.0; }
        let (all, seen) = l.sparks(&edge());
        assert!(all.len() >= 10 && seen > 0.5);
        for p in all.iter().flatten() { assert!(p.0.abs() < 320.0 + 50.0 && p.1 < 228.0 + 50.0 && p.1 > -45.0, "{p:?}"); }
    }

    #[test]
    fn bats_come_back() {
        let mut l = Life::default();
        l.swarm(&edge(), None, 7, Some((48.0, 42.0)));
        assert_eq!(l.flyers.len(), 7);
        for share in [0.01, 0.5, 0.99] {
            for f in &mut l.flyers { f.age = f.life * share; }
            for p in l.bats(&edge()).iter().flatten() { assert!(p.0.abs() < 320.0 + 145.0 && p.1 < 228.0 + 125.0, "{share} {p:?}"); }
        }
        for _ in 0..40 { l.swarm(&edge(), Some((0.0, 228.0)), 3, None); }
        assert!(l.flyers.len() <= 15);
    }

    #[test]
    fn a_tube_flashes_once() {
        let seen: Vec<bool> = (0..120).map(|i| starting(i as f64 * 0.01) > 0.5).collect();
        assert_eq!(seen.windows(2).filter(|w| !w[0] && w[1]).count(), 2); // the flash, and then it stays
        assert_eq!(starting(1.05), 1.0);
    }

    #[test]
    fn a_stroke_is_one_drawing_from_start_to_end() {
        let mut l = Life::default();
        l.jolt(Skin::Sketch, &edge(), Some((0.0, 228.0)), 3);
        for b in &mut l.bolts { b.age = 0.2; }
        let a = l.strokes(&edge());
        for b in &mut l.bolts { b.age = 0.3; }
        let b = l.strokes(&edge());
        assert!(a.0 == b.0 && a.1 == b.1 && a.2 > b.2 && !a.1.is_empty());
    }
}
