//! A window beside the island's own for what is larger than it: what flies, and the ink. It lets every click through.

use crate::draw::{Canvas, Room};
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The window of what flies.
pub struct Air { pub window: HWND, pub canvas: Canvas, pub dirty: Option<RECT>, pub rests: f64 }
impl Drop for Air { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.window); } } }
impl Air {
    pub fn new(scale: f64, room: Room, up: f64, hides: bool) -> Result<Self> {
        unsafe {
            let me = GetModuleHandleW(None)?;
            let class = WNDCLASSW { lpfnWndProc: Some(still), hInstance: me.into(), lpszClassName: w!("SkerryAir"), ..Default::default() };
            RegisterClassW(&class); // the second time it is there already
            let window = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.lpszClassName, w!(""), WS_POPUP, 0, 0, 10, 10, None, None, Some(me.into()), None)?;
            if hides { let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE); }
            Ok(Self { canvas: Canvas::bare(scale, room, up)?, window, dirty: None, rests: 0.0 })
        }
    }
    /// Shows it, above everything else.
    pub fn appear(&self) { unsafe { let _ = SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); } }
}
pub extern "system" fn still(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe { DefWindowProcW(window, message, w, l) } }

impl crate::Island {
    /// For the tests: the picture in the other window, where it lies beside the island's own, and how often something happened.
    pub fn shot_beside(&mut self, file: &str) {
        let here = self.at();
        let there = self.life.air.as_ref().or(self.ink.air.as_ref()).map(|a| self.place_of(&a.canvas));
        let mut out = vec![];
        if let (Some(a), Some(p)) = (self.life.air.as_mut().or(self.ink.air.as_mut()), there) {
            out.extend([p.x - here.x, p.y - here.y].iter().flat_map(|v| v.to_le_bytes()));
            out.extend(a.canvas.picture_bytes());
        }
        let _ = std::fs::write(format!("{file}.air"), out);
        let _ = std::fs::write(format!("{file}.txt"), format!("count\t{}\nsweeps\t{}\nink\t{}\nspent\t{:.4}\nhang\t{:.3}\t{:.3}\nbars\t{:?}\nholds\t{}\n", self.life.count, self.glass.sweeps, self.ink.drawn, self.ink.spent, self.hang[0].value, self.hang[1].value, self.bars, self.ink.holds()));
    }
}
