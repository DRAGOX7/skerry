//! How loud everything is, where the sound goes, and how bright the screen is. A thread of its own does this, and only while the
//! sound page is open: asking Windows for the names of things takes a while.

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Pixels of an app's icon, `ICON` across.
pub type Icon = Arc<Vec<u8>>;
pub const ICON: u32 = 32;

#[derive(Clone, Default)]
pub struct App { pub name: String, pub icon: Option<Icon>, pub volume: f64, pub muted: bool }
#[derive(Clone, Default, PartialEq)]
pub struct Output { pub id: String, pub name: String, pub current: bool }

#[derive(Clone, Default)]
pub struct Mix {
    /// This is how it is now, not how it was the last time.
    pub known: bool,
    /// The speakers or headphones in use. Empty: not known yet.
    pub name: String,
    pub volume: f64,
    pub muted: bool,
    pub bright: Option<f64>,
    /// Nothing: not known yet.
    pub apps: Option<Vec<App>>,
    /// Only while you choose one.
    pub outputs: Option<Vec<Output>>,
    pub refused: Option<usize>,
    /// How many orders it has carried out.
    pub done: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Do { Volume(f64), Mute, Bright(f64), App(usize, f64), AppMute(usize), Outputs(bool), Use(usize) }

/// What Windows can do, or what a test pretends.
trait Desk {
    /// Takes in what has changed since the last time.
    fn look(&mut self, m: &mut Mix);
    fn carry_out(&mut self, d: &Do, m: &mut Mix);
}

pub struct Volume { orders: Sender<Do>, pub mix: Arc<Mutex<Mix>>, given: u32 }

impl Volume {
    /// `pretend`: changes nothing on this PC and writes down what it was asked to do. `told` is called when there is something new.
    pub fn start(pretend: Option<Option<std::path::PathBuf>>, told: impl Fn() + Send + 'static) -> Self {
        let (orders, given) = channel();
        let mix = Arc::new(Mutex::new(Mix::default()));
        let shared = mix.clone();
        std::thread::spawn(move || match pretend {
            Some(log) => work(&mut Pretend { log, there: false }, given, &shared, told),
            None => unsafe {
                use windows::Win32::System::Com::*;
                if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() { return; }
                if let Ok(mut d) = real::Windows::new() { work(&mut d, given, &shared, told); }
                CoUninitialize();
            },
        });
        Self { orders, mix, given: 0 }
    }

    pub fn order(&mut self, d: Do) { self.given += 1; let _ = self.orders.send(d); }
    /// Everything you asked for has been done, so what it says is newer than what you did.
    pub fn up_to_date(&self) -> bool { self.mix.lock().unwrap().done == self.given }
}

fn work(desk: &mut dyn Desk, orders: Receiver<Do>, shared: &Mutex<Mix>, told: impl Fn()) {
    let mut m = Mix { known: true, ..Default::default() };
    let mut said = Mix::default();
    loop {
        desk.look(&mut m);
        let levels = |m: &Mix| (m.name.clone(), m.volume, m.muted, m.bright, m.done, m.refused, m.outputs.clone(), m.apps.as_ref().map(|a| a.iter().map(|a| (a.name.clone(), a.volume, a.muted)).collect::<Vec<_>>()));
        if !said.known || levels(&m) != levels(&said) { said = m.clone(); *shared.lock().unwrap() = m.clone(); told(); }
        let first = match orders.recv_timeout(Duration::from_millis(200)) { Ok(d) => d, Err(RecvTimeoutError::Timeout) => continue, Err(_) => return };
        // while you drag, only the newest of several counts
        let mut all = vec![first];
        while let Ok(d) = orders.try_recv() {
            m.done += 1;
            if let Some(last) = all.last_mut().filter(|l| matches!((&**l, &d), (Do::Volume(_), Do::Volume(_)) | (Do::Bright(_), Do::Bright(_))) || matches!((&**l, &d), (Do::App(a, _), Do::App(b, _)) if a == b)) { *last = d; } else { all.push(d); m.done -= 1; }
        }
        for d in &all { desk.carry_out(d, &mut m); m.done += 1; }
    }
}

/// Plays through the next speaker or headphones. Its name, and whether that worked; nothing there: it is the only one.
pub fn next() -> Option<(String, Option<bool>)> { real::Windows::new().ok()?.next() }

/// Only one at a time goes up or down.
static STEP: Mutex<()> = Mutex::new(());
/// Louder or quieter by this much. Where it is then.
pub fn louder(by: f64) -> Option<f64> { let _one = STEP.lock(); real::Windows::new().ok()?.louder(by) }
pub fn hush() { if let Ok(w) = real::Windows::new() { w.hush(); } }
pub fn brighter(by: f64) -> Option<f64> { let _one = STEP.lock(); real::Windows::new().ok()?.brighter(by) }

struct Pretend { log: Option<std::path::PathBuf>, there: bool }

impl Desk for Pretend {
    fn look(&mut self, m: &mut Mix) {
        if std::mem::replace(&mut self.there, true) { return; }
        let icon = Arc::new((0..ICON * ICON).flat_map(|i| { let (x, y) = (i % ICON, i / ICON); if (x as i32 - 16).pow(2) + (y as i32 - 16).pow(2) < 200 { [200, 140, 60, 255] } else { [0; 4] } }).collect::<Vec<u8>>());
        let app = |name: &str, volume, muted| App { name: name.into(), icon: None, volume, muted };
        (m.name, m.volume, m.bright) = ("Speakers (Pretend Audio)".into(), 0.42, Some(0.7));
        let mut apps = vec![app("Night Ferry Player", 0.8, false), app("Lighthouse", 0.35, true), app("A browser with a rather long name", 1.0, false), app("System sounds", 0.5, false), app("Tide Tables", 0.1, false), app("Harbour", 0.0, false)];
        apps[4].icon = Some(icon);
        m.apps = Some(if std::env::var("SKERRY_MIXER").is_ok_and(|v| v == "quiet") { m.bright = None; vec![] } else { apps });
    }

    fn carry_out(&mut self, d: &Do, m: &mut Mix) {
        if let Some(f) = &self.log { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f.join("mixer.log")) { let _ = writeln!(f, "{d:?}"); } }
        match *d {
            Do::Volume(v) => { m.volume = v; if v > 0.0 { m.muted = false; } }
            Do::Mute => m.muted = !m.muted,
            Do::Bright(v) => m.bright = Some(v),
            Do::App(i, v) => if let Some(a) = m.apps.as_mut().and_then(|a| a.get_mut(i)) { a.volume = v; },
            Do::AppMute(i) => if let Some(a) = m.apps.as_mut().and_then(|a| a.get_mut(i)) { a.muted = !a.muted; },
            Do::Outputs(on) => { m.refused = None; m.outputs = on.then(|| ["Speakers (Pretend Audio)", "Headphones (Harbour Buds)", "A monitor with a rather long name (Digital Audio for Pretend Screens)"].iter().enumerate().map(|(i, n)| Output { id: i.to_string(), name: n.to_string(), current: *n == m.name }).collect()) }
            Do::Use(2) => m.refused = Some(2),
            Do::Use(i) => { if let Some(o) = m.outputs.as_ref().and_then(|o| o.get(i)) { m.name = o.name.clone(); } m.outputs = None; }
        }
    }
}

mod real {
    use super::*;
    use std::ffi::c_void;
    use windows::core::{w, Interface, Result, BSTR, GUID, HRESULT, PCWSTR, PWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Foundation::*;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::System::Wmi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// The sounds of one app: it can hold many, so changes go to all of them.
    struct Sounds { all: Vec<(IAudioSessionControl2, ISimpleAudioVolume)> }

    impl Sounds {
        /// The one whose level is shown: the one making sound, if any.
        fn shown(&self) -> &ISimpleAudioVolume { &self.all.iter().find(|s| unsafe { s.0.GetState() } == Ok(AudioSessionStateActive)).unwrap_or(&self.all[0]).1 }
        fn volume(&self) -> f64 { unsafe { self.shown().GetMasterVolume() }.unwrap_or(0.0) as f64 }
        fn muted(&self) -> bool { unsafe { self.shown().GetMute() }.is_ok_and(|m| m.as_bool()) }
    }

    pub struct Windows { all: IMMDeviceEnumerator, device: Option<(String, IMMDevice, IAudioEndpointVolume)>, sounds: Vec<Sounds>, screen: Option<IWbemServices>, looked: Option<Instant>, screened: Option<Instant> }

    /// Words that Windows gives away and that have to be given back.
    unsafe fn mine(p: PWSTR) -> String { unsafe { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s } }

    fn name_of(d: &IMMDevice) -> String { unsafe { d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()) }.unwrap_or_else(|_| "Speakers".into()) }

    impl Windows {
        pub fn new() -> Result<Self> { Ok(Self { all: unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? }, device: None, sounds: vec![], screen: None, looked: None, screened: None }) }

        fn current(&self) -> Option<(String, IMMDevice)> { unsafe { let d = self.all.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?; Some((mine(d.GetId().ok()?), d)) } }

        /// The apps with a sound of their own.
        fn apps(&mut self) -> Vec<App> {
            let mut apps: Vec<App> = vec![];
            self.sounds.clear();
            let Some((_, d, _)) = &self.device else { return apps };
            // some apps hold hundreds in one process, so each process is looked up once
            let mut known: Vec<(u32, Option<usize>)> = vec![];
            let mut list = || -> Result<()> { unsafe {
                let all = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
                for i in 0..all.GetCount()? {
                    let Ok(s) = all.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                    let Ok(v) = s.cast::<ISimpleAudioVolume>() else { continue };
                    if s.GetState()? == AudioSessionStateExpired { continue; }
                    let id = s.GetProcessId().unwrap_or(0);
                    if let Some(k) = known.iter().find(|k| k.0 == id && id != 0) { if let Some(n) = k.1 { self.sounds[n].all.push((s, v)); } continue; }
                    let (name, icon) = if s.IsSystemSoundsSession() == S_OK { ("System sounds".into(), None) } else {
                        match about(id) { Some(a) => a, None => { known.push((id, None)); continue; } }
                    };
                    let n = apps.iter().position(|a| a.name == name).unwrap_or_else(|| { apps.push(App { name, icon, ..Default::default() }); self.sounds.push(Sounds { all: vec![] }); apps.len() - 1 });
                    self.sounds[n].all.push((s, v));
                    known.push((id, Some(n)));
                }
                Ok(())
            } };
            let _ = list();
            for (a, s) in apps.iter_mut().zip(&self.sounds) { (a.volume, a.muted) = (s.volume(), s.muted()); }
            apps
        }

        fn outputs(&self) -> Vec<Output> {
            let now = self.current().map(|c| c.0);
            let list = || -> Result<Vec<Output>> { unsafe {
                let all = self.all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
                (0..all.GetCount()?).map(|i| { let d = all.Item(i)?; let id = mine(d.GetId()?); Ok(Output { name: name_of(&d), current: Some(&id) == now.as_ref(), id }) }).collect()
            } };
            list().unwrap_or_default()
        }

        pub fn next(&self) -> Option<(String, Option<bool>)> {
            let all = self.outputs();
            let to = all.get(all.iter().position(|o| o.current).map_or(0, |i| i + 1) % all.len().max(1))?;
            Some((to.name.clone(), (all.len() > 1).then(|| self.choose(&to.id))))
        }

        /// Windows has no public call for this. This one has been the same since Windows 7, and every sound switcher uses it.
        fn choose(&self, id: &str) -> bool {
            const CLIENT: GUID = GUID::from_u128(0x870AF99C_171D_4F9E_AF0D_E63DF40C2BC9);
            const CONFIG: GUID = GUID::from_u128(0xF8679F50_850A_41CF_9C72_430F290290C8);
            type Set = unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT;
            let id: Vec<u16> = id.encode_utf16().chain([0]).collect();
            let set = || -> Result<()> { unsafe {
                let any: windows::core::IUnknown = CoCreateInstance(&CLIENT, None, CLSCTX_ALL)?;
                let mut p = std::ptr::null_mut();
                any.query(&CONFIG, &mut p).ok()?;
                let config = windows::core::IUnknown::from_raw(p); // gives it back at the end
                // the eleventh of its own calls, after the three that every such thing has
                let set: Set = std::mem::transmute(*(*(p as *const *const *const c_void)).add(13));
                for role in 0..3 { set(config.as_raw(), PCWSTR(id.as_ptr()), role).ok()?; } // system, media, calls
                Ok(())
            } };
            set().is_ok()
        }

        fn ask(&self, what: &str) -> Option<IWbemClassObject> { unsafe {
            let all = self.screen.as_ref()?.ExecQuery(&BSTR::from("WQL"), &BSTR::from(what), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None).ok()?;
            let (mut one, mut n) = ([None], 0);
            let _ = all.Next(3000, &mut one, &mut n);
            one[0].take()
        } }

        fn speakers(&self) -> Option<IAudioEndpointVolume> { unsafe { self.current()?.1.Activate(CLSCTX_ALL, None) }.ok() }
        pub fn louder(&self, by: f64) -> Option<f64> { unsafe {
            let (v, none) = (self.speakers()?, std::ptr::null());
            let to = (v.GetMasterVolumeLevelScalar().ok()? as f64 + by).clamp(0.0, 1.0);
            v.SetMasterVolumeLevelScalar(to as f32, none).ok()?;
            if to > 0.0 && v.GetMute().is_ok_and(|m| m.as_bool()) { let _ = v.SetMute(false, none); }
            Some(to)
        } }
        pub fn hush(&self) { unsafe { if let Some(v) = self.speakers() { if let Ok(now) = v.GetMute() { let _ = v.SetMute(!now.as_bool(), std::ptr::null()); } } } }
        pub fn brighter(mut self, by: f64) -> Option<f64> {
            self.screen = Self::screen();
            let to = (self.brightness()? + by).clamp(0.0, 1.0);
            self.shine(to)?;
            Some(to)
        }

        /// Nothing: this screen cannot be asked.
        fn brightness(&self) -> Option<f64> { unsafe {
            let (one, mut v) = (self.ask("SELECT CurrentBrightness FROM WmiMonitorBrightness")?, VARIANT::default());
            one.Get(w!("CurrentBrightness"), 0, &mut v, None, None).ok()?;
            Some(u32::try_from(&v).ok()?.min(100) as f64 / 100.0)
        } }

        fn shine(&self, v: f64) -> Option<()> { unsafe {
            let (screen, one, mut path) = (self.screen.as_ref()?, self.ask("SELECT * FROM WmiMonitorBrightnessMethods")?, VARIANT::default());
            one.Get(w!("__PATH"), 0, &mut path, None, None).ok()?;
            let (mut class, mut takes) = (None, None);
            screen.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None).ok()?;
            class?.GetMethod(w!("WmiSetBrightness"), 0, &mut takes, std::ptr::null_mut()).ok()?;
            let with = takes?.SpawnInstance(0).ok()?;
            with.Put(w!("Timeout"), 0, &VARIANT::from(1i32), 0).ok()?;
            with.Put(w!("Brightness"), 0, &VARIANT::from((v * 100.0).round() as u8), 0).ok()?;
            screen.ExecMethod(&BSTR::try_from(&path).ok()?, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &with, None, None).ok()
        } }

        fn screen() -> Option<IWbemServices> { unsafe {
            let at: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
            let s = at.ConnectServer(&BSTR::from("root\\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None).ok()?;
            CoSetProxyBlanket(&s, 10, 0, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE).ok()?; // signed in as you
            Some(s)
        } }
    }

    /// An app's name as it calls itself, and its icon.
    fn about(id: u32) -> Option<(String, Option<Icon>)> { unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        ok.ok()?;
        let path = String::from_utf16_lossy(&b[..n as usize]);
        let short = std::path::Path::new(&path).file_stem()?.to_string_lossy().into_owned();
        Some((describes(PCWSTR(b.as_ptr())).filter(|d| !d.trim().is_empty()).unwrap_or(short), icon(&b)))
    } }

    fn describes(path: PCWSTR) -> Option<String> { unsafe {
        let size = GetFileVersionInfoSizeW(path, None);
        if size == 0 { return None; }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(path, None, size, data.as_mut_ptr() as _).ok()?;
        let read = |what: &str| { // the bytes lie in `data`
            let what: Vec<u16> = what.encode_utf16().chain([0]).collect();
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            (VerQueryValueW(data.as_ptr() as _, PCWSTR(what.as_ptr()), &mut p, &mut n).as_bool() && n > 0).then_some((p as *const u16, n as usize))
        };
        let (l, _) = read("\\VarFileInfo\\Translation")?;
        let (p, n) = read(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", *l, *l.add(1)))?;
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)).trim_end_matches('\0').to_string())
    } }

    fn icon(path: &[u16; 1024]) -> Option<Icon> { unsafe {
        const N: i32 = ICON as i32;
        let mut there = [HICON::default()];
        let mut name = [0u16; 260];
        name.copy_from_slice(&path[..260]);
        if name[259] != 0 || PrivateExtractIconsW(&name, 0, N, N, Some(&mut there), None, 0) != 1 || there[0].is_invalid() { return None; }
        let px = crate::files::pixels(there[0], ICON).map(Arc::new);
        let _ = DestroyIcon(there[0]);
        px
    } }

    impl Desk for Windows {
        fn look(&mut self, m: &mut Mix) {
            // other speakers? Once a second is enough
            if self.looked.is_none_or(|t| t.elapsed().as_millis() > 950) {
                self.looked = Some(Instant::now());
                let now = self.current();
                if now.as_ref().map(|n| &n.0) != self.device.as_ref().map(|d| &d.0) || m.apps.is_none() {
                    self.device = now.and_then(|(id, d)| unsafe { d.Activate(CLSCTX_ALL, None) }.ok().map(|v| (id, d, v)));
                    m.name = self.device.as_ref().map_or("No output".into(), |d| name_of(&d.1));
                    m.apps = Some(self.apps());
                }
            }
            if let Some((_, _, v)) = &self.device { unsafe {
                m.volume = v.GetMasterVolumeLevelScalar().unwrap_or(0.0) as f64;
                m.muted = v.GetMute().is_ok_and(|m| m.as_bool());
            } } else { (m.volume, m.muted) = (0.0, false); }
            if self.screened.is_none() { self.screen = Self::screen(); m.bright = self.brightness(); if m.bright.is_none() { self.screen = None; } self.screened = Some(Instant::now()); }
            if self.screen.is_some() && self.screened.is_none_or(|t| t.elapsed().as_secs() >= 2) { self.screened = Some(Instant::now()); m.bright = self.brightness().or(m.bright); }
        }

        fn carry_out(&mut self, d: &Do, m: &mut Mix) { unsafe {
            let none = std::ptr::null();
            match *d {
                Do::Volume(v) => if let Some((_, _, e)) = &self.device { let _ = e.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0) as f32, none); if v > 0.0 && e.GetMute().is_ok_and(|m| m.as_bool()) { let _ = e.SetMute(false, none); } },
                Do::Mute => if let Some((_, _, e)) = &self.device { if let Ok(now) = e.GetMute() { let _ = e.SetMute(!now.as_bool(), none); } },
                Do::Bright(v) => { self.shine(v); m.bright = Some(v); self.screened = Some(Instant::now()); }
                Do::App(i, _) | Do::AppMute(i) => if let (Some(s), Some(a)) = (self.sounds.get(i), m.apps.as_mut().and_then(|a| a.get_mut(i))) {
                    let quiet = !s.muted();
                    // one of them can end while the page is open; that must not stop the others
                    for (_, v) in &s.all { let _ = if let Do::App(_, to) = *d { v.SetMasterVolume(to.clamp(0.0, 1.0) as f32, none) } else { v.SetMute(quiet, none) }; }
                    (a.volume, a.muted) = (s.volume(), s.muted());
                },
                Do::Outputs(on) => { m.refused = None; m.outputs = on.then(|| self.outputs()); }
                Do::Use(i) => if let Some(o) = m.outputs.as_ref().and_then(|o| o.get(i)) {
                    if o.current || self.choose(&o.id) { m.outputs = None; self.looked = None; } else { m.refused = Some(i); }
                },
            }
        } }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Only looks. How many of each, never their names.
        #[test]
        fn this_pc_can_be_asked() { unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let (mut w, mut m, t) = (Windows::new().unwrap(), Mix::default(), Instant::now());
            w.look(&mut m);
            let apps = m.apps.clone().unwrap();
            println!("{} ms; {} apps with {} sounds, {} with an icon; {} outputs, {} in use; brightness known: {}", t.elapsed().as_millis(), apps.len(), w.sounds.iter().map(|s| s.all.len()).sum::<usize>(), apps.iter().filter(|a| a.icon.is_some()).count(), w.outputs().len(), w.outputs().iter().filter(|o| o.current).count(), m.bright.is_some());
            let cost = |w: &mut Windows, m: &mut Mix| { let t = Instant::now(); w.look(m); t.elapsed().as_secs_f64() * 1000.0 };
            let quick = (0..20).map(|_| cost(&mut w, &mut m)).sum::<f64>() / 20.0;
            (w.looked, w.screened) = (Some(Instant::now() - Duration::from_secs(5)), Some(Instant::now() - Duration::from_secs(5)));
            println!("then {quick:.2} ms, {:.1} ms with the speakers and the brightness, asked of two apps with sounds", cost(&mut w, &mut m));
            assert!((0.0..=1.0).contains(&m.volume) && apps.iter().all(|a| !a.name.is_empty() && (0.0..=1.0).contains(&a.volume)));
        } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_are_carried_out_and_counted() {
        let (tx, rx) = channel();
        let mut v = Volume::start(Some(None), move || { let _ = tx.send(()); });
        let wait = |v: &Volume| { let t = Instant::now(); while !v.up_to_date() && t.elapsed().as_secs() < 3 { let _ = rx.recv_timeout(Duration::from_millis(50)); } v.mix.lock().unwrap().clone() };
        for i in 0..50 { v.order(Do::Volume(i as f64 / 50.0)); }
        v.order(Do::App(1, 0.9));
        v.order(Do::AppMute(1));
        v.order(Do::Outputs(true));
        let m = wait(&v);
        let a = &m.apps.unwrap()[1];
        assert_eq!((m.volume, a.volume, a.muted, m.outputs.unwrap().len(), m.done), (0.98, 0.9, false, 3, 53));
        v.order(Do::Use(1));
        let m = wait(&v);
        assert!(m.outputs.is_none() && m.name.starts_with("Headphones"));
    }
}
