//! Everything the island can do, by name. Keyboard shortcuts from any app and the mouse on the closed island pick from this one list.

use crate::clocks::Kind;
use crate::controls::TILES;
use crate::field::Field;
use crate::files::Found;
use crate::media::Order;
use crate::page::{Spot, Tab, TABS};
use crate::settings::Item;
use crate::switches::Switch;
use crate::*;
use windows::core::Result;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub struct Action { pub id: &'static str, pub name: &'static str, pub sign: &'static str, pub group: u8 }
const fn a(group: u8, id: &'static str, name: &'static str, sign: &'static str) -> Action { Action { id, name, sign, group } }
pub const GROUPS: [&str; 6] = ["Keyboard shortcuts, from any app", "Open a tab", "Music and sound", "Tools", "Timers", "Your apps and links"];
pub const ACTIONS: [Action; 36] = [
    a(0, "open", "Open or close the island", "\u{E70D}"), a(0, "search", "Quick search", "\u{E721}"), a(0, "swap", "Swap the island and the small bubble", "\u{E8AB}"), a(0, "settings", "Open settings", "\u{E713}"),
    a(1, "tab:home", TABS[0].3, TABS[0].1), a(1, "tab:tray", TABS[1].3, TABS[1].1), a(1, "tab:notes", TABS[2].3, TABS[2].1), a(1, "tab:timer", TABS[3].3, TABS[3].1), a(1, "tab:sound", TABS[4].3, TABS[4].1),
    a(1, "tab:widgets", TABS[5].3, TABS[5].1), a(1, "tab:controls", TABS[6].3, TABS[6].1), a(1, "tab:agents", TABS[7].3, TABS[7].1), a(1, "tab:translate", TABS[8].3, TABS[8].1), a(1, "tab:messages", TABS[9].3, TABS[9].1),
    a(2, "playpause", "Play or pause", "\u{E768}"), a(2, "next", "Next song", "\u{E893}"), a(2, "previous", "Previous song", "\u{E892}"), a(2, "volup", "Volume up", "\u{E995}"), a(2, "voldown", "Volume down", "\u{E993}"),
    a(2, "mute", "Mute the sound", "\u{E74F}"), a(2, "micmute", "Mute the microphone", "\u{E720}"), a(2, "output", "Next speaker or headphones", "\u{E7F6}"),
    a(3, "ocr", "Copy text from the screen", "\u{E8E9}"), a(3, "colour", "Pick a colour from the screen", "\u{EF3C}"), a(3, "shot", "Screenshot", "\u{E7C5}"), a(3, "translateclip", "Translate what you copied", "\u{E8C1}"), a(3, "todo", "Write a to-do", "\u{E73A}"),
    a(3, "phone", "Send files to or from your phone", "\u{E8EA}"), a(3, "prompter", "Teleprompter", "\u{E7BC}"), a(3, "mirror", "Large mirror", "\u{E722}"), a(3, "awake", "Keep the PC awake", "\u{EC32}"), a(3, "dark", "Dark mode", "\u{E708}"),
    a(3, "captions", "Live captions", "\u{E7F0}"), a(4, "timer", "Start or pause your timers", "\u{E916}"), a(4, "focus", "Start or pause a focus session", "\u{E823}"), a(4, "stopwatch", "Start or pause the stopwatch", "\u{E916}"),
];

/// What the middle and the right button can do on the closed island.
pub const MOUSE: [&str; 18] = ["none", "playpause", "swap", "next", "mute", "micmute", "output", "focus", "ocr", "colour", "shot", "translateclip", "todo", "prompter", "mirror", "awake", "dark", "settings"];

const ALT: u32 = 1;
const CTRL: u32 = 2;
const SHIFT: u32 = 4;
const WIN: u32 = 8;

/// A shortcut: what it does, and the keys as Windows takes them.
#[derive(Clone, PartialEq, Debug)]
pub struct Hot { pub id: String, pub mods: u32, pub key: u32 }

pub struct Keys {
    pub all: Vec<Hot>,
    /// Those that another app has.
    pub taken: Vec<String>,
    /// The box that waits for keys, and what it says meanwhile.
    pub wait: Field,
    pub which: usize,
    pub says: String,
    /// The choices under "Middle click" and "Right click" are in view.
    pub unfolds: [bool; 2],
}
impl Default for Keys { fn default() -> Self { Self { all: vec![Hot { id: "open".into(), mods: CTRL | ALT, key: 0x49 }, Hot { id: "search".into(), mods: CTRL | ALT, key: 0x46 }], taken: vec![], wait: Field::sized(1, false), which: 0, says: String::new(), unfolds: [false; 2] } } }

/// The action with this number: first all of the island's own, then your apps and links.
pub fn nth(n: usize, p: &Page) -> Option<(String, String, &'static str, usize)> {
    ACTIONS.get(n).map(|a| (a.id.to_string(), a.name.to_string(), a.sign, a.group as usize)).or_else(|| p.controls.shorts.get(n.checked_sub(ACTIONS.len())?).map(|s| (format!("run:{}", s.target), format!("Open {}", s.name), "\u{E8A7}", 5)))
}
pub fn name(id: &str) -> &'static str { ACTIONS.iter().find(|a| a.id == id).map_or("Nothing", |a| a.name) }

/// What a key is called.
fn called(key: u32) -> String {
    let word = match key {
        0x30..=0x39 | 0x41..=0x5A => return char::from(key as u8).to_string(),
        0x60..=0x69 => return format!("Num {}", key - 0x60),
        0x70..=0x87 => return format!("F{}", key - 0x6F),
        0xBB => "=", 0xBD => "-", 0xBC => ",", 0xBE => ".", 0xBF => "/", 0xC0 => "`", 0xBA => ";", 0xDE => "'", 0xDB => "[", 0xDD => "]", 0xDC => "\\", 0xE2 => "\\",
        0x6A => "Num *", 0x6B => "Num +", 0x6D => "Num -", 0x6E => "Num .", 0x6F => "Num /",
        0x21 => "Page Up", 0x22 => "Page Down", 0x23 => "End", 0x24 => "Home", 0x25 => "←", 0x26 => "↑", 0x27 => "→", 0x28 => "↓", 0x2D => "Insert", 0x2E => "Delete", 0x2C => "Print Screen",
        0x0D => "Enter", 0x08 => "Backspace", 0x09 => "Tab", 0x20 => "Space", 0x1B => "Esc", 0x13 => "Pause", 0x91 => "Scroll Lock", 0x90 => "Num Lock", 0x14 => "Caps Lock", 0x5D => "Menu",
        0xAD => "Mute", 0xAE => "Volume Down", 0xAF => "Volume Up", 0xB0 => "Next Track", 0xB1 => "Previous Track", 0xB2 => "Stop", 0xB3 => "Play",
        _ => return format!("Key {key}"),
    };
    word.into()
}
pub fn text(mods: u32, key: Option<u32>) -> String {
    let mut s = String::new();
    for (m, n) in [(CTRL, "Ctrl+"), (ALT, "Alt+"), (SHIFT, "Shift+"), (WIN, "Win+")] { if mods & m != 0 { s += n; } }
    key.map_or(s.clone(), |k| s + &called(k))
}

impl Keys {
    pub fn of(&self, id: &str) -> Option<&Hot> { self.all.iter().find(|h| h.id == id) }

    /// What the box of an action says, and whether another app has those keys.
    pub fn shown(&self, n: usize, id: &str) -> (String, bool) {
        if self.wait.typing && self.which == n { return (self.says.clone(), false); }
        let taken = self.taken.iter().any(|t| t == id);
        (self.of(id).map_or("None".into(), |h| text(h.mods, Some(h.key)) + if taken { " (taken)" } else { "" }), taken)
    }

    fn set(&mut self, id: &str, keys: Option<(u32, u32)>) {
        self.all.retain(|h| h.id != id);
        if let Some((mods, key)) = keys { self.all.push(Hot { id: id.into(), mods, key }); }
    }

    /// Why these keys cannot be used here. Whether another app has them, only Windows can tell.
    fn problem(&self, id: &str, mods: u32, key: u32) -> Option<&'static str> {
        if mods & !SHIFT == 0 && !(0x70..=0x87).contains(&key) { return Some("Add Ctrl, Alt or Win"); }
        if mods == CTRL | ALT && (0x30..=0x39).contains(&key) { return Some("Used to pick tabs"); }
        if matches!(key, 0x09 | 0x1B | 0x20) || mods == ALT && key == 0x73 { return Some("Windows needs that"); }
        self.all.iter().any(|h| (h.mods, h.key) == (mods, key) && h.id != id).then_some("Already used here")
    }

    fn save(&self) -> String { self.all.iter().map(|h| format!("{}\t{}\t{}\n", h.mods, h.key, h.id)).collect() }
    fn load(text: &str) -> Vec<Hot> {
        text.lines().filter_map(|l| { let mut t = l.splitn(3, '\t'); let (m, k, id) = (t.next()?.parse().ok()?, t.next()?.parse().ok()?, t.next()?.to_string()); (m <= 15 && (1..=254).contains(&k) && !id.is_empty()).then_some(Hot { id, mods: m, key: k }) }).collect()
    }
}

/// The numbers under which Windows knows them: the tabs, one to try, and the others.
const PICKS: i32 = 11;
const TRIAL: i32 = 99;
const FIRST: i32 = 100;

#[derive(Default)]
pub struct Hold {
    /// What each number does.
    held: Vec<String>,
    picks: bool,
    /// How far the wheel went, and when it last changed the song.
    wheel: f64,
    skipped: Option<Instant>,
    /// Opened with a shortcut: then the tabs have keys too.
    by_key: bool,
    /// It may be seen over a full-screen app until then.
    pub peeks: Option<Instant>,
}

impl Island {
    pub fn load_keys(&mut self) {
        let read = |n: &str| self.kept_in.as_ref().and_then(|d| std::fs::read_to_string(d.join(n)).ok());
        let (keys, tabs) = (read("keys-of-yours.txt"), read("tabs.txt"));
        if let Some(t) = keys { self.page.keys.all = Keys::load(&t); }
        if let Some(t) = tabs { self.page.tabs.load(&t); }
        if !self.page.tabs.0.contains(&self.page.tab) { self.page.tab = self.page.tabs.0[0]; }
        self.hold_keys(true);
    }

    fn keep_keys(&self) { if let Some(d) = &self.kept_in { store(d, "keys-of-yours.txt", self.page.keys.save()); } }
    pub fn keep_tabs(&mut self) {
        if let Some(d) = &self.kept_in { store(d, "tabs.txt", self.page.tabs.save()); }
        if !self.page.tabs.0.contains(&self.before) { self.before = self.page.tabs.0[0]; }
    }

    /// Asks Windows for these keys. A test copy only looks in a list which ones "another app" has.
    fn claim(&self, number: i32, mods: u32, key: u32, again: bool) -> bool {
        if self.aside.is_some() { return !self.kept_in.as_ref().and_then(|d| std::fs::read_to_string(d.join("taken.txt")).ok()).is_some_and(|t| t.lines().any(|l| l == text(mods, Some(key)))); }
        unsafe { RegisterHotKey(Some(self.window), number, HOT_KEY_MODIFIERS(mods | if again { 0 } else { MOD_NOREPEAT.0 }), key) }.is_ok()
    }
    fn release(&self, number: i32) { if self.aside.is_none() { unsafe { let _ = UnregisterHotKey(Some(self.window), number); } } }

    pub fn hold_keys(&mut self, on: bool) {
        for i in 0..self.hold.held.len() { self.release(FIRST + i as i32); }
        self.hold.held.clear();
        if !on { return; }
        self.page.keys.taken.clear();
        for h in self.page.keys.all.clone() {
            // holding the key only makes sense for the volume
            if !self.claim(FIRST + self.hold.held.len() as i32, h.mods, h.key, matches!(&*h.id, "volup" | "voldown")) { self.page.keys.taken.push(h.id.clone()); }
            self.hold.held.push(h.id);
        }
    }

    /// Ctrl+Alt+1 to 9 and 0, only while the island was opened with a shortcut: held all the time they would be taken from other
    /// apps. And not while you type: on many keyboards Ctrl+Alt is AltGr, which writes characters.
    pub fn hold_picks(&mut self) {
        let on = self.open && self.hold.by_key && self.typing().is_none();
        if on == self.hold.picks { return; }
        self.hold.picks = on;
        for i in 0..10 { if on { self.claim(PICKS + i, CTRL | ALT, 0x30 + (i as u32 + 1) % 10, false); } else { self.release(PICKS + i); } }
    }

    /// Windows says that one of them was pressed.
    pub fn hot(&mut self, number: i32) -> Result<()> {
        if (PICKS..PICKS + 10).contains(&number) {
            if self.open && !self.asks() { if let Some(t) = self.page.tabs.0.get((number - PICKS) as usize).copied() { self.things.stays |= !self.inside; self.show_tab(t); return self.whole(); } }
            return Ok(());
        }
        let Some(id) = self.hold.held.get((number - FIRST) as usize).cloned() else { return Ok(()) };
        self.run(&id)?;
        if self.moving() { Ok(()) } else { self.whole() }
    }

    /// It was opened from the keyboard, so it stays until you have been on it. Also over an app that fills the screen.
    pub fn open_by_key(&mut self) -> Result<()> {
        if self.gone { self.hold.peeks = Some(Instant::now() + Duration::from_secs(30)); self.give_way(false)?; }
        self.hold.by_key = true;
        self.things.stays = true;
        self.set_open(true)
    }
    pub fn forget_key(&mut self) { (self.hold.by_key, self.hold.peeks) = (false, None); }

    /// You probably want to type there.
    fn type_at_once(&mut self) { match self.page.tab { Tab::Translate => self.type_here(Some(Spot::Words2)), Tab::Notes if self.page.edit.is_none() => self.type_here(Some(Spot::Todo)), _ => {} } }

    fn open_tab(&mut self, t: Tab, closes: bool) -> Result<()> {
        if self.open && self.page.tab == t && closes { return self.set_open(false); }
        self.open_by_key()?;
        self.show_tab(t);
        self.type_at_once();
        Ok(())
    }

    /// A short word: at the top of the open island, or on the closed one.
    fn tell_you(&mut self, sign: &'static str, ink: crate::colour::Rgb, what: &str, secs: f64) -> Result<()> {
        if self.open { self.flash(what.into()); if !self.asks() && !self.moving() { let part = self.page.flash_part(); self.redraw(&[part])?; } return Ok(()); }
        self.say(things::plain(sign, Some(ink), what, ""), secs)
    }

    /// Does one of the list.
    pub fn run(&mut self, id: &str) -> Result<()> {
        // what is asked or rings goes first, but not a short notice
        if matches!(self.page.front(), page::Front::Notice | page::Front::Ask | page::Front::Quiz) { return Ok(()); }
        let tile = |id: &str| TILES.iter().position(|t| t.id == id);
        match id {
            "open" => if self.page.roll.on { self.act_busy(Spot::RollClose)?; } else if self.open { self.set_open(false)?; } else { self.open_by_key()?; self.type_at_once(); },
            "search" => self.open_search()?,
            "swap" => if self.open || !self.swap((-999.0, -999.0)) { self.tell_you("\u{E8AB}", page::GREY, "Nothing to swap right now", 2.0)?; },
            "settings" => { self.open_by_key()?; self.show_tab(Tab::Settings); }
            "playpause" => self.order(Order::Toggle),
            "next" => self.order(Order::Next),
            "previous" => self.order(Order::Previous),
            "volup" => self.jobs.louder(0.04),
            "voldown" => self.jobs.louder(-0.04),
            "mute" => self.jobs.hush(),
            "micmute" => self.jobs.flip(Switch::Mic),
            "dark" => self.jobs.flip(Switch::Dark),
            "captions" => self.jobs.flip(Switch::Captions),
            "output" | "ocr" | "colour" | "shot" => if let Some(i) = tile(id) { self.press_tile(i)?; },
            "translateclip" => { let t = self.copied_words(); if t.trim().is_empty() { self.tell_you("\u{E8C1}", page::GREY, "Copy some text first", 2.5)?; } else { self.open_by_key()?; self.translate_text(&t)?; } }
            "todo" => self.open_tab(Tab::Notes, false)?,
            "phone" => { self.open_by_key()?; self.show_tab(Tab::Tray); self.act_more(Spot::Phone)?; }
            "prompter" => if self.page.roll.on { self.act_busy(Spot::RollClose)?; } else { self.start_roll()?; },
            "mirror" => if self.sees(Tab::Widgets) && self.page.board.large { self.set_open(false)?; } else { self.open_by_key()?; if let Some(i) = tile(id) { self.press_tile(i)?; } },
            "awake" => { self.stay_awake(!self.page.controls.awake); let on = self.page.controls.awake; if !self.open { self.tell_you("\u{EC32}", if on { timers::ORANGE } else { page::GREY }, if on { "Your PC will stay awake" } else { "Your PC can sleep again" }, 2.4)?; } }
            "timer" | "focus" | "stopwatch" => {
                let c = &mut self.page.clocks;
                c.kind = match id { "timer" => Kind::Timer, "focus" => Kind::Focus, _ => Kind::Stopwatch };
                if c.kind == Kind::Timer && !c.active() { let l = c.length; self.add(l, None); } else { c.toggle(when::utc(), when::local()); }
                self.keep();
            }
            _ => if let Some(t) = id.strip_prefix("tab:").and_then(|n| TABS.iter().find(|t| t.2 == n)) { self.open_tab(t.0, true)?; } else if let Some(t) = id.strip_prefix("run:") {
                if self.page.controls.shorts.iter().any(|s| s.target == t) { self.launch(t, None); }
            },
        }
        self.aim();
        Ok(())
    }

    // -------------------------------------------------------- the mouse

    /// The wheel over the closed island, or over the tabs of the open one.
    pub fn roll_over(&mut self, turns: f64) -> Result<()> {
        let does = self.page.set.get(Item::Wheel);
        if does == 3 { return Ok(()); }
        self.opens = None; // you came to scroll, not to open it
        let h = &mut self.hold;
        h.wheel += turns; // touchpads send many small steps
        if h.wheel.abs() < 1.0 / 3.0 { return Ok(()); }
        let steps = std::mem::take(&mut h.wheel);
        match does {
            0 => self.jobs.louder(0.04 * steps),
            1 => self.jobs.brighter(0.05 * steps),
            // one flick, one song
            _ => if h.skipped.is_none_or(|t| t.elapsed().as_millis() >= 600) {
                h.skipped = Some(Instant::now());
                self.order(if steps < 0.0 { Order::Next } else { Order::Previous });
                if self.open { self.tell_you("", page::GREY, if steps < 0.0 { "Next song" } else { "Previous song" }, 0.0)?; }
            },
        }
        Ok(())
    }

    /// A middle or a right click on the closed island.
    pub fn clicked_shut(&mut self, right: bool) -> Result<()> {
        let id = MOUSE[self.page.set.get(if right { Item::RightClick } else { Item::MiddleClick }) as usize];
        if id == "none" { return Ok(()); }
        self.opens = None;
        // opened with the mouse: it closes like that too
        let inside = self.inside;
        self.run(id)?;
        if inside && self.open && id == "settings" { (self.things.stays, self.hold.by_key) = (false, false); }
        Ok(())
    }

    pub fn take_turned(&mut self, f: Found) -> Result<()> {
        match f {
            Found::Louder(Some(v)) => if self.open { self.tell_you("", page::GREY, &format!("Volume {}%", (v * 100.0).round()), 0.0)?; },
            Found::Brighter(Some(v)) => if self.open { self.tell_you("", page::GREY, &format!("Brightness {}%", (v * 100.0).round()), 0.0)?; },
            Found::Brighter(None) => self.tell_you("\u{E706}", page::GREY, "This display has no brightness control", 2.5)?,
            Found::Flipped(Switch::Mic, Some(on)) => self.tell_you("\u{E720}", if on { timers::GREEN } else { page::RED }, if on { "Microphone on" } else { "Microphone muted" }, 1.8)?,
            Found::Flipped(Switch::Mic, None) => self.tell_you("\u{E720}", page::GREY, "No microphone", 2.5)?,
            _ => {}
        }
        Ok(())
    }

    // -------------------------------------------------------- choosing keys

    /// A box begins or stops waiting for keys. While it waits the island's own shortcuts are off, so that pressing one lands here.
    pub fn listen_for_keys(&mut self, on: bool) { if on { self.page.keys.says = "Press the keys".into(); } self.hold_keys(!on); }

    /// A key while a box waits. Returns whether something changed.
    pub fn record(&mut self, message: u32, key: u32) -> Result<bool> {
        if message == WM_CHAR || message == WM_SYSCHAR { return Ok(false); }
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let mods = if let Some(m) = self.kept_in.as_ref().filter(|_| self.aside.is_some()).and_then(|d| std::fs::read_to_string(d.join("mods.txt")).ok()).and_then(|t| t.trim().parse().ok()) { m } else {
            [(VK_MENU, ALT), (VK_CONTROL, CTRL), (VK_SHIFT, SHIFT), (VK_LWIN, WIN), (VK_RWIN, WIN)].iter().filter(|k| down(k.0)).fold(0, |a, k| a | k.1)
        };
        let Some((id, ..)) = nth(self.page.keys.which, &self.page) else { return Ok(false) };
        match key {
            0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5 => { self.page.keys.says = if mods == 0 { "Press the keys".into() } else { text(mods, None) }; }
            0x1B if mods == 0 => self.type_here(None),
            0x08 | 0x2E if mods == 0 => { self.page.keys.set(&id, None); self.keep_keys(); self.type_here(None); }
            _ => {
                let no = self.page.keys.problem(&id, mods, key).or_else(|| { let free = self.claim(TRIAL, mods, key, false); if free { self.release(TRIAL); } (!free).then_some("Another app has it") });
                if let Some(no) = no { self.page.keys.says = no.into(); return Ok(true); } // it keeps listening
                self.page.keys.set(&id, Some((mods, key)));
                self.keep_keys();
                self.type_here(None);
            }
        }
        Ok(true)
    }

    pub fn act_on_keys(&mut self, spot: Spot) -> bool {
        match spot {
            Spot::Display(i) => self.use_screen(i),
            Spot::Bring => self.bring_over(),
            Spot::Unfold(right) => self.page.keys.unfolds[right as usize] ^= true,
            Spot::Clicks(right, n) => { self.choose(if right { Item::RightClick } else { Item::MiddleClick }, n as i64); self.page.keys.unfolds[right as usize] = false; }
            Spot::ShowsTab(t) => {
                let all = &mut self.page.tabs.0;
                self.page.forms.last = false;
                match all.iter().position(|x| *x == t) { Some(_) if all.len() == 1 => self.page.forms.last = true, Some(i) => { all.remove(i); } None => all.push(t) }
                self.keep_tabs();
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_names() {
        assert_eq!(text(CTRL | ALT, Some(0x49)), "Ctrl+Alt+I");
        assert_eq!(text(WIN | SHIFT, Some(0x70)), "Shift+Win+F1");
        assert_eq!(text(CTRL, Some(0xBC)), "Ctrl+,");
        assert_eq!(text(ALT | CTRL, None), "Ctrl+Alt+");
        for n in MOUSE.iter().skip(1) { assert_ne!(name(n), "Nothing", "{n}"); }
        assert_eq!((0..).map_while(|i| nth(i, &Page::default())).count(), 36);
    }

    #[test]
    fn some_keys_are_refused() {
        let k = Keys::default();
        let no = |mods, key| k.problem("next", mods, key);
        assert_eq!([no(0, 0x41), no(SHIFT, 0x41), no(CTRL | ALT, 0x30), no(CTRL | ALT, 0x49), no(ALT, 0x73), no(CTRL, 0x1B)], [Some("Add Ctrl, Alt or Win"), Some("Add Ctrl, Alt or Win"), Some("Used to pick tabs"), Some("Already used here"), Some("Windows needs that"), Some("Windows needs that")]);
        assert_eq!([no(0, 0x74), no(CTRL, 0x31), no(CTRL | ALT, 0x4B)], [None; 3]);
        assert_eq!(k.problem("open", CTRL | ALT, 0x49), None);
    }

    #[test]
    fn what_you_chose_comes_back() {
        let mut k = Keys::default();
        k.set("open", Some((WIN, 0x49)));
        k.set("run:C:\\a\tb.exe", Some((CTRL, 0x71)));
        k.set("search", None);
        assert_eq!(Keys::load(&k.save()), k.all);
        assert_eq!(k.all.len(), 2);
        assert!(Keys::load("x\t1\ta\n99\t73\topen\n2\t0\topen\n2\t73\t\n").is_empty());
    }
}
