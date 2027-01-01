//! Downloads: a browser writes to a .crdownload or .part file in the Downloads folder, and gives it its name when it is done. Only the
//! names are watched. No file is opened.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{Result, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::{CancelIo, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, ResetEvent, SetEvent, WaitForMultipleObjects, INFINITE};

/// Your own Downloads folder.
pub fn folder() -> Option<String> { unsafe {
    use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
    let s = p.to_string().ok();
    windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
    s
} }

const PARTIAL: [&str; 5] = ["crdownload", "part", "partial", "opdownload", "download"];
fn partial(name: &str) -> bool { Path::new(name).extension().is_some_and(|e| PARTIAL.iter().any(|p| e.eq_ignore_ascii_case(p))) }

#[derive(Clone, PartialEq, Debug)]
pub enum News { Came(String), Left(String), Renamed(String, String) }

/// What is on its way, and since when.
#[derive(Default)]
pub struct Loads(Vec<(String, Instant)>);

/// Over in less than this: not worth showing.
const LASTS: Duration = Duration::from_secs(1);

impl Loads {
    /// Returns the file that just arrived.
    pub fn take(&mut self, n: News) -> Option<String> {
        let mut drop = |p: &str| { let n = self.0.len(); self.0.retain(|a| a.0 != p); self.0.len() != n };
        match n {
            News::Came(p) => if partial(&p) { drop(&p); self.0.push((p, Instant::now())); },
            News::Left(p) => { drop(&p); }
            News::Renamed(from, to) => {
                let was = drop(&from) || partial(&from);
                // first a made-up name, then the real one with .crdownload
                if partial(&to) { drop(&to); self.0.push((to, Instant::now())); } else if was { return Some(to); }
            }
        }
        None
    }

    /// The newest that is still coming: its name, and how much of it is here. Chrome hides the name until it trusts the file.
    pub fn now(&mut self) -> Option<(String, u64)> {
        let i = (0..self.0.len()).filter(|&i| self.0[i].1.elapsed() >= LASTS).max_by_key(|&i| self.0[i].1)?;
        let Ok(size) = std::fs::metadata(&self.0[i].0).map(|m| m.len()) else { self.0.remove(i); return None };
        let name = Path::new(&self.0[i].0).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        Some((if name.to_lowercase().starts_with("unconfirmed ") { "Downloading".into() } else { name }, size))
    }
    pub fn many(&self) -> usize { self.0.len() }
    /// When one of them will have lasted long enough.
    pub fn soon(&self) -> Option<Duration> { self.0.iter().filter_map(|a| LASTS.checked_sub(a.1.elapsed())).min() }
}

/// Something Windows signals, and that closes itself.
pub struct Bell(pub HANDLE);
unsafe impl Send for Bell {}
unsafe impl Sync for Bell {}
impl Bell { pub fn new() -> Result<Self> { unsafe { CreateEventW(None, true, false, None).map(Self) } } pub fn ring(&self) { unsafe { let _ = SetEvent(self.0); } } }
impl Drop for Bell { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }

/// Ends its thread when it goes.
pub struct Watch(pub Arc<Bell>);
impl Drop for Watch { fn drop(&mut self) { self.0.ring(); } }

/// Tells every name that comes, goes or changes in this folder.
pub fn watch(folder: &str, tell: impl Fn(News) + Send + 'static) -> Option<Watch> {
    let stop = Arc::new(Bell::new().ok()?);
    let (end, folder) = (stop.clone(), folder.to_string());
    let dir = unsafe { CreateFileW(&HSTRING::from(&folder), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED, None) }.ok()?;
    let dir = Bell(dir); // closes the same way
    let (on, listens) = std::sync::mpsc::channel();
    std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let dir = dir; let _ = follow(&dir, &folder, &end, &tell, on); }).ok()?;
    let _ = listens.recv_timeout(Duration::from_secs(1)); // what comes from here on is not missed
    Some(Watch(stop))
}

fn follow(dir: &Bell, folder: &str, stop: &Bell, tell: &dyn Fn(News), on: std::sync::mpsc::Sender<()>) -> Result<()> { unsafe {
    let ready = Bell::new()?;
    let mut room = vec![0u32; 4096];
    let mut from = None;
    loop {
        let _ = ResetEvent(ready.0);
        let mut o = OVERLAPPED { hEvent: ready.0, ..Default::default() };
        ReadDirectoryChangesW(dir.0, room.as_mut_ptr() as _, (room.len() * 4) as u32, false, FILE_NOTIFY_CHANGE_FILE_NAME, None, Some(&mut o), None)?;
        let _ = on.send(());
        let ended = WaitForMultipleObjects(&[stop.0, ready.0], false, INFINITE) != WAIT_EVENT(1);
        if ended { let _ = CancelIo(dir.0); }
        let mut n = 0;
        let got = GetOverlappedResult(dir.0, &o, &mut n, true); // the memory stays ours to give back only then
        if ended { return Ok(()); }
        got?;
        let (b, mut at) = (std::slice::from_raw_parts(room.as_ptr() as *const u8, room.len() * 4), 0usize);
        while n > 0 {
            let word = |i: usize| u32::from_le_bytes(b[at + i..at + i + 4].try_into().unwrap());
            let (next, what, long) = (word(0) as usize, FILE_ACTION(word(4)), word(8) as usize);
            let name: Vec<u16> = b[at + 12..at + 12 + long].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let name = format!("{folder}\\{}", String::from_utf16_lossy(&name));
            match what {
                FILE_ACTION_ADDED => tell(News::Came(name)),
                FILE_ACTION_REMOVED => tell(News::Left(name)),
                FILE_ACTION_RENAMED_OLD_NAME => from = Some(name),
                FILE_ACTION_RENAMED_NEW_NAME => if let Some(f) = from.take() { tell(News::Renamed(f, name)); },
                _ => {}
            }
            if next == 0 { break; }
            at += next;
        }
    }
} }

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn a_download_comes_changes_its_name_and_is_done() {
        let d = std::env::temp_dir().join(format!("skerry-loads-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (tell, heard) = channel();
        let w = watch(&d.display().to_string(), move |n| { let _ = tell.send(n); }).unwrap();
        let f = |n: &str| d.join(n);
        std::fs::write(f("notes.txt"), "x").unwrap();
        std::fs::write(f("Unconfirmed 12.crdownload"), "abc").unwrap();
        std::fs::rename(f("Unconfirmed 12.crdownload"), f("a b.zip.crdownload")).unwrap();
        std::fs::rename(f("a b.zip.crdownload"), f("a b.zip")).unwrap();
        std::fs::rename(f("notes.txt"), f("other.txt")).unwrap();
        std::fs::write(f("x.part"), "").unwrap();
        std::fs::remove_file(f("x.part")).unwrap();
        let mut l = Loads::default();
        let (mut done, mut most) = (vec![], 0);
        while let Ok(n) = heard.recv_timeout(Duration::from_millis(400)) { done.extend(l.take(n)); most = most.max(l.many()); }
        assert_eq!((done, most, l.many()), (vec![f("a b.zip").display().to_string()], 1, 0));
        drop(w);
        assert!(heard.recv_timeout(Duration::from_secs(2)).is_err_and(|e| e == std::sync::mpsc::RecvTimeoutError::Disconnected), "its thread has ended");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_one_that_lasts_is_shown() {
        let d = std::env::temp_dir().join(format!("skerry-lasts-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = |n: &str| d.join(n).display().to_string();
        std::fs::write(p("big.iso.part"), vec![0; 2048]).unwrap();
        let mut l = Loads::default();
        l.take(News::Came(p("big.iso.part")));
        assert!(l.now().is_none() && l.soon().is_some());
        l.0[0].1 -= LASTS;
        assert_eq!(l.now(), Some(("big.iso".into(), 2048)));
        l.0.push((p("Unconfirmed 7.crdownload"), Instant::now() - LASTS));
        std::fs::write(p("Unconfirmed 7.crdownload"), "1").unwrap();
        assert_eq!(l.now(), Some(("Downloading".into(), 1)));
        std::fs::remove_dir_all(&d).unwrap();
        assert!(l.now().is_none() && l.many() == 1, "a file that went is forgotten");
    }
}
