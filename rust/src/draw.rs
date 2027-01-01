//! Draws the island into a picture and hands it to Windows. What moves often (bars, spectrum) is painted straight into the
//! picture, over a saved copy of what lies under it; the rest goes through Direct2D, only where something changed.
//! The closed island has a small picture of its own: the large one exists only while the island is open.

use crate::colour::{glow, Rgb};
use crate::page::{self, Page};
use crate::text::{Face, Fonts, Side, Style};
use crate::timers;
use crate::dress::{Form, Worn};
use crate::skin::Skin;
use std::cell::Cell;
use std::mem::ManuallyDrop;
use windows::core::{Interface, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::{Matrix3x2, Vector2};

pub const CLOSED: (f64, f64) = (292.0, 30.0);
pub const CLOSED_IDLE: f64 = 184.0;
pub const OPEN: (f64, f64) = (640.0, 228.0);
const CLOSED_ROOM: f64 = 364.0; // with the bell beside it, at its largest
/// The bell beside the closed island: how far from it, and how wide.
/// Room above the island when it is a pill with a shadow all around.
pub const ABOVE: f64 = 8.0;
/// As a pill the closed island is narrower.
pub fn slim(wide: f64) -> f64 { match wide as i32 { 184 => 126.0, 292 => 236.0, 262 => 224.0, 330 => 312.0, 410 => 380.0, 350 | 380 | 400 | 420 | 440 | 444 => wide - 20.0, _ => wide } }
pub const BELL: (f64, f64) = (14.0, 33.6);
/// Room around the island for its ears, its shadow and the little bounce when it grows.
const ROOM: (f64, f64) = (34.0, 34.0);
/// How long the thread of a message is.
pub const THREAD: f64 = 26.0;
pub const COVER: f64 = 20.0;
const BAR: (f64, f64) = (3.0, 2.2); // width, gap
pub const BARS: f64 = 4.0 * BAR.0 + 3.0 * BAR.1;
/// A fine spectrum and a wave are a little wider.
pub const WIDEST: f64 = 20.4;
fn widest(b: Box) -> Box { Box { x: b.x + b.w - WIDEST, w: WIDEST, ..b } }

/// How far something has faded in, and its size.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Fade { pub seen: f64, pub size: f64 }

pub struct Look { pub w: f64, pub h: f64, pub r: f64, pub ear: f64, pub pill: Fade, pub clock: Fade, pub idle: Fade, pub line: Fade, pub page: Fade, pub note: Fade, /** The volume, and the coding agents. */ pub level: Fade, pub agent: Fade, pub work: Fade, pub bell: Fade, pub bars: [f64; 4], pub fine: [f64; 16] }

/// The cover, ready to draw at both sizes, and its colours.
/// `glow`: the light fills the whole page.
pub struct Art { pub small: Vec<u8>, pub large: Vec<u8>, pub near: Rgb, pub far: Rgb, pub glow: bool }

/// How large a picture is needed, without the room around it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Room(pub f64, pub f64);
impl Room {
    /// For the closed island at its largest.
    pub const CLOSED: Self = Self(CLOSED_ROOM, 36.0);
    /// The same with room for a line of words, and the bell beside that.
    pub const WIDE: Self = Self(530.0, 40.0);
    /// The music with its words.
    pub const SINGS: Self = Self(590.0, 40.0);
    #[cfg(test)]
    const PAGE: Self = Self(OPEN.0, OPEN.1);
    pub fn holds(self, o: Self) -> bool { self.0 >= o.0 && self.1 >= o.1 }
    pub fn with(self, o: Self) -> Self { Self(self.0.max(o.0), self.1.max(o.1)) }
}

/// A part that is repainted for every beat: what lies under it, without the bars.
#[derive(Default)]
struct Strip { at: RECT, under: Vec<u32> }

#[derive(Clone, Copy)]
pub struct Box { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }
impl Box {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self { Self { x, y, w, h } }
    pub fn holds(&self, (x, y): (f64, f64)) -> bool { x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h }
    pub fn rect(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x as f32, top: self.y as f32, right: (self.x + self.w) as f32, bottom: (self.y + self.h) as f32 } }
}

pub struct Canvas {
    pub scale: f64,
    /// The window, in points.
    pub wide: f64,
    pub open: bool,
    pub room: Room,
    /// The page that is drawn now, in points.
    pub across: Cell<(f64, f64)>,
    /// The closed island's size: how many times as wide, and how much higher.
    pub closed: (f64, f64),
    /// How far down the island begins in the window. It is a pill, not a notch. Only a line is left of it.
    pub up: f64,
    pub floats: bool,
    pub dot: bool,
    /// How dark its shadow is.
    dark: f64,
    /// 0 while the island hides, 255 when it is there.
    pub veil: u8,
    pub size: SIZE,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pixels: *mut u32,
    pub factory: ID2D1Factory,
    pub target: ID2D1DCRenderTarget,
    pub brush: ID2D1SolidColorBrush,
    small: Option<ID2D1BitmapBrush>,
    pub large: Option<ID2D1BitmapBrush>,
    pub glow: Option<ID2D1Bitmap>,
    pub accent: Rgb,
    pub fonts: Option<Fonts>,
    /// How strongly things are drawn now, 0 to 1.
    pub seen: Cell<f64>,
    strips: [Strip; 2],
    /// The bars stand beside the name of another song.
    told: bool,
    /// How wide the closed island is with the music.
    music: f64,
    pub skin: Skin,
    /// What is drawn now stands on a title bar.
    pub bar: Cell<bool>,
    pub worn: Vec<Worn>,
    pub form: Form,
    /// Which of its drawings the hand-drawn look shows, how bright its tubes are, and the light round the one at the edge.
    pub turn: usize,
    pub lit: [f64; 3],
    pub halo_now: f64,
    /// The message on its thread: how far it has come down, its swing in degrees, and its size.
    pub hung: Option<(f64, f64, f64, f64)>,
    /// The glass lets through what is behind: how strong its colour is above and below.
    pub tint: Option<(f64, f64)>,
    /// How much of each pixel is island, from before the shadow was drawn.
    glass_edge: Vec<u8>,
    /// A band of light on its way across the glass: where, and how bright.
    pub glint: Option<(f64, f64)>,
    /// The music page is shown.
    home: bool,
    /// A bat hangs below the closed island.
    pub hangs: bool,
    /// The bars beside the song: bars, a fine spectrum, or a wave.
    pub bars_as: i64,
}

pub fn colour(c: Rgb, a: f64) -> D2D1_COLOR_F { D2D1_COLOR_F { r: c[0] as f32, g: c[1] as f32, b: c[2] as f32, a: a as f32 } }

/// Scales around a point.
pub fn around(size: f64, x: f64, y: f64) -> Matrix3x2 {
    let s = size as f32;
    Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: x as f32 * (1.0 - s), M32: y as f32 * (1.0 - s) }
}

impl Canvas {
    /// `words`: the closed island has something to write.
    pub fn new(scale: f64, room: Room, words: bool, art: Option<&Art>) -> Result<Self> { Self::below(scale, room, words, art, 0.0, Skin::Black) }
    /// The same with room above.
    pub fn below(scale: f64, room: Room, words: bool, art: Option<&Art>, up: f64, skin: Skin) -> Result<Self> { Self::made(scale, room, words || room.1 > 60.0, art, up, skin) }
    /// Without letters, for what flies around the island.
    pub fn bare(scale: f64, room: Room, up: f64) -> Result<Self> { Self::made(scale, room, false, None, up, Skin::Black) }
    fn made(scale: f64, room: Room, letters: bool, art: Option<&Art>, up: f64, skin: Skin) -> Result<Self> {
        unsafe {
            let open = room.1 > 60.0;
            let Room(w, h) = room;
            let (wide, high) = (w + 2.0 * ROOM.0, h + ROOM.1 + up);
            let size = SIZE { cx: (wide * scale).ceil() as i32, cy: (high * scale).ceil() as i32 };
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.cx, biHeight: -size.cy, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old = SelectObject(dc, bitmap.into());
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            // The processor paints this: waking the graphics card for it would cost more memory than all the rest.
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0 * scale as f32, dpiY: 96.0 * scale as f32, ..Default::default()
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&colour([1.0; 3], 1.0), None)?;
            let fonts = if letters { Some(Fonts::dressed(scale, skin)?) } else { None };
            let mut c = Self { scale, wide, open, room, across: Cell::new(OPEN), closed: (1.0, 0.0), up, floats: false, dot: false, dark: 0.4, veil: 255, size, dc, bitmap, old, pixels: bits as _, factory, target, brush, small: None, large: None, glow: None, accent: [1.0; 3], fonts, seen: Cell::new(1.0), strips: Default::default(), told: false, music: CLOSED.0, skin, bar: Cell::new(false), worn: vec![], form: Form::default(), turn: 0, lit: [1.0; 3], halo_now: crate::life::REST, tint: None, glass_edge: vec![], glint: None, home: false, hangs: false, hung: None, bars_as: 0 };
            c.set_art(art);
            Ok(c)
        }
    }

    /// Pixels across a cover that is so many points wide.
    pub fn across(points: f64, scale: f64) -> u32 { (points * scale).round() as u32 }

    pub fn set_art(&mut self, art: Option<&Art>) {
        (self.small, self.large, self.glow, self.accent) = (None, None, None, art.map_or([1.0; 3], |a| a.near));
        let Some(a) = art else { return };
        let brush = |px: &[u8], points: f64| {
            let n = Self::across(points, self.scale);
            self.bitmap(px, n, n, 96.0).and_then(|b| unsafe {
                let b = self.target.CreateBitmapBrush(&b, None, None)?;
                b.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
                Ok(b)
            }).ok()
        };
        let (small, large) = (brush(&a.small, COVER), if self.open { brush(&a.large, page::COVER.w) } else { None });
        (self.small, self.large) = (small, large);
        if !self.open || !a.glow { return; }
        let (w, h) = ((OPEN.0 * self.scale).round() as u32, (OPEN.1 * self.scale).round() as u32);
        self.glow = self.bitmap(&glow(a.near, a.far, w as usize, h as usize, self.scale), w, h, 96.0 * self.scale as f32).ok();
    }

    pub fn bitmap(&self, px: &[u8], w: u32, h: u32, dpi: f32) -> Result<ID2D1Bitmap> {
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: dpi, dpiY: dpi };
        unsafe { self.target.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as _), w * 4, &props) }
    }

    fn begin(&self) -> Result<()> {
        unsafe { self.target.BindDC(self.dc, &RECT { left: 0, top: 0, right: self.size.cx, bottom: self.size.cy })?; self.target.BeginDraw(); self.target.SetTransform(&self.base()); }
        Ok(())
    }

    pub fn base(&self) -> Matrix3x2 { Matrix3x2 { M32: self.up as f32, ..around(1.0, 0.0, 0.0) } }

    fn end(&self) -> Result<()> { unsafe { self.target.EndDraw(None, None)?; let _ = GdiFlush(); } Ok(()) }

    /// Where the page's left edge is in the window.
    pub fn left(&self) -> f64 { (self.wide - self.across.get().0) / 2.0 }

    /// The same on a whole pixel, as the shape's own side is.
    pub fn edge(&self) -> f64 { self.whole_pixel(self.left()) }

    pub fn whole_pixel(&self, x: f64) -> f64 { (x * self.scale).round() / self.scale }

    /// The colour you chose, or the music's.
    pub fn accent_or(&self, tone: Option<Rgb>) -> Rgb { tone.unwrap_or(crate::timers::BLUE) }

    /// Draws paler than usual.
    pub fn dimmed(&self, to: f64, what: &dyn Fn()) { let old = self.seen.replace(self.seen.get() * to); what(); self.seen.set(old); }

    /// Paler as a whole: what is behind shows through the back and the words alike.
    pub fn as_one(&self, seen: f64, what: &dyn Fn()) {
        if seen == 1.0 { return what(); }
        let layer = D2D1_LAYER_PARAMETERS { contentBounds: D2D_RECT_F { left: f32::MIN, top: f32::MIN, right: f32::MAX, bottom: f32::MAX }, maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: around(1.0, 0.0, 0.0), opacity: seen as f32, ..Default::default() };
        unsafe { self.target.PushLayer(&layer, None); }
        what();
        unsafe { self.target.PopLayer(); }
    }

    /// Things that change size do so around their own middle, on top of whatever size the page has.
    pub fn sized(&self, at: Box, size: f64, what: &dyn Fn()) {
        if size == 1.0 { return what(); }
        unsafe {
            let mut page = around(1.0, 0.0, 0.0);
            self.target.GetTransform(&mut page);
            self.target.SetTransform(&(around(size, at.x + at.w / 2.0, at.y + at.h / 2.0) * page));
            what();
            self.target.SetTransform(&page);
        }
    }

    /// A page that comes in: paler, and a little lower.
    pub fn coming(&self, seen: f64, low: f64, what: &dyn Fn()) {
        if seen >= 1.0 { return what(); }
        unsafe {
            let (mut page, plain) = (around(1.0, 0.0, 0.0), around(1.0, 0.0, 0.0));
            self.target.GetTransform(&mut page);
            let layer = D2D1_LAYER_PARAMETERS { contentBounds: Box::new(0.0, 0.0, self.wide, self.across.get().1).rect(), maskTransform: plain, opacity: seen.max(0.0) as f32, ..Default::default() };
            self.target.PushLayer(&layer, None);
            self.target.SetTransform(&(Matrix3x2 { M32: low as f32, ..plain } * page));
            what();
            self.target.SetTransform(&page);
            self.target.PopLayer();
        }
    }

    /// Turned around the middle of this box, in degrees.
    pub fn turned(&self, at: Box, degrees: f64, what: &dyn Fn()) {
        let (s, k) = degrees.to_radians().sin_cos();
        let (x, y) = (at.x + at.w / 2.0, at.y + at.h / 2.0);
        unsafe {
            let mut page = around(1.0, 0.0, 0.0);
            self.target.GetTransform(&mut page);
            self.target.SetTransform(&(Matrix3x2 { M11: k as f32, M12: s as f32, M21: -s as f32, M22: k as f32, M31: (x - k * x + s * y) as f32, M32: (y - s * x - k * y) as f32 } * page));
            what();
            self.target.SetTransform(&page);
        }
    }

    /// Draws nothing outside this box.
    pub fn inside(&self, at: Box, what: &dyn Fn()) {
        unsafe { self.target.PushAxisAlignedClip(&at.rect(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE); }
        what();
        unsafe { self.target.PopAxisAlignedClip(); }
    }

    fn blend(&self, stops: &[(f32, Rgb, f64)]) -> Result<ID2D1GradientStopCollection> {
        let stops: Vec<_> = stops.iter().map(|s| D2D1_GRADIENT_STOP { position: s.0, color: colour(s.1, s.2 * self.seen.get()) }).collect();
        unsafe { self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
    }

    pub fn along(&self, from: (f64, f64), to: (f64, f64), stops: &[(f32, Rgb, f64)]) -> Result<ID2D1LinearGradientBrush> {
        let p = |p: (f64, f64)| Vector2 { X: p.0 as f32, Y: p.1 as f32 };
        unsafe { self.target.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: p(from), endPoint: p(to) }, None, &self.blend(stops)?) }
    }

    /// What is behind, from the top of the box to its bottom, from so much to so much.
    pub fn veil_down(&self, at: Box, from: f64, to: f64) { if to > from { self.end_in(at, (0.0, at.y), (0.0, at.y + at.h), to) } else { self.end_in(at, (0.0, at.y + at.h), (0.0, at.y), from) } }

    /// What is behind comes through towards the bottom of the box.
    pub fn shade(&self, at: Box, most: f64) { self.end_in(at, (0.0, at.y), (0.0, at.y + at.h), most); }

    /// The same towards one side: there is more over there.
    pub fn shade_side(&self, at: Box, left: bool) {
        let (from, to) = if left { (at.x + at.w, at.x) } else { (at.x, at.x + at.w) };
        self.end_in(at, (from, 0.0), (to, 0.0), 1.0);
    }

    /// The colour of a line or of words in this look.
    pub fn ink(&self, c: Rgb, a: f64) { let (c, a) = self.skin.tone(c, a, true, self.bar.get()); unsafe { self.brush.SetColor(&colour(c, a * self.seen.get())); } }

    /// The line around a rounded box, this thick, with its middle on the box.
    pub fn line(&self, c: Rgb, a: f64, thick: f64, at: Box, round: f64) {
        unsafe { self.ink(c, a); self.target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: at.rect(), radiusX: round as f32, radiusY: round as f32 }, &self.brush, thick as f32, None); }
    }

    /// A white shape with straight sides and a thin black line around it.
    pub fn corners(&self, points: &[(f64, f64)], thick: f64) {
        let p = |p: &(f64, f64)| Vector2 { X: p.0 as f32, Y: p.1 as f32 };
        let _ = (|| -> Result<()> { unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(p(&points[0]), D2D1_FIGURE_BEGIN_FILLED);
            for q in &points[1..] { s.AddLine(p(q)); }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            self.ink([1.0; 3], 1.0);
            self.target.FillGeometry(&g, &self.brush, None);
            self.ink([0.0; 3], 1.0);
            self.target.DrawGeometry(&g, &self.brush, thick as f32, None);
            Ok(())
        } })();
    }

    /// A picture that fills a rounded box.
    pub fn film(&self, px: &[u8], w: u32, h: u32, at: Box, round: f64) {
        let Ok(b) = self.bitmap(px, w, h, 96.0) else { return };
        unsafe {
            let Ok(b) = self.target.CreateBitmapBrush(&b, None, None) else { return };
            b.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            b.SetOpacity(self.seen.get() as f32);
            b.SetTransform(&Matrix3x2 { M11: (at.w / w as f64) as f32, M12: 0.0, M21: 0.0, M22: (at.h / h as f64) as f32, M31: at.x as f32, M32: at.y as f32 });
            self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: at.rect(), radiusX: round as f32, radiusY: round as f32 }, &b);
        }
    }

    /// A round spot in many colours.
    pub fn rainbow(&self, at: Box) {
        let stops = [(0.0, [1.0, 0.216, 0.373], 1.0), (0.35, [1.0, 0.624, 0.039], 1.0), (0.65, [0.188, 0.82, 0.345], 1.0), (1.0, [0.039, 0.518, 1.0], 1.0)];
        let r = (at.w / 2.0) as f32;
        if let Ok(b) = self.along((at.x, at.y), (at.x + at.w, at.y + at.h), &stops) { unsafe { self.target.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: at.x as f32 + r, Y: at.y as f32 + r }, radiusX: r, radiusY: r }, &b); } }
    }

    /// A soft light around the cover, for when the light over the whole page is off.
    pub fn halo(&self, at: Box) {
        let (r, p) = ((at.w / 2.0) as f32, Vector2 { X: (at.x + at.w / 2.0) as f32, Y: (at.y + at.h / 2.0) as f32 });
        let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: p, radiusX: r, radiusY: r, ..Default::default() };
        let Ok(stops) = self.blend(&[(0.0, self.accent, 0.345), (1.0, [0.0; 3], 0.0)]) else { return };
        unsafe { if let Ok(b) = self.target.CreateRadialGradientBrush(&props, None, &stops) { self.target.FillEllipse(&D2D1_ELLIPSE { point: p, radiusX: r, radiusY: r }, &b); } }
    }

    /// A ring that shows a share of a whole, from the top round to the right. `pale`: how strong the rest of it is.
    pub fn ring(&self, x: f64, y: f64, r: f64, share: f64, ink: Rgb, pale: f64) { self.arc((x, y, r), 0.0, 1.0, 2.5, (ink, pale), false); self.arc((x, y, r), 0.0, share, 2.5, (ink, 1.0), true); }

    /// A part of a circle, from so many degrees after the top.
    pub fn arc(&self, (x, y, r): (f64, f64, f64), from: f64, share: f64, thick: f64, (ink, seen): (Rgb, f64), ends: bool) {
        if share <= 0.001 { return; }
        self.ink(ink, seen);
        if share >= 0.9999 { return unsafe { self.target.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x as f32, Y: y as f32 }, radiusX: r as f32, radiusY: r as f32 }, &self.brush, thick as f32, None) }; }
        let p = |turn: f64| { let a = (from / 360.0 + turn) * std::f64::consts::TAU; Vector2 { X: (x + r * a.sin()) as f32, Y: (y - r * a.cos()) as f32 } };
        let _ = (|| -> Result<()> { unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(p(0.0), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddArc(&D2D1_ARC_SEGMENT { point: p(share), size: D2D_SIZE_F { width: r as f32, height: r as f32 }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: if share > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
            s.Close()?;
            self.target.DrawGeometry(&g, &self.brush, thick as f32, self.caps(ends)?.as_ref());
            Ok(())
        } })();
    }
    pub fn caps(&self, round: bool) -> Result<Option<ID2D1StrokeStyle>> {
        if !round { return Ok(None); }
        unsafe { self.factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, ..Default::default() }, None).map(Some) }
    }

    /// A white line through these points.
    pub fn stroke(&self, points: &[(f64, f64)], thick: f64) {
        let p = |p: &(f64, f64)| Vector2 { X: p.0 as f32, Y: p.1 as f32 };
        let _ = (|| -> Result<()> { unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(p(&points[0]), D2D1_FIGURE_BEGIN_HOLLOW);
            for q in &points[1..] { s.AddLine(p(q)); }
            s.EndFigure(D2D1_FIGURE_END_OPEN);
            s.Close()?;
            self.ink([1.0; 3], 1.0);
            self.target.DrawGeometry(&g, &self.brush, thick as f32, self.caps(true)?.as_ref());
            Ok(())
        } })();
    }

    /// A line one point wide just inside a rounded box.
    pub fn outline(&self, c: Rgb, at: Box, round: f64) {
        let b = Box::new(at.x + 0.5, at.y + 0.5, at.w - 1.0, at.h - 1.0);
        unsafe {
            self.ink(c, 1.0);
            self.target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b.rect(), radiusX: round as f32 - 0.5, radiusY: round as f32 - 0.5 }, &self.brush, 1.0, None);
        }
    }

    /// The black island hanging from the screen's edge, with a small ear on each side (BuildShape in the C# island).
    /// As a pill it is round all over.
    fn shape(&self, look: &Look) -> Result<ID2D1Geometry> { self.shape_of(Form::of(look)) }
    pub fn shape_of(&self, look: Form) -> Result<ID2D1Geometry> {
        let (w, h) = (look.w, look.h);
        let r = look.r.min(h.min(w / 2.0)).max(0.0);
        let ear = look.ear.min(h * 0.5).max(0.0);
        // at rest its sides stand on whole pixels, so that they are sharp
        let snap = |x: f64| if w.fract() == 0.0 { self.whole_pixel(x) } else { x };
        let (x0, x1) = (snap((self.wide - w) / 2.0), snap((self.wide + w) / 2.0));
        let p = |x: f64, y: f64| Vector2 { X: x as f32, Y: y as f32 };
        let low = ear.max(h - r);
        unsafe {
            if self.floats { let r = r.min(h / 2.0) as f32; return self.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: Box::new(x0, 0.0, x1 - x0, h).rect(), radiusX: r, radiusY: r })?.cast(); }
            let g = self.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(p(x0 - ear, 0.0), D2D1_FIGURE_BEGIN_FILLED);
            s.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: p(x0, 0.0), point2: p(x0, ear) });
            s.AddLine(p(x0, low));
            let arc = |to| D2D1_ARC_SEGMENT { point: to, size: D2D_SIZE_F { width: r as f32, height: r as f32 }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL };
            s.AddArc(&arc(p(x0 + r, h)));
            s.AddLine(p(x1 - r, h));
            s.AddArc(&arc(p(x1, low)));
            s.AddLine(p(x1, ear));
            s.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: p(x1, 0.0), point2: p(x1 + ear, 0.0) });
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            g.cast()
        }
    }

    /// Everything: the shape, its shadow and what is on it.
    pub fn whole(&mut self, look: &Look, page: &Page) -> Result<()> {
        self.told = matches!(page.passed, Some(crate::front::Passing::Song));
        if look.pill.seen > 0.004 { self.told = false; }
        // the cover and the bars stay at its ends while it makes room for the words
        let (small, large) = (self.slim(CLOSED.0) * self.closed.0, self.slim(crate::front::SINGS) * self.closed.0);
        self.dark = 0.4 - 0.25 * look.line.seen;
        self.music = if look.pill == FULL { look.w.clamp(small, large) } else if page.sings() { large } else { small };
        self.across.set(page.size());
        self.begin()?;
        self.form = Form::of(look);
        let shape = self.shape(look)?;
        unsafe {
            self.target.Clear(None);
            self.hard_shade(&shape);
            self.ground(Some(&shape), Box::new(0.0, 0.0, 0.0, 0.0));
            if look.bell.seen > 0.004 {
                let b = self.bell(look.w, look.h);
                self.dimmed(look.bell.seen, &|| self.bubble_back(b));
            }
        }
        if self.hung.is_some() { self.thread(look, false, &|c, body| c.ground_of(body)); }
        self.end()?;
        if !self.skin.titled() || self.dot { self.shadow(); }
        if self.tint.is_some() { self.see_through(look); }
        self.begin()?;
        self.home = self.open && page.tab == page::Tab::Home && !page.asks();
        self.rim(&shape, self.home);
        if let Some((x, seen)) = self.glint { self.within(&shape, &|| self.sweep(x, seen, look.h)); }
        self.faded(look.line, &shape, true, |c| crate::ghost::line(c, page));
        self.faded(look.pill, &shape, false, |c| { c.pill(page); if look.pill != FULL { c.soft_bars(c.pill_bars(), look) } });
        if let Some(f) = &self.fonts { self.faded(look.clock, &shape, false, |c| c.clock(f, page)); self.faded(look.idle, &shape, false, |c| c.idle(f, page)); self.faded(look.level, &shape, false, |c| c.level(f, page)); self.faded(look.agent, &shape, false, |c| c.agent(f, page)); self.faded(look.work, &shape, false, |c| c.work(f, page)); if self.told && look.level.seen > 0.004 && look.level != FULL { self.faded(look.level, &shape, false, |c| c.soft_bars(c.pill_bars(), look)); } }
        if let Some(f) = self.fonts.as_ref().filter(|_| look.bell.seen > 0.004 && !self.dot) {
            self.dimmed(look.bell.seen, &|| crate::front::bubble(self, f, page, self.bell(look.w, look.h)));
        }
        let rests = look.page == FULL && page.come >= 1.0;
        if self.open {
            // a page larger than the island is now stays inside it
            let small = look.w < page.size().0 - 0.5 || look.h < page.size().1 - 0.5;
            self.faded(look.page, &shape, small, |c| page::draw(c, page, (!rests).then_some(look)));
            self.across.set(OPEN);
            if self.hung.is_some() { self.thread(look, true, &|c, body| {
                if c.skin.fabric() { c.rim(body, false); }
                c.within(body, &|| c.dimmed(look.note.seen, &|| page::tells(c, page)));
            }); } else if self.fonts.is_some() { self.faded(look.note, &shape, false, |c| page::tells(c, page)); }
            self.across.set(page.size());
        }
        self.end()?;
        // at rest the bars are painted by hand from now on
        self.strips = Default::default();
        if look.pill == FULL || self.told && look.level == FULL { self.strips[0] = self.lift(widest(self.pill_bars())); }
        if rests && page.has_bars() { self.strips[0] = self.lift(widest(self.page_bars())); if page.spires() { self.strips[1] = self.lift(self.spectrum()); } }
        self.beat(look);
        Ok(())
    }

    /// Draws on the message below the island: turned around the point where its thread is tied, with its own corner at the top.
    fn thread(&self, look: &Look, tie: bool, what: &dyn Fn(&Self, &ID2D1Geometry)) {
        let Some((t, turned, wide, high)) = self.hung else { return };
        let (k, cx, tied) = (t.clamp(0.0, 1.0), self.wide / 2.0, look.h.max(0.0));
        let (w, h) = (40.0 + (wide - 40.0) * k, 14.0 + (high - 14.0) * k);
        let y = tied - h + (THREAD + h) * t;
        unsafe {
            let (s, c) = turned.to_radians().sin_cos();
            let (s, c) = (s as f32, c as f32);
            let (x0, y0) = (cx as f32, tied as f32);
            let turn = Matrix3x2 { M11: c, M12: s, M21: -s, M22: c, M31: x0 - x0 * c + y0 * s, M32: y0 - x0 * s - y0 * c };
            self.target.SetTransform(&(turn * self.base()));
            self.brush.SetColor(&colour(crate::skin::rgb(0xE4E7EE), if tie && self.skin.fabric() { self.seen.get() } else { 0.0 }));
            self.target.DrawLine(Vector2 { X: x0, Y: y0 - 1.0 }, Vector2 { X: x0, Y: (y as f32).max(y0) }, &self.brush, 1.2, None);
            let low = Matrix3x2 { M32: y as f32, ..around(1.0, 0.0, 0.0) };
            self.target.SetTransform(&(low * turn * self.base()));
            let r = (h / 2.0).min(30.0) as f32;
            if let Ok(g) = self.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: Box::new(cx - w / 2.0, 0.0, w, h).rect(), radiusX: r, radiusY: r }) { if let Ok(g) = g.cast::<ID2D1Geometry>() { what(self, &g); } }
            self.target.SetTransform(&self.base());
        }
    }

    /// Draws with a fade and a size, never outside the island.
    fn faded(&self, fade: Fade, shape: &ID2D1Geometry, inside: bool, what: impl FnOnce(&Self)) {
        if fade.seen < 0.004 { return; }
        if fade == FULL && !inside { return what(self); }
        unsafe {
            let mut layer = D2D1_LAYER_PARAMETERS {
                contentBounds: D2D_RECT_F { left: 0.0, top: 0.0, right: self.wide as f32, bottom: 9999.0 },
                geometricMask: ManuallyDrop::new(shape.cast().ok()), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: around(1.0, 0.0, 0.0), opacity: fade.seen.clamp(0.0, 1.0) as f32, ..Default::default()
            };
            self.target.PushLayer(&layer, None);
            ManuallyDrop::drop(&mut layer.geometricMask);
            self.target.SetTransform(&(around(fade.size, self.wide / 2.0, 0.0) * self.base()));
            what(self);
            self.target.SetTransform(&self.base());
            self.target.PopLayer();
        }
    }

    /// Where the bubble is, beside an island of this size.
    pub fn bell(&self, w: f64, h: f64) -> Box {
        if self.dot { return Box::new(self.whole_pixel((self.wide + w) / 2.0 + 5.0), 0.0, 6.0, 6.0); }
        let h = h.min(CLOSED.1 + self.closed.1);
        if self.floats { return Box::new(self.whole_pixel((self.wide + w) / 2.0 + 7.0), 0.0, h, h); }
        Box::new(self.whole_pixel((self.wide + w) / 2.0 + BELL.0), 0.0, self.whole_pixel(h + 3.6), h) }

    /// Where a line this wide begins, how wide it is now, and how much lower its middle is.
    fn line_at(&self, wide: f64) -> (f64, f64, f64) { let w = self.slim(wide) * self.closed.0; (self.whole_pixel((self.wide - w) / 2.0), w, self.closed.1 / 2.0) }
    fn slim(&self, wide: f64) -> f64 { if self.floats { slim(wide) } else { wide } }
    /// A job is a little higher than the rest as a notch, and as high as they are as a pill.
    fn work_at(&self) -> (f64, f64, f64) { let (x, w, low) = self.line_at(crate::front::WORK.0); (x, w, if self.floats { low - 1.0 } else { low }) }
    fn work(&self, f: &Fonts, page: &Page) { let (x, w, low) = self.work_at(); crate::front::work(self, f, page, x, w, low); }
    fn level(&self, f: &Fonts, page: &Page) { let (x, w, low) = self.line_at(page.passed.as_ref().map_or(crate::front::LEVEL, |p| p.size()).0); crate::front::level(self, f, page, x, w, low); }
    fn agent(&self, f: &Fonts, page: &Page) { let (x, w, low) = self.line_at(page.agents.pill.as_ref().map_or(0.0, crate::asks::wide)); crate::asks::line(self, f, page, x, w, low); }

    fn clock(&self, f: &Fonts, page: &Page) {
        let (k, more) = self.closed;
        timers::pill(self, f, page, self.whole_pixel((self.wide - self.slim(timers::PILL.0) * k) / 2.0), self.slim(timers::PILL.0) * k, more / 2.0);
    }

    /// The time, on an island with nothing going on.
    fn idle(&self, f: &Fonts, page: &Page) {
        let (style, ink) = if page.set.get(crate::settings::Item::Idle) == 1 { page.clock_style(12.5, Side::Middle) } else { (Style { face: Face::Text, size: 12.5, weight: 600, side: Side::Middle }, crate::colour::WHITE) };
        // on paper the closed island writes with the usual ink
        let ink = if self.skin.paper() && page.set.get(crate::settings::Item::ClockColour) == 0 { crate::colour::WHITE } else { ink };
        let wide = self.slim(page.idle_wide()) * self.closed.0 - 28.0;
        let at = Box::new((self.wide - wide) / 2.0, 6.4 + self.closed.1 / 2.0, wide, 16.8);
        if self.skin == Skin::Neon && page.set.get(crate::settings::Item::Idle) == 1 { self.glowing(ink, 9.0, &|k| { let _ = f.write(self, &page.idle, style, k, at); }); } else { let _ = f.write(self, &page.idle, style, ink, at); }
    }

    /// A part of the closed island again. `b` from its left edge, as it is at its usual size.
    fn closed_part(&mut self, wide: f64, b: Box, what: impl FnOnce(&Self, &Fonts)) -> Result<RECT> {
        let (x, _, low) = self.line_at(wide);
        self.part(Box { x: x + b.x - self.left(), y: b.y + low, ..b }, |c| if let Some(f) = &c.fonts { what(c, f) })
    }

    /// What counts on the closed island: a second has passed, or the volume moved on.
    pub fn clock_again(&mut self, page: &Page) -> Result<RECT> {
        use crate::front::{Mode, Shut, LEVEL};
        let (k, more) = self.closed;
        let (w, h) = page.shut.usual(page);
        // its corners are round above as well
        let inner = if self.floats { Box::new(8.0, 5.0 - more / 2.0, self.slim(w) * k - 16.0, CLOSED.1 + more - 10.0) } else { Box::new(8.0, 2.0 - more / 2.0, w * k - 16.0, h + more - 5.0) };
        match page.shut {
            Shut::Nothing => self.closed_part(w, inner, |c, f| c.idle(f, page)),
            Shut::On(Mode::Timer) => self.closed_part(w, inner, |c, f| c.clock(f, page)),
            Shut::On(Mode::Job | Mode::Load) => self.closed_part(w, inner, |c, f| c.work(f, page)),
            Shut::Level => self.closed_part(LEVEL.0, inner, |c, f| c.level(f, page)),
            _ => self.closed_part(w, inner, |c, f| c.agent(f, page)),
        }
    }

    /// The agent's sign has turned a little.
    pub fn sign_again(&mut self, page: &Page) -> Result<RECT> {
        let w = page.shut.usual(page).0;
        let (x, _, low) = self.line_at(w);
        self.closed_part(w, crate::asks::SIGN, |c, f| crate::asks::sign_again(c, f, page, x, low))
    }

    /// The ring of a job or a download has turned a little.
    pub fn ring_again(&mut self, page: &Page) -> Result<RECT> {
        let (x, _, low) = self.work_at();
        self.closed_part(crate::front::WORK.0, Box::new(8.8, if self.floats { 5.0 } else { 6.0 }, 22.4, 22.0), |c, _| crate::senses::ring(c, page, page.working.as_ref(), x + 20.0, 17.0 + low))
    }

    /// The ring in the bubble moved on.
    pub fn bubble_again(&mut self, page: &Page, w: f64, h: f64) -> Result<RECT> {
        let b = self.bell(w, h);
        self.part(Box::new(b.x + b.w / 2.0 - 11.0 - self.left(), b.h / 2.0 - 11.0, 22.0, 22.0), |c| if let Some(f) = &c.fonts { crate::front::bubble(c, f, page, b) })
    }

    /// The small cover again, this large.
    pub fn small_cover(&self, at: Box) { let k = at.w / COVER; let b = Box::new(at.x - (COVER - at.w) / 2.0, at.y - (COVER - at.h) / 2.0, COVER, COVER); let r = self.cover_round(5.0) / k; self.sized(b, k, &|| self.picture(self.small.as_ref(), b, r)); }

    /// The bars and the spectrum while the page fades, when they are not painted by hand.
    pub fn soft(&self, look: &Look, spires: bool) {
        self.soft_bars(self.page_bars(), look);
        if spires { for b in Self::spires(self.spectrum(), look) { self.plain(self.accent, 0.85, b, b.w / 2.0); } }
    }

    /// The closed island's cover. The bars are not part of it.
    fn pill(&self, page: &Page) {
        if let Some(f) = self.fonts.as_ref().filter(|_| page.sings()) { self.words(f, page); }
        let at = Box::new((self.wide - self.music) / 2.0 + 12.0, (CLOSED.1 + self.closed.1 - COVER) / 2.0, COVER, COVER);
        self.picture(self.small.as_ref(), at, self.cover_round(5.0));
        self.pen(at, 5.0, 1.4);
    }

    fn words(&self, f: &Fonts, page: &Page) {
        let k = page.slid();
        let b = Box::new((self.wide - self.music) / 2.0 + 42.0, (CLOSED.1 + self.closed.1) / 2.0 - 8.0 + 7.0 * (1.0 - k), self.music - 90.0, 16.0);
        if b.w > 20.0 { self.dimmed(k, &|| { let _ = f.write(self, &page.line, Style { face: Face::Text, size: 12.0, weight: 600, side: Side::Middle }, crate::colour::WHITE, b); }); }
    }
    /// The line of the song on the closed island again.
    pub fn words_again(&mut self, page: &Page) -> Result<RECT> {
        let b = Box::new((self.wide - self.music) / 2.0 + 41.0 - self.left(), 2.0, self.music - 88.0, CLOSED.1 + self.closed.1 - 4.0);
        self.part(b, |c| if let Some(f) = &c.fonts { c.words(f, page) })
    }

    pub fn fill(&self, c: Rgb, a: f64, at: Box, round: f64) {
        if matches!(self.skin, Skin::Black | Skin::Ink) { return self.plain(c, a, at, round); }
        let (k, b) = self.skin.tone(c, a, false, self.bar.get());
        // a round mark stays round on the look with square corners
        let round = if self.skin == Skin::Window && !(at.w == at.h && at.w <= 20.0) { 0.0 } else { round };
        self.plain(k, b, at, round);
        if !self.skin.paper() { return; }
        // on paper a card has a line around it, and so does a button with words
        let card = a == 1.0 && c == crate::options::CARD && at.h > 24.0;
        let button = (round - at.h / 2.0).abs() < 0.01 || self.skin == Skin::Window;
        let button = button && (20.0..=40.0).contains(&at.h) && at.w > at.h * 1.12 && !card && self.skin.button(c, a);
        if card { self.pen(at, round, 1.6); } else if button { self.raised(at, round); }
    }

    /// A ring of this thickness, just inside the box.
    /// With hard edges, for the dots of a picture.
    pub fn square(&self, c: Rgb, at: Box) { unsafe { self.ink(c, 1.0); self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED); self.target.FillRectangle(&at.rect(), &self.brush); self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE); } }

    pub fn circle(&self, c: Rgb, thick: f64, at: Box) {
        let r = ((at.w - thick) / 2.0) as f32;
        unsafe {
            self.ink(c, 1.0);
            self.target.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: (at.x + at.w / 2.0) as f32, Y: (at.y + at.h / 2.0) as f32 }, radiusX: r, radiusY: r }, &self.brush, thick as f32, None);
        }
    }

    /// A line of this thickness just inside a rounded box.
    pub fn frame(&self, c: Rgb, thick: f64, at: Box, round: f64) {
        let (b, r) = (Box::new(at.x + thick / 2.0, at.y + thick / 2.0, at.w - thick, at.h - thick), (round - thick / 2.0) as f32);
        unsafe { self.ink(c, 1.0); self.target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b.rect(), radiusX: r, radiusY: r }, &self.brush, thick as f32, None); }
    }

    /// A dashed line just inside a rounded box.
    pub fn dashed(&self, c: Rgb, at: Box, round: f64) {
        const WIDE: f64 = 1.5;
        let b = Box::new(at.x + WIDE / 2.0, at.y + WIDE / 2.0, at.w - WIDE, at.h - WIDE);
        unsafe {
            let Ok(dashes) = self.factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { dashStyle: D2D1_DASH_STYLE_CUSTOM, miterLimit: 10.0, ..Default::default() }, Some(&[4.0, 3.0])) else { return };
            // on paper a line has to be darker than what it is laid on
            if c == crate::timers::BUTTON && self.skin.paper() { self.brush.SetColor(&colour(self.skin.of_tone(crate::skin::Tone::Dash), self.seen.get())); } else { self.ink(c, 1.0); }
            let round = if self.skin == Skin::Window { 0.0 } else { round };
            self.target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b.rect(), radiusX: round as f32, radiusY: round as f32 }, &self.brush, WIDE as f32, &dashes);
        }
    }

    /// The same as a stamp, with round corners.
    pub fn thumb(&self, px: &[u8], n: u32, at: Box, round: f64) {
        let Ok(b) = self.bitmap(px, n, n, 96.0) else { return };
        unsafe {
            let Ok(b) = self.target.CreateBitmapBrush(&b, None, None) else { return };
            b.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            let k = (at.w / n as f64) as f32;
            b.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: at.x as f32, M32: at.y as f32 });
            self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: at.rect(), radiusX: round as f32, radiusY: round as f32 }, &b);
        }
    }

    /// A small square picture of `n` pixels across.
    pub fn stamp(&self, px: &[u8], n: u32, at: Box) {
        if let Ok(b) = self.bitmap(px, n, n, 96.0) { unsafe { self.target.DrawBitmap(&b, Some(&at.rect()), self.seen.get() as f32, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None); } }
    }

    pub fn picture(&self, brush: Option<&ID2D1BitmapBrush>, at: Box, round: f64) {
        let Some(b) = brush else { return self.fill([0.173, 0.173, 0.18], 1.0, at, round) };
        unsafe {
            let k = (at.w / Self::across(at.w, self.scale) as f64) as f32;
            b.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: at.x as f32, M32: at.y as f32 });
            self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: at.rect(), radiusX: round as f32, radiusY: round as f32 }, b);
        }
    }

    /// On the closed island: with the music, or beside the name of another song.
    fn pill_bars(&self) -> Box { let size = if self.told { crate::front::Passing::Song.size() } else { CLOSED }; let wide = if self.told { self.slim(size.0) * self.closed.0 } else { self.music }; Box::new((self.wide + wide) / 2.0 - 14.0 - BARS, (size.1 + self.closed.1) / 2.0 - 8.0, BARS, 16.0) }
    fn page_bars(&self) -> Box { let b = page::bars_at(self.skin); Box::new(b.x + self.left(), b.y, b.w, b.h) }
    fn spectrum(&self) -> Box { let b = page::SPECTRUM; Box::new(b.x + self.left(), b.y, b.w, b.h) }

    /// The bars beside the song: four, or seven thin ones.
    fn bars(at: Box, look: &Look, fine: bool) -> Vec<Box> {
        let (w, gap, n) = if fine { (1.8, 1.3, 7) } else { (BAR.0, BAR.1, 4) };
        (0..n).map(|i| { let h = if fine { 2.0 + group(&look.fine, i, 7) * 14.0 } else { 3.0 + look.bars[i] * 13.0 }; Box::new(at.x + at.w - (n - i) as f64 * (w + gap) + gap, at.y + (at.h - h) / 2.0, w, h) }).collect()
    }
    /// How high the wave is over its middle at each of its 13 points.
    fn wave(look: &Look) -> [f64; 13] { std::array::from_fn(|i| if i == 0 || i == 12 { 0.5 } else { 0.35 + group(&look.fine, i - 1, 11).powf(1.8) * 7.6 * if i % 2 == 1 { 1.0 } else { 0.55 } }) }

    /// The spectrum under the cover: 16 bars that rise from the bottom.
    fn spires(at: Box, look: &Look) -> impl Iterator<Item = Box> + '_ {
        let w = (at.w - 2.6 * 15.0) / 16.0;
        look.fine.iter().enumerate().map(move |(i, l)| { let h = 2.0 + l * (at.h - 2.0); Box::new(at.x + i as f64 * (w + 2.6), at.y + at.h - h, w, h) })
    }

    fn soft_bars(&self, at: Box, look: &Look) {
        if self.bars_as == 2 { let w = Self::wave(look); let p: Vec<_> = (0..=40).map(|i| { let x = i as f64 / 2.0; (at.x + at.w - 20.0 + x, rise(&w, x)) }).collect(); let mid = at.y + at.h / 2.0; let all: Vec<_> = p.iter().map(|p| (p.0, mid - p.1)).chain(p.iter().rev().map(|p| (p.0, mid + p.1))).collect(); self.area(&all, self.accent); return; }
        for b in Self::bars(at, look, self.bars_as == 1) { self.plain(self.accent, 1.0, b, b.w / 2.0); }
    }

    /// Points to whole pixels, a little wider.
    pub fn pixels(&self, b: Box) -> RECT {
        let (s, b) = (self.scale, Box { y: b.y + self.up, ..b });
        RECT { left: ((b.x * s).floor() as i32 - 1).max(0), top: ((b.y * s).floor() as i32 - 1).max(0), right: (((b.x + b.w) * s).ceil() as i32 + 1).min(self.size.cx), bottom: (((b.y + b.h) * s).ceil() as i32 + 1).min(self.size.cy) }
    }

    pub fn picture_mut(&mut self) -> &mut [u32] { unsafe { std::slice::from_raw_parts_mut(self.pixels, (self.size.cx * self.size.cy) as usize) } }

    /// Draws something by itself, in points from the top left, and gives its pixels: how many across and down.
    pub fn stamp_of(&mut self, (w, h): (f64, f64), what: impl FnOnce(&Self, &Fonts)) -> Result<(Vec<u32>, usize, usize)> {
        self.begin()?;
        unsafe { self.target.SetTransform(&around(1.0, 0.0, 0.0)); self.target.Clear(None); }
        if let Some(f) = &self.fonts { what(self, f); }
        self.end()?;
        let (across, down, wide) = (((w * self.scale).round() as usize).min(self.size.cx as usize), ((h * self.scale).round() as usize).min(self.size.cy as usize), self.size.cx as usize);
        let px = self.picture_mut();
        Ok(((0..down).flat_map(|y| px[y * wide..][..across].to_vec()).collect(), across, down))
    }

    /// For tests: width and height, then the pixels.
    pub fn picture_bytes(&mut self) -> Vec<u8> {
        let size = [self.size.cx as u32, self.size.cy as u32];
        size.iter().chain(self.picture_mut().iter()).flat_map(|v| v.to_le_bytes()).collect()
    }

    fn lift(&mut self, b: Box) -> Strip {
        let (at, wide) = (self.pixels(b), self.size.cx as usize);
        let px = self.picture_mut();
        Strip { at, under: (at.top..at.bottom).flat_map(|y| &px[y as usize * wide..][at.left as usize..at.right as usize]).copied().collect() }
    }

    /// The bars and the spectrum as they stand now. Returns what changed.
    pub fn beat(&mut self, look: &Look) -> Option<RECT> {
        let strips = std::mem::take(&mut self.strips);
        let mut all: Option<RECT> = None;
        for (i, s) in strips.iter().enumerate().filter(|(_, s)| !s.under.is_empty()) {
            let (wide, across) = (self.size.cx as usize, (s.at.right - s.at.left) as usize);
            for (row, y) in s.under.chunks_exact(across).zip(s.at.top as usize..) { self.picture_mut()[y * wide + s.at.left as usize..][..across].copy_from_slice(row); }
            if i == 0 {
                let at = if self.open && look.page == FULL { self.page_bars() } else { self.pill_bars() };
                if self.bars_as == 2 { self.paint_wave(at, look); } else { for b in Self::bars(at, look, self.bars_as == 1) { self.capsule(b, 1.0); } }
            } else {
                let meter = self.skin == Skin::Window; for b in Self::spires(self.spectrum(), look) { if meter { self.lamps(b); } else { self.capsule(b, 0.85); } }
            }
            all = Some(all.map_or(s.at, |a| join(a, s.at)));
        }
        self.strips = strips;
        all
    }

    /// The level meter of the grey look: lamps above each other, green, then yellow, then red.
    fn lamps(&mut self, b: Box) {
        let (s, wide, at, up) = (self.scale, self.size.cx as usize, self.spectrum(), self.up);
        let px = |v: f64| (v * s).round() as usize;
        let (x0, x1, from) = (px(b.x), px(b.x + b.w), b.y);
        let picture = self.picture_mut();
        for i in 0..6 {
            let (top, end) = (at.y + i as f64 * 3.7, at.y + i as f64 * 3.7 + 2.6);
            if end <= from { continue; }
            let c = crate::paper::solid(crate::skin::rgb(if i < 1 { 0xE7424F } else if i < 3 { 0xF2C230 } else { 0x3DBB63 }));
            for y in px(top.max(from) + up)..px(end + up) { picture[y * wide + x0..y * wide + x1].fill(c); }
        }
    }

    /// The wave, straight into the picture: each column is covered as far as it reaches.
    fn paint_wave(&mut self, at: Box, look: &Look) {
        let (w, s, wide, mid) = (Self::wave(look), self.scale, self.size.cx as usize, (at.y + at.h / 2.0 + self.up) * self.scale);
        let c = self.accent.map(|c| c * 255.0);
        let (x0, n, high) = (((at.x + at.w - 20.0) * s).round() as usize, (20.0 * s) as usize, self.size.cy as usize);
        let px = self.picture_mut();
        for i in 0..n {
            let h = rise(&w, (i as f64 + 0.5) / s) * s;
            for y in (mid - h - 1.0).max(0.0) as usize..((mid + h + 2.0) as usize).min(high) {
                let k = ((y as f64 + 1.0).min(mid + h) - (y as f64).max(mid - h)).clamp(0.0, 1.0);
                if k <= 0.0 { continue; }
                let p = &mut px[y * wide + x0 + i];
                let mix = |shift: u32, c: f64| ((c * k + (*p >> shift & 255) as f64 * (1.0 - k) + 0.5) as u32) << shift;
                *p = mix(24, 255.0) | mix(16, c[0]) | mix(8, c[1]) | mix(0, c[2]);
            }
        }
    }

    /// An upright bar with round ends, straight into the picture: through Direct2D the bars cost more than everything else a beat does.
    fn capsule(&mut self, b: Box, strength: f64) {
        let (s, wide, high, b) = (self.scale, self.size.cx, self.size.cy, Box { y: b.y + self.up, ..b });
        let colour = self.accent.map(|c| c * 255.0);
        let half = b.w / 2.0 * s;
        let straight = b.h / 2.0 * s - half; // from the middle to where the round end begins
        let (cx, cy) = (b.x * s + half, (b.y + b.h / 2.0) * s);
        let px = self.picture_mut();
        for y in ((b.y * s) as i32 - 1).max(0)..(((b.y + b.h) * s) as i32 + 2).min(high) {
            let dy = (y as f64 + 0.5 - cy).abs() - straight;
            for x in ((cx - half) as i32 - 1).max(0)..=((cx + half) as i32 + 1).min(wide - 1) {
                let dx = x as f64 + 0.5 - cx;
                // a bar lower than it is wide is a flat oval
                let away = if straight >= 0.0 { dx.hypot(dy.max(0.0)) } else { dx.hypot((y as f64 + 0.5 - cy) * half / (b.h / 2.0 * s)) };
                let k = (half + 0.5 - away).clamp(0.0, 1.0) * strength;
                if k <= 0.0 { continue; }
                let p = &mut px[(y * wide + x) as usize];
                let mix = |shift: u32, c: f64| ((c * k + (*p >> shift & 255) as f64 * (1.0 - k) + 0.5) as u32) << shift;
                *p = mix(24, 255.0) | mix(16, colour[0]) | mix(8, colour[1]) | mix(0, colour[2]);
            }
        }
    }

    /// Draws one part of the open page again.
    pub fn page_part(&mut self, page: &Page, b: Box) -> Result<RECT> {
        let asks = page.asks();
        self.across.set(if asks { OPEN } else { page.size() });
        let r = self.part(b, |c| if asks { page::tells(c, page) } else { page::draw(c, page, None) });
        self.across.set(page.size());
        r
    }

    /// Clears these pixels and draws only there.
    pub fn only(&self, r: RECT, what: &dyn Fn()) -> Result<()> {
        let (p, q) = (|v: i32| (v as f64 / self.scale) as f32, |v: i32| (v as f64 / self.scale - self.up) as f32);
        self.begin()?;
        unsafe {
            self.target.PushAxisAlignedClip(&D2D_RECT_F { left: p(r.left), top: q(r.top), right: p(r.right), bottom: q(r.bottom) }, D2D1_ANTIALIAS_MODE_ALIASED);
            self.target.Clear(None);
            what();
            self.target.PopAxisAlignedClip();
        }
        self.end()
    }

    /// Draws one part again. Only for parts that no bar crosses.
    fn part(&mut self, b: Box, what: impl FnOnce(&Self)) -> Result<RECT> {
        let r = self.pixels(Box { x: b.x + self.left(), ..b });
        let (p, q) = (|v: i32| (v as f64 / self.scale) as f32, |v: i32| (v as f64 / self.scale - self.up) as f32);
        self.begin()?;
        unsafe {
            self.target.PushAxisAlignedClip(&D2D_RECT_F { left: p(r.left), top: q(r.top), right: p(r.right), bottom: q(r.bottom) }, D2D1_ANTIALIAS_MODE_ALIASED);
            self.target.Clear(Some(&colour([0.0; 3], if self.tint.is_some() { 0.0 } else { 1.0 })));
            self.ground(None, Box::new(p(r.left) as f64, q(r.top) as f64, p(r.right - r.left) as f64, (r.bottom - r.top) as f64 / self.scale));
            if matches!(self.skin, Skin::Suit | Skin::Spark | Skin::Neon | Skin::Window | Skin::Doodle | Skin::Sticker | Skin::Retro) { let f = self.form; if let Ok(g) = self.shape_of(f) { self.rim(&g, self.home); } }
            what(self);
            self.target.PopAxisAlignedClip();
        }
        self.end()?;
        Ok(r)
    }

    /// A soft shadow around the shape: its outline blurred three times, 3 points lower, 40% dark. Worked out on a picture a
    /// quarter as wide and high, which a blur this soft does not show.
    /// The island becomes glass: only its colour stays, as strong as the glass says. The bubble beside it stays as it is.
    fn see_through(&mut self, look: &Look) {
        let Some((a, b)) = self.tint else { return };
        let (w, s, up, x0, x1) = (self.size.cx as usize, self.scale, self.up, (self.wide - look.w) / 2.0 - 12.0, (self.wide + look.w) / 2.0 + 1.0);
        let (x0, x1, h) = (((x0 * s) as usize).min(w), ((x1 * s) as usize).min(w), ((look.h + up) * s).ceil() as usize + 1);
        let dark = self.glass_edge.clone();
        for (y, row) in self.picture_mut().chunks_exact_mut(w).enumerate().take(h) {
            let t = ((y as f64 / s - up) / look.h.max(1.0)).clamp(0.0, 1.0);
            let (c, all) = (crate::skin::mix(crate::dress::TINT.0, crate::dress::TINT.1, t), a + (b - a) * t);
            for x in x0..x1 {
                let own = dark.get(y * w + x).map_or(0.0, |v| *v as f64 / 255.0); // how much of the pixel is inside
                if own == 0.0 { continue; }
                let rest = if own < 1.0 { ((row[x] >> 24) as f64 / 255.0 - own).max(0.0) } else { 0.0 };
                let v = |c: f64| (c * all * own * 255.0 + 0.5) as u32;
                row[x] = ((all * own + rest) * 255.0 + 0.5) as u32 * (1 << 24) | v(c[0]) << 16 | v(c[1]) << 8 | v(c[2]);
            }
        }
    }
    /// The band of light on the glass.
    fn sweep(&self, x: f64, seen: f64, h: f64) {
        let (x, lean) = (self.wide / 2.0 + x, (22f64).to_radians().tan());
        unsafe {
            let m = Matrix3x2 { M21: -lean as f32, ..around(1.0, 0.0, 0.0) };
            self.target.SetTransform(&(m * self.base()));
            let at = Box::new(x - 75.0, 0.0, 150.0, h);
            if let Ok(b) = self.along((at.x, 0.0), (at.x + at.w, 0.0), &[(0.0, [1.0; 3], 0.0), (0.45, [1.0; 3], 0.25 * seen), (0.5, [1.0; 3], 0.5 * seen), (0.55, [1.0; 3], 0.25 * seen), (1.0, [1.0; 3], 0.0)]) { self.target.FillRectangle(&at.rect(), &b); }
            self.target.SetTransform(&self.base());
        }
    }

    fn shadow(&mut self) {
        if self.tint.is_some() { let all = self.picture_mut().iter().map(|p| (p >> 24) as u8).collect(); self.glass_edge = all; }
        const Q: usize = 4;
        let (w, h) = (self.size.cx as usize, self.size.cy as usize);
        let (down, radius) = (3.0 * self.scale as f32, ((6.0 * self.scale / Q as f64).round() as usize).max(1));
        // a pill has air above it, also where the window ends
        let air = if self.up > 0.0 { radius * 3 } else { 0 };
        let (cw, ch) = (w.div_ceil(Q), h.div_ceil(Q) + air);
        let dark = self.dark as f32;
        let px = self.picture_mut();
        let (mut a, mut b) = (vec![0.0f32; cw * ch], vec![0.0f32; cw * ch]);
        for (y, row) in px.chunks_exact(w).enumerate() { for (x, p) in row.iter().enumerate() { a[(y / Q + air) * cw + x / Q] += (*p >> 24) as f32; } }
        for (i, v) in a[air * cw..].iter_mut().enumerate() { *v /= (Q.min(w - i % cw * Q) * Q.min(h - i / cw * Q)) as f32; }
        for _ in 0..3 {
            for y in 0..ch { blur(&a[y * cw..], &mut b[y * cw..], cw, 1, radius); }
            for x in 0..cw { blur(&b[x..], &mut a[x..], ch, cw, radius); }
        }
        let place = |v: f32, n: usize| { let v = ((v + 0.5) / Q as f32 - 0.5).clamp(0.0, (n - 1) as f32); (v as usize, (v as usize + 1).min(n - 1), v.fract()) };
        let across: Vec<_> = (0..w).map(|x| place(x as f32, cw)).collect();
        for (y, row) in px.chunks_exact_mut(w).enumerate() {
            let (y0, y1, fy) = place((y + air * Q) as f32 - down, ch);
            for (p, &(x0, x1, fx)) in row.iter_mut().zip(&across) {
                let own = (*p >> 24) as f32;
                if own == 255.0 { continue; }
                let mix = |y: usize| a[y * cw + x0] * (1.0 - fx) + a[y * cw + x1] * fx;
                let s = mix(y0) * (1.0 - fy) + mix(y1) * fy;
                *p = (*p & 0x00FF_FFFF) | ((own + (255.0 - own) * s / 255.0 * dark) as u32) << 24;
            }
        }
    }

    /// Shows the picture. `part`: only this much of it changed.
    pub fn show(&self, window: HWND, at: POINT, part: Option<RECT>) -> Result<()> {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: self.veil, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let zero = POINT::default();
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32, pptDst: &at, psize: &self.size, hdcSrc: self.dc, pptSrc: &zero, pblend: &blend, dwFlags: ULW_ALPHA,
            prcDirty: part.as_ref().map_or(std::ptr::null(), |r| r), ..Default::default()
        };
        unsafe { UpdateLayeredWindowIndirect(window, &info).ok() }
    }
}

const FULL: Fade = Fade { seen: 1.0, size: 1.0 };

/// The share of the fine spectrum that one of `n` bars stands for. 16 parts are known.
fn group(fine: &[f64; 16], i: usize, n: usize) -> f64 { let (a, b) = (i * 16 / n, ((i + 1) * 16 / n).max(i * 16 / n + 1)); fine[a..b].iter().sum::<f64>() / (b - a) as f64 }
/// The height of the wave at `x`, 0 to 20, smooth between its points.
fn rise(w: &[f64; 13], x: f64) -> f64 {
    let u = (x / 20.0 * 12.0).clamp(0.0, 11.9999);
    let (i, t) = (u as usize, u.fract());
    let p = |k: i64| w[k.clamp(0, 12) as usize];
    let (a, b, c, d) = (p(i as i64 - 1), p(i as i64), p(i as i64 + 1), p(i as i64 + 2));
    (0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t)).max(0.2)
}

pub fn join(a: RECT, b: RECT) -> RECT { RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) } }

impl Drop for Canvas {
    fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); let _ = DeleteObject(self.bitmap.into()); let _ = DeleteDC(self.dc); } }
}

fn blur(from: &[f32], to: &mut [f32], n: usize, step: usize, r: usize) {
    let at = |i: isize| from[i.clamp(0, n as isize - 1) as usize * step];
    let share = 1.0 / (2 * r + 1) as f32;
    let mut sum: f32 = (-(r as isize)..=r as isize).map(at).sum();
    for i in 0..n {
        to[i * step] = sum * share;
        sum += at(i as isize + r as isize + 1) - at(i as isize - r as isize);
    }
}

/// The middle square of a picture, n by n pixels, once for each size asked for.
pub fn decode<const N: usize>(file: &[u8], sizes: [u32; N]) -> Result<[Vec<u8>; N]> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = SHCreateMemStream(Some(file)).ok_or(windows::core::Error::from(E_OUTOFMEMORY))?;
        let mut out = std::array::from_fn(|_| Vec::new());
        for (px, n) in out.iter_mut().zip(sizes) {
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            let frame = f.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            let side = w.min(h).max(1);
            let cut = f.CreateBitmapClipper()?;
            cut.Initialize(&frame, &WICRect { X: ((w - side) / 2) as i32, Y: ((h - side) / 2) as i32, Width: side as i32, Height: side as i32 })?;
            let small = f.CreateBitmapScaler()?;
            small.Initialize(&cut, n, n, WICBitmapInterpolationModeFant)?;
            let plain = f.CreateFormatConverter()?;
            plain.Initialize(&small, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            *px = vec![0; (n * n * 4) as usize];
            plain.CopyPixels(std::ptr::null(), n * 4, px)?;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Song;

    fn kept() -> f64 {
        use windows::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess};
        let mut m = PROCESS_MEMORY_COUNTERS::default();
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size_of_val(&m) as u32).unwrap(); }
        m.PagefileUsage as f64 / 1024.0
    }

    #[test]
    fn drawing_gives_its_memory_back() {
        let page = Page { song: Song { there: true, title: "Night Ferry".into(), length: 200.0, ..Default::default() }, when: crate::when::now(), ..Default::default() };
        let mut timer = Page { tab: page::Tab::Timer, ..Default::default() };
        for _ in 0..4 { timer.clocks.add(90.0, None, crate::when::utc()).unwrap(); }
        let look = |seen: f64| Look { w: 640.0, h: 228.0, r: 30.0, ear: 14.0, work: Default::default(), line: Default::default(), pill: Fade { seen: 1.0 - seen, size: 1.0 }, clock: Fade { seen: 1.0 - seen, size: 1.0 }, idle: Fade { seen: 0.0, size: 1.0 }, page: Fade { seen, size: seen }, level: Fade { seen: 0.0, size: 1.0 }, agent: Fade { seen: 0.0, size: 1.0 }, bell: Fade { seen: 0.0, size: 1.0 }, note: Fade { seen: 0.0, size: 1.0 }, bars: [0.5; 4], fine: [0.5; 16] };
        let mut grew = Vec::new();
        let mut c = Canvas::new(1.25, Room::PAGE, true, None).unwrap();
        let mut run = |name: &'static str, n: usize, what: &mut dyn FnMut()| {
            for _ in 0..n { what(); }
            // the other tests run beside this one and use memory too: the calmest of five rounds counts
            let round = |_| { let before = kept(); for _ in 0..n { what(); } (kept() - before) / n as f64 };
            grew.push((name, (0..5).map(round).fold(f64::MAX, f64::min)));
        };
        run("a canvas", 60, &mut || { Canvas::new(1.25, Room::PAGE, true, None).unwrap(); });
        run("a closed canvas", 60, &mut || { Canvas::new(1.25, Room::CLOSED, false, None).unwrap(); });
        run("at rest", 80, &mut || c.whole(&look(1.0), &page).unwrap());
        run("fading", 80, &mut || c.whole(&look(0.5), &page).unwrap());
        run("timers", 80, &mut || { c.whole(&look(1.0), &timer).unwrap(); c.page_part(&timer, timers::BODY).unwrap(); });
        run("a closed timer", 80, &mut || c.whole(&look(0.0), &timer).unwrap());
        println!("KB kept each time: {grew:?}");
        assert!(grew.iter().all(|g| g.1 < 4.0), "KB kept each time: {grew:?}");
    }
}
