//! Windows' own pop-ups, held back with its Do not disturb. Messages still reach Windows' list, where the island reads them.
//! The switch is Windows', not ours: the island writes down how it stood and puts that back.

use std::path::PathBuf;
use std::sync::{mpsc, OnceLock};
use std::time::Duration;
use windows::core::{interface, IUnknown, IUnknown_Vtbl, Result, GUID, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER};

// The bell in the taskbar uses SOME. It lets through calls and "priority" apps, and Windows counts the Snipping Tool as one without
// listing it. Only ALL keeps those away as well; it leaves alarms.
const OFF: &str = "Microsoft.QuietHoursProfile.Unrestricted";
const SOME: &str = "Microsoft.QuietHoursProfile.PriorityOnly";
const ALL: &str = "Microsoft.QuietHoursProfile.AlarmsOnly";

/// How it stood before the island changed it. While this file is there, the change is ours.
pub const MARK: &str = "quiet.txt";

// Not documented, but it is what the bell in the taskbar uses since Windows 10. Only the first two functions are needed.
const SETTINGS: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
#[interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuietHoursSettings: IUnknown {
    fn get_profile(&self, profile: *mut PWSTR) -> HRESULT;
    fn set_profile(&self, profile: PCWSTR) -> HRESULT;
}

/// On a thread of its own: Windows refuses such calls while it is telling a window that the session ends. None when it doesn't answer.
fn with<T: Send + 'static>(act: impl FnOnce(&IQuietHoursSettings) -> Result<T> + Send + 'static) -> Option<T> {
    let (tell, hear) = mpsc::channel();
    std::thread::Builder::new().name("quiet".into()).stack_size(256 << 10).spawn(move || {
        let r = crate::com::with(|| unsafe { CoCreateInstance::<_, IQuietHoursSettings>(&SETTINGS, None, CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER) }.and_then(|q| act(&q)).ok()).flatten();
        let _ = tell.send(r);
    }).ok()?;
    hear.recv_timeout(Duration::from_secs(2)).ok().flatten()
}

#[derive(Clone)]
pub struct Quiet {
    /// A test copy has a file in place of Windows, or nothing at all.
    pub pretend: Option<Option<PathBuf>>,
    pub kept: Option<PathBuf>,
}

/// For when the session ends: only the window hears of that.
pub static LEAVING: OnceLock<Quiet> = OnceLock::new();

impl Quiet {
    /// None when Windows doesn't say.
    fn level(&self) -> Option<String> {
        match &self.pretend {
            Some(d) => { let t = d.as_ref().and_then(|d| std::fs::read_to_string(d.join("bell.txt")).ok()).unwrap_or(OFF.into()); (t != "none").then_some(t) }
            None => with(|q| unsafe {
                let mut p = PWSTR::null();
                q.get_profile(&mut p).ok()?;
                if p.is_null() { return Ok(String::new()); }
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as _));
                Ok(s)
            }).filter(|s| !s.is_empty()),
        }
    }

    fn put(&self, level: &str) -> bool {
        match &self.pretend {
            Some(None) => return true,
            Some(Some(d)) => if self.level().is_none() || std::fs::write(d.join("bell.txt"), level).is_err() { return false; },
            None => { let l = HSTRING::from(level); if with(move |q| unsafe { q.set_profile(PCWSTR(l.as_ptr())).ok() }).is_none() { return false; } }
        }
        self.level().as_deref() == Some(level)
    }

    fn before(&self) -> Option<String> { std::fs::read_to_string(self.kept.as_ref()?.join(MARK)).ok() }
    fn forget(&self) { if let Some(d) = &self.kept { let _ = std::fs::remove_file(d.join(MARK)); } }

    /// Makes Windows match. False when Windows doesn't let us.
    pub fn apply(&self, want: bool) -> bool {
        let before = self.before();
        if !want {
            let Some(before) = before else { return true };
            // if you chose another level since, yours stays. Still marked as ours when it fails, so the next time tries again
            match self.level() { Some(now) if now != ALL => {} None => return false, _ => if !self.put(if before.is_empty() { OFF } else { &before }) { return false; } }
            self.forget();
            return true;
        }
        let Some(now) = self.level() else { return false };
        if now == ALL { return true; } // already, by you or by us
        if before.is_some() { return self.put(ALL); } // it had slipped back
        // written down first: should this program end half way, the next start knows what to put back
        let Some(d) = &self.kept else { return false };
        crate::store(d, MARK, now);
        if self.before().is_none() { return false; }
        if self.put(ALL) { return true; }
        self.forget();
        false
    }

    /// You turned Do not disturb off in Windows while the island had it on: that is your answer. True when that happened.
    pub fn off_by_you(&self) -> bool {
        if self.before().is_none() { return false; }
        let now = self.level();
        if now.as_deref() == Some(SOME) { self.apply(true); } // off and on again at the bell brings the weaker one back
        if now.as_deref() != Some(OFF) { return false; }
        self.forget();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> (PathBuf, Quiet) {
        let d = std::env::temp_dir().join(format!("skerry-quiet-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        (d.clone(), Quiet { pretend: Some(Some(d.clone())), kept: Some(d) })
    }

    #[test]
    fn it_puts_back_what_was_there() {
        let (d, q) = place("back");
        for was in [OFF, SOME] {
            assert!(q.put(was) && q.apply(true));
            assert_eq!((q.level().as_deref(), q.before().as_deref()), (Some(ALL), Some(was)));
            assert!(q.apply(true) && q.before().as_deref() == Some(was)); // a second start, after one that ended badly
            assert!(q.apply(false));
            assert_eq!((q.level().as_deref(), q.before()), (Some(was), None));
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn what_you_chose_yourself_stays() {
        let (d, q) = place("yours");
        assert!(q.put(ALL) && q.apply(true) && q.before().is_none()); // it was on already
        assert!(q.apply(false) && q.level().as_deref() == Some(ALL));
        assert!(q.put(OFF) && q.apply(true) && !q.off_by_you());
        assert!(q.put(SOME) && !q.off_by_you() && q.level().as_deref() == Some(ALL)); // the bell, off and on
        assert!(q.put(SOME) && q.apply(false) && q.level().as_deref() == Some(SOME));
        assert!(q.put(OFF) && q.apply(true) && q.put(OFF) && q.off_by_you() && !q.off_by_you());
        assert_eq!((q.level().as_deref(), q.before()), (Some(OFF), None));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_windows_without_it_says_no() {
        let (d, q) = place("none");
        std::fs::write(d.join("bell.txt"), "none").unwrap();
        assert!(!q.apply(true) && q.before().is_none() && q.apply(false) && !q.off_by_you());
        std::fs::write(d.join(MARK), OFF).unwrap();
        assert!(!q.apply(false) && q.before().is_some()); // the next time tries again
        let _ = std::fs::remove_dir_all(d);
    }
}
