//! What other programs may ask of the island: the Start menu to open it, the installer to quit, the uninstaller to let go of the coding agents.
//! The names are those of the C# island, so that either installer can replace either island.

use crate::hooks::Hooks;
use std::path::PathBuf;
use windows::core::{Result, HSTRING};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};

/// 0: open, 1: quit.
pub const ASKED: u32 = WM_APP + 19;

/// A test copy has names of its own, or none at all.
pub fn base(test: bool) -> Option<String> { std::env::var("SKERRY_SIGNAL").ok().or_else(|| (!test).then(|| "DynamicIslandForWindows".into())) }

fn event(base: &str, name: &str) -> Result<windows::Win32::Foundation::HANDLE> { unsafe { CreateEventW(None, false, false, &HSTRING::from(format!("{base}.{name}"))) } }

/// False when one runs already: that one is asked to open. The claim holds until this program ends.
pub fn alone(base: &str) -> Result<bool> {
    unsafe {
        CreateMutexW(None, true, &HSTRING::from(format!("{base}.SingleInstance")))?;
        if GetLastError() != ERROR_ALREADY_EXISTS { return Ok(true); }
        SetEvent(event(base, "Open")?)?;
        Ok(false)
    }
}

/// Passes on what is asked, for as long as the island runs.
pub fn listen(base: &str, thread: u32) {
    let Ok(all) = ["Open", "Quit"].iter().map(|n| event(base, n).map(|h| h.0 as usize)).collect::<Result<Vec<_>>>() else { return };
    let _ = std::thread::Builder::new().name("signals".into()).stack_size(64 << 10).spawn(move || unsafe {
        let all: Vec<_> = all.into_iter().map(|h| windows::Win32::Foundation::HANDLE(h as _)).collect();
        loop {
            let n = WaitForMultipleObjects(&all, false, INFINITE).0.wrapping_sub(WAIT_OBJECT_0.0);
            if n > 1 || PostThreadMessageW(thread, ASKED, WPARAM(n as usize), LPARAM(0)).is_err() { return; }
        }
    });
}

/// Nothing of ours stays behind in Claude Code's or Codex' settings.
pub fn disconnect(pretend: Option<PathBuf>) -> bool {
    let h = Hooks::new(pretend);
    let l = h.look();
    let a = if l.claude || l.asks || l.questions { h.claude(false, false, false) } else { Ok(()) };
    let b = if l.codex || l.codex_asks { h.codex(false, false) } else { Ok(()) };
    a.is_ok() && b.is_ok()
}

/// Where the island keeps its things. Before it had an installer that folder had another name.
pub fn folder(local: PathBuf) -> PathBuf {
    let (here, before) = (local.join("Skerry"), local.join("Skerry Rust"));
    if !here.exists() && before.exists() && std::fs::rename(&before, &here).is_err() { return before; }
    here
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_from_before_goes_on_under_its_new_name() {
        let d = std::env::temp_dir().join(format!("skerry-folder-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Skerry Rust")).unwrap();
        std::fs::write(d.join("Skerry Rust/notes.txt"), "Mine").unwrap();
        assert_eq!(std::fs::read_to_string(folder(d.clone()).join("notes.txt")).unwrap(), "Mine");
        assert!(!d.join("Skerry Rust").exists());
        // both there: the new one counts, the other is left alone
        std::fs::create_dir_all(d.join("Skerry Rust")).unwrap();
        assert_eq!((folder(d.clone()), d.join("Skerry Rust").exists()), (d.join("Skerry"), true));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn only_one_runs_and_the_second_asks_it_to_open() {
        let base = format!("SkerryTest{}", std::process::id());
        let open = event(&base, "Open").unwrap();
        assert!(alone(&base).unwrap() && !alone(&base).unwrap());
        assert_eq!(unsafe { WaitForSingleObject(open, 0) }, WAIT_OBJECT_0);
    }

    #[test]
    fn letting_go_of_the_agents_leaves_the_rest() {
        let d = std::env::temp_dir().join(format!("skerry-go-{}", std::process::id()));
        std::fs::create_dir_all(d.join(".claude")).unwrap();
        let file = d.join(".claude/settings.json");
        std::fs::write(&file, r#"{"model":"x"}"#).unwrap();
        Hooks::new(Some(d.clone())).claude(true, true, true).unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().contains("47823"));
        assert!(disconnect(Some(d.clone())));
        let t = std::fs::read_to_string(&file).unwrap();
        assert!(!t.contains("47823") && t.contains("\"model\""));
        let _ = std::fs::remove_dir_all(d);
    }
}
