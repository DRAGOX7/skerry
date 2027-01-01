//! Starting with Windows: an entry of this program under Windows' own list for this user.

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;

const NAME: PCWSTR = w!("DynamicIsland");
pub const WINDOWS: &str = r"Software\Microsoft\Windows\CurrentVersion";

/// `root`: where the list lies. Tests have one of their own, so that they never touch what really starts.
pub struct Startup { run: HSTRING, approved: HSTRING, command: Vec<u16> }

impl Startup {
    pub fn new(root: &str) -> Option<Self> {
        let me = std::env::current_exe().ok()?;
        let command = format!("\"{}\"", me.display()).encode_utf16().chain([0]).collect();
        // Task Manager keeps its own on and off in the second place: first byte odd means off
        Some(Self { run: format!(r"{root}\Run").into(), approved: format!(r"{root}\Explorer\StartupApproved\Run").into(), command })
    }

    /// True only when Windows will really start this copy.
    pub fn on(&self) -> bool {
        let (mut text, mut n) = ([0u16; 1024], 2048u32);
        let there = unsafe { RegGetValueW(HKEY_CURRENT_USER, &self.run, NAME, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr() as _), Some(&mut n)) } == ERROR_SUCCESS;
        let same = there && String::from_utf16_lossy(&text[..(n / 2) as usize]).to_lowercase() == String::from_utf16_lossy(&self.command).to_lowercase();
        let (mut mark, mut n) = ([0u8; 64], 64u32);
        let off = unsafe { RegGetValueW(HKEY_CURRENT_USER, &self.approved, NAME, RRF_RT_REG_BINARY, None, Some(mark.as_mut_ptr() as _), Some(&mut n)) } == ERROR_SUCCESS && mark[0] & 1 == 1;
        same && !off
    }

    pub fn turn(&self, on: bool) {
        unsafe {
            if on { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &self.run, NAME, REG_SZ.0, Some(self.command.as_ptr() as _), self.command.len() as u32 * 2); } else { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &self.run, NAME); }
            // an old "off" from Task Manager would quietly win over this switch
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &self.approved, NAME);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_on_and_off_in_a_list_of_its_own() {
        let root = format!(r"Software\SkerryTest{}", std::process::id());
        let s = Startup::new(&root).unwrap();
        assert!(!s.on());
        s.turn(true);
        assert!(s.on());
        // switched off in Task Manager
        let mark = [3u8, 0, 0, 0];
        unsafe { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &s.approved, NAME, REG_BINARY.0, Some(mark.as_ptr() as _), 4); }
        assert!(!s.on());
        s.turn(true);
        assert!(s.on());
        // the entry of a copy somewhere else is not this one
        let other: Vec<u16> = "\"C:\\Other\\skerry.exe\"\0".encode_utf16().collect();
        unsafe { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &s.run, NAME, REG_SZ.0, Some(other.as_ptr() as _), other.len() as u32 * 2); }
        assert!(!s.on());
        s.turn(true);
        s.turn(false);
        assert!(!s.on());
        unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(root)); }
    }
}
