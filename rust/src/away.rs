//! Is something full screen in front of the island?

use windows::core::w;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, HMONITOR, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn full(island: HWND) -> bool {
    unsafe {
        if SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE) { return true; }
        let front = GetForegroundWindow();
        front != island && covers(front, MonitorFromWindow(island, MONITOR_DEFAULTTOPRIMARY))
    }
}

/// The desktop and the taskbar are as large as the screen too, but they are not an app.
const SHELL: [windows::core::PCWSTR; 6] = [w!("Progman"), w!("WorkerW"), w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd"), w!("Windows.UI.Core.CoreWindow"), w!("XamlExplorerHostIslandWindow")];

fn covers(front: HWND, screen: HMONITOR) -> bool {
    if front.is_invalid() { return false; }
    unsafe {
        let mut name = [0u16; 64];
        let n = GetClassNameW(front, &mut name) as usize;
        if SHELL.iter().any(|s| s.as_wide() == &name[..n]) { return false; }
        let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        if GetWindowRect(front, &mut r).is_err() || !GetMonitorInfoW(screen, &mut m).as_bool() { return false; }
        let s = m.rcMonitor;
        r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::PCWSTR;

    #[test]
    fn only_an_app_as_large_as_the_screen_counts() {
        unsafe {
            let make = |class: PCWSTR, less: i32| {
                // never shown
                let h = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!(""), WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
                let screen = MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY);
                let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                assert!(GetMonitorInfoW(screen, &mut m).as_bool());
                let s = m.rcMonitor;
                SetWindowPos(h, None, s.left, s.top, s.right - s.left, s.bottom - s.top - less, SWP_NOACTIVATE | SWP_NOZORDER).unwrap();
                let c = covers(h, screen);
                DestroyWindow(h).unwrap();
                c
            };
            assert!(make(w!("STATIC"), 0));
            assert!(!make(w!("STATIC"), 48)); // a maximized window leaves the taskbar free
            let class = WNDCLASSW { lpfnWndProc: Some(plain), lpszClassName: w!("WorkerW"), ..Default::default() };
            RegisterClassW(&class);
            assert!(!make(w!("WorkerW"), 0));
            assert!(!covers(HWND::default(), MonitorFromWindow(HWND::default(), MONITOR_DEFAULTTOPRIMARY)));
        }
    }

    extern "system" fn plain(h: HWND, m: u32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT { unsafe { DefWindowProcW(h, m, w, l) } }
}

/// Seconds since you last touched the mouse or the keyboard.
pub fn since_input() -> f64 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { if GetLastInputInfo(&mut i).as_bool() { GetTickCount().wrapping_sub(i.dwTime) as f64 / 1000.0 } else { 0.0 } }
}

/// An app uses the camera or the microphone now, as Windows itself keeps track of it. The island's own mirror does not count.
pub fn in_call() -> bool {
    use windows::core::{HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::*;
    let own = std::env::current_exe().map(|p| p.display().to_string().replace('\\', "#").to_lowercase()).unwrap_or_default();
    let time = |k: &HSTRING, name: PCWSTR| { let (mut v, mut n) = (0u64, 8u32); unsafe { (RegGetValueW(HKEY_CURRENT_USER, k, name, RRF_RT_REG_QWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) == ERROR_SUCCESS).then_some(v) } };
    fn names(k: &str) -> Vec<String> {
        let (mut all, mut key) = (vec![], HKEY::default());
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(k), None, KEY_READ, &mut key) != ERROR_SUCCESS { return all; }
            loop {
                let (mut b, mut n) = ([0u16; 256], 256);
                if RegEnumKeyExW(key, all.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) != ERROR_SUCCESS { break; }
                all.push(String::from_utf16_lossy(&b[..n as usize]));
            }
            let _ = RegCloseKey(key);
        }
        all
    }
    ["webcam", "microphone"].iter().any(|what| {
        let top = format!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{what}");
        let plain = top.clone() + r"\NonPackaged";
        [top, plain].iter().any(|k| names(k).iter().filter(|n| *n != "NonPackaged" && n.to_lowercase() != own).any(|n| { let k = HSTRING::from(format!(r"{k}\{n}")); time(&k, w!("LastUsedTimeStop")) == Some(0) && time(&k, w!("LastUsedTimeStart")).is_some_and(|t| t != 0) }))
    })
}
