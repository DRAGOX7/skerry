//! What the tray and the tiles do beyond Windows' own switches: converting, sharing, your phone, text and colours from the screen,
//! the next speaker. And choosing what sits beside your music.

use crate::beside::{self, Edit, Grab};
use crate::clips::{self, name};
use crate::colour::Rgb;
use crate::controls::{self, Does, TILES};
use crate::files::{Found, Shared};
use crate::link::{Link, Wall};
use crate::messages::{Brief, Reason, Word};
use crate::page::{Spot, Tab, GREY};
use crate::phone::{self, Phone};
use crate::settings::Item;
use crate::timers::{BLUE, GREEN, ORANGE};
use crate::tray::{self, Turning};
use crate::{convert, page, picker, pulse, qr, seal, share, Island};
use crate::clocks::Kind;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;

/// When to ask about the firewall: Windows asks, and you answer, while the code is already up. Then every so often, not for ever.
const FIRST: Duration = Duration::from_millis(1500);
const AGAIN: Duration = Duration::from_secs(4);
const TIMES: u8 = 40;
/// The island folds away first, or it would be in the picture.
const FOLDS: Duration = Duration::from_millis(450);

#[derive(Default)]
pub struct Things {
    phone: Option<Phone>,
    /// One file from its own menu, instead of the whole shelf.
    only: Option<String>,
    got: Vec<String>,
    wall: Option<(Instant, u8)>,
    /// You choose something on the screen.
    picking: bool,
    stop: Arc<AtomicBool>,
    turn: u64,
    /// It was opened for something you do elsewhere, such as reaching for your phone: it stays until you have been on it.
    pub stays: bool,
}

pub fn plain(sign: &'static str, ink: Option<Rgb>, title: impl Into<String>, detail: &str) -> Word { Word { sign, ink, title: title.into(), detail: detail.into(), acts: vec![], wide: 400.0, why: Reason::Plain } }

impl Island {
    /// Something short on the closed island. Nothing while it is open.
    pub fn say(&mut self, w: Word, secs: f64) -> Result<()> {
        if self.open || self.page.notice().is_some() || self.page.roll.on || self.page.agents.first().is_some() { return Ok(()); }
        self.need_fonts();
        self.brief(Brief::Word(w), secs)
    }

    // -------------------------------------------------------- the tray

    /// Returns whether this was something of these.
    pub fn act_more(&mut self, spot: Spot) -> Result<bool> {
        let shown = self.page.tray.shown.clone();
        match spot {
            Spot::Hit(i) => self.open_hit(i)?,
            Spot::Share => if let Some(f) = shown { self.jobs.share(vec![f]); },
            Spot::ToPhone => if let Some(f) = shown { self.close_file(); self.open_phone(Some(f))?; },
            Spot::Phone => self.open_phone(None)?,
            Spot::PhoneEnd => self.close_phone(),
            Spot::PhoneNew => self.start_phone(),
            Spot::PhoneWall => self.jobs.open("control.exe", Some("/name Microsoft.WindowsFirewall /page pageConfigureApps".into()), Duration::ZERO),
            Spot::Target(i) => if let (Some(f), None) = (shown, self.page.tray.turning.as_ref().filter(|t| t.runs)) {
                if let Some(to) = convert::targets(&f).get(i) {
                    self.things.turn += 1;
                    self.things.stop = Arc::default();
                    self.page.tray.turning = Some(Turning { path: f.clone(), runs: true, part: None, made: None });
                    self.jobs.convert(f, to, self.things.turn, self.things.stop.clone());
                }
            },
            Spot::SideEdit => if self.sees(Tab::Home) { self.page.side = Some(Edit { pick: beside::now(&self.page), grab: None }); },
            Spot::SidePick(i) => self.pick_side(i),
            Spot::SideDone | Spot::SideCancel => self.end_side(spot == Spot::SideDone),
            Spot::SideOpen => match beside::leads(&self.page) { Ok(t) => self.show_tab(t), Err(s) => self.go_to(s) },
            Spot::WordShelf => if let Some(crate::messages::Shown { what: Brief::Word(Word { why: Reason::Place(p), .. }), .. }) = self.page.brief.take() { self.page.tray.add(vec![p]); self.keep_shelf(); },
            Spot::WordInto | Spot::WordFolder => if let Some(crate::messages::Shown { what: Brief::Word(w), .. }) = self.page.brief.take() {
                match w.why { Reason::Found(t) => self.translate_text(&t)?, Reason::Place(p) => self.jobs.open("explorer.exe", Some(format!("/select,\"{p}\"")), Duration::ZERO), _ => {} }
            },
            Spot::ShowsTile(i) => {
                let t = &mut self.page.controls.tiles;
                if let Some(at) = t.iter().position(|x| *x == i) { t.remove(at); if std::mem::take(&mut self.page.forms.full) { self.page.scroll = (self.page.scroll - 22.4).max(0.0); } } else if t.len() < controls::MOST { t.push(i); } else { if !self.page.forms.full { self.page.scroll += 22.4; } self.page.forms.full = true; }
                self.keep_tiles();
            }
            _ => return Ok(false),
        }
        self.aim();
        Ok(true)
    }

    pub fn keep_tiles(&self) { if let Some(d) = &self.kept_in { crate::store(d, "tiles.txt", self.page.controls.save_tiles()); } }

    /// Back to the shelf. What is being converted for that file stops.
    pub fn close_file(&mut self) { self.things.stop.store(true, Relaxed); (self.page.tray.shown, self.page.tray.turning) = (None, None); }

    pub fn take_more(&mut self, f: Found) -> Result<()> {
        match f {
            Found::Part(turn, part) => if turn == self.things.turn { if let Some(t) = &mut self.page.tray.turning { if t.runs { t.part = Some(part); } } self.again(Tab::Tray, tray::SHELF)?; },
            Found::Made(turn, r) => {
                if let Ok(p) = &r { self.page.tray.add(vec![p.clone()]); self.keep_shelf(); }
                if turn == self.things.turn { if let Some(t) = &mut self.page.tray.turning { (t.runs, t.made) = (false, Some(r)); } }
                self.again(Tab::Tray, tray::SHELF)?;
            }
            Found::Share(s) => {
                let fine = match s { Shared::Pretend => true, Shared::Items(title, all) => share::show(self.window, &title, all).is_ok(), Shared::Nothing => false };
                if !fine {
                    if self.open { self.flash("Windows couldn't open Share".into()); if !self.moving() { self.redraw(&[self.page.flash_part()])?; } } else { self.say(plain("\u{E72D}", Some(ORANGE), "Windows couldn't open Share", ""), 4.0)?; }
                }
            }
            Found::Wall(open) => {
                let Some((_, n)) = self.things.wall else { return Ok(()) };
                if self.things.phone.is_none() || self.page.link.phone.is_some() { self.things.wall = None; return Ok(()); }
                self.page.link.wall = match open { Some(true) => Wall::Open, Some(false) => Wall::Shut, None => Wall::Asks };
                self.things.wall = (open != Some(true) && n < TIMES).then(|| (Instant::now() + AGAIN, n + 1));
                self.again(Tab::Tray, tray::SHELF_ALL)?;
            }
            Found::Text(t) => { self.things.picking = false; self.found_text(t)?; }
            Found::Colour(c) => {
                self.things.picking = false;
                if let Some(c) = c {
                    let hex = picker::hex(c);
                    if self.copy_words(&hex) { self.say(plain("\u{EA3B}", Some(c.map(|v| v as f64 / 255.0)), hex, "Copied"), 4.0)?; }
                }
            }
            Found::Heard(Some((name, went))) => {
                let (sign, ink, says) = match went { None => ("\u{E7F5}", GREY, "The only one"), Some(true) => ("\u{E7F6}", self.page.tone().unwrap_or(BLUE), ""), Some(false) => ("\u{E7F6}", ORANGE, "Couldn't switch") };
                if self.open { self.flash(if says.is_empty() { name } else { format!("{name}: {says}") }); if !self.moving() { self.redraw(&[self.page.flash_part()])?; } } else { self.say(plain(sign, Some(ink), name, says), 2.5)?; }
            }
            _ => {}
        }
        Ok(())
    }

    /// Puts words on the clipboard.
    fn copy_words(&mut self, s: &str) -> bool {
        if self.jobs.pretends() { self.jobs.log(&format!("copy {s}")); return true; }
        let ok = clips::write(self.window, &s.encode_utf16().collect::<Vec<_>>());
        if ok { self.own_copy = unsafe { GetClipboardSequenceNumber() }; self.looks = None; let turn = self.page.tray.clips.turn(); self.page.tray.clips.add(clips::What::Words(s.into()), turn); }
        ok
    }

    /// `t`: nothing when you changed your mind, and nothing inside that when Windows cannot read text.
    fn found_text(&mut self, t: Option<Option<String>>) -> Result<()> {
        const SIGN: &str = "\u{E8E9}";
        let Some(t) = t else { return Ok(()) };
        let Some(t) = t else { return self.say(plain(SIGN, Some(ORANGE), "Windows has no text recognition installed", ""), 5.0) };
        if t.trim().is_empty() { return self.say(plain(SIGN, Some(GREY), "No text found there", ""), 3.0); }
        if !self.copy_words(&t) { return self.say(plain(SIGN, Some(ORANGE), "The clipboard is busy", "Try again"), 3.0); }
        let first = t.lines().next().unwrap_or("").trim().to_string();
        self.say(Word { sign: SIGN, ink: Some(GREEN), title: first, detail: "Copied".into(), acts: vec![(Spot::WordInto, "\u{E8C1}")], wide: 400.0, why: Reason::Found(t) }, 6.0)
    }

    pub fn translate_text(&mut self, t: &str) -> Result<()> {
        self.things.stays = true;
        self.set_open(true)?;
        self.show_tab(Tab::Translate);
        self.page.words.input.fill(t.trim());
        self.page.words.in_scroll = 0.0;
        self.translate();
        Ok(())
    }

    // -------------------------------------------------------- the tiles

    pub fn press_tile(&mut self, i: usize) -> Result<()> {
        match TILES[i].does {
            Does::Turn(s) => if let Some(now) = self.page.controls.states[s as usize] { self.page.controls.states[s as usize] = Some(!now); if let Some(w) = &mut self.switches { w.turn(s, !now); } },
            Does::Awake => self.stay_awake(!self.page.controls.awake),
            Does::Shot => { self.set_open(false)?; self.jobs.open("ms-screenclip:", None, FOLDS); }
            Does::Read | Does::Pick => if !std::mem::replace(&mut self.things.picking, true) { self.set_open(false)?; self.jobs.screen(TILES[i].does == Does::Pick, FOLDS); },
            Does::Output => self.jobs.next_output(),
            Does::Mirror => { self.show_tab(Tab::Widgets); if !self.page.board.large { self.act_live(Spot::Larger); } self.aim(); }
            Does::Roll => self.start_roll()?,
            Does::Into => {
                let t = self.copied_words();
                if t.trim().is_empty() { self.flash("Copy some text first".into()); } else { self.translate_text(&t)?; }
            }
            Does::Todo => { self.show_tab(Tab::Notes); self.type_here(Some(Spot::Todo)); }
            Does::Focus => { self.page.clocks.kind = Kind::Focus; self.page.clocks.toggle(crate::when::utc(), crate::when::local()); self.keep(); self.aim(); }
            Does::Hide => { let on = self.page.set.on(Item::Capture); self.choose(Item::Capture, !on as i64); }
            Does::Open => if let Some(s) = TILES[i].page { self.launch(s, None); },
        }
        Ok(())
    }

    // -------------------------------------------------------- your phone

    fn open_phone(&mut self, only: Option<String>) -> Result<()> {
        self.things.only = only;
        self.page.link.open = true;
        if self.things.phone.is_none() { self.start_phone(); } else { self.show_phone(); }
        self.things.stays = true; // you reach for your phone now, so it must not close when the pointer leaves
        Ok(())
    }

    fn start_phone(&mut self) {
        let t = &mut self.things;
        (t.phone, t.wall) = (None, None);
        t.got.clear();
        self.page.link = Link { open: true, ..Default::default() };
        // a test copy talks to this PC only
        let pretend = self.aside.is_some();
        let here = if pretend { Some(std::net::Ipv4Addr::LOCALHOST) } else { phone::local_address() };
        let folder = if pretend { self.kept_in.as_ref().map(|d| d.join("Downloads")) } else { None };
        let thread = unsafe { GetCurrentThreadId() };
        let why = if !seal::supported() { "This needs Windows 11." } else if let Some(at) = here {
            self.things.phone = if pretend && folder.is_none() { None } else { Phone::start(at, folder, move || unsafe { let _ = PostThreadMessageW(thread, crate::FOUND, WPARAM(0), LPARAM(0)); }) };
            self.page.link.code = self.things.phone.as_ref().and_then(|p| qr::make(&p.address));
            if self.page.link.code.is_some() { "" } else { "That didn't work. Try again." }
        } else { "This PC isn't on a network. Join the same Wi-Fi as your phone." };
        if !why.is_empty() { self.page.link.problem = Some(why); self.things.phone = None; return; }
        if let (true, Some(d), Some(p)) = (pretend, &self.kept_in, &self.things.phone) { crate::store(d, "address.txt", p.address.clone()); }
        self.things.wall = Some((Instant::now() + FIRST, 0));
        self.show_phone();
    }

    /// What the phone can have. Not what it has just sent itself.
    fn for_phone(&self) -> Vec<String> {
        let all = match &self.things.only { Some(o) => std::slice::from_ref(o), None => &self.page.tray.files[..] };
        all.iter().filter(|f| !self.things.got.contains(f) && Path::new(f).is_file()).cloned().collect()
    }

    fn show_phone(&mut self) {
        let files = self.for_phone();
        let Some(p) = &self.things.phone else { return };
        let size: u64 = files.iter().filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum();
        let l = &mut self.page.link;
        l.offer = (files.len(), match &files[..] { [] => String::new(), [one] => name(one).into(), all => format!("{} files from the shelf, {}", all.len(), pulse::size(size as f64)) });
        p.offer(files);
        let t = p.told();
        (l.phone, l.now) = (t.phone, t.now);
        if l.phone.is_some() { l.wall = Wall::Open; }
        let got = &mut self.things.got;
        got.extend(t.arrived.iter().cloned());
        l.says = match &got[..] { [] => match &t.sent { Some(s) => format!("Sent {s}"), _ => String::new() }, [one] => format!("{} is in Downloads", name(one)), all => format!("{} files are in Downloads", all.len()) };
        if t.arrived.is_empty() { return; }
        // what came is on the shelf, but not offered back
        let (last, n) = (t.arrived.last().unwrap().clone(), got.len());
        self.page.tray.add(t.arrived);
        self.keep_shelf();
        if let Some(p) = &self.things.phone { p.offer(self.for_phone()); }
        if self.open { return self.flash(format!("Got {}", name(&last))); }
        let from = format!("From your {}", match self.page.link.phone { Some("Phone") | None => "phone", Some(n) => n });
        let _ = self.say(Word { sign: "\u{E8EA}", ink: Some(GREEN), title: if n > 1 { format!("{n} files") } else { name(&last).into() }, detail: from, acts: vec![(Spot::WordFolder, "\u{E838}")], wide: 400.0, why: Reason::Place(last) }, 6.0);
    }

    fn close_phone(&mut self) { (self.things.phone, self.things.only, self.things.wall, self.things.stays) = (None, None, None, false); self.page.link = Link::default(); }

    /// The phone did something, or the shelf has changed.
    pub fn look_at_phone(&mut self) -> Result<()> {
        if self.things.phone.is_none() { return Ok(()); }
        let asked = self.page.brief.is_some();
        self.show_phone();
        if !asked && self.page.brief.is_some() { return self.whole(); }
        if self.open && !self.asks() && !self.moving() { self.redraw(&[self.page.flash_part()])?; }
        self.again(Tab::Tray, tray::SHELF_ALL)
    }

    /// Returns when to look again.
    pub fn tend_things(&mut self) -> Result<Duration> {
        let now = Instant::now();
        if self.things.phone.as_ref().is_some_and(|p| p.expired()) { self.close_phone(); self.again(Tab::Tray, tray::SHELF_ALL)?; }
        if let Some((_, n)) = self.things.wall.filter(|w| now >= w.0) { self.things.wall = Some((now + Duration::from_secs(60), n)); self.jobs.wall(); }
        Ok(self.things.wall.map_or(Duration::from_secs(2), |w| w.0.saturating_duration_since(now).max(Duration::from_millis(1))))
    }

    // -------------------------------------------------------- beside your music

    fn pick_side(&mut self, i: usize) { if let Some(e) = &mut self.page.side { e.pick = i as i64; } }

    /// Takes the choice, or leaves it as it was.
    pub fn end_side(&mut self, keep: bool) { if let Some(e) = self.page.side.take() { if keep && e.pick != self.page.set.get(Item::Side) { self.choose(Item::Side, e.pick); } } }

    pub fn grab_side(&mut self, i: usize, at: (f64, f64)) { if let Some(e) = &mut self.page.side { e.grab = Some(Grab { which: i, from: at, at, moved: false }); } }

    pub fn carry_side(&mut self, at: (f64, f64)) -> bool {
        let Some(g) = self.page.side.as_mut().and_then(|e| e.grab.as_mut()) else { return false };
        g.moved |= (at.0 - g.from.0).hypot(at.1 - g.from.1) >= 4.0;
        g.at = at;
        g.moved
    }

    pub fn drop_side(&mut self) -> bool {
        let Some(g) = self.page.side.as_mut().and_then(|e| e.grab.take()) else { return false };
        if !g.moved || g.over() { self.pick_side(g.which); }
        true
    }

    // -------------------------------------------------------- the battery at the top

    /// Draws it again when it has changed.
    pub fn look_at_power(&mut self) -> Result<()> {
        let b = self.power();
        let shows = |b: &pulse::Battery| (b.level.map(|l| (l * 100.0).round() as i64), b.charging);
        if shows(&b) == shows(&self.page.power) { return Ok(()); }
        self.page.power = b;
        if self.open && !self.asks() && !self.moving() { let part = page::header(&self.page); self.redraw(&[part])?; }
        Ok(())
    }
}
