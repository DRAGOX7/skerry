//! Bluetooth: a paired device connects or disconnects, and how full its battery is.

use crate::com;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::core::{Result, HSTRING};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher};
use windows::Foundation::{IReference, TypedEventHandler};

type Tell = Arc<dyn Fn(String, bool) + Send + Sync>;

/// Names by what Windows calls them, and what was said about each name last.
#[derive(Default)]
struct Known { names: Vec<(String, String)>, said: Vec<(String, bool, Instant)> }
impl Known {
    fn came(&mut self, id: String, name: String) { self.names.retain(|n| n.0 != id); self.names.push((id, name)); }
    fn went(&mut self, id: &str) -> Option<String> { let i = self.names.iter().position(|n| n.0 == id)?; Some(self.names.remove(i).1) }
    /// Headphones are there twice, as an old and as a new kind of device: that is said once.
    fn news(&mut self, name: &str, on: bool) -> bool {
        if name.trim().is_empty() { return false; }
        self.said.retain(|s| s.2.elapsed().as_secs() < 10);
        let new = !self.said.iter().any(|s| s.0 == name && s.1 == on);
        if new { self.said.push((name.into(), on, Instant::now())); }
        new
    }
}

pub struct Near(Arc<Mutex<Vec<DeviceWatcher>>>, Arc<AtomicBool>);
impl Drop for Near { fn drop(&mut self) { self.1.store(true, Relaxed); let all = std::mem::take(&mut *self.0.lock().unwrap()); std::thread::spawn(move || com::with(|| for w in all { let _ = w.Stop(); })); } }

pub fn watch(tell: impl Fn(String, bool) + Send + Sync + 'static) -> Near {
    let n = Near(Arc::default(), Arc::default());
    let (all, over, tell, known) = (n.0.clone(), n.1.clone(), Arc::new(tell) as Tell, Arc::new(Mutex::new(Known::default())));
    std::thread::spawn(move || com::with(|| {
        let on = BluetoothConnectionStatus::Connected;
        for which in [BluetoothDevice::GetDeviceSelectorFromConnectionStatus(on), BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(on)] {
            let Ok(w) = which.and_then(|q| follow(&q, tell.clone(), known.clone())) else { continue };
            let mut all = all.lock().unwrap();
            if over.load(Relaxed) { let _ = w.Stop(); return; }
            all.push(w);
        }
    }));
    n
}

fn follow(which: &HSTRING, tell: Tell, known: Arc<Mutex<Known>>) -> Result<DeviceWatcher> {
    let w = DeviceInformation::CreateWatcherAqsFilter(which)?;
    // those that were connected before are no news
    let ready = Arc::new(AtomicBool::new(false));
    let (r, k, t) = (ready.clone(), known.clone(), tell.clone());
    w.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, d| {
        let Some(d) = d.as_ref() else { return Ok(()) };
        let name = d.Name()?.to_string();
        let news = { let mut k = k.lock().unwrap(); k.came(d.Id()?.to_string(), name.clone()); r.load(Relaxed) && k.news(&name, true) };
        if news { t(name, true); }
        Ok(())
    }))?;
    w.Removed(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, d| {
        let Some(d) = d.as_ref() else { return Ok(()) };
        let gone = { let mut k = known.lock().unwrap(); k.went(&d.Id()?.to_string()).filter(|n| k.news(n, false)) };
        if let Some(n) = gone { tell(n, false); }
        Ok(())
    }))?;
    w.Updated(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(|_, _| Ok(())))?; // Windows keeps the list right only if someone listens
    w.EnumerationCompleted(&TypedEventHandler::<DeviceWatcher, windows::core::IInspectable>::new(move |_, _| { ready.store(true, Relaxed); Ok(()) }))?;
    w.Start()?;
    Ok(w)
}

/// How full its battery is, in percent, if it tells Windows. Takes a moment: not for the island's own thread.
pub fn level(name: &str) -> Option<u8> {
    use windows::core::{Interface, GUID};
    const LEVEL: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
    const WHOLE: &str = "System.Devices.ContainerId";
    fn of<T: windows::core::RuntimeType + 'static>(d: &DeviceInformation, what: &str) -> Option<T> { d.Properties().ok()?.Lookup(&HSTRING::from(what)).ok()?.cast::<IReference<T>>().ok()?.Value().ok() }
    com::with(|| -> Result<Option<u8>> {
        let what = windows_collections::IIterable::<HSTRING>::from(vec![HSTRING::from(LEVEL), HSTRING::from(WHOLE)]);
        let all = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&HSTRING::from("System.Devices.DeviceInstanceId:~<\"BTH\""), &what, DeviceInformationKind::Device)?.join()?;
        let all: Vec<_> = (0..all.Size()?).filter_map(|i| all.GetAt(i).ok()).map(|d| (d.Name().map(|n| n.to_string()).unwrap_or_default(), of::<GUID>(&d, WHOLE), d)).collect();
        // the level is on one of several entries of the same device, often under another name
        let same: Vec<_> = all.iter().filter(|d| d.0 == name).filter_map(|d| d.1).collect();
        Ok(all.iter().filter(|d| d.0.to_lowercase().starts_with(&name.to_lowercase()) || d.1.is_some_and(|g| same.contains(&g))).find_map(|d| of::<u8>(&d.2, LEVEL).filter(|l| *l <= 100)))
    })?.ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headphones_are_named_once() {
        let mut k = Known::default();
        k.came("old".into(), "Buds".into());
        k.came("new".into(), "Buds".into());
        assert!(k.news("Buds", true) && !k.news("Buds", true) && !k.news(" ", true));
        assert_eq!((k.went("old"), k.went("old")), (Some("Buds".into()), None));
        assert!(k.news("Buds", false) && !k.news("Buds", false) && !k.news("Buds", true), "on and off are two things");
        k.said.iter_mut().for_each(|s| s.2 -= std::time::Duration::from_secs(11));
        assert!(k.news("Buds", true));
    }
}
