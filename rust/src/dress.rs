//! What a look puts around and under everything else: the cloth, the island's edge, the sliders, the cover's frame and the buttons of the song.

use crate::cloth::{Cloth, Cut};
use crate::colour::Rgb;
use crate::draw::{around, colour, Box, Canvas, Look};
use crate::page::Page;
use crate::paper::{self, BAR, SCROLL};
use crate::skin::{rgb, Skin, Tone, AMBER, CYAN, PINK};
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::{Matrix3x2, Vector2};

const INK: Rgb = [0.0392; 3];
const DARK: Rgb = rgb(0x8B8983);

/// The colours of the glass, above and below.
pub const TINT: (Rgb, Rgb) = (rgb(0x0C0E14), rgb(0x08090D));

/// One piece of cloth, ready to draw. `seen`: 0 for one that is only kept for the bubble.
pub struct Worn { pub cut: Cut, pub skin: Skin, pub seen: f64, brush: ID2D1BitmapBrush, bitmap: ID2D1Bitmap, wide: f64, high: f64, cell: f64, turn: u32 }

/// The island's size as it was drawn last.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Form { pub w: f64, pub h: f64, pub r: f64, pub ear: f64 }
impl Form { pub fn of(l: &Look) -> Self { Self { w: l.w, h: l.h, r: l.r, ear: l.ear } } fn big(&self) -> f64 { ((self.h - 40.0) / 120.0).clamp(0.0, 1.0) } }

/// The island's outline as a chain of points, from its left end at the top of the screen round to the right one. A pill's has no ends.
pub struct Outline { pub points: Vec<(f64, f64)>, along: Vec<f64>, pub length: f64, pub open: bool }
impl Outline {
    fn new(points: Vec<(f64, f64)>, open: bool) -> Self {
        let (mut run, mut along) = (0.0, vec![]);
        for i in 0..points.len() { along.push(run); if i + 1 < points.len() || !open { let (a, b) = (points[i], points[(i + 1) % points.len()]); run += (b.0 - a.0).hypot(b.1 - a.1); } }
        Self { points, along, length: run, open }
    }
    /// A point at this distance along it, and which way is out from there.
    pub fn at(&self, d: f64) -> ((f64, f64), (f64, f64)) {
        let d = if self.open { d.clamp(0.0, self.length - 1e-6) } else { d.rem_euclid(self.length) };
        let i = self.along.partition_point(|a| *a <= d).max(1) - 1;
        let i = if self.open { i.min(self.points.len() - 2) } else { i };
        let (a, b) = (self.points[i], self.points[(i + 1) % self.points.len()]);
        let (tx, ty) = (b.0 - a.0, b.1 - a.1);
        let far = tx.hypot(ty).max(1e-6);
        let k = ((d - self.along[i]) / far).clamp(0.0, 1.0);
        ((a.0 + tx * k, a.1 + ty * k), (-ty / far, tx / far)) // it goes down on the left: out is to the right hand of the way
    }
    pub fn nearest(&self, p: (f64, f64)) -> f64 { (0..self.points.len()).min_by(|&a, &b| { let d = |i: usize| (self.points[i].0 - p.0).hypot(self.points[i].1 - p.1); d(a).total_cmp(&d(b)) }).map_or(0.0, |i| self.along[i]) }
}

/// `whole`: right up to the top of the screen. Otherwise what lies in the uppermost 3 points is left out.
pub fn outline(wide: f64, f: Form, floats: bool, whole: bool) -> Outline {
    let r = f.r.min(f.h.min(f.w / 2.0)).max(0.0);
    let ear = f.ear.min(f.h * 0.5).max(0.0);
    let (x0, x1) = ((wide - f.w) / 2.0, (wide + f.w) / 2.0);
    let mut p = vec![];
    let arc = |p: &mut Vec<(f64, f64)>, cx: f64, cy: f64, r: f64, from: f64, to: f64| { let n = ((r * 1.57 / 2.5).ceil() as usize).max(3); for i in 0..=n { let a = (from + (to - from) * i as f64 / n as f64).to_radians(); p.push((cx + r * a.cos(), cy + r * a.sin())); } };
    if floats {
        let r = r.min(f.h / 2.0);
        // from the middle above, round by the left
        p.push((wide / 2.0, 0.0));
        arc(&mut p, x0 + r, r, r, 270.0, 180.0); arc(&mut p, x0 + r, f.h - r, r, 180.0, 90.0); arc(&mut p, x1 - r, f.h - r, r, 90.0, 0.0); arc(&mut p, x1 - r, r, r, 0.0, -90.0);
        return Outline::new(p, false);
    }
    let bend = |from: (f64, f64), by: (f64, f64), to: (f64, f64), p: &mut Vec<(f64, f64)>| for i in 0..=6 { let t = i as f64 / 6.0; let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t); p.push((a * from.0 + b * by.0 + c * to.0, a * from.1 + b * by.1 + c * to.1)); };
    if ear > 0.1 { bend((x0 - ear, 0.0), (x0, 0.0), (x0, ear), &mut p); } else { p.push((x0, 0.0)); }
    arc(&mut p, x0 + r, f.h - r, r, 180.0, 90.0);
    arc(&mut p, x1 - r, f.h - r, r, 90.0, 0.0);
    if ear > 0.1 { bend((x1, ear), (x1, 0.0), (x1 + ear, 0.0), &mut p); } else { p.push((x1, 0.0)); }
    p.dedup_by(|a, b| (a.0 - b.0).abs() + (a.1 - b.1).abs() < 1e-6);
    if !whole { p.retain(|p| p.1 > 3.0 || f.h < 6.0); }
    Outline::new(p, true)
}

/// A hand that is never quite steady: slow drift, with a finer tremble on it. About one either way.
pub fn shaky(d: f64, turn: usize) -> f64 { let t = turn as f64; 0.55 * (d * 0.043 + t * 2.4).sin() + 0.33 * (d * 0.127 + t * 4.1 + 1.3).sin() + 0.18 * (d * 0.37 + t * 1.7 + 0.4).sin() }

fn v(p: (f64, f64)) -> Vector2 { Vector2 { X: p.0 as f32, Y: p.1 as f32 } }

impl Canvas {
    /// Lines through points; `close`: each is an area.
    pub fn paths(&self, all: &[Vec<(f64, f64)>], close: bool) -> Result<ID2D1PathGeometry> {
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            for p in all.iter().filter(|p| p.len() > 1) {
                s.BeginFigure(v(p[0]), if close { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                s.AddLines(&p[1..].iter().map(|q| v(*q)).collect::<Vec<_>>());
                s.EndFigure(if close { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            }
            s.Close()?;
            Ok(g)
        }
    }
    /// A line or an area in exactly this colour, whatever the look.
    pub fn trace(&self, g: &ID2D1Geometry, c: Rgb, a: f64, thick: f64, round: bool) { unsafe { self.brush.SetColor(&colour(c, a * self.seen.get())); self.target.DrawGeometry(g, &self.brush, thick as f32, self.caps(round).ok().flatten().as_ref()); } }
    pub fn flood(&self, g: &ID2D1Geometry, c: Rgb, a: f64) { unsafe { self.brush.SetColor(&colour(c, a * self.seen.get())); self.target.FillGeometry(g, &self.brush, None); } }
    pub fn strokes(&self, all: &[Vec<(f64, f64)>], c: Rgb, a: f64, thick: f64) { if let Ok(g) = self.paths(all, false) { self.trace(&g, c, a, thick, true); } }
    pub fn area(&self, p: &[(f64, f64)], c: Rgb) { if let Ok(g) = self.paths(&[p.to_vec()], true) { self.flood(&g, c, 1.0); } }
    /// A plain box in exactly this colour. `at` in points, its edges on whole pixels.
    pub fn block(&self, x0: f64, y0: f64, x1: f64, y1: f64, c: Rgb) { let s = |k: f64| (k * self.scale).round() / self.scale; unsafe { self.brush.SetColor(&colour(c, self.seen.get())); self.target.FillRectangle(&Box::new(s(x0), s(y0), s(x1) - s(x0), s(y1) - s(y0)).rect(), &self.brush); } }

    /// Takes these pieces of cloth, each as strongly as it is seen now.
    pub fn wear(&mut self, pieces: &[(&Cloth, f64)]) {
        let old = std::mem::take(&mut self.worn);
        let mut old: Vec<_> = old.into_iter().map(Some).collect();
        for (c, seen) in pieces {
            let px = unsafe { std::slice::from_raw_parts(c.px.as_ptr() as *const u8, c.px.len() * 4) };
            if let Some(w) = old.iter_mut().find(|w| w.as_ref().is_some_and(|w| w.cut == c.cut && w.skin == c.skin && w.cell == c.cell)) {
                let mut w = w.take().unwrap();
                w.seen = *seen;
                // the city is drawn again and again on the same picture
                if w.turn != c.turn { w.turn = c.turn; unsafe { let _ = w.bitmap.CopyFromMemory(None, px.as_ptr() as _, c.wide as u32 * 4); } }
                self.worn.push(w);
                continue;
            }
            let Ok(bitmap) = self.bitmap(px, c.wide as u32, c.high as u32, 96.0) else { continue };
            let hard = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: if c.skin == Skin::Pixel { D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR } else { D2D1_BITMAP_INTERPOLATION_MODE_LINEAR } };
            if let Ok(brush) = unsafe { self.target.CreateBitmapBrush(&bitmap, Some(&hard), None) } { self.worn.push(Worn { cut: c.cut, skin: c.skin, seen: *seen, brush, bitmap, wide: c.wide as f64 * c.cell, high: c.high as f64 * c.cell, cell: c.cell, turn: c.turn }); }
        }
    }

    /// What lies under everything: the look's own colour and its cloth, in this shape or in this box.
    pub fn ground(&self, shape: Option<&ID2D1Geometry>, part: Box) {
        // glass that lets through what Windows has blurred behind it
        if let (Some((a, b)), None) = (self.tint, shape) { if let Ok(b) = self.along((0.0, 0.0), (0.0, self.form.h), &[(0.0, TINT.0, a), (1.0, TINT.1, b)]) { unsafe { self.target.FillRectangle(&part.rect(), &b); } } return; }
        unsafe {
            let lay = |b: &ID2D1Brush| match shape { Some(s) => self.target.FillGeometry(s, b, None), None => self.target.FillRectangle(&part.rect(), b) };
            let base = if self.skin.paper() { self.skin.of_tone(if self.dot { Tone::Dash } else { Tone::Page }) } else { [0.0; 3] };
            self.brush.SetColor(&colour(base, self.seen.get()));
            lay(&self.brush);
            for w in self.worn.iter().filter(|w| w.seen > 0.004 && !self.dot && w.cut != Cut::Message) {
                let x = self.whole_pixel((self.wide - w.wide) / 2.0);
                self.place(w, x, w.seen);
                // only the hand-cut band goes on into the ears
                let over = if self.skin == Skin::Doodle { Box::new(-50.0, 0.0, self.wide + 100.0, w.high) } else { Box::new(x, 0.0, w.wide, w.high) };
                self.target.PushAxisAlignedClip(&over.rect(), D2D1_ANTIALIAS_MODE_ALIASED);
                lay(&w.brush);
                self.target.PopAxisAlignedClip();
            }
        }
    }
    /// The message on its thread has a piece of its own.
    pub fn ground_of(&self, body: &ID2D1Geometry) {
        unsafe {
            self.brush.SetColor(&colour([0.0; 3], self.seen.get()));
            self.target.FillGeometry(body, &self.brush, None);
            if let Some(w) = self.worn.iter().find(|w| w.cut == Cut::Message) { self.place(w, self.whole_pixel((self.wide - w.wide) / 2.0), 1.0); self.target.FillGeometry(body, &w.brush, None); }
        }
    }
    fn place(&self, w: &Worn, x: f64, seen: f64) { let k = w.cell as f32; unsafe { w.brush.SetOpacity((seen * self.seen.get()) as f32); w.brush.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x as f32, M32: 0.0 }); } }

    /// What is behind, over what has been drawn: it ends there. Stronger from `from` to `to`.
    pub fn end_in(&self, at: Box, from: (f64, f64), to: (f64, f64), most: f64) {
        if self.tint.is_some() { if let Ok(b) = self.along(from, to, &[(0.0, TINT.1, 0.0), (1.0, TINT.1, most * 0.85)]) { unsafe { self.target.FillRectangle(&at.rect(), &b); } } return; }
        if !self.skin.clothed() { if let Ok(b) = self.along(from, to, &[(0.0, [0.0; 3], 0.0), (1.0, [0.0; 3], most)]) { unsafe { self.target.FillRectangle(&at.rect(), &b); } } return; }
        let stops = [(0.0, [1.0; 3], 0.0), (1.0, [1.0; 3], most)];
        let Ok(b) = self.along(from, to, &stops) else { return };
        unsafe {
            let mut page = around(1.0, 0.0, 0.0);
            self.target.GetTransform(&mut page);
            let layer = D2D1_LAYER_PARAMETERS { contentBounds: at.rect(), maskTransform: around(1.0, 0.0, 0.0), opacity: 1.0, opacityBrush: std::mem::ManuallyDrop::new(windows::core::Interface::cast(&b).ok()), ..Default::default() };
            self.target.PushLayer(&layer, None);
            self.ground(None, at);
            self.target.PopLayer();
            drop(std::mem::ManuallyDrop::into_inner(layer.opacityBrush));
            self.target.SetTransform(&page);
        }
    }

    /// The same shape in one colour, a little to the right and below.
    pub fn hard_shade(&self, shape: &ID2D1Geometry) {
        if !matches!(self.skin, Skin::Retro | Skin::Sticker) || self.dot { return; }
        let big = self.form.big();
        unsafe {
            self.target.SetTransform(&(Matrix3x2 { M31: (3.5 + 2.5 * big) as f32, M32: (3.5 + 2.0 * big) as f32, ..around(1.0, 0.0, 0.0) } * self.base()));
            self.flood(shape, self.skin.of_tone(Tone::Hard), 1.0);
            self.target.SetTransform(&self.base());
        }
    }

    /// A band of one point just outside a shape.
    fn around_it(&self, shape: &ID2D1Geometry) -> Option<ID2D1PathGeometry> {
        unsafe {
            let wide = self.factory.CreatePathGeometry().ok()?;
            let sink = wide.Open().ok()?;
            shape.Widen(2.0, None, None, 0.1, &sink).ok()?;
            sink.Close().ok()?;
            let out = self.factory.CreatePathGeometry().ok()?;
            let sink = out.Open().ok()?;
            wide.CombineWithGeometry(shape, D2D1_COMBINE_MODE_EXCLUDE, None, 0.1, &sink).ok()?;
            sink.Close().ok()?;
            Some(out)
        }
    }

    /// The island's edge.
    pub fn rim(&self, shape: &ID2D1Geometry, home: bool) {
        if self.dot || self.form.h <= 8.0 { return; }
        let (f, big) = (self.form, self.form.big());
        let edge = self.skin.of_tone(Tone::Edge);
        match self.skin {
            // the fabric curves away at the edge: the same outline, drawn softly inside it
            Skin::Suit | Skin::Spark => self.within(shape, &|| for (thick, a) in [(14.0, 12.0), (11.0, 16.0), (8.5, 22.0), (6.5, 30.0), (4.5, 40.0), (3.0, 52.0), (1.6, 72.0)] { self.trace(shape, [0.0; 3], a / 255.0, thick, false); }),
            Skin::Sketch => {
                let line = outline(self.wide, f, self.floats, false);
                let mut all = vec![];
                for pass in 0..2 {
                    // the second pass is shorter and sits a little further out, as a quick sketch does
                    let (from, to, phase) = if pass == 0 { (0.0, line.length, 0.0) } else { (line.length * 0.06, line.length * 0.9, 2.3) };
                    all.push((0..=((to - from) / 4.0) as usize).map(|i| {
                        let d = from + i as f64 * 4.0;
                        let (p, n) = line.at(d);
                        let off = if pass == 0 { 0.2 } else { 1.6 } + 0.55 * (d * 0.045 + phase).sin() + 0.35 * (d * 0.13 + phase * 3.0).sin();
                        (p.0 + n.0 * off, p.1 + n.1 * off)
                    }).collect());
                }
                self.strokes(&all, [1.0; 3], 0.85, 0.9);
            }
            Skin::Retro | Skin::Sticker => self.trace(shape, edge, 1.0, 2.6, false),
            Skin::Window => {
                let (x0, x1, y0, y1) = ((self.wide - f.w) / 2.0 + 2.0, (self.wide + f.w) / 2.0 - 2.0, 2.0, f.h - 2.0);
                let corner = |p: [(f64, f64); 3], c| if let Ok(g) = self.paths(&[p.to_vec()], false) { self.trace(&g, c, 1.0, 2.0, false); };
                corner([(x1, y0), (x1, y1), (x0, y1)], DARK);
                corner([(x0, y1), (x0, y0), (x1, y0)], [1.0; 3]);
                self.trace(shape, edge, 1.0, 2.4, false);
            }
            Skin::Doodle => {
                let line = outline(self.wide, f, self.floats, true);
                let n = ((line.length / 5.0) as usize).max(12);
                let (mut out, mut inner) = (vec![], vec![]);
                for i in 0..=n {
                    let d = line.length * i as f64 / n as f64;
                    let phase = if line.open { d } else { line.length / 2.0 - d.min(line.length - d) }; // the ends meet
                    let (p, k) = line.at(d);
                    let more = 0.8 + 0.5 * big + 0.45 * shaky(phase, self.turn) + k.1.max(0.0) * (1.2 + 2.2 * big);
                    let less = 1.1 + 0.7 * big + 0.4 * shaky(phase * 1.3 + 50.0, self.turn + 1);
                    out.push((p.0 + k.0 * more, p.1 + k.1 * more));
                    inner.push((p.0 - k.0 * less, p.1 - k.1 * less));
                }
                if line.open { inner.reverse(); out.append(&mut inner); self.area(&out, INK); } else if let Ok(g) = self.paths(&[out, inner], true) { self.flood(&g, INK, 1.0); }
                if home && f.h >= 150.0 { self.dashes(); }
            }
            Skin::Neon => {
                let (glass, lit) = (self.tube(f, big), self.lit[0]);
                let Ok(g) = glass else { return };
                self.within(shape, &|| {
                    self.dimmed(self.halo_now * lit, &|| for i in 0..11 { self.trace(&g, PINK, 19.0 / 255.0, 2.0 + (9.0 + 13.0 * big) * ((i as f64 + 1.0) / 11.0).powf(1.5), false); });
                    self.trace(&g, PINK, 0.3 + 0.7 * lit, 1.7 + 1.2 * big, false);
                    self.trace(&g, rgb(0xFFE3EE), lit * (0.6 + 0.4 * self.halo_now), 0.7 + 0.5 * big, false);
                });
            }
            Skin::Colony => if !self.open && self.hangs { let x = self.wide / 2.0 + f.w * 0.26; if let Ok(g) = self.drawing(crate::life::BAT, (x, f.h - 0.5), 1.0) { self.flood(&g, crate::life::WING.0, 1.0); self.trace(&g, crate::life::WING.1, 1.0, 0.9, true); } }
            Skin::Glass => {
                // a fine light line, brighter where light falls from above; half of it lies outside the island
                if let Ok(b) = self.along((0.0, 0.0), (0.0, f.h), &[(0.0, [1.0; 3], 144.0 / 255.0), (1.0, [1.0; 3], 80.0 / 255.0)]) { unsafe {
                    // a picture of the glass covers the inner half
                    match self.tint.is_none().then(|| self.around_it(shape)).flatten() { Some(g) => self.target.FillGeometry(&g, &b, None), None => self.target.DrawGeometry(shape, &b, 2.0, None) }
                } }
            }
            _ => {}
        }
    }

    /// The glass tube, a little inside the outline. It comes down from behind the top of the screen, and goes back up there.
    fn tube(&self, f: Form, big: f64) -> Result<ID2D1Geometry> {
        use windows::core::Interface;
        let inset = 3.0 + 3.5 * big;
        let (x0, x1) = ((self.wide - f.w) / 2.0 + inset, (self.wide + f.w) / 2.0 - inset);
        if self.floats {
            let r = (f.r.min(f.w.min(f.h) / 2.0) - inset).max(0.0) as f32;
            return unsafe { self.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: Box::new(x0, inset, (x1 - x0).max(0.0), (f.h - 2.0 * inset).max(0.0)).rect(), radiusX: r, radiusY: r })?.cast() };
        }
        let (r, y) = ((f.r.min(f.h.min(f.w / 2.0)) - inset).max(1.0), f.h - inset);
        let low = Form { w: x1 - x0, h: y, r, ear: 0.0 };
        let mut p = outline(self.wide, low, false, true).points;
        p[0].1 = -8.0;
        if let Some(e) = p.last_mut() { e.1 = -8.0; }
        self.paths(&[p], false)?.cast()
    }

    /// A few quick dashes in the lower corners of the music page.
    fn dashes(&self) {
        let f = self.form;
        let foot = f.h - 9.0;
        let mut all = vec![];
        for (x, inward) in [((self.wide - f.w) / 2.0 + 10.0, 1.0), ((self.wide + f.w) / 2.0 - 10.0, -1.0)] {
            let s = |k: f64| 0.7 * shaky(k * 31.0 + x, self.turn);
            for (x0, y0, x1, y1, k) in [(x, foot - 62.0, x, foot - 50.0, 1.0), (x, foot - 43.0, x, foot - 29.0, 5.0), (x + inward * 1.5, foot - 21.0, x + inward * 7.0, foot - 10.0, 9.0), (x + inward * 15.0, foot - 3.5, x + inward * 28.0, foot - 2.0, 13.0), (x + inward * 36.0, foot - 2.0, x + inward * 47.0, foot - 2.5, 17.0)] {
                all.push(vec![(x0 + s(k), y0 + s(k + 1.0)), (x1 + s(k + 2.0), y1 + s(k + 3.0))]);
            }
        }
        self.strokes(&all, INK, 1.0, 2.0);
    }

    /// Draws nothing outside this shape.
    pub fn within(&self, shape: &ID2D1Geometry, what: &dyn Fn()) {
        use windows::core::Interface;
        unsafe {
            let mut now = around(1.0, 0.0, 0.0);
            self.target.GetTransform(&mut now);
            let layer = D2D1_LAYER_PARAMETERS { contentBounds: Box::new(-9.0, -99.0, self.wide + 18.0, 9999.0).rect(), geometricMask: std::mem::ManuallyDrop::new(shape.cast().ok()), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: around(1.0, 0.0, 0.0), opacity: 1.0, ..Default::default() };
            self.target.PushLayer(&layer, None);
            drop(std::mem::ManuallyDrop::into_inner(layer.geometricMask));
            what();
            self.target.PopLayer();
        }
    }

    /// The bubble beside the closed island, without what is on it.
    pub fn bubble_back(&self, b: Box) {
        if self.dot { return self.fill([0.0; 3], 1.0, b, b.h / 2.0); }
        let r = match self.skin { Skin::Window => 0.0, Skin::Retro => 9.0, _ => b.h / 2.0 - if self.floats { 0.0 } else { 1.0 } };
        let tall = if self.floats { b } else { Box { y: b.y - 20.0, h: b.h + 20.0, ..b } };
        unsafe {
            let round = |at: Box, r: f64| D2D1_ROUNDED_RECT { rect: at.rect(), radiusX: r as f32, radiusY: r as f32 };
            self.target.PushAxisAlignedClip(&Box { x: b.x - 2.0, y: -2.0, w: b.w + 4.0, h: b.h + 5.0 }.rect(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.brush.SetColor(&colour(if self.skin.paper() { self.skin.of_tone(Tone::Page) } else { [0.0; 3] }, self.seen.get()));
            self.target.FillRoundedRectangle(&round(tall, r), &self.brush);
            if self.skin == Skin::Glass && self.worn.iter().all(|w| w.cut != Cut::Words) { self.brush.SetColor(&colour(rgb(0x12141A), self.seen.get())); self.target.FillRoundedRectangle(&round(tall, r), &self.brush); }
            // a piece of the same cloth: the dark one, because of the sign on it
            if let Some(w) = self.worn.iter().find(|w| w.cut == Cut::Words).filter(|_| matches!(self.skin, Skin::Suit | Skin::Spark | Skin::Neon | Skin::Pixel | Skin::Colony | Skin::Sketch | Skin::Glass)) { self.place(w, self.whole_pixel(b.x - 0.53 * w.wide), 1.0); self.target.FillRoundedRectangle(&round(tall, r), &w.brush); }
            let line = match self.skin { Skin::Neon => Some((crate::skin::mix(PINK, [1.0; 3], 0.42), 1.3)), s if s.paper() => Some((s.of_tone(Tone::Edge), 2.0)), _ => None };
            if let Some((c, thick)) = line {
                let low = if self.skin == Skin::Doodle { 1.0 } else { 0.0 };
                let at = Box::new(tall.x + thick / 2.0, tall.y + thick / 2.0, tall.w - thick, tall.h - thick - low / 2.0);
                self.brush.SetColor(&colour(c, self.seen.get()));
                self.target.DrawRoundedRectangle(&round(at, (r - thick / 2.0).max(0.0)), &self.brush, thick as f32, None);
                if low > 0.0 { self.target.DrawRoundedRectangle(&round(Box { h: at.h - 0.5, ..at }, (r - thick / 2.0).max(0.0)), &self.brush, thick as f32, None); }
            }
            self.target.PopAxisAlignedClip();
        }
    }

    // ---------------------------------------------------------------- what stands on a page

    /// A fine line around a box, only on paper: around fields and cards.
    pub fn pen(&self, at: Box, round: f64, thick: f64) { if self.skin.paper() { let old = self.bar.replace(false); self.frame_in(self.skin.of_tone(Tone::Edge), thick, at, if self.skin == Skin::Window { 0.0 } else { round }); self.bar.set(old); } }
    fn frame_in(&self, c: Rgb, thick: f64, at: Box, round: f64) {
        let b = Box::new(at.x + thick / 2.0, at.y + thick / 2.0, at.w - thick, at.h - thick);
        let r = (round - thick / 2.0).max(0.0) as f32;
        unsafe { self.brush.SetColor(&colour(c, self.seen.get())); self.target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b.rect(), radiusX: r, radiusY: r }, &self.brush, thick as f32, None); }
    }

    /// The line around a button with words, and its raised edge on the grey look.
    pub fn raised(&self, at: Box, round: f64) {
        if self.skin == Skin::Window {
            let (x0, y0, x1, y1, k) = (at.x + 1.4, at.y + 1.4, at.x + at.w - 1.4, at.y + at.h - 1.4, 1.6);
            self.block(x0, y1 - k, x1, y1, DARK); self.block(x1 - k, y0, x1, y1, DARK);
            self.block(x0, y0, x1, y0 + k, [1.0; 3]); self.block(x0, y0, x0 + k, y1, [1.0; 3]);
        }
        self.pen(at, round, 1.4);
    }

    /// Keeps its round shape on every look.
    pub fn disc(&self, c: Rgb, a: f64, at: Box, round: f64) { let (c, a) = self.skin.tone(c, a, false, self.bar.get()); self.plain(c, a, at, round); }
    pub fn plain(&self, c: Rgb, a: f64, at: Box, round: f64) { unsafe { self.brush.SetColor(&colour(c, a * self.seen.get())); self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: at.rect(), radiusX: round as f32, radiusY: round as f32 }, &self.brush); } }
    fn ball(&self, x: f64, y: f64, r: f64, c: Rgb) { self.plain(c, 1.0, Box::new(x - r, y - r, 2.0 * r, 2.0 * r), r); }

    /// A track that is filled as far as `share`. `at`: its full width, and how much height it has. `ink`: a colour that means something.
    /// `live`: you can move it. `knob`: there is room for one on paper.
    pub fn slider(&self, at: Box, tall: f64, share: f64, ink: Option<Rgb>, held: bool, live: bool, knob: bool) {
        let (held, share) = (held && live, share.clamp(0.0, 1.0));
        let (far, mid) = (at.w * share, at.y + at.h / 2.0);
        let (edge, plain) = (self.skin.of_tone(Tone::Edge), ink.map(|c| self.skin.tone(c, 1.0, false, false).0));
        let clipped = |b: Box, r: f64, what: &dyn Fn()| { if let Ok(g) = unsafe { self.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: b.rect(), radiusX: r as f32, radiusY: r as f32 }) } { use windows::core::Interface; if let Ok(g) = g.cast() { self.within(&g, what); } } };
        match self.skin {
            Skin::Retro => {
                let th = (at.h - 2.0).min(tall.max(if live { 9.0 } else { 5.0 }));
                let b = Box::new(at.x + 0.8, mid - th / 2.0, (at.w - 1.6).max(0.0), th);
                let r = (th / 2.0).min(3.0);
                self.plain(self.skin.of_tone(Tone::Card), 1.0, b, r);
                match plain { Some(c) => self.inside(Box { x: at.x, w: far, ..b }, &|| self.plain(c, 1.0, b, r)), None => clipped(b, r, &|| self.dots(Box { x: at.x, w: far, ..b }, edge)) }
                self.frame_out(edge, 1.6, b, r);
                if !live { return; }
                let (bar, high) = (if held { 6.0 } else { 4.6 }, at.h.min(th + 6.0));
                self.plain(edge, 1.0, Box::new(at.x + (far - bar / 2.0).clamp(0.0, (at.w - bar).max(0.0)), mid - high / 2.0, bar, high), 1.0);
            }
            Skin::Window => {
                let p = |v: f64| (v * self.scale).round() / self.scale; // whole pixels, so that the edges are hard
                let (th, line) = (p(at.h.min((tall + 3.0).max(if live { 13.0 } else { 9.0 }))), p(1.2));
                let (x, y, lip) = (p(at.x), p(mid - th / 2.0), if live { line } else { 0.0 });
                self.block(x, y, x + at.w, y + th, edge);
                self.block(x + line, y + line, x + at.w - line, y + th - line, DARK);
                let (x0, room, top, high) = (line + lip, (at.w - 2.0 * line - lip).max(0.0), y + line + lip, (th - 2.0 * line - lip).max(0.0));
                self.block(x + x0, top, x + x0 + room, top + high, self.skin.of_tone(Tone::Field));
                let (c, gap, block, end) = (plain.unwrap_or(self.skin.of_tone(Tone::Blue)), p(1.6), p(if live { 7.0 } else { 4.0 }), x0 + room * share);
                let mut k = x0 + gap;
                while k < end - 0.5 { self.block(x + k, top + gap, x + k + block.min(end - k), top + high - gap, c); k += block + gap; }
            }
            Skin::Sticker => {
                let th = (at.h - 2.0).min(tall.max(if live { 9.0 } else { 6.0 }));
                let (b, r) = (Box::new(at.x + 0.8, mid - th / 2.0, (at.w - 1.6).max(0.0), th), th / 2.0);
                self.plain([1.0; 3], 1.0, b, r);
                match plain { Some(c) => self.inside(Box { x: at.x, w: far, ..b }, &|| self.plain(c, 1.0, b, r)), None => clipped(b, r, &|| self.stripes(Box { x: at.x, w: far, ..b })) }
                self.frame_out(edge, 1.6, b, r);
                if !live { return; }
                let k = if held { 7.2 } else { 6.2 };
                let x = at.x + far.clamp(k + 0.8, (at.w - k - 0.8).max(k + 0.8));
                self.ball(x, mid, k + 0.8, edge);
                self.ball(x, mid, k - 0.8, rgb(0xFFE9A3));
            }
            _ => {
                let th = (tall * if held { 1.45 } else { 1.0 }).min(at.h);
                let b = Box::new(at.x, mid - th / 2.0, at.w, th);
                self.fill([1.0; 3], 61.0 / 255.0, b, th / 2.0);
                let c = ink.unwrap_or([1.0; 3]);
                // the filled part ends straight, inside the rounded track
                if far > 0.5 { self.inside(Box { w: far, ..b }, &|| self.disc(c, 1.0, b, th / 2.0)); }
                if !self.skin.paper() { return; }
                self.frame_out(edge, 1.4, b, th / 2.0);
                if knob { self.ball(at.x + far.clamp(5.0, (at.w - 5.0).max(5.0)), mid, 5.4, plain.unwrap_or(edge)); }
            }
        }
    }
    /// Draws nothing outside the island.
    pub fn within_form(&self, f: Form, what: &dyn Fn()) { if let Ok(g) = self.shape_of(f) { self.within(&g, what); } }
    /// A ring of exactly this colour just inside the box.
    pub fn ring_of(&self, c: Rgb, thick: f64, at: Box) { self.frame_in(c, thick, at, at.w / 2.0); }
    /// A black label, cut a little crooked.
    pub fn tag(&self, at: Box) { let p = |x: f64, y: f64| (at.x + x / 100.0 * at.w, at.y + y / 20.0 * at.h); self.area(&[p(0.0, 2.0), p(60.0, 0.0), p(98.0, 1.5), p(100.0, 19.0), p(55.0, 20.0), p(2.0, 18.5)], INK); }

    /// A line with its middle on the box.
    fn frame_out(&self, c: Rgb, thick: f64, b: Box, r: f64) { unsafe { self.brush.SetColor(&colour(c, self.seen.get())); self.target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b.rect(), radiusX: r as f32, radiusY: r as f32 }, &self.brush, thick as f32, None); } }

    /// Every second spot in ink.
    fn dots(&self, at: Box, c: Rgb) {
        let n = paper::cell(self.scale);
        let px: Vec<u32> = (0..4 * n * n).map(|i| if (i % (2 * n) / n + i / (2 * n) / n) % 2 == 0 { paper::solid(c) } else { 0 }).collect();
        self.tiles(&px, 2 * n, 1.0 / self.scale, at);
    }
    /// Pink with paler stripes.
    fn stripes(&self, at: Box) {
        let n = (10.0 * self.scale).round() as usize * 2; // twice as fine, which keeps the slanted edges smooth
        let px: Vec<u32> = (0..n * n).map(|i| { let k = ((i % n + i / n) as f64 + 1.0) / n as f64 * 10.0; paper::solid(if k % 10.0 > 5.0 { rgb(0xFBC4D8) } else { rgb(0xF396B8) }) }).collect();
        self.tiles(&px, n, 10.0 / n as f64, at);
    }
    fn tiles(&self, px: &[u32], n: usize, k: f64, at: Box) {
        unsafe {
            let bytes = std::slice::from_raw_parts(px.as_ptr() as *const u8, px.len() * 4);
            let Ok(b) = self.bitmap(bytes, n as u32, n as u32, 96.0) else { return };
            let Ok(b) = self.target.CreateBitmapBrush(&b, None, None) else { return };
            b.SetExtendModeX(D2D1_EXTEND_MODE_WRAP); b.SetExtendModeY(D2D1_EXTEND_MODE_WRAP);
            b.SetInterpolationMode(if k * self.scale > 0.9 { D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR } else { D2D1_BITMAP_INTERPOLATION_MODE_LINEAR });
            b.SetOpacity(self.seen.get() as f32);
            b.SetTransform(&Matrix3x2 { M11: k as f32, M12: 0.0, M21: 0.0, M22: k as f32, M31: self.whole_pixel(at.x) as f32, M32: self.whole_pixel(at.y) as f32 });
            self.target.FillRectangle(&at.rect(), &b);
        }
    }

    // ---------------------------------------------------------------- the music page

    /// How round a cover is that is usually this round.
    pub fn cover_round(&self, usual: f64) -> f64 { match self.skin { Skin::Window => 0.0, Skin::Doodle if usual > 10.0 => 0.0, Skin::Retro | Skin::Sticker if usual > 10.0 => 8.0, _ => usual } }

    /// The cover's shape on the hand-drawn look, torn a little at the top.
    fn crooked(&self, at: Box, shake: f64, p: &[(f64, f64)]) -> Vec<(f64, f64)> { p.iter().enumerate().map(|(i, p)| (at.x + p.0 + shake * shaky(i as f64 * 71.0, self.turn), at.y + p.1 + shake * shaky(i as f64 * 71.0 + 33.0, self.turn + 2))).collect() }

    /// The large cover with everything that belongs to it.
    pub fn large_cover(&self, at: Box, p: &Page) {
        use windows::core::Interface;
        let (edge, r) = (self.skin.of_tone(Tone::Edge), self.cover_round(16.0));
        match self.skin {
            Skin::Doodle => {
                let way = self.crooked(at, 1.1, &[(2.0, 5.0), (43.0, 2.5), (48.0, 8.0), (55.0, 2.0), (102.0, 1.0), (101.0, 52.0), (103.0, 101.0), (50.0, 100.0), (1.5, 103.0), (3.0, 55.0)]);
                let Ok(g) = self.paths(&[way], true).and_then(|g| g.cast::<ID2D1Geometry>()) else { return };
                if self.large.is_some() { self.within(&g, &|| self.picture(self.large.as_ref(), at, 0.0)); }
                self.trace(&g, INK, 1.0, 3.0, true);
            }
            Skin::Retro | Skin::Sticker => {
                self.plain(self.skin.of_tone(Tone::Hard), 1.0, Box { x: at.x + 5.0, y: at.y + 5.0, ..at }, r);
                self.picture(self.large.as_ref(), at, r);
                self.frame_in(edge, 2.2, at, r);
                if self.skin == Skin::Sticker { self.cat(at.x + 14.0, at.y - 28.0, p.nod); }
            }
            Skin::Window => { self.picture(self.large.as_ref(), at, 0.0); self.frame_in(edge, 2.0, at, 0.0); }
            _ => self.picture(self.large.as_ref(), at, r),
        }
    }

    /// A cat behind the cover, with its paws over the edge.
    fn cat(&self, x: f64, y: f64, nod: f64) {
        let (edge, ink, white, thick) = (self.skin.of_tone(Tone::Edge), self.skin.of_tone(Tone::Text), [1.0; 3], 2.2);
        let low = y - 6.0 + nod;
        let g = |s: &str, dy: f64| self.drawing(s, (x, dy), 1.0);
        self.inside(Box::new(x, y - 6.0, 60.0, 35.0), &|| {
            if let Ok(f) = g("M9,26 C8,20 9,13 11,8 C12,5 14,5 16,7 L22,12 C27,11 33,11 38,12 L44,7 C46,5 48,5 49,8 C51,13 52,20 51,26 C50,36 42,41 30,41 C18,41 10,36 9,26 Z", low) { self.flood(&f, white, 1.0); self.trace(&f, edge, 1.0, thick, true); }
            for (s, c) in [("M38.4,13.1 L44.6,8 C46,7 47.2,7.2 47.9,8.8 C49.6,13 50.6,19 50,24 C44,25 39,21 38.4,13.1 Z", 0xFFD9A0), ("M13.4,14.6 C13.6,12.2 14,10.6 14.5,9.6 L19,13.2 C16.6,14 14.8,15.4 13.4,17 Z", 0xF9C4D9)] { if let Ok(f) = g(s, low) { self.flood(&f, rgb(c), 1.0); } }
            for cheek in [12.5, 40.0] { self.plain(rgb(0xFBC4D8), 1.0, Box::new(x + cheek, low + 25.5, 7.5, 5.0), 2.5); }
            if let Ok(f) = g("M19,23.4 C20.2,20.6 23.8,20.6 25,23.4 M35,23.4 C36.2,20.6 39.8,20.6 41,23.4", low) { self.trace(&f, ink, 1.0, 2.0, true); }
            if let Ok(f) = g("M26.5,27.6 C27.6,29.6 29.4,29.4 30,27.4 C30.6,29.4 32.4,29.6 33.5,27.6", low) { self.trace(&f, ink, 1.0, 1.6, true); }
            if let Ok(f) = g("M28.4,25.2 H31.6 L30,27.2 Z", low) { self.flood(&f, edge, 1.0); }
        });
        if let Ok(f) = g("M11,31 V28.4 C11,24.6 20,24.6 20,28.4 V31 C20,35 11,35 11,31 Z M40,31 V28.4 C40,24.6 49,24.6 49,28.4 V31 C49,35 40,35 40,31 Z", y) { self.flood(&f, white, 1.0); self.trace(&f, edge, 1.0, 2.0, true); }
    }

    /// What lies behind the three buttons of the song. `b`: the first of them.
    pub fn keys(&self, b: Box) {
        let (x, y) = (b.x, b.y - 3.0); // 42 high, with the buttons in the middle
        let (edge, hard) = (self.skin.of_tone(Tone::Edge), self.skin.of_tone(Tone::Hard));
        let both = |s: &str, c: Rgb, line: Rgb, thick: f64| if let Ok(g) = self.drawing(s, (x, y), 1.0) { self.flood(&g, c, 1.0); self.trace(&g, line, 1.0, thick, true); };
        match self.skin {
            Skin::Doodle => { let p = self.crooked(Box::new(x + 50.0, y, 42.0, 42.0), 1.2, &[(-6.0, 5.0), (46.0, 0.5), (48.0, 22.0), (45.0, 44.0), (-3.0, 46.0)]); self.area(&p, INK); }
            Skin::Retro => {
                both("M4,10 H40 V40 H4 Z M54,8 H96 V42 H54 Z M110,10 H146 V40 H110 Z", hard, hard, 4.0);
                both("M1,7 H35 V35 H1 Z M51,5 H91 V37 H51 Z M107,7 H141 V35 H107 Z", self.skin.of_tone(Tone::Card), edge, 2.2);
            }
            Skin::Sticker => for (kx, ky, w, h, r, c) in [(0.0, 5.0, 36.0, 32.0, 9.0, 0xFFE9A3), (50.0, 3.0, 42.0, 36.0, 11.0, 0xFBC4D8), (106.0, 5.0, 36.0, 32.0, 9.0, 0xC5EFB4)] {
                let at = Box::new(x + kx, y + ky, w, h);
                self.plain(hard, 1.0, Box { x: at.x + 2.0, y: at.y + 3.0, ..at }, r);
                self.plain(rgb(c), 1.0, at, r);
                self.frame_in(edge, 2.0, at, r);
            },
            Skin::Window => for (kx, ky, w, h) in [(0.0, 5.0, 36.0, 32.0), (50.0, 3.0, 42.0, 36.0), (106.0, 5.0, 36.0, 32.0)] {
                let (x0, y0, x1, y1) = (x + kx, y + ky, x + kx + w, y + ky + h);
                self.block(x0, y0, x1, y1, edge);
                self.block(x0 + 2.0, y0 + 2.0, x1 - 2.0, y1 - 2.0, DARK);
                self.area(&[(x0 + 2.0, y0 + 2.0), (x1 - 2.0, y0 + 2.0), (x1 - 4.0, y0 + 4.0), (x0 + 4.0, y0 + 4.0), (x0 + 4.0, y1 - 4.0), (x0 + 2.0, y1 - 2.0)], [1.0; 3]);
                self.block(x0 + 4.0, y0 + 4.0, x1 - 4.0, y1 - 4.0, self.skin.of_tone(Tone::Page));
            },
            _ => {}
        }
    }

    /// The part of the cream look's scroll bar that shows how far the song is.
    pub fn thumb_of(&self, share: f64, tall: f64) {
        if self.skin != Skin::Retro { return; }
        let (top, foot) = (BAR + 2.0 + 16.0 + 1.4, tall - 16.0 - 1.4 - 42.0);
        let x = self.wide / 2.0 + SCROLL.0;
        self.block(x, top + (foot - top) * share, x + SCROLL.1, top + (foot - top) * share + 42.0, self.skin.of_tone(Tone::Edge));
    }

    /// The black panel of the level meter under the cover.
    pub fn meter(&self, at: Box) { if self.skin == Skin::Window { self.block(at.x - 2.0, at.y - 2.0, at.x + at.w + 2.0, at.y + at.h + 2.0, self.skin.of_tone(Tone::Edge)); } }

    /// Words that glow like a bent glass tube. `light`: the colour round them, `reach`: how far it goes.
    pub fn glowing(&self, light: Rgb, reach: f64, what: &dyn Fn(Rgb)) {
        let on = self.lit[if light == CYAN { 1 } else if light == AMBER { 2 } else { 0 }];
        unsafe {
            let mut page = around(1.0, 0.0, 0.0);
            self.target.GetTransform(&mut page);
            // a soft light: the same words, faintly, in rings round where they are
            for (r, n, a) in [(0.10, 6, 0.085), (0.20, 9, 0.060), (0.31, 12, 0.034), (0.43, 14, 0.016)] { for i in 0..n {
                let t = (i as f64 + r * 3.0) / n as f64 * std::f64::consts::TAU;
                self.target.SetTransform(&(Matrix3x2 { M31: (r * reach * t.cos()) as f32, M32: (r * reach * t.sin()) as f32, ..around(1.0, 0.0, 0.0) } * page));
                self.dimmed(a * 0.9 * on, &|| what(light));
            } }
            self.target.SetTransform(&page);
        }
        what(crate::skin::mix(crate::skin::mix(light, rgb(0x30262C), 0.62), crate::skin::mix(light, [1.0; 3], 0.42), on));
    }
    /// The colour of a tube with the light on, when this look has tubes.
    pub fn tubes(&self) -> Option<[Rgb; 3]> { (self.skin == Skin::Neon).then_some([PINK, CYAN, AMBER]) }

    /// A drawing in the short way of writing it (M L H V C Q A Z, with points from its own corner), put at `at`, this large.
    pub fn drawing(&self, s: &str, at: (f64, f64), size: f64) -> Result<ID2D1PathGeometry> {
        let p = |x: f64, y: f64| v((at.0 + x * size, at.1 + y * size));
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let k = g.Open()?;
            let (mut open, mut now, mut start) = (false, (0.0, 0.0), (0.0, 0.0));
            for (c, n) in crate::dress::steps(s) {
                match c {
                    'M' => { if open { k.EndFigure(D2D1_FIGURE_END_OPEN); } (now, start, open) = ((n[0], n[1]), (n[0], n[1]), true); k.BeginFigure(p(n[0], n[1]), D2D1_FIGURE_BEGIN_FILLED); }
                    'Z' => { if open { k.EndFigure(D2D1_FIGURE_END_CLOSED); } (now, open) = (start, false); }
                    'C' => { k.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p(n[0], n[1]), point2: p(n[2], n[3]), point3: p(n[4], n[5]) }); now = (n[4], n[5]); }
                    'Q' => { k.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: p(n[0], n[1]), point2: p(n[2], n[3]) }); now = (n[2], n[3]); }
                    'A' => { k.AddArc(&D2D1_ARC_SEGMENT { point: p(n[5], n[6]), size: D2D_SIZE_F { width: (n[0] * size) as f32, height: (n[1] * size) as f32 }, rotationAngle: n[2] as f32, sweepDirection: if n[4] > 0.5 { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE }, arcSize: if n[3] > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } }); now = (n[5], n[6]); }
                    _ => { now = match c { 'H' => (n[0], now.1), 'V' => (now.0, n[0]), _ => (n[0], n[1]) }; k.AddLine(p(now.0, now.1)); }
                }
            }
            if open { k.EndFigure(D2D1_FIGURE_END_OPEN); }
            k.Close()?;
            Ok(g)
        }
    }

    /// The round button of a look.
    pub fn look_sign(&self, s: Skin, own: &[u8], at: Box, on: bool, over: bool) {
        if on || over { self.frame_out(if on { self.skin.tone([1.0; 3], 1.0, true, false).0 } else { [0.431, 0.431, 0.451] }, 1.9, Box::new(at.x + 0.95, at.y + 0.95, at.w - 1.9, at.h - 1.9), at.w / 2.0 - 0.95); }
        let (k, i) = ((at.w - 7.6) / 36.0, s.sign());
        let b = Box::new(at.x + 3.8, at.y + 3.8, 36.0 * k, 36.0 * k);
        self.plain(rgb(i.circle), 1.0, b, b.w / 2.0);
        self.frame_out(rgb(0x4A4A4E), k, Box::new(b.x + k / 2.0, b.y + k / 2.0, b.w - k, b.h - k), b.w / 2.0 - k / 2.0);
        if !own.is_empty() { return self.stamp(own, (own.len() as f64 / 4.0).sqrt().round() as u32, b); }
        if i.drawing.is_empty() { return; }
        if let Ok(g) = self.drawing(i.drawing, (b.x, b.y), k) { if i.filled { self.flood(&g, rgb(i.ink), 1.0); } else { self.trace(&g, rgb(i.ink), 1.0, 1.1 * k, true); } }
    }
}

/// The letters of a drawing and the numbers after each. More numbers than a letter takes repeat it.
pub fn steps(s: &str) -> Vec<(char, Vec<f64>)> {
    let (mut all, mut c, mut n) = (vec![], 'M', vec![]);
    let takes = |c: char| match c { 'H' | 'V' => 1, 'C' => 6, 'Q' => 4, 'A' => 7, 'Z' => 0, _ => 2 };
    for word in s.replace(',', " ").split_whitespace().flat_map(|w| { // a letter may touch its first number
        let mut v = vec![];
        let mut from = 0;
        for (i, ch) in w.char_indices() { if ch.is_ascii_alphabetic() { if i > from { v.push(&w[from..i]); } v.push(&w[i..i + 1]); from = i + 1; } }
        if from < w.len() { v.push(&w[from..]); }
        v.into_iter().map(String::from).collect::<Vec<_>>()
    }) {
        if let Ok(x) = word.parse::<f64>() { n.push(x); if n.len() == takes(c) { all.push((c, std::mem::take(&mut n))); if c == 'M' { c = 'L'; } } } else { c = word.chars().next().unwrap(); if c == 'Z' { all.push(('Z', vec![])); } }
    }
    all
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_read_step_by_step() {
        assert_eq!(steps("M9,10 L27,8.5 28.5,26 H3 Z M1 2"), vec![('M', vec![9.0, 10.0]), ('L', vec![27.0, 8.5]), ('L', vec![28.5, 26.0]), ('H', vec![3.0]), ('Z', vec![]), ('M', vec![1.0, 2.0])]);
        assert_eq!(steps("M-1.6,0 A1.6,1.6 0 1 0 1.6,0").len(), 2);
        for s in Skin::ALL { assert!(steps(s.sign().drawing).iter().all(|k| matches!(k.0, 'M' | 'L' | 'H' | 'V' | 'C' | 'Q' | 'A' | 'Z'))); }
    }

    #[test]
    fn out_is_away_from_the_island() {
        for (floats, whole) in [(false, true), (false, false), (true, true)] {
            let o = outline(700.0, Form { w: 640.0, h: 228.0, r: 30.0, ear: if floats { 0.0 } else { 14.0 } }, floats, whole);
            for i in 0..200 {
                let (p, n) = o.at(o.length * i as f64 / 200.0);
                assert!((n.0.hypot(n.1) - 1.0).abs() < 1e-6);
                // the middle of the island is never further on that way, except under the ears
                if p.1 > 15.0 { assert!(n.0 * (350.0 - p.0) + n.1 * (114.0 - p.1) < 0.0, "{p:?} {n:?}"); }
            }
            assert_eq!(o.open, !floats);
        }
    }
}
