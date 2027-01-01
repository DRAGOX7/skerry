//! Small things that are easy to miss: the charger and a battery that runs low, the keyboard's language, Caps Lock, the internet, Bluetooth,
//! downloads and long jobs, who uses your camera and microphone, and a word when it is time to look up from the screen.

use crate::clocks::{Again, Notice};
use crate::front::{self, Bubble, Going, Mode, Passing, Shut};
use crate::live::wake;
use crate::loads::{self, Loads};
use crate::messages::{Brief, Reason, Word};
use crate::page::{Front, GREY, RED};
use crate::pulse::{self, Battery};
use crate::settings::Item;
use crate::timers::{GREEN, ORANGE};
use crate::work::{self, Ended, Jobs};
use crate::{away, com, near, uses, Island};
use crate::colour::Rgb;
use crate::page::Spot;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

pub const SENSED: u32 = WM_APP + 15;
pub const POWER: u32 = WM_APP + 16;

pub enum Sense { Load(loads::News), Work(Vec<work::Seen>), Uses(Option<String>, Option<String>), Near(String, bool), Full(String, u8), /** The network changed somehow. */ Net, Online(bool) }

/// The keyboard and the lock key are looked at this often, the battery's level this often.
const OFTEN: Duration = Duration::from_millis(200);
const SELDOM: Duration = Duration::from_secs(10);
/// How long the internet must be gone before that is news: waking up and changing Wi-Fi take a few seconds.
const GONE: Duration = Duration::from_secs(5);
/// The tick of a download that is done stays this long in the bubble.
const ARRIVED: Duration = Duration::from_millis(2400);
/// A part of the ring goes around in this time; when it is done it closes, and the tick pops up.
const ROUND: f64 = 1.15;
const POPS: Duration = Duration::from_millis(430);
const FRAME: Duration = Duration::from_millis(31);

pub struct Senses {
    /// For tests: what is there comes from files in this folder.
    pretend: Option<Option<PathBuf>>,
    tell: Sender<Sense>,
    heard: Receiver<Sense>,
    loads: Loads,
    jobs: Jobs,
    loading: Option<loads::Watch>,
    working: Option<loads::Watch>,
    using: Option<loads::Watch>,
    nearby: Option<near::Near>,
    net: Option<i64>,
    battery: Option<Battery>,
    warned: i64,
    ends: Option<Instant>,
    asked: Instant,
    keyboard: (isize, usize),
    caps: Option<bool>,
    looked: Instant,
    second: Instant,
    offline: Option<Instant>,
    said_offline: bool,
    checked: Instant,
    camera: Option<String>,
    mic: Option<String>,
    known: bool,
    /// At the screen since then.
    since: Instant,
    arrived: Option<(String, Instant)>,
    framed: Instant,
    bubble: String,
    told: Vec<(String, String)>,
}

impl Senses {
    pub fn new(pretend: Option<Option<PathBuf>>) -> Self {
        let ((tell, heard), now) = (channel(), Instant::now());
        Self { pretend, tell, heard, loads: Loads::default(), jobs: Jobs::default(), loading: None, working: None, using: None, nearby: None, net: None, battery: None, warned: 101, ends: None, asked: now, keyboard: (0, 0), caps: None,
            looked: now, second: now, offline: None, said_offline: false, checked: now, camera: None, mic: None, known: false, since: now, arrived: None, framed: now, bubble: String::new(), told: vec![] }
    }
    fn file(&self, name: &str) -> Option<String> { std::fs::read_to_string(self.pretend.as_ref()?.as_ref()?.join(name)).ok() }
    /// What a test wrote into this file, when it is something new.
    fn fresh(&mut self, name: &str) -> Option<String> {
        let now = self.file(name)?;
        if let Some(t) = self.told.iter_mut().find(|t| t.0 == name) { if t.1 == now { return None; } t.1 = now.clone(); } else { self.told.push((name.into(), now.clone())); }
        Some(now)
    }
    fn speaker(&self) -> impl Fn(Sense) + Send + Sync + Clone + 'static {
        let (tell, wake) = (self.tell.clone(), std::sync::Arc::new(wake(SENSED)));
        move |s| { let _ = tell.send(s); wake(); }
    }
    pub fn downloads(&self) -> Option<String> {
        match &self.pretend { Some(d) => d.as_ref().map(|d| d.join("Downloads")).filter(|d| d.is_dir()).map(|d| d.display().to_string().replace('/', "\\")), None => loads::folder() }
    }
}

/// The window in front and the language it is typed in. Newer apps sit in a frame that belongs to someone else: the part with the caret knows.
fn keyboard() -> (isize, usize) {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let w = GetForegroundWindow();
        if w.is_invalid() { return (0, 0); }
        let mut thread = GetWindowThreadProcessId(w, None);
        let mut i = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        if GetGUIThreadInfo(thread, &mut i).is_ok() && !i.hwndFocus.is_invalid() { thread = GetWindowThreadProcessId(i.hwndFocus, None); }
        (w.0 as isize, GetKeyboardLayout(thread).0 as usize)
    }
}

/// A language's own name and its English one, without the country.
fn language(layout: usize) -> (String, String) {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Globalization::*;
    if layout & 0xFFFF == 0 { return ("Keyboard changed".into(), String::new()); } // Windows would answer with your own language
    let mut b = [0u16; 85];
    let n = unsafe { LCIDToLocaleName((layout & 0xFFFF) as u32, Some(&mut b), 0) };
    if n <= 1 { return ("Keyboard changed".into(), String::new()); }
    let whole = String::from_utf16_lossy(&b[..n as usize - 1]);
    let short = HSTRING::from(whole.split('-').next().unwrap_or(&whole));
    let say = |what: u32| { let mut b = [0u16; 128]; let n = unsafe { GetLocaleInfoEx(PCWSTR(short.as_ptr()), what, Some(&mut b)) }; String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]) };
    let own = say(LOCALE_SNATIVELANGUAGENAME);
    let mut c = own.chars();
    (c.next().map_or("Keyboard changed".into(), |f| f.to_uppercase().collect::<String>() + c.as_str()), say(LOCALE_SENGLISHLANGUAGENAME))
}

fn online() -> bool {
    use windows::Networking::Connectivity::{NetworkConnectivityLevel as Level, NetworkInformation};
    // no answer is no reason to worry you
    match NetworkInformation::GetInternetConnectionProfile() { Ok(p) => p.GetNetworkConnectivityLevel().is_ok_and(|l| l == Level::InternetAccess || l == Level::ConstrainedInternetAccess), Err(e) => e.code().is_err() }
}

/// What the alert says about the time that is left.
fn lasts(left: Option<u32>) -> String {
    let Some(m) = left.map(|s| s / 60).filter(|m| *m > 0) else { return " left".into() };
    let time = if m >= 60 { format!("{} hr{}", m / 60, if m % 60 > 0 { format!(" {} min", m % 60) } else { String::new() }) } else { format!("{m} min") };
    format!(" · about {time} left")
}

/// The lowest level it has fallen to: the one you chose, then 10 and 5.
fn step(percent: i64, first: i64) -> i64 { [first, 10, 5].into_iter().filter(|t| *t > 0 && *t <= first && percent <= *t).min().unwrap_or(101) }

fn word(sign: &'static str, ink: Option<Rgb>, title: impl Into<String>, detail: impl Into<String>) -> Word { Word { sign, ink, title: title.into(), detail: detail.into(), acts: vec![], wide: 400.0, why: Reason::Plain } }

impl Island {
    // -------------------------------------------------------- listening

    /// Listens to what you want to hear about, and to nothing else.
    pub fn sense(&mut self) {
        let (set, s) = (&self.page.set, &mut self.senses);
        let say = s.speaker();
        let pretends = s.pretend.is_some();
        if !set.on(Item::Loads) { (s.loading, s.loads) = (None, Loads::default()); } else if s.loading.is_none() { let t = say.clone(); s.loading = s.downloads().and_then(|d| loads::watch(&d, move |n| t(Sense::Load(n)))); }
        if !set.on(Item::Jobs) { s.working = None; s.jobs.forget_windows(); } else if s.working.is_none() && (!pretends || s.file("windows.txt").is_some()) { let t = say.clone(); s.working = work::watch(move |j| t(Sense::Work(j))); }
        let call = set.on(Item::Notify) && set.on(Item::CallPrivate);
        if !set.on(Item::Privacy) && !call { (s.using, s.known, s.camera, s.mic) = (None, false, None, None); } else if s.using.is_none() && !pretends { let t = say.clone(); s.using = uses::watch(uses::WINDOWS, move |c, m| t(Sense::Uses(c, m))); }
        if !set.on(Item::Devices) { s.nearby = None; } else if s.nearby.is_none() && !pretends { let t = say.clone(); s.nearby = Some(near::watch(move |n, on| t(Sense::Near(n, on)))); }
        use windows::Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler};
        if !set.on(Item::Online) { if let Some(n) = s.net.take() { let _ = NetworkInformation::RemoveNetworkStatusChanged(n); } (s.offline, s.said_offline) = (None, false); }
        else if s.net.is_none() && !pretends { s.net = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| { say(Sense::Net); Ok(()) })).ok(); self.ask_net(); }
        self.look_at_work();
    }

    fn ask_net(&mut self) {
        self.senses.checked = Instant::now();
        let say = self.senses.speaker();
        std::thread::spawn(move || if let Some(on) = com::with(online) { say(Sense::Online(on)); });
    }

    pub fn take_sensed(&mut self) -> Result<()> {
        while let Ok(s) = self.senses.heard.try_recv() {
            match s {
                Sense::Load(n) => { if let Some(path) = self.senses.loads.take(n) { self.arrived_file(path)?; } }
                Sense::Work(j) => for e in self.senses.jobs.merge(j) { self.ended(e)?; },
                Sense::Uses(c, m) => self.used(c, m)?,
                Sense::Near(name, on) => {
                    self.tell_word(word("\u{E702}", if on { Some(crate::timers::BLUE) } else { Some(GREY) }, name.clone(), if on { "Connected" } else { "Disconnected" }), 3.0)?;
                    if on { let say = self.senses.speaker(); std::thread::spawn(move || if let Some(l) = near::level(&name) { say(Sense::Full(name, l)); }); }
                }
                Sense::Full(name, l) => self.fuller(&name, l)?,
                Sense::Net => self.ask_net(),
                Sense::Online(on) => self.net(on)?,
            }
        }
        self.look_at_work();
        self.show_work()
    }
    /// The closed island and its bubble follow what goes on.
    pub fn show_work(&mut self) -> Result<()> { self.aim(); if !self.open && !self.gone && !self.moving() { self.whole()?; } Ok(()) }

    // -------------------------------------------------------- telling

    /// A notice that comes by itself: not over anything that waits for you, and not over a full-screen app.
    fn tell_word(&mut self, w: Word, secs: f64) -> Result<()> { if self.gone { Ok(()) } else { self.say(w, secs)?; self.whole() } }

    /// A short word about something small, as wide as it needs. It never takes the place of a larger one.
    fn mention(&mut self, mut w: Word, secs: f64) -> Result<()> {
        if self.open && self.page.notice().is_none() {
            self.flash(if matches!(w.detail.as_str(), "On" | "Off") { format!("{} {}", w.title, w.detail.to_lowercase()) } else { w.title });
            if !self.moving() { let part = self.page.flash_part(); self.redraw(&[part])?; }
            return Ok(());
        }
        let larger = match &self.page.brief { Some(b) => match &b.what { Brief::Word(o) => o.wide >= 400.0, _ => true }, None => matches!(&self.page.peek, Some(p) if matches!(p.what, Passing::Done(_))) };
        if larger || self.gone { return Ok(()); }
        self.need_fonts();
        if let Some(f) = &self.canvas.fonts { w.wide = crate::messages::narrow(f, &w); }
        self.tell_word(w, secs)
    }

    /// From a script of yours.
    pub fn report(&mut self, body: &[u8]) -> Option<Ended> { let e = self.senses.jobs.report(body); self.look_at_work(); e }
    pub fn ended(&mut self, e: Ended) -> Result<()> {
        if !self.page.set.on(Item::Jobs) { return Ok(()); }
        self.tell_word(if e.fine { word("\u{E73E}", Some(GREEN), e.title, e.says) } else { word("\u{E711}", Some(RED), e.title, e.says) }, if e.fine { 4.0 } else { 6.0 })
    }

    fn arrived_file(&mut self, path: String) -> Result<()> {
        if self.page.beside == Some(Bubble::On(Mode::Load)) { self.senses.arrived = Some((path.clone(), Instant::now())); self.page.popped = Some(Instant::now()); }
        let acts = vec![(Spot::WordShelf, "\u{E7B8}"), (Spot::WordFolder, "\u{E838}")];
        self.tell_word(Word { acts, why: Reason::Place(path.clone()), ..word("\u{E73E}", Some(GREEN), crate::clips::name(&path), "Downloaded") }, 6.0)
    }

    /// The level of what just connected joins its notice.
    fn fuller(&mut self, name: &str, level: u8) -> Result<()> {
        for b in [&mut self.page.brief, &mut self.page.said].into_iter().flatten() { if let Brief::Word(w) = &mut b.what { if w.title == name && w.detail == "Connected" { w.detail = format!("Connected, {level}%"); } } }
        if self.page.front() == Front::Brief && !self.moving() { self.whole()?; }
        Ok(())
    }

    fn used(&mut self, camera: Option<String>, mic: Option<String>) -> Result<()> {
        let s = &mut self.senses;
        let (new_camera, new_mic) = (camera.is_some() && s.camera.is_none(), mic.is_some() && s.mic.is_none());
        // what was on already when the island started gets only the bubble
        let tell = std::mem::replace(&mut s.known, true) && self.page.set.on(Item::Privacy) && (new_camera || new_mic);
        (s.camera, s.mic) = (camera.clone(), mic.clone());
        if !tell { return Ok(()); }
        let w = if new_camera { word("\u{E714}", Some(GREEN), camera.unwrap_or_default(), if mic.is_some() { "Camera and microphone on" } else { "Camera on" }) } else { word("\u{E720}", Some(ORANGE), mic.unwrap_or_default(), "Microphone on") };
        self.tell_word(w, 2.8)
    }

    fn net(&mut self, on: bool) -> Result<()> {
        let s = &mut self.senses;
        if on { s.offline = None; if std::mem::take(&mut s.said_offline) { return self.mention(word("\u{E701}", Some(GREEN), "Back online", ""), 2.5); } return Ok(()); }
        let since = *s.offline.get_or_insert_with(Instant::now);
        if s.said_offline || since.elapsed() < GONE { return Ok(()); }
        s.said_offline = true;
        self.mention(word("\u{EB5E}", Some(ORANGE), "No internet", ""), 4.0)
    }

    // -------------------------------------------------------- the battery

    /// Windows says that the charger came or went, or it is time to look again.
    pub fn feel_power(&mut self) -> Result<()> {
        self.senses.asked = Instant::now();
        let now = self.power();
        let old = self.senses.battery.replace(now);
        let Some(level) = now.level else { return Ok(()) };
        let percent = (level * 100.0).round() as i64;
        if now.plugged {
            self.senses.warned = 101;
            if self.page.low.is_some() { self.calm(); self.whole()?; }
            if old.is_some_and(|o| !o.plugged) && self.page.set.on(Item::Charger) && !self.gone { self.peek(Passing::Charge(level), 2.8)?; }
            return Ok(());
        }
        let at = step(percent, self.page.set.get(Item::LowAt));
        if at < self.senses.warned { self.senses.warned = at; self.warn(level, percent, now.left)?; }
        Ok(())
    }

    fn warn(&mut self, level: f64, percent: i64, left: Option<u32>) -> Result<()> {
        // the last one stays until you answer it or plug in
        self.senses.ends = (percent > 5).then(|| Instant::now() + SELDOM);
        self.page.low = Some(Notice { caption: if percent <= 5 { "PLUG IN SOON" } else { "LOW BATTERY" }.into(), title: format!("{percent}%{}", lasts(left)), sign: "", rest: false, again: Some(Again::Saver(level)), rings: false });
        self.interrupt();
        self.tell(false)?;
        self.whole()
    }
    fn calm(&mut self) { (self.page.low, self.senses.ends) = (None, None); self.point(None); self.aim(); }

    /// True when it was about the battery.
    pub fn answer_low(&mut self, spot: Spot) -> bool {
        if self.page.low.is_none() || self.page.clocks.notice.is_some() || self.page.todos.notice.is_some() || !matches!(spot, Spot::Again | Spot::Dismiss) { return false; }
        if spot == Spot::Again { self.jobs.open("ms-settings:batterysaver", None, Duration::ZERO); }
        self.calm();
        true
    }

    /// Below 10% and not plugged in: a red battery stays beside the island.
    pub fn runs_low(&self) -> bool { self.page.set.get(Item::LowAt) > 0 && self.senses.battery.as_ref().is_some_and(|b| !b.plugged && b.level.is_some_and(|l| l <= 0.105)) }

    // -------------------------------------------------------- what the bubble shows of this

    pub fn alarm(&self) -> Option<Bubble> {
        let (on, s) = (self.page.set.on(Item::Privacy), &self.senses);
        if on && s.camera.is_some() { Some(Bubble::Camera) } else if on && s.mic.is_some() { Some(Bubble::Mic) } else if self.runs_low() { Some(Bubble::Battery) } else if s.arrived.is_some() { Some(Bubble::Loaded) } else { None }
    }

    /// A click on a bubble whose place is a folder. False: it opens the island.
    pub fn open_folder(&mut self) -> bool {
        match (self.page.beside, &self.senses.arrived, self.senses.downloads()) {
            (Some(Bubble::Loaded), Some((p, _)), _) => self.jobs.open("explorer.exe", Some(format!("/select,\"{p}\"")), Duration::ZERO),
            (Some(Bubble::On(Mode::Load)), _, Some(d)) => self.jobs.open("explorer.exe", Some(format!("\"{d}\"")), Duration::ZERO),
            _ => return false,
        }
        true
    }

    /// What is on its way and at work now.
    fn look_at_work(&mut self) {
        let s = &mut self.senses;
        let load = s.loads.now().map(|(title, n)| { let many = s.loads.many(); Going { title, detail: format!("{}{}", if many > 1 { format!("{many} files · ") } else { String::new() }, pulse::size(n as f64)), part: None, arrow: true } });
        let job = self.page.set.on(Item::Jobs).then(|| s.jobs.now()).flatten().map(|(j, n)| Going { title: j.title.clone(), detail: format!("{}{}", if n > 1 { format!("{n} jobs · ") } else { String::new() }, j.detail), part: j.part, arrow: false });
        (self.page.load, self.page.job) = (load, job);
    }

    // -------------------------------------------------------- what depends on the time

    /// Returns whether all looks different now, and when to look again.
    pub fn tend_senses(&mut self) -> Result<(bool, Duration)> {
        let now = Instant::now();
        let mut wait = Duration::from_secs(2);
        let until = |at: Instant| at.saturating_duration_since(now).max(Duration::from_millis(1));
        let was = (self.page.load.is_some(), self.page.job.is_some(), self.page.beside);
        if self.senses.pretend.is_some() { self.pretend_senses()?; wait = wait.min(OFTEN); }

        if now >= self.senses.asked + SELDOM || self.senses.battery.is_none() { self.feel_power()?; }
        wait = wait.min(until(self.senses.asked + SELDOM));
        if let Some(t) = self.senses.ends { if now >= t { self.calm(); return Ok((true, wait)); } wait = wait.min(until(t)); }
        if let Some((_, t)) = self.senses.arrived { if t.elapsed() >= ARRIVED { self.senses.arrived = None; self.aim(); } else { wait = wait.min(until(t + ARRIVED)); } }

        let (talks, caps) = (self.page.set.on(Item::Language), self.page.set.on(Item::Caps));
        if (talks || caps) && self.senses.pretend.is_none() {
            if self.senses.looked.elapsed() >= OFTEN - Duration::from_millis(5) {
                self.senses.looked = now;
                let locked = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x14) } & 1 != 0;
                self.typing_with(if talks { keyboard() } else { (0, 0) }, locked)?;
            }
            wait = wait.min(until(self.senses.looked + OFTEN));
        }
        if self.senses.second.elapsed().as_millis() >= 1000 {
            self.senses.second = now;
            self.senses.jobs.tidy();
            self.rest_your_eyes()?;
            // Windows tells when the network changes. Without one it is asked, in case it forgets to
            if self.senses.net.is_some() && self.senses.checked.elapsed().as_secs() >= if self.senses.offline.is_some() { 1 } else { 30 } { self.ask_net(); }
        }
        if let Some(t) = [self.senses.loads.soon(), self.senses.jobs.soon()].into_iter().flatten().min() { wait = wait.min(t + Duration::from_millis(2)); }
        if self.senses.loads.many() > 0 || was.1 || self.senses.offline.is_some() || self.page.job.is_some() { wait = wait.min(Duration::from_secs(1)); }
        if self.senses.loads.many() > 0 || was.0 || was.1 || self.senses.jobs.now().is_some() { self.look_at_work(); }
        if (self.page.load.is_some(), self.page.job.is_some()) != (was.0, was.1) { self.aim(); }
        if self.page.beside != was.2 && !self.moving() { return Ok((true, wait)); }

        let closed = matches!(self.page.front(), Front::Closed | Front::Brief) && !self.gone;
        if !closed { return Ok((false, wait)); }
        let going = |m: Option<Mode>| match m { Some(Mode::Load) => self.page.load.as_ref(), Some(Mode::Job) => self.page.job.as_ref(), _ => None };
        let on = going(if let (Shut::On(m), Front::Closed) = (self.page.shut, self.page.front()) { Some(m) } else { None }).map(|g| g.part.is_none());
        let (beside, pops) = match self.page.beside { Some(Bubble::On(m)) => (going(Some(m)).map(|g| (g.part.is_none(), format!("{:?}", g.part))), false), Some(Bubble::Loaded) => (None, self.page.popped.is_some_and(|t| t.elapsed() < POPS)), _ => (None, false) };
        let turns = !self.still && (on == Some(true) || beside.as_ref().is_some_and(|b| b.0) || pops);
        // a ring that fills moves only with the work
        let key = beside.map_or(String::new(), |b| b.1);
        let filled = std::mem::replace(&mut self.senses.bubble, key.clone()) != key;
        if turns { wait = wait.min(until(self.senses.framed + FRAME)); }
        if (filled || turns && self.senses.framed.elapsed() >= FRAME - Duration::from_millis(4)) && !self.moving() {
            let passed = now.duration_since(self.senses.framed).as_secs_f64().min(0.1);
            self.senses.framed = now;
            self.page.spin = (self.page.spin + passed / ROUND * 360.0) % 360.0;
            let mut all = None;
            if on == Some(true) && turns { all = Some(self.canvas.ring_again(&self.page)?); }
            if self.page.beside.is_some() { let r = self.canvas.bubble_again(&self.page, self.width.value, self.height.value)?; all = Some(all.map_or(r, |a| crate::join(a, r))); }
            if all.is_some() { self.canvas.show(self.window, self.at(), all)?; }
            wait = wait.min(FRAME);
        }
        Ok((false, wait))
    }

    fn typing_with(&mut self, (window, layout): (isize, usize), locked: bool) -> Result<()> {
        // going to another window is not you changing the language
        let kept = if layout == 0 { self.senses.keyboard.1 } else { layout };
        let old = std::mem::replace(&mut self.senses.keyboard, (window, kept));
        if layout != 0 && old.1 != 0 && layout != old.1 && window == old.0 && self.page.set.on(Item::Language) {
            let (own, english) = language(layout);
            let detail = if own == english { "Keyboard".into() } else { english };
            self.mention(word("\u{E765}", None, own, detail), 1.4)?;
        }
        if self.senses.caps.replace(locked).is_some_and(|c| c != locked) && self.page.set.on(Item::Caps) { self.mention(word("\u{E84A}", if locked { None } else { Some(GREY) }, "Caps Lock", if locked { "On" } else { "Off" }), 1.4)?; }
        Ok(())
    }

    /// Long enough at the screen. Three minutes away was a break already.
    fn rest_your_eyes(&mut self) -> Result<()> {
        let every = self.page.set.get(Item::Break);
        let worked = self.senses.file("worked.txt").and_then(|t| t.trim().parse::<u64>().ok()).map(Duration::from_secs);
        if every == 0 || self.aside.is_none() && away::since_input() > 180.0 { self.senses.since = Instant::now(); return Ok(()); }
        if worked.unwrap_or_else(|| self.senses.since.elapsed()).as_secs() < every as u64 * 60 || self.open || self.gone || self.page.asks() { return Ok(()); }
        self.senses.since = Instant::now();
        if worked.is_some() { if let Some(Some(d)) = &self.senses.pretend { let _ = std::fs::remove_file(d.join("worked.txt")); } }
        self.tell_word(word("\u{E7B3}", Some(GREEN), "Look at something far away", "20 seconds"), 20.0)
    }

    /// For tests: keys.txt (window, language, caps), net.txt (on, off), uses.txt (camera, microphone: a name or -) and near.txt (name, on or
    /// off, level).
    fn pretend_senses(&mut self) -> Result<()> {
        let lines = |t: String| t.trim_end_matches(['\r', '\n']).split('\t').map(String::from).collect::<Vec<_>>();
        if self.senses.fresh("pulse.txt").is_some() { self.feel_power()?; }
        if let Some(k) = self.senses.fresh("keys.txt").map(lines) { if let [w, l, c] = &k[..] { self.typing_with((w.parse().unwrap_or(0), usize::from_str_radix(l, 16).unwrap_or(0)), c == "1")?; } }
        if self.page.set.on(Item::Online) { if let Some(n) = self.senses.file("net.txt") { self.net(n.trim() != "off")?; } }
        if let Some(u) = self.senses.fresh("uses.txt").map(lines) { let one = |i: usize| u.get(i).filter(|n| n.as_str() != "-").cloned(); self.used(one(0), one(1))?; self.aim(); }
        if let Some(n) = self.senses.fresh("near.txt").map(lines).filter(|_| self.page.set.on(Item::Devices)) {
            let on = n.get(1).is_some_and(|o| o == "on");
            self.tell_word(word("\u{E702}", if on { Some(crate::timers::BLUE) } else { Some(GREY) }, n[0].clone(), if on { "Connected" } else { "Disconnected" }), 3.0)?;
            if let Some(l) = n.get(2).and_then(|l| l.parse().ok()) { self.fuller(&n[0], l)?; }
        }
        Ok(())
    }
}

/// The ring of something that is going on, here or in the bubble.
pub fn ring(c: &crate::draw::Canvas, p: &crate::page::Page, g: Option<&Going>, x: f64, y: f64) { if let Some(g) = g { front::load_ring(c, x, y, g.part, p.spin, g.arrow); } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_battery_warns_once_for_each_level() {
        assert_eq!([step(21, 20), step(20, 20), step(11, 20), step(10, 20), step(3, 20), step(12, 10), step(4, 10), step(4, 0)], [101, 20, 20, 10, 5, 101, 5, 101]);
        assert_eq!([lasts(Some(7500)), lasts(Some(3600)), lasts(Some(600)), lasts(Some(30)), lasts(None)], [" · about 2 hr 5 min left", " · about 1 hr left", " · about 10 min left", " left", " left"]);
    }

    #[test]
    fn languages_by_their_own_name() {
        assert_eq!(language(0x0409), ("English".into(), "English".into()));
        assert_eq!(language(0x0407), ("Deutsch".into(), "German".into()));
        assert_eq!(language(0x2C01).1, "Arabic");
        assert_eq!(language(0x040C).0, "Français");
        assert_eq!(language(0).0, "Keyboard changed");
    }
}
