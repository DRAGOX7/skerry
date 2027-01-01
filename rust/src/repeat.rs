//! When something that repeats comes round again. Times are seconds on the clock of this place, so 9:00 stays 9:00 when the clocks change.

use std::sync::OnceLock;
use windows::core::{w, PCWSTR};
use windows::Win32::Globalization::GetUserDefaultGeoName;
use windows::Win32::System::Time::{GetDynamicTimeZoneInformation, DYNAMIC_TIME_ZONE_INFORMATION};

pub const DAY: i64 = 86400;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Repeat { Daily, Weekdays, Weekly }

impl Repeat {
    pub fn name(self) -> &'static str { match self { Repeat::Daily => "day", Repeat::Weekdays => "weekdays", Repeat::Weekly => "week" } }
    pub fn known(s: &str) -> Option<Self> { [Repeat::Daily, Repeat::Weekdays, Repeat::Weekly].into_iter().find(|r| r.name() == s) }
    fn step(self) -> i64 { if self == Repeat::Weekly { 7 * DAY } else { DAY } }
}

/// True where the working week is Sunday to Thursday. Windows does not say; where the clock is tells it best.
fn friday_off() -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    *KNOWN.get_or_init(|| unsafe {
        const ZONES: [&str; 10] = ["Jordan", "Arab", "Arabic", "Egypt", "Syria", "West Bank", "Israel", "Libya", "Sudan", "Bangladesh"];
        const REGIONS: [PCWSTR; 3] = [w!("DZ"), w!("OM"), w!("MV")]; // these share a zone with places that rest on Sunday
        let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
        GetDynamicTimeZoneInformation(&mut z);
        let zone = PCWSTR(z.TimeZoneKeyName.as_ptr()).to_string().unwrap_or_default();
        let mut b = [0u16; 16];
        GetUserDefaultGeoName(&mut b);
        ZONES.iter().any(|n| zone.strip_suffix(" Standard Time") == Some(n)) || REGIONS.iter().any(|r| r.as_wide() == PCWSTR(b.as_ptr()).as_wide())
    })
}

/// The first day of 1601 was a Monday; Sunday is 0 here.
fn works(at: i64, friday_off: bool) -> bool { let d = (at.div_euclid(DAY) + 1).rem_euclid(7); d != 6 && d != if friday_off { 5 } else { 0 } }

/// The first time after `after` that something first set for `at` comes round.
pub fn next(at: i64, r: Repeat, after: i64) -> i64 { after_that(at, r, after, friday_off()) }

fn after_that(mut at: i64, r: Repeat, after: i64, friday_off: bool) -> i64 {
    if at <= after { at += (after - at) / r.step() * r.step(); }
    while at <= after || r == Repeat::Weekdays && !works(at, friday_off) { at += r.step(); }
    at
}

/// The last time it came round, up to now.
pub fn latest(at: i64, r: Repeat, now: i64) -> i64 {
    let mut last = at + (now - at).max(0) / r.step() * r.step();
    while r == Repeat::Weekdays && !works(last, friday_off()) && last > at { last -= DAY; }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_round() {
        let nine = 9 * 3600; // Monday the 1st of January 1601
        assert_eq!(next(nine, Repeat::Daily, nine), nine + DAY);
        assert_eq!(next(nine, Repeat::Daily, nine - 1), nine);
        assert_eq!(next(nine, Repeat::Weekly, nine + 20 * DAY), nine + 21 * DAY);
        assert_eq!(latest(nine, Repeat::Daily, nine + 5 * DAY + 60), nine + 5 * DAY);
        assert_eq!(latest(nine, Repeat::Weekly, nine - 60), nine);
        // after Thursday: Friday, or Sunday where that is a working day
        assert_eq!((after_that(nine, Repeat::Weekdays, nine + 3 * DAY, false), after_that(nine, Repeat::Weekdays, nine + 3 * DAY, true)), (nine + 4 * DAY, nine + 6 * DAY));
        assert_eq!(after_that(nine, Repeat::Weekdays, nine + 4 * DAY, false), nine + 7 * DAY);
    }
}
