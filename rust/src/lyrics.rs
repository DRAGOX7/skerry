//! The words of a song, line by line, from LRCLIB (free, no key). What is sent: its title, its artist, its album and how long it is.

use crate::{json, web};
use crate::web::Fail;
use crate::*;
use std::result::Result;

/// From when on a line is sung, in seconds.
#[derive(Clone, PartialEq, Debug)]
pub struct Line(pub f64, pub String);
pub type Lines = Option<Arc<Vec<Line>>>;

/// A line comes this much before it is sung.
const EARLY: f64 = 0.25;
const BESIDES: [&str; 11] = ["official", "video", "audio", "lyric", "visualizer", "visualiser", "remaster", "hd", "4k", "mv", "live"];

/// Without "(Official Video)" and the like.
fn clean(title: &str) -> String {
    let mut s = title.to_string();
    let mut from = 0;
    while let Some(a) = s[from..].find(['(', '[']).map(|i| i + from) {
        let Some(z) = s[a..].find([')', ']']).map(|i| i + a) else { break };
        let inside = s[a + 1..z].to_lowercase();
        if BESIDES.iter().any(|w| inside.contains(w)) { let end = s[..a].trim_end().len(); s.replace_range(end..=z, ""); from = end; } else { from = z + 1; }
    }
    s.trim().into()
}

fn clean_artist(s: &str) -> String {
    for tail in ["VEVO", "Topic", "Official"] {
        let Some(at) = s.len().checked_sub(tail.len()).filter(|&i| s.is_char_boundary(i) && s[i..].eq_ignore_ascii_case(tail)) else { continue };
        let rest = s[..at].trim_end();
        if tail == "Topic" { if let Some(r) = rest.strip_suffix('-') { return r.trim().into(); } } else { return rest.into(); }
    }
    s.trim().into()
}

fn parse(text: &str) -> Lines {
    let mut all = vec![];
    for raw in text.lines() {
        // one line can be sung more than once: [00:12.00][01:30.50]words
        let (mut rest, mut times) = (raw.trim(), vec![]);
        while let Some((tag, more)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(t) = tag.split_once(':').and_then(|(m, s)| Some(m.parse::<u32>().ok()? as f64 * 60.0 + s.parse::<f64>().ok().filter(|s| s.is_finite())?)) else { break };
            times.push(t);
            rest = more.trim_start();
        }
        all.extend(times.into_iter().map(|t| Line(t, rest.trim().into())));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    (!all.is_empty()).then(|| Arc::new(all))
}

/// The line that is sung now, and in how many seconds the next one comes.
pub fn now(all: &[Line], at: f64) -> (&str, Option<f64>) {
    let n = all.partition_point(|l| l.0 <= at + EARLY);
    (if n == 0 { "" } else { &all[n - 1].1 }, all.get(n).map(|l| l.0 - EARLY - at))
}

/// No words for a song is an answer too. Without a connection there is none.
pub fn find(title: &str, artist: &str, album: &str, length: f64, ask: impl Fn(&str) -> Result<Vec<u8>, Fail>) -> Result<Lines, ()> {
    let mut tries = vec![(clean(title), clean_artist(artist))];
    if let Some((a, t)) = title.split_once(" - ").filter(|x| !x.0.is_empty()) { tries.push((clean(t), a.trim().into())); }
    let hear = |url: &str| match ask(url) { Ok(b) => Ok(Some(b)), Err(Fail::Status(_) | Fail::Big) => Ok(None), Err(_) => Err(()) };
    let words = |b: &[u8]| json::at(b, &["syncedLyrics"]).and_then(json::text).and_then(|s| parse(&s));
    for (t, a) in tries {
        let who = format!("track_name={}&artist_name={}", web::escape(&t), web::escape(&a));
        let mut url = format!("https://lrclib.net/api/get?{who}");
        if !album.trim().is_empty() { url += &format!("&album_name={}", web::escape(album)); }
        if length > 1.0 { url += &format!("&duration={}", length.round()); }
        if let Some(l) = hear(&url)?.and_then(|b| words(&b)) { return Ok(Some(l)); }
        if let Some(l) = hear(&format!("https://lrclib.net/api/search?{who}"))?.and_then(|b| json::items(&b).into_iter().find_map(|i| words(i))) { return Ok(Some(l)); }
    }
    Ok(None)
}

/// Which song's words are wanted, and when to ask for them. Those of the last songs are kept.
#[derive(Default)]
pub struct Singer { turn: u32, due: Option<Instant>, known: Vec<(String, Lines)> }

/// Players often tell the length a moment after the title.
const BEAT: Duration = Duration::from_millis(400);

impl Island {
    fn song_key(&self) -> String { let s = &self.page.song; format!("{}\n{}", s.artist, s.title) }

    /// Another song plays, or you switched the words on or off.
    pub fn new_words(&mut self) {
        (self.page.lines, self.page.line, self.page.line_at) = (None, String::new(), None);
        self.singer.turn += 1;
        self.singer.due = (self.page.set.on(Item::Lyrics) && self.page.song.there && !self.page.song.title.trim().is_empty()).then(|| Instant::now() + BEAT);
    }

    pub fn take_lyrics(&mut self, turn: u32, r: Result<Lines, ()>) {
        let Ok(l) = r else { return }; // no connection: it is asked again next time
        if turn != self.singer.turn { return; }
        let key = self.song_key();
        if self.singer.known.len() >= 30 { self.singer.known.remove(0); }
        self.singer.known.push((key, l.clone()));
        self.page.lines = l;
        self.line_up();
        self.aim();
    }

    /// The line that is sung now is there at once.
    pub fn line_up(&mut self) {
        let line = self.page.lines.as_ref().map(|l| now(l, self.page.song.now()).0.to_string()).unwrap_or_default();
        (self.page.line, self.page.line_at) = (line, None);
    }

    /// Asks for the words when it is time, and moves on to the next line. Returns when to look again.
    pub fn tend_song(&mut self) -> windows::core::Result<Duration> {
        let long = Duration::from_secs(2);
        if let Some(d) = self.singer.due {
            if Instant::now() < d { return Ok(d - Instant::now()); }
            self.singer.due = None;
            let key = self.song_key();
            if let Some((_, l)) = self.singer.known.iter().find(|k| k.0 == key) { self.page.lines = l.clone(); self.line_up(); self.aim(); self.song_again()?; } else { self.live.net.lyrics(&self.page.song, self.singer.turn); }
        }
        let shown = if self.open { self.sees(Tab::Home) && self.page.side.is_none() } else { self.page.sings() && self.page.shut == Shut::On(Mode::Music) && !self.asks() && !self.gone };
        let Some(l) = self.page.lines.clone().filter(|_| shown) else { return Ok(long) };
        let (line, next) = now(&l, self.page.song.now());
        if line != self.page.line {
            self.page.line = line.into();
            self.page.line_at = (!self.still).then(Instant::now);
            self.song_again()?;
        }
        Ok(next.filter(|_| self.page.song.playing).map_or(long, |s| Duration::from_secs_f64((s + 0.004).clamp(0.004, 2.0))))
    }

    /// Draws the line again, where it is on show.
    pub fn song_again(&mut self) -> windows::core::Result<()> {
        if self.moving() || self.asks() || self.gone { return Ok(()); }
        if self.open { return self.again(Tab::Home, crate::page::LYRIC_PART); }
        if !self.page.sings() || self.page.shut != Shut::On(Mode::Music) { return Ok(()); }
        let r = self.canvas.words_again(&self.page)?;
        self.canvas.show(self.window, self.at(), Some(r))
    }

    /// A new line is still on its way up. True when it was drawn.
    pub fn slide_line(&mut self) -> windows::core::Result<bool> {
        if self.page.line_at.is_none() { return Ok(false); }
        let over = self.page.slid() >= 1.0;
        if over { self.page.line_at = None; }
        self.song_again()?;
        Ok(!over)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn names_as_people_know_them() {
        assert_eq!(["Night Ferry (Official Video) [4K]", "Night Ferry (Part 2)", "Night Ferry [Live at the pier] (Acoustic)", "Odd (one", "a) (live)"].map(clean), ["Night Ferry", "Night Ferry (Part 2)", "Night Ferry (Acoustic)", "Odd (one", "a)"]);
        assert_eq!(["HarbourVEVO", "Harbour - Topic", "Harbour Official", "Hot Topic", "é"].map(clean_artist), ["Harbour", "Harbour", "Harbour", "Hot Topic", "é"]);
    }

    #[test]
    fn lines_come_a_little_early() {
        let l = parse("[ar:Skerry]\n[00:02.00]second\r\n[00:01.00][01:00.5]first\nno time\n[00:03.00]\n[x:1]bad").unwrap();
        assert_eq!(l.iter().map(|l| (l.0, &*l.1)).collect::<Vec<_>>(), [(1.0, "first"), (2.0, "second"), (3.0, ""), (60.5, "first")]);
        assert_eq!(now(&l, 0.5), ("", Some(0.25)));
        assert_eq!(now(&l, 0.75).0, "first");
        assert_eq!(now(&l, 3.0), ("", Some(57.25)));
        assert_eq!(now(&l, 99.0), ("first", None));
        assert_eq!(parse("nothing timed"), None);
    }

    #[test]
    fn asks_in_turn_and_tells_none_from_offline() {
        let asked = RefCell::new(vec![]);
        let found = find("Skerry - Night Ferry (Audio)", "Some Channel", "", 181.6, |u| { asked.borrow_mut().push(u.to_string()); if u.contains("search") && u.contains("artist_name=Skerry") { Ok(br#"[{"syncedLyrics":null},{"syncedLyrics":"[00:01.00]a line"}]"#.to_vec()) } else { Err(Fail::Status(404)) } });
        assert_eq!(found.unwrap().unwrap()[0], Line(1.0, "a line".into()));
        assert_eq!(asked.borrow().len(), 4);
        assert_eq!(asked.borrow()[0], "https://lrclib.net/api/get?track_name=Skerry%20-%20Night%20Ferry&artist_name=Some%20Channel&duration=182");
        assert_eq!(find("x", "y", "", 0.0, |_| Err(Fail::Status(404))), Ok(None));
        assert_eq!(find("x", "y", "", 0.0, |_| Err(Fail::Away)), Err(()));
    }
}
