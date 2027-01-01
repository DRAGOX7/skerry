//! A still picture of the screen under the pointer, to drag a box on or to take a colour from. It stays in memory and is let go as
//! soon as this closes. Esc, a right click or switching away cancels. Runs on a thread of its own, as long as you are choosing.

use crate::colour::WHITE;
use crate::draw::{Box, Canvas, Room};
use crate::read::Shot;
use crate::text::{Face, Side, Style};
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Picked { Area(Shot), Colour([u8; 3]) }

/// A small picture that lies on top of the rest.
struct Stamp { px: Vec<u32>, w: i32, h: i32, x: i32, y: i32 }
impl Stamp { fn rect(&self) -> RECT { RECT { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h } } }

struct Picker {
    colour: bool,
    w: i32,
    h: i32,
    /// The screen, and the same darker.
    shot: Vec<u32>,
    dim: Vec<u32>,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    frame: *mut u32,
    scale: f64,
    pad: Option<Canvas>,
    hint: Option<Stamp>,
    loupe: Option<Stamp>,
    from: Option<(i32, i32)>,
    hole: Option<RECT>,
    picked: Option<Picked>,
}

/// The colour as it is written.
pub fn hex(c: [u8; 3]) -> String { format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]) }

fn section(w: i32, h: i32) -> Result<(HDC, HBITMAP, HGDIOBJ, *mut u32)> {
    unsafe {
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let (dc, mut bits) = (CreateCompatibleDC(None), std::ptr::null_mut());
        match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) { Ok(b) => Ok((dc, b, SelectObject(dc, b.into()), bits as _)), Err(e) => { let _ = DeleteDC(dc); Err(e) } }
    }
}

fn joined(a: RECT, b: RECT) -> RECT { RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) } }
fn wider(r: RECT, by: i32) -> RECT { RECT { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by } }

impl Picker {
    /// `pretend`: for tests, in place of the screen.
    fn new(at: RECT, colour: bool, scale: f64, pretend: bool) -> Result<Self> {
        let (w, h) = (at.right - at.left, at.bottom - at.top);
        let (dc, bitmap, old, frame) = section(w, h)?;
        let all = (w * h) as usize;
        let shot: Vec<u32> = if pretend { (0..all as u32).map(|i| { let (x, y) = (i % w as u32, i / w as u32); 90 << 16 | (y * 200 / h as u32) << 8 | x * 200 / w as u32 }).collect() } else { unsafe {
            let screen = GetDC(None);
            let r = BitBlt(dc, 0, 0, w, h, Some(screen), at.left, at.top, SRCCOPY | CAPTUREBLT);
            let _ = GdiFlush();
            ReleaseDC(None, screen);
            r?;
            std::slice::from_raw_parts(frame, all).to_vec()
        } };
        // 45% darker
        let dim = if colour { vec![] } else { shot.iter().map(|p| [0, 8, 16].iter().fold(0, |v, s| v | ((p >> s & 255) * 140 / 255) << s)).collect() };
        let pad = Canvas::new(scale, Room(460.0, 170.0), true, None).ok();
        let mut p = Self { colour, w, h, shot, dim, dc, bitmap, old, frame, scale, pad, hint: None, loupe: None, from: None, hole: None, picked: None };
        p.write_hint();
        p.paint(RECT { left: 0, top: 0, right: w, bottom: h });
        Ok(p)
    }

    fn write_hint(&mut self) {
        let words = if self.colour { "Click a colour to copy it. Esc cancels." } else { "Drag a box around the text to copy it. Esc cancels." };
        let style = Style { face: Face::Text, size: 14.0, weight: 400, side: Side::Middle };
        let Some(c) = &mut self.pad else { return };
        let Some(wide) = c.fonts.as_ref().map(|f| f.width(words, style) + 36.0) else { return };
        let Ok((px, w, h)) = c.stamp_of((wide, 37.6), |c, f| { c.fill([0.0; 3], 1.0, Box::new(0.0, 0.0, wide, 37.6), 18.0); let _ = f.write(c, words, style, WHITE, Box::new(0.0, 8.6, wide, 19.2)); }) else { return };
        self.hint = Some(Stamp { px, w: w as i32, h: h as i32, x: (self.w - w as i32) / 2, y: (28.0 * self.scale).round() as i32 });
    }

    /// Puts together what is seen in this part.
    fn paint(&mut self, part: RECT) {
        let (l, t, r, b) = (part.left.max(0), part.top.max(0), part.right.min(self.w), part.bottom.min(self.h));
        if l >= r || t >= b { return; }
        let out = unsafe { std::slice::from_raw_parts_mut(self.frame, (self.w * self.h) as usize) };
        let under = if self.colour { &self.shot } else { &self.dim };
        let thick = (1.5 * self.scale).round().max(1.0) as i32;
        for y in t..b {
            let at = |x: i32| (y * self.w + x) as usize;
            out[at(l)..at(r)].copy_from_slice(&under[at(l)..at(r)]);
            let Some(o) = self.hole.filter(|o| y >= o.top && y < o.bottom) else { continue };
            let (x0, x1) = (o.left.max(l), o.right.min(r));
            if x0 >= x1 { continue; }
            if y < o.top + thick || y >= o.bottom - thick { out[at(x0)..at(x1)].fill(0xFF_FFFF); continue; }
            out[at(x0)..at(x1)].copy_from_slice(&self.shot[at(x0)..at(x1)]);
            for x in (o.left..o.left + thick).chain(o.right - thick..o.right).filter(|x| *x >= l && *x < r) { out[at(x)] = 0xFF_FFFF; }
        }
        for s in [&self.hint, &self.loupe].into_iter().flatten() {
            let q = s.rect();
            for y in q.top.max(t)..q.bottom.min(b) { for x in q.left.max(l)..q.right.min(r) {
                let (p, o) = (s.px[((y - s.y) * s.w + x - s.x) as usize], &mut out[(y * self.w + x) as usize]);
                let rest = 255 - (p >> 24);
                *o = [0, 8, 16].iter().fold(0, |v, c| v | ((p >> c & 255) + (*o >> c & 255) * rest / 255).min(255) << c);
            } }
        }
    }

    fn colour_at(&self, x: i32, y: i32) -> u32 { self.shot[(y.clamp(0, self.h - 1) * self.w + x.clamp(0, self.w - 1)) as usize] & 0xFF_FFFF }

    /// The pointer moved. What has to be shown again.
    fn moved(&mut self, x: i32, y: i32) -> Option<RECT> {
        if self.colour { return self.magnify(x, y); }
        let a = self.from?;
        let r = RECT { left: a.0.min(x).max(0), top: a.1.min(y).max(0), right: a.0.max(x).min(self.w), bottom: a.1.max(y).min(self.h) };
        let before = self.hole.replace(r);
        let part = wider(before.map_or(r, |b| joined(b, r)), 2);
        self.paint(part);
        Some(part)
    }

    /// Eleven by eleven dots around the pointer, large, and the colour in the middle.
    fn magnify(&mut self, x: i32, y: i32) -> Option<RECT> {
        const SIZE: (f64, f64) = (139.0, 168.0);
        let c = self.colour_at(x, y);
        let own = [16, 8, 0].map(|s| (c >> s & 255) as u8);
        let ink = |c: u32| [16, 8, 0].map(|s| (c >> s & 255) as f64 / 255.0);
        let mut dots = [0; 121];
        for (i, d) in dots.iter_mut().enumerate() { let i = i as i32; *d = self.colour_at(x + i % 11 - 5, y + i / 11 - 5); }
        let (px, w, h) = self.pad.as_mut()?.stamp_of(SIZE, |k, f| {
            k.fill([0.0; 3], 1.0, Box::new(0.0, 0.0, SIZE.0, SIZE.1), 14.0);
            for (i, d) in dots.iter().enumerate() { k.square(ink(*d), Box::new(9.0 + 11.0 * (i % 11) as f64, 9.0 + 11.0 * (i / 11) as f64, 11.0, 11.0)); }
            k.line([0.0; 3], 1.0, 1.0, Box::new(62.5, 62.5, 14.0, 14.0), 0.0);
            k.line(WHITE, 1.0, 1.5, Box::new(63.75, 63.75, 11.5, 11.5), 0.0);
            let style = Style { face: Face::Mono, size: 14.0, weight: 600, side: Side::Left };
            let (words, wide) = (hex(own), f.width(&hex(own), style));
            let left = (SIZE.0 - wide - 22.0) / 2.0;
            let spot = Box::new(left, 140.8, 14.0, 14.0);
            k.fill(ink(c), 1.0, spot, 7.0);
            k.dimmed(0.4, &|| k.circle(WHITE, 1.0, spot));
            let _ = f.write(k, &words, style, WHITE, Box::new(left + 22.0, 138.0, wide + 2.0, 20.0));
        }).ok()?;
        let (w, h, gap) = (w as i32, h as i32, (22.0 * self.scale).round() as i32);
        let s = Stamp { px, w, h, x: if x + gap + w > self.w { x - gap - w } else { x + gap }, y: if y + gap + h > self.h { y - gap - h } else { y + gap } };
        let part = self.loupe.as_ref().map_or(s.rect(), |l| joined(l.rect(), s.rect()));
        self.loupe = Some(s);
        self.paint(part);
        Some(part)
    }

    /// The button goes up. True: you have chosen.
    fn released(&mut self, x: i32, y: i32) -> bool {
        if self.colour || self.from.is_none() { return false; }
        self.moved(x, y);
        self.from = None;
        let Some(r) = self.hole else { return false };
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if (w.min(h) as f64) < 6.0 * self.scale { self.hole = None; self.paint(wider(r, 2)); return false; } // a click, not a box: try again
        let px = (r.top..r.bottom).flat_map(|y| self.shot[(y * self.w + r.left) as usize..][..w as usize].iter().flat_map(|p| p.to_le_bytes())).collect();
        self.picked = Some(Picked::Area(Shot { px, w: w as usize, h: h as usize }));
        true
    }
}

impl Drop for Picker { fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); let _ = DeleteObject(self.bitmap.into()); let _ = DeleteDC(self.dc); } } }

fn place(l: LPARAM) -> (i32, i32) { ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16 & 0xFFFF) as i16 as i32) }

unsafe extern "system" fn heard(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let p = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Picker;
        if p.is_null() { return DefWindowProcW(window, message, w, l); }
        let close = || { let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)); };
        let show = |r: Option<RECT>| if let Some(r) = r { let _ = InvalidateRect(Some(window), Some(&r), false); };
        let (x, y) = place(l);
        match message {
            WM_PAINT => {
                let mut a = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut a);
                let r = a.rcPaint;
                let _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some((*p).dc), r.left, r.top, SRCCOPY);
                let _ = EndPaint(window, &a);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_LBUTTONDOWN if (*p).colour => { let c = (*p).colour_at(x, y); (*p).picked = Some(Picked::Colour([16, 8, 0].map(|s| (c >> s & 255) as u8))); close(); }
            WM_LBUTTONDOWN => { (*p).from = Some((x, y)); SetCapture(window); }
            WM_MOUSEMOVE => show((*p).moved(x, y)),
            WM_LBUTTONUP => { let before = (*p).hole; let done = (*p).released(x, y); let _ = ReleaseCapture(); if done { close(); } else { show(before.map(|r| wider(r, 2))); let _ = InvalidateRect(Some(window), None, false); } }
            WM_RBUTTONDOWN => close(),
            WM_KEYDOWN if w.0 == VK_ESCAPE.0 as usize => close(),
            WM_ACTIVATE if w.0 & 0xFFFF == 0 => close(),
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, w, l),
        }
        LRESULT(0)
    }
}

/// Lets you choose. Nothing: you changed your mind. `pretend`: for tests, does not look at the real screen.
pub fn pick(colour: bool, pretend: bool) -> Option<Picked> {
    unsafe {
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() { return None; }
        let r = if pretend { RECT { left: 0, top: 0, right: 1000, bottom: 750 } } else { m.rcMonitor };
        let own = GetModuleHandleW(None).ok()?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(heard), hInstance: own.into(), hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(), lpszClassName: w!("SkerryPicker"), ..Default::default() });
        let window = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("SkerryPicker"), if colour { w!("Pick a colour") } else { w!("Copy text") }, WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, Some(own.into()), None).ok()?;
        let scale = if pretend { 1.25 } else { GetDpiForWindow(window) as f64 / 96.0 };
        let Ok(mut p) = Picker::new(r, colour, scale, pretend) else { let _ = DestroyWindow(window); return None };
        SetWindowLongPtrW(window, GWLP_USERDATA, &mut p as *mut _ as isize);
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        p.picked.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bright(p: &Picker, x: i32, y: i32) -> u32 { unsafe { *p.frame.add((y * p.w + x) as usize) } }

    #[test]
    fn a_box_and_a_colour() {
        let r = RECT { left: 0, top: 0, right: 1000, bottom: 750 };
        let mut p = Picker::new(r, false, 1.25, true).unwrap();
        let whole = p.shot[(400 * 1000 + 500) as usize];
        assert!(bright(&p, 500, 400) < whole && p.hint.is_some());
        p.from = Some((300, 300));
        p.moved(600, 500);
        assert_eq!((bright(&p, 500, 400), bright(&p, 300, 350), bright(&p, 700, 400) == p.dim[400 * 1000 + 700]), (whole, 0xFF_FFFF, true));
        if let Ok(d) = std::env::var("SKERRY_PICS") { std::fs::write(format!("{d}/k-box.raw"), unsafe { std::slice::from_raw_parts(p.frame as *const u8, 3_000_000) }).unwrap(); }
        // back and smaller: nothing of the larger one stays
        p.moved(200, 200);
        assert!(bright(&p, 500, 400) == p.dim[400 * 1000 + 500] && bright(&p, 250, 250) == p.shot[250 * 1000 + 250]);
        assert!(p.released(200, 200));
        let Some(Picked::Area(s)) = &p.picked else { panic!() };
        assert_eq!((s.w, s.h, u32::from_le_bytes(s.px[..4].try_into().unwrap())), (100, 100, p.shot[200 * 1000 + 200]));
        p.from = Some((10, 10));
        assert!(!p.released(13, 40) && p.hole.is_none());

        let mut p = Picker::new(r, true, 1.25, true).unwrap();
        let part = p.magnify(995, 745).unwrap(); // near the corner it goes to the other side
        assert!(part.right < 995 && part.bottom < 745);
        let t = std::time::Instant::now();
        for i in 0..50 { p.magnify(200 + i, 300); }
        println!("the glass: {:.1} ms", t.elapsed().as_secs_f64() * 20.0);
        if let Ok(d) = std::env::var("SKERRY_PICS") { std::fs::write(format!("{d}/k-glass.raw"), unsafe { std::slice::from_raw_parts(p.frame as *const u8, 3_000_000) }).unwrap(); }
        assert_eq!(hex([1, 171, 255]), "#01ABFF");
    }
}
