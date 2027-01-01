//! What keeps the widgets, the notifications and their notices going: each reader works only while something needs it.

use super::*;
use crate::quiet::Quiet;
use crate::camera::{Camera, Sight};
use crate::draw::Box as Part;
use crate::due::{self, Due};
use crate::feed::{code_in, windows_shows, Feed, Message};
use crate::messages::{icon_of, shorten, Brief, Pop, Reason, Shown, Word};
use crate::online::{lock, normal, unlock, Calendar, For, Got, Net, Which};
use crate::options::{Blank, Section};
use crate::pulse::{battery, Battery, Pulse};
use crate::sky::Place;
use crate::usage::Usage;
use crate::widgets::{due_colour, due_line, due_text, Widget};

pub const FEED: u32 = WM_APP + 9;
pub const NET: u32 = WM_APP + 10;
pub const SIGHT: u32 = WM_APP + 11;
pub const USED: u32 = WM_APP + 12;

pub struct Live {
    /// For tests: everything is made up, in this folder.
    pretend: Option<Option<PathBuf>>,
    pub net: Net,
    feed: Option<Feed>,
    camera: Option<Camera>,
    pulse: Option<Pulse>,
    usage: Usage,
    /// When to ask for the weather again, and for which place and unit the last one was.
    sky: Option<Instant>,
    second: i64,
    calls: Option<Instant>,
    counted: Option<Instant>,
    met: Vec<(String, i64)>,
    prayed: Vec<(i64, bool)>,
}

/// Wakes the island's own thread.
pub fn wake(message: u32) -> impl Fn() + Send + Sync + 'static {
    let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    move || unsafe { let _ = PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0)); }
}

impl Live {
    pub fn new(pretend: Option<Option<PathBuf>>) -> Self {
        let logs = match &pretend { Some(d) => d.clone().unwrap_or_default().join("claude"), None => PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(r".claude\projects") };
        Self { net: Net::new(pretend.clone(), wake(NET)), usage: Usage::new(logs), pretend, feed: None, camera: None, pulse: None, sky: None, second: 0, calls: None, counted: None, met: vec![], prayed: vec![] }
    }
    fn folder(&self) -> Option<&PathBuf> { self.pretend.as_ref().and_then(|p| p.as_ref()) }

    pub fn ask_words(&self, text: String, to: usize, turn: u32) { self.net.words(text, to, turn); }

    /// For tests: pulse.txt has the processor, memory, gigabytes, bytes down and up, the battery's level and whether it charges.
    fn made_up(&self) -> Option<(pulse::Now, Battery)> {
        let t = std::fs::read_to_string(self.folder()?.join("pulse.txt")).ok()?;
        let n: Vec<f64> = t.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        let (&[cpu, memory, used, down, up, level, charging], left) = (n.get(..7)?, n.get(7)) else { return None };
        Some((pulse::Now { cpu, memory, used, net: Some((down, up)) }, Battery { level: (level >= 0.0).then_some(level), charging: charging > 0.0, plugged: charging > 0.0, left: Some(left.map_or(7500, |l| *l as u32)) }))
    }
}

fn v_off(s: &settings::Settings) -> bool { s.get(Item::LowAt) == 0 }

/// The part of an address before its question mark.
fn path(url: &str) -> &str { url.split('?').next().unwrap_or(url) }

impl Island {
    fn write_down(&self, name: &str, text: String) { if let Some(d) = &self.kept_in { store(d, name, text); } }
    pub fn keep_widgets(&self) { self.write_down("widgets.txt", self.page.board.save()); }
    fn keep_dues(&self) { self.write_down("deadlines.txt", due::save(&self.page.board.dues)); }
    fn keep_apps(&self) { self.write_down("apps.txt", self.page.inbox.save()); }
    fn keep_place(&self, name: &str, p: &Option<Place>) { self.write_down(name, p.as_ref().map_or(String::new(), |p| format!("{}\t{}\t{}\t{}\n", p.name.replace(['\t', '\n'], " "), p.lat, p.lon, p.country))); }
    fn keep_link(&self, name: &str, c: &Calendar) { self.write_down(name, c.url.as_ref().and_then(|u| lock(u)).unwrap_or_default()); }

    /// Takes back what was kept.
    pub fn load_live(&mut self) {
        let kept = |name: &str| self.kept_in.as_ref().and_then(|d| std::fs::read_to_string(d.join(name)).ok());
        let place = |name: &str| kept(name).and_then(|t| { let l = t.lines().next()?.to_string(); let c: Vec<_> = l.split('\t').collect(); Some(Place { name: c.first()?.to_string(), lat: c.get(1)?.parse().ok()?, lon: c.get(2)?.parse().ok()?, country: c.get(3)?.to_string() }) });
        let link = |name: &str| kept(name).and_then(|t| unlock(&t));
        let (widgets, city, praying, apps, dues, meetings, moodle) = (kept("widgets.txt"), place("city.txt"), place("prayer.txt"), kept("apps.txt"), kept("deadlines.txt"), link("calendar.key"), link("moodle.key"));
        let b = &mut self.page.board;
        if let Some(t) = widgets { b.load(&t); }
        (b.city, b.praying) = (city, praying);
        if let Some(t) = dues { b.dues = due::load(&t); }
        if meetings.is_some() { b.meetings.follow(meetings); }
        if moodle.is_some() { b.moodle.follow(moodle); }
        if let Some(t) = apps { self.page.inbox.load(&t); }
        self.listen();
    }

    /// Reads Windows' list as long as you want notifications here.
    pub fn listen(&mut self) {
        let on = self.page.set.on(Item::Notify);
        if !on { self.live.feed = None; self.page.inbox.list.clear(); self.page.inbox.missed.clear(); } else if self.live.feed.is_none() { self.live.feed = Feed::start(self.live.pretend.clone(), wake(FEED)); }
        self.hush(true);
        self.look_at_windows();
    }

    fn quiet(&self) -> Quiet { Quiet { pretend: self.live.pretend.clone(), kept: self.kept_in.clone() } }
    /// Windows' own pop-ups stay away while you want them only here. They come back when the island leaves.
    pub fn hush(&self, running: bool) -> bool { self.quiet().apply(running && self.page.set.on(Item::Notify) && self.page.set.on(Item::NotifyOnly)) }

    fn look_at_windows(&mut self) {
        if self.page.set.on(Item::NotifyOnly) && self.quiet().off_by_you() { self.choose(Item::NotifyOnly, 0); }
        self.page.inbox.off = match &self.live.pretend { Some(d) => d.as_ref().is_some_and(|d| d.join("toasts-off").exists()), None => !windows_shows() };
        self.page.inbox.blocked = self.live.feed.as_ref().is_some_and(|f| !f.allowed());
    }
    fn look_at_calls(&mut self) {
        self.live.calls = Some(Instant::now());
        self.page.inbox.call = match &self.live.pretend { Some(d) => d.as_ref().is_some_and(|d| d.join("call.txt").exists()), None => away::in_call() };
    }

    fn way(&self) -> Option<prayer::Way> {
        let (p, set) = (self.page.board.praying.as_ref()?, &self.page.set);
        let m = set.get(Item::Method);
        Some(prayer::Way { lat: p.lat, lon: p.lon, method: if m < 0 { prayer::for_country(&p.country) } else { m as usize }, hanafi: set.on(Item::Hanafi), adjust: settings::ADJUST.map(|a| set.get(a)) })
    }
    pub fn time(&mut self) {
        let way = self.way();
        let b = &mut self.page.board;
        (b.now, b.utc) = (when::local() as i64, when::utc() as i64 + zone::UNIX);
        b.pray(way);
    }

    /// The next thing with a time, for the line under the clock, and the page it leads to.
    pub fn next_line(&mut self, hours: i64) -> Option<(String, Tab)> {
        self.time();
        let todo = self.page.todos.coming(when::local() as i64, hours).map(|(t, s)| (t, s, Tab::Notes));
        let other = self.page.board.coming(hours).map(|(t, s)| (t, s, Tab::Widgets));
        [todo, other].into_iter().flatten().min_by_key(|a| a.0).map(|a| (a.1, a.2))
    }

    /// "Asr in 40 min".
    pub fn next_prayer(&mut self) -> Option<String> {
        self.time();
        let b = &self.page.board;
        b.praying.as_ref()?;
        let n = b.next.next.as_ref()?;
        Some(format!("{} {}", crate::prayer::name(n.i, n.at + b.now - b.utc), crate::prayer::until(n.at - b.utc)))
    }

    /// What this page needs, when it comes on show or leaves.
    pub fn serve(&mut self) {
        let shows = self.sees(Tab::Widgets);
        let b = &mut self.page.board;
        (b.scale, b.still) = (self.canvas.scale, self.still);
        b.screen = unsafe { GetSystemMetrics(SM_CXSCREEN) } as f64 / self.canvas.scale;
        b.scroll = b.scroll.min(b.furthest());
        if !shows {
            (self.live.pulse, self.live.camera, b.mirror, b.large) = (None, None, None, false);
            if self.sky_beside() { self.want_sky(); }
            return;
        }
        let fresh = b.now == 0 || self.live.pulse.is_none();
        if self.live.pulse.is_none() { self.live.pulse = Some(Pulse::new()); }
        if let (Some(c), Some(g)) = (&self.live.camera, b.glass()) { c.resize(g); }
        if fresh { self.time(); self.measure(false); self.count(true); }
        self.want_sky();
    }

    /// The weather is beside the music now.
    fn sky_beside(&self) -> bool { self.sees(Tab::Home) && crate::beside::now(&self.page) == crate::beside::WEATHER }
    pub fn power(&self) -> Battery { self.live.made_up().map_or_else(battery, |m| m.1) }

    fn measure(&mut self, again: bool) {
        let made_up = self.live.made_up();
        let b = &mut self.page.board;
        if let Some((n, k)) = made_up { (b.pulse, b.battery) = (n, k); return; }
        if let Some(p) = &mut self.live.pulse { if again { p.sample(); } b.pulse = p.now; }
        b.battery = battery();
    }

    fn count(&mut self, now: bool) {
        if !self.page.board.has(Widget::Usage) || !now && self.live.counted.is_some_and(|t| t.elapsed().as_secs() < 25) { return; }
        self.live.counted = Some(Instant::now());
        self.page.board.used = self.live.usage.used().or(self.page.board.used.take());
        self.live.usage.refresh(wake(USED));
    }

    fn want_sky(&mut self) {
        if !self.page.set.on(Item::Weather) || !self.page.board.has(Widget::Weather) && !self.sky_beside() || self.live.sky.is_some_and(|t| Instant::now() < t) { return; }
        self.live.net.sky(self.page.board.city.clone(), self.page.set.on(Item::Fahrenheit));
    }
    /// The place or the unit is another one now.
    pub fn other_sky(&mut self) { (self.live.sky, self.page.board.sky) = (None, None); self.want_sky(); }

    pub fn take_used(&mut self) -> Result<()> { self.page.board.used = self.live.usage.used(); self.widgets_again() }
    fn widgets_again(&mut self) -> Result<()> { let part = self.page.board.part(); self.again(Tab::Widgets, part) }

    pub fn take_sight(&mut self) -> Result<()> {
        let Some(c) = &self.live.camera else { return Ok(()) };
        self.page.board.mirror = Some(c.take());
        match self.page.board.mirror_part() { Some(p) if self.page.board.edit.is_none() => self.again(Tab::Widgets, p), _ => Ok(()) }
    }

    fn look_in_mirror(&mut self, on: bool) {
        (self.live.camera, self.page.board.mirror) = (None, None);
        if !on { self.page.board.large = false; return; }
        if let Some(g) = self.page.board.glass() { self.live.camera = Some(Camera::start(self.live.pretend.clone(), g, wake(SIGHT))); self.page.board.mirror = Some(Sight::Starting); }
    }

    /// What came from the internet.
    pub fn take_net(&mut self) -> Result<()> {
        while let Some(g) = self.live.net.next() {
            match g {
                Got::Sky(r, (fahrenheit, city)) => {
                    self.live.net.sky_busy = false;
                    if (fahrenheit, &city) != (self.page.set.on(Item::Fahrenheit), &self.page.board.city) { self.want_sky(); continue; }
                    self.live.sky = Some(Instant::now() + Duration::from_secs(if r.is_ok() { 1200 } else { 60 }));
                    // what is there is still better than nothing
                    if r.is_ok() || !matches!(self.page.board.sky, Some(Ok(_))) { self.page.board.sky = Some(r); }
                }
                Got::Place(what, r) => {
                    let blank = if what == For::Weather { Blank::City } else { Blank::Prayer };
                    match r {
                        Err(e) => self.page.forms.problem = Some((blank, e)),
                        Ok(p) => {
                            self.page.forms.problem = None;
                            if self.typing() == Some(Spot::Blank(blank)) { self.type_here(None); }
                            self.page.forms.fields[blank as usize].clear();
                            if what == For::Weather { self.page.board.city = Some(p); self.keep_place("city.txt", &self.page.board.city); self.other_sky(); } else { self.pray_in(p); }
                        }
                    }
                }
                Got::Words(turn, r) => self.take_words(turn, r),
                Got::Lyrics(turn, r) => { self.take_lyrics(turn, r); self.song_again()?; }
                Got::Events(which, turn, r) => {
                    let b = &mut self.page.board;
                    let fine = r.is_ok();
                    let ours = if which == Which::Moodle { b.moodle.take(turn, r) } else { b.meetings.take(turn, r) };
                    if ours && fine && which == Which::Moodle { b.dues = due::merge(&b.dues, due::from(&b.moodle.events, when::local() as i64)); self.keep_dues(); }
                }
            }
        }
        self.time();
        self.widgets_again()?;
        self.again(Tab::Home, page::SIDE)?;
        self.again(Tab::Translate, translate::OUTPUT)?;
        self.again(Tab::Settings, options::RIGHT)
    }

    fn pray_in(&mut self, p: Place) {
        self.page.board.praying = Some(p);
        self.keep_place("prayer.txt", &self.page.board.praying);
        if !self.page.board.shown.contains(&Widget::Prayer) { self.page.board.shown.insert(0, Widget::Prayer); self.keep_widgets(); }
        self.time();
    }

    // -------------------------------------------------------- notifications

    pub fn take_feed(&mut self) -> Result<()> {
        let Some(feed) = &self.live.feed else { return Ok(()) };
        self.page.inbox.blocked = !feed.allowed();
        let Some((list, fresh)) = feed.take() else { return self.whole_if_still(Tab::Messages) };
        self.page.inbox.list = list;
        self.page.inbox.sort_out();
        if !fresh.is_empty() { self.look_at_calls(); self.look_at_windows(); }
        for m in fresh { self.arrived(m)?; }
        self.want_icons();
        self.aim();
        self.whole_if_still(Tab::Messages)
    }

    fn whole_if_still(&mut self, t: Tab) -> Result<()> { if self.sees(t) && !self.moving() { self.whole() } else { Ok(()) } }

    fn arrived(&mut self, m: Message) -> Result<()> {
        if self.page.inbox.learn(&m) { self.keep_apps(); }
        if self.page.inbox.muted(&m) || self.sees(Tab::Messages) { return Ok(()); }
        self.page.inbox.missed.push(m.id);
        let clocks = &self.page.clocks;
        let rests = self.page.set.on(Item::FocusQuiet) && clocks.kind == Kind::Focus && clocks.focus.runs() && !clocks.on_break;
        if self.page.notice().is_some() || self.gone || rests || self.typing().is_some() || self.page.brief.as_ref().is_some_and(|b| matches!(b.what, Brief::Word(_))) { return Ok(()); }
        let shows = self.page.inbox.shows(&self.page.set);
        if self.open {
            self.flash(if shows > 0 || m.title.eq_ignore_ascii_case(&m.app) { m.app.clone() } else { format!("{}: {}", m.app, shorten(&m.title, 24)) });
            if !self.moving() { let part = self.page.flash_part(); self.redraw(&[part])?; }
            return Ok(());
        }
        let more = match &self.page.brief { Some(Shown { what: Brief::Message(p), .. }) => p.more + 1, _ => 0 };
        let secs = self.page.set.get(Item::NotifySecs) as f64;
        self.need_fonts();
        let close = self.page.skin() == crate::skin::Skin::Window;
        let Some(pop) = self.canvas.fonts.as_ref().map(|f| Pop::new(f, m, more, shows, close)) else { return Ok(()) };
        self.want_icon(icon_of(&pop.m.app_id));
        self.brief(Brief::Message(pop), secs)
    }

    fn want_icon(&mut self, name: String) { if name.ends_with('\\') || self.page.icons.contains_key(&name) { return; } self.page.icons.insert(name.clone(), None); self.jobs.icons(vec![name]); }

    /// The small picture of the closed island may have come without letters.
    pub fn need_fonts(&mut self) { if self.canvas.fonts.is_none() { if let Ok(c) = self.new_canvas(self.canvas.scale, self.canvas.room.with(Room(OPEN.0, OPEN.1))) { self.canvas = c; } } }

    pub fn brief(&mut self, what: Brief, secs: f64) -> Result<()> { if self.held_back(&what, secs) { return Ok(()); } self.brief_now(what, secs) }

    pub fn brief_now(&mut self, what: Brief, secs: f64) -> Result<()> {
        let b = Shown { floats: self.page.floats(), bar: if self.page.skin().titled() { messages::BAR } else { 0.0 }, close: self.page.skin() == crate::skin::Skin::Window, down: if self.page.skin().hangs() && matches!(what, Brief::Message(_)) { self.page.shut.size(&self.page).1 + self.closed().1 + crate::draw::THREAD } else { 0.0 }, ..Shown::new(what, secs) };
        (self.page.said, self.page.brief, self.page.peek) = (Some(b.clone()), Some(b), None);
        (self.held, self.page.press, self.opens) = (None, None, None);
        self.point(None);
        self.give_way(false)?;
        self.aim();
        Ok(())
    }

    fn seen(&mut self, id: u32) { self.page.inbox.missed.retain(|i| *i != id); }
    fn forget(&mut self, id: u32) { if let Some(f) = &self.live.feed { f.remove(id); } self.page.inbox.list.retain(|m| m.id != id); self.page.inbox.sort_out(); }

    fn copy_code(&mut self, m: &Message) {
        let Some(code) = code_in(&m.title, &m.body) else { return };
        let ok = if self.jobs.pretends() { self.jobs.log(&format!("code {code}")); true } else { let ok = clips::write_secret(self.window, &code); self.own_copy = unsafe { GetClipboardSequenceNumber() }; ok };
        self.flash(if ok { format!("Copied {code}") } else { "The clipboard is busy".into() });
    }

    // -------------------------------------------------------- once a second

    /// Returns whether there is something new to tell, and when to look again.
    pub fn tend(&mut self) -> Result<(bool, Duration)> {
        let mut wait = Duration::from_secs(2);
        if let Some(b) = &mut self.page.brief {
            let id = if let Brief::Message(p) = &b.what { Some(p.m.id) } else { None };
            if self.inside && id.is_some() { b.until = b.until.max(Instant::now() + Duration::from_millis(1500)); }
            wait = b.until.saturating_duration_since(Instant::now()).min(Duration::from_millis(500));
            if let Some(id) = id.filter(|_| self.inside) { self.seen(id); }
            if wait.is_zero() { self.page.brief = None; self.point(None); self.aim(); return Ok((true, wait)); }
        }
        let now = when::local() as i64;
        let shows = self.sees(Tab::Widgets) || self.sees(Tab::Messages) || self.sees(Tab::Settings);
        if shows { wait = wait.min(Duration::from_secs_f64(1.004 - when::local().fract())); }
        if now == self.live.second { return Ok((false, wait)); }
        let minute = now.div_euclid(60) != self.live.second.div_euclid(60);
        self.live.second = now;
        self.time();
        let b = &mut self.page.board;
        b.meetings.refresh(&self.live.net);
        b.moodle.refresh(&self.live.net);
        if self.open { self.look_at_power()?; }
        if self.sky_beside() { self.want_sky(); }
        if self.sees(Tab::Widgets) && self.page.board.edit.is_none() {
            self.measure(true);
            self.count(false);
            self.want_sky();
            let b = &self.page.board;
            if minute || !b.just.is_empty() || b.has(Widget::Pc) || b.has(Widget::Battery) { self.widgets_again()?; }
            self.page.board.just.retain(|j| j.1.elapsed().as_secs() < 8);
        }
        if self.sees(Tab::Messages) && self.live.calls.is_none_or(|t| t.elapsed().as_secs() >= 2) {
            let (call, off) = (self.page.inbox.call, self.page.inbox.off);
            self.look_at_calls();
            self.look_at_windows();
            if (call, off) != (self.page.inbox.call, self.page.inbox.off) { let part = self.page.inbox.part(); self.again(Tab::Messages, part)?; }
        }
        if minute && self.sees(Tab::Settings) { self.again(Tab::Settings, options::RIGHT)?; }
        Ok((self.meet()? || self.hand_in()? || self.pray()?, wait))
    }

    fn free(&self) -> bool { !self.open && !self.asks() && !self.gone }

    /// A meeting is about to begin.
    fn meet(&mut self) -> Result<bool> {
        let (before, b) = (self.page.set.get(Item::Meeting) * 60, &self.page.board);
        if before == 0 || !b.meetings.on() || !self.free() { return Ok(false); }
        let Some(e) = b.meetings.upcoming(b.now).into_iter().find(|e| !e.all_day && e.start > b.now && e.start - b.now <= before && !self.live.met.iter().any(|m| m.0 == e.id && m.1 == e.start)).cloned() else { return Ok(false) };
        let detail = online::when_text(&e, b.now);
        self.live.met.push((e.id, e.start));
        let acts = if e.join.is_some() { vec![(Spot::WordJoin, "\u{E714}"), (Spot::WordCross, "\u{E711}")] } else { vec![] };
        let secs = if e.join.is_some() { 45.0 } else { 10.0 };
        self.need_fonts();
        self.brief(Brief::Word(Word { sign: "\u{E787}", ink: Some(page::RED), title: e.title, detail, acts, wide: 400.0, why: Reason::Meeting(e.join.unwrap_or_default()) }), secs)?;
        Ok(true)
    }

    /// Something to hand in comes near. It waits until you are there and nothing else needs you.
    fn hand_in(&mut self) -> Result<bool> {
        if !self.page.board.moodle.on() || !self.free() { return Ok(false); }
        let (first, last, now) = (self.page.set.get(Item::DueFirst), self.page.set.get(Item::DueLast), self.page.board.now);
        let mut tell: Vec<usize> = (0..self.page.board.dues.len()).filter(|&i| due::stage(&self.page.board.dues[i], now, first, last) > 0).collect();
        if tell.is_empty() || self.aside.is_none() && away::since_input() > 60.0 { return Ok(false); }
        tell.sort_by_key(|&i| self.page.board.dues[i].at);
        for &i in &tell { let d = &mut self.page.board.dues[i]; d.told = due::stage(d, now, first, last); }
        self.keep_dues();
        let one: Due = self.page.board.dues[tell[0]].clone();
        let opens = self.page.board.moodle.url.as_ref().is_some_and(|u| due::page_for(u, &one).is_some());
        let (title, detail, acts) = if tell.len() > 1 { (format!("{} deadlines", tell.len()), format!("From {}", due_text(&one, now)), vec![(Spot::WordShow, "\u{E8FD}")]) } else {
            (one.title.clone(), due_line(&one, now), [(true, Spot::WordDone, "\u{E73E}"), (opens, Spot::WordOpen, "\u{E8A7}")].into_iter().filter(|a| a.0).map(|a| (a.1, a.2)).collect())
        };
        self.need_fonts();
        self.brief(Brief::Word(Word { sign: "\u{E7BE}", ink: due_colour(&one, now), title, detail, acts, wide: 400.0, why: Reason::Due(tell.iter().map(|&i| self.page.board.dues[i].id.clone()).collect()) }), 30.0)?;
        if self.page.set.on(Item::Chime) && !self.silent { alarm::chime(); }
        Ok(true)
    }

    /// Only close to the moment it is about: waking the PC an hour later is no time for it.
    fn pray(&mut self) -> Result<bool> {
        let Some(n) = self.page.board.next.next else { return Ok(false) };
        let (left, before) = (n.at - self.page.board.utc, self.page.set.get(Item::PrayBefore) * 60);
        let here = left <= 0;
        if if here { !self.page.set.on(Item::PrayNow) || left < -180 } else { before == 0 || left > before || left < (before - 180).max(0) } { return Ok(false); }
        if self.live.prayed.contains(&(n.at, here)) || self.asks() || self.gone { return Ok(false); }
        self.live.prayed.push((n.at, here));
        let (at, says) = widgets::clock_of(n.at);
        let (name, left) = (prayer::name(n.i, at), if here { "Now".into() } else { prayer::until(left) });
        if self.page.set.on(Item::PraySound) && !self.silent { alarm::chime(); }
        if self.open { self.flash(format!("{name} {}", left.to_lowercase())); return Ok(false); }
        self.need_fonts();
        self.brief(Brief::Word(Word { sign: if n.i == 1 || n.i == 2 { "\u{E706}" } else { "\u{E708}" }, ink: None, title: name.into(), detail: format!("{left}, {says}"), acts: vec![], wide: 400.0, why: Reason::Prayer }), 8.0)?;
        Ok(true)
    }

    // -------------------------------------------------------- what you press

    /// Leaves arranging, and keeps the new order or not.
    pub fn arranged(&mut self, keep: bool) { if self.page.board.arranged(keep) { self.keep_widgets(); } }

    fn fill(&mut self, b: Blank) {
        let typed = self.page.forms.fields[b as usize].string().trim().to_string();
        if typed.is_empty() { return self.type_here(Some(Spot::Blank(b))); }
        self.page.forms.problem = Some((b, "Looking…"));
        match b {
            Blank::City => self.live.net.city(typed, For::Weather),
            Blank::Prayer => self.live.net.city(typed, For::Prayer),
            Blank::Calendar | Blank::Moodle => match normal(&typed) {
                Err(e) => self.page.forms.problem = Some((b, e)),
                Ok(u) if due::is_export_page(&u) => self.page.forms.problem = Some((b, "That is the page itself. Press “Get calendar URL” on it and copy the link it shows")),
                Ok(u) => {
                    // the right link in the wrong box is fine
                    let moodle = b == Blank::Moodle || due::is_moodle(&u);
                    self.page.forms.problem = None;
                    self.type_here(None);
                    self.page.forms.fields[b as usize].clear();
                    if moodle { self.follow_moodle(due::widen(&u)); } else { self.page.board.meetings.follow(Some(u)); self.live.met.clear(); self.keep_link("calendar.key", &self.page.board.meetings); }
                    self.live.second = 0;
                }
            },
        }
    }

    fn follow_moodle(&mut self, url: String) {
        let b = &mut self.page.board;
        // a new link to the same Moodle, after a changed password: what you ticked stays
        if b.moodle.url.as_ref().is_none_or(|old| path(old) != path(&url)) { b.dues.clear(); }
        let first = !b.moodle.on();
        b.moodle.follow(Some(url));
        if first && !b.shown.contains(&Widget::Due) { b.shown.insert(0, Widget::Due); }
        self.keep_link("moodle.key", &self.page.board.moodle);
        self.keep_widgets();
        self.keep_dues();
    }

    fn finish_due(&mut self, i: usize, done: bool) { self.page.board.finish(i, done); self.keep_dues(); }
    fn open_due(&mut self, i: usize) { let b = &self.page.board; if let Some(u) = b.dues.get(i).and_then(|d| b.moodle.url.as_ref().and_then(|u| due::page_for(u, d))) { self.launch(&u, None); } }

    pub fn go_to(&mut self, s: Section) {
        if self.page.tab == Tab::Settings { self.type_here(None); }
        (self.page.section, self.page.scroll, self.page.forms.problem) = (s, 0.0, None);
        if matches!(s, Section::Notify) { self.look_at_windows(); }
        self.show_tab(Tab::Settings);
    }

    pub fn show_messages(&mut self) { if self.page.tab == Tab::Messages { self.page.inbox.missed.clear(); self.look_at_calls(); self.look_at_windows(); if let Some(f) = &self.live.feed { f.look(); } } }

    /// Everything that belongs to the widgets, the messages, the notices and their settings. False: it is something else.
    pub fn act_live(&mut self, spot: Spot) -> bool {
        if self.act_on_keys(spot) { return true; }
        let listed = |i: &Self, n: usize| i.page.inbox.listed().get(n).map(|m| (*m).clone());
        match spot {
            Spot::Sky => { self.live.sky = None; self.want_sky(); }
            Spot::Mirror => { let on = self.live.camera.is_none(); self.look_in_mirror(on); }
            Spot::Larger => { self.page.board.large ^= true; self.page.board.scroll = 0.0; if self.live.camera.is_none() && self.page.board.large { self.look_in_mirror(true); } }
            Spot::Join => { let b = &self.page.board; if let Some(u) = b.meetings.upcoming(b.now).into_iter().find(|e| !e.all_day).and_then(|e| e.join.clone()) { self.launch(&u, None); } }
            Spot::DueTick(i) => { let done = self.page.board.dues.get(i).is_some_and(|d| d.done); self.finish_due(i, !done); }
            Spot::DueOpen(i) => self.open_due(i),
            Spot::To(s) => self.go_to(s),
            Spot::Arrange => {
                self.show_tab(Tab::Widgets);
                self.look_in_mirror(false);
                if let Some(f) = &self.canvas.fonts { self.page.board.arrange(f); }
            }
            Spot::Earlier => self.page.board.arrow(false),
            Spot::Further => self.page.board.arrow(true),
            Spot::Undo | Spot::Keep => self.arranged(spot == Spot::Keep),
            Spot::Off(w) => if let Some(f) = &self.canvas.fonts { self.page.board.off(f, w); },
            Spot::Take(_) | Spot::Lend(_) | Spot::Grip(_) | Spot::Blank(_) | Spot::Field => {}

            Spot::Read(i) => if let Some(m) = listed(self, i) { self.jobs.app(&m.app_id); self.forget(m.id); },
            Spot::RowCode(i) => if let Some(m) = listed(self, i) { self.copy_code(&m); },
            Spot::RowMute(i) => if let Some(m) = listed(self, i) { if let Some(a) = self.page.inbox.apps.iter_mut().find(|a| a.0 == m.app_id) { a.2 = false; } else { self.page.inbox.apps.push((m.app_id.clone(), m.app.clone(), false)); } self.page.inbox.sort_out(); self.keep_apps(); self.flash(format!("{} stays quiet", shorten(&m.app, 22))); },
            Spot::RowCross(i) => if let Some(m) = listed(self, i) { self.forget(m.id); },
            Spot::ClearAll => { let all: Vec<u32> = self.page.inbox.listed().iter().map(|m| m.id).collect(); for i in all { self.forget(i); } }
            Spot::OpenPop | Spot::PopCode | Spot::PopCross => if let Some(Shown { what: Brief::Message(p), .. }) = self.page.brief.take() {
                self.seen(p.m.id);
                match spot { Spot::OpenPop => { self.jobs.app(&p.m.app_id); self.forget(p.m.id); } Spot::PopCode => self.copy_code(&p.m), _ => {} }
            },
            Spot::WordJoin | Spot::WordDone | Spot::WordOpen | Spot::WordShow | Spot::WordCross => if let Some(Shown { what: Brief::Word(w), .. }) = self.page.brief.take() {
                let which = |i: &Self, id: &str| i.page.board.dues.iter().position(|d| d.id == id);
                match (spot, w.why) {
                    (Spot::WordJoin, Reason::Meeting(u)) => self.launch(&u, None),
                    (Spot::WordDone, Reason::Due(all)) => if let Some(i) = which(self, &all[0]) { self.finish_due(i, true); },
                    (Spot::WordOpen, Reason::Due(all)) => if let Some(i) = which(self, &all[0]) { self.open_due(i); },
                    (Spot::WordShow, _) => { let _ = self.set_open(true); if self.page.board.shown.contains(&Widget::Due) { self.show_tab(Tab::Widgets); } else { self.go_to(Section::Calendar); } }
                    _ => {}
                }
            },

            Spot::Fill(b) => self.fill(b),
            Spot::Windows(u) => self.launch(u, None),
            Spot::Hears(i) => { if let Some(a) = self.page.inbox.apps.get_mut(i) { a.2 ^= true; } self.page.inbox.sort_out(); self.keep_apps(); }
            Spot::Shows(w) => { let s = &mut self.page.board.shown; if let Some(i) = s.iter().position(|x| *x == w) { s.remove(i); } else { s.push(w); } self.keep_widgets(); }
            Spot::NoCity => { self.page.board.city = None; self.keep_place("city.txt", &None); self.other_sky(); }
            Spot::NoPrayer => { self.page.board.praying = None; self.page.forms.methods = false; self.keep_place("prayer.txt", &None); self.time(); }
            Spot::Locate => { self.page.forms.problem = Some((Blank::Prayer, "Looking…")); self.live.net.locate(For::Prayer); }
            Spot::Leave(Which::Meetings) => { self.page.board.meetings.follow(None); self.live.met.clear(); self.keep_link("calendar.key", &self.page.board.meetings); }
            Spot::Leave(Which::Moodle) => { let b = &mut self.page.board; b.moodle.follow(None); b.dues.clear(); b.shown.retain(|w| *w != Widget::Due); self.keep_link("moodle.key", &self.page.board.moodle); self.keep_widgets(); self.keep_dues(); }
            Spot::Methods => self.page.forms.methods ^= true,
            Spot::Method(m) => { self.page.forms.methods = false; self.choose(Item::Method, m); }
            Spot::Minute(i, more) => { let a = settings::ADJUST[i]; let v = self.page.set.get(a) + if more { 1 } else { -1 }; self.choose(a, v); }
            _ => return false,
        }
        if let (Tab::Settings, Some(f)) = (self.page.tab, &self.canvas.fonts) { self.page.scroll = self.page.scroll.min(options::furthest(f, &self.page)); }
        true
    }

    /// What one of these settings changes at once.
    pub fn chosen(&mut self, i: Item) {
        match i {
            Item::NotifyOnly => if !self.hush(true) { self.page.set.set(Item::NotifyOnly, 0); self.flash("Windows doesn't allow it".into()); },
            Item::Notify | Item::CallPrivate => { self.listen(); self.sense(); }
            Item::Hud => self.hear(),
            Item::Lyrics => self.new_words(),
            Item::Loads | Item::Jobs | Item::Devices | Item::Online | Item::Privacy => self.sense(),
            Item::LowAt => if v_off(&self.page.set) { self.page.low = None; },
            Item::InFront => self.front = None,
            Item::Shape => self.reshape(),
            Item::Reserve => self.reserve(),
            Item::Weather | Item::Fahrenheit => self.other_sky(),
            Item::Method | Item::Hanafi | Item::Adjust0 | Item::Adjust1 | Item::Adjust2 | Item::Adjust3 | Item::Adjust4 => self.time(),
            _ => {}
        }
    }

    /// Something of the page is under the pointer's button and moves with it. True when it was that.
    pub fn grab(&mut self, spot: Option<Spot>, at: (f64, f64)) {
        match spot {
            Some(Spot::Take(w)) => self.page.board.take(w, false, at),
            Some(Spot::Lend(w)) => self.page.board.take(w, true, at),
            Some(Spot::SidePick(i)) => self.grab_side(i, at),
            Some(Spot::Grip(w)) => if let Some(f) = &self.canvas.fonts { let y = options::row_top(f, &self.page, w); self.page.forms.grip = Some((w, at.1 - y, y)); },
            _ => {}
        }
    }
    pub fn carry(&mut self, at: (f64, f64)) -> Option<Part> {
        if self.carry_side(at) { return Some(crate::beside::PART); }
        let f = self.canvas.fonts.as_ref()?;
        if self.page.forms.grip.is_some() { options::carry(f, &mut self.page, at.1); return Some(options::RIGHT); }
        self.page.board.carry(f, at).then(|| self.page.board.part())
    }
    pub fn let_go(&mut self) -> bool {
        if self.drop_side() { return true; }
        if let Some((w, ..)) = self.page.forms.grip.take() { match w { options::Row::Widget(_) => self.keep_widgets(), options::Row::Tile(_) => self.keep_tiles(), options::Row::Tab(_) => self.keep_tabs() } return true; }
        if let (Some(f), true) = (&self.canvas.fonts, self.page.board.edit.as_ref().is_some_and(|e| e.grab.is_some())) { self.page.board.drop_it(f, false); return true; }
        false
    }
}
