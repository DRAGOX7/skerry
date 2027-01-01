//! The sound when something ends: Windows' own alarm, over and over until it is stopped.

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION;

pub fn ring() {
    let media = std::path::Path::new(&std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Media");
    let file = ["Alarm01.wav", "Alarm02.wav", "Ring01.wav"].iter().map(|f| media.join(f)).find(|f| f.exists());
    unsafe {
        match file {
            Some(f) => { let _ = PlaySoundW(&HSTRING::from(f.as_path()), None, SND_FILENAME | SND_ASYNC | SND_LOOP | SND_NODEFAULT); }
            None => { let _ = MessageBeep(MB_ICONEXCLAMATION); }
        }
    }
}

/// The short sound with a reminder.
pub fn chime() {
    let media = std::path::Path::new(&std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Media");
    let file = ["Windows Notify Calendar.wav", "Windows Notify.wav", "notify.wav"].iter().map(|f| media.join(f)).find(|f| f.exists());
    if let Some(f) = file { unsafe { let _ = PlaySoundW(&HSTRING::from(f.as_path()), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT); } }
}

pub fn stop() { unsafe { let _ = PlaySoundW(PCWSTR::null(), None, SND_ASYNC); } }
