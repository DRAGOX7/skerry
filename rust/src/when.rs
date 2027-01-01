//! Dates and times as the PC's own region writes them.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Globalization::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};

#[derive(Clone, PartialEq, Default)]
pub struct Day { pub name: String, pub number: u16 }

#[derive(Clone, PartialEq, Default)]
pub struct When { pub month: String, pub days: Vec<Day>, pub time: String, pub date: String }

fn date(t: &SYSTEMTIME, picture: PCWSTR) -> String {
    let mut b = [0u16; 80];
    let n = unsafe { GetDateFormatEx(None, ENUM_DATE_FORMATS_FLAGS(0), Some(t), picture, Some(&mut b), None) };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}

fn later(t: &SYSTEMTIME, days: i64) -> SYSTEMTIME {
    unsafe {
        let (mut f, mut out) = (FILETIME::default(), *t);
        let _ = SystemTimeToFileTime(t, &mut f);
        let ticks = ((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64) + days * 864_000_000_000;
        let _ = FileTimeToSystemTime(&FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, &mut out);
        out
    }
}

/// Seconds since 1970, the same everywhere.
pub fn utc() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// Seconds on the clock of this place, since 1601.
pub fn local() -> f64 {
    let mut f = FILETIME::default();
    unsafe { let _ = SystemTimeToFileTime(&GetLocalTime(), &mut f); }
    ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7
}

/// A time of day as this PC writes it, from minutes since 1601 (or since midnight). With its day when it was not today.
pub fn say(minutes: i64, today: bool) -> String {
    let t = SYSTEMTIME { wYear: 2026, wMonth: 1, wDay: 1, wHour: (minutes / 60).rem_euclid(24) as u16, wMinute: minutes.rem_euclid(60) as u16, ..Default::default() };
    let mut b = [0u16; 80];
    let n = unsafe { GetTimeFormatEx(None, TIME_NOSECONDS, Some(&t), None, Some(&mut b)) };
    let time = String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]);
    if today { return time; }
    let mut day = [0u16; 32];
    let n = unsafe { GetLocaleInfoEx(None, LOCALE_SABBREVDAYNAME1 + minutes.div_euclid(1440).rem_euclid(7) as u32, Some(&mut day)) }; // 1601 began on a Monday
    format!("{} {time}", String::from_utf16_lossy(&day[..(n - 1).max(0) as usize]))
}

/// The day a date falls on, counted from the first of 1601.
pub fn day_of(y: i64, m: i64, d: i64) -> i64 {
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) }; // a year from March to February ends with the odd day
    365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * m + 2) / 5 + d - 1 - 584_694
}

/// Year, month and day.
pub fn date_of(day: i64) -> (i64, i64, i64) {
    let d = day + 584_694;
    let (era, d) = (d.div_euclid(146_097), d.rem_euclid(146_097));
    let y = (d - d / 1460 + d / 36524 - d / 146_096) / 365;
    let d = d - (365 * y + y / 4 - y / 100);
    let m = (5 * d + 2) / 153;
    (era * 400 + y + (m > 9) as i64, if m < 10 { m + 3 } else { m - 9 }, d - (153 * m + 2) / 5 + 1)
}

#[cfg(test)]
pub fn stamp(at: i64) -> String { let ((y, m, d), s) = (date_of(at.div_euclid(86400)), at.rem_euclid(86400)); format!("{y}-{m:02}-{d:02}T{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) }

fn written(day: i64, picture: PCWSTR) -> String { let (y, m, d) = date_of(day); date(&SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: d as u16, ..Default::default() }, picture) }

/// "Mon"
pub fn short_day(day: i64) -> String { written(day, w!("ddd")) }

/// The day in words, as it is said today.
pub fn day_text(at: i64, now: i64) -> String {
    let day = at.div_euclid(86400);
    match day - now.div_euclid(86400) { 0 => "Today".into(), 1 => "Tomorrow".into(), -1 => "Yesterday".into(), 2..=6 => written(day, w!("dddd")), _ => written(day, w!("ddd, MMM d")) }
}

fn time_text(at: i64) -> String { say(at.div_euclid(60), true) }

/// The short form at the end of a row.
pub fn row_time(at: i64, now: i64) -> String {
    let day = at.div_euclid(86400);
    match day - now.div_euclid(86400) { 0 => time_text(at), 1 => format!("Tomorrow {}", time_text(at)), n if n < 7 => format!("{} {}", written(day, w!("ddd")), time_text(at)), _ => written(day, w!("MMM d")) }
}

pub fn when_text(at: i64, now: i64) -> String { format!("{} {}", day_text(at, now), time_text(at)) }

/// The hour alone as it is read here, and whether the clock has two halves.
pub fn hour_text(at: i64) -> String {
    let t = SYSTEMTIME { wYear: 2026, wMonth: 1, wDay: 1, wHour: at.div_euclid(3600).rem_euclid(24) as u16, ..Default::default() };
    let mut b = [0u16; 80];
    let cut = |b: &[u16], n: i32| String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]);
    unsafe {
        let twelve = { let n = GetLocaleInfoEx(None, LOCALE_SSHORTTIME, Some(&mut b)); cut(&b, n).contains('h') };
        let n = GetTimeFormatEx(None, Default::default(), Some(&t), if twelve { w!("h tt") } else { w!("HH") }, Some(&mut b));
        cut(&b, n)
    }
}

pub fn now() -> When {
    let t = unsafe { GetLocalTime() };
    let mut b = [0u16; 80];
    let n = unsafe { GetTimeFormatEx(None, TIME_NOSECONDS, Some(&t), None, Some(&mut b)) };
    let days = (-2..=2).map(|i| {
        let d = later(&t, i);
        let mut name = [0u16; 32];
        // Windows counts these from Monday, the date from Sunday
        let n = unsafe { GetLocaleInfoEx(None, LOCALE_SSHORTESTDAYNAME1 + (d.wDayOfWeek as u32 + 6) % 7, Some(&mut name)) };
        let mut name = String::from_utf16_lossy(&name[..(n - 1).max(0) as usize]).to_uppercase();
        if name.is_ascii() { name.truncate(1); } // T, as the C# island has it, not TU
        Day { name, number: d.wDay }
    }).collect();
    When { month: date(&t, w!("MMMM")), days, time: String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]), date: date(&t, w!("dddd, MMM d")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_go_over_the_end_of_a_year() {
        let t = SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 31, wHour: 12, ..Default::default() };
        let d = later(&t, 2);
        assert_eq!((d.wYear, d.wMonth, d.wDay, d.wDayOfWeek), (2027, 1, 2, 6));
    }

    #[test]
    fn dates_and_days_agree() {
        assert_eq!((day_of(1601, 1, 1), day_of(1970, 1, 1), day_of(2026, 12, 31) + 1), (0, 134_774, day_of(2027, 1, 1)));
        for d in (0..200_000).step_by(13) { let (y, m, n) = date_of(d); assert_eq!(day_of(y, m, n), d); assert!((1..=12).contains(&m) && (1..=31).contains(&n)); }
        assert_eq!((date_of(day_of(2028, 2, 29)), date_of(day_of(2027, 2, 29))), ((2028, 2, 29), (2027, 3, 1)));
        assert_eq!(day_text(day_of(2027, 1, 1) * 86400, day_of(2026, 12, 31) * 86400), "Tomorrow");
    }

    #[test]
    fn today_has_its_own_name() {
        let t = unsafe { GetLocalTime() };
        let mut b = [0u16; 32];
        let n = unsafe { GetLocaleInfoEx(None, LOCALE_SABBREVDAYNAME1 + (t.wDayOfWeek as u32 + 6) % 7, Some(&mut b)) };
        let name = String::from_utf16_lossy(&b[..n as usize - 1]);
        assert!(say((local() / 60.0) as i64, false).starts_with(&name) && !say(420, true).is_empty());
    }

    #[test]
    fn five_days_with_names() { let w = now(); assert_eq!(w.days.len(), 5); assert!(w.days.iter().all(|d| !d.name.is_empty()) && !w.time.is_empty() && !w.date.is_empty()); }
}
