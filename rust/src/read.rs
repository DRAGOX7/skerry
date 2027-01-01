//! Reads the words in a picture, with the text recognition built into Windows. Nothing leaves this PC.

use windows::core::Result;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

/// A picture of a part of the screen: blue, green, red and nothing for each dot.
#[derive(Clone)]
pub struct Shot { pub px: Vec<u8>, pub w: usize, pub h: usize }

/// Room around the letters, or a tight box reads as nothing.
const PAD: usize = 24;

/// Empty: no words there. Nothing: Windows has no text recognition.
pub fn read(s: &Shot) -> Option<String> {
    let all: Vec<_> = OcrEngine::AvailableRecognizerLanguages().ok()?.into_iter().filter_map(|l| Some((OcrEngine::TryCreateFromLanguage(&l).ok()?, l.LanguageTag().ok()?.to_string()))).collect();
    if all.is_empty() { return None; }
    // words on a screen are small; it does clearly better at twice the size
    let most = OcrEngine::MaxImageDimension().ok()? as f64 - 2.0 * PAD as f64;
    let (px, w, h) = framed(s, (most / s.w.max(s.h) as f64).min(2.0));
    let picture = (|| -> Result<_> { let d = DataWriter::new()?; d.WriteBytes(&px)?; SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&d.DetachBuffer()?, BitmapPixelFormat::Bgra8, w as i32, h as i32, BitmapAlphaMode::Ignore) })().ok()?;
    // it reads one language at a time and never says how sure it is, so each one has a go
    let mut best = (-1.0, String::new());
    for (e, language) in all {
        let Ok(r) = e.RecognizeAsync(&picture).and_then(|a| a.join()).and_then(|r| r.Lines()) else { continue };
        let lines: Vec<_> = r.into_iter().filter_map(|l| Some(line(l.Words().ok()?.into_iter().filter_map(|w| Some((w.Text().ok()?.to_string(), w.BoundingRect().ok()?.X))).collect()))).collect();
        let text = lines.join("\r\n");
        let sure = score(&text, &language);
        if sure > best.0 { best = (sure, text); }
    }
    Some(best.1.trim().into())
}

/// The picture so many times as large, with an edge in the colour of its corner.
fn framed(s: &Shot, k: f64) -> (Vec<u8>, usize, usize) {
    let (w, h) = (((s.w as f64 * k) as usize).max(1), ((s.h as f64 * k) as usize).max(1));
    let (all, tall) = (w + 2 * PAD, h + 2 * PAD);
    let mut out: Vec<u8> = [s.px[0], s.px[1], s.px[2], 255].repeat(all * tall);
    let place = |i: usize, n: usize| { let v = ((i as f64 + 0.5) / k - 0.5).clamp(0.0, (n - 1) as f64); (v as usize, (v as usize + 1).min(n - 1), ((v.fract() * 256.0) as u32)) };
    let across: Vec<_> = (0..w).map(|x| place(x, s.w)).collect();
    for y in 0..h {
        let (a, b, fy) = place(y, s.h);
        let row = &mut out[((y + PAD) * all + PAD) * 4..][..w * 4];
        for (p, &(l, r, fx)) in row.chunks_exact_mut(4).zip(&across) { for c in 0..3 {
            let at = |x: usize, y: usize| s.px[(y * s.w + x) * 4 + c] as u32;
            p[c] = (((at(l, a) * (256 - fx) + at(r, a) * fx) * (256 - fy) + (at(l, b) * (256 - fx) + at(r, b) * fx) * fy) >> 16) as u8;
        } }
    }
    (out, all, tall)
}

fn arabic(c: char) -> bool { ('\u{600}'..='\u{6FF}').contains(&c) }

/// Windows lists the words of a line from left to right, which turns an Arabic sentence back to front. Such a line is read from the
/// right, while Latin words and numbers inside it keep their own direction.
fn line(mut words: Vec<(String, f32)>) -> String {
    words.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut all: Vec<String> = words.into_iter().map(|w| w.0).collect();
    let ours = |w: &String| w.chars().any(arabic);
    let (right, left) = (all.iter().filter(|w| ours(w)).count(), all.iter().filter(|w| !ours(w) && w.chars().any(char::is_alphabetic)).count());
    if right == 0 || right < left { return all.join(" "); }
    all.reverse();
    let mut i = 0;
    while i < all.len() {
        let mut j = i;
        while j < all.len() && !ours(&all[j]) && all[j].chars().any(char::is_alphanumeric) { j += 1; }
        all[i..j].reverse();
        i = j.max(i + 1);
    }
    all.join(" ")
}

fn letter(c: char) -> bool { c.is_alphabetic() }
fn mark(c: char) -> bool { c.is_ascii_punctuation() && !"$+<=>^`|~".contains(c) || "،؛؟٪…–—“”‘’«»·•¿¡".contains(c) }

/// Letters count for a reading, single stray characters and odd signs against it. An engine only gets full credit for letters of its
/// own script: that tells Arabic from the Latin noise an English engine makes of it. The Arabic engine reads Latin too, so once it
/// finds a real Arabic word, its reading is the one to have.
fn score(text: &str, language: &str) -> f64 {
    let ours = language.to_lowercase().starts_with("ar");
    let s: f64 = text.split_whitespace().map(|w| {
        let count = |f: &dyn Fn(char) -> bool| w.chars().filter(|c| f(*c)).count() as f64;
        let own = count(&|c| letter(c) && arabic(c) == ours);
        own * if w.chars().count() > 2 { 1.0 } else { 0.4 } + (count(&letter) - own) * 0.3 + count(&|c| c.is_numeric()) * 0.5 - count(&|c| !c.is_alphanumeric() && !mark(c))
    }).sum();
    if ours && text.split_whitespace().any(|w| w.chars().filter(|c| arabic(*c)).count() > 2) { s + 100000.0 } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_reads_the_right_way() {
        let of = |w: &[&str]| line(w.iter().enumerate().map(|(i, s)| (s.to_string(), i as f32)).collect());
        assert_eq!(of(&["Night", "Ferry"]), "Night Ferry");
        // on the screen from left to right: the last word first
        assert_eq!(of(&["البحر", "في", "سفينة"]), "سفينة في البحر");
        assert_eq!(of(&["غدا", "Night", "Ferry", "سفينة"]), "سفينة Night Ferry غدا");
        assert_eq!(of(&["one", "two", "three", "بحر"]), "one two three بحر");
    }

    #[test]
    fn the_right_language_wins() {
        assert!(score("سفينة في البحر", "ar-SA") > score("Ll~ | ^ >", "en-US"));
        assert!(score("Night Ferry", "en-US") > score("Night Ferry", "ar-SA"));
    }

    #[test]
    fn it_reads_what_we_write() { crate::com::with(|| {
        let mut c = crate::draw::Canvas::new(1.25, crate::draw::Room(300.0, 120.0), true, None).unwrap();
        let (px, w, h) = c.stamp_of((230.0, 30.0), |c, f| {
            c.fill([1.0; 3], 1.0, crate::draw::Box::new(0.0, 0.0, 230.0, 30.0), 0.0);
            let _ = f.write(c, "The night ferry leaves at 21:45", crate::timers::TYPED, [0.0; 3], crate::draw::Box::new(8.0, 4.0, 220.0, 20.0));
        }).unwrap();
        let t = std::time::Instant::now();
        let s = read(&Shot { px: px.iter().flat_map(|p| p.to_le_bytes()).collect(), w, h });
        println!("read {s:?} in {} ms", t.elapsed().as_millis());
        if let Some(s) = s { assert!(s.contains("night ferry"), "{s}"); }
    }); }
}
