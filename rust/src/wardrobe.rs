//! The pieces of cloth under the words. Each is painted once, on a thread, and kept as long as it may be needed.

use crate::city::{City, Frame, Moves};
use crate::cloth::{paint, Cloth, Cut, Want};
use crate::page::{Front, Page, Tab};
use crate::paper::{self, Scene};
use crate::skin::Skin;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};

pub const CLOTH: u32 = WM_APP + 18;

const COMES: f64 = 0.16;
const GOES: f64 = 0.3;

#[derive(Default)]
pub struct Wardrobe {
    all: Vec<Arc<Cloth>>,
    came: Arc<Mutex<Vec<(u32, Cloth)>>>,
    asked: Vec<(Cut, f64)>,
    /// What was asked for before the look changed is thrown away.
    turn: u32,
    /// The piece that is worn now, and the one before it, and since when.
    now: Option<Cut>,
    old: Option<Cut>,
    since: Option<Instant>,
    /// Windows makes the glass: none is painted.
    pub live: bool,
    /// The city for each piece that has been needed, what moves in it, and whether it has to be drawn again.
    cities: Vec<(Cut, City, f64)>, pub moves: Moves, pub fresh: bool, drawn: Option<(Cut, Frame)>, pictures: u32,
    /// What the glass shows.
    pub scene: Option<Arc<Scene>>,
}

/// The piece for what the island shows now: bright where there is nothing to read, dark behind words.
pub fn wanted(p: &Page) -> Option<Cut> {
    let s = p.skin();
    if !s.clothed() || p.is_line() { return None; }
    use crate::front::{Mode, Shut};
    let front = if p.hung() { Front::Closed } else { p.front() };
    Some(match front {
        Front::Notice | Front::Roll | Front::Ask | Front::Quiz => if s.paper() { Cut::Words } else { Cut::Page },
        Front::Brief => if s == Skin::Sketch && p.brief.as_ref().is_some_and(|b| b.bar == 0.0 && matches!(b.what, crate::messages::Brief::Message(_))) { Cut::Message } else { Cut::Words },
        Front::Page => if p.tab == Tab::Home { Cut::Home } else if s.paper() && p.tab == Tab::Find { Cut::Words } else { Cut::Page },
        Front::Closed => match p.shut {
            Shut::On(Mode::Music) => if p.sings() { Cut::Words } else { Cut::Small },
            Shut::Nothing => if p.idle.is_empty() { Cut::Small } else { Cut::Words },
            _ => Cut::Words,
        },
    })
}

impl Wardrobe {
    pub fn clear(&mut self) { self.turn += 1; self.all.clear(); self.asked.clear(); self.cities.clear(); self.drawn = None; (self.now, self.old, self.since, self.scene) = (None, None, None, None); }

    fn has(&self, cut: Cut, tall: f64) -> bool { self.all.iter().any(|c| c.cut == cut && c.tall == tall) }

    /// Chooses the piece for now, and has painted what may be next. True when another one is worn.
    pub fn choose(&mut self, p: &Page, scale: f64, still: bool) -> bool {
        let Some(cut) = wanted(p).filter(|_| !(p.skin() == Skin::Glass && (self.live || self.scene.is_none()))) else { let was = self.now.take().is_some(); (self.old, self.since) = (None, None); return was; };
        let skin = p.skin();
        let floats = p.floats();
        if self.all.iter().any(|c| c.scale != scale || c.floats != floats || c.skin != skin) { self.all.clear(); self.asked.clear(); self.turn += 1; }
        if skin == Skin::Pixel { return self.wear(cut, still); }
        // only a window on the music page needs to know how high that is
        let high = |c: Cut| if c == Cut::Home { crate::draw::OPEN.1 } else { 0.0 };
        let mut need = vec![Cut::Small, Cut::Words, Cut::Home];
        if skin.fabric() || skin == Skin::Sketch { need.push(Cut::Message); }
        if p.open || cut == Cut::Page { need.push(Cut::Page); } else {
            // the largest is kept only while it can be seen
            if !matches!(self.now, Some(Cut::Page)) && !matches!(self.old, Some(Cut::Page)) { self.all.retain(|c| c.cut != Cut::Page); self.asked.retain(|a| a.0 != Cut::Page); }
        }
        need.sort_by_key(|c| *c != cut);
        let need: Vec<_> = need.into_iter().map(|c| (c, high(c))).filter(|(c, h)| !self.has(*c, *h) && !self.asked.contains(&(*c, *h))).collect();
        if !need.is_empty() {
            self.asked.extend(&need);
            let (came, turn, scene) = (self.came.clone(), self.turn, self.scene.clone());
            let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
            std::thread::spawn(move || for (cut, tall) in need {
                let want = Want { skin, cut, scale, floats, tall };
                let c = match &scene { Some(s) if skin == Skin::Glass => { let ((wide, high), px) = paper::frost(want, s); Cloth { skin, cut, scale, floats, tall, wide, high, px, cell: 1.0 / scale, turn: 0 } } _ => paint(want) };
                came.lock().unwrap().push((turn, c));
                unsafe { let _ = PostThreadMessageW(thread, CLOTH, WPARAM(0), LPARAM(0)); }
            });
        }
        self.wear(cut, still)
    }
    fn wear(&mut self, cut: Cut, still: bool) -> bool {
        if self.now == Some(cut) { return false; }
        self.old = if still { None } else { self.now };
        self.since = (!still && self.now.is_some()).then(Instant::now);
        self.now = Some(cut);
        true
    }

    pub fn drawn_at(&self) -> f64 { self.drawn.map_or(-1.0, |d| d.1.hour) }

    /// Draws the piece of the city that shows, if the island's size, the hour or what moves is another one since.
    pub fn draw_city(&mut self, p: &Page, scale: f64, size: (f64, f64), folder: &Option<std::path::PathBuf>, bubble: bool) {
        if p.skin() != Skin::Pixel { return; }
        let Some(cut) = wanted(p) else { return };
        let music = p.front() == Front::Closed && p.shut == crate::front::Shut::On(crate::front::Mode::Music);
        let hour = hour(folder);
        let f = Frame { wide: size.0, high: size.1, hour, beside: music };
        let later = self.drawn_at() != hour;
        self.cities.retain(|c| c.2 == scale && (c.0 != Cut::Page || p.open || cut == Cut::Page));
        if self.drawn != Some((cut, f)) || std::mem::take(&mut self.fresh) { self.drawn = Some((cut, f)); self.picture(cut, scale, f, self.moves, p.floats()); }
        // the small bubble: a corner of the same city, dark because of the sign on it
        if bubble && cut != Cut::Words && (later || !self.all.iter().any(|c| c.cut == Cut::Words)) { self.picture(Cut::Words, scale, Frame { wide: 420.0, high: 60.0, hour, beside: false }, Moves::default(), p.floats()); }
    }
    fn picture(&mut self, cut: Cut, scale: f64, f: Frame, m: Moves, floats: bool) {
        let i = self.cities.iter().position(|c| c.0 == cut).unwrap_or_else(|| { self.cities.push((cut, City::new(cut, scale), scale)); self.cities.len() - 1 });
        self.pictures += 1;
        let c = self.cities[i].1.draw(f, m, floats, self.pictures);
        self.all.retain(|o| o.cut != cut);
        self.all.push(Arc::new(c));
    }

    /// Takes what has been painted. True when that is worn now.
    pub fn take(&mut self) -> bool {
        let mut worn = false;
        for (turn, c) in std::mem::take(&mut *self.came.lock().unwrap()) {
            if turn != self.turn { continue; }
            self.asked.retain(|a| *a != (c.cut, c.tall));
            worn |= Some(c.cut) == self.now || c.cut == Cut::Words;
            self.all.retain(|o| o.cut != c.cut);
            self.all.push(Arc::new(c));
        }
        worn
    }

    pub fn moving(&self) -> bool { self.since.is_some() }

    /// What to wear now and how strongly each is seen: the last one goes more slowly than the new one comes.
    pub fn worn(&mut self, bubble: bool, hung: bool) -> Vec<(Arc<Cloth>, f64)> {
        let t = self.since.map_or(9.0, |s| s.elapsed().as_secs_f64());
        if t >= GOES { (self.since, self.old) = (None, None); }
        let mut v = vec![];
        let mut add = |cut: Option<Cut>, seen: f64| if let Some(c) = cut.and_then(|cut| self.all.iter().find(|c| c.cut == cut)) { if !v.iter().any(|(o, _): &(Arc<Cloth>, f64)| o.cut == c.cut) { v.push((c.clone(), seen)); } };
        add(self.old, 1.0 - (t / GOES).min(1.0));
        add(self.now, (t / COMES).min(1.0));
        if bubble { add(Some(Cut::Words), 0.0); }
        if hung { add(Some(Cut::Message), 0.0); }
        v
    }
}

/// The hour in steps of five minutes. Tests choose it with a file.
pub fn hour(folder: &Option<std::path::PathBuf>) -> f64 {
    thread_local!(static TOLD: std::cell::OnceCell<Option<f64>> = const { std::cell::OnceCell::new() });
    TOLD.with(|t| *t.get_or_init(|| folder.as_ref().and_then(|d| std::fs::read_to_string(d.join("hour.txt")).ok()).and_then(|t| t.trim().parse().ok()))).unwrap_or_else(|| (crate::when::local().rem_euclid(86400.0) / 300.0).floor() / 12.0)
}
