//! The switches of Windows on the controls page: Wi-Fi, Bluetooth, the microphone, dark mode, live captions and the sound.
//! A thread of its own does this, and only while that page is open.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Switch { Wifi, Bluetooth, Mic, Dark, Captions, Sound }
#[cfg(test)]
pub const ALL: [Switch; 6] = [Switch::Wifi, Switch::Bluetooth, Switch::Mic, Switch::Dark, Switch::Captions, Switch::Sound];
/// Nothing: this PC does not have one, or Windows does not let apps switch it.
pub type States = [Option<bool>; 6];

trait Desk {
    fn look(&mut self) -> States;
    fn turn(&mut self, s: Switch, on: bool);
}

pub struct Switches { orders: Sender<(Switch, bool)>, now: Arc<Mutex<(States, u32)>>, given: u32 }

impl Switches {
    /// `pretend`: changes nothing on this PC and writes down what it was asked to do. `told` is called when there is something new.
    pub fn start(pretend: Option<Option<PathBuf>>, told: impl Fn() + Send + 'static) -> Self {
        let (orders, given) = channel();
        let now = Arc::new(Mutex::new((States::default(), 0)));
        let shared = now.clone();
        let _ = std::thread::Builder::new().name("switches".into()).spawn(move || match pretend {
            Some(log) => work(&mut Pretend { log, now: [Some(true), None, Some(false), Some(true), Some(false), Some(true)] }, given, &shared, told),
            None => { crate::com::with(|| work(&mut real::Windows::default(), given, &shared, told)); }
        });
        Self { orders, now, given: 0 }
    }

    pub fn turn(&mut self, s: Switch, on: bool) { self.given += 1; let _ = self.orders.send((s, on)); }

    /// How they are now. Nothing while something you did is not done yet.
    pub fn states(&self) -> Option<States> { let n = self.now.lock().unwrap(); (n.1 == self.given).then_some(n.0) }
}

fn work(desk: &mut dyn Desk, orders: Receiver<(Switch, bool)>, shared: &Mutex<(States, u32)>, told: impl Fn()) {
    let (mut done, mut said) = (0, None);
    loop {
        let now = desk.look();
        if said != Some((now, done)) { said = Some((now, done)); *shared.lock().unwrap() = (now, done); told(); }
        match orders.recv_timeout(Duration::from_millis(700)) { Ok((s, on)) => { desk.turn(s, on); done += 1; } Err(RecvTimeoutError::Timeout) => {} Err(_) => return }
    }
}

/// Turns one of them over, for a shortcut. How it is then; nothing when there is none.
pub fn flip(s: Switch) -> Option<bool> { real::flip(s) }

struct Pretend { log: Option<PathBuf>, now: States }

impl Desk for Pretend {
    fn look(&mut self) -> States { self.now }
    fn turn(&mut self, s: Switch, on: bool) {
        if let Some(d) = &self.log { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("done.log")) { let _ = writeln!(f, "turn {s:?} {on}"); } }
        if s != Switch::Captions { self.now[s as usize] = Some(on); } // this one refuses
    }
}

mod real {
    use super::*;
    use windows::core::{w, BOOL};
    use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
    use windows::Win32::Foundation::*;
    use windows::Win32::Media::Audio::{Endpoints::IAudioEndpointVolume, *};
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Registry::*;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::*;

    #[derive(Default)]
    pub struct Windows {
        radios: Option<[Option<Radio>; 2]>,
        /// Going through all programs takes 10 ms: whether captions run, and how many looks that still holds.
        captions: (bool, u8),
    }

    fn radios() -> windows::core::Result<[Option<Radio>; 2]> {
        let mut found = [None, None];
        if Radio::RequestAccessAsync()?.join()? != RadioAccessStatus::Allowed { return Ok(found); }
        for r in Radio::GetRadiosAsync()?.join()? {
            let i = match r.Kind()? { RadioKind::WiFi => 0, RadioKind::Bluetooth => 1, _ => continue };
            found[i].get_or_insert(r);
        }
        Ok(found)
    }

    fn sound(way: EDataFlow, role: ERole) -> Option<IAudioEndpointVolume> { unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        all.GetDefaultAudioEndpoint(way, role).ok()?.Activate(CLSCTX_ALL, None).ok()
    } }
    fn mic() -> Option<IAudioEndpointVolume> { sound(eCapture, eCommunications) }
    fn speaker() -> Option<IAudioEndpointVolume> { sound(eRender, eMultimedia) }
    fn heard(e: Option<IAudioEndpointVolume>) -> Option<bool> { unsafe { e?.GetMute() }.ok().map(|m| !m.as_bool()) }

    const THEME: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    fn dark() -> bool {
        let (mut v, mut n) = (1u32, 4u32);
        unsafe { RegGetValueW(HKEY_CURRENT_USER, THEME, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) == ERROR_SUCCESS && v == 0 }
    }

    /// Windows' own captions, if they run.
    fn captions() -> Option<u32> { unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        let mut more = Process32FirstW(all, &mut p).is_ok();
        while more {
            if String::from_utf16_lossy(&p.szExeFile).trim_end_matches('\0').eq_ignore_ascii_case("LiveCaptions.exe") { found = Some(p.th32ProcessID); break; }
            more = Process32NextW(all, &mut p).is_ok();
        }
        let _ = CloseHandle(all);
        found
    } }

    extern "system" fn close(window: HWND, of: LPARAM) -> BOOL { unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, Some(&mut id));
        if id == of.0 as u32 && IsWindowVisible(window).as_bool() { let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)); }
        true.into()
    } }

    pub fn flip(s: Switch) -> Option<bool> {
        let now = match s { Switch::Mic => heard(mic())?, Switch::Sound => heard(speaker())?, Switch::Dark => dark(), Switch::Captions => captions().is_some(), _ => return None };
        Windows::default().turn(s, !now);
        Some(!now)
    }

    impl Desk for Windows {
        fn look(&mut self) -> States {
            let radio = |r: &Option<Radio>| match r.as_ref()?.State().ok()? { RadioState::On => Some(true), RadioState::Off => Some(false), _ => None };
            self.captions = match self.captions { (on, n @ 1..) => (on, n - 1), _ => (captions().is_some(), 5) };
            let r = self.radios.get_or_insert_with(|| radios().unwrap_or_default());
            [radio(&r[0]), radio(&r[1]), heard(mic()), Some(dark()), Some(self.captions.0), heard(speaker())]
        }

        fn turn(&mut self, s: Switch, on: bool) { unsafe {
            let quiet = |e: Option<IAudioEndpointVolume>| if let Some(e) = e { let _ = e.SetMute(!on, std::ptr::null()); };
            match s {
                Switch::Wifi | Switch::Bluetooth => if let Some(r) = self.radios.as_ref().and_then(|r| r[s as usize].as_ref()) { let _ = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|a| a.join()); },
                Switch::Mic => quiet(mic()),
                Switch::Sound => quiet(speaker()),
                Switch::Dark => {
                    let v = !on as u32;
                    for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, THEME, name, REG_DWORD.0, Some(&v as *const _ as _), 4); }
                    // tells the apps that run
                    SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
                }
                Switch::Captions => {
                    self.captions.1 = 0;
                    if on { ShellExecuteW(None, None, w!("LiveCaptions.exe"), None, None, SW_SHOWNORMAL); } else if let Some(id) = captions() { let _ = EnumWindows(Some(close), LPARAM(id as isize)); }
                    std::thread::sleep(Duration::from_millis(600)); // they take a moment to come and go
                }
            }
        } }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Only looks, and says what is there, not how it stands.
        #[test]
        fn this_pc_can_be_asked() { crate::com::with(ask); }
        fn ask() {
            let (mut w, t) = (Windows::default(), std::time::Instant::now());
            let a = w.look();
            let first = t.elapsed().as_millis();
            let t = std::time::Instant::now();
            for _ in 0..10 { w.look(); }
            println!("apps with switches: {}; first look {first} ms, then {:.1} ms", ALL.iter().filter(|s| a[**s as usize].is_some()).map(|s| format!("{s:?} ")).collect::<String>(), t.elapsed().as_secs_f64() * 100.0);
            use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
            let used = || unsafe { let mut t = [FILETIME::default(); 4]; let [a, b, c, d] = &mut t; GetProcessTimes(GetCurrentProcess(), a, b, c, d).unwrap(); [c, d].iter().map(|f| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e4).sum::<f64>() };
            let cost = |name: &str, f: &mut dyn FnMut()| { let (t, c) = (std::time::Instant::now(), used()); for _ in 0..40 { f(); } println!("{name}: {:.1} ms, {:.1} ms of the processor", t.elapsed().as_secs_f64() * 25.0, (used() - c) / 40.0); };
            cost("all", &mut || { w.look(); });
            cost("radios", &mut || for r in w.radios.iter().flatten().flatten() { let _ = r.State(); });
            cost("mic and speaker", &mut || { heard(mic()); heard(speaker()); });
            cost("captions", &mut || { captions(); });
            assert!(a[Switch::Dark as usize].is_some() && a[Switch::Captions as usize].is_some());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_turns_and_one_that_refuses_goes_back() {
        let mut s = Switches::start(Some(None), || {});
        let wait = |s: &Switches| { for _ in 0..200 { if let Some(n) = s.states().filter(|n| n[0].is_some()) { return n; } std::thread::sleep(Duration::from_millis(10)); } panic!() };
        let before = wait(&s);
        s.turn(Switch::Wifi, false);
        s.turn(Switch::Captions, true);
        // not the old answer, unless it is already done
        assert!(s.states().is_none_or(|n| n[0] == Some(false)));
        let after = wait(&s);
        assert_eq!((before[0], after[0], after[4], after[1]), (Some(true), Some(false), Some(false), None));
        for (i, a) in ALL.iter().enumerate() { assert_eq!(*a as usize, i); }
    }
}
