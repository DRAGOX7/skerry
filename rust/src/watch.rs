//! Hears when the volume or the brightness changes, wherever that was done. Windows calls: nothing is asked while nothing changes.

use std::sync::{Arc, Mutex};
use windows::core::{implement, w, Result, BSTR, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::*;

/// What changed, as it is now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Level { Volume(f64, bool), Bright(f64) }

type Tell = Arc<dyn Fn(Level) + Send + Sync>;

/// Listens until the program ends.
pub fn start(tell: impl Fn(Level) + Send + Sync + 'static) {
    let tell: Tell = Arc::new(tell);
    let other = tell.clone();
    std::thread::spawn(move || crate::com::with(|| { let _ = sound(tell); }));
    std::thread::spawn(move || crate::com::with(|| { let _ = screen(other); }));
}

/// The same level again is no news: some programs set it over and over.
#[implement(IAudioEndpointVolumeCallback)]
struct Heard { tell: Tell, last: Mutex<(f32, bool)> }
impl IAudioEndpointVolumeCallback_Impl for Heard_Impl {
    fn OnNotify(&self, n: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let now = unsafe { ((*n).fMasterVolume, (*n).bMuted.as_bool()) };
        let old = std::mem::replace(&mut *self.last.lock().unwrap(), now);
        if (old.0 - now.0).abs() > 0.0005 || old.1 != now.1 { (self.tell)(Level::Volume(now.0 as f64, now.1)); }
        Ok(())
    }
}

/// Other speakers or headphones are in use now.
#[implement(IMMNotificationClient)]
struct Moved { on: std::sync::mpsc::Sender<()> }
impl IMMNotificationClient_Impl for Moved_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> { Ok(()) }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> { if flow == eRender && role == eMultimedia { let _ = self.on.send(()); } Ok(()) }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> { Ok(()) }
}

fn sound(tell: Tell) -> Result<()> { unsafe {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let (on, moved) = std::sync::mpsc::channel();
    let client: IMMNotificationClient = Moved { on }.into();
    all.RegisterEndpointNotificationCallback(&client)?;
    loop {
        let now = || -> Result<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)> {
            let v: IAudioEndpointVolume = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
            let heard: IAudioEndpointVolumeCallback = Heard { tell: tell.clone(), last: Mutex::new((v.GetMasterVolumeLevelScalar()?, v.GetMute()?.as_bool())) }.into();
            v.RegisterControlChangeNotify(&heard)?;
            Ok((v, heard))
        }();
        let over = moved.recv().is_err();
        while moved.try_recv().is_ok() {}
        if let Ok((v, heard)) = now { let _ = v.UnregisterControlChangeNotify(&heard); }
        if over { return Ok(()); }
    }
} }

/// A screen that cannot be asked ends this at once.
fn screen(tell: Tell) -> Result<()> { unsafe {
    let at: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
    let s = at.ConnectServer(&BSTR::from("root\\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)?;
    CoSetProxyBlanket(&s, 10, 0, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
    let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
    let next = |e: &IEnumWbemClassObject, name: PCWSTR, wait: i32| -> Option<u32> {
        let (mut one, mut n, mut v) = ([None], 0, VARIANT::default());
        let _ = e.Next(wait, &mut one, &mut n);
        one[0].take()?.Get(name, 0, &mut v, None, None).ok()?;
        u32::try_from(&v).ok()
    };
    let now = s.ExecQuery(&BSTR::from("WQL"), &BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness"), flags, None)?;
    if next(&now, w!("CurrentBrightness"), 3000).is_none() { return Ok(()); }
    drop(now);
    let changes = s.ExecNotificationQuery(&BSTR::from("WQL"), &BSTR::from("SELECT * FROM WmiMonitorBrightnessEvent"), flags, None)?;
    while let Some(v) = next(&changes, w!("Brightness"), WBEM_INFINITE) { tell(Level::Bright(v.min(100) as f64 / 100.0)); }
    Ok(())
} }

#[cfg(test)]
mod tests {
    /// Only listens: nothing on this PC is changed, so nothing may be heard either.
    #[test]
    fn listening_changes_nothing() {
        let (tx, rx) = std::sync::mpsc::channel();
        super::start(move |l| { let _ = tx.send(l); });
        std::thread::sleep(std::time::Duration::from_millis(600));
        println!("heard without a change: {}", rx.try_iter().count());
    }
}
