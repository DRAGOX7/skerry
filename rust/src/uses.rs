//! Which app uses your camera or your microphone now, as Windows itself keeps track of it. The island's own mirror does not count.

use crate::loads::{Bell, Watch};
use std::sync::Arc;
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{ResetEvent, WaitForMultipleObjects, INFINITE};

pub const WINDOWS: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

struct Key(HKEY);
unsafe impl Send for Key {}
impl Drop for Key { fn drop(&mut self) { unsafe { let _ = RegCloseKey(self.0); } } }
impl Key {
    fn open(path: &str) -> Option<Self> { let mut k = HKEY::default(); unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut k) == ERROR_SUCCESS }.then(|| Self(k)) }
    fn names(&self) -> Vec<String> {
        let mut all = vec![];
        loop {
            let (mut b, mut n) = ([0u16; 256], 256);
            if unsafe { RegEnumKeyExW(self.0, all.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) } != ERROR_SUCCESS { return all; }
            all.push(String::from_utf16_lossy(&b[..n as usize]));
        }
    }
    fn time(&self, of: &str, name: PCWSTR) -> Option<u64> {
        let (mut v, mut n) = (0u64, 8u32);
        (unsafe { RegGetValueW(self.0, &HSTRING::from(of), name, RRF_RT_REG_QWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) } == ERROR_SUCCESS).then_some(v)
    }
    /// It has started, and not stopped yet.
    fn uses(&self, app: &str) -> bool { self.time(app, windows::core::w!("LastUsedTimeStop")) == Some(0) && self.time(app, windows::core::w!("LastUsedTimeStart")).is_some_and(|t| t != 0) }
}

fn friendly(s: &str) -> String { let mut c = s.chars(); c.next().map_or("An app".into(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }

/// The app's name. `what` is "webcam" or "microphone".
pub fn user_of(root: &str, what: &str) -> Option<String> {
    let top = format!("{root}\\{what}");
    let all = Key::open(&top)?;
    if let Some(n) = all.names().into_iter().find(|n| n != "NonPackaged" && all.uses(n)) { return Some(friendly(n.split('_').next()?.rsplit('.').next()?)); }
    let plain = Key::open(&(top + r"\NonPackaged"))?;
    let own = std::env::current_exe().map(|p| p.display().to_string().to_lowercase()).unwrap_or_default();
    plain.names().into_iter().filter(|n| n.replace('#', "\\").to_lowercase() != own).find(|n| plain.uses(n)).map(|n| friendly(n.rsplit('#').next().unwrap_or_default().trim_end_matches(".exe").trim_end_matches(".EXE")))
}

/// Who uses the camera and the microphone: once now, and after each change. Between those it sleeps.
pub fn watch(root: &'static str, tell: impl Fn(Option<String>, Option<String>) + Send + 'static) -> Option<Watch> {
    let stop = Arc::new(Bell::new().ok()?);
    let end = stop.clone();
    std::thread::Builder::new().stack_size(64 << 10).spawn(move || unsafe {
        let (Some(k), Ok(b)) = (Key::open(root), Bell::new()) else { return };
        loop {
            // asked for before looking, so that nothing falls between the two
            let _ = ResetEvent(b.0);
            if RegNotifyChangeKeyValue(k.0, true, REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME, Some(b.0), true) != ERROR_SUCCESS { return; }
            tell(user_of(root, "webcam"), user_of(root, "microphone"));
            if WaitForMultipleObjects(&[end.0, b.0], false, INFINITE).0 != 1 { return; }
            // a program that starts writes several values
            if WaitForMultipleObjects(&[end.0], false, 250).0 == 0 { return; }
        }
    }).ok()?;
    Some(Watch(stop))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    fn set(path: &str, name: &str, v: u64) { unsafe { assert!(RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(path), &HSTRING::from(name), REG_QWORD.0, Some(&v as *const _ as _), 8) == ERROR_SUCCESS); } }

    #[test]
    fn names_who_looks_and_who_listens() {
        const ROOT: &str = r"Software\SkerryTestUses";
        let app = |what: &str, name: &str, start: u64, stop: u64| { let p = format!(r"{ROOT}\{what}\{name}"); set(&p, "LastUsedTimeStart", start); set(&p, "LastUsedTimeStop", stop); };
        app("webcam", "Vendor.chatter_8wekyb", 5, 9);
        app("microphone", r"NonPackaged\C:#Program Files#Calls#calls.exe", 5, 0);
        app("microphone", r"NonPackaged\C:#old.exe", 0, 0);
        let (tell, heard) = channel();
        let w = watch(ROOT, move |c, m| { let _ = tell.send((c, m)); }).unwrap();
        let next = || heard.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(next(), (None, Some("Calls".into())));
        app("webcam", "Vendor.chatter_8wekyb", 12, 0);
        assert_eq!(next(), (Some("Chatter".into()), Some("Calls".into())));
        app("microphone", r"NonPackaged\C:#Program Files#Calls#calls.exe", 5, 20);
        assert_eq!(next(), (Some("Chatter".into()), None));
        drop(w);
        unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(ROOT)); }
        assert_eq!(user_of(ROOT, "webcam"), None);
    }
}
