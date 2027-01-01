//! Connects coding agents: adds the island's own lines to Claude Code's settings and to Codex's file of hooks, and takes them out again.
//! Only when you press the button. Everything else in those files stays, and the first time a copy is kept beside them.

use crate::agents::PORT;
use crate::tree::Tree;
use std::path::{Path, PathBuf};

const MARK: &str = "127.0.0.1:47823";
const ASKS: &str = "PermissionRequest";
const CLAUDE: [&str; 7] = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "Notification", "Stop", "SessionEnd"];
const CODEX: [&str; 5] = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "Stop"];

fn url(agent: &str) -> String { format!("http://127.0.0.1:{PORT}/agent/{agent}") }
fn questions() -> String { url("claude") + "/questions" }
fn number(n: u32) -> Tree { Tree::Plain(n.to_string()) }

/// Where the two files are.
#[derive(Clone)]
pub struct Hooks { claude: PathBuf, codex: PathBuf }

/// How it stands with them.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Links { pub claude: bool, pub asks: bool, pub questions: bool, pub codex: bool, pub codex_asks: bool, /** Codex was used on this PC. */ pub codex_there: bool }

fn load(file: &Path, loose: bool, name: &str) -> Result<(Tree, &'static str), String> {
    if !file.exists() { return Ok((Tree::Object(vec![]), "\r\n")); }
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    if text.trim_start_matches('\u{FEFF}').trim().is_empty() { return Ok((Tree::Object(vec![]), "\r\n")); }
    match Tree::read(&text, loose) { Some(t @ Tree::Object(_)) => Ok((t, if text.contains("\r\n") || !text.contains('\n') { "\r\n" } else { "\n" })), _ => Err(format!("{name} can't be read as it is now")) }
}

fn beside(file: &Path, end: &str) -> PathBuf { let mut f = file.as_os_str().to_owned(); f.push(end); f.into() }

fn save(file: &Path, t: &Tree, line: &str, may_go: bool) -> Result<(), String> {
    let (copy, new) = (beside(file, ".dynamicisland.bak"), beside(file, ".tmp"));
    let all = || -> std::io::Result<()> {
        if let Some(d) = file.parent() { std::fs::create_dir_all(d)?; }
        if file.exists() && !copy.exists() { std::fs::copy(file, &copy)?; }
        // it was ours alone
        if may_go && matches!(t, Tree::Object(o) if o.is_empty()) { return if file.exists() { std::fs::remove_file(file) } else { Ok(()) }; }
        std::fs::write(&new, t.pretty(line))?;
        std::fs::rename(&new, file)
    };
    all().map_err(|e| e.to_string())
}

/// Takes out what is ours, and nothing else. `key`: where our address stands.
fn clean(root: &mut Tree, key: &str) {
    let Some(Tree::Object(hooks)) = root.entry("hooks", Tree::Object(vec![])) else { return };
    hooks.retain_mut(|(_, groups)| {
        let Tree::List(groups) = groups else { return true };
        let had = groups.len();
        groups.retain_mut(|g| {
            let Some(Tree::List(all)) = (if g.get("hooks").is_some() { g.entry("hooks", Tree::List(vec![])) } else { None }) else { return true };
            let n = all.len();
            all.retain(|h| !h.text(key).is_some_and(|u| u.contains(MARK)));
            !(all.is_empty() && n > 0)
        });
        !(groups.is_empty() && had > 0)
    });
    let none = hooks.is_empty();
    if none { if let Tree::Object(o) = root { o.retain(|e| e.0 != "hooks"); } }
}

fn add(root: &mut Tree, event: &str, group: Tree) -> Result<(), String> {
    let odd = || "its hooks have a shape the island doesn't know".to_string();
    let list = root.entry("hooks", Tree::Object(vec![])).and_then(|h| h.entry(event, Tree::List(vec![]))).ok_or_else(odd)?;
    let Tree::List(l) = list else { return Err(odd()) };
    l.push(group);
    Ok(())
}

/// One of the hooks of this event goes to this place.
fn has(root: &Tree, event: &str, key: &str, what: &dyn Fn(&str) -> bool) -> bool { root.get("hooks").is_some_and(|h| h.list(event).iter().any(|g| g.list("hooks").iter().any(|h| h.text(key).is_some_and(what)))) }

impl Hooks {
    /// `pretend`: a folder that stands for yours.
    pub fn new(pretend: Option<PathBuf>) -> Self {
        let env = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = pretend.clone().or_else(|| env("USERPROFILE")).unwrap_or_default();
        Self { claude: home.join(".claude").join("settings.json"), codex: if pretend.is_none() { env("CODEX_HOME") } else { None }.unwrap_or_else(|| home.join(".codex")).join("hooks.json") }
    }

    fn there(&self) -> bool { self.codex.parent().is_some_and(|d| d.is_dir()) }

    pub fn look(&self) -> Links {
        let mut l = Links { codex_there: self.there(), ..Default::default() };
        if let Ok((t, _)) = load(&self.claude, true, "") {
            l.claude = CLAUDE.iter().any(|e| has(&t, e, "url", &|u| u.contains(MARK)));
            l.asks = has(&t, ASKS, "url", &|u| u == url("claude"));
            l.questions = has(&t, ASKS, "url", &|u| u == questions());
        }
        if let Ok((t, _)) = load(&self.codex, false, "") {
            let ours = |u: &str| u.contains(MARK);
            l.codex = CODEX.iter().any(|e| has(&t, e, "command", &ours));
            l.codex_asks = has(&t, ASKS, "command", &ours);
        }
        l
    }

    /// Connects Claude Code, with or without answering it here, or takes the island out again.
    pub fn claude(&self, on: bool, asks: bool, answers: bool) -> Result<(), String> {
        if !on && !self.claude.exists() { return Ok(()); }
        let (mut t, line) = load(&self.claude, true, "settings.json")?;
        clean(&mut t, "url");
        let hook = |to: String, secs: u32| Tree::List(vec![Tree::object([("type", Tree::words("http")), ("url", Tree::Words(to)), ("timeout", number(secs))])]);
        if on {
            for e in CLAUDE { add(&mut t, e, Tree::object([("hooks", hook(url("claude"), 2))]))?; }
            if asks { add(&mut t, ASKS, Tree::object([("hooks", hook(url("claude"), 60))]))?; } // the island lets go after 50 s
            if answers { add(&mut t, ASKS, Tree::object([("matcher", Tree::words("AskUserQuestion")), ("hooks", hook(questions(), 180))]))?; } // and here before that
        }
        save(&self.claude, &t, line, false)
    }

    /// Codex runs commands. curl comes with Windows; it passes on what Codex says and prints the answer.
    pub fn codex(&self, on: bool, asks: bool) -> Result<(), String> {
        if on && !self.there() { return Err("Codex isn't on this PC yet".into()); }
        if !on && !self.codex.exists() { return Ok(()); }
        let (mut t, line) = load(&self.codex, false, "hooks.json")?;
        clean(&mut t, "command");
        let hook = |wait: u32, secs: u32| Tree::object([("hooks", Tree::List(vec![Tree::object([("type", Tree::words("command")), ("command", Tree::Words(format!("curl.exe -s -m {wait} --data-binary \"@-\" {}", url("codex")))), ("timeout", number(secs))])]))]);
        if on {
            for e in CODEX { add(&mut t, e, hook(2, 5))?; }
            if asks { add(&mut t, ASKS, hook(55, 60))?; }
        }
        save(&self.codex, &t, line, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("skerry-hooks-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); d }

    #[test]
    fn what_was_there_stays() {
        let d = place("claude");
        let h = Hooks::new(Some(d.clone()));
        let file = d.join(".claude/settings.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let old = "{\n  // mine\n  \"model\": \"x\",\n  \"hooks\": {\n    \"Stop\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"say done\" }] }],\n    \"PreToolUse\": []\n  },\n  \"n\": 1.0,\n}\n";
        std::fs::write(&file, old).unwrap();
        assert_eq!(h.look(), Links::default());
        h.claude(true, false, false).unwrap();
        assert_eq!(h.look(), Links { claude: true, ..Default::default() });
        h.claude(true, true, true).unwrap();
        h.claude(true, true, true).unwrap(); // twice is the same as once
        assert_eq!(h.look(), Links { claude: true, asks: true, questions: true, ..Default::default() });
        let t = Tree::read(&std::fs::read_to_string(&file).unwrap(), false).unwrap();
        let hooks = t.get("hooks").unwrap();
        assert_eq!((hooks.list("Stop").len(), hooks.list(ASKS).len(), hooks.list("SessionEnd").len()), (2, 2, 1));
        assert_eq!(hooks.list(ASKS)[1].short(), r#"{"matcher":"AskUserQuestion","hooks":[{"type":"http","url":"http://127.0.0.1:47823/agent/claude/questions","timeout":180}]}"#);
        h.claude(false, false, false).unwrap();
        assert_eq!(h.look(), Links::default());
        assert_eq!(Tree::read(&std::fs::read_to_string(&file).unwrap(), false).unwrap().short(), r#"{"model":"x","hooks":{"Stop":[{"hooks":[{"type":"command","command":"say done"}]}]},"n":1.0}"#); // an empty list that ours were added to goes with them
        assert_eq!(std::fs::read_to_string(beside(&file, ".dynamicisland.bak")).unwrap(), old);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_file_it_cannot_read_is_left_alone() {
        let d = place("broken");
        let h = Hooks::new(Some(d.clone()));
        let file = d.join(".claude/settings.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        for bad in ["{ \"a\": ", "[1]", "{\"hooks\": 5}", "{\"hooks\": {\"Stop\": 3}}"] {
            std::fs::write(&file, bad).unwrap();
            assert!(h.claude(true, true, true).is_err(), "{bad}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), bad);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn codex_has_a_file_of_its_own() {
        let d = place("codex");
        let h = Hooks::new(Some(d.clone()));
        assert!(!h.look().codex_there && h.codex(true, false).is_err());
        std::fs::create_dir_all(d.join(".codex")).unwrap();
        h.codex(true, true).unwrap();
        assert_eq!(h.look(), Links { codex: true, codex_asks: true, codex_there: true, ..Default::default() });
        h.codex(true, false).unwrap();
        assert!(!h.look().codex_asks);
        h.codex(false, false).unwrap();
        assert!(!d.join(".codex/hooks.json").exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
