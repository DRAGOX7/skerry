//! Files on the shelf: dragged in and out, opened, with their icons. What can take a while is done on threads of its own.

use crate::clips;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use windows::core::{implement, w, Ref, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A small picture, `n` pixels across.
#[derive(Clone)]
pub struct Icon { pub px: Arc<Vec<u8>>, pub n: u32 }

/// What a thread found out.
pub enum Found { Icon(String, Option<Icon>), Gone(Vec<String>), Packed(u64, Option<clips::Picture>), Picked(Option<String>), Opened(bool),
    /// Converting: whose turn, how far, and what came of it.
    Part(u64, f64), Made(u64, std::result::Result<String, &'static str>),
    Share(Shared), /** The firewall lets phones in. */ Wall(Option<bool>),
    /// From the screen. Nothing: you changed your mind.
    Text(Option<Option<String>>), Colour(Option<[u8; 3]>),
    /// Another speaker, and whether that worked. Nothing there: it is the only one.
    Heard(Option<(String, Option<bool>)>),
    /// The volume, the brightness and a switch, where they are after a shortcut. Nothing: there is none.
    Louder(Option<f64>), Brighter(Option<f64>), Flipped(crate::switches::Switch, Option<bool>),
    /// For quick search: all apps, that there are more names of files, and the files that fit.
    Apps(Vec<(String, String)>), Names, Files(u32, Vec<crate::search::Hit>) }
pub enum Shared { Pretend, Nothing, Items(String, Vec<crate::share::File>) }

/// `pretend`: opens and changes nothing, and writes down what it was asked to do.
pub struct Jobs { tell: Sender<Found>, found: Receiver<Found>, wake: Arc<dyn Fn() + Send + Sync>, pretend: Option<Option<PathBuf>> }

impl Jobs {
    pub fn new(pretend: Option<Option<PathBuf>>, wake: impl Fn() + Send + Sync + 'static) -> Self { let (tell, found) = channel(); Self { tell, found, wake: Arc::new(wake), pretend } }
    pub fn next(&self) -> Option<Found> { self.found.try_recv().ok() }
    pub fn pretends(&self) -> bool { self.pretend.is_some() }

    fn go(&self, work: impl FnOnce(&dyn Fn(Found)) + Send + 'static) { self.go_in(COINIT_APARTMENTTHREADED, work); }
    /// For what waits for Windows' newer parts: they would wait for this thread, and it for them.
    fn go_free(&self, work: impl FnOnce(&dyn Fn(Found)) + Send + 'static) { self.go_in(COINIT_MULTITHREADED, work); }
    fn go_in(&self, kind: COINIT, work: impl FnOnce(&dyn Fn(Found)) + Send + 'static) {
        let (tell, wake) = (self.tell.clone(), self.wake.clone());
        std::thread::spawn(move || unsafe {
            let ok = CoInitializeEx(None, kind).is_ok();
            work(&|f| { let _ = tell.send(f); wake(); });
            if ok { CoUninitialize(); }
        });
    }

    pub fn log(&self, what: &str) { if let Some(Some(d)) = &self.pretend { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("done.log")) { let _ = writeln!(f, "{what}"); } } }

    pub fn icons(&self, paths: Vec<String>) { if !paths.is_empty() { self.go(move |tell| for p in paths { let i = icon(&p); tell(Found::Icon(p, i)); }); } }

    /// Which of them were deleted, moved or renamed. Files on a drive that is not connected now are not gone.
    pub fn check(&self, paths: Vec<String>) {
        if paths.is_empty() { return; }
        self.go(move |tell| { let gone: Vec<_> = paths.into_iter().filter(|p| gone(p)).collect(); if !gone.is_empty() { tell(Found::Gone(gone)); } });
    }

    pub fn pack(&self, raw: Vec<u8>, turn: u64, n: u32) { self.go(move |tell| tell(Found::Packed(turn, clips::pack(&raw, n)))); }

    /// An app, file, folder, link or settings page.
    pub fn open(&self, target: &str, with: Option<String>, after: Duration) {
        self.log(&format!("open {target}{}", with.as_ref().map_or(String::new(), |w| format!(" {w}"))));
        let (target, pretends) = (target.to_string(), self.pretends());
        self.go(move |tell| {
            std::thread::sleep(after);
            if pretends { return tell(Found::Opened(!target.contains("refuse"))); }
            tell(Found::Opened(launch(&target, with)));
        });
    }

    /// The app that told you something: brings its window, or starts it.
    pub fn app(&self, id: &str) {
        self.log(&format!("app {id}"));
        let (id, pretends) = (id.to_string(), self.pretends());
        self.go(move |tell| { let ok = pretends || bring(&id) || launch("explorer.exe", Some(crate::messages::icon_of(&id))); tell(Found::Opened(ok)); });
    }

    /// Asks you for an app or a file.
    pub fn pick(&self) {
        let pretend = self.pretend.clone();
        self.go(move |tell| tell(Found::Picked(match pretend {
            Some(d) => { std::thread::sleep(Duration::from_millis(600)); d.and_then(|d| std::fs::read_to_string(d.join("pick.txt")).ok()) }
            None => ask().ok(),
        })));
    }

    pub fn convert(&self, path: String, to: &'static str, turn: u64, stop: Arc<std::sync::atomic::AtomicBool>) {
        let (tell, wake) = (self.tell.clone(), self.wake.clone());
        self.go_free(move |done| done(Found::Made(turn, crate::convert::run(&path, to, move |k| { let _ = tell.send(Found::Part(turn, k)); wake(); }, &stop))));
    }

    pub fn share(&self, paths: Vec<String>) {
        self.log(&format!("share {}", paths.join(" ")));
        let pretends = self.pretends();
        self.go_free(move |tell| tell(Found::Share(if pretends { Shared::Pretend } else {
            let title = if let [one] = &paths[..] { clips::name(one).to_string() } else { format!("{} files", paths.len()) };
            crate::share::items(&paths).map_or(Shared::Nothing, |i| Shared::Items(title, i))
        })));
    }

    /// For tests, wall.txt says what the firewall would.
    pub fn wall(&self) {
        let pretend = self.pretend.clone();
        self.go(move |tell| tell(Found::Wall(match pretend { Some(d) => match d.and_then(|d| std::fs::read_to_string(d.join("wall.txt")).ok()).as_deref().map(str::trim) { Some("shut") => Some(false), Some("asks") => None, _ => Some(true) }, None => crate::phone::let_in() })));
    }

    /// You choose text or a colour on the screen. For tests it is a made-up screen, and the text is in screen.txt.
    pub fn screen(&self, colour: bool, after: Duration) {
        use crate::picker::{pick, Picked};
        let pretend = self.pretend.clone();
        self.go_free(move |tell| {
            std::thread::sleep(after);
            tell(match pick(colour, pretend.is_some()) {
                Some(Picked::Colour(c)) => Found::Colour(Some(c)),
                Some(Picked::Area(s)) => Found::Text(Some(match pretend { Some(d) => d.and_then(|d| std::fs::read_to_string(d.join("screen.txt")).ok()), None => crate::read::read(&s) })),
                None if colour => Found::Colour(None),
                None => Found::Text(None),
            });
        });
    }

    pub fn next_output(&self) {
        self.log("next output");
        let pretends = self.pretends();
        self.go(move |tell| tell(Found::Heard(if pretends { Some(("Headphones".into(), Some(true))) } else { crate::volume::next() })));
    }

    pub fn apps(&self) {
        let pretend = self.pretend.clone();
        self.go(move |tell| tell(Found::Apps(match pretend {
            Some(d) => d.and_then(|d| std::fs::read_to_string(d.join("apps.txt")).ok()).unwrap_or_default().lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.into(), b.into())).collect(),
            None => crate::search::apps(),
        })));
    }
    pub fn names(&self, all: Arc<crate::search::Names>, only: Option<PathBuf>) { if !all.fresh() { self.go(move |tell| all.walk(only, &|| tell(Found::Names))); } }
    pub fn look_for(&self, all: Arc<crate::search::Names>, want: crate::search::Want, round: u32) { self.go(move |tell| tell(Found::Files(round, all.find(&want, 7)))); }

    /// A little louder, or quieter when it is below 0. One after the other, so that no step gets lost.
    pub fn louder(&self, by: f64) { self.log(&format!("louder {by:.2}")); let p = self.pretends(); self.go(move |tell| tell(Found::Louder(if p { Some((0.5 + by).clamp(0.0, 1.0)) } else { crate::volume::louder(by) }))); }
    pub fn brighter(&self, by: f64) { self.log(&format!("brighter {by:.2}")); let p = self.pretends(); self.go(move |tell| tell(Found::Brighter(if p { Some((0.5 + by).clamp(0.0, 1.0)) } else { crate::volume::brighter(by) }))); }
    pub fn hush(&self) { self.log("hush"); if !self.pretends() { self.go(|_| crate::volume::hush()); } }
    pub fn flip(&self, s: crate::switches::Switch) { self.log(&format!("flip {s:?}")); let p = self.pretends(); self.go(move |tell| tell(Found::Flipped(s, if p { Some(false) } else { crate::switches::flip(s) }))); }

    /// Drags a file out of the island. Comes back when you let go.
    pub fn drag(&self, window: HWND, path: &str) {
        self.log(&format!("drag {path}"));
        if self.pretends() { return; }
        OUT.with(|o| *o.borrow_mut() = true);
        let _ = unsafe { data(path).and_then(|d| SHDoDragDrop(Some(window), &d, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK)) };
        OUT.with(|o| *o.borrow_mut() = false);
    }
}

/// Never with a message box of Windows: the island says it when this fails.
fn launch(target: &str, with: Option<String>) -> bool {
    let (target, with) = (HSTRING::from(target), with.map(HSTRING::from));
    let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC, lpFile: PCWSTR(target.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default() };
    if let Some(w) = &with { i.lpParameters = PCWSTR(w.as_ptr()); }
    unsafe { ShellExecuteExW(&mut i) }.is_ok()
}

pub fn there(p: &str) -> bool { Path::new(p).exists() }
fn gone(p: &str) -> bool { !there(p) && Path::new(p).ancestors().last().is_some_and(|r| r.is_dir()) }

unsafe fn data(path: &str) -> Result<IDataObject> { unsafe { let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?; i.BindToHandler(None, &BHID_DataObject) } }

fn ask() -> Result<String> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetTitle(w!("Choose an app or file"))?;
        d.SetOptions(d.GetOptions()? | FOS_NODEREFERENCELINKS | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?; // a shortcut stays a shortcut
        if let Ok(f) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_CommonPrograms, KF_FLAG_DEFAULT, None) { let _ = d.SetDefaultFolder(&f); }
        d.Show(None)?;
        let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = name.to_string();
        CoTaskMemFree(Some(name.0 as _));
        Ok(s?)
    }
}

/// Finds a window of this app and puts it in front.
fn bring(id: &str) -> bool {
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    struct Look<'a> { id: &'a str, found: HWND }
    unsafe fn owner(w: HWND) -> Option<String> {
        unsafe {
            if let Ok(s) = SHGetPropertyStoreForWindow::<IPropertyStore>(w) && let Ok(v) = s.GetValue(&PKEY_AppUserModel_ID) { let t = v.to_string(); if !t.is_empty() { return Some(t); } }
            let mut p = 0;
            GetWindowThreadProcessId(w, Some(&mut p));
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p).ok()?;
            let (mut b, mut n) = ([0u16; 256], 256);
            let e = GetApplicationUserModelId(h, &mut n, Some(PWSTR(b.as_mut_ptr())));
            let _ = CloseHandle(h);
            (e == ERROR_SUCCESS && n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
        }
    }
    unsafe extern "system" fn each(w: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let look = &mut *(l.0 as *mut Look);
            if IsWindowVisible(w).as_bool() && GetWindowTextLengthW(w) > 0 && owner(w).is_some_and(|o| o.eq_ignore_ascii_case(look.id)) { look.found = w; return false.into(); }
            true.into()
        }
    }
    let mut look = Look { id, found: HWND::default() };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut look as *mut _ as isize));
        if look.found.is_invalid() { return false; }
        if IsIconic(look.found).as_bool() { let _ = ShowWindow(look.found, SW_RESTORE); }
        SetForegroundWindow(look.found).as_bool()
    }
}

/// The picture of an app that has no file of its own to ask.
fn app_icon(name: &str) -> Option<Icon> {
    const N: i32 = 64;
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(name), None).ok()?;
        let b = f.GetImage(SIZE { cx: N, cy: N }, SIIGBF_ICONONLY).ok()?;
        let mut about = BITMAP::default();
        GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut about as *mut _ as _));
        let n = about.bmWidth.min(about.bmHeight).clamp(1, 256);
        let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: n, biHeight: -n, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u8; (n * n * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let got = GetDIBits(dc, b, 0, n as u32, Some(px.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(b.into());
        if got == 0 { return None; }
        for p in px.chunks_mut(4) { for i in 0..3 { p[i] = p[i].min(p[3]); } }
        Some(Icon { px: Arc::new(px), n: n as u32 })
    }
}

fn icon(path: &str) -> Option<Icon> {
    if path.starts_with("shell:") { return app_icon(path); }
    let path = path.replace('/', "\\"); // Windows finds no icon otherwise
    let mut i = SHFILEINFOW::default();
    // only what such files look like, or a folder: nothing is opened for that
    let (path, kind, like) = match path.strip_prefix("type:") { Some("") => ("folder".into(), windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY, SHGFI_USEFILEATTRIBUTES), Some(e) => (format!("x{e}"), windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL, SHGFI_USEFILEATTRIBUTES), None => (path, Default::default(), Default::default()) };
    unsafe {
        if SHGetFileInfoW(&HSTRING::from(path), kind, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON | like) == 0 || i.hIcon.is_invalid() { return None; }
        let (mut about, mut b) = (ICONINFO::default(), BITMAP::default());
        let n = GetIconInfo(i.hIcon, &mut about).ok().map(|_| {
            GetObjectW(about.hbmMask.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _));
            let _ = DeleteObject(about.hbmMask.into());
            if !about.hbmColor.is_invalid() { let _ = DeleteObject(about.hbmColor.into()); }
            b.bmWidth.clamp(16, 256) as u32
        });
        let px = n.and_then(|n| pixels(i.hIcon, n).map(|px| Icon { px: Arc::new(px), n }));
        let _ = DestroyIcon(i.hIcon);
        px
    }
}

/// An icon drawn `n` pixels across.
pub fn pixels(icon: HICON, n: u32) -> Option<Vec<u8>> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: n as i32, biHeight: -(n as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let px = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok().map(|b| {
            let old = SelectObject(dc, b.into());
            let _ = DrawIconEx(dc, 0, 0, icon, n as i32, n as i32, 0, None, DI_NORMAL);
            let _ = GdiFlush();
            let mut px = std::slice::from_raw_parts(bits as *const u8, (n * n * 4) as usize).to_vec();
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
            // icons from long ago have no see-through of their own
            if px.chunks(4).all(|p| p[3] == 0) { for p in px.chunks_mut(4) { p[3] = 255; } }
            for p in px.chunks_mut(4) { for i in 0..3 { p[i] = p[i].min(p[3]); } }
            px
        });
        let _ = DeleteDC(dc);
        px
    }
}

// ---------------------------------------------------------------- dragged in

#[derive(Clone, PartialEq, Debug)]
pub enum Brought { Words(String), Files(Vec<String>) }
#[derive(Clone, PartialEq, Debug)]
pub enum Drag { Over, Left, Dropped(Brought) }

thread_local! {
    /// What was dragged since the loop last looked. All of this happens on the island's own thread.
    static DRAGS: RefCell<Vec<Drag>> = const { RefCell::new(vec![]) };
    /// The file comes from the island itself.
    static OUT: RefCell<bool> = const { RefCell::new(false) };
}

pub fn dragged() -> Vec<Drag> { DRAGS.with(|d| std::mem::take(&mut *d.borrow_mut())) }

const fn format(cf: CLIPBOARD_FORMAT) -> FORMATETC { FORMATETC { cfFormat: cf.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 } }

fn fits(d: &IDataObject) -> bool { unsafe { d.QueryGetData(&format(CF_HDROP)).is_ok() || d.QueryGetData(&format(CF_UNICODETEXT)).is_ok() } }

fn take(d: &IDataObject) -> Option<Brought> {
    unsafe {
        let get = |cf| d.GetData(&format(cf)).ok();
        let (mut m, files) = match get(CF_HDROP) { Some(m) => (m, true), None => (get(CF_UNICODETEXT)?, false) };
        let h = m.u.hGlobal;
        let b = if files { Brought::Files(clips::files_in(h)) } else { Brought::Words(String::from_utf16_lossy(&clips::words_in(h, usize::MAX))) };
        ReleaseStgMedium(&mut m);
        match &b { Brought::Files(f) => !f.is_empty(), Brought::Words(w) => !w.trim().is_empty() }.then_some(b)
    }
}

#[implement(IDropTarget)]
struct Target { window: HWND, message: u32, fits: std::cell::Cell<bool> }

impl Target {
    fn say(&self, d: Drag) { DRAGS.with(|all| all.borrow_mut().push(d)); unsafe { let _ = PostMessageW(Some(self.window), self.message, WPARAM(0), LPARAM(0)); } }
    fn answer(&self, effect: *mut DROPEFFECT) { unsafe { if !effect.is_null() { *effect = if self.fits.get() { DROPEFFECT_COPY } else { DROPEFFECT_NONE }; } } }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.fits.set(!OUT.with(|o| *o.borrow()) && d.as_ref().is_some_and(fits));
        self.answer(effect);
        if self.fits.get() { self.say(Drag::Over); }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> { self.answer(effect); Ok(()) }
    fn DragLeave(&self) -> Result<()> { if self.fits.replace(false) { self.say(Drag::Left); } Ok(()) }
    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.answer(effect);
        if self.fits.replace(false) { self.say(d.as_ref().and_then(take).map_or(Drag::Left, Drag::Dropped)); }
        Ok(())
    }
}

/// From now on files and words can be dropped on the island. `message` comes whenever something is dragged.
pub fn welcome(window: HWND, message: u32) { let t: IDropTarget = Target { window, message, fits: Default::default() }.into(); unsafe { let _ = RegisterDragDrop(window, &t); } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_can_be_dropped_and_its_own_cannot() {
        unsafe {
            let _ = OleInitialize(None);
            let file = std::env::current_exe().unwrap().display().to_string();
            let d = data(&file).unwrap();
            let t: IDropTarget = Target { window: HWND::default(), message: WM_NULL, fits: Default::default() }.into();
            let (keys, at, mut e) = (MODIFIERKEYS_FLAGS(0), POINTL::default(), DROPEFFECT_MOVE);
            t.DragEnter(&d, keys, at, &mut e).unwrap();
            assert_eq!((e, dragged()), (DROPEFFECT_COPY, vec![Drag::Over]));
            t.DragLeave().unwrap();
            t.DragEnter(&d, keys, at, &mut e).unwrap();
            t.Drop(&d, keys, at, &mut e).unwrap();
            assert_eq!((e, dragged()), (DROPEFFECT_COPY, vec![Drag::Left, Drag::Over, Drag::Dropped(Brought::Files(vec![file]))]));
            OUT.with(|o| *o.borrow_mut() = true);
            t.DragEnter(&d, keys, at, &mut e).unwrap();
            t.Drop(&d, keys, at, &mut e).unwrap();
            assert_eq!((e, dragged()), (DROPEFFECT_NONE, vec![]));
            OUT.with(|o| *o.borrow_mut() = false);
        }
    }

    #[test]
    fn only_what_really_went_away_is_gone() {
        let me = std::env::current_exe().unwrap();
        assert!(!gone(&me.display().to_string()) && !gone(&me.parent().unwrap().display().to_string()));
        assert!(gone(&me.with_file_name("no such file").display().to_string()));
        let far = ('D'..='Z').map(|c| format!("{c}:\\")).find(|r| !Path::new(r).is_dir());
        if let Some(r) = far { assert!(!gone(&(r + "x.txt"))); }
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        assert!(!launch(&me.with_file_name("no such file.txt").display().to_string(), None));
        let i = icon(&me.display().to_string()).unwrap();
        assert!(i.px.len() == (i.n * i.n * 4) as usize && i.px.iter().any(|p| *p > 0));
    }
}
