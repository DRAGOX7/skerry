//! Translates what you type. Only that is sent, to MyMemory. Places are in points from the page's top left, as the C# island
//! lays them out.

use crate::asks::{icon, pill};
use crate::colour::{Rgb, WHITE};
use crate::draw::{Box, Canvas};
use crate::field::Field;
use crate::json;
use crate::options::CARD;
use crate::page::{Page, Spot, DARK, GREY};
use crate::settings::Item;
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::timers::{BLUE, FIELD_FILL, FILL1, SMALL};
use crate::web::escape;
use std::time::Instant;
use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList;

/// The code, its name, and what its speakers call it.
pub const LANGUAGES: [(&str, &str, &str); 16] = [("en", "English", "English"), ("ar", "Arabic", "العربية"), ("es", "Spanish", "Español"), ("fr", "French", "Français"), ("de", "German", "Deutsch"), ("tr", "Turkish", "Türkçe"), ("zh-CN", "Chinese", "中文"), ("ja", "Japanese", "日本語"), ("ko", "Korean", "한국어"), ("ru", "Russian", "Русский"), ("it", "Italian", "Italiano"), ("pt", "Portuguese", "Português"), ("hi", "Hindi", "हिन्दी"), ("ur", "Urdu", "اردو"), ("fa", "Persian", "فارسی"), ("he", "Hebrew", "עברית")];
/// More than this is not taken at once.
pub const MOST: usize = 480;

/// A whole code, or only its first part, like "en" of "en-GB".
pub fn find(code: &str) -> Option<usize> {
    let first = |c: &str| c.split('-').next().unwrap().to_lowercase();
    LANGUAGES.iter().position(|l| l.0.eq_ignore_ascii_case(code)).or_else(|| LANGUAGES.iter().position(|l| !code.is_empty() && first(l.0) == first(code)))
}

/// The second language of your keyboard, if it has one: that is mostly what you translate into.
pub fn usual() -> usize {
    let name = |id: u16| { let mut b = [0u16; 85]; let n = unsafe { LCIDToLocaleName(id as u32, Some(&mut b), 0) }; String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]) };
    let mut all = [Default::default(); 16];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut all)) }.clamp(0, 16) as usize;
    all[..n].iter().filter_map(|k| find(&name(k.0 as usize as u16))).find(|l| *l != 0).unwrap_or(if find(&name(unsafe { GetUserDefaultUILanguage() })) == Some(0) { 2 } else { 0 })
}

pub fn address(text: &str, to: usize) -> String { format!("https://api.mymemory.translated.net/get?q={}&langpair=autodetect|{}", escape(text), LANGUAGES[to].0) }

/// A translation and the language it came from, or what went wrong.
#[derive(Clone, PartialEq, Debug)]
pub struct Said { pub text: Result<String, String>, pub from: Option<String> }
impl Said { pub fn wrong(why: &str) -> Self { Self { text: Err(why.into()), from: None } } }

pub fn read(b: &[u8], to: usize) -> Said {
    let Some(data) = json::at(b, &["responseData"]) else { return Said::wrong("Translation failed") };
    let status = json::at(b, &["responseStatus"]).and_then(|v| json::number(v).or_else(|| json::text(v)?.parse().ok())).unwrap_or(0.0) as u32;
    let from = json::at(data, &["detectedLanguage"]).and_then(json::text);
    let top = json::at(data, &["translatedText"]).and_then(json::text);
    match status {
        // the same as for the daily limit, but it only means that it is in that language already
        403 if json::at(b, &["responseDetails"]).and_then(json::text).is_some_and(|w| w.to_uppercase().contains("DISTINCT")) => Said { from: Some(LANGUAGES[to].0.into()), ..Said::wrong(&format!("This is already in {}. Pick another language above.", LANGUAGES[to].1)) },
        403 | 429 => Said { from, ..Said::wrong(LIMIT) },
        200 => Said { text: Ok(best(b).unwrap_or(top.unwrap_or_default())), from },
        _ => Said { from, ..Said::wrong(&top.unwrap_or("Translation failed".into())) },
    }
}
pub const LIMIT: &str = "The free daily translation limit is used up. It resets tomorrow.";

/// It mixes what a machine translated with what people once wrote, and those often have words too many. So the machine's goes
/// first, and else the shortest of the best.
fn best(b: &[u8]) -> Option<String> {
    let all: Vec<_> = json::items(json::at(b, &["matches"])?).into_iter().filter_map(|m| {
        let t = json::at(m, &["translation"]).and_then(json::text)?.trim().to_string();
        (!t.is_empty()).then(|| (t, json::at(m, &["match"]).and_then(json::number).unwrap_or(0.0), json::at(m, &["created-by"]).and_then(json::text).as_deref() == Some("MT!")))
    }).collect();
    if let Some(m) = all.iter().find(|m| m.2) { return Some(m.0.clone()); }
    let most = all.iter().map(|m| m.1).fold(f64::MIN, f64::max);
    all.into_iter().filter(|m| m.1 >= most - 0.03).min_by_key(|m| m.0.encode_utf16().count()).map(|m| m.0)
}

pub struct Words {
    pub input: Field,
    pub out: Field,
    pub usual: usize,
    /// When to send what you typed, and which of all requests the last one was.
    pub sends: Option<Instant>,
    pub turn: u32,
    /// The way it goes now: into this one, and whether it was turned round already.
    pub to: usize,
    pub again: bool,
    pub caption: String,
    pub copied: Option<Instant>,
    /// What is on show is a translation, not an error.
    pub fine: bool,
    pub wrong: bool,
    pub from: Option<usize>,
    pub chips: f64,
    pub in_scroll: f64,
    pub out_scroll: f64,
}
impl Default for Words { fn default() -> Self { Self { input: Field::sized(MOST, true), out: Field::sized(20000, true), usual: 0, sends: None, turn: 0, to: 0, again: false, caption: String::new(), copied: None, fine: false, wrong: false, from: None, chips: 0.0, in_scroll: 0.0, out_scroll: 0.0 } } }

/// The language you translate into.
pub fn target(p: &Page) -> usize { match p.set.get(Item::Target) { 0 => p.words.usual, n => n as usize - 1 } }

/// Takes in what came back. `Some`: ask again, into this other language: it was written in the one you wanted.
pub fn take(w: &mut Words, r: Said) -> Option<usize> {
    let from = r.from.as_deref().and_then(find);
    if from == Some(w.to) && !w.again { let other = if w.to == 0 { w.usual } else { 0 }; if other != w.to { (w.again, w.to) = (true, other); return Some(other); } }
    (w.out_scroll, w.copied) = (0.0, None);
    match r.text {
        Err(e) => { (w.fine, w.wrong, w.caption) = (false, true, "ERROR".into()); w.out.fill(&e); }
        Ok(t) => { (w.fine, w.wrong, w.from, w.caption) = (true, false, from, format!("{}  →  {}", from.map_or("Detected", |f| LANGUAGES[f].1), LANGUAGES[w.to].1).to_uppercase()); w.out.fill(&t); }
    }
    None
}

pub const INPUT: Box = Box::new(22.4, 78.4, 292.0, 132.0);
pub const WRITTEN: Box = Box::new(36.0, 89.6, 268.0, 86.4);
pub const TYPE: Style = Style { face: Text, size: 14.0, weight: 400, side: Left };
pub const OUTPUT: Box = Box::new(326.4, 78.4, 292.0, 132.0);
pub const OUT: Box = Box::new(340.0, 105.6, 270.4, 69.6);
const CHIPS: Box = Box::new(45.6, 46.4, 572.8, 24.0);
pub const ROW: Box = Box::new(44.0, 44.0, 577.0, 29.0);

/// The chosen one comes first.
fn chips(f: &Fonts, p: &Page) -> Vec<(usize, Box)> {
    let (now, mut x) = (target(p), CHIPS.x - p.words.chips);
    std::iter::once(now).chain((0..LANGUAGES.len()).filter(|i| *i != now)).map(|i| { let w = f.width(LANGUAGES[i].2, SMALL) + 20.0; let b = Box { x, w, ..CHIPS }; x += w + 6.4; (i, b) }).collect()
}
pub fn chips_end(f: &Fonts, p: &Page) -> f64 { chips(f, p).last().map_or(0.0, |(_, b)| (b.x + b.w + 6.4 + p.words.chips - CHIPS.x - CHIPS.w).max(0.0)) }

pub fn places(f: &Fonts, p: &Page) -> Vec<(Spot, Box, Box)> {
    let mut all = vec![(Spot::Words2, INPUT, crate::page::NOWHERE)];
    for (i, b) in chips(f, p) {
        let (a, z) = (b.x.max(CHIPS.x), (b.x + b.w).min(CHIPS.x + CHIPS.w));
        if z > a { all.push((Spot::Into(i), Box { x: a, w: z - a, ..b }, ROW)); }
    }
    for (s, x) in [(Spot::Paste, 280.0), (Spot::Swap, 559.2), (Spot::CopyOut, 584.8)] { let b = Box::new(x, 178.4, 25.6, 25.6); all.push((s, b, Box::new(x - 1.0, 177.4, 27.6, 27.6))); }
    all
}

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let (w, left) = (&p.words, c.edge());
    let at = |b: Box| Box { x: b.x + left, ..b };
    let caption = Style { size: 11.0, side: Left, ..SMALL };
    let write = |s: &str, style, ink: Rgb, b| { let _ = f.write(c, s, style, ink, at(b)); };
    write("TO", caption, GREY, Box::new(24.0, 51.2, 20.0, 14.4));
    let all = chips(f, p);
    c.inside(at(CHIPS), &|| for (n, (i, b)) in all.iter().enumerate() {
        if b.x > CHIPS.x + CHIPS.w || b.x + b.w < CHIPS.x { continue; }
        pill(c, f, p, Spot::Into(*i), *b, LANGUAGES[*i].2, SMALL, (WHITE, if n == 0 { 1.0 } else { FILL1 }), if n == 0 { [0.0; 3] } else { WHITE }, true);
    });
    c.shade_side(at(Box::new(CHIPS.x + CHIPS.w * 0.93, CHIPS.y - 1.0, CHIPS.w * 0.07 + 1.0, CHIPS.h + 2.0)), false);

    let blue = p.tone().unwrap_or(BLUE);
    c.fill(FIELD_FILL, 1.0, at(INPUT), 16.0);
    c.pen(at(INPUT), 16.0, 1.0);
    if w.input.typing { c.outline(blue, at(INPUT), 16.0); }
    if w.input.text.is_empty() { write("Type or paste text…", TYPE, DARK, Box { h: 18.4, ..WRITTEN }); }
    if !w.input.text.is_empty() || w.input.typing { let _ = f.note(c, &w.input, TYPE, WHITE, blue, at(WRITTEN), w.in_scroll); }
    icon(c, f, p, Spot::Paste, Box::new(280.0, 178.4, 25.6, 25.6), "\u{E77F}", 12.0, GREY);

    c.fill(CARD, 1.0, at(OUTPUT), 16.0);
    write(if w.copied.is_some() { "COPIED" } else { &w.caption }, caption, GREY, Box::new(340.0, 88.0, 270.4, 14.4));
    if !w.out.text.is_empty() { let _ = f.note(c, &w.out, TYPE, if w.wrong { GREY } else { WHITE }, blue, at(OUT), w.out_scroll); }
    icon(c, f, p, Spot::Swap, Box::new(559.2, 178.4, 25.6, 25.6), "\u{E8AB}", 12.0, GREY);
    icon(c, f, p, Spot::CopyOut, Box::new(584.8, 178.4, 25.6, 25.6), "\u{E8C8}", 12.0, GREY);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_by_their_code() {
        assert_eq!(["en-GB", "AR", "zh-TW", "he", "xx", "", "zh-CN"].map(|c| find(c).map(|i| LANGUAGES[i].1)), [Some("English"), Some("Arabic"), Some("Chinese"), Some("Hebrew"), None, None, Some("Chinese")]);
        assert!(usual() < 16);
        assert_eq!(address("a&b", 1), "https://api.mymemory.translated.net/get?q=a%26b&langpair=autodetect|ar");
    }

    #[test]
    fn the_best_of_what_comes_back() {
        let one = |m: &str| read(format!(r#"{{"responseStatus":200,"responseData":{{"translatedText":"top","detectedLanguage":"en"}},"matches":{m}}}"#).as_bytes(), 1).text.unwrap();
        assert_eq!(one(r#"[{"translation":"people's own","match":1,"created-by":"x"},{"translation":"machine","match":0.8,"created-by":"MT!"}]"#), "machine");
        assert_eq!(one(r#"[{"translation":"the long one","match":0.99},{"translation":"short","match":0.97},{"translation":"x","match":0.5}]"#), "short");
        assert_eq!([one("[]"), one("\"\"")], ["top", "top"]);
    }

    #[test]
    fn what_goes_wrong_is_said() {
        let t = |b: &str| read(b.as_bytes(), 1);
        assert_eq!(t(r#"{"responseStatus":"403","responseDetails":"PLEASE SELECT TWO DISTINCT LANGUAGES","responseData":{"translatedText":"x"}}"#), Said { from: Some("ar".into()), text: Err("This is already in Arabic. Pick another language above.".into()) });
        assert_eq!(t(r#"{"responseStatus":429,"responseData":{}}"#).text, Err(LIMIT.into()));
        assert_eq!(t(r#"{"responseStatus":500,"responseData":{"translatedText":"Down"}}"#).text, Err("Down".into()));
        assert_eq!(t("<html>").text, Err("Translation failed".into()));
    }

    #[test]
    fn written_in_the_language_you_wanted() {
        let mut w = Words { to: 1, usual: 1, ..Default::default() };
        assert_eq!(take(&mut w, Said { from: Some("ar".into()), text: Err("x".into()) }), Some(0));
        assert_eq!(take(&mut w, Said { from: Some("ar".into()), text: Ok("boat".into()) }), None);
        assert_eq!((w.caption.as_str(), w.out.string().as_str(), w.fine), ("ARABIC  →  ENGLISH", "boat", true));
    }
}
