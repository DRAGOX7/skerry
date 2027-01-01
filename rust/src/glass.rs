//! The Glass look: clear glass. Over the desktop the island softens your desktop picture itself, only a little, so that it can still be
//! made out. What a window or a moving wallpaper shows cannot be read: there Windows blurs it, in a window of its own just under the
//! island, and that blur is let through only in part. With transparency effects off the glass is painted.

use crate::cloth::{Cloth, Cut};
use crate::ghost::window_below;
use crate::page::Front;
use crate::paper::{self, Scene};
use crate::settings::Item;
use crate::skin::{rgb, Skin, LIVE};
use crate::{wardrobe, Island};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// How strong the glass's own colour is, above and below: over a window, and over a wallpaper that moves.
const OVER_WINDOW: (f64, f64) = (152.0 / 255.0, 168.0 / 255.0);
const OVER_DESKTOP: (f64, f64) = (112.0 / 255.0, 128.0 / 255.0);
/// The clear glass, in points: as wide as the widest page.
const CLEAR: (usize, usize) = (880, 520);
const LOOKS: Duration = Duration::from_millis(200);
const ASKS: Duration = Duration::from_secs(30);
/// How long the band of light is on its way.
const SWEEP: f64 = 0.85;

/// The window under the island that shows what is behind it, blurred by Windows, cut to the island's shape. Windows does the
/// drawing; nothing here runs while the island is still.
struct Pane { window: HWND, _comp: Compositor, target: DesktopWindowTarget, root: ContainerVisual, glass: ContainerVisual, frost: SpriteVisual, light: SpriteVisual, shape: CompositionRoundedRectangleGeometry, place: (i32, i32, i32, i32), hit: [i32; 5], seen: f64, shown: bool }

impl Drop for Pane { fn drop(&mut self) { unsafe { let _ = self.target.SetRoot(None); let _ = DestroyWindow(self.window); } } }

impl Pane {
    fn new(hides: bool) -> Result<Self> {
        use windows::System::{DispatcherQueue, DispatcherQueueController};
        thread_local!(static QUEUE: std::cell::RefCell<Option<DispatcherQueueController>> = const { std::cell::RefCell::new(None) }); // kept for the life of the thread
        unsafe {
            if DispatcherQueue::GetForCurrentThread().is_err() {
                let q = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE })?;
                QUEUE.with(|k| *k.borrow_mut() = Some(q));
            }
            let me = GetModuleHandleW(None)?;
            let class = WNDCLASSW { lpfnWndProc: Some(crate::air::still), hInstance: me.into(), lpszClassName: w!("SkerryGlass"), ..Default::default() };
            RegisterClassW(&class);
            let window = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, class.lpszClassName, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(me.into()), None)?;
            let on = 1i32;
            for a in [17, 33] { let _ = DwmSetWindowAttribute(window, DWMWINDOWATTRIBUTE(a), &on as *const _ as _, 4); } // it may use what is behind it; square corners
            if hides { let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE); }
            let made = (|| -> Result<Self> {
                let comp = Compositor::new()?;
                let target = comp.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(window, false)?;
                let root = comp.CreateContainerVisual()?;
                target.SetRoot(&root)?;
                // two sheets of the same blur, one of them see-through from the start: changing that on a sheet which is already on
                // the screen leaves the part below its old height without any blur
                let glass = comp.CreateContainerVisual()?;
                let (frost, light) = (comp.CreateSpriteVisual()?, comp.CreateSpriteVisual()?);
                let blur = comp.CreateHostBackdropBrush()?;
                for s in [&frost, &light] { s.SetBrush(&blur)?; s.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?; glass.Children()?.InsertAtTop(s)?; }
                light.SetOpacity(0.6)?;
                light.SetIsVisible(false)?;
                let shape = comp.CreateRoundedRectangleGeometry()?;
                glass.SetClip(&comp.CreateGeometricClipWithGeometry(&shape)?)?;
                root.Children()?.InsertAtTop(&glass)?;
                Ok(Self { window, _comp: comp, target, root, glass, frost, light, shape, place: (0, 0, 0, 0), hit: [0; 5], seen: 1.0, shown: false })
            })();
            if made.is_err() { let _ = DestroyWindow(window); }
            made
        }
    }

    /// Just under the island, where its window is.
    fn put(&mut self, island: HWND, place: (i32, i32, i32, i32), show: bool) {
        unsafe {
            if !show { if self.shown { self.shown = false; let _ = ShowWindow(self.window, SW_HIDE); } return; }
            let same = std::mem::replace(&mut self.place, place) == place;
            if same && self.shown && GetWindow(island, GW_HWNDNEXT).is_ok_and(|n| n == self.window) { return; }
            let _ = SetWindowPos(self.window, Some(island), place.0, place.1, place.2, place.3, SWP_NOACTIVATE | SWP_NOOWNERZORDER | if same { SWP_NOMOVE | SWP_NOSIZE } else { Default::default() } | if self.shown { Default::default() } else { SWP_SHOWWINDOW });
            self.shown = true;
        }
    }

    /// The island's body in pixels of the window, and how round its corners are.
    fn cut(&mut self, (x, y, w, h): (f64, f64, f64, f64), round: f64) -> Result<()> {
        if w < 1.0 || h < 1.0 { return self.glass.SetIsVisible(false); }
        let round = round.min(w.min(h) / 2.0);
        let d = (round * 2.0).ceil() as i32 + 2;
        // clicks: only the island's shape, a pixel wider so that its smooth edge is never cut
        let hit = [x.floor() as i32 - 1, y.floor() as i32 - 1, (x + w).ceil() as i32 + 2, (y + h).ceil() as i32 + 2, d];
        self.glass.SetIsVisible(true)?;
        self.glass.SetOffset(Vector3 { X: x as f32, Y: y as f32, Z: 0.0 })?;
        let size = Vector2 { X: w as f32, Y: h as f32 };
        self.glass.SetSize(size)?;
        self.shape.SetSize(size)?;
        self.shape.SetCornerRadius(Vector2 { X: round as f32, Y: round as f32 })?;
        if std::mem::replace(&mut self.hit, hit) != hit { unsafe { SetWindowRgn(self.window, Some(CreateRoundRectRgn(hit[0], hit[1], hit[2], hit[3], d, d)), false); } } // Windows owns the region now
        Ok(())
    }

    /// Clear lets a part of the sharp picture through the blur.
    fn clear(&self, on: bool) { let _ = self.frost.SetIsVisible(!on); let _ = self.light.SetIsVisible(on); }
    fn fade(&mut self, seen: f64) { if seen != self.seen { self.seen = seen; let _ = self.root.SetOpacity(seen as f32); } }
}

/// What a thread found out about the desktop.
struct Found { turn: u32, moves: bool, scene: Scene, clear: Vec<u32> }

#[derive(Default)]
pub struct Glass {
    pane: Option<Pane>,
    /// It could not be made here.
    fails: bool,
    /// Windows' transparency effects are on.
    on: Option<bool>,
    over: bool, moves: bool, clear: Option<Arc<Cloth>>,
    asked: Option<Instant>, place: (i32, i32, u64), looked: Option<Instant>, turn: u32,
    found: Arc<Mutex<Vec<Found>>>,
    glint: Option<Instant>, was: Option<Front>,
    /// For the tests: how often light went across.
    pub sweeps: usize,
}

fn transparency() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("EnableTransparency"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) != ERROR_SUCCESS || v != 0 }
}

/// The desktop picture, how it is laid there, and the plain colour behind it.
fn wallpaper() -> (Option<String>, i32, [f64; 3]) {
    let mut path = [0u16; 520];
    let there = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, Some(path.as_mut_ptr() as _), Default::default()) }.is_ok();
    let text = |key, name| { let (mut b, mut n) = ([0u16; 64], 128u32); (unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) } == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&b).trim_end_matches('\0').to_string()) };
    let path = String::from_utf16_lossy(&path).split('\0').next().unwrap_or("").to_string();
    let style = text(w!(r"Control Panel\Desktop"), w!("WallpaperStyle")).and_then(|s| s.parse().ok()).unwrap_or(10);
    let plain = text(w!(r"Control Panel\Colors"), w!("Background")).and_then(|s| { let v: Vec<f64> = s.split(' ').filter_map(|v| v.parse::<u8>().ok()).map(|v| v as f64 / 255.0).collect(); v.try_into().ok() });
    ((there && !path.is_empty()).then_some(path), style, plain.unwrap_or(rgb(0x1C2A44)))
}

/// The picture at most this wide, as colours. Its size too, and how much larger it really is.
fn picture(path: &str, most: u32) -> Result<(Vec<u32>, usize, usize, f64)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let name: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let frame = f.CreateDecoderFromFilename(windows::core::PCWSTR(name.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let k = (most as f64 / w as f64).min(1.0);
        let (sw, sh) = (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1));
        let small = f.CreateBitmapScaler()?;
        small.Initialize(&frame, sw, sh, WICBitmapInterpolationModeFant)?;
        let plain = f.CreateFormatConverter()?;
        plain.Initialize(&small, &GUID_WICPixelFormat32bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut px = vec![0u32; (sw * sh) as usize];
        plain.CopyPixels(std::ptr::null(), sw * 4, std::slice::from_raw_parts_mut(px.as_mut_ptr() as *mut u8, px.len() * 4))?;
        Ok((px, sw as usize, sh as usize, 1.0 / k))
    }
}

/// A moving wallpaper is not the picture Windows knows about.
fn moving_wallpaper() -> bool {
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let (mut more, mut found) = (Process32FirstW(all, &mut p).is_ok(), false);
        while more && !found {
            let n = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            found = ["wallpaper32.exe", "wallpaper64.exe", "Lively.exe"].iter().any(|w| w.eq_ignore_ascii_case(&String::from_utf16_lossy(&p.szExeFile[..n])));
            more = Process32NextW(all, &mut p).is_ok();
        }
        let _ = CloseHandle(all);
        found
    }
}

impl Glass {
    pub fn moving(&self) -> bool { self.glint.is_some() }
    /// Something about the desktop has changed.
    pub fn changed(&mut self) { (self.on, self.asked) = (None, None); }
}

impl Island {
    /// A few times a second while this is the look: is a window behind the island, or the desktop?
    pub fn tend_glass(&mut self) -> Result<Option<Duration>> {
        if self.page.skin() != Skin::Glass { if self.glass.turn > 0 || self.glass.on.is_some() { self.glass = Default::default(); LIVE.store(false, Relaxed); self.wardrobe.live = false; } return Ok(None); }
        let now = Instant::now();
        if let Some(t) = self.glass.looked.filter(|t| now < *t + LOOKS) { return Ok(Some(t + LOOKS - now)); }
        self.glass.looked = Some(now);
        // for tests: "painted", "live" (but never the real window) or "moves", and the name of a picture
        let told = self.kept_in.as_ref().filter(|_| self.aside.is_some()).map(|d| std::fs::read_to_string(d.join("glass.txt")).unwrap_or("painted".into()));
        let mut again = false;
        if self.glass.on.is_none() {
            let on = told.as_ref().map_or_else(transparency, |t| !t.starts_with("painted"));
            self.glass.on = Some(on);
            if on && self.glass.pane.is_none() && !self.glass.fails && told.is_none() { match Pane::new(self.page.set.on(Item::Capture)) { Ok(p) => self.glass.pane = Some(p), Err(_) => self.glass.fails = true } }
            if !on { self.glass.pane = None; }
            let live = on && !self.glass.fails;
            if live != self.wardrobe.live { self.wardrobe.clear(); self.wardrobe.live = live; LIVE.store(live, Relaxed); }
            self.glass.over = true;
            again = true;
        }
        let (at, scale) = (self.at(), self.canvas.scale);
        // the left upper corner of the clear glass
        let place = (at.x + ((self.canvas.wide - CLEAR.0 as f64) / 2.0 * scale).round() as i32, at.y + (self.canvas.up * scale) as i32, scale.to_bits());
        if self.glass.place != place || self.glass.asked.is_none_or(|t| now >= t + ASKS) {
            (self.glass.place, self.glass.asked) = (place, Some(now));
            self.glass.turn += 1;
            let (turn, found) = (self.glass.turn, self.glass.found.clone());
            let screen = self.screen.as_ref().map_or_else(|| unsafe { (0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }, |s| (s.at.left, s.at.top, s.at.right - s.at.left, s.at.bottom - s.at.top));
            let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
            std::thread::spawn(move || {
                let moves = told.as_ref().map_or_else(moving_wallpaper, |t| t.starts_with("moves"));
                let (path, mut style, plain) = match told.as_ref().and_then(|t| t.split_once('\t')) { Some((_, p)) => (Some(p.trim().to_string()), 10, rgb(0x1C2A44)), None => wallpaper() };
                let wall = if moves { None } else { path.and_then(|p| picture(&p, (screen.2 as u32).clamp(400, 1600)).ok()) };
                // a picture that is left as large as it is was made smaller here
                let mut wide = (screen.2 as f64, screen.3 as f64);
                let mut k = 1.0;
                if let (Some(w), 0) = (&wall, style) { k = w.3; wide = (wide.0 / k, wide.1 / k); if k != 1.0 { style = 0; } }
                let left = (place.0 - screen.0) as f64 / k;
                let top = (place.1 - screen.1) as f64 / k;
                let scene = Scene { wall: wall.map(|w| (w.0, w.1, w.2)), plain, style, screen: wide, at: (left + CLEAR.0 as f64 / 2.0 * scale / k, top) };
                let clear = if moves { vec![] } else { paper::clear(CLEAR, scale / k, (left, top), &scene) };
                found.lock().unwrap().push(Found { turn, moves, scene, clear });
                unsafe { let _ = PostThreadMessageW(thread, wardrobe::CLOTH, WPARAM(0), LPARAM(0)); }
            });
        }
        if self.wardrobe.live {
            let (w, h) = (self.width.value, self.height.value);
            let g = &self.glass;
            let over = g.clear.is_none() && !g.moves || match self.ghost.pretends(self.kept_in.as_ref()) { Some(b) => b, None => {
                let px = |x: f64, y: f64| (at.x + ((self.canvas.wide / 2.0 + x) * scale) as i32, at.y + ((self.canvas.up + y) * scale) as i32);
                let half = w / 2.0;
                [(6.0 - half, h / 2.0), (0.0, h / 2.0), (half - 6.0, h / 2.0), (20.0 - half, h - 3.0), (half - 20.0, h - 3.0)].into_iter().any(|(x, y)| { let (x, y) = px(x, y); window_below(self.window, x, y) })
            } };
            if over != self.glass.over { self.glass.over = over; self.jobs.log(&format!("glass over {over}")); again = true; }
        }
        if again { self.lay_glass(); self.whole()?; }
        Ok(Some(LOOKS))
    }

    /// What a thread found out.
    pub fn glass_found(&mut self) -> bool {
        let mut new = false;
        for f in std::mem::take(&mut *self.glass.found.lock().unwrap()) {
            if f.turn != self.glass.turn || self.page.skin() != Skin::Glass { continue; }
            self.glass.moves = f.moves;
            let same = self.glass.clear.as_ref().map_or(f.moves, |c| c.px == f.clear);
            if !same { self.glass.clear = (!f.moves).then(|| Arc::new(Cloth { skin: Skin::Glass, cut: Cut::Home, scale: self.canvas.scale, floats: false, tall: 0.0, wide: CLEAR.0, high: CLEAR.1, px: f.clear, cell: 1.0, turn: f.turn })); }
            if !self.wardrobe.live && (self.wardrobe.scene.is_none() || !same) { self.wardrobe.clear(); self.wardrobe.scene = Some(Arc::new(f.scene)); }
            self.glass.looked = None;
            new |= !same || !self.wardrobe.live;
        }
        if new { self.lay_glass(); }
        new
    }

    /// Chooses between the blur of Windows and the clear glass.
    fn lay_glass(&mut self) {
        let light = self.glass.over || self.glass.moves;
        if let Some(p) = &self.glass.pane { p.clear(light); }
    }

    /// The pieces to wear, and the glass's own colour, just before the island is drawn.
    pub fn dress_glass(&mut self, worn: &mut Vec<(Arc<Cloth>, f64)>) {
        self.canvas.tint = None;
        self.canvas.glint = None;
        if self.page.skin() != Skin::Glass { return; }
        let front = self.page.front();
        if self.glass.was.replace(front).is_some_and(|w| w != front) && matches!(front, Front::Brief | Front::Page) && !self.still && self.ghost.whole() { self.glass.glint = Some(Instant::now()); self.glass.sweeps += 1; }
        if let Some(t) = self.glass.glint {
            let t = t.elapsed().as_secs_f64();
            if t >= SWEEP { self.glass.glint = None; } else {
                let (k, far) = (t / SWEEP, self.width.target / 2.0 + 160.0);
                let k = if k < 0.5 { 4.0 * k * k * k } else { 1.0 - (2.0 - 2.0 * k).powi(3) / 2.0 };
                self.canvas.glint = Some((-far + 2.0 * far * k, (t / 0.15).min((SWEEP - t) / 0.2).clamp(0.0, 1.0)));
            }
        }
        if !self.wardrobe.live || self.page.is_line() { return; }
        match &self.glass.clear {
            Some(c) if !self.glass.over => worn.push((c.clone(), 1.0)),
            _ => self.canvas.tint = Some(if self.glass.over { OVER_WINDOW } else { OVER_DESKTOP }),
        }
    }

    /// The blurred window follows the island.
    pub fn place_glass(&mut self) {
        if self.glass.pane.is_none() { return; }
        let (at, c, seen) = (self.at(), &self.canvas, self.ghost.seen_now());
        let (s, place, show) = (c.scale, (at.x, at.y, c.size.cx, c.size.cy), !self.gone && c.tint.is_some());
        let (w, h, r) = (self.width.value.max(0.0), self.height.value.max(0.0), self.round.value.max(0.0));
        let (x, floats) = ((c.wide - w) / 2.0, self.page.floats());
        let (r, body) = if floats { (r, (x, c.up, w, h)) } else { let r = r.min(h.min(w / 2.0)); (r, (x, -r, w, h + r)) }; // glued to the top: its upper corners lie above the screen
        let (window, p) = (self.window, self.glass.pane.as_mut().unwrap());
        p.put(window, place, show);
        if !show { return; }
        let _ = p.cut((body.0 * s, body.1 * s, body.2 * s, body.3 * s), r * s);
        p.fade(seen);
    }
}
