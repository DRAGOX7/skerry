//! Coding agents that report to the island: what each is doing, and what it asks you.

use crate::field::Field;
use crate::hooks::Links;
use crate::json;
use crate::line::Line;
use crate::tree::{quoted, Tree};
use std::time::{Duration, Instant};

pub const PORT: u16 = 47823;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State { Waiting, Working, Done, Idle }

#[derive(Clone, Debug)]
pub struct Session { pub id: String, pub agent: String, pub project: String, pub state: State, pub activity: String, pub prompt: String, start: f64, end: f64, last: f64 }
impl Session {
    pub fn lasts(&self, now: f64) -> f64 { (if self.state == State::Done { self.end } else { now } - self.start).max(0.0) }
    pub fn name(&self) -> &str { if self.project.is_empty() { &self.agent } else { &self.project } }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Item { pub text: String, pub many: bool, pub options: Vec<(String, String)> }
#[derive(Clone)]
pub enum What { /** It wants to do something. `long`: more than can be read here, so it must not be allowed from here. */ May { action: String, detail: String, long: bool }, /** It asks you to choose. */ Choose { items: Vec<Item>, input: Tree } }
pub struct Ask { pub line: Line, pub id: String, pub who: String, pub project: String, pub what: What }

/// What is asked on the closed island now, and how far you are with it. Kept while it fades.
#[derive(Clone)]
pub struct Shown { pub key: u32, pub who: String, pub project: String, pub what: What, /** Which of several questions. */ pub at: usize, pub ticked: Vec<bool>, given: Vec<(String, String)>, /** How high all is. */ pub high: f64 }
impl Shown { pub fn item(&self) -> Option<&Item> { if let What::Choose { items, .. } = &self.what { items.get(self.at) } else { None } } }

pub struct Agents {
    pub all: Vec<Session>,
    pub asks: Vec<Ask>,
    pub shown: Option<Shown>,
    pub armed: Instant,
    pub scroll: f64,
    /// An answer of your own, and the words of a request.
    pub own: Field,
    pub detail: Field,
    /// Nobody can report: another program has the port.
    pub deaf: bool,
    pub links: Links,
    /// You opened the connections on the page.
    pub setup: bool,
    pub problem: Option<String>,
    pub list: f64,
    /// What the closed island said last. Kept while it fades.
    pub pill: Option<Pill>,
}
#[derive(Clone)]
pub struct Pill { pub s: Session, pub active: usize, pub done: bool }

impl Default for Agents { fn default() -> Self { Self { all: vec![], asks: vec![], shown: None, armed: Instant::now(), scroll: 0.0, own: Field::sized(2000, false), detail: Field::sized(9000, true), deaf: false, links: Links::default(), setup: false, problem: None, list: 0.0, pill: None } } }

const ALLOW: &str = r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#;
const DENY: &str = r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":"The user denied this from the Dynamic Island."}}}"#;
const LONG: usize = 6000;

fn text(b: &[u8], name: &str) -> Option<String> { json::at(b, &[name]).and_then(json::text) }

/// Words on one line, without the marks of written code.
pub fn one_line(s: &str, most: usize) -> String {
    let s = s.split(['\r', '\n', '\t']).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ").trim().replace("**", "").replace('`', "");
    if s.chars().count() > most { s.chars().take(most).collect::<String>().trim_end().to_string() + "…" } else { s }
}

fn last_part(path: &str) -> &str { let p = path.trim_end_matches(['\\', '/']); let n = p.rsplit(['\\', '/']).next().unwrap_or(p); if n.is_empty() { path } else { n } }

fn pretty(agent: &str) -> String {
    match agent.to_lowercase().as_str() { "claude" | "claude-code" => "Claude".into(), "" => "Agent".into(), _ => { let mut c = agent.chars(); c.next().unwrap().to_uppercase().collect::<String>() + c.as_str() } }
}

/// What a tool does, in a few words.
fn doing(tool: &str, input: &[u8]) -> String {
    let file = |key: &str| text(input, key).map(|p| p.rsplit(['\\', '/']).next().unwrap().to_string()).filter(|n| !n.is_empty()).unwrap_or("a file".into());
    let of = |key: &str, most| one_line(&text(input, key).unwrap_or_default(), most);
    match tool {
        "AskUserQuestion" => "Asking you something".into(),
        "apply_patch" => "Editing files".into(),
        "Edit" | "MultiEdit" | "Write" => format!("Editing {}", file("file_path")),
        "NotebookEdit" => format!("Editing {}", file("notebook_path")),
        "Read" => format!("Reading {}", file("file_path")),
        "Bash" | "PowerShell" => text(input, "description").filter(|d| !d.is_empty()).map_or_else(|| format!("Running {}", of("command", 48)), |d| one_line(&d, 120)),
        "Grep" => format!("Searching for {}", of("pattern", 40)),
        "Glob" => format!("Finding {}", of("pattern", 40)),
        "WebFetch" => "Reading a web page".into(),
        "WebSearch" => "Searching the web".into(),
        "Task" | "Agent" => "Running a subagent".into(),
        "TodoWrite" => "Updating the plan".into(),
        t => format!("Using {}", if t.starts_with("mcp__") { t.split("__").nth(1).unwrap_or("").replace('-', " ") } else { t.into() }),
    }
}

/// Spells out what could not be seen, such as the signs that turn words around: what you read is what would run.
pub fn reveal(s: &str) -> String {
    let hidden = |c: char| !matches!(c, '\n' | '\t') && (c.is_control() || matches!(c as u32, 0xAD | 0x600..=0x605 | 0x61C | 0x6DD | 0x70F | 0x890 | 0x891 | 0x8E2 | 0x180E | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F | 0xE000..=0xF8FF | 0xF0000..=0x10FFFF));
    let mut out = String::with_capacity(s.len());
    for c in s.replace("\r\n", "\n").chars() { if hidden(c) { out += &format!("[U+{:04X}]", c as u32); } else { out.push(c); } }
    out
}

/// What it wants to do, and all of it that you have to read.
fn wants(tool: &str, input: &[u8]) -> What {
    let raw = || String::from_utf8_lossy(input).into_owned();
    let of = |k: &str| text(input, k);
    let file = of("file_path").or(of("notebook_path")).unwrap_or_default();
    let (action, detail) = match tool {
        "apply_patch" => ("edit files".into(), of("command").unwrap_or_else(raw)),
        "Bash" | "PowerShell" => ("run a command".into(), of("command").unwrap_or_else(raw)),
        "Write" => ("write a file".into(), format!("{file}\n\n{}", of("content").unwrap_or_default())),
        "Edit" => ("edit a file".into(), format!("{file}\n\nReplace:\n{}\n\nWith:\n{}", of("old_string").unwrap_or_default(), of("new_string").unwrap_or_default())),
        "Read" => ("read a file".into(), file),
        "WebFetch" => ("open a web page".into(), of("url").unwrap_or_else(raw)),
        "WebSearch" => ("search the web".into(), of("query").unwrap_or_else(raw)),
        t => (format!("use {}", t.strip_prefix("mcp__").map_or(t.to_string(), |t| t.split("__").collect::<Vec<_>>().join(" · "))), Tree::read(&raw(), false).map_or_else(raw, |t| t.pretty("\n"))),
    };
    let detail = reveal(detail.trim());
    let long = detail.encode_utf16().count() > LONG;
    What::May { action, detail: if long { String::from_utf16_lossy(&detail.encode_utf16().take(LONG).collect::<Vec<_>>()) + "\n…" } else if detail.is_empty() { tool.into() } else { detail }, long }
}

/// Nothing: it has a shape the island doesn't know.
fn questions(input: Tree) -> Option<What> {
    let Some(Tree::List(list)) = input.get("questions") else { return None };
    let mut items: Vec<Item> = vec![];
    for q in list {
        let text = q.text("question").filter(|t| !t.is_empty())?;
        let options: Vec<_> = q.list("options").iter().filter_map(|o| Some((o.text("label").filter(|l| !l.is_empty())?.to_string(), o.text("description").unwrap_or("").to_string()))).collect();
        // answers go by the question's own words, so two alike cannot be told apart
        if options.is_empty() || items.iter().any(|i| i.text == text) { return None; }
        items.push(Item { text: text.into(), many: q.get("multiSelect") == Some(&Tree::Plain("true".into())), options });
    }
    (1..=8).contains(&items.len()).then_some(What::Choose { items, input })
}

impl Agents {
    /// Those that need you first, then those at work; the newest first among them.
    pub fn listed(&self) -> Vec<&Session> { let mut v: Vec<_> = self.all.iter().collect(); v.sort_by(|a, b| (a.state as u8).cmp(&(b.state as u8)).then(b.last.total_cmp(&a.last))); v }
    pub fn primary(&self) -> Option<&Session> { self.listed().into_iter().find(|s| matches!(s.state, State::Working | State::Waiting)) }
    pub fn active(&self) -> usize { self.all.iter().filter(|s| matches!(s.state, State::Working | State::Waiting)).count() }

    pub fn id(body: &[u8], agent: &str) -> String { text(body, "session_id").or(text(body, "session")).unwrap_or(agent.into()) }

    /// Takes in what one reports. Returns it when it just finished a turn: what it is called, and how long that took.
    pub fn apply(&mut self, agent: &str, body: &[u8], now: f64) -> Option<(String, f64)> {
        if !matches!(body.iter().find(|c| !c.is_ascii_whitespace()), Some(b'{')) { return None; }
        let id = Self::id(body, agent);
        let of = |k: &str| text(body, k);
        let i = self.all.iter().position(|s| s.id == id).unwrap_or_else(|| {
            self.all.push(Session { id: id.clone(), agent: pretty(agent), project: String::new(), state: State::Idle, activity: String::new(), prompt: String::new(), start: now, end: f64::MIN, last: now });
            self.all.len() - 1
        });
        let s = &mut self.all[i];
        if let Some(d) = of("cwd").or(of("project")).filter(|d| !d.is_empty()) { s.project = last_part(&d).into(); }
        s.last = now;
        let before = s.state;
        let event = of("hook_event_name");
        let mut ends = false;
        match event.as_deref() {
            Some("SessionStart") => if s.state != State::Working { (s.state, s.activity) = (State::Idle, "Ready".into()); },
            Some("UserPromptSubmit") => (s.state, s.start, s.prompt, s.activity) = (State::Working, now, one_line(&of("prompt").unwrap_or_default(), 120), "Thinking…".into()),
            Some("PreToolUse") => {
                if s.state != State::Working { s.state = State::Working; if s.end >= s.start { s.start = now; } }
                s.activity = doing(&of("tool_name").unwrap_or("tool".into()), json::at(body, &["tool_input"]).unwrap_or(b"{}"));
            }
            Some("PermissionRequest") => {
                s.state = State::Waiting;
                s.activity = match of("tool_name").as_deref() { Some("AskUserQuestion") => "Has a question for you".into(), t => format!("Wants to use {}", t.unwrap_or("a tool")) };
            }
            Some("PostToolUse") => if s.state == State::Waiting { (s.state, s.activity) = (State::Working, "Thinking…".into()); },
            Some("Notification") => {
                let (kind, says) = (of("notification_type").unwrap_or_default(), one_line(&of("message").unwrap_or_default(), 90));
                if matches!(kind.as_str(), "permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog" | "agent_needs_input") {
                    (s.state, s.activity) = (State::Waiting, if !says.is_empty() { says } else if kind == "permission_prompt" { "Needs your permission".into() } else { "Has a question for you".into() });
                } else if kind == "idle_prompt" && matches!(s.state, State::Working | State::Waiting) {
                    // it sits there while it seemed busy: you stopped it, which nobody reports
                    (s.state, s.end, s.activity) = (State::Done, now, "Waiting for your next prompt".into());
                }
            }
            Some("Stop") => { let last = one_line(&of("last_assistant_message").unwrap_or_default(), 120); (s.state, s.end, s.activity) = (State::Done, now, if last.is_empty() { "Finished".into() } else { last }); }
            Some("SessionEnd") => ends = true,
            Some(_) => {}
            None => {
                let state = of("state").or(of("status")).unwrap_or_default().to_lowercase();
                s.state = match state.as_str() { "working" | "running" | "busy" => State::Working, "waiting" | "input" => State::Waiting, "done" | "finished" | "complete" => State::Done, "idle" | "end" => State::Idle, _ => s.state };
                if s.state == State::Working && !matches!(before, State::Working | State::Waiting) { s.start = now; }
                if s.state == State::Done && before != State::Done { s.end = now; }
                s.activity = one_line(&of("activity").or(of("message")).unwrap_or(s.activity.clone()), 120);
                ends = state == "end";
            }
        }
        let done = (s.state == State::Done && before != State::Done && event.as_deref() != Some("Notification")).then(|| (s.name().to_string(), s.end - s.start));
        if ends { self.all.remove(i); }
        done
    }

    /// It asks you something and holds the line. `question`: it came where only questions come. False: it is let go.
    pub fn ask(&mut self, agent: &str, body: &[u8], question: bool, line: Line, now: f64) -> bool {
        let tool = text(body, "tool_name").unwrap_or_default();
        if question && tool != "AskUserQuestion" { return false; }
        self.apply(agent, body, now);
        let input = json::at(body, &["tool_input"]).unwrap_or(b"{}");
        // these ask you to choose, or to read a plan: a plain yes would answer the wrong question
        let what = if question { std::str::from_utf8(input).ok().and_then(|t| Tree::read(t, false)).and_then(questions) } else if matches!(tool.as_str(), "" | "AskUserQuestion" | "ExitPlanMode") || text(body, "session_id").is_none() { None } else { Some(wants(&tool, input)) };
        let id = Self::id(body, agent);
        let (Some(what), Some(s)) = (what, self.all.iter_mut().find(|s| s.id == id)) else { return false };
        if let What::Choose { items, .. } = &what { s.activity = one_line(&items[0].text, 90); }
        self.asks.push(Ask { line, id, who: s.agent.clone(), project: s.project.clone(), what });
        true
    }

    /// What comes first: a permission, then a question.
    pub fn first(&self) -> Option<&Ask> { self.asks.iter().find(|a| matches!(a.what, What::May { .. })).or(self.asks.first()) }
    pub fn may(&self) -> usize { self.asks.iter().filter(|a| matches!(a.what, What::May { .. })).count() }
    pub fn asked_by(&self, id: &str) -> Option<&Ask> { self.asks.iter().filter(|a| a.id == id).min_by_key(|a| matches!(a.what, What::May { .. })) }

    /// Settles what is asked now. True when it is another one.
    pub fn settle(&mut self) -> bool {
        let Some(a) = self.first() else { return false };
        if self.shown.as_ref().is_some_and(|s| s.key == a.line.key) { return false; }
        let s = Shown { key: a.line.key, who: a.who.clone(), project: a.project.clone(), what: a.what.clone(), at: 0, ticked: vec![], given: vec![], high: 0.0 };
        if let What::May { detail, .. } = &s.what { self.detail.fill(detail); self.detail.go(0, false); }
        self.shown = Some(s);
        self.turn(0);
        self.arm(700);
        true
    }
    /// It can appear under a pointer that is already clicking: a moment passes before a click counts.
    pub fn arm(&mut self, ms: u64) { self.armed = Instant::now() + Duration::from_millis(ms); }
    pub fn ready(&self) -> bool { Instant::now() >= self.armed }

    /// To this one of the questions.
    fn turn(&mut self, at: usize) {
        self.scroll = 0.0;
        self.own.clear();
        if let Some(s) = &mut self.shown { s.at = at; (s.ticked, s.high) = (vec![false; s.item().map_or(0, |i| i.options.len())], 0.0); }
    }
    pub fn back(&mut self) { if let Some(s) = &self.shown { let at = s.at.saturating_sub(1); self.turn(at); self.arm(250); } }

    fn line(&self) -> Option<&Line> { let k = self.shown.as_ref()?.key; self.asks.iter().find(|a| a.line.key == k).map(|a| &a.line) }
    pub fn stay(&self) { if let Some(l) = self.line() { l.stay(); } }
    pub fn let_go(&self) { if let Some(l) = self.line() { l.release(); } }
    pub fn let_all_go(&self) { for a in &self.asks { a.line.release(); } }

    fn carries_on(&mut self, says: &str) {
        let Some(id) = self.shown.as_ref().and_then(|s| self.asks.iter().find(|a| a.line.key == s.key)).map(|a| a.id.clone()) else { return };
        if let Some(s) = self.all.iter_mut().find(|s| s.id == id && s.state == State::Waiting) { (s.state, s.activity) = (State::Working, says.into()); }
    }
    pub fn allow(&mut self, yes: bool) {
        let Some(Shown { what: What::May { long, .. }, .. }) = &self.shown else { return };
        if !self.ready() || yes && *long { return; }
        if let Some(l) = self.line() { l.answer(if yes { ALLOW } else { DENY }.into()); }
        self.carries_on(if yes { "Allowed. Carrying on…" } else { "Denied. Carrying on…" });
    }

    /// You clicked one of the choices.
    pub fn pick(&mut self, n: usize) {
        if !self.ready() { return; }
        let Some(s) = &mut self.shown else { return };
        let Some((label, many)) = s.item().and_then(|i| Some((i.options.get(n)?.0.clone(), i.many))) else { return };
        if many { s.ticked[n] ^= true; } else { self.give(label); }
    }
    pub fn can_send(&self) -> bool { !self.own.string().trim().is_empty() || self.shown.as_ref().is_some_and(|s| s.ticked.contains(&true)) }
    /// Sends what you ticked, as it was listed, and what you typed.
    pub fn send(&mut self) {
        if !self.ready() || !self.can_send() { return; }
        let Some(s) = &self.shown else { return };
        let mut all: Vec<String> = s.item().map_or(vec![], |i| i.options.iter().zip(&s.ticked).filter(|o| *o.1).map(|o| o.0.0.clone()).collect());
        let own = self.own.string().trim().to_string();
        if !own.is_empty() { all.push(own); }
        self.give(all.join(", "));
    }
    fn give(&mut self, answer: String) {
        let Some(s) = &mut self.shown else { return };
        let (Some(q), What::Choose { items, input }) = (s.item().map(|i| i.text.clone()), &s.what) else { return };
        let (at, n, mut input) = (s.at, items.len(), input.clone());
        s.given.retain(|g| g.0 != q);
        s.given.push((q, answer));
        if at + 1 < n { self.turn(at + 1); return self.arm(250); }
        // it wants everything back that it sent, with the answers
        input.set("answers", Tree::Object(s.given.iter().map(|g| (g.0.clone(), Tree::Words(g.1.clone()))).collect()));
        let json = format!(r#"{{"hookSpecificOutput":{{"hookEventName":{},"decision":{{"behavior":"allow","updatedInput":{}}}}}}}"#, quoted("PermissionRequest"), input.short());
        if let Some(l) = self.line() { l.answer(json); }
        self.carries_on("Got your answer. Carrying on…");
    }

    /// Those that are long done go; those that stopped reporting are no longer at work. True when something changed.
    pub fn prune(&mut self, now: f64) -> bool {
        let n = self.all.len();
        self.all.retain(|s| !(matches!(s.state, State::Done | State::Idle) && now - s.last > 1800.0));
        let mut changed = n != self.all.len();
        for s in &mut self.all {
            let quiet = now - s.last;
            if s.state == State::Waiting && quiet > 7200.0 || s.state == State::Working && quiet > 1200.0 { (s.state, s.activity) = (State::Idle, "No updates".into()); changed = true; }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tell(a: &mut Agents, now: f64, t: &str) -> Option<(String, f64)> { a.apply("claude", t.as_bytes(), now) }
    fn at(a: &Agents) -> (State, &str) { (a.all[0].state, a.all[0].activity.as_str()) }

    #[test]
    fn a_turn_from_beginning_to_end() {
        let mut a = Agents::default();
        tell(&mut a, 0.0, r#"{"hook_event_name":"SessionStart","session_id":"s","cwd":"C:\\x\\tide-tables\\"}"#);
        assert_eq!((at(&a), a.all[0].project.as_str(), a.active()), ((State::Idle, "Ready"), "tide-tables", 0));
        tell(&mut a, 10.0, r#"{"hook_event_name":"UserPromptSubmit","session_id":"s","prompt":"Draw\nthe **curve**"}"#);
        assert_eq!((at(&a), a.all[0].prompt.as_str()), ((State::Working, "Thinking…"), "Draw the curve"));
        for (tool, input, says) in [("Bash", r#"{"command":"npm test"}"#, "Running npm test"), ("Bash", r#"{"command":"x","description":"Runs it"}"#, "Runs it"), ("Edit", r#"{"file_path":"C:\\a\\b.md"}"#, "Editing b.md"), ("Read", "{}", "Reading a file"), ("mcp__my-sea__look", "{}", "Using my sea"), ("Other", "{}", "Using Other")] {
            tell(&mut a, 11.0, &format!(r#"{{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"{tool}","tool_input":{input}}}"#));
            assert_eq!(at(&a), (State::Working, says));
        }
        tell(&mut a, 12.0, r#"{"hook_event_name":"Notification","session_id":"s","notification_type":"permission_prompt","message":""}"#);
        assert_eq!(at(&a), (State::Waiting, "Needs your permission"));
        tell(&mut a, 13.0, r#"{"hook_event_name":"PostToolUse","session_id":"s"}"#);
        assert_eq!(at(&a), (State::Working, "Thinking…"));
        assert_eq!(tell(&mut a, 30.0, r#"{"hook_event_name":"Stop","session_id":"s","last_assistant_message":"All `done`"}"#), Some(("tide-tables".into(), 20.0)));
        assert_eq!((at(&a), a.all[0].lasts(99.0)), ((State::Done, "All done"), 20.0));
        assert_eq!(tell(&mut a, 31.0, r#"{"hook_event_name":"Stop","session_id":"s"}"#), None);
        tell(&mut a, 32.0, r#"{"hook_event_name":"SessionEnd","session_id":"s"}"#);
        assert!(a.all.is_empty());
    }

    #[test]
    fn any_tool_can_report() {
        let mut a = Agents::default();
        a.apply("gemini", br#"{"state":"Running","activity":"Counts"}"#, 1.0);
        a.apply("x", br#"{"status":"waiting","session":"2","project":"boat-log"}"#, 2.0);
        a.apply("y", b"[1]", 2.0);
        a.apply("y", b"nonsense", 2.0);
        assert_eq!(a.listed().iter().map(|s| (s.agent.as_str(), s.name(), s.state)).collect::<Vec<_>>(), [("X", "boat-log", State::Waiting), ("Gemini", "Gemini", State::Working)]);
        assert!(!a.prune(1000.0) && a.prune(1300.0));
        assert_eq!((a.active(), a.all[0].activity.as_str()), (1, "No updates"));
        assert!(a.prune(1900.0) && a.all.len() == 1 && a.prune(8000.0) && a.all[0].state == State::Idle);
        a.apply("x", br#"{"state":"end","session":"2"}"#, 2.0);
        assert!(a.all.is_empty());
    }

    #[test]
    fn what_cannot_be_seen_is_spelled_out() {
        assert_eq!(reveal("a\u{202E}b\u{200B}\r\n\tc\u{E000}\u{7}"), "a[U+202E]b[U+200B]\n\tc[U+E000][U+0007]");
        let What::May { action, detail, long } = wants("Bash", br#"{"command":" rm x "}"#) else { panic!() };
        assert_eq!((action.as_str(), detail.as_str(), long), ("run a command", "rm x", false));
        let big = format!(r#"{{"file_path":"a","content":"{}"}}"#, "x".repeat(7000));
        assert!(matches!(wants("Write", big.as_bytes()), What::May { long: true, .. }));
        assert!(matches!(wants("mcp__a__b", br#"{"n":1}"#), What::May { action, detail, .. } if action == "use a · b" && detail == "{\n  \"n\": 1\n}"));
    }

    const ASKS: &str = r#"{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"One?","header":"h","options":[{"label":"A","description":"d"},{"label":"B"}]},{"question":"Many?","multiSelect":true,"options":[{"label":"N"},{"label":"S"},{"label":"W"}]}]}}"#;

    #[test]
    fn questions_are_gone_through() {
        let mut a = Agents::default();
        assert!(a.ask("claude", ASKS.as_bytes(), true, Line::none(5), 1.0));
        assert_eq!(at(&a), (State::Waiting, "One?"));
        assert!(a.settle() && !a.settle());
        a.pick(1);
        assert_eq!(a.shown.as_ref().unwrap().at, 0, "a click that comes too soon does not count");
        a.armed = Instant::now();
        a.pick(1);
        assert_eq!(a.shown.as_ref().unwrap().at, 1);
        a.armed = Instant::now();
        a.send();
        assert!(!a.can_send());
        a.back();
        a.armed = Instant::now();
        a.pick(0);
        a.armed = Instant::now();
        for i in [2, 0, 1, 1] { a.pick(i); }
        a.own.fill(" mine ");
        a.send();
        assert_eq!(a.shown.as_ref().unwrap().given, [("One?".to_string(), "A".to_string()), ("Many?".into(), "N, W, mine".into())]);
        assert_eq!(at(&a), (State::Working, "Got your answer. Carrying on…"));
    }

    #[test]
    fn only_what_can_be_answered_is_asked() {
        let mut a = Agents::default();
        let may = |tool: &str| format!(r#"{{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"{tool}","tool_input":{{"command":"x"}}}}"#);
        assert!(!a.ask("claude", may("ExitPlanMode").as_bytes(), false, Line::none(1), 1.0) && !a.ask("claude", ASKS.as_bytes(), false, Line::none(1), 1.0) && !a.ask("claude", may("Bash").as_bytes(), true, Line::none(1), 1.0));
        for bad in [r#"{"questions":[]}"#, r#"{"questions":[{"question":"a","options":[]}]}"#, r#"{"questions":[{"question":"a","options":[{"label":"x"}]},{"question":"a","options":[{"label":"x"}]}]}"#, "{}"] { assert!(questions(Tree::read(bad, false).unwrap()).is_none(), "{bad}"); }
        // a permission goes before a question that was there first
        assert!(a.ask("claude", ASKS.as_bytes(), true, Line::none(2), 1.0) && a.ask("claude", may("Bash").as_bytes(), false, Line::none(3), 1.0));
        assert_eq!((a.first().unwrap().line.key, a.may()), (3, 1));
        a.settle();
        a.allow(true);
        assert_eq!(at(&a).1, "Wants to use Bash");
        a.armed = Instant::now();
        a.allow(true);
        assert_eq!(at(&a).1, "Allowed. Carrying on…");
    }
}
