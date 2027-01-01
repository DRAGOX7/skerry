//! What the PC is doing: processor, memory, network and battery. Read once a second, and only while its widget is on show.

use std::time::Instant;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::{IfOperStatusUp, NET_LUID_LH};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Now { pub cpu: f64, pub memory: f64, pub used: f64, /** Bytes a second, down and up. Nothing: no network. */ pub net: Option<(f64, f64)> }

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Battery { /** Nothing: this PC has none. */ pub level: Option<f64>, pub charging: bool, pub plugged: bool, pub left: Option<u32> }

pub struct Pulse { idle: u64, total: u64, net: Option<NET_LUID_LH>, at: Option<(Instant, u64, u64)>, pub now: Now }

impl Pulse {
    /// A fresh start, so that the first reading is not an average of a long time.
    pub fn new() -> Self { let mut p = Self { idle: 0, total: 0, net: adapter(), at: None, now: Now::default() }; p.sample(); p }

    pub fn sample(&mut self) {
        let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        let (mut idle, mut kernel, mut user) = Default::default();
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_ok() {
            let (idle, total) = (n(idle), n(kernel) + n(user)); // the kernel's time already has the idle time in it
            if self.total > 0 && total > self.total { self.now.cpu = (1.0 - (idle.saturating_sub(self.idle)) as f64 / (total - self.total) as f64).clamp(0.0, 1.0); }
            (self.idle, self.total) = (idle, total);
        }
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() && m.ullTotalPhys > 0 {
            let used = (m.ullTotalPhys - m.ullAvailPhys) as f64;
            (self.now.memory, self.now.used) = (used / m.ullTotalPhys as f64, used / 1073741824.0);
        }
        self.now.net = self.net.and_then(counted).map(|(down, up)| {
            let now = Instant::now();
            let old = self.at.replace((now, down, up));
            let speed = |o: Option<(Instant, u64, u64)>| { let o = o?; let s = (now - o.0).as_secs_f64(); (s > 0.05).then(|| (down.saturating_sub(o.1) as f64 / s, up.saturating_sub(o.2) as f64 / s)) };
            speed(old).unwrap_or_default()
        });
    }
}

fn counted(id: NET_LUID_LH) -> Option<(u64, u64)> {
    let mut r = MIB_IF_ROW2 { InterfaceLuid: id, ..Default::default() };
    unsafe { GetIfEntry2(&mut r) }.is_ok().then_some((r.InOctets, r.OutOctets))
}

/// The one that reaches the internet. Adding up all of them would count virtual ones twice.
fn adapter() -> Option<NET_LUID_LH> {
    let mut b = vec![0u64; 4096];
    let ask = |b: &mut Vec<u64>| { let mut n = (b.len() * 8) as u32; (unsafe { GetAdaptersAddresses(0, GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER, None, Some(b.as_mut_ptr() as _), &mut n) }, n) };
    let (mut e, n) = ask(&mut b);
    if e == 111 { b = vec![0; n as usize / 8 + 512]; e = ask(&mut b).0; } // it needs more room
    if e != 0 { return None; }
    let (mut a, mut best) = (b.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH, None);
    while let Some(x) = unsafe { a.as_ref() } {
        if x.OperStatus == IfOperStatusUp && !matches!(x.IfType, 24 | 131) && !x.FirstGatewayAddress.is_null() {
            if let Some((got, _)) = counted(x.Luid) { if best.is_none_or(|(most, _)| got > most) { best = Some((got, x.Luid)); } }
        }
        a = x.Next;
    }
    best.map(|b| b.1)
}

pub fn battery() -> Battery {
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() { return Battery::default(); }
    let there = s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100;
    Battery { level: there.then(|| s.BatteryLifePercent as f64 / 100.0), charging: s.BatteryFlag != 255 && s.BatteryFlag & 8 != 0, plugged: s.ACLineStatus == 1, left: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime) }
}

impl Battery {
    pub fn says(&self) -> String {
        let Some(l) = self.level else { return "No battery · plugged in".into() };
        if l >= 0.99 && self.plugged { "Fully charged".into() } else if self.charging { "Charging".into() } else if self.plugged { "Plugged in, not charging".into() }
        else if let Some(s) = self.left { format!("{}h {}m left", s / 3600, s / 60 % 60) } else { "On battery".into() }
    }
}

pub fn size(b: f64) -> String {
    if b >= 1073741824.0 { format!("{:.1} GB", b / 1073741824.0) } else if b >= 1048576.0 { format!("{:.1} MB", b / 1048576.0) } else if b >= 1024.0 { format!("{:.0} KB", b / 1024.0) } else { format!("{b:.0} B") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_that_can_be() {
        let mut p = Pulse::new();
        std::thread::sleep(std::time::Duration::from_millis(120));
        p.sample();
        assert!((0.0..=1.0).contains(&p.now.cpu) && p.now.memory > 0.05 && p.now.memory < 1.0 && p.now.used > 0.5);
        if let Some((d, u)) = p.now.net { assert!(d >= 0.0 && u >= 0.0 && d < 1e10); }
        assert_eq!([size(5.0), size(5000.0), size(1258291.0), size(3e9)], ["5 B", "5 KB", "1.2 MB", "2.8 GB"]);
    }

    #[test]
    fn a_battery_in_words() {
        let b = Battery { level: Some(0.5), charging: false, plugged: false, left: Some(7500) };
        assert_eq!([b.says(), Battery { left: None, ..b }.says(), Battery { plugged: true, ..b }.says(), Battery { plugged: true, charging: true, ..b }.says(), Battery { plugged: true, level: Some(1.0), ..b }.says(), Battery::default().says()],
            ["2h 5m left", "On battery", "Plugged in, not charging", "Charging", "Fully charged", "No battery · plugged in"]);
    }
}
