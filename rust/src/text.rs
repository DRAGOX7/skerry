//! Words, through DirectWrite. Exists only while there are words to show.

use crate::colour::Rgb;
use crate::draw::{Box, Canvas};
use crate::skin::Skin;
use crate::field::{leftwards, Field};
use std::cell::{Cell, RefCell};
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows_numerics::Vector2;

#[derive(Clone, Copy, PartialEq)]
pub enum Face { Text, Display, Icons, /** The weather's signs. */ Symbol, /** Written code. */ Mono, /** The clock can be written in these. */ Tall, Wide, Serif, Plain, Heavy, Hand }
/// The clock's faces in the order of the setting, and whether they come thin and thick.
pub const CLOCKS: [(&str, Face, bool); 7] = [("Classic", Face::Display, true), ("Tall", Face::Tall, true), ("Wide", Face::Wide, true), ("Serif", Face::Serif, false), ("Mono", Face::Plain, false), ("Heavy", Face::Heavy, false), ("Hand", Face::Hand, false)];
#[derive(Clone, Copy, PartialEq)]
pub enum Side { Left, Middle, Right }

#[derive(Clone, Copy, PartialEq)]
pub struct Style { pub face: Face, pub size: f64, pub weight: i32, pub side: Side }

/// The note as it is laid out: kept, because a long one takes a while.
struct Laid { text: Vec<u16>, wide: f64, style: Style, line: f64, layout: IDWriteTextLayout }

pub struct Fonts { /** Titles are in the heaviest letters. */ heavy: bool, factory: IDWriteFactory, names: [PCWSTR; 11], even: IDWriteTypography, scale: f64, all_even: Cell<bool>, slants: Cell<bool>, laid: RefCell<Vec<Laid>> }

impl Fonts {
    #[cfg(test)]
    pub fn new(scale: f64) -> Result<Self> { Self::dressed(scale, Skin::Black) }
    /// Titles and the clock are written the way the look writes.
    pub fn dressed(scale: f64, skin: Skin) -> Result<Self> {
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut all = None;
            factory.GetSystemFontCollection(&mut all, false)?;
            let all = all.unwrap();
            let first = |names: [PCWSTR; 2]| {
                let (mut i, mut there) = (0, windows::core::BOOL(0));
                let _ = all.FindFamilyName(names[0], &mut i, &mut there);
                if there.as_bool() { names[0] } else { names[1] }
            };
            // the new faces came with Windows 11; Windows 10 has the second ones
            let names = [first([w!("Segoe UI Variable Text"), w!("Segoe UI")]), first([w!("Segoe UI Variable Display"), w!("Segoe UI")]), first([w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets")]), w!("Segoe UI Symbol"), first([w!("Cascadia Mono"), w!("Consolas")]), w!("Bahnschrift"), w!("Bahnschrift"), w!("Georgia"), w!("Consolas"), w!("Impact"), w!("Ink Free")];
            let (mut names, heavy) = (names, skin == Skin::Retro);
            let modern = names[1];
            names[1] = match skin { Skin::Doodle => first([w!("Ink Free"), modern]), Skin::Retro => w!("Segoe UI"), Skin::Window => first([w!("Tahoma"), modern]), Skin::Sticker => first([w!("Comic Sans MS"), modern]), _ => modern };
            let even = factory.CreateTypography()?;
            even.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            Ok(Self { factory, heavy, names, even, scale, all_even: Cell::new(false), slants: Cell::new(false), laid: RefCell::new(vec![]) })
        }
    }

    fn layout(&self, s: &[u16], style: Style, w: f64, h: f64, dots: bool) -> Result<IDWriteTextLayout> {
        unsafe {
            let f = self.factory.CreateTextFormat(self.names[style.face as usize], None, DWRITE_FONT_WEIGHT(if self.heavy && style.face == Face::Display { 900 } else { style.weight }), if self.slants.get() { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL }, if style.face == Face::Tall { DWRITE_FONT_STRETCH_CONDENSED } else { DWRITE_FONT_STRETCH_NORMAL }, style.size as f32, w!(""))?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let turned = style.face != Face::Icons && leftwards(s);
            if turned { f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?; }
            // the side is where it is on the screen, whichever way the words run
            f.SetTextAlignment(match style.side { Side::Middle => DWRITE_TEXT_ALIGNMENT_CENTER, s if (s == Side::Left) != turned => DWRITE_TEXT_ALIGNMENT_LEADING, _ => DWRITE_TEXT_ALIGNMENT_TRAILING })?;
            let line = self.factory.CreateTextLayout(s, &f, w as f32, h as f32)?;
            if style.face != Face::Icons {
                if dots { line.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &self.factory.CreateEllipsisTrimmingSign(&f)?)?; }
                line.cast::<IDWriteTextLayout1>()?.SetPairKerning(true, DWRITE_TEXT_RANGE { startPosition: 0, length: s.len() as u32 })?;
                // digits of a clock keep their places
                if self.all_even.get() || s.windows(2).any(|c| (48..58).contains(&c[0]) && c[1] == 58) { line.SetTypography(&self.even, DWRITE_TEXT_RANGE { startPosition: 0, length: s.len() as u32 })?; }
            }
            Ok(line)
        }
    }

    /// One line, in the middle of the box from top to bottom. Too long: it ends in dots.
    pub fn write(&self, c: &Canvas, s: &str, style: Style, ink: Rgb, at: Box) -> Result<()> {
        let s: Vec<u16> = s.encode_utf16().take(300).collect();
        let line = self.layout(&s, style, at.w, at.h, true)?;
        // Bahnschrift leaves more room above its digits than below them
        let lift = if matches!(style.face, Face::Tall | Face::Wide) { style.size * 0.1 } else { 0.0 };
        unsafe {
            c.ink(ink, 1.0);
            c.target.DrawTextLayout(Vector2 { X: at.x as f32, Y: (at.y - lift) as f32 }, &line, &c.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        Ok(())
    }

    /// Digits keep their places in everything that this writes.
    pub fn even(&self, what: impl FnOnce()) { self.all_even.set(true); what(); self.all_even.set(false); }

    /// Slanted letters in everything that this writes.
    pub fn slanted(&self, what: impl FnOnce()) { self.slants.set(true); what(); self.slants.set(false); }

    /// One line, struck through.
    pub fn crossed(&self, c: &Canvas, s: &str, style: Style, ink: Rgb, at: Box) -> Result<()> {
        let s: Vec<u16> = s.encode_utf16().collect();
        let line = self.layout(&s, if leftwards(&s) { Style { side: Side::Right, ..style } } else { style }, at.w, at.h, true)?;
        unsafe {
            line.SetStrikethrough(true, DWRITE_TEXT_RANGE { startPosition: 0, length: s.len() as u32 })?;
            c.ink(ink, 1.0);
            c.target.DrawTextLayout(Vector2 { X: at.x as f32, Y: at.y as f32 }, &line, &c.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        Ok(())
    }

    /// The first line and the rest, when it takes more than one.
    pub fn halves(&self, s: &str, style: Style, wide: f64) -> Option<(String, String)> {
        let s: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let l = self.layout(&s, style, wide, 100.0, false).ok()?;
            l.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP).ok()?;
            let (mut lines, mut n) = ([DWRITE_LINE_METRICS::default(); 64], 0);
            l.GetLineMetrics(Some(&mut lines), &mut n).ok()?;
            let first = lines[0].length as usize;
            (n > 1).then(|| (String::from_utf16_lossy(&s[..first]).trim_end().into(), String::from_utf16_lossy(&s[first..])))
        }
    }

    /// The lines it takes, at most so many: the last one then has all that is left.
    pub fn wrap(&self, s: &str, style: Style, wide: f64, most: usize) -> Vec<String> {
        let mut all = vec![];
        for part in s.split('\n') {
            let mut rest = part.trim().to_string();
            while all.len() + 1 < most { let Some((a, b)) = self.halves(&rest, style, wide) else { break }; if a.is_empty() || b.trim().is_empty() { break; } all.push(a); rest = b.trim().into(); }
            all.push(rest);
            if all.len() >= most { break; }
        }
        all
    }

    /// Lines of this height from the top of the box. Returns how high they are together.
    pub fn lines(&self, c: &Canvas, s: &str, style: Style, ink: Rgb, at: Box, line: f64, most: usize) -> f64 {
        let all = self.wrap(s, style, at.w, most);
        for (i, l) in all.iter().enumerate() { let _ = self.write(c, l, style, ink, Box { y: at.y + i as f64 * line, h: line, ..at }); }
        all.len() as f64 * line
    }

    /// Many lines, as wide as the box, kept until the words change. And how high a line is. In the middle: with more room between them.
    fn paper(&self, f: &Field, style: Style, wide: f64) -> Result<(IDWriteTextLayout, f64)> {
        if let Some(l) = self.laid.borrow().iter().find(|l| l.wide == wide && l.style == style && l.text == f.text) { return Ok((l.layout.clone(), l.line)); }
        let l = self.layout(&f.text, if style.side == Side::Middle { style } else { Style { side: if leftwards(&f.text) { Side::Right } else { Side::Left }, ..style } }, wide, 99999.0, false)?;
        unsafe {
            let (mut one, mut n) = ([DWRITE_LINE_METRICS::default()], 0);
            self.layout(&[97], style, 99.0, 99.0, false)?.GetLineMetrics(Some(&mut one), &mut n)?;
            let (own, mut line) = (one[0].height as f64, one[0].height as f64);
            if style.side == Side::Middle { line = (style.size * 1.35).round(); }
            l.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line as f32, one[0].baseline + (line - own) as f32)?;
            let mut all = self.laid.borrow_mut();
            if all.len() >= 3 { all.remove(0); }
            all.push(Laid { text: f.text.clone(), wide, style, line, layout: l.clone() });
            Ok((l, line))
        }
    }

    pub fn note(&self, c: &Canvas, f: &Field, style: Style, ink: Rgb, mark: Rgb, at: Box, scroll: f64) -> Result<()> {
        let (l, line) = self.paper(f, style, at.w)?;
        let y = at.y - scroll;
        unsafe {
            c.target.PushAxisAlignedClip(&Box { x: at.x - 1.0, w: at.w + 2.0, ..at }.rect(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let s = f.selected();
            if f.typing && !s.is_empty() {
                let mut n = 0;
                let _ = l.HitTestTextRange(s.start as u32, s.len() as u32, 0.0, 0.0, None, &mut n);
                let mut parts = vec![DWRITE_HIT_TEST_METRICS::default(); n as usize];
                if l.HitTestTextRange(s.start as u32, s.len() as u32, 0.0, 0.0, Some(&mut parts), &mut n).is_ok() {
                    // an empty line in it shows a little, too
                    for p in &parts { let b = Box::new(at.x + p.left as f64, y + p.top as f64, (p.width as f64).max(4.0), line); if b.y + b.h > at.y && b.y < at.y + at.h { c.fill(mark, 0.4, b, 0.0); } }
                }
            }
            c.ink(ink, 1.0);
            c.target.DrawTextLayout(Vector2 { X: at.x as f32, Y: y as f32 }, &l, &c.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
            if f.typing && f.lit {
                let (x, top) = self.caret(f, style, at.w)?;
                c.fill(ink, 1.0, Box::new(((at.x + x.min(at.w - 1.0)) * self.scale).round() / self.scale, y + top, 1.0 / self.scale, line), 0.0);
            }
            c.target.PopAxisAlignedClip();
        }
        Ok(())
    }

    /// Where the caret is in the note.
    pub fn caret(&self, f: &Field, style: Style, wide: f64) -> Result<(f64, f64)> {
        let (l, _) = self.paper(f, style, wide)?;
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        unsafe { l.HitTestTextPosition(f.caret as u32, false, &mut x, &mut y, &mut m)?; }
        Ok((x as f64, y as f64))
    }

    /// How high the note is, and one line of it.
    pub fn high(&self, f: &Field, style: Style, wide: f64) -> (f64, f64) {
        let Ok((l, line)) = self.paper(f, style, wide) else { return (0.0, 17.6) };
        let mut m = DWRITE_TEXT_METRICS::default();
        let _ = unsafe { l.GetMetrics(&mut m) };
        (m.lineCount as f64 * line, line)
    }

    /// The place between letters nearest to a point of the note.
    pub fn spot(&self, f: &Field, style: Style, wide: f64, (x, y): (f64, f64)) -> Result<usize> {
        let (l, _) = self.paper(f, style, wide)?;
        let (mut behind, mut inside, mut m) = Default::default();
        unsafe { l.HitTestPoint(x as f32, y as f32, &mut behind, &mut inside, &mut m)?; }
        let i = m.textPosition as usize;
        // behind the end of a line is still on that line
        Ok(if behind.as_bool() && f.text.get(i) != Some(&10) { i + m.length as usize } else { i }.min(f.text.len()))
    }

    /// How high a line is by nature.
    pub fn tall(&self, style: Style) -> f64 {
        let (mut one, mut n) = ([DWRITE_LINE_METRICS::default()], 0);
        let _ = self.layout(&[48], style, 999.0, 999.0, false).and_then(|l| unsafe { l.GetLineMetrics(Some(&mut one), &mut n) });
        one[0].height as f64
    }

    /// How wide these words are, up to a whole pixel.
    pub fn width(&self, s: &str, style: Style) -> f64 { (self.exact(s, style) * self.scale - 0.02).ceil() / self.scale }

    pub fn exact(&self, s: &str, style: Style) -> f64 {
        let s: Vec<u16> = s.encode_utf16().take(300).collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        let _ = self.layout(&s, Style { side: Side::Left, ..style }, 9999.0, 20.0, false).and_then(|l| unsafe { l.GetMetrics(&mut m) });
        m.widthIncludingTrailingWhitespace as f64
    }

    /// What is typed, how far it is moved so that the caret stays in the box, and where the caret is.
    fn typed(&self, f: &Field, style: Style, at: Box) -> Result<(IDWriteTextLayout, f64, f64)> {
        unsafe {
            let l = self.layout(&f.text, style, at.w, at.h, false)?;
            l.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?; // from the side where the words begin
            let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
            l.HitTestTextPosition(f.caret as u32, false, &mut x, &mut y, &mut m)?;
            let x = x as f64;
            Ok((l, if x > at.w - 1.0 { at.w - 1.0 - x } else { (-x).max(0.0) }, x))
        }
    }

    pub fn line(&self, c: &Canvas, f: &Field, style: Style, ink: Rgb, mark: Rgb, at: Box) -> Result<()> {
        let (l, shift, caret) = self.typed(f, style, at)?;
        unsafe {
            c.target.PushAxisAlignedClip(&Box { x: at.x - 1.0, w: at.w + 2.0, ..at }.rect(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let s = f.selected();
            if f.typing && !s.is_empty() {
                let (mut parts, mut n) = ([DWRITE_HIT_TEST_METRICS::default(); 16], 0);
                if l.HitTestTextRange(s.start as u32, s.len() as u32, 0.0, 0.0, Some(&mut parts), &mut n).is_ok() {
                    for p in &parts[..n as usize] { c.fill(mark, 0.4, Box::new(at.x + shift + p.left as f64, at.y, p.width as f64, at.h), 0.0); }
                }
            }
            c.ink(ink, 1.0);
            c.target.DrawTextLayout(Vector2 { X: (at.x + shift) as f32, Y: at.y as f32 }, &l, &c.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            if f.typing && f.lit { c.fill(ink, 1.0, Box::new(((at.x + shift + caret) * self.scale).round() / self.scale, at.y, 1.0 / self.scale, at.h), 0.0); }
            c.target.PopAxisAlignedClip();
        }
        Ok(())
    }

    /// The place between letters nearest to `x`.
    pub fn letter(&self, f: &Field, style: Style, at: Box, x: f64) -> Result<usize> {
        let (l, shift, _) = self.typed(f, style, at)?;
        let (mut behind, mut inside, mut m) = Default::default();
        unsafe { l.HitTestPoint((x - at.x - shift) as f32, 8.0, &mut behind, &mut inside, &mut m)?; }
        Ok(m.textPosition as usize + if behind.as_bool() { m.length as usize } else { 0 })
    }
}
