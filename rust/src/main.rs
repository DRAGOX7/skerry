//! Skerry in Rust: the closed island, all its pages and the settings, in the Black look.
//! Version 2 of the island; version 1 is the C# one (../DynamicIsland), which its installer replaces.
//!
//! For tests: SKERRY_LEFT moves it aside (points), lets clicks through and keeps it silent; changes no volume, output or brightness (the sound page pretends; SKERRY_MIXER=quiet: no app plays); SKERRY_DATA keeps everything in this folder; SKERRY_TAB=tray, notes, timer, sound, widgets, controls, agents, translate, messages or settings opens on that page; it never looks at the clipboard, opens nothing and turns no switch, but writes to done.log there what it would have done, and takes what is dragged and copied from drag.txt (message WM_APP + 8);
//! SKERRY_RUN names a place in the registry to use instead of the real list of what starts with Windows; SKERRY_FULL a file: while it exists, something is full screen; SKERRY_SONG=1 (or a picture for its cover) a made-up
//! song, no player is asked; SKERRY_PAUSED=1 that song rests; SKERRY_SOUND=1 a made-up tune; SKERRY_OPEN=1 opens it and keeps it
//! open; SKERRY_PORT is where its agents report (none without it; their settings are in home in SKERRY_DATA); SKERRY_SHOT names a file that gets the island's own picture on message WM_APP + 2; SKERRY_PLAYER follows only the player whose id holds this text and writes what it saw, never its words.

#![windows_subsystem = "windows"]

mod agents;
mod alarm;
mod asks;
mod away;
mod beside;
mod busy;
mod camera;
mod clips;
mod air;
mod city;
mod cloth;
mod clocks;
mod colour;
mod convert;
mod com;
mod controls;
mod length;
mod keys;
mod life;
mod line;
mod link;
mod live;
mod loads;
mod lyrics;
mod draw;
mod dress;
mod due;
mod fade;
mod feed;
mod field;
mod files;
mod finder;
mod front;
mod hooks;
mod ghost;
mod glass;
mod ink;
mod ics;
mod json;
mod media;
mod messages;
mod mixer;
mod moved;
mod near;
mod notes;
mod online;
mod options;
mod page;
mod paper;
mod phone;
mod picker;
mod pattern;
mod prayer;
mod prompter;
mod pulse;
mod qr;
mod quiet;
mod read;
mod reader;
mod repeat;
mod seal;
mod search;
mod senses;
mod settings;
mod share;
mod sound;
mod signals;
mod skin;
mod sky;
mod spring;
mod startup;
mod switches;
mod text;
mod things;
mod timers;
mod todos;
mod translate;
mod tray;
mod tree;
mod usage;
mod uses;
mod volume;
mod wardrobe;
mod watch;
mod web;
mod when;
mod widgets;
mod work;
mod zone;

use busy::Busy;
use clips::{Copied, What};
use clocks::{Clocks, Kind};
use draw::{join, Art, Canvas, Look, Room, COVER, OPEN};
use fade::Fader;
use live::Live;
use files::{Brought, Drag, Found, Jobs};
use media::{Media, Order, Song};
use front::{Mode, Shut};
use page::{Page, Spot, Tab};
use settings::{Item, Settings};
use sound::{Sound, FINE};
use spring::Spring;
use startup::Startup;
use switches::Switches;
use todos::{Answer, News};
use volume::{Do, Volume};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::DataExchange::{AddClipboardFormatListener, GetClipboardSequenceNumber};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const SONG: u32 = WM_APP + 1;
const SHOT: u32 = WM_APP + 2;
const LEFT_IT: u32 = WM_APP + 3;
const MIX: u32 = WM_APP + 4;
const STATES: u32 = WM_APP + 5;
const FOUND: u32 = WM_APP + 6;
const DRAGGED: u32 = WM_APP + 7;
const PRETEND: u32 = WM_APP + 8;
/// The app you copy from writes several things at once: look when it is done.
const COPIES: Duration = Duration::from_millis(40);
/// How long a row says "Copied", and how long something dragged may leave the island before it closes.
const SAYS: Duration = Duration::from_millis(900);
const LEAVES: Duration = Duration::from_millis(450);
/// The note is saved this long after the last letter.
const SAVES: Duration = Duration::from_millis(600);
/// A held arrow steps again after this, and then this often.
const HOLDS: Duration = Duration::from_millis(360);
const STEPS: Duration = Duration::from_millis(90);
/// About 32 pictures a second is plenty for bars.
const BEAT: Duration = Duration::from_millis(31);
/// How long a switch slides, and how long the island takes to leave for a full-screen app and to come back.
const SLIDE: f64 = 0.28;
const GOES: f64 = 0.15;
const COMES: f64 = 0.3;

/// The pointer: 0 an arrow, 1 a hand over something to press, 2 a beam over something to type in.
static POINTER: AtomicU8 = AtomicU8::new(0);
const BLINK: Duration = Duration::from_millis(530);

struct Island {
    window: HWND,
    canvas: Canvas,
    aside: Option<f64>,
    stays_open: bool,
    open: bool,
    width: Spring,
    height: Spring,
    round: Spring,
    ear: Spring,
    pill: Fader,
    clock: Fader,
    idle: Fader,
    shown: Fader,
    note: Fader,
    bell: Fader,
    level: Fader,
    agent: Fader,
    /// A job or a download.
    work: Fader,
    senses: senses::Senses,
    singer: lyrics::Singer,
    hold: keys::Hold,
    ghost: ghost::Ghost,
    /// A message on its thread: how far it has come down, how it swings, and how high it is.
    hang: [Spring; 3],
    wardrobe: wardrobe::Wardrobe,
    glass: glass::Glass,
    ink: ink::Worn,
    life: life::Life,
    screen: Option<ghost::Screen>,
    top: Spring,
    line: Fader,
    /// The pointer is on the bell beside the island.
    on_bell: bool,
    press: Spring,
    /// Where the pointer is on, and the part to draw again when that changes.
    under: Option<(Spot, draw::Box)>,
    pressed_part: draw::Box,
    held: Option<Spot>,
    inside: bool,
    /// It is there in a way that opens the island.
    points: bool,
    opens: Option<Instant>,
    closes: Option<Instant>,
    page: Page,
    /// When its tab was clicked, when the short word came, and when the caret last came or went.
    turned: Option<Instant>,
    flashed: Option<Instant>,
    blinked: Instant,
    /// What was drawn last of what counts.
    counted: String,
    /// The folder for the timers and the settings.
    kept_in: Option<PathBuf>,
    startup: Option<Startup>,
    /// No springs and slides: you chose so here, or in Windows.
    still: bool,
    /// The page to go back to after the settings.
    before: Tab,
    flipped: Option<Instant>,
    /// Where the scroll bar's handle is held.
    grip: f64,
    /// Hidden for a full-screen app, and since when it leaves or comes back.
    gone: bool,
    veiled: Option<Instant>,
    silent: bool,
    art: Option<Art>,
    row: (String, i64),
    bars: [f64; 4],
    fine: [f64; FINE],
    last_played: Option<Instant>,
    sound: Option<Sound>,
    pretend_sound: bool,
    media: Option<Media>,
    live: Live,
    volume: Option<Volume>,
    switches: Option<Switches>,
    jobs: Jobs,
    /// When to look at the clipboard, how often it was busy, and what the island put there itself.
    looks: Option<(Instant, u8)>,
    own_copy: u32,
    /// What was dragged over the island has left it.
    left: Option<Instant>,
    /// Windows asks you for a file now.
    choosing: bool,
    /// Where the button went down, and what was clicked last.
    down: (f64, f64),
    clicked: Option<(Spot, Instant)>,
    /// When the reminders were last looked at, since when the note is unsaved, and the arrow that is held down.
    ticked: Instant,
    unsaved: Option<Instant>,
    steps: Option<(Spot, Instant)>,
    busy: Busy,
    things: things::Things,
    /// What you brought to the front of the closed island, and when it was last going on. And where the pointer was then.
    front: Option<(Mode, Instant)>,
    swapped: Option<(f64, f64)>,
}

impl Island {
    fn shows_song(&self) -> bool { let s = &self.page.song; s.there && (s.playing || self.last_played.is_some_and(|t| t.elapsed().as_secs() < 20)) }

    /// Takes in what plays now. True when the picture has to be drawn again.
    fn set_song(&mut self, song: Song) -> bool {
        let old = &self.page.song;
        let other = song.others != old.others || (song.there, song.playing, &song.title, &song.artist, &song.cover) != (old.there, old.playing, &old.title, &old.artist, &old.cover) || (song.length > 1.0) != (old.length > 1.0);
        let cover = song.cover != old.cover;
        let next = song.there && song.playing && (&song.title, &song.artist) != (&old.title, &old.artist);
        if old.playing || song.playing { self.last_played = Some(Instant::now()); }
        let another = (&song.title, &song.artist) != (&old.title, &old.artist);
        self.page.song = song;
        if another { self.new_words(); }
        if cover { self.dress(); }
        let (now, here) = (when::utc(), when::local());
        // a timer that runs is not pushed aside for it
        if next && !self.open && !self.gone && self.page.set.on(Item::Track) && self.page.clocks.next_end(now, here).is_none() { let _ = self.peek(front::Passing::Song, 3.2); }
        self.aim();
        other
    }

    fn load_art(&mut self) {
        let sizes = [COVER, page::COVER.w].map(|p| Canvas::across(p, self.canvas.scale));
        self.art = self.page.song.cover.as_ref().and_then(|c| draw::decode(c, sizes).ok()).map(|[small, large]| { 
            let (near, far) = colour::pair(&small);
            let (near, far) = self.page.tone().map_or((near, far), |t| (t, colour::beside(t)));
            let skin = self.page.skin();
            let draw = |px: Vec<u8>, n: u32| paper::cover(skin, &px, n as usize, self.canvas.scale).unwrap_or(px);
            Art { small: draw(small, sizes[0]), large: draw(large, sizes[1]), near, far, glow: self.page.set.on(Item::Glow) && skin.glows() }
        });
        self.page.near = self.art.as_ref().map(|a| a.near).or(self.page.tone());
    }

    /// The cover's colours, or the one you chose, everywhere.
    fn dress(&mut self) {
        self.load_art();
        self.canvas.set_art(self.art.as_ref());
        if let Some(a) = self.accent() { self.canvas.accent = a; }
    }

    /// The colour of the bars: yours, or the look's. Otherwise the cover's.
    fn accent(&self) -> Option<colour::Rgb> { let s = self.page.skin(); self.page.tone().map(|t| s.fit(t)).or(s.accent()) }

    /// Another look: new letters, colours and cloth.
    fn change_look(&mut self) {
        self.wardrobe.clear();
        self.life = Default::default();
        self.ink = Default::default();
        self.dress();
        if let Ok(c) = self.new_canvas(self.canvas.scale, self.room()) { self.canvas = c; }
        self.aim();
        let (r, ear) = (self.round.target, self.ear.target);
        (self.round.value, self.ear.value) = (r, ear);
    }

    fn asks(&self) -> bool { self.page.asks() }
    fn typing(&self) -> Option<Spot> { let p = &self.page; if let Some(i) = p.forms.fields.iter().position(|f| f.typing) { return Some(Spot::Blank([options::Blank::City, options::Blank::Prayer, options::Blank::Calendar, options::Blank::Moodle][i])); } [(&p.field, Spot::Field), (&p.note, Spot::Note), (&p.todo, Spot::Todo), (&p.tray.search, Spot::Search), (&p.controls.link, Spot::Link), (&p.words.input, Spot::Words2), (&p.agents.own, Spot::Own), (&p.find.field, Spot::Find), (&p.keys.wait, Spot::Key(p.keys.which))].iter().find(|f| f.0.typing).map(|f| f.1) }
    fn field(&mut self, s: Spot) -> &mut field::Field { let p = &mut self.page; match s { Spot::Note => &mut p.note, Spot::Todo => &mut p.todo, Spot::Search => &mut p.tray.search, Spot::Link => &mut p.controls.link, Spot::Words2 => &mut p.words.input, Spot::Own => &mut p.agents.own, Spot::Key(_) => &mut p.keys.wait, Spot::Find => &mut p.find.field, Spot::Blank(b) => &mut p.forms.fields[b as usize], _ => &mut p.field } }
    fn sees(&self, t: Tab) -> bool { self.open && !self.asks() && self.page.tab == t }
    fn room(&self) -> Room { let r = self.room_as_notch(); if self.page.floats() && r.1 < 60.0 { Room(r.0, r.1 + 6.0) } else { r } }
    fn room_as_notch(&self) -> Room { let (w, h) = if self.asks() { (OPEN.0, OPEN.1.max(self.page.told_shape().0.1)) } else if !self.open { return if self.page.shut == Shut::On(Mode::Music) && self.page.sings() { Room::SINGS } else if matches!(self.page.shut, Shut::Nothing | Shut::On(Mode::Timer | Mode::Music)) { Room::CLOSED } else { Room::WIDE } } else { self.page.size() }; Room(w, h) }
    /// The closed island's size: how many times as wide, and how much higher.
    fn closed(&self) -> (f64, f64) { self.page.closed() }
    fn wait_for(&self, i: Item) -> Option<Instant> { Some(Instant::now() + Duration::from_millis(self.page.set.get(i) as u64)) }

    /// A picture of the right size. The larger one comes before the island grows, the small one once it has shrunk.
    fn new_canvas(&self, scale: f64, room: Room) -> Result<Canvas> {
        let floats = self.page.floats();
        let mut c = Canvas::below(scale, room, self.needs_words(), self.art.as_ref(), if floats { draw::ABOVE } else { 0.0 }, self.page.skin())?;
        (c.closed, c.veil, c.floats, c.dot) = (self.closed(), self.canvas.veil, floats, self.page.is_line());
        if let Some(a) = self.accent() { c.accent = a; }
        (c.bars_as, c.turn, c.lit, c.halo_now) = (self.page.set.get(Item::Beside), self.life.turn, self.life.lit, self.life.halo);
        Ok(c)
    }

    /// A notch became a pill, or the other way round.
    fn reshape(&mut self) {
        if let Ok(c) = self.new_canvas(self.canvas.scale, self.room()) { self.canvas = c; }
        self.aim();
        self.top.value = self.top.target;
        self.reserve();
    }

    /// The closed island says something in letters.
    fn needs_words(&self) -> bool { self.page.set.on(Item::Idle) || self.page.beside.is_some() || !matches!(self.page.shut, Shut::Nothing | Shut::On(Mode::Music)) || self.page.sings() }

    /// Where everything should go from here.
    /// The message goes down on its thread, or back up into the island.
    fn let_hang(&mut self, on: bool) {
        let (calm, lively) = (self.still, self.page.set.get(Item::Motion) == 0 && !self.still);
        let fabric = self.page.skin().fabric();
        let [down, swing, high] = &mut self.hang;
        if on {
            let (was, h) = (down.target == 1.0, self.page.told_shape().0.1);
            if was { high.configure(if calm { 0.25 } else { 0.4 }, 0.9); high.target = h; } else { *high = Spring::new(h, 0.05); } // the next message may be longer
            down.configure(if calm { 0.25 } else { 0.55 }, if lively { 0.68 } else { 1.0 });
            down.target = 1.0;
            if !was && fabric && lively {
                let from = if down.value < 0.05 { -3.2 } else { swing.value };
                *swing = Spring::new(from, 0.04);
                swing.configure(1.05, 0.25);
                swing.target = 0.0;
            }
        } else if down.target != 0.0 {
            down.configure(if calm { 0.2 } else { 0.3 }, 1.0);
            down.target = 0.0;
            swing.configure(0.3, 1.0);
        }
    }

    fn aim(&mut self) {
        self.page.open = self.open;
        self.sort_asks();
        self.arrange();
        self.settle_pill();
        let asks = self.asks();
        if asks { self.page.last = self.page.front(); }
        let line = self.page.is_line();
        let (shut, song) = (self.page.shut, self.page.shut == Shut::On(Mode::Music) && !line);
        let floats = self.page.floats();
        self.canvas.dot = line;
        let (k, more) = self.closed();
        self.page.idle = self.idle_says();
        self.serve();
        if self.canvas.fonts.is_none() && self.needs_words() { if let Ok(c) = self.new_canvas(self.canvas.scale, self.canvas.room) { self.canvas = c; } }
        if !self.canvas.room.holds(self.room()) { if let Ok(c) = self.new_canvas(self.canvas.scale, self.canvas.room.with(self.room())) { self.canvas = c; } }
        let hung = self.page.hung();
        self.let_hang(hung);
        let ((w, h), r, ear) = if asks && !hung { self.page.told_shape() } else if self.open { (self.page.size(), if floats { 42.0 } else { 30.0 }, if floats { 0.0 } else { 14.0 }) } else if line { (ghost::LINE, 3.0, 0.0) } else {
            let (w, h) = shut.size(&self.page);
            ((w * k, h + more), (h + more) / 2.0 - if floats { 0.0 } else { 1.0 }, if floats { 0.0 } else { 7.0 })
        };
        // some looks have corners of their own, and no ears
        let (r, ear) = match self.page.skin().round() { Some((large, small)) if !line => (if h > 50.0 { large } else { small }, 0.0), _ => (r, ear) };
        let top = self.page.top();
        if (w, h, r, ear, top) != (self.width.target, self.height.target, self.round.target, self.ear.target, self.top.target) {
            let smooth = self.still || self.page.set.get(Item::Motion) > 0;
            let grow = w * h > self.width.target * self.height.target;
            for (s, to) in [(&mut self.width, w), (&mut self.height, h), (&mut self.round, r), (&mut self.ear, ear), (&mut self.top, top)] {
                s.configure(if self.still { 0.25 } else if grow { 0.46 } else { 0.42 }, if smooth { 1.0 } else if grow { 0.74 } else { 0.92 });
                s.target = to;
            }
        }
        let small = !self.open && (!asks || hung) && !line;
        self.line.turn(line, 0.88);
        self.pill.turn(song && small, 0.88);
        self.clock.turn(shut == Shut::On(Mode::Timer) && small, 0.88);
        self.level.turn(matches!(shut, Shut::Level | Shut::Song | Shut::Charge) && small, 0.88);
        self.work.turn(matches!(shut, Shut::On(Mode::Job | Mode::Load)) && small, 0.88);
        self.agent.turn(matches!(shut, Shut::On(Mode::Agent) | Shut::Done) && small, 0.88);
        self.idle.turn(self.page.set.on(Item::Idle) && shut == Shut::Nothing && small, 0.88);
        self.shown.turn(self.open && !asks, 0.88);
        self.note.turn(asks, 0.88);
        self.bell.turn(!self.open && self.page.beside.is_some(), 0.88);
        if self.sees(Tab::Sound) {
            if self.volume.is_none() {
                let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
                self.volume = Some(Volume::start(self.aside.is_some().then(|| self.kept_in.clone()), move || unsafe { let _ = PostThreadMessageW(thread, MIX, WPARAM(0), LPARAM(0)); }));
            }
        } else if self.volume.take().is_some() { (self.page.mix.known, self.page.mix.outputs, self.page.level, self.page.mix_scroll) = (false, None, None, 0.0); }
        if self.sees(Tab::Controls) {
            if self.switches.is_none() {
                let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
                self.switches = Some(Switches::start(self.aside.is_some().then(|| self.kept_in.clone()), move || unsafe { let _ = PostThreadMessageW(thread, STATES, WPARAM(0), LPARAM(0)); }));
            }
        } else { self.switches = None; }
        // the sound is only listened to while bars are on screen and something plays
        let bars = !asks && !self.gone && self.page.set.get(Item::Motion) != 2 && if self.open { self.page.has_bars() } else { song || shut == Shut::Song };
        if bars && self.page.song.playing { if self.sound.is_none() { self.sound = Some(Sound::start(self.pretend_sound)); } } else { self.sound = None; }
    }

    fn set_open(&mut self, open: bool) -> Result<()> {
        (self.opens, self.closes) = (None, None);
        if open == self.open { return Ok(()); }
        self.open = open;
        if open {
            self.page.when = when::now();
            if matches!(self.page.tab, Tab::Settings | Tab::Find) { self.page.tab = self.before; }
            (self.page.brief, self.page.peek) = (None, None);
            self.page.roll.on = false;
            self.page.roll.run(false);
            if self.on_bell { self.page.tab = self.bubble_tab(); }
            self.look_at_agents();
            self.look_at_notes();
            self.show_messages();
            self.want_icons();
            self.page.power = self.power();
            self.line_up();
            self.page.coming = self.next_line(18);
        } else {
            self.things.stays = false;
            self.forget_key();
            if self.page.tab == Tab::Find { self.leave_search(); }
            self.end_side(true);
            self.arranged(true);
            (self.page.board.scroll, self.page.board.glide, self.page.inbox.scroll, self.page.forms.grip) = (0.0, None, 0.0, None);
            self.close_file();
            (self.page.edit, self.page.controls.adds, self.page.forms.full) = (None, false, false);
            (self.page.agents.setup, self.page.agents.problem, self.page.agents.list) = (false, None, 0.0);
            self.type_here(None);
            self.point(None);
        }
        self.aim();
        Ok(())
    }

    /// You see the list now: the bell has done its work.
    fn look_at_notes(&mut self) { if self.page.tab == Tab::Notes { self.page.todos.unseen.clear(); self.reread(); } }

    /// Looks for a time in the to-do you type.
    fn reread(&mut self) {
        if self.page.todo.text.is_empty() { self.page.keep_words = false; }
        self.page.timed = notes::typed(&self.page, when::local() as i64);
    }

    /// Asks for the icons that this page shows and that are not there yet.
    fn want_icons(&mut self) {
        let p = &self.page;
        let all: Vec<String> = match p.tab { Tab::Tray => p.tray.files.clone(), Tab::Controls => p.controls.shorts.iter().map(|s| s.target.clone()).filter(|t| files::there(t)).collect(), Tab::Messages => { let mut v: Vec<_> = p.inbox.listed().iter().filter(|m| !m.app_id.is_empty()).map(|m| messages::icon_of(&m.app_id)).collect(); v.sort(); v.dedup(); v } _ => return };
        let new: Vec<_> = all.into_iter().filter(|a| !p.icons.contains_key(a)).collect();
        self.page.icons.extend(new.iter().map(|n| (n.clone(), None))); // asked once
        self.jobs.icons(new);
    }

    fn keep_shelf(&mut self) {
        if let Some(d) = &self.kept_in { store(d, "shelf.txt", self.page.tray.files.iter().map(|f| f.clone() + "\n").collect()); }
        self.page.tray.settle();
        self.want_icons();
    }

    fn keep_shorts(&mut self) {
        if let Some(d) = &self.kept_in { store(d, "shortcuts.txt", self.page.controls.save()); }
        self.page.controls.scroll = self.page.controls.scroll.min(self.page.controls.end());
        self.want_icons();
    }

    /// Opens something, and gets the island out of its way once that worked.
    fn launch(&self, target: &str, with: Option<String>) { self.jobs.open(target, with, Duration::ZERO); }

    fn add_short(&mut self, typed: &str) {
        if !self.page.controls.add(typed) { self.page.controls.link.clear(); self.page.controls.wrong = true; return self.type_here(Some(Spot::Link)); }
        self.type_here(None);
        self.page.controls.adds = false;
        self.keep_shorts();
    }

    /// The tray and the controls page.
    fn act_on_things(&mut self, spot: Spot) {
        let t = &mut self.page.tray;
        match spot {
            Spot::File(i) => {
                let twice = self.clicked.take().is_some_and(|c| c.0 == spot && c.1.elapsed().as_millis() < unsafe { GetDoubleClickTime() } as u128);
                if !twice { self.clicked = Some((spot, Instant::now())); } else if let Some(f) = t.files.get(i).cloned() { self.launch(&f, None); }
            }
            Spot::FileMore(i) => t.shown = t.files.get(i).cloned(),
            Spot::FileCross(i) => if i < t.files.len() { t.files.remove(i); self.keep_shelf(); },
            Spot::EmptyShelf => { t.files.clear(); self.close_file(); self.keep_shelf(); }
            Spot::FileBack => self.close_file(),
            Spot::OpenFile => if let Some(f) = t.shown.clone() { self.launch(&f, None); },
            Spot::ShowFile => if let Some(f) = t.shown.clone() { self.launch("explorer.exe", Some(format!("/select,\"{f}\""))); },
            Spot::Sort(s) => { t.sort = if t.sort == Some(s) { None } else { Some(s) }; t.settle(); }
            Spot::ForgetClips => { t.clips.list.clear(); t.again = None; t.settle(); }
            Spot::Clip(i) => if let Some(c) = t.clips.list.get(i).cloned() {
                if self.jobs.pretends() { self.jobs.log(&format!("copy {}", c.what.row())); } else {
                    if clips::copy(self.window, &c.what).is_err() { return self.flash("The clipboard is busy".into()); }
                    self.own_copy = unsafe { GetClipboardSequenceNumber() };
                }
                self.raise();
                self.page.tray.again = Some((c.turn, Instant::now()));
            },
            Spot::Tile(i) => { let _ = self.press_tile(i); }
            Spot::Short(i) => if let Some(s) = self.page.controls.shorts.get(i) { self.launch(&s.target, None); },
            Spot::ShortCross(i) => if i < self.page.controls.shorts.len() { self.page.controls.shorts.remove(i); self.keep_shorts(); },
            Spot::AddShort => { let c = &mut self.page.controls; (c.adds, c.wrong) = (true, false); c.link.clear(); self.type_here(Some(Spot::Link)); }
            Spot::LeaveShort => { self.type_here(None); self.page.controls.adds = false; }
            Spot::SaveShort => { let s = self.page.controls.link.string(); self.add_short(&s); }
            Spot::Browse => if !self.choosing { self.choosing = true; self.jobs.pick(); },
            _ => {}
        }
    }

    /// What was copied again goes to the top once it has said so.
    fn raise(&mut self) { if let Some((turn, _)) = self.page.tray.again.take() { self.page.tray.clips.raise(turn); } }

    fn stay_awake(&mut self, on: bool) {
        let ok = if self.jobs.pretends() { self.jobs.log(&format!("awake {on}")); true } else { unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS }) }.0 != 0 };
        if ok { self.page.controls.awake = on; self.flash(if on { "Your PC will stay awake" } else { "Your PC can sleep again" }.into()); }
    }

    /// Something new on the list of what you copied.
    fn copied(&mut self, what: Copied) -> Result<()> {
        let turn = self.page.tray.clips.turn();
        match what {
            Copied::Words(w) => self.page.tray.clips.add(What::Words(w), turn),
            Copied::Files(f) => self.page.tray.clips.add(What::Files(f), turn),
            Copied::Raw(b) => { self.jobs.pack(b, turn, Canvas::across(22.4, self.canvas.scale)); return Ok(()); }
        }
        self.page.tray.settle();
        self.again(Tab::Tray, tray::COPIED)
    }

    /// Draws a part of this page again, if it is on show.
    fn again(&mut self, tab: Tab, part: draw::Box) -> Result<()> { if self.sees(tab) && !self.moving() { self.redraw(&[part]) } else { Ok(()) } }

    /// Looks at the clipboard once the other app is done with it.
    fn look_at_clipboard(&mut self) -> Result<()> {
        let Some((_, tries)) = self.looks.take_if(|l| Instant::now() >= l.0) else { return Ok(()) };
        if unsafe { GetClipboardSequenceNumber() } == self.own_copy { return Ok(()); }
        match clips::look(self.window) {
            Ok(Some(c)) => self.copied(c),
            Ok(None) => Ok(()),
            Err(_) => { if tries < 5 { self.looks = Some((Instant::now() + COPIES, tries + 1)); } Ok(()) }
        }
    }

    /// Something hangs over the island, went away or was dropped.
    fn drag(&mut self, d: Drag) -> Result<()> {
        if self.asks() { if !matches!(d, Drag::Dropped(_)) { return Ok(()); } } else if d != Drag::Left {
            if !self.open { self.set_open(true)?; }
            self.show_tab(Tab::Tray);
            self.close_file();
        }
        (self.opens, self.closes, self.left) = (None, None, None);
        self.page.tray.over = d == Drag::Over;
        match d {
            Drag::Over => {}
            Drag::Left => self.left = Some(Instant::now() + LEAVES),
            Drag::Dropped(b) => {
                match b { Brought::Files(f) => { self.page.tray.add(f); self.page.tray.files_scroll = f64::MAX; self.keep_shelf(); } Brought::Words(w) => self.copied(Copied::Words(w))? }
                if !self.inside { self.closes = self.wait_for(Item::Closes); }
            }
        }
        if self.moving() { Ok(()) } else { self.whole() }
    }

    /// Takes in what the threads found out.
    fn take_found(&mut self) -> Result<()> {
        self.look_at_phone()?;
        while let Some(f) = self.jobs.next() {
            match f {
                f @ (Found::Part(..) | Found::Made(..) | Found::Share(_) | Found::Wall(_) | Found::Text(_) | Found::Colour(_) | Found::Heard(_)) => self.take_more(f)?,
                f @ (Found::Louder(_) | Found::Brighter(_) | Found::Flipped(..)) => self.take_turned(f)?,
                Found::Icon(path, i) => { self.page.icons.insert(path, i); if self.sees(Tab::Find) && !self.moving() { self.whole()?; } self.again(Tab::Tray, tray::SHELF)?; self.again(Tab::Controls, controls::low(&self.page))?; let part = self.page.inbox.part(); self.again(Tab::Messages, part)?; if self.page.brief.is_some() && !self.moving() { self.redraw(&[draw::Box::new(100.0, 0.0, 440.0, 84.0)])?; } }
                Found::Gone(gone) => { self.page.tray.files.retain(|f| !gone.contains(f)); if self.page.tray.shown.as_ref().is_some_and(|s| gone.contains(s)) { self.close_file(); } self.keep_shelf(); self.again(Tab::Tray, tray::SHELF)?; }
                Found::Packed(turn, p) => if let Some(p) = p { self.page.tray.clips.add(What::Picture(p), turn); self.again(Tab::Tray, tray::COPIED)?; },
                Found::Picked(path) => {
                    self.choosing = false;
                    if let Some(p) = path { self.add_short(&p); }
                    if !self.inside { self.closes = self.wait_for(Item::Closes); }
                    self.again(Tab::Controls, controls::low(&self.page))?;
                }
                f @ (Found::Apps(_) | Found::Names | Found::Files(..)) => self.take_search(f)?,
                Found::Opened(ok) if self.opened_hit(ok)? => {}
                Found::Opened(true) => self.set_open(false)?,
                Found::Opened(false) => { self.flash("That couldn't be opened".into()); if self.open && !self.asks() && !self.moving() { let part = self.page.flash_part(); self.redraw(&[part])?; } }
            }
        }
        Ok(())
    }

    fn take_states(&mut self) -> Result<()> {
        let Some(s) = self.switches.as_ref().and_then(|s| s.states()) else { return Ok(()) };
        self.page.controls.states = s;
        self.again(Tab::Controls, controls::top(&self.page))
    }

    fn show_tab(&mut self, t: Tab) {
        if t == self.page.tab { return; }
        self.end_side(true);
        self.type_here(None);
        self.arranged(true);
        (self.page.board.scroll, self.page.board.glide, self.page.inbox.scroll) = (0.0, None, 0.0);
        if self.page.tab == Tab::Find { self.leave_search(); } else if matches!(t, Tab::Settings | Tab::Find) && self.page.tab != Tab::Settings { self.before = self.page.tab; }
        if t == Tab::Settings {
            (self.page.scroll, self.page.forms.problem) = (0.0, None);
            self.list_screens();
            // it may have been changed in Task Manager
            if let Some(s) = &self.startup { self.page.set.set(Item::Startup, s.on() as i64); }
        }
        self.page.tab = t;
        self.close_file();
            (self.page.edit, self.page.controls.adds, self.page.forms.full) = (None, false, false);
        self.look_at_notes();
        self.look_at_agents();
        self.show_messages();
        self.want_icons();
        self.page.come = 0.0;
        self.turned = Some(Instant::now());
        self.aim();
    }

    /// A setting you changed: does it, and keeps it.
    fn choose(&mut self, i: Item, v: i64) {
        self.page.set.set(i, v);
        match i {
            Item::Startup => {
                if let Some(s) = &self.startup { s.turn(v != 0); }
                self.page.set.set(i, self.startup.as_ref().is_some_and(|s| s.on()) as i64);
            }
            Item::Capture => self.screened(),
            Item::Motion => self.rest(),
            Item::Colour | Item::Glow => self.dress(),
            Item::Look => self.change_look(),
            Item::Beside => self.canvas.bars_as = v,
            Item::Size => { self.canvas.closed = self.closed(); self.reserve(); }
            _ => self.chosen(i),
        }
        if let (Some(d), true) = (&self.kept_in, i != Item::Startup) { store(d, "settings.txt", self.page.set.save()); }
    }

    /// In or out of recordings and screenshots. If Windows refuses, the switch goes back.
    fn screened(&mut self) {
        let out = self.page.set.on(Item::Capture);
        if unsafe { SetWindowDisplayAffinity(self.window, if out { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) }.is_err() && out { self.page.set.set(Item::Capture, 0); }
    }

    /// Takes in how much should move.
    fn rest(&mut self) {
        let mut moves = windows::core::BOOL(1);
        unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut moves as *mut _ as _), Default::default()); }
        self.still = self.page.set.get(Item::Motion) == 2 || !moves.as_bool();
        for f in [&mut self.pill, &mut self.clock, &mut self.idle, &mut self.shown, &mut self.note, &mut self.bell, &mut self.level, &mut self.agent, &mut self.work] { f.still = self.still; }
    }

    /// Steps aside while an app fills the screen. A timer that ends is still told.
    fn give_way(&mut self, full: bool) -> Result<()> {
        let gone = full && self.page.set.on(Item::Fullscreen) && !self.asks() && self.hold.peeks.is_none_or(|t| Instant::now() >= t);
        if gone == self.gone { return Ok(()); }
        if gone { self.set_open(false)?; (self.inside, self.points) = (false, false); } else { unsafe { let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE); } }
        self.gone = gone;
        self.place_glass();
        self.veiled = Some(Instant::now());
        self.aim();
        Ok(())
    }

    fn veil(&mut self) {
        let seen = self.strength();
        let Some(t) = self.veiled else { if self.ghost.pretend || self.aside.is_none() { self.canvas.veil = (255.0 * seen).round() as u8; } return };
        let k = (t.elapsed().as_secs_f64() / if self.gone { GOES } else { COMES }).min(1.0);
        self.canvas.veil = (255.0 * seen * if self.gone { 1.0 - k } else { k }).round() as u8;
        if k >= 1.0 {
            self.veiled = None;
            if self.gone { unsafe { let _ = ShowWindow(self.window, SW_HIDE); } }
        }
    }

    /// Moves the settings up or down.
    fn scroll(&mut self, to: f64) -> bool {
        let to = to.clamp(0.0, self.canvas.fonts.as_ref().map_or(0.0, |f| options::furthest(f, &self.page)));
        std::mem::replace(&mut self.page.scroll, to) != to
    }

    fn wheel(&mut self, w: WPARAM, l: LPARAM) -> Result<()> {
        let turns = (w.0 >> 16) as i16 as f64 / 120.0;
        if !self.open && !self.asks() { return if self.inside { self.roll_over(turns) } else { Ok(()) }; }
        if self.page.drag.is_some() || self.page.level.is_some() { return Ok(()); }
        let (o, s) = (self.at(), self.canvas.scale);
        let at = (((l.0 & 0xFFFF) as i16 as i32 - o.x) as f64 / s - self.left(), ((l.0 >> 16 & 0xFFFF) as i16 as i32 - o.y) as f64 / s - self.canvas.up);
        if self.asks() { return match self.wheel_told(turns, at) { Some(part) if !self.moving() => self.redraw(&[part]), _ => Ok(()) }; }
        if at.1 < 40.0 { return self.roll_over(turns); }
        let p = &mut self.page;
        let by = |now: &mut f64, most: f64| { let to = (*now - turns * 48.0).clamp(0.0, most); std::mem::replace(now, to) != to };
        let part = match p.tab {
            Tab::Settings => { let most = self.canvas.fonts.as_ref().map_or(0.0, |f| options::furthest(f, p)); by(&mut p.scroll, most).then_some(options::RIGHT) }
            Tab::Notes if notes::NOTE.holds(at) => { let most = self.canvas.fonts.as_ref().map_or(0.0, |f| (f.high(&p.note, notes::WRITTEN, notes::PAPER.w).0 - notes::paper(p).h).max(0.0)); by(&mut p.note_scroll, most).then_some(notes::NOTE) }
            Tab::Notes if p.edit.is_some() => notes::stepper(p, at).zip(p.edit.as_mut()).map(|(i, e)| { e.step(i, if turns > 0.0 { 1 } else { -1 }, when::local() as i64); notes::SIDE }),
            Tab::Notes if notes::SIDE.holds(at) => { let most = notes::furthest(p); by(&mut p.todo_scroll, most).then_some(notes::SIDE) }
            Tab::Tray if tray::SHELF.holds(at) && p.tray.shown.is_none() => { let most = p.tray.files_end(); by(&mut p.tray.files_scroll, most).then_some(tray::SHELF) }
            Tab::Tray if tray::COPIED.holds(at) => { let most = p.tray.clips_end(); by(&mut p.tray.clips_scroll, most).then_some(tray::COPIED) }
            Tab::Controls if controls::low(p).holds(at) && !p.controls.adds => { let most = p.controls.end(); by(&mut p.controls.scroll, most).then(|| controls::low(p)) }
            // this one glides, and the pictures come from the loop
            Tab::Widgets if p.board.edit.is_none() => { let from = p.board.glide.map_or(p.board.scroll, |g| g.1); p.board.scroll_to(from - turns * 96.0, true).then(|| p.board.part()) }
            Tab::Messages => { let most = p.inbox.furthest(); by(&mut p.inbox.scroll, most).then(|| p.inbox.part()) }
            Tab::Agents => { let most = self.canvas.fonts.as_ref().map_or(0.0, |f| asks::furthest(f, &p.agents)); by(&mut p.agents.list, most).then_some(asks::LIST) }
            Tab::Translate if translate::ROW.holds(at) => { let most = self.canvas.fonts.as_ref().map_or(0.0, |f| translate::chips_end(f, p)); let to = (p.words.chips - turns * 96.0).clamp(0.0, most); (std::mem::replace(&mut p.words.chips, to) != to).then_some(translate::ROW) }
            Tab::Translate => {
                let input = translate::INPUT.holds(at);
                if !input && !translate::OUTPUT.holds(at) { return Ok(()); }
                let (own, part, wide) = if input { (&p.words.input, translate::INPUT, translate::WRITTEN) } else { (&p.words.out, translate::OUTPUT, translate::OUT) };
                let most = self.canvas.fonts.as_ref().map_or(0.0, |f| (f.high(own, translate::TYPE, wide.w).0 - wide.h).max(0.0));
                by(if input { &mut p.words.in_scroll } else { &mut p.words.out_scroll }, most).then_some(part)
            }
            Tab::Sound => { let most = mixer::furthest(p); by(&mut p.mix_scroll, most).then_some(mixer::ALL) }
            _ => None,
        };
        let Some(part) = part else { return Ok(()) };
        let found = page::find(&self.canvas, &self.page, at);
        self.point(found);
        if self.moving() { Ok(()) } else { self.redraw(&[part]) }
    }

    /// Where the page that is on show begins.
    fn left(&self) -> f64 { (self.canvas.wide - if self.asks() { OPEN.0 } else { self.page.size().0 }) / 2.0 }

    /// Typing is the one time the island takes the keyboard.
    fn type_here(&mut self, at: Option<Spot>) {
        let old = self.typing();
        if at == old { return; }
        if let Some(o) = old { let f = self.field(o); (f.typing, f.lit) = (false, false); }
        if let Some(Spot::Key(n)) = at { self.page.keys.which = n; }
        if matches!(old, Some(Spot::Key(_))) || matches!(at, Some(Spot::Key(_))) { self.listen_for_keys(matches!(at, Some(Spot::Key(_)))); }
        if let Some(n) = at { let f = self.field(n); (f.typing, f.lit) = (true, true); }
        if old == Some(Spot::Note) { self.save_note(); }
        self.blinked = Instant::now();
        let on = at.is_some();
        if on && old.is_some() { return; }
        unsafe {
            let style = GetWindowLongPtrW(self.window, GWL_EXSTYLE);
            let quiet = WS_EX_NOACTIVATE.0 as isize;
            SetWindowLongPtrW(self.window, GWL_EXSTYLE, if on { style & !quiet } else { style | quiet });
            if on { let _ = SetForegroundWindow(self.window); let _ = SetFocus(Some(self.window)); }
        }
    }

    fn point(&mut self, at: Option<(Spot, draw::Box)>) -> Vec<draw::Box> {
        let spot = at.map(|a| a.0);
        if self.page.over == spot { return vec![]; }
        self.page.over = spot;
        POINTER.store(match spot { None => 0, Some(Spot::Key(_)) => 1, Some(s) if s.typed() => 2, _ => 1 }, Relaxed);
        let old = std::mem::replace(&mut self.under, at);
        old.into_iter().chain(at).map(|a| a.1).filter(|b| b.w > 0.0).collect()
    }

    fn flash(&mut self, words: String) { self.page.flash = Some((words, 1.0)); self.flashed = Some(Instant::now()); }

    /// Kept at once, so that a crash or a restart does not lose a timer.
    fn keep(&self) {
        if let Some(d) = &self.kept_in { store(d, "clocks.txt", self.page.clocks.save()); }
    }

    fn keep_todos(&mut self) {
        if let Some(d) = &self.kept_in { store(d, "todos.txt", self.page.todos.save()); }
        self.page.coming = self.next_line(18);
        self.page.todo_scroll = self.page.todo_scroll.min(notes::furthest(&self.page));
    }

    fn save_note(&mut self) {
        if let (Some(_), Some(d)) = (self.unsaved.take(), &self.kept_in) { store(d, "notes.txt", self.page.note.string()); }
    }

    /// Keeps the caret of the note in view.
    fn follow(&mut self) {
        let Some(f) = &self.canvas.fonts else { return };
        let p = &mut self.page;
        let paper = notes::paper(p);
        let (high, line) = f.high(&p.note, notes::WRITTEN, paper.w);
        let y = f.caret(&p.note, notes::WRITTEN, paper.w).map_or(0.0, |c| c.1);
        p.note_scroll = p.note_scroll.clamp((y + line - paper.h).max(0.0), y.max(0.0)).min((high.max(y + line) - paper.h).max(0.0));
    }

    /// The same for what is translated.
    fn follow_words(&mut self) {
        let Some(f) = &self.canvas.fonts else { return };
        let (w, paper) = (&mut self.page.words, translate::WRITTEN);
        let (high, line) = f.high(&w.input, translate::TYPE, paper.w);
        let y = f.caret(&w.input, translate::TYPE, paper.w).map_or(0.0, |c| c.1);
        w.in_scroll = w.in_scroll.clamp((y + line - paper.h).max(0.0), y.max(0.0)).min((high.max(y + line) - paper.h).max(0.0));
    }

    /// Enter or the plus: the to-do, and its time when it has one that is still to come.
    fn add_todo(&mut self) {
        let words = self.page.todo.string().trim().to_string();
        if words.is_empty() { return self.type_here(Some(Spot::Todo)); }
        self.reread();
        match self.page.timed.take().filter(|t| !t.past) {
            Some(t) => { let words = if t.rest.trim().is_empty() { words } else { t.rest.clone() }; self.page.todos.add(words, Some(t.at), t.repeat); }
            None => self.page.todos.add(words, None, None),
        }
        self.page.todo.clear();
        self.reread();
        // the new one is the last of those that are open
        let n = self.page.todos.list.iter().filter(|t| !t.done).count();
        self.page.todo_scroll = notes::show_row(&self.page, n - 1);
        self.keep_todos();
    }

    /// Sets a level on the sound page: shown at once, done by the thread.
    fn level(&mut self, s: Spot, v: f64) {
        let m = &mut self.page.mix;
        match s {
            Spot::Bright => m.bright = Some(v),
            Spot::App(i) => if let Some(a) = m.apps.as_mut().and_then(|a| a.get_mut(i)) { a.volume = v; },
            _ => { m.volume = v; m.muted &= v <= 0.0; }
        }
        self.page.level = Some((s, v));
        self.ask(mixer::order(s, v));
    }

    fn ask(&mut self, d: Do) { if let Some(v) = &mut self.volume { v.order(d); } }

    /// The thread has something new.
    fn take_mix(&mut self) -> Result<()> {
        let Some(v) = &self.volume else { return Ok(()) };
        if !v.up_to_date() { return Ok(()); } // you did more since: its answer to that is still to come
        self.page.mix = v.mix.lock().unwrap().clone();
        self.page.mix_scroll = self.page.mix_scroll.min(mixer::furthest(&self.page));
        if self.moving() { Ok(()) } else { self.redraw(&[mixer::ALL]) }
    }

    /// What was pressed on the notes page or on a reminder.
    fn act_on_notes(&mut self, spot: Spot, here: i64) {
        let p = &mut self.page;
        match spot {
            Spot::AddTodo => return self.add_todo(),
            Spot::Words => { p.keep_words = true; p.timed = None; return; }
            Spot::Tick(i) => if i < p.todos.list.len() { if let Some(next) = p.todos.finish(i, here) { self.flash(format!("Next: {}", when::when_text(next, here))); } },
            Spot::Bell(i) => if i < p.todos.list.len() { p.edit = Some(notes::Edit::new(p, i, here)); self.type_here(None); return; },
            Spot::Cross(i) => if i < p.todos.list.len() { p.todos.remove(i); },
            Spot::Clear => p.todos.clear_done(),
            Spot::Back => { p.edit = None; return; }
            Spot::Step(i, more) => { if let Some(e) = &mut p.edit { e.step(i, if more { 1 } else { -1 }, here); } return; }
            Spot::Often(i) => { if let Some(e) = &mut p.edit { e.repeat = notes::repeats(i); } return; }
            Spot::Quick(i) => if let Some(e) = p.edit.take() { p.todos.postpone(e.which, notes::quick(i, here)); },
            Spot::Forget => if let Some(e) = p.edit.take() { p.todos.set(e.which, None, None, here); },
            Spot::Set => if let Some((t, e)) = p.edit.and_then(|e| e.time(here).map(|t| (t, e))) { p.edit = None; p.todos.set(e.which, Some(t), e.repeat, here); },
            _ => {
                let _ = self.check_todos(); // counts how long it has been there
                let how = match spot { Spot::Done => Answer::Done, Spot::Later => Answer::Later, _ => Answer::Leave };
                if !self.page.todos.answer(how, here, self.page.set.get(Item::Later)) { return; }
                if spot == Spot::Again { self.page.tab = Tab::Notes; let _ = self.set_open(true); self.look_at_notes(); }
            }
        }
        self.keep_todos();
    }

    fn add(&mut self, length: f64, name: Option<String>) {
        match self.page.clocks.add(length, name, when::utc()) { Ok(()) => self.page.field.clear(), Err(why) => self.flash(why) }
        if self.page.clocks.full() { self.type_here(None); }
    }

    /// Enter, the plus or Start. A name alone takes the length on the big clock, when that is what it shows.
    fn add_typed(&mut self) {
        let (name, length) = length::read(&self.page.field.string());
        let none = self.page.clocks.timers.is_empty();
        match (length.or(none.then_some(self.page.clocks.length)), name) {
            (Some(l), name) => self.add(l, name),
            (None, None) => self.flash("Type a length, like 5 min".into()),
            (None, Some(n)) => { let short = if n.chars().count() <= 18 { n } else { n.chars().take(17).collect::<String>().trim_end().to_string() + "…" }; self.flash(format!("How long? Try “{short} 5 min”")) }
        }
    }

    /// Something was pressed and let go.
    fn act(&mut self, spot: Spot) {
        if self.answer_low(spot) { return; }
        if self.act_more(spot).unwrap_or(true) { return; }
        if self.act_busy(spot).unwrap_or(true) { return; }
        if self.act_live(spot) { return self.aim(); }
        let (now, here) = (when::utc(), when::local());
        let reminds = self.page.clocks.notice.is_none() && self.page.todos.notice.is_some();
        if reminds && matches!(spot, Spot::Again | Spot::Dismiss | Spot::Done | Spot::Later) || matches!(spot, Spot::AddTodo | Spot::Words | Spot::Tick(_) | Spot::Bell(_) | Spot::Cross(_) | Spot::Clear | Spot::Back | Spot::Quick(_) | Spot::Step(..) | Spot::Often(_) | Spot::Forget | Spot::Set) {
            self.act_on_notes(spot, here as i64);
            return self.aim();
        }
        if matches!(spot, Spot::File(_) | Spot::FileMore(_) | Spot::FileCross(_) | Spot::EmptyShelf | Spot::FileBack | Spot::OpenFile | Spot::ShowFile | Spot::Sort(_) | Spot::Clip(_) | Spot::ForgetClips | Spot::Tile(_) | Spot::Short(_) | Spot::ShortCross(_) | Spot::AddShort | Spot::Browse | Spot::SaveShort | Spot::LeaveShort) { return self.act_on_things(spot); }
        let c = &mut self.page.clocks;
        match spot {
            Spot::Tab(t) => self.show_tab(t),
            Spot::Section(s) => self.go_to(s),
            Spot::Flip(i) => {
                let on = self.page.set.on(i);
                self.choose(i, !on as i64);
                if self.page.set.on(i) != on && !self.still { self.page.flip = Some((i, 0.0)); self.flipped = Some(Instant::now()); }
            }
            Spot::Pick(i, n) => self.choose(i, options::value(&self.page, i, n)),
            Spot::LookOf(n) => self.choose(Item::Look, n as i64),
            Spot::Colour(n) => self.choose(Item::Colour, n as i64),
            Spot::ClockFace(n) => self.choose(Item::ClockFont, n as i64),
            Spot::ClockInk(n) => self.choose(Item::ClockColour, n as i64),
            Spot::Quit => unsafe { PostQuitMessage(0) },
            Spot::Thumb => {}
            Spot::Coming => self.show_tab(self.page.coming.as_ref().map_or(Tab::Notes, |c| c.1)),
            Spot::Mute => { self.page.mix.muted ^= true; self.ask(Do::Mute); }
            Spot::Hush(i) => { if let Some(a) = self.page.mix.apps.as_mut().and_then(|a| a.get_mut(i)) { a.muted ^= true; } self.ask(Do::AppMute(i)); }
            Spot::Device => { let on = self.page.mix.outputs.is_none(); self.page.mix_scroll = 0.0; self.ask(Do::Outputs(on)); }
            Spot::Output(i) => self.ask(Do::Use(i)),
            Spot::Kind(k) => { c.kind = k; if k != Kind::Timer { self.type_here(None); } }
            Spot::Add => self.add_typed(),
            Spot::Less => c.adjust(-1.0, self.page.pick_seconds),
            Spot::More => c.adjust(1.0, self.page.pick_seconds),
            Spot::Minutes => self.page.pick_seconds = false,
            Spot::Seconds => self.page.pick_seconds = true,
            Spot::Chip(i) => { let name = length::read(&self.page.field.string()).0; self.add(timers::PRESETS[i].1, name); }
            Spot::Focus(i) => (c.focus_minutes, c.break_minutes) = timers::FOCUS[i],
            Spot::Reset => c.reset(),
            Spot::Start => if c.kind == Kind::Timer && !c.active() { self.add_typed() } else { c.toggle(now, here) },
            Spot::Pause(i) => if let Some(t) = c.timers.get_mut(i) { if t.ends.is_some() { t.pause(now) } else { t.start(now) } },
            Spot::Remove(i) => if i < c.timers.len() { c.timers.remove(i); },
            Spot::Again | Spot::Dismiss => if c.answer(spot == Spot::Again, now) { alarm::stop(); },
            _ => if let Some(o) = page::order(spot) { self.order(o); },
        }
        if !matches!(spot, Spot::Tab(_) | Spot::Kind(_) | Spot::Previous | Spot::Play | Spot::Next) && self.page.tab == Tab::Timer || matches!(spot, Spot::Again | Spot::Dismiss) { self.keep(); }
        self.aim();
    }

    /// A key while typing. Returns whether something changed.
    fn key(&mut self, message: u32, w: WPARAM) -> Result<bool> {
        let Some(place) = self.typing() else { return Ok(false) };
        if let Spot::Key(_) = place { return self.record(message, w.0 as u32); }
        if place == Spot::Find && message != WM_CHAR { if let Some(r) = self.search_key(w.0 as u32, unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0)? { return Ok(r); } }
        let old = (place == Spot::Find).then(|| self.page.find.field.text.clone());
        let note = place == Spot::Note;
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let (ctrl, shift, alt) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
        let window = self.window;
        if place == Spot::Own { self.page.agents.stay(); }
        // these go over several lines
        let paper = match place { Spot::Note => Some((notes::WRITTEN, notes::PAPER.w)), Spot::Words2 => Some((translate::TYPE, translate::WRITTEN.w)), _ => None };
        let before = paper.map(|_| self.field(place).text.clone());
        let f = self.field(place);
        if message == WM_CHAR {
            if w.0 < 32 || w.0 == 127 { return Ok(false); }
            f.put(&[w.0 as u16]);
        } else {
            match VIRTUAL_KEY(w.0 as u16) {
                VK_RETURN if note => f.put(&[10]),
                VK_RETURN if matches!(place, Spot::Search | Spot::Words2) => return Ok(false),
                VK_RETURN if place == Spot::Own => { self.act_busy(Spot::Send)?; }
                VK_RETURN if matches!(place, Spot::Blank(_)) => if let Spot::Blank(b) = place { self.act(Spot::Fill(b)); },
                VK_RETURN if place == Spot::Link => self.act_on_things(Spot::SaveShort),
                VK_RETURN if place == Spot::Todo => { self.add_todo(); self.aim(); }
                VK_RETURN => { self.add_typed(); self.keep(); self.aim(); }
                k @ (VK_UP | VK_DOWN | VK_HOME | VK_END) if paper.is_some() && !ctrl => {
                    let own = if note { &mut self.page.note } else { &mut self.page.words.input };
                    if let (Some(f), Some((style, wide))) = (&self.canvas.fonts, paper) {
                        let ((x, y), (_, line)) = (f.caret(own, style, wide)?, f.high(own, style, wide));
                        let turned = field::leftwards(&own.text);
                        let at = match k { VK_UP => (x, y - line / 2.0), VK_DOWN => (x, y + line * 1.5), k => (if (k == VK_HOME) != turned { -9.0 } else { 9999.0 }, y + line / 2.0) };
                        let to = f.spot(own, style, wide, at)?;
                        own.go(to, shift);
                    }
                }
                VK_Z if ctrl && !alt => f.undo(shift),
                VK_Y if ctrl && !alt => f.undo(true),
                VK_ESCAPE => if self.open { self.set_open(false)? } else { self.type_here(None) },
                VK_BACK => f.erase(false, ctrl),
                VK_DELETE => f.erase(true, ctrl),
                k @ (VK_LEFT | VK_RIGHT) => {
                    let on = (k == VK_RIGHT) != field::leftwards(&f.text);
                    let s = f.selected();
                    let to = if shift || ctrl || s.is_empty() { f.step(on, ctrl) } else if on { s.end } else { s.start };
                    f.go(to, shift);
                }
                VK_HOME => f.go(0, shift),
                VK_END => f.go(f.text.len(), shift),
                VK_A if ctrl && !alt => f.all(),
                VK_V if ctrl && !alt => { let t = clips::read(window, f.most.max(400)); f.put(&t); }
                k @ (VK_C | VK_X) if ctrl && !alt && !f.selected().is_empty() => { clips::write(window, &f.text[f.selected()]); if k == VK_X { f.put(&[]); } }
                _ => return Ok(false),
            }
        }
        if before.is_some_and(|b| b != self.field(place).text) { if note { self.unsaved = Some(Instant::now()); } else { self.typed_words(); } }
        if place == Spot::Words2 { self.follow_words(); }
        if note { self.follow(); }
        if place == Spot::Todo { self.reread(); }
        if place == Spot::Search { self.page.tray.clips_scroll = 0.0; }
        if old.is_some_and(|o| o != self.page.find.field.text) { self.search(false); self.aim(); }
        if let Some(t) = self.typing() { self.field(t).lit = true; }
        self.blinked = Instant::now();
        Ok(true)
    }

    fn order(&mut self, order: Order) {
        match &self.media {
            Some(m) => {
                // shown at once: the player's own report comes a little later
                if let Order::Seek(to) = order { self.page.song.position = to; self.page.song.at = Some(Instant::now()); }
                m.order(order);
            }
            None => { let mut s = self.page.song.clone(); s.pretend(order); self.set_song(s); }
        }
    }

    /// The pointer moved, pressed or let go over the window. Returns whether to draw it all again.
    fn mouse(&mut self, message: u32, l: LPARAM) -> Result<bool> {
        let s = self.canvas.scale;
        let (x, y) = ((l.0 & 0xFFFF) as i16 as f64 / s, (l.0 >> 16 & 0xFFFF) as i16 as f64 / s - self.canvas.up);
        let (middle, half) = (self.canvas.wide / 2.0, self.width.value / 2.0);
        // the shadow around the island is part of the window, but not of the island
        self.on_bell = message != WM_MOUSELEAVE && !self.open && self.page.beside.is_some() && self.canvas.bell(self.width.value, self.height.value).holds((x, y));
        let inside = self.on_bell || message != WM_MOUSELEAVE && (x - middle).abs() < half && y < self.height.value && (y >= 0.0 || self.canvas.up == 0.0)
            // a message on its thread hangs below the island and is wider
            || message != WM_MOUSELEAVE && self.canvas.hung.is_some_and(|(t, _, wide, high)| t > 0.5 && y >= 0.0 && (x - middle).abs() < wide / 2.0 && y < self.height.value + draw::THREAD + high);
        if message == WM_MOUSEMOVE && self.aside.is_none() {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.window, dwHoverTime: 0 };
            unsafe { let _ = TrackMouseEvent(&mut t); }
        }
        let asks = self.asks();
        if inside != self.inside {
            self.inside = inside;
            self.closes = None;
            if inside { self.things.stays = false; }
            if !inside && !self.things.stays && self.open && self.page.drag.is_none() && self.page.level.is_none() && !self.held.is_some_and(|h| matches!(h, Spot::Thumb | Spot::Take(_) | Spot::Lend(_) | Spot::Grip(_) | Spot::SidePick(_))) { self.closes = self.wait_for(Item::Closes); }
        }
        let points = inside && (self.open || asks || self.pointing_opens((x, y)));
        if points != self.points {
            (self.points, self.opens) = (points, None);
            if points && !self.open && !asks && self.page.set.on(Item::Hover) { self.opens = self.wait_for(Item::Opens); }
        }
        if asks && inside { self.page.agents.stay(); }
        if !self.open && (!asks || self.on_bell) {
            // another right click in the same place trades them back, though the bubble has moved
            if message == WM_RBUTTONUP && (self.on_bell || self.swapped.is_some_and(|s| (s.0 - x).hypot(s.1 - y) < 8.0)) && self.swap((x, y)) { return Ok(true); }
            if message == WM_LBUTTONUP && self.on_bell && self.open_folder() { return Ok(false); }
            if matches!(message, WM_MBUTTONUP | WM_RBUTTONUP) && inside && !asks { self.clicked_shut(message == WM_RBUTTONUP)?; return Ok(true); }
            if message == WM_LBUTTONUP && inside { self.set_open(true)?; return Ok(true); }
            return Ok(false);
        }
        let at = (x - self.left(), y);
        let found = if inside { page::find(&self.canvas, &self.page, at) } else { None };
        let mut over = found.map(|f| f.0);
        let mut again = message == WM_MOUSEMOVE && self.page.tab == Tab::Find && self.held.is_none() && self.point_at_hit(over, at);
        let letter = |i: &Self, s: Spot| i.canvas.fonts.as_ref().map_or(0, |f| match s {
            Spot::Note => f.spot(&i.page.note, notes::WRITTEN, notes::PAPER.w, (at.0 - notes::PAPER.x, at.1 - notes::PAPER.y + i.page.note_scroll)).unwrap_or(0),
            Spot::Words2 => f.spot(&i.page.words.input, translate::TYPE, translate::WRITTEN.w, (at.0 - translate::WRITTEN.x, at.1 - translate::WRITTEN.y + i.page.words.in_scroll)).unwrap_or(0),
            Spot::Own => asks::letter(f, &i.page.agents, at.0),
            Spot::Todo => notes::letter(f, &i.page.todo, at.0),
            Spot::Search => tray::letter(f, &i.page.tray, at.0),
            Spot::Link => controls::letter(f, &i.page.controls, at.0),
            Spot::Blank(b) => options::letter(f, &i.page, b, at.0),
            Spot::Key(_) => 0,
            Spot::Find => finder::letter(f, &i.page, at.0),
            _ => timers::letter(f, &i.page, at.0),
        });
        let grabs = |s: Option<Spot>| s.is_some_and(|s| s.typed() || s.slides() || matches!(s, Spot::Track | Spot::Thumb | Spot::Take(_) | Spot::Lend(_) | Spot::Grip(_) | Spot::SidePick(_)));
        match message {
            // it may have appeared under a pointer that was already clicking
            WM_LBUTTONDOWN if self.page.brief.as_ref().is_some_and(|b| Instant::now() < b.armed) => {}
            WM_LBUTTONDOWN => {
                self.touched((x, y));
                self.held = over;
                self.grab(over, at);
                self.down = (x, y);
                if over == Some(Spot::Track) { self.page.drag = Some(page::along(&self.page, at.0)); }
                if let Some(s) = over.filter(|s| s.typed()) { self.type_here(Some(s)); let to = letter(self, s); self.field(s).go(to, false); again = true; }
                if let Some(s) = over.filter(|s| s.slides()) { self.level(s, mixer::along(&self.page, s, at.0)); again = true; }
                if let Some(s @ Spot::Step(..)) = over { self.act(s); self.steps = Some((s, Instant::now() + HOLDS)); again = true; }
                if over == Some(Spot::Thumb) { self.grip = at.1 - self.canvas.fonts.as_ref().and_then(|f| options::thumb(f, &self.page)).map_or(0.0, |t| t.y); }
                if grabs(over) { unsafe { SetCapture(self.window); } }
                if let Some((s, b)) = found.filter(|f| f.0.held() < 1.0) { self.page.press = Some((s, 1.0)); self.press.value = 1.0; self.pressed_part = b; }
            }
            WM_LBUTTONUP => {
                if grabs(self.held) { unsafe { let _ = ReleaseCapture(); } }
                if self.page.drag.take().is_some() {
                    self.order(Order::Seek(page::along(&self.page, at.0) * self.page.song.length));
                    if !inside { self.closes = self.wait_for(Item::Closes); }
                } else if self.page.level.take().is_some() {
                    again = true;
                    if !inside { self.closes = self.wait_for(Item::Closes); }
                } else if self.held == Some(Spot::Thumb) || self.let_go() {
                    again = self.held != Some(Spot::Thumb);
                    if again { self.aim(); }
                    if !inside { self.closes = self.wait_for(Item::Closes); }
                } else if let Some(o) = over.filter(|o| self.held == Some(*o) && !o.typed() && !matches!(o, Spot::Step(..))) {
                    self.act(o);
                    again = true;
                }
                self.held = None;
                self.steps = None;
            }
            // the same as its small button, or the settings page of a switch
            WM_RBUTTONUP => match over {
                Some(Spot::File(i)) => { self.act_on_things(Spot::FileMore(i)); again = true; }
                Some(Spot::Tile(i)) => if let Some(s) = controls::TILES[i].page { self.launch(s, None); },
                _ if self.sees(Tab::Home) && inside && page::SIDE.holds(at) && self.page.side.is_none() => { self.act(Spot::To(options::Section::Widgets)); again = true; }
                _ if self.sees(Tab::Widgets) && inside && at.1 > 44.0 && self.page.board.edit.is_none() => { self.act(Spot::To(options::Section::Widgets)); again = true; }
                _ => {}
            },
            _ => {
                if let Some(part) = self.held.and_then(|_| self.carry(at)) { self.aim(); if !self.moving() { self.redraw(&[part])?; } }
                if let Some(Spot::File(i)) = self.held { if (x - self.down.0).abs().max((y - self.down.1).abs()) >= 5.0 { self.held = None; self.drag_out(i)?; return Ok(true); } }
                if self.page.drag.is_some() { self.page.drag = Some(page::along(&self.page, at.0)); }
                if self.held == Some(Spot::Thumb) {
                    let all = self.canvas.fonts.as_ref().map_or(0.0, |f| options::furthest(f, &self.page)) + options::VIEW.h;
                    if self.scroll((at.1 - self.grip - options::VIEW.y) / options::VIEW.h * all) && !self.moving() { self.redraw(&[options::RIGHT])?; }
                }
                if let Some(s) = self.held.filter(|s| s.typed() && self.typing() == Some(*s)) { let to = letter(self, s); if to != self.field(s).caret { self.field(s).go(to, true); if s == Spot::Note { self.follow(); } if s == Spot::Words2 { self.follow_words(); } again = true; } }
                if let Some((s, old)) = self.page.level { let v = mixer::along(&self.page, s, at.0); if v != old { self.level(s, v); if !self.moving() { self.redraw(&[mixer::ALL])?; } } }
            }
        }
        if self.page.drag.is_some() { over = Some(Spot::Track); }
        if let Some((s, _)) = self.page.level { over = Some(s); }
        if let Some((s, _)) = self.page.press {
            let down = self.held == Some(s) && over == Some(s);
            let to = if down { s.held() } else { 1.0 };
            if self.press.target != to { self.press.configure(if down { 0.12 } else { 0.32 }, if down { 1.0 } else { 0.55 }); self.press.target = to; }
        }
        // after a click something else may lie there
        let found = if self.page.drag.is_some() { Some((Spot::Track, page::ROW)) } else if let Some((s, _)) = self.page.level { Some((s, mixer::ALL)) } else if again && inside { page::find(&self.canvas, &self.page, (x - self.left(), y)) } else { found };
        let parts = self.point(found);
        if !again && !self.moving() {
            if !parts.is_empty() { self.redraw(&parts)?; }
            self.progress()?;
        }
        Ok(again)
    }

    /// Drags a file out of the island. Everything here waits until you let go.
    fn drag_out(&mut self, i: usize) -> Result<()> {
        let Some(f) = self.page.tray.files.get(i).cloned() else { return Ok(()) };
        self.jobs.drag(self.window, &f);
        self.jobs.check(self.page.tray.files.clone());
        // what came meanwhile was not heard
        (self.inside, self.points) = (false, false);
        self.closes = self.wait_for(Item::Closes);
        let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        for m in [SONG, MIX, STATES, FOUND, live::FEED, live::NET, live::SIGHT, live::USED, busy::HEARD, busy::SAID, senses::SENSED] { unsafe { let _ = PostThreadMessageW(thread, m, WPARAM(0), LPARAM(0)); } }
        Ok(())
    }

    fn moving(&self) -> bool { self.glass.moving() || !self.hang.iter().all(|s| s.settled()) || self.wardrobe.moving() || self.fading() || self.turned.is_some() || self.veiled.is_some() || self.page.peek.as_ref().is_some_and(|p| p.what.glides()) || [&self.pill, &self.clock, &self.idle, &self.shown, &self.note, &self.bell, &self.level, &self.agent, &self.work, &self.line].iter().any(|f| f.moving()) || ![&self.width, &self.height, &self.round, &self.ear, &self.top].iter().all(|s| s.settled()) }

    fn look(&self) -> Look {
        let fine = std::array::from_fn(|i| {
            let (a, b) = (i * FINE / 16, ((i + 1) * FINE / 16).max(i * FINE / 16 + 1));
            self.fine[a..b].iter().sum::<f64>() / (b - a) as f64
        });
        Look { w: self.width.value, h: self.height.value, r: self.round.value, ear: self.ear.value, line: self.line.now(), pill: self.pill.now(), clock: self.clock.now(), idle: self.idle.now(), page: self.shown.now(), note: self.note.now(), bell: self.bell.now(), level: self.level.now(), agent: self.agent.now(), work: self.work.now(), bars: self.bars, fine }
    }

    fn at(&self) -> POINT { self.place_of(&self.canvas) }
    /// Where a window belongs whose picture has the island in its middle.
    fn place_of(&self, c: &Canvas) -> POINT {
        let (left, screen, top) = self.screen.as_ref().map_or_else(|| (0.0, unsafe { GetSystemMetrics(SM_CXSCREEN) } as f64, 0.0), |s| (s.at.left as f64, (s.at.right - s.at.left) as f64, s.at.top as f64));
        POINT { x: (left + (screen - c.wide * c.scale) / 2.0 + self.aside.unwrap_or(0.0) * c.scale).round() as i32, y: (top + (self.top.value - c.up) * c.scale).round() as i32 }
    }

    fn whole(&mut self) -> Result<()> {
        let look = self.look();
        self.wardrobe.draw_city(&self.page, self.canvas.scale, (self.width.target, self.height.target), &self.kept_in, look.bell.seen > 0.004);
        self.wardrobe.choose(&self.page, self.canvas.scale, self.still);
        let [t, swing, high] = &self.hang;
        self.canvas.hung = (t.value > 0.01).then_some((t.value, swing.value, messages::POP, high.value));
        let mut worn = self.wardrobe.worn(look.bell.seen > 0.004, self.canvas.hung.is_some());
        self.dress_glass(&mut worn);
        self.canvas.wear(&worn.iter().map(|(c, s)| (&**c, *s)).collect::<Vec<_>>());
        self.row = self.page.row(self.canvas.scale);
        self.counted = self.counts();
        self.canvas.hangs = self.height.value == self.height.target && matches!(self.page.shut, Shut::Nothing | Shut::On(Mode::Music)) && !self.asks();
        self.canvas.whole(&look, &self.page)?;
        self.canvas.show(self.window, self.at(), None)?;
        self.place_glass();
        Ok(())
    }

    fn redraw(&mut self, parts: &[draw::Box]) -> Result<()> {
        if self.canvas.hung.is_some() { return self.whole(); }
        let mut all = None;
        for &p in parts { let r = self.canvas.page_part(&self.page, p)?; all = Some(all.map_or(r, |a| join(a, r))); }
        self.canvas.show(self.window, self.at(), all)
    }

    /// The times and the bar between them, when they have moved on.
    fn progress(&mut self) -> Result<()> {
        if !self.open || self.asks() || self.page.tab != Tab::Home { return Ok(()); }
        let row = self.page.row(self.canvas.scale);
        if row == self.row { return Ok(()); }
        self.row = row;
        if self.page.skin() == skin::Skin::Retro { return self.redraw(&[page::ROW, page::SLIDER]); }
        self.redraw(&[page::ROW])
    }

    /// Moves the bars. False once they rest.
    fn step_bars(&mut self, step: f64) -> (bool, bool) {
        let levels = self.sound.as_ref().map(|s| s.levels());
        let (mut moved, mut rest) = (false, true);
        let mut go = |now: &mut f64, to: f64, up: f64, down: f64, tall: f64| {
            let next = *now + (to - *now) * (1.0 - (-step * if to > *now { up } else { down }).exp()); // up fast, down slowly
            moved |= ((next - *now) * tall).abs() > 0.05;
            rest &= (to - next).abs() < 0.01;
            *now = next;
        };
        let s = self.canvas.scale;
        for (i, b) in self.bars.iter_mut().enumerate() { go(b, levels.map_or(0.0, |l| l[i] as f64), 28.0, 9.0, 13.0 * s); }
        for (i, b) in self.fine.iter_mut().enumerate() { go(b, levels.map_or(0.0, |l| l[5 + i] as f64), 30.0, 8.0, if self.open { 20.0 * s } else { 0.0 }); }
        (moved, levels.is_some() || !rest)
    }

    fn beat(&mut self, step: f64) -> Result<bool> {
        let (moved, more) = self.step_bars(step);
        let mut all = None;
        if self.open && self.page.has_bars() && !self.asks() {
            // the cover breathes with the low notes
            let low = ((self.bars[0] * 0.7 + self.bars[1] * 0.3 - 0.35) / 0.65).clamp(0.0, 1.0);
            let pulse = if self.page.song.playing && self.page.set.on(Item::Pulse) { 1.0 + 0.045 * low } else { 1.0 };
            let skin = self.page.skin();
            let nod = if skin == skin::Skin::Sticker && self.page.song.playing && !self.still { 4.5 * ((self.bars[0] * 0.7 + self.bars[1] * 0.3 - 0.3) / 0.7).clamp(0.0, 1.0) } else { 0.0 };
            if (pulse - self.page.pulse).abs() * page::COVER.w * self.canvas.scale > 0.25 || pulse == 1.0 && self.page.pulse != 1.0 || (nod - self.page.nod).abs() > 0.3 || nod == 0.0 && self.page.nod != 0.0 {
                (self.page.pulse, self.page.nod) = (pulse, nod);
                all = Some(self.canvas.page_part(&self.page, page::cover_part(skin))?);
            }
        }
        if moved { if let Some(r) = self.canvas.beat(&self.look()) { all = Some(all.map_or(r, |a| join(a, r))); } }
        if all.is_some() { self.canvas.show(self.window, self.at(), all)?; }
        Ok(more)
    }

    /// What is on show of what counts.
    fn counts(&self) -> String {
        if self.asks() { self.asked() } else if self.page.is_line() { ghost::line_shown(&self.canvas, &self.page) } else if !self.open { match self.page.shut { Shut::On(Mode::Timer) => timers::pill_shown(&self.page), Shut::On(Mode::Agent) | Shut::Done => asks::line_shown(&self.page), Shut::Nothing if self.page.set.on(Item::Idle) => self.page.idle.clone(), _ => String::new() } } else if self.page.tab == Tab::Agents { asks::counted(&self.page) } else if self.page.tab == Tab::Timer { timers::shown(&self.page) } else if self.page.tab == Tab::Notes { now_here() } else { String::new() }
    }

    /// Something ended: tells it. True when there is something new to show.
    fn check_ends(&mut self) -> Result<bool> {
        let rang = self.page.clocks.notice.as_ref().is_some_and(|n| n.rings);
        if !self.page.clocks.tick(when::utc(), when::local(), &when::say) { return Ok(false); }
        self.keep();
        self.page.todos.make_way();
        self.interrupt();
        self.tell(rang)?;
        Ok(true)
    }

    /// A notice takes the island over: whatever you were doing there stops.
    fn interrupt(&mut self) {
        self.type_here(None);
        self.point(None);
        (self.opens, self.page.press, self.held, self.page.drag, self.page.level, self.page.edit, self.steps) = (None, None, None, None, None, None, None);
    }

    /// A reminder came up, or its time on the screen is over.
    fn check_todos(&mut self) -> Result<bool> {
        let passed = std::mem::replace(&mut self.ticked, Instant::now()).elapsed().as_secs_f64().min(3.0); // the PC may have slept
        if self.page.todos.list.is_empty() && self.page.todos.notice.is_none() { return Ok(false); }
        let reads = self.inside || self.aside.is_none() && away::since_input() > 60.0;
        let (busy, ringing, looks) = (self.typing().is_some(), self.page.clocks.notice.is_some(), self.sees(Tab::Notes));
        let news = self.page.todos.tick(when::local() as i64, passed, reads, busy, ringing, looks, self.page.set.get(Item::Later));
        if news == News::None { return Ok(false); }
        self.keep_todos();
        match news {
            News::Tell { chime } => {
                self.interrupt();
                if chime && self.page.set.on(Item::Chime) && !self.silent { alarm::chime(); }
                self.tell(false)?;
            }
            News::Left => self.aim(),
            _ => if self.sees(Tab::Notes) && !self.moving() { self.redraw(&[notes::SIDE])? } ,
        }
        Ok(matches!(news, News::Tell { .. } | News::Left))
    }

    /// The arrow that is held down goes on.
    fn step_on(&mut self, now: Instant) -> Result<()> {
        if let Some((s, _)) = self.steps.filter(|s| now >= s.1) {
            self.steps = Some((s, now + STEPS));
            if self.held == Some(s) && self.page.over == Some(s) { self.act(s); if !self.moving() { self.redraw(&[notes::SIDE])?; } }
        }
        Ok(())
    }

    fn tell(&mut self, rang: bool) -> Result<()> {
        let Some(n) = self.page.notice().cloned() else { return Ok(()) };
        if n.rings && !rang && !self.silent { alarm::ring(); }
        (self.page.told, self.page.brief) = (Some(n), None);
        self.give_way(false)?;
        self.aim();
        Ok(())
    }

    /// Everything that depends on the time. Returns when to look again.
    fn clock(&mut self) -> Result<Duration> {
        let mut wait = Duration::from_secs(2);
        if self.check_ends()? || self.check_todos()? { self.whole()?; return Ok(Duration::ZERO); }
        let (news, soon) = self.tend()?;
        if news { self.whole()?; return Ok(Duration::ZERO); }
        wait = wait.min(soon);
        wait = wait.min(self.tend_things()?).min(self.tend_search());
        let (news, soon) = self.tend_busy()?;
        if news { self.whole()?; return Ok(Duration::ZERO); }
        wait = wait.min(soon);
        // one that is due but has to wait is looked at once a second
        let (news, soon) = self.tend_senses()?;
        if news { self.whole()?; return Ok(Duration::ZERO); }
        wait = wait.min(soon);
        wait = wait.min(self.tend_song()?);
        if let Some(s) = self.page.todos.next(when::local() as i64) { wait = wait.min(if s > 0 { Duration::from_secs_f64((s as f64 + 0.004 - when::local().fract()).clamp(0.004, 2.0)) } else { Duration::from_secs(1) }); }
        if self.page.todos.notice.is_some() { wait = wait.min(Duration::from_millis(500)); }
        if let Some(t) = self.unsaved { if t.elapsed() >= SAVES { self.save_note(); } else { wait = wait.min(SAVES - t.elapsed()); } }
        if self.gone { return Ok(self.page.clocks.next_end(when::utc(), when::local()).map_or(wait, |s| wait.min(Duration::from_secs_f64((s + 0.004).clamp(0.0, 2.0))))); }
        if self.page.set.get(Item::Idle) == 1 { self.page.idle = now_here(); }
        let counted = self.counts();
        if counted != self.counted {
            self.counted = counted;
            if self.asks() || self.page.is_line() { self.whole()?; } else if self.sees(Tab::Agents) { self.redraw(&[asks::LIST])?; } else if self.sees(Tab::Notes) { self.reread(); self.redraw(&[notes::SIDE])?; } else if self.open { self.redraw(&[timers::BODY])?; } else { let r = self.canvas.clock_again(&self.page)?; self.canvas.show(self.window, self.at(), Some(r))?; }
        }
        let (now, here) = (when::utc(), when::local());
        let soon = |s: f64| Duration::from_secs_f64((s + 0.004).clamp(0.0, 2.0));
        if !self.counted.is_empty() && (self.sees(Tab::Agents) || matches!(self.page.shut, Shut::On(Mode::Agent)) && !self.open) { wait = wait.min(soon(1.0 - now.fract())); }
        if !self.counted.is_empty() { if let Some(s) = self.page.clocks.next_change(now) { wait = wait.min(soon(s)); } }
        if let Some(s) = self.page.clocks.next_end(now, here) { wait = wait.min(soon(s)); }

        if let Some(t) = self.flashed {
            let seen = (1.0 - (t.elapsed().as_secs_f64() - 1.3) / 0.3).clamp(0.0, 1.0);
            if let Some((_, old)) = &mut self.page.flash { if *old != seen { *old = seen; let part = self.page.flash_part(); if !self.asks() && self.open { self.redraw(&[part])?; } } }
            if seen == 0.0 { (self.flashed, self.page.flash) = (None, None); if self.sees(Tab::Widgets) || self.sees(Tab::Home) { let part = self.page.flash_part(); self.redraw(&[part])?; } }
            wait = wait.min(if seen < 1.0 { BEAT } else { Duration::from_millis(1300).saturating_sub(t.elapsed()) + Duration::from_millis(8) });
        }
        if let Some((_, t)) = self.page.tray.again {
            if t.elapsed() >= SAYS { self.raise(); self.again(Tab::Tray, tray::COPIED)?; } else { wait = wait.min(SAYS - t.elapsed()); }
        }
        if let Some(s) = self.typing() {
            if self.blinked.elapsed() >= BLINK { self.blinked = Instant::now(); self.field(s).lit ^= true; self.redraw(&[match s { Spot::Note => notes::NOTE, Spot::Todo => notes::FIELD, Spot::Search => tray::FIELD, Spot::Link => controls::field(&self.page), Spot::Blank(_) | Spot::Key(_) => options::RIGHT, Spot::Words2 => translate::INPUT, Spot::Find => finder::BOX, Spot::Own => asks::own_part(&self.page.agents), _ => timers::FIELD }])?; }
            wait = wait.min(BLINK.saturating_sub(self.blinked.elapsed()));
        }
        if !self.open || self.asks() || self.page.tab != Tab::Home { return Ok(wait); }
        self.progress()?;
        let when = when::now();
        let coming = self.next_line(18);
        if when != self.page.when || coming != self.page.coming { (self.page.when, self.page.coming) = (when, coming); self.redraw(&[page::SIDE])?; }
        Ok(wait.min(if self.page.song.playing { Duration::from_millis(200) } else { Duration::from_secs(1) }))
    }
}

impl Island {
    /// What you want to see on the island when nothing goes on.
    fn idle_says(&mut self) -> String {
        match self.page.set.get(Item::Idle) {
            1 => now_here(),
            2 => self.power().level.map_or(String::new(), |l| format!("{}%", (l * 100.0).round())),
            3 => self.next_line(12).map_or(String::new(), |n| n.0),
            4 => self.next_prayer().unwrap_or_default(),
            _ => String::new(),
        }
    }
}

fn now_here() -> String { when::say((when::local() / 60.0) as i64, true) }

/// The old file stays whole until the new one is.
fn store(folder: &std::path::Path, name: &str, text: String) {
    let (file, new) = (folder.join(name), folder.join(name).with_extension("new"));
    let _ = std::fs::create_dir_all(folder);
    if std::fs::write(&new, text).is_ok() { let _ = std::fs::rename(&new, file); }
}

/// How far a switch has slid: a little too far, then back.
fn slid(k: f64) -> f64 { let u = 1.0 - k; 1.0 - (u * u * u - u * 0.35 * (u * std::f64::consts::PI).sin()) }

/// Asks Windows to take back the memory that drawing the open page has left unused.
fn give_back() {
    use windows::Win32::System::Memory::*;
    let info = [1u32, 0]; // HEAP_OPTIMIZE_RESOURCES_INFORMATION: its version, no flags
    unsafe { let _ = HeapSetInformation(None, HEAP_INFORMATION_CLASS(3), Some(info.as_ptr() as _), size_of_val(&info)); }
}

extern "system" fn events(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        // the screen or its scale changed: handled in the loop, which owns the island
        ghost::BAR => unsafe { if w.0 == 1 { let _ = PostMessageW(None, ghost::BAR, WPARAM(0), LPARAM(0)); } },
        WM_DISPLAYCHANGE | WM_DPICHANGED => unsafe { let _ = PostMessageW(None, WM_DISPLAYCHANGE, WPARAM(0), LPARAM(0)); },
        // you sign out or shut down: this may be the last that runs
        WM_ENDSESSION if w.0 != 0 => if let Some(q) = quiet::LEAVING.get() { q.apply(false); },
        // another desktop picture, or transparency effects on or off
        WM_SETTINGCHANGE => unsafe { let _ = PostMessageW(None, WM_SETTINGCHANGE, WPARAM(0), LPARAM(0)); },
        // the charger, or the battery's level
        WM_POWERBROADCAST if w.0 == PBT_APMPOWERSTATUSCHANGE as usize || w.0 == PBT_APMRESUMEAUTOMATIC as usize => unsafe { let _ = PostMessageW(None, senses::POWER, WPARAM(0), LPARAM(0)); return LRESULT(1); },
        WM_ACTIVATE if w.0 & 0xFFFF == WA_INACTIVE as usize => unsafe { let _ = PostMessageW(Some(window), LEFT_IT, WPARAM(0), LPARAM(0)); },
        WM_SETCURSOR if l.0 & 0xFFFF == HTCLIENT as isize && POINTER.load(Relaxed) > 0 => unsafe { if let Ok(c) = LoadCursorW(None, if POINTER.load(Relaxed) == 2 { IDC_IBEAM } else { IDC_HAND }) { SetCursor(Some(c)); return LRESULT(1); } },
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    LRESULT(0)
}

fn main() -> Result<()> {
    let env = |n: &str| std::env::var(n).ok();
    let aside: Option<f64> = env("SKERRY_LEFT").and_then(|v| v.parse().ok());
    if std::env::args().nth(1).as_deref() == Some("--disconnect-all") {
        let pretend = aside.is_some().then(|| env("SKERRY_DATA").map(PathBuf::from));
        let kept = if let Some(d) = &pretend { d.clone() } else { env("LOCALAPPDATA").map(|d| signals::folder(d.into())) };
        quiet::Quiet { pretend: pretend.clone(), kept }.apply(false); // pop-ups come back with nobody else here to show them
        std::process::exit(!signals::disconnect(pretend.flatten()) as i32);
    }
    let signal = signals::base(aside.is_some());
    if let Some(b) = &signal { if !signals::alone(b)? { return Ok(()); } }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(None)?;
        let me = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(events), hInstance: me.into(), lpszClassName: w!("SkerryIsland"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&class);
        let mut style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if aside.is_some() { style |= WS_EX_TRANSPARENT; }
        let window = CreateWindowExW(style, class.lpszClassName, w!("Skerry"), WS_POPUP, 0, 0, 10, 10, None, None, Some(me.into()), None)?;

        let tab = env("SKERRY_TAB");
        let thread = windows::Win32::System::Threading::GetCurrentThreadId();
        // a test copy keeps nothing unless it is given a place
        let kept_in = env("SKERRY_DATA").or_else(|| if aside.is_some() { None } else { env("LOCALAPPDATA").map(|d| signals::folder(d.into()).to_string_lossy().into_owned()) }).map(PathBuf::from);
        let mut island = Island {
            window, canvas: Canvas::new(GetDpiForWindow(window) as f64 / 96.0, Room::CLOSED, false, None)?, aside, stays_open: env("SKERRY_OPEN").is_some(), open: false,
            width: Spring::new(184.0, 0.05), height: Spring::new(30.0, 0.05), round: Spring::new(14.0, 0.05), ear: Spring::new(7.0, 0.05),
            pill: Fader::new(false), clock: Fader::new(false), idle: Fader::new(false), shown: Fader::new(false), note: Fader::new(false), bell: Fader::new(false), level: Fader::new(false), agent: Fader::new(false), work: Fader::new(false), on_bell: false, press: Spring::new(1.0, 0.001), under: None, pressed_part: page::BUTTONS, held: None, inside: false, points: false, opens: None, closes: None,
            page: Page { tab: match tab.as_deref() { Some("timer") => Tab::Timer, Some("notes") => Tab::Notes, Some("sound") => Tab::Sound, Some("tray") => Tab::Tray, Some("controls") => Tab::Controls, Some("widgets") => Tab::Widgets, Some("messages") => Tab::Messages, Some("agents") => Tab::Agents, Some("translate") => Tab::Translate, _ => Tab::Home }, ..Default::default() },
            // a test copy never touches what really starts with Windows
            startup: env("SKERRY_RUN").or_else(|| aside.is_none().then(|| startup::WINDOWS.into())).and_then(|r| Startup::new(&r)),
            still: false, before: Tab::Home, flipped: None, grip: 0.0, gone: false, veiled: None,
            turned: None, flashed: None, blinked: Instant::now(), counted: String::new(), silent: aside.is_some(),
            jobs: Jobs::new(aside.is_some().then(|| kept_in.clone()), move || { let _ = PostThreadMessageW(thread, FOUND, WPARAM(0), LPARAM(0)); }), kept_in,
            live: Live::new(aside.is_some().then(|| env("SKERRY_DATA").map(PathBuf::from))), switches: None, looks: None, own_copy: 0, left: None, choosing: false, down: (0.0, 0.0), clicked: None,
            art: None, row: Default::default(), bars: [0.0; 4], fine: [0.0; FINE], last_played: None, sound: None, pretend_sound: env("SKERRY_SOUND").is_some(), media: None, volume: None, ticked: Instant::now(), unsaved: None, steps: None, front: None, swapped: None,
            senses: senses::Senses::new(aside.is_some().then(|| env("SKERRY_DATA").map(PathBuf::from))),
            singer: Default::default(), hold: Default::default(), hang: [Spring::new(0.0, 0.002), Spring::new(0.0, 0.04), Spring::new(60.0, 0.05)], wardrobe: Default::default(), glass: Default::default(), ink: Default::default(), life: Default::default(), ghost: ghost::Ghost::new(env("SKERRY_BELOW").is_some()), screen: None, top: Spring::new(0.0, 0.05), line: Fader::new(false), things: Default::default(), busy: Busy::new(aside.is_some().then(|| env("SKERRY_DATA").map(PathBuf::from).unwrap_or_default().join("home")), env("SKERRY_PORT").and_then(|p| p.parse().ok()).or(aside.is_none().then_some(agents::PORT))),
        };
        moved::first(moved::place(island.aside.is_some()).as_ref(), island.kept_in.as_ref());
        moved::only_here(moved::place(island.aside.is_some()).as_ref(), island.kept_in.as_ref());
        moved::pictures(moved::place(island.aside.is_some()).as_ref(), island.kept_in.as_ref());
        let only = env("SKERRY_PLAYER");
        let log = only.is_some();
        let shot = env("SKERRY_SHOT");
        if let Some(kept) = island.kept_in.as_ref().and_then(|d| std::fs::read_to_string(d.join("settings.txt")).ok()) { island.page.set = Settings::load(&kept); }
        if let Some(s) = &island.startup { let on = s.on(); island.page.set.set(Item::Startup, on as i64); }
        if island.page.set.on(Item::Capture) { island.screened(); }
        island.rest();
        island.dress();
        if let Some(cover) = env("SKERRY_SONG") {
            island.set_song(Song {
                there: true, playing: env("SKERRY_PAUSED").is_none(), others: env("SKERRY_PLAYERS").is_some(), title: env("SKERRY_TITLE").unwrap_or("Night Ferry".into()), artist: "Skerry".into(), album: String::new(), position: 0.0, at: Some(Instant::now()), length: 900.0,
                cover: std::fs::read(cover).ok().map(Arc::new),
            });
        } else {
            island.media = Some(Media::start(only, move || { let _ = PostThreadMessageW(thread, SONG, WPARAM(0), LPARAM(0)); }));
        }
        let kept = |i: &Island, name: &str| i.kept_in.as_ref().and_then(|d| std::fs::read_to_string(d.join(name)).ok());
        if let Some(t) = kept(&island, "todos.txt") { island.page.todos = todos::Todos::load(&t); }
        if let Some(t) = kept(&island, "shelf.txt") { island.page.tray.add(t.lines().filter(|l| !l.is_empty()).map(String::from).collect()); island.jobs.check(island.page.tray.files.clone()); }
        if let Some(t) = kept(&island, "shortcuts.txt") { island.page.controls.load(&t); }
        if let Some(t) = kept(&island, "tiles.txt") { island.page.controls.load_tiles(&t); }
        let _ = quiet::LEAVING.set(quiet::Quiet { pretend: aside.is_some().then(|| island.kept_in.clone()), kept: island.kept_in.clone() });
        island.load_live();
        island.load_busy();
        island.load_keys();
        island.load_search();
        island.sense();
        if aside.is_none() { let _ = AddClipboardFormatListener(window); files::welcome(window, DRAGGED); }
        if let Some(t) = kept(&island, "notes.txt") { island.page.note.fill(&t); }
        if let Some(kept) = island.kept_in.as_ref().and_then(|d| std::fs::read_to_string(d.join("clocks.txt")).ok()) {
            island.page.clocks = Clocks::load(&kept, when::local(), &when::say);
            island.tell(false)?; // an alarm that was missed
        }
        island.find_screen();
        island.canvas = island.new_canvas(island.scale_now(), island.room())?;
        island.dress();
        island.aim();
        island.top.value = island.top.target;
        if island.page.set.on(Item::Reserve) { island.reserve(); }
        if !island.asks() { for s in [&mut island.width, &mut island.height, &mut island.round] { s.value = s.target; } }
        island.whole()?;
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        if let Some(b) = &signal { signals::listen(b, thread); }
        if island.stays_open { island.set_open(true)?; if tab.as_deref() == Some("settings") { island.show_tab(Tab::Settings); } }
        let full = env("SKERRY_FULL").map(PathBuf::from);

        let (mut last, mut drawn, mut checked, mut looked) = (Instant::now(), Instant::now(), Instant::now(), Instant::now());
        let (mut beating, mut moved, mut m) = (true, false, MSG::default());
        loop {
            let mut typed = false;
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                match m.message {
                    WM_QUIT => { island.save_note(); island.hush(false); island.leave_bar(); return Ok(()); }
                    SONG if m.hwnd.is_invalid() => if let Some(media) = &island.media {
                        let song = media.song.lock().unwrap().clone();
                        if log { use std::io::Write; let _ = writeln!(std::io::stdout(), "there {} playing {} title {} letters, cover {} bytes, {:.1} of {:.1} s", song.there, song.playing, song.title.chars().count(), song.cover.as_ref().map_or(0, |c| c.len()), song.now(), song.length); }
                        if island.set_song(song) && !island.moving() { island.whole()?; }
                        beating = true;
                    },
                    signals::ASKED if m.hwnd.is_invalid() => if m.wParam.0 == 1 { PostQuitMessage(0); } else if !island.open { island.open_by_key()?; },
                    MIX if m.hwnd.is_invalid() => island.take_mix()?,
                    STATES if m.hwnd.is_invalid() => island.take_states()?,
                    FOUND if m.hwnd.is_invalid() => island.take_found()?,
                    live::FEED if m.hwnd.is_invalid() => island.take_feed()?,
                    live::NET if m.hwnd.is_invalid() => island.take_net()?,
                    live::SIGHT if m.hwnd.is_invalid() => island.take_sight()?,
                    live::USED if m.hwnd.is_invalid() => island.take_used()?,
                    busy::HEARD if m.hwnd.is_invalid() => island.take_heard()?,
                    busy::SAID if m.hwnd.is_invalid() => island.take_said()?,
                    wardrobe::CLOTH if m.hwnd.is_invalid() => if island.wardrobe.take() | island.glass_found() && !island.moving() { island.whole()?; },
                    senses::SENSED if m.hwnd.is_invalid() => island.take_sensed()?,
                    senses::POWER if m.hwnd.is_invalid() => island.feel_power()?,
                    DRAGGED => for d in files::dragged() { island.drag(d)?; },
                    WM_CLIPBOARDUPDATE => island.looks = Some((Instant::now() + COPIES, 0)),
                    // for tests: 0 something hangs over it, 1 it left, 2 it is dropped, 3 it was copied, 4 the volume changed
                    PRETEND if aside.is_some() => {
                        let t = kept(&island, "drag.txt").unwrap_or_default();
                        let (kind, rest) = t.split_once('\t').unwrap_or_default();
                        let lines = || rest.lines().map(String::from).collect::<Vec<_>>();
                        match m.wParam.0 {
                            0 => island.drag(Drag::Over)?,
                            1 => island.drag(Drag::Left)?,
                            4 => island.heard(busy::pretend_level(kind, rest))?,
                            2 => island.drag(Drag::Dropped(if kind == "files" { Brought::Files(lines()) } else { Brought::Words(rest.into()) }))?,
                            _ => island.copied(match kind { "files" => Copied::Files(lines()), "raw" => Copied::Raw(std::fs::read(rest).unwrap_or_default()), _ => Copied::Words(rest.into()) })?,
                        }
                    }
                    SHOT => if let Some(file) = &shot { let _ = std::fs::write(file, island.canvas.picture_bytes()); island.shot_beside(file); },
                    WM_SETTINGCHANGE if m.hwnd.is_invalid() => island.glass.changed(),
                    WM_DISPLAYCHANGE if m.hwnd.is_invalid() => {
                        island.glass.changed();
                        island.find_screen();
                        let scale = island.scale_now();
                        if scale != island.canvas.scale {
                            island.canvas = island.new_canvas(scale, island.room())?;
                            island.dress();
                            island.aim();
                        }
                        island.whole()?;
                    }
                    ghost::BAR if m.hwnd.is_invalid() => island.reserve(),
                    WM_HOTKEY => island.hot(m.wParam.0 as i32)?,
                    // with Alt: only a box that waits for keys wants to know
                    WM_SYSKEYDOWN if m.hwnd == window && matches!(island.typing(), Some(Spot::Key(_))) => typed |= island.key(m.message, m.wParam)?,
                    WM_KEYDOWN | WM_CHAR if m.hwnd == window => {
                        if m.message == WM_KEYDOWN { let _ = TranslateMessage(&m); }
                        typed |= island.key(m.message, m.wParam)?; // drawn once for all that came together
                    }
                    // you went to another window: what was typed stays, the keyboard goes with you
                    LEFT_IT => if island.typing().is_some() {
                        island.type_here(None);
                        if !island.inside && !island.choosing { island.closes = Some(Instant::now()); }
                        island.whole()?;
                    },
                    WM_MOUSEWHEEL if m.hwnd == window => island.wheel(m.wParam, m.lParam)?,
                    WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_MOUSELEAVE if m.hwnd == window => { if island.mouse(m.message, m.lParam)? { island.whole()?; } beating = true; }
                    _ => { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
                }
            }
            if typed && !island.moving() { island.whole()?; }
            let now = Instant::now();
            if island.opens.is_some_and(|t| now >= t) { island.set_open(true)?; }
            // held by the ink: it asks again a moment later
            if island.closes.is_some_and(|t| now >= t) && island.ink.holds() { island.closes = Some(now + Duration::from_millis(100)); }
            if island.closes.is_some_and(|t| now >= t) && !island.stays_open && !island.things.stays && island.typing().is_none() && !island.choosing { island.set_open(false)?; }
            island.step_on(now)?;
            island.hold_picks();
            island.look_at_clipboard()?;
            if island.left.take_if(|t| now >= *t).is_some() && !island.inside && !island.stays_open { island.set_open(false)?; }

            let dt = last.elapsed().as_secs_f64().min(0.05);
            last = now;
            let hangs = island.hang.iter_mut().fold(false, |m, s| s.step(dt) | m);
            let steps = hangs | island.width.step(dt) | island.height.step(dt) | island.round.step(dt) | island.ear.step(dt) | island.top.step(dt);
            if let Some(t) = island.turned { let k = (t.elapsed().as_secs_f64() / 0.22).min(1.0); island.page.come = 1.0 - (1.0 - k).powi(3); if k >= 1.0 { island.turned = None; } }
            island.veil();
            let grows = steps | island.moving();
            let mut pressing = false;
            if let Some((_, size)) = &mut island.page.press {
                pressing = island.press.step(dt) || *size != island.press.value;
                *size = island.press.value;
                if !pressing && island.held.is_none() { island.page.press = None; }
            }
            if let Some(t) = island.flipped {
                let k = t.elapsed().as_secs_f64() / SLIDE;
                if let Some(f) = &mut island.page.flip { f.1 = slid(k.min(1.0)); }
                if k >= 1.0 { (island.flipped, island.page.flip) = (None, None); }
                if !grows && !moved && island.page.tab == Tab::Settings && island.open && !island.asks() { island.redraw(&[options::RIGHT])?; pressing = true; }
            }
            let glides = island.page.board.step() && island.sees(Tab::Widgets);
            if !grows && !moved && island.slide_line()? { pressing = true; }
            if glides && !grows && !moved { let part = island.page.board.part(); island.redraw(&[part])?; pressing = true; }
            if grows || moved {
                // something quick: every refresh of the screen. Once more after the last step, so that it rests sharp.
                moved = grows;
                beating = island.step_bars(dt).1 || island.sound.is_some();
                if !grows && island.room() != island.canvas.room { island.canvas = island.new_canvas(island.canvas.scale, island.room())?; give_back(); }
                island.live()?;
                island.tend_glass()?;
                island.whole()?;
                drawn = now;
                let _ = DwmFlush();
                continue;
            }
            if pressing && island.pressed_part.w > 0.0 { let part = island.pressed_part; island.redraw(&[part])?; }
            if beating && drawn.elapsed() >= BEAT - Duration::from_millis(4) {
                beating = island.beat(drawn.elapsed().as_secs_f64().min(0.05))?;
                drawn = now;
            }
            let lives = [island.live()?, island.tend_glass()?].into_iter().flatten().min();
            if pressing { let _ = DwmFlush(); continue; }

            let ghost = island.tend_ghost()?;
            if island.moving() { last = Instant::now(); moved = true; continue; }
            let mut wait = island.clock()?.min(ghost);
            if wait.is_zero() { last = Instant::now(); moved = true; continue; }
            // every two seconds: still on top, and has a paused song been there long enough?
            if checked.elapsed().as_secs() >= 2 {
                checked = now;
                let over = island.ink.raise();
                let _ = SetWindowPos(window, Some(over.unwrap_or(HWND_TOPMOST)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                island.aim();
                if island.moving() { last = Instant::now(); continue; }
            }
            // twice as often: does an app fill the screen?
            if aside.is_none() || full.is_some() {
                if looked.elapsed().as_millis() >= 950 {
                    looked = now;
                    let there = island.page.set.on(Item::Fullscreen) && full.as_ref().map_or_else(|| away::full(window), |f| f.exists());
                    island.give_way(there)?;
                    if island.moving() { last = Instant::now(); continue; }
                }
                wait = wait.min(Duration::from_secs(1));
            }
            if let Some(t) = lives { wait = wait.min(t); }
            if beating { wait = wait.min(BEAT); }
            for t in [island.opens, island.closes, island.steps.map(|s| s.1), island.looks.map(|l| l.0), island.left].into_iter().flatten() { wait = wait.min(t.saturating_duration_since(now)); }
            MsgWaitForMultipleObjects(None, false, wait.as_millis() as u32, QS_ALLINPUT);
            if !beating && lives.is_none() { last = Instant::now(); }
        }
    }
}
