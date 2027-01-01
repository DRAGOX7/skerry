//! Between the clock of this place, the clocks of others and the one that is the same everywhere. All in seconds since 1601.

use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::{s, w};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Time::*;

pub type Zone = DYNAMIC_TIME_ZONE_INFORMATION;

fn parts(at: i64) -> SYSTEMTIME {
    let ticks = at.max(0) * 10_000_000;
    let mut t = SYSTEMTIME::default();
    let _ = unsafe { FileTimeToSystemTime(&FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, &mut t) };
    t
}

fn whole(t: &SYSTEMTIME) -> i64 {
    let mut f = FILETIME::default();
    let _ = unsafe { SystemTimeToFileTime(t, &mut f) };
    ((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64) / 10_000_000
}

/// `z`: nothing is the clock of this PC.
pub fn to_utc(at: i64, z: Option<&Zone>) -> i64 {
    let mut t = SYSTEMTIME::default();
    match unsafe { TzSpecificLocalTimeToSystemTimeEx(z.map(|z| z as _), &parts(at), &mut t) } { Ok(()) => whole(&t), Err(_) => at }
}

pub fn from_utc(at: i64, z: Option<&Zone>) -> i64 {
    let mut t = SYSTEMTIME::default();
    match unsafe { SystemTimeToTzSpecificLocalTimeEx(z.map(|z| z as _), &parts(at), &mut t) } { Ok(()) => whole(&t), Err(_) => at }
}

pub const UNIX: i64 = 11_644_473_600;

fn key(z: &Zone) -> String { String::from_utf16_lossy(z.TimeZoneKeyName.split(|c| *c == 0).next().unwrap()) } // what follows the end can be anything

/// Windows' own name for a zone that a calendar calls "Europe/Oslo".
fn windows_name(id: &str) -> Option<String> {
    type Ask = unsafe extern "C" fn(*const u16, i32, *mut u16, i32, *mut i32) -> i32;
    unsafe {
        // only looked for when a calendar needs it: it is large
        let lib = LoadLibraryExW(w!("icu.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let ask: Ask = std::mem::transmute(GetProcAddress(lib, s!("ucal_getWindowsTimeZoneID"))?);
        let (id, mut b, mut bad) = (id.encode_utf16().collect::<Vec<_>>(), [0u16; 128], 0);
        let n = ask(id.as_ptr(), id.len() as i32, b.as_mut_ptr(), 128, &mut bad);
        (bad <= 0 && n > 0 && n < 128).then(|| String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// A zone by either of its names. Nothing when nobody knows it.
pub fn named(id: &str) -> Option<Zone> {
    thread_local! { static KNOWN: RefCell<HashMap<String, Option<Zone>>> = Default::default(); }
    KNOWN.with(|k| *k.borrow_mut().entry(id.to_string()).or_insert_with(|| {
        let of = |name: &str| { let (mut i, mut z) = (0, Zone::default()); while unsafe { EnumDynamicTimeZoneInformation(i, &mut z) } == 0 { if key(&z).eq_ignore_ascii_case(name) { return Some(z); } i += 1; z = Zone::default(); } None };
        of(id).or_else(|| of(&windows_name(id)?))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::when::{day_of, stamp};

    #[test]
    fn clocks_of_other_places() {
        let at = |y, m, d, h: i64, mi: i64| day_of(y, m, d) * 86400 + h * 3600 + mi * 60;
        let (ny, oslo) = (named("America/New_York").unwrap(), named("W. Europe Standard Time").unwrap());
        assert_eq!(stamp(to_utc(at(2026, 7, 1, 9, 0), Some(&ny))), "2026-07-01T13:00:00");
        assert_eq!(stamp(to_utc(at(2026, 1, 5, 9, 0), Some(&ny))), "2026-01-05T14:00:00");
        assert_eq!(stamp(from_utc(at(2026, 7, 1, 13, 0), Some(&oslo))), "2026-07-01T15:00:00");
        assert_eq!(stamp(from_utc(to_utc(at(2026, 3, 8, 2, 30), Some(&ny)), Some(&ny))), "2026-03-08T03:30:00"); // the hour that is skipped
        assert!(named("Nowhere/Land").is_none() && named("Europe/Oslo").is_some());
        let t = at(2026, 5, 5, 5, 5); assert_eq!(from_utc(to_utc(t, None), None), t);
    }
}
