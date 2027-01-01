//! Keeps the island out of the way of what is under it.
//!
//! While an app's window lies under the closed island, clicks fall through to that window. The island is then only a thin line
//! at the very top, or it turns pale while you point at it, as you like. Pushing the pointer against the top edge opens it. Over
//! the desktop it is as usual. It can also be a bar for Windows, so that maximized windows start below it, and hang on any screen.

use super::*;
use crate::agents::State;
use crate::front::{Mode, Shut};
use crate::page::Front;
use windows::core::BOOL;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VIRTUAL_KEY};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA};

/// Windows wants the bar to look at its place again.
pub const BAR: u32 = WM_APP + 17;
/// The thin line: how wide and high, and how far from the edge when the island is a pill.
pub const LINE: (f64, f64) = (132.0, 6.0);
pub const LINE_TOP: f64 = 2.0;
const PALE: f64 = 0.12;
const PUSH: Duration = Duration::from_millis(180);
const LOOK: Duration = Duration::from_millis(200);
const FOLLOW: Duration = Duration::from_millis(40);

#[derive(Default)]
pub struct Ghost {
    /// A test copy reads from files what lies under it and where the pointer is.
    pub pretend: bool,
    below: bool,
    /// How many looks in a row there was something.
    times: u32,
    through: bool,
    /// Turning pale or back: from, to and since when.
    fade: Option<(f64, f64, Instant)>,
    pale: bool,
    seen: f64,
    pushed: Option<Instant>,
    /// Opened from the edge: the pointer may never have come onto it.
    from_edge: bool,
    was_down: bool,
    from_outside: bool,
    from_afar: bool,
    grown: Option<Instant>,
    waited: bool,
    looked: Option<Instant>,
    followed: Option<Instant>,
    input: u32,
    bar: Option<i32>,
}

impl Ghost {
    pub fn seen_now(&self) -> f64 { self.seen }
    /// For tests: what a file says is below.
    pub fn pretends(&self, folder: Option<&std::path::PathBuf>) -> Option<bool> { self.pretend.then(|| folder.is_some_and(|d| std::fs::read_to_string(d.join("below.txt")).is_ok_and(|t| t.trim() == "1"))) }
    /// Nothing can be seen through it now.
    pub fn whole(&self) -> bool { self.fade.is_none() && self.seen > 0.99 }
    pub fn new(pretend: bool) -> Self { Self { pretend, seen: 1.0, ..Default::default() } } }

/// A display: its name for Windows, where it is, whether it is the main one, and its scale.
#[derive(Clone, PartialEq, Debug)]
pub struct Screen { pub id: String, pub at: RECT, pub main: bool, pub scale: f64 }

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn one(m: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL { unsafe {
        let all = &mut *(all.0 as *mut Vec<Screen>);
        let mut i = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
        if GetMonitorInfoW(m, &mut i as *mut _ as _).as_bool() {
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            all.push(Screen { id: String::from_utf16_lossy(&i.szDevice).trim_end_matches('\0').into(), at: i.monitorInfo.rcMonitor, main: i.monitorInfo.dwFlags & 1 != 0, scale: x as f64 / 96.0 });
        }
        true.into()
    } }
    let mut all = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut all as *mut _ as isize)); }
    all
}

/// Is a real app's window there, under the island?
pub fn window_below(island: HWND, x: i32, y: i32) -> bool { unsafe {
    let mut next = GetWindow(island, GW_HWNDNEXT);
    while let Ok(h) = next {
        next = GetWindow(h, GW_HWNDNEXT);
        let mut r = RECT::default();
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || GetWindowRect(h, &mut r).is_err() || x < r.left || x >= r.right || y < r.top || y >= r.bottom { continue; }
        let style = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        if style.contains(WS_EX_TRANSPARENT) || style.contains(WS_EX_TOOLWINDOW) { continue; }
        let mut hidden = 0u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut hidden as *mut _ as _, 4).is_ok() && hidden != 0 { continue; }
        let mut b = [0u16; 64];
        let n = GetClassNameW(h, &mut b);
        match &*String::from_utf16_lossy(&b[..n as usize]) { "Progman" | "WorkerW" => return false, "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => {} _ => return true }
    }
    false
} }

fn holds(r: RECT, p: POINT, more: i32) -> bool { p.x >= r.left - more && p.x < r.right + more && p.y >= r.top - more && p.y < r.bottom + more }

/// The line while there is one: how far the song or the timer is, in its own colour.
pub fn line(c: &Canvas, p: &Page) {
    let b = draw::Box::new((c.wide - LINE.0) / 2.0 + 4.0, 1.5, LINE.0 - 8.0, 3.0);
    c.fill([0.486, 0.486, 0.502], 1.0, b, 1.5);
    if let Some((part, ink)) = filled(c, p) { c.fill(ink, 1.0, draw::Box { w: (b.w * part.clamp(0.0, 1.0)).max(3.0), ..b }, 1.5); }
}
fn filled(c: &Canvas, p: &Page) -> Option<(f64, colour::Rgb)> {
    let blue = p.tone().unwrap_or(timers::BLUE);
    match p.shut {
        Shut::On(Mode::Music) => Some((if p.song.length > 1.0 { p.song.now() / p.song.length } else { 1.0 }, c.accent)),
        Shut::On(Mode::Timer) => Some(timers::ring(p)),
        // solid: the see-through orange would turn to mud over the grey line
        Shut::On(Mode::Agent) => Some((1.0, if p.agents.primary().is_some_and(|s| s.state == State::Waiting) { timers::ORANGE } else { [0.659, 0.408, 0.063] })),
        Shut::On(Mode::Job) => Some((p.working.as_ref().and_then(|g| g.part).unwrap_or(1.0), blue)),
        Shut::On(Mode::Load) => Some((1.0, blue)),
        _ => None,
    }
}
/// As long as this stays the same there is nothing to draw.
pub fn line_shown(c: &Canvas, p: &Page) -> String { filled(c, p).map_or("-".into(), |(k, ink)| format!("{} {ink:?}", (k.clamp(0.0, 1.0) * 124.0 * c.scale) as i32)) }

impl Island {
    fn read(&self, name: &str) -> Option<String> { self.kept_in.as_ref().and_then(|d| std::fs::read_to_string(d.join(name)).ok()) }

    // -------------------------------------------------------- its display

    /// The display you picked, or the main one while that is not there.
    pub fn find_screen(&mut self) {
        if self.aside.is_some() { return; }
        let all = screens();
        let wanted = self.read("display.txt").unwrap_or_default();
        self.screen = all.iter().find(|s| s.id == wanted.trim()).or_else(|| all.iter().find(|s| s.main)).cloned();
    }
    pub fn scale_now(&self) -> f64 { self.screen.as_ref().map_or_else(|| unsafe { GetDpiForWindow(self.window) } as f64 / 96.0, |s| s.scale) }

    /// For the settings: what to call each display, its size, and whether the island is there.
    pub fn list_screens(&mut self) {
        self.look_for_old();
        self.page.forms.signs = crate::moved::signs(self.kept_in.as_deref(), (34.2 * self.canvas.scale).round() as u32);
        let all = if self.aside.is_none() { screens() } else {
            self.read("screens.txt").unwrap_or_default().lines().filter_map(|l| { let t: Vec<_> = l.split('\t').collect(); let n = |i: usize| t.get(i)?.parse::<i32>().ok(); Some(Screen { id: t[0].into(), at: RECT { right: n(1)?, bottom: n(2)?, ..Default::default() }, main: n(3)? != 0, scale: 1.0 }) }).collect()
        };
        let wanted = self.read("display.txt").unwrap_or_default();
        let now = all.iter().position(|s| s.id == wanted.trim()).or_else(|| all.iter().position(|s| s.main));
        self.page.forms.screens = all.iter().enumerate().map(|(i, s)| (s.id.clone(), format!("Display {}{}", i + 1, if s.main { ", main" } else { "" }), format!("{} × {}", s.at.right - s.at.left, s.at.bottom - s.at.top), now == Some(i))).collect();
    }

    pub fn use_screen(&mut self, i: usize) {
        let Some(id) = self.page.forms.screens.get(i).map(|s| s.0.clone()) else { return };
        if let Some(d) = &self.kept_in { store(d, "display.txt", id); }
        self.list_screens();
        self.find_screen();
        unsafe { let _ = PostMessageW(None, WM_DISPLAYCHANGE, WPARAM(0), LPARAM(0)); }
        self.reserve();
    }

    // -------------------------------------------------------- a bar for Windows

    /// Keeps the top of the screen free, or gives it back. A test copy never does.
    pub fn reserve(&mut self) {
        let high = self.page.set.on(Item::Reserve).then(|| ((if self.page.floats() { 48.0 } else { 33.0 } + if self.page.set.get(Item::Size) == 2 { 6.0 } else { 0.0 }) * self.canvas.scale).ceil() as i32);
        if self.aside.is_some() { self.jobs.log(&format!("reserve {}", high.is_some())); return; }
        let Some(screen) = self.screen.as_ref().map(|s| s.at) else { return };
        let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.window, ..Default::default() };
        unsafe {
            match high {
                None => { if self.ghost.bar.take().is_some() { SHAppBarMessage(ABM_REMOVE, &mut d); } }
                Some(h) => {
                    if self.ghost.bar.is_none() { d.uCallbackMessage = BAR; if SHAppBarMessage(ABM_NEW, &mut d) == 0 { return; } }
                    self.ghost.bar = Some(h);
                    d.uEdge = ABE_TOP;
                    d.rc = RECT { bottom: screen.top + h, ..screen };
                    SHAppBarMessage(ABM_QUERYPOS, &mut d);
                    d.rc.bottom = d.rc.top + h;
                    SHAppBarMessage(ABM_SETPOS, &mut d);
                }
            }
        }
    }
    /// Gives the strip back before the island ends.
    pub fn leave_bar(&mut self) { if self.ghost.bar.take().is_some() { let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.window, ..Default::default() }; unsafe { SHAppBarMessage(ABM_REMOVE, &mut d); } } }

    // -------------------------------------------------------- over a window

    /// How much of it is seen now.
    pub fn strength(&mut self) -> f64 {
        let g = &mut self.ghost;
        if let Some((from, to, since)) = g.fade {
            let k = (since.elapsed().as_secs_f64() / if to < from { 0.14 } else { 0.22 }).min(1.0);
            g.seen = from + (to - from) * (1.0 - (1.0 - k).powi(3));
            if k >= 1.0 { g.fade = None; }
        } else if !g.pale { g.seen = 1.0; }
        g.seen
    }
    pub fn fading(&self) -> bool { self.ghost.fade.is_some() }

    fn turn_pale(&mut self, on: bool) {
        if on == self.ghost.pale { return; }
        let from = self.strength();
        self.ghost.pale = on;
        self.ghost.fade = Some((from, if on { PALE } else { 1.0 }, Instant::now()));
        self.jobs.log(&format!("pale {on}"));
    }

    fn let_through(&mut self, on: bool) {
        if on == self.ghost.through { return; }
        self.ghost.through = on;
        self.jobs.log(&format!("through {on}"));
        if on { (self.opens, self.inside, self.points) = (None, false, false); self.point(None); }
        if self.aside.is_none() { unsafe {
            let (style, bit) = (GetWindowLongPtrW(self.window, GWL_EXSTYLE), WS_EX_TRANSPARENT.0 as isize);
            SetWindowLongPtrW(self.window, GWL_EXSTYLE, if on { style | bit } else { style & !bit });
        } }
    }

    /// On the screen, in pixels: as it is now, or the closed island at its full size. Measuring the line itself would make it
    /// grow and shrink in turns.
    fn outline(&self, full: bool) -> RECT {
        let (at, s) = (self.at(), self.canvas.scale);
        let (w, h, top) = if full { let (w, h) = self.page.shut.size(&self.page); let (k, more) = self.closed(); (w * k, h + more, self.page.top()) } else { (self.width.value, self.height.value, self.top.value) };
        let x = at.x as f64 + (self.canvas.wide - w) / 2.0 * s;
        let y = self.screen.as_ref().map_or(0, |s| s.at.top) as f64 + top * s;
        RECT { left: x as i32, top: y as i32, right: (x + w * s) as i32, bottom: (y + h * s) as i32 }
    }

    /// The pointer, and whether its button is down.
    pub fn pointer(&self) -> Option<(POINT, bool)> {
        if self.ghost.pretend {
            // from the middle of the screen and its top
            let t = self.read("cursor.txt")?;
            let v: Vec<f64> = t.trim().split(',').filter_map(|v| v.parse().ok()).collect();
            let middle = self.at().x as f64 + self.canvas.wide * self.canvas.scale / 2.0;
            return Some((POINT { x: (middle + v.first()? * self.canvas.scale) as i32, y: (v.get(1)? * self.canvas.scale) as i32 }, t.contains("down")));
        }
        unsafe {
            let mut p = POINT::default();
            GetCursorPos(&mut p).ok()?;
            let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { 2 } else { 1 };
            Some((p, GetAsyncKeyState(VIRTUAL_KEY(button).0 as i32) < 0))
        }
    }

    fn input() -> u32 { unsafe { let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() }; let _ = GetLastInputInfo(&mut i); i.dwTime } }

    /// What must not be clicked through.
    fn wants_clicks(&self) -> bool {
        match self.page.front() { Front::Closed => false, Front::Brief => self.page.brief.as_ref().is_some_and(|b| match &b.what { messages::Brief::Word(w) => !w.acts.is_empty(), _ => true }), _ => true }
    }

    /// Looks at what is under the closed island and where the pointer is. Returns when to look again.
    pub fn tend_ghost(&mut self) -> Result<Duration> {
        let over = self.page.set.get(Item::Over);
        if over == 2 || self.gone || self.aside.is_some() && !self.ghost.pretend {
            if self.ghost.through || self.ghost.below || self.page.thin { self.ghost.below = false; self.let_through(false); self.turn_pale(false); self.thin(false)?; }
            return Ok(Duration::MAX);
        }
        let now = Instant::now();
        if self.open {
            self.let_through(false);
            self.turn_pale(false);
            self.thin(false)?;
            if !self.ghost.from_edge { return Ok(Duration::MAX); }
            // opened from the edge, then flicked away before it ever saw the pointer come: nothing else would close it
            if self.inside { self.ghost.from_edge = false; } else if let Some((p, _)) = self.pointer() {
                if holds(self.outline(false), p, (14.0 * self.canvas.scale) as i32) { self.closes = None; } else if self.closes.is_none() { self.closes = self.wait_for(Item::Closes); }
            }
            return Ok(FOLLOW);
        }
        self.ghost.from_edge = false;

        // with nobody at the PC once a second is enough
        let input = if self.ghost.pretend { 0 } else { Self::input() };
        let quiet = input == self.ghost.input && !self.ghost.pretend;
        if self.ghost.looked.is_none_or(|t| t.elapsed() >= if quiet { LOOK * 5 } else { LOOK }) {
            self.ghost.input = input;
            self.ghost.looked = Some(now);
            let r = self.outline(true);
            let y = (r.top + r.bottom) / 2;
            self.ghost.below = if self.ghost.pretend { self.read("below.txt").is_some_and(|t| t.trim() == "1") } else { [r.left + 6, (r.left + r.right) / 2, r.right - 6].into_iter().any(|x| window_below(self.window, x, y)) };
            self.ghost.times = if self.ghost.below { self.ghost.times + 1 } else { 0 };
            self.settle_line()?;
        }
        if !self.ghost.below { self.let_through(false); self.turn_pale(false); return Ok(LOOK); }

        let near = if self.ghost.followed.is_none_or(|t| t.elapsed() >= FOLLOW) { self.ghost.followed = Some(now); self.trail()? } else { true };
        Ok(if near { FOLLOW } else { LOOK })
    }

    /// Only what can wait becomes a line.
    fn settle_line(&mut self) -> Result<()> {
        let waits = self.agent_needs();
        if waits && !self.ghost.waited { self.ghost.grown = Some(Instant::now() + Duration::from_secs(5)); }
        self.ghost.waited = waits;
        let handed = self.ghost.from_afar && self.pointer().is_some_and(|(p, _)| holds(self.outline(true), p, (10.0 * self.canvas.scale) as i32));
        // two looks in a row, so that it does not twitch while you switch between windows
        let on = self.page.set.get(Item::Over) == 0 && self.ghost.below && (self.page.thin || self.ghost.times >= 2) && self.ghost.grown.is_none_or(|t| Instant::now() >= t) && !handed;
        self.thin(on)
    }
    fn agent_needs(&self) -> bool { self.page.agents.primary().is_some_and(|s| s.state == State::Waiting) }

    fn thin(&mut self, on: bool) -> Result<()> {
        if on == self.page.thin { return Ok(()); }
        self.page.thin = on;
        self.jobs.log(&format!("line {on}"));
        self.aim();
        if self.moving() { Ok(()) } else { self.whole() }
    }

    /// Returns whether the pointer is anywhere near.
    fn trail(&mut self) -> Result<bool> {
        let Some((p, down)) = self.pointer() else { return Ok(false) };
        let (s, line) = (self.canvas.scale, self.page.is_line());
        let mut r = self.outline(false);
        if self.page.beside.is_some() && !line { r.right += ((self.canvas.bell(0.0, 30.0).w + draw::BELL.0) * s) as i32; }
        let inside = holds(r, p, 0);
        // what is dragged here from elsewhere must be able to land on it
        if down && !self.ghost.was_down { (self.ghost.from_outside, self.ghost.from_afar) = (!inside, !holds(self.outline(true), p, (10.0 * s) as i32)); }
        if !down { (self.ghost.from_outside, self.ghost.from_afar) = (false, false); }
        self.ghost.was_down = down;
        let ghost = self.typing().is_none() && !self.wants_clicks() && !(self.ghost.from_outside && down);
        self.let_through(ghost);
        self.turn_pale(ghost && inside && !line); // one can see around the line

        let top = self.screen.as_ref().map_or(0, |s| s.at.top);
        if ghost && !down && p.x >= r.left && p.x < r.right && p.y <= if line { r.bottom } else { top + 1 } {
            if self.ghost.pushed.get_or_insert_with(Instant::now).elapsed() >= PUSH {
                self.ghost.pushed = None;
                self.turn_pale(false);
                self.let_through(false);
                self.thin(false)?;
                self.ghost.from_edge = true;
                self.set_open(true)?;
                self.things.stays = false;
            }
        } else { self.ghost.pushed = None; }
        Ok(p.y < top + (400.0 * s) as i32 || down)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_pc_has_a_main_display() {
        let all = screens();
        println!("{} displays", all.len());
        assert_eq!(all.iter().filter(|s| s.main).count(), 1);
        assert!(all.iter().all(|s| s.scale >= 1.0 && s.at.right > s.at.left && !s.id.is_empty()));
    }

    #[test]
    fn looking_under_the_island_is_cheap() {
        let t = Instant::now();
        let first = unsafe { GetTopWindow(None) }.unwrap();
        for _ in 0..50 { window_below(first, 400, 15); }
        println!("{:.2} ms a look", t.elapsed().as_secs_f64() * 20.0);
    }
}
