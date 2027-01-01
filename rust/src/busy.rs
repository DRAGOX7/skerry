//! Coding agents, translating, the teleprompter and the volume: what goes on between them and the island.

use super::*;
use crate::agents::Agents;
use crate::front::{Passing, Shut};
use crate::hooks::Hooks;
use crate::line::{Listener, Said};
use crate::page::Front;
use crate::translate;
use crate::watch::Level;
use std::sync::Mutex;

pub const HEARD: u32 = WM_APP + 13;
pub const SAID: u32 = WM_APP + 14;

/// The last letter, and then this long nothing: it is translated.
const TYPED: Duration = Duration::from_millis(450);
const COPIED: Duration = Duration::from_millis(1200);
const TURNS: Duration = Duration::from_millis(100);
const ROLLS: Duration = Duration::from_millis(33);

pub struct Busy {
    /// Where agents report. Nothing: a test copy without a port of its own.
    port: Option<u16>,
    line: Option<Listener>,
    hooks: Hooks,
    looked: Option<Instant>,
    beat: Instant,
    rolled: Instant,
    watches: bool,
    levels: Arc<Mutex<Vec<Level>>>,
    /// How far the ring in the bubble was, in pixels.
    ring: i64,
}

impl Busy {
    /// `pretend`: for tests, a folder that stands for yours.
    pub fn new(pretend: Option<PathBuf>, port: Option<u16>) -> Self {
        Self { port, line: None, hooks: Hooks::new(pretend), looked: None, beat: Instant::now(), rolled: Instant::now(), watches: false, levels: Default::default(), ring: -1 }
    }
}

impl Island {
    /// Begins to listen: for agents, and for the volume.
    pub fn load_busy(&mut self) {
        self.page.words.usual = if self.aside.is_some() { 1 } else { translate::usual() };
        self.hear();
        self.listen_to_agents();
    }

    /// Listens to the volume from when you want to see it.
    pub fn hear(&mut self) {
        if self.busy.watches || self.aside.is_some() || !self.page.set.on(Item::Hud) { return; }
        self.busy.watches = true;
        let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        let levels = self.busy.levels.clone();
        watch::start(move |l| { levels.lock().unwrap().push(l); unsafe { let _ = PostThreadMessageW(thread, HEARD, WPARAM(0), LPARAM(0)); } });
    }
    pub fn take_heard(&mut self) -> Result<()> { let all = std::mem::take(&mut *self.busy.levels.lock().unwrap()); match all.last() { Some(l) => self.heard(*l), None => Ok(()) } }

    fn listen_to_agents(&mut self) {
        let Some(port) = self.busy.port.filter(|_| self.busy.line.is_none()) else { return };
        let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        self.busy.line = Listener::start(port, move || unsafe { let _ = PostThreadMessageW(thread, SAID, WPARAM(0), LPARAM(0)); });
        self.page.agents.deaf = self.busy.line.is_none();
    }

    /// What agents reported.
    pub fn take_said(&mut self) -> Result<()> {
        let mut all = vec![];
        while let Some(s) = self.busy.line.as_ref().and_then(|l| l.next()) { all.push(s); }
        let (now, mut done) = (when::utc(), None);
        for s in all {
            match s {
                Said::Event { agent, body } => if self.page.agents.apply(&agent, &body, now).is_some_and(|d| d.1 >= 4.0) { done = Some(Agents::id(&body, &agent)); },
                Said::Ask { agent, body, question, line } => { self.page.agents.ask(&agent, &body, question, line, now); }
                Said::Job(body) => { if let Some(e) = self.report(&body) { self.ended(e)?; } self.show_work()?; }
                Said::Gone(key) => self.page.agents.asks.retain(|a| a.line.key != key),
            }
        }
        if let Some(id) = done { self.peek(Passing::Done(id), 4.5)?; }
        self.aim();
        self.agents_again()
    }
    fn agents_again(&mut self) -> Result<()> { if let Some(f) = &self.canvas.fonts { self.page.agents.list = self.page.agents.list.min(asks::furthest(f, &self.page.agents)); } self.again(Tab::Agents, asks::LIST) }

    /// What agents ask comes on the closed island by itself. Where you could not see it, they ask in their own window.
    pub fn sort_asks(&mut self) {
        if self.gone || self.page.roll.on { self.page.agents.let_all_go(); }
        if self.page.agents.settle() && !self.open && !self.page.roll.on { self.point(None); (self.held, self.page.press, self.opens) = (None, None, None); }
        let quiz = self.page.front() == Front::Quiz;
        if self.typing() == Some(Spot::Own) && !quiz { self.type_here(None); }
        if quiz && self.page.agents.shown.as_ref().is_some_and(|s| s.high == 0.0) {
            self.need_fonts();
            if let (Some(f), Some(s)) = (&self.canvas.fonts, &mut self.page.agents.shown) { s.high = asks::high(f, s); }
        }
    }

    /// The page with the agents comes on show.
    pub fn look_at_agents(&mut self) { if self.page.tab == Tab::Agents { self.page.agents.links = self.busy.hooks.look(); } }

    fn connect(&mut self, what: Spot) {
        let (l, h) = (self.page.agents.links, &self.busy.hooks);
        let r = match what {
            Spot::LinkClaude => h.claude(!l.claude, l.asks, l.questions),
            Spot::LinkQuestions => h.claude(true, l.asks, !l.questions),
            Spot::LinkAsks => h.claude(true, !l.asks, l.questions),
            Spot::LinkCodex => h.codex(!l.codex, l.codex_asks),
            _ => h.codex(true, !l.codex_asks),
        };
        let a = &mut self.page.agents;
        (a.setup, a.problem) = (true, r.err());
        a.links = self.busy.hooks.look();
        if a.problem.is_some() { if let Some(f) = &self.canvas.fonts { a.list = asks::furthest(f, a); } }
    }

    // -------------------------------------------------------- translating

    /// You typed something: it is translated when you rest.
    pub fn typed_words(&mut self) { self.page.words.sends = Some(Instant::now() + TYPED); }

    /// What is on the clipboard now, for translating. For tests it is in clip.txt.
    pub fn copied_words(&self) -> String { if self.jobs.pretends() { self.kept_in.as_ref().and_then(|d| std::fs::read_to_string(d.join("clip.txt")).ok()).unwrap_or_default() } else { String::from_utf16_lossy(&clips::read(self.window, 4000)) } }
    pub fn translate(&mut self) {
        let to = translate::target(&self.page);
        let w = &mut self.page.words;
        (w.sends, w.fine, w.copied) = (None, false, None);
        w.turn += 1;
        let text = w.input.string().trim().to_string();
        if text.is_empty() { w.out.clear(); w.caption.clear(); return; }
        (w.to, w.again, w.caption) = (to, false, "TRANSLATING…".into());
        let turn = w.turn;
        self.live.ask_words(text, to, turn);
    }
    pub fn take_words(&mut self, turn: u32, r: translate::Said) {
        let w = &mut self.page.words;
        if turn != w.turn { return; }
        if let Some(other) = translate::take(w, r) { let text = w.input.string().trim().to_string(); self.live.ask_words(text, other, turn); }
    }

    // -------------------------------------------------------- the teleprompter

    pub fn start_roll(&mut self) -> Result<()> {
        if self.page.note.string().trim().is_empty() {
            // nothing to read yet: go where it is written
            self.set_open(true)?;
            self.show_tab(Tab::Notes);
            self.type_here(Some(Spot::Note));
            return Ok(());
        }
        let note = self.page.note.string();
        self.page.roll.start(&note);
        if self.open { self.set_open(false)?; }
        self.give_way(false)?;
        self.point(None);
        self.aim();
        Ok(())
    }

    // -------------------------------------------------------- what you press

    /// False: it is something else.
    pub fn act_busy(&mut self, spot: Spot) -> Result<bool> {
        let a = &mut self.page.agents;
        let session = |a: &Agents, i: usize| a.listed().get(i).map(|s| s.id.clone());
        match spot {
            Spot::AskLater => a.let_go(),
            Spot::Allow | Spot::Deny => a.allow(spot == Spot::Allow),
            Spot::Option(i) => a.pick(i),
            Spot::Send => a.send(),
            Spot::Before => a.back(),
            Spot::Links => { a.setup ^= true; (a.problem, a.list) = (None, 0.0); }
            Spot::LinkClaude | Spot::LinkQuestions | Spot::LinkAsks | Spot::LinkCodex | Spot::LinkCodexAsks => self.connect(spot),
            Spot::ClearOne(i) => if let Some(id) = session(a, i) { a.all.retain(|s| s.id != id); if let Some(f) = &self.canvas.fonts { a.list = a.list.min(asks::furthest(f, a)); } },
            Spot::Review(_) => self.set_open(false)?,

            Spot::Into(l) => { self.choose(Item::Target, l as i64 + 1); self.page.words.chips = 0.0; self.translate(); }
            Spot::Paste => {
                let t = self.copied_words();
                if !t.trim().is_empty() { self.page.words.input.fill(t.trim()); self.page.words.in_scroll = 0.0; self.translate(); }
            }
            Spot::CopyOut => if self.page.words.fine && !self.page.words.out.text.is_empty() {
                let w = &mut self.page.words;
                if self.jobs.pretends() { self.jobs.log(&format!("copy {}", w.out.string())); } else { clips::write(self.window, &w.out.text); self.own_copy = unsafe { GetClipboardSequenceNumber() }; }
                w.copied = Some(Instant::now());
            },
            Spot::Swap => if let Some(from) = self.page.words.from.filter(|_| self.page.words.fine && !self.page.words.out.text.is_empty()) {
                let text = self.page.words.out.string();
                self.choose(Item::Target, from as i64 + 1);
                let w = &mut self.page.words;
                w.input.fill(&text);
                (w.chips, w.in_scroll) = (0.0, 0.0);
                self.translate();
            },

            Spot::StartRoll => self.start_roll()?,
            Spot::RollClose => { self.page.roll.on = false; self.page.roll.run(false); }
            Spot::RollPlay | Spot::RollText => { let on = !self.page.roll.runs; self.page.roll.run(on); }
            Spot::RollBack => { self.page.roll.y = 0.0; self.page.roll.run(true); }
            Spot::Slower | Spot::Faster => { let v = self.page.set.get(Item::PrompterSpeed) + if spot == Spot::Faster { 6 } else { -6 }; self.choose(Item::PrompterSpeed, v); }
            Spot::Smaller | Spot::Bigger => {
                let v = self.page.set.get(Item::PrompterSize) + if spot == Spot::Bigger { 2 } else { -2 };
                if let Some(f) = &self.canvas.fonts { prompter::letters(f, &mut self.page, v); }
                self.choose(Item::PrompterSize, v);
            }
            Spot::RollHide => { let on = self.page.set.on(Item::Capture); self.choose(Item::Capture, !on as i64); }
            _ => return Ok(false),
        }
        // another question may be higher or lower
        self.aim();
        Ok(true)
    }

    /// The wheel over something that is told. The part to draw again.
    pub fn wheel_told(&mut self, turns: f64, at: (f64, f64)) -> Option<draw::Box> {
        let f = self.canvas.fonts.as_ref()?;
        match self.page.front() {
            Front::Roll => { let y = self.page.roll.y + turns * 30.0; prompter::to(f, &mut self.page, y).then_some(prompter::PART) }
            Front::Ask | Front::Quiz => {
                let a = &mut self.page.agents;
                let (part, most) = asks::rolls(f, a)?;
                if !part.holds(at) { return None; }
                a.stay();
                let to = (a.scroll - turns * 48.0).clamp(0.0, most);
                (std::mem::replace(&mut a.scroll, to) != to).then_some(part)
            }
            _ => None,
        }
    }

    // -------------------------------------------------------- what depends on the time

    /// Returns whether all looks different now, and when to look again.
    pub fn tend_busy(&mut self) -> Result<(bool, Duration)> {
        let mut wait = Duration::from_secs(2);
        let now = Instant::now();
        let left = |at: Instant| at.saturating_duration_since(now).max(Duration::from_millis(1));
        if self.end_peek(&mut wait) { return Ok((true, wait)); }

        if self.busy.looked.is_none_or(|t| t.elapsed().as_secs() >= 5) {
            self.busy.looked = Some(now);
            self.listen_to_agents();
            if self.page.agents.prune(when::utc()) { self.aim(); self.agents_again()?; }
        }
        if let Some(t) = self.page.words.sends { if now >= t { self.translate(); self.again(Tab::Translate, translate::OUTPUT)?; } else { wait = wait.min(left(t)); } }
        if let Some(t) = self.page.words.copied { if t.elapsed() >= COPIED { self.page.words.copied = None; self.again(Tab::Translate, translate::OUTPUT)?; } else { wait = wait.min(left(t + COPIED)); } }

        let front = self.page.front();
        if matches!(front, Front::Ask | Front::Quiz) && !self.page.agents.ready() { wait = wait.min(left(self.page.agents.armed)); }
        if front == Front::Roll {
            let roll = &self.page.roll;
            if let Some(t) = roll.starts { wait = wait.min(left(t)); }
            if roll.runs || roll.starts.is_some_and(|t| now >= t) {
                if self.busy.rolled.elapsed() >= ROLLS - Duration::from_millis(3) {
                    self.busy.rolled = now;
                    let runs = roll.runs;
                    let moved = self.canvas.fonts.as_ref().is_some_and(|f| prompter::step(f, &mut self.page));
                    if runs != self.page.roll.runs { self.whole()?; } else if moved { self.redraw(&[prompter::PART])?; }
                }
                wait = wait.min(ROLLS.saturating_sub(self.busy.rolled.elapsed()).max(Duration::from_millis(1)));
            }
        }
        if front != Front::Closed || self.gone { return Ok((false, wait)); }

        // the sign turns or breathes as long as an agent is at work
        if self.page.shut == Shut::On(front::Mode::Agent) && self.page.set.get(Item::Motion) != 2 {
            if self.busy.beat.elapsed() >= TURNS - Duration::from_millis(4) {
                self.busy.beat = now;
                self.page.beats += 1;
                let r = self.canvas.sign_again(&self.page)?;
                self.canvas.show(self.window, self.at(), Some(r))?;
            }
            wait = wait.min(TURNS.saturating_sub(self.busy.beat.elapsed()).max(Duration::from_millis(1)));
        } else { self.page.beats = 0; }
        if self.page.beside == Some(front::Bubble::On(front::Mode::Timer)) {
            let ring = (timers::ring(&self.page).0 * 55.0 * self.canvas.scale) as i64;
            if std::mem::replace(&mut self.busy.ring, ring) != ring { let r = self.canvas.bubble_again(&self.page, self.width.value, self.height.value)?; self.canvas.show(self.window, self.at(), Some(r))?; }
            wait = wait.min(Duration::from_secs(1));
        }
        Ok((false, wait))
    }

    /// What is asked now, in a word: another word, and it is drawn again.
    pub fn asked(&self) -> String { match self.page.front() { Front::Ask | Front::Quiz => format!("{}{}{}", self.page.agents.shown.as_ref().map_or(0, |s| s.key), self.page.agents.ready(), self.page.agents.may()), _ => String::new() } }

    /// Settles what the closed island says about an agent. It stays while it fades.
    pub fn settle_pill(&mut self) {
        let a = &mut self.page.agents;
        let (s, done) = match (&self.page.peek, self.page.shut) {
            (Some(front::Peek { what: Passing::Done(id), .. }), _) => (a.all.iter().find(|s| s.id == *id).cloned(), true),
            (_, Shut::On(front::Mode::Agent)) => (a.primary().cloned(), false),
            _ => return,
        };
        if let Some(s) = s { a.pill = Some(agents::Pill { s, active: a.active(), done }); }
    }
}

/// For tests: a level from a file.
pub fn pretend_level(kind: &str, rest: &str) -> Level { let mut n = rest.split_whitespace().filter_map(|w| w.parse::<f64>().ok()); let v = n.next().unwrap_or(0.0); if kind == "bright" { Level::Bright(v) } else { Level::Volume(v, n.next().unwrap_or(0.0) > 0.0) } }

