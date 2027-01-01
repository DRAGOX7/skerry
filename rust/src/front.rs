//! What the closed island shows, and what goes beside it. One thing is on the island; the next one that is going on waits in the bubble.

use super::*;
use crate::agents::State;
use crate::watch::Level;

/// Something that is going on. The bubble takes the first one after the one on the island, in this order.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode { Timer, Agent, /** Copying files, an installer, a script. */ Job, /** A download. */ Load, Music }
pub const TURNS: [Mode; 5] = [Mode::Timer, Mode::Agent, Mode::Job, Mode::Load, Mode::Music];
/// The island itself takes the first of these.
const FIRST: [Mode; 5] = [Mode::Timer, Mode::Agent, Mode::Music, Mode::Job, Mode::Load];

/// A job or a download: how far it is when that is known, and whether its ring holds an arrow.
#[derive(Clone, PartialEq, Debug)]
pub struct Going { pub title: String, pub detail: String, pub part: Option<f64>, pub arrow: bool }

/// What the closed island shows.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Shut { #[default] Nothing, On(Mode), /** The volume or the brightness, just changed. */ Level, /** A coding agent is done. */ Done, /** Another song, by name. */ Song, /** The charger is in. */ Charge }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bubble { Todo, On(Mode), Messages, /** An app looks or listens. */ Camera, Mic, /** Nearly empty. */ Battery, /** A download is here. */ Loaded, /** The PC is kept awake. */ Awake }

/// Shown for a moment: a level that glides to where it is now, or an agent that is done.
#[derive(Clone)]
pub struct Peek { pub what: Passing, pub until: Instant }
#[derive(Clone)]
pub enum Passing { Level { sign: &'static str, from: f64, to: f64, since: Instant }, Done(String), Song, /** How full the battery is. */ Charge(f64) }

const GLIDE: f64 = 0.16;
impl Passing {
    /// Where the bar is now.
    pub fn level(&self) -> f64 { let Passing::Level { from, to, since, .. } = self else { return 0.0 }; let k = (since.elapsed().as_secs_f64() / GLIDE).min(1.0); from + (to - from) * (1.0 - (1.0 - k).powi(3)) }
    /// Its usual size.
    pub fn size(&self) -> (f64, f64) { match self { Passing::Song => (410.0, 32.0), Passing::Charge(_) => (330.0, 32.0), _ => LEVEL } }
    pub fn glides(&self) -> bool { matches!(self, Passing::Level { from, to, since, .. } if from != to && since.elapsed().as_secs_f64() < GLIDE + 0.02) }
}

/// As wide and high as the volume is.
pub const LEVEL: (f64, f64) = (350.0, 32.0);
/// How wide the music is while it shows the words.
pub const SINGS: f64 = 440.0;
pub const WORK: (f64, f64) = (400.0, 34.0);

impl Shut {
    /// At its usual size, before you made it larger or smaller.
    pub fn size(self, p: &Page) -> (f64, f64) { let (w, h) = self.usual(p); if p.floats() { (draw::slim(w), h.min(32.0)) } else { (w, h) } }
    /// The same as a notch.
    pub fn usual(self, p: &Page) -> (f64, f64) {
        match self {
            Shut::Nothing => (p.idle_wide(), draw::CLOSED.1),
            Shut::On(Mode::Timer) => timers::PILL,
            Shut::On(Mode::Music) => if p.sings() { (SINGS, draw::CLOSED.1) } else { draw::CLOSED },
            Shut::On(Mode::Job | Mode::Load) => WORK,
            Shut::Level => LEVEL,
            Shut::Song => Passing::Song.size(),
            Shut::Charge => Passing::Charge(0.0).size(),
            _ => (p.agents.pill.as_ref().map_or(420.0, asks::wide), 32.0),
        }
    }
}

/// The volume or the brightness on the closed island. `left`: where it begins. `low`: how much lower its middle is than usual.
pub fn level(c: &Canvas, f: &text::Fonts, p: &Page, left: f64, wide: f64, low: f64) {
    use text::{Face, Side, Style};
    let end = left + wide;
    let name = Style { face: Face::Text, size: 12.5, weight: 600, side: Side::Left };
    let Some(l @ Passing::Level { sign, to, .. }) = &p.passed else {
        match &p.passed {
            Some(Passing::Song) => {
                c.small_cover(draw::Box::new(left + 12.0, 5.0 + low, 22.0, 22.0));
                crate::asks::pair(c, f, (&p.song.title, name, colour::WHITE), (&p.song.artist, Style { weight: 400, ..name }, page::GREY), draw::Box::new(left + 44.0, 7.2 + low, wide - 44.0 - 24.0 - draw::BARS, 16.8));
            }
            Some(Passing::Charge(l)) => {
                let _ = f.write(c, "Charging", name, colour::WHITE, draw::Box::new(left + 14.4, 7.8 + low, 120.0, 16.8));
                crate::widgets::battery(c, draw::Box::new(end - 41.0, 9.6 + low, 27.0, 13.0), *l, true);
                f.even(|| { let _ = f.write(c, &format!("{}%", (l * 100.0).round()), Style { side: Side::Right, ..name }, timers::GREEN, draw::Box::new(end - 48.0 - 60.0, 7.8 + low, 60.0, 16.8)); });
            }
            _ => {}
        }
        return;
    };
    let _ = f.write(c, sign, Style { face: Face::Icons, size: 15.0, weight: 400, side: Side::Middle }, colour::WHITE, draw::Box::new(left + 12.4, 8.0 + low, 19.2, 16.0));
    let track = draw::Box::new(end - 162.8, 13.0 + low, 118.4, 6.0);
    c.slider(draw::Box { y: track.y - 5.0, h: 16.0, ..track }, 6.0, l.level(), None, false, false, false);
    f.even(|| { let _ = f.write(c, &format!("{}", (to * 100.0).round()), Style { face: Face::Text, size: 11.5, weight: 600, side: Side::Right }, page::GREY, draw::Box::new(end - 54.0, 8.4 + low, 40.0, 15.2)); });
}

/// A job or a download on the closed island.
pub fn work(c: &Canvas, f: &text::Fonts, p: &Page, left: f64, wide: f64, low: f64) {
    use text::{Face, Side, Style};
    let Some(g) = &p.working else { return };
    load_ring(c, left + 20.0, 17.0 + low, g.part, p.spin, g.arrow);
    let (big, small) = (Style { face: Face::Text, size: 12.5, weight: 600, side: Side::Left }, Style { face: Face::Text, size: 12.0, weight: 400, side: Side::Right });
    let (end, d) = (left + wide - 22.0, f.width(&g.detail, small).min(200.0) + 2.0);
    let _ = f.write(c, &g.title, big, colour::WHITE, draw::Box::new(left + 39.2, 8.0 + low, end - d - 10.0 - left - 39.2, 16.8));
    f.even(|| { let _ = f.write(c, &g.detail, small, page::GREY, draw::Box::new(end - d, 8.8 + low, d, 16.0)); });
}

/// A ring 20 across around this point. It fills from the top as far as the work is, or a part of it turns.
pub fn load_ring(c: &Canvas, x: f64, y: f64, part: Option<f64>, spin: f64, arrow: bool) {
    const R: f64 = 8.875;
    c.arc((x, y, R), 0.0, 1.0, 2.25, (timers::BLUE, timers::DIM), false);
    c.arc((x, y, R), if part.is_some() { 0.0 } else { spin + 90.0 }, part.unwrap_or(0.28), 2.25, (timers::BLUE, 1.0), false);
    if arrow { let at = |a: f64, b: f64| (x - 10.0 + a, y - 10.0 + b); c.stroke(&[at(10.0, 5.8), at(10.0, 13.4)], 1.8); c.stroke(&[at(6.9, 10.6), at(10.0, 13.7), at(13.1, 10.6)], 1.8); }
}

/// It closes, and a tick pops up in it.
fn loaded_ring(c: &Canvas, x: f64, y: f64, spin: f64, since: f64) {
    const R: f64 = 8.875;
    let out = |k: f64| 1.0 - (1.0 - k.min(1.0)).powi(3);
    c.arc((x, y, R), 0.0, 1.0, 2.25, (timers::GREEN, timers::DIM), false);
    c.arc((x, y, R), spin + 90.0, 0.28 + 0.72 * out(since / 0.38), 2.25, (timers::GREEN, 1.0), false);
    let u = 1.0 - (since / 0.42).min(1.0);
    let size = 0.4 + 0.6 * (1.0 - (u * u * u - u * 0.5 * (u * std::f64::consts::PI).sin()));
    let at = |a: f64, b: f64| (x + (a - 10.0) * size, y + (b - 10.0) * size);
    c.stroke(&[at(6.4, 10.3), at(9.0, 12.9), at(13.7, 7.6)], 1.8 * size);
}

/// What is in the bubble.
pub fn bubble(c: &Canvas, f: &text::Fonts, p: &Page, b: draw::Box) {
    use text::{Face, Side, Style};
    let sign = |s: &str, ink| { let _ = f.write(c, s, Style { face: Face::Icons, size: 13.0, weight: 400, side: Side::Middle }, ink, b); };
    match p.besides {
        Bubble::Todo => sign("\u{EA8F}", timers::ORANGE),
        Bubble::Messages => sign("\u{E8BD}", c.accent_or(p.tone())),
        Bubble::On(Mode::Agent) => sign(if p.agents.primary().is_some_and(|s| s.state == State::Waiting) { "\u{EA3B}" } else { "\u{E943}" }, timers::ORANGE),
        Bubble::On(Mode::Timer) => { let (share, ink) = timers::ring(p); c.ring(b.x + b.w / 2.0, b.y + b.h / 2.0, 8.75, share, ink, timers::DIM); }
        Bubble::On(m @ (Mode::Job | Mode::Load)) => crate::senses::ring(c, p, if m == Mode::Job { p.job.as_ref() } else { p.load.as_ref() }, b.x + b.w / 2.0, b.y + b.h / 2.0),
        Bubble::Loaded => loaded_ring(c, b.x + b.w / 2.0, b.y + b.h / 2.0, p.spin, if p.set.get(Item::Motion) == 2 { 1.0 } else { p.popped.map_or(1.0, |t| t.elapsed().as_secs_f64()) }),
        Bubble::Camera => sign("\u{E714}", timers::GREEN),
        Bubble::Mic => sign("\u{E720}", timers::ORANGE),
        Bubble::Battery => sign("\u{EBA0}", page::RED),
        Bubble::Awake => sign("\u{EC32}", timers::ORANGE),
        Bubble::On(Mode::Music) => c.small_cover(draw::Box::new(b.x + b.w / 2.0 - 9.0, b.y + b.h / 2.0 - 9.0, 18.0, 18.0)),
    }
}

/// A swap keeps its place through a short pause.
const PAUSE: Duration = Duration::from_secs(120);

/// The next thing that is going on after the one on the island.
fn next(shut: Shut, on: impl Fn(Mode) -> bool) -> Option<Mode> {
    let now = if let Shut::On(m) = shut { TURNS.iter().position(|t| *t == m) } else { None };
    (1..=TURNS.len()).map(|i| TURNS[(now.map_or(i - 1, |n| n + i)) % TURNS.len()]).find(|m| shut != Shut::On(*m) && on(*m))
}

impl Island {
    fn going(&self, m: Mode) -> bool { match m { Mode::Timer => self.page.clocks.compact().is_some(), Mode::Agent => self.page.agents.active() > 0, Mode::Job => self.page.job.is_some(), Mode::Load => self.page.load.is_some(), Mode::Music => self.shows_song() } }
    fn agent_waits(&self) -> bool { self.page.agents.primary().is_some_and(|s| s.state == State::Waiting) }

    /// What you put in front while it is going on: by a swap, or else in the settings. An agent that needs you goes before both.
    fn in_front(&mut self) -> Option<Mode> {
        let mut m = [None, Some(Mode::Agent), Some(Mode::Music)][self.page.set.get(Item::InFront) as usize].filter(|m| self.going(*m));
        if let Some((f, seen)) = self.front {
            if self.going(f) { self.front = Some((f, Instant::now())); m = Some(f); } else if seen.elapsed() > PAUSE { self.front = None; }
        }
        if m.is_some() && self.agent_waits() { Some(Mode::Agent) } else { m }
    }

    /// Settles what is on the closed island and what is beside it.
    pub fn arrange(&mut self) {
        let front = self.in_front();
        // a short notice leaves the bubble where it is
        let told = !matches!(self.page.front(), page::Front::Closed | page::Front::Brief);
        self.page.shut = match &self.page.peek {
            Some(p) => match p.what { Passing::Level { .. } => Shut::Level, Passing::Done(_) => Shut::Done, Passing::Song => Shut::Song, Passing::Charge(_) => Shut::Charge },
            None => front.or_else(|| FIRST.into_iter().find(|m| self.going(*m))).map_or(Shut::Nothing, Shut::On),
        };
        if let Shut::On(m @ (Mode::Job | Mode::Load)) = self.page.shut { self.page.working = if m == Mode::Job { self.page.job.clone() } else { self.page.load.clone() }; }
        let (alarm, two) = (self.alarm(), self.page.set.on(Item::Two));
        // a look at the volume does not shuffle things around
        let passing = self.page.peek.is_some() || self.page.brief.is_some();
        let p = &self.page;
        self.page.beside = if told { None } else if alarm.is_some() { alarm } else if passing {
            p.beside.filter(|b| match b { Bubble::Camera | Bubble::Mic | Bubble::Battery | Bubble::Loaded => false, Bubble::On(Mode::Load) => two && p.load.is_some(), _ => true })
        } else if !p.todos.unseen.is_empty() { Some(Bubble::Todo) } else {
            let other = if two { next(p.shut, |m| if m == Mode::Music { p.song.there && p.song.playing } else { self.going(m) }) } else { None };
            other.map(Bubble::On).or((!p.inbox.missed.is_empty() && p.set.on(Item::Notify) && p.set.on(Item::Bubble)).then_some(Bubble::Messages)).or(p.controls.awake.then_some(Bubble::Awake))
        };
        if let Some(b) = self.page.beside { self.page.besides = b; }
    }

    /// The bubble holds something that can take the island. An agent that needs you is not moved away.
    fn can_swap(&self) -> bool { !(self.agent_waits() && self.page.shut == Shut::On(Mode::Agent)) && matches!(self.page.beside, Some(Bubble::On(m)) if self.going(m)) }

    /// A right click on the bubble: the two trade places.
    pub fn swap(&mut self, at: (f64, f64)) -> bool {
        let Some(Bubble::On(m)) = self.page.beside.filter(|_| self.can_swap()) else { return false };
        (self.front, self.swapped, self.opens) = (Some((m, Instant::now())), Some(at), None);
        self.page.peek = None;
        self.aim();
        true
    }

    /// Pointing opens the island, but not at a bubble that can be swapped, or there would be no time to. And not when the island
    /// only slid under the pointer.
    pub fn pointing_opens(&mut self, at: (f64, f64)) -> bool {
        if self.swapped.is_some_and(|s| (s.0 - at.0).hypot(s.1 - at.1) >= 8.0) { self.swapped = None; }
        self.swapped.is_none() && !(self.on_bell && self.can_swap())
    }

    /// The page that the bubble stands for.
    pub fn bubble_tab(&self) -> Tab { match self.page.beside { Some(Bubble::On(Mode::Timer)) => Tab::Timer, Some(Bubble::On(Mode::Agent)) => Tab::Agents, Some(Bubble::On(Mode::Music)) => Tab::Home, Some(Bubble::Messages) => Tab::Messages, Some(Bubble::Todo) => Tab::Notes, None | Some(Bubble::On(_) | Bubble::Loaded) => self.page.tab, _ => Tab::Controls } }

    /// Shows something for a moment on the closed island. It takes the place of what was told before.
    pub fn peek(&mut self, what: Passing, secs: f64) -> Result<()> {
        if self.open || self.gone || self.page.brief.is_none() && self.asks() { return Ok(()); }
        if self.page.brief.take().is_some() { self.point(None); }
        if !matches!(what, Passing::Done(_)) { self.page.passed = Some(what.clone()); }
        self.page.peek = Some(Peek { what, until: Instant::now() + Duration::from_secs_f64(secs) });
        self.aim();
        self.whole()
    }

    /// The volume or the brightness changed.
    pub fn heard(&mut self, l: Level) -> Result<()> {
        if !self.page.set.on(Item::Hud) { return Ok(()); }
        let (sign, to) = match l { Level::Volume(v, muted) => (mixer::loud(v, muted), if muted { 0.0 } else { v }), Level::Bright(v) => ("\u{E706}", v) };
        let from = match &self.page.peek { Some(Peek { what: w @ Passing::Level { .. }, .. }) if !self.still => w.level(), _ => to };
        self.peek(Passing::Level { sign, from, to, since: Instant::now() }, 1.6)
    }

    /// Its moment is over. True when the island looks different now.
    pub fn end_peek(&mut self, wait: &mut Duration) -> bool {
        let Some(p) = &self.page.peek else { return false };
        *wait = (*wait).min(p.until.saturating_duration_since(Instant::now()).max(Duration::from_millis(1)));
        if Instant::now() < p.until { return false; }
        self.page.peek = None;
        self.aim();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bubble_takes_the_next_one() {
        let all = |on: &'static [Mode]| move |m: Mode| on.contains(&m);
        assert_eq!(next(Shut::On(Mode::Timer), all(&[Mode::Timer, Mode::Agent, Mode::Music])), Some(Mode::Agent));
        assert_eq!(next(Shut::On(Mode::Agent), all(&[Mode::Timer, Mode::Agent, Mode::Music])), Some(Mode::Music));
        assert_eq!(next(Shut::On(Mode::Music), all(&[Mode::Timer, Mode::Music])), Some(Mode::Timer));
        assert_eq!(next(Shut::On(Mode::Music), all(&[Mode::Music])), None);
        assert_eq!(next(Shut::Nothing, all(&[Mode::Agent])), Some(Mode::Agent));
    }

    #[test]
    fn a_level_glides() {
        let p = |ago: u64| Passing::Level { sign: "", from: 0.0, to: 1.0, since: Instant::now() - Duration::from_millis(ago) };
        assert!(p(0).level() < 0.2 && p(0).glides() && p(80).level() > 0.8 && p(400).level() == 1.0 && !p(400).glides());
    }
}
