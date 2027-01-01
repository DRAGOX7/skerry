//! The five daily prayers, worked out on this PC from the position of the sun. Nothing is sent anywhere.
//! The authorities differ in how far below the horizon the sun is at Fajr and Isha; that is the method.

/// Fajr and Isha in degrees below the horizon; no degrees for Isha means minutes after Maghrib.
pub struct Method { pub id: &'static str, pub name: &'static str, fajr: f64, isha: f64, isha_minutes: f64, maghrib_minutes: f64, maghrib_angle: f64, dhuhr_minutes: f64 }

const fn m(id: &'static str, name: &'static str, fajr: f64, isha: f64, isha_minutes: f64, maghrib_minutes: f64, maghrib_angle: f64, dhuhr_minutes: f64) -> Method {
    Method { id, name, fajr, isha, isha_minutes, maghrib_minutes, maghrib_angle, dhuhr_minutes }
}

pub const METHODS: [Method; 16] = [
    m("jordan", "Jordan, Ministry of Awqaf", 18.0, 18.0, 0.0, 5.0, 0.0, 0.0),
    m("makkah", "Umm al-Qura, Makkah", 18.5, 0.0, 90.0, 0.0, 0.0, 0.0),
    m("egypt", "Egyptian Survey Authority", 19.5, 17.5, 0.0, 0.0, 0.0, 0.0),
    m("mwl", "Muslim World League", 18.0, 17.0, 0.0, 0.0, 0.0, 0.0),
    m("karachi", "Karachi", 18.0, 18.0, 0.0, 0.0, 0.0, 0.0),
    m("isna", "North America, ISNA", 15.0, 15.0, 0.0, 0.0, 0.0, 0.0),
    m("kuwait", "Kuwait", 18.0, 17.5, 0.0, 0.0, 0.0, 0.0),
    m("qatar", "Qatar", 18.0, 0.0, 90.0, 0.0, 0.0, 0.0),
    m("dubai", "Emirates", 18.2, 18.2, 0.0, 3.0, 0.0, 3.0),
    m("turkey", "Turkey, Diyanet", 18.0, 17.0, 0.0, 7.0, 0.0, 5.0),
    m("asia", "Malaysia, Indonesia, Singapore", 20.0, 18.0, 0.0, 0.0, 0.0, 0.0),
    m("morocco", "Morocco", 19.0, 17.0, 0.0, 5.0, 0.0, 5.0),
    m("tunisia", "Tunisia", 18.0, 18.0, 0.0, 0.0, 0.0, 0.0),
    m("france", "France, 12 degrees", 12.0, 12.0, 0.0, 0.0, 0.0, 0.0),
    m("russia", "Russia", 16.0, 15.0, 0.0, 0.0, 0.0, 0.0),
    m("tehran", "Tehran", 17.7, 14.0, 0.0, 0.0, 4.5, 0.0),
];
const OTHERS: usize = 3;

/// What the country's own authority uses, as far as it is known here.
pub fn for_country(country: &str) -> usize {
    let id = match country.to_ascii_uppercase().as_str() {
        "JO" | "PS" => "jordan",
        "SA" | "YE" => "makkah",
        "EG" | "SD" | "LY" | "SY" | "LB" | "IQ" => "egypt",
        "PK" | "IN" | "BD" | "AF" => "karachi",
        "US" | "CA" => "isna",
        "KW" => "kuwait",
        "QA" => "qatar",
        "AE" => "dubai",
        "TR" => "turkey",
        "MY" | "ID" | "SG" | "BN" => "asia",
        "MA" => "morocco",
        "TN" => "tunisia",
        "FR" => "france",
        "RU" => "russia",
        "IR" => "tehran",
        _ => "mwl",
    };
    METHODS.iter().position(|m| m.id == id).unwrap_or(OTHERS)
}

pub const NAMES: [&str; 5] = ["Fajr", "Dhuhr", "Asr", "Maghrib", "Isha"];

/// The noon prayer on a Friday goes by another name. `at`: on the clock of this place.
pub fn name(i: usize, at: i64) -> &'static str { if i == 1 && at.div_euclid(86400).rem_euclid(7) == 4 { "Jumu'ah" } else { NAMES[i] } }

/// How you want them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Way { pub lat: f64, pub lon: f64, pub method: usize, pub hanafi: bool, pub adjust: [i64; 5] }

fn sin(d: f64) -> f64 { d.to_radians().sin() }
fn cos(d: f64) -> f64 { d.to_radians().cos() }

/// How far the sun stands north or south, and how far a sundial is off.
fn sun(jd: f64) -> (f64, f64) {
    let d = jd - 2451545.0;
    let (g, q) = ((357.529 + 0.98560028 * d).rem_euclid(360.0), (280.459 + 0.98564736 * d).rem_euclid(360.0));
    let (l, e) = ((q + 1.915 * sin(g) + 0.020 * sin(2.0 * g)).rem_euclid(360.0), 23.439 - 0.00000036 * d);
    let ra = (cos(e) * sin(l)).atan2(cos(l)).to_degrees() / 15.0;
    ((sin(e) * sin(l)).asin().to_degrees(), q / 15.0 - ra.rem_euclid(24.0))
}

fn noon_at(jd: f64, guess: f64) -> f64 { (12.0 - sun(jd + guess / 24.0).1).rem_euclid(24.0) }

/// When the sun is this far below the horizon (above, when negative).
fn sun_at(jd: f64, lat: f64, angle: f64, guess: f64, morning: bool) -> f64 {
    let dec = sun(jd + guess / 24.0).0;
    let t = ((-sin(angle) - sin(dec) * sin(lat)) / (cos(dec) * cos(lat))).acos().to_degrees() / 15.0;
    noon_at(jd, guess) + if morning { -t } else { t }
}

/// When a shadow is as long as the thing itself (or twice), on top of its length at noon.
fn shadow(jd: f64, lat: f64, factor: f64, guess: f64) -> f64 {
    let dec = sun(jd + guess / 24.0).0;
    sun_at(jd, lat, -(1.0 / (factor + (lat - dec).abs().to_radians().tan())).atan().to_degrees(), guess, false)
}

/// The five times of a day, in seconds of the clock that is the same everywhere. Nothing where the sun does not rise or set.
/// `long`: whether Isha waits two hours, as in Makkah in Ramadan.
pub fn day(day: i64, way: &Way, long: bool) -> Option<[i64; 5]> {
    let (m, lat) = (&METHODS[way.method.min(15)], way.lat);
    let jd = day as f64 + 2305813.5 - way.lon / 360.0;
    let (mut fajr, mut rise, mut noon, mut asr, mut set, mut maghrib, mut isha) = (5.0, 6.0, 12.0, 13.0, 18.0, 18.0, 18.0);
    // first guesses in hours of the sun, then corrected with where it is at that very moment
    for _ in 0..3 {
        fajr = sun_at(jd, lat, m.fajr, fajr, true);
        rise = sun_at(jd, lat, 0.833, rise, true);
        noon = noon_at(jd, noon);
        asr = shadow(jd, lat, if way.hanafi { 2.0 } else { 1.0 }, asr);
        set = sun_at(jd, lat, 0.833, set, false);
        maghrib = if m.maghrib_angle > 0.0 { sun_at(jd, lat, m.maghrib_angle, maghrib, false) } else { set };
        isha = if m.isha > 0.0 { sun_at(jd, lat, m.isha, isha, false) } else { set };
        if rise.is_nan() || set.is_nan() || asr.is_nan() { return None; }
        if fajr.is_nan() { fajr = 5.0; } // sorted out below
        if isha.is_nan() { isha = 18.0; }
        if maghrib.is_nan() { maghrib = set; }
    }
    // far north and south the sky may never get dark in summer: then Fajr and Isha take a share of the night instead
    let night = rise + 24.0 - set;
    fajr = sun_at(jd, lat, m.fajr, fajr, true).max(rise - m.fajr / 60.0 * night); // the greater one, or the one that is a number
    maghrib += m.maghrib_minutes / 60.0;
    isha = if m.isha > 0.0 { sun_at(jd, lat, m.isha, isha, false).min(set + m.isha / 60.0 * night) } else { maghrib + if long { 2.0 } else { m.isha_minutes / 60.0 } };
    noon += m.dhuhr_minutes / 60.0;
    if m.id == "turkey" { asr += 4.0 / 60.0; } // the margin Diyanet adds
    let mut i = 0;
    Some([fajr, noon, asr, maghrib, isha].map(|h| { i += 1; day * 86400 + (((h - way.lon / 15.0) * 60.0 + 0.5).floor() as i64 + way.adjust[i - 1]) * 60 }))
}

/// Whether Isha waits longer: with Makkah's method, in Ramadan.
pub fn long(day: i64, method: usize) -> bool {
    use windows::Foundation::DateTime;
    use windows::Globalization::*;
    if METHODS.get(method).is_none_or(|m| m.id != "makkah") { return false; }
    let month = || -> windows::core::Result<i32> {
        let c = Calendar::new()?;
        c.ChangeCalendarSystem(&CalendarIdentifiers::UmAlQura()?)?;
        c.ChangeTimeZone(&"Etc/UTC".into())?;
        c.SetDateTime(DateTime { UniversalTime: (day * 86400 + 43200) * 10_000_000 })?;
        c.Month()
    };
    month().is_ok_and(|m| m == 9)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Prayer { pub i: usize, pub at: i64 }

/// The next one, and today's five. For five minutes the one that just came counts as now.
#[derive(Clone, Default)]
pub struct Next { pub next: Option<Prayer>, pub today: Option<[i64; 5]> }

/// The times of a few days around now, kept so they are not worked out again and again.
#[derive(Default)]
pub struct Times { of: Option<(i64, Way)>, days: [Option<[i64; 5]>; 3] }

impl Times {
    /// `here`: the clock of this place. `utc`: the same moment on the common one.
    pub fn look(&mut self, way: &Way, here: i64, utc: i64) -> Next {
        let today = here.div_euclid(86400);
        if self.of != Some((today, *way)) {
            self.of = Some((today, *way));
            let mut d = today - 2;
            self.days = [(); 3].map(|_| { d += 1; day(d, way, long(d, way.method)) });
        }
        let next = self.days.iter().flatten().flat_map(|d| d.iter().enumerate()).map(|(i, at)| Prayer { i, at: *at }).find(|p| p.at + 300 > utc);
        Next { next, today: self.days[1] }
    }
}

/// How long until then, in words. `left` in seconds.
pub fn until(left: i64) -> String {
    let n = (left + 59).div_euclid(60);
    if left <= 0 { "Now".into() } else if n < 60 { format!("in {n} min") } else if n % 60 == 0 { format!("in {} h", n / 60) } else { format!("in {} h {} min", n / 60, n % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::when::{day_of, stamp};

    const LONDON: Way = Way { lat: 51.48, lon: 0.0, method: 3, hanafi: false, adjust: [0; 5] };

    #[test]
    fn the_same_as_todays_app() { // SKERRY_PRAYERS: a table that the app itself wrote
        let Ok(file) = std::env::var("SKERRY_PRAYERS") else { return };
        let (mut n, mut worst) = (0, 0);
        for l in std::fs::read_to_string(file).unwrap().lines() {
            let c: Vec<_> = l.split('\t').collect();
            let d: Vec<i64> = c[0].split('-').map(|x| x.parse().unwrap()).collect();
            let d = day_of(d[0], d[1], d[2]);
            let way = Way { lat: c[1].parse().unwrap(), lon: c[2].parse().unwrap(), method: METHODS.iter().position(|m| m.id == c[3]).unwrap(), hanafi: c[4] == "1", adjust: [0, 1, -2, 3, 0] };
            let ours = day(d, &way, long(d, way.method));
            if c[5] == "-" { assert!(ours.is_none(), "{l}"); continue; }
            let theirs: Vec<i64> = c[5..].iter().map(|x| x.parse().unwrap()).collect();
            for (a, b) in ours.unwrap_or_else(|| panic!("{l}")).iter().zip(&theirs) { worst = worst.max((a - b).abs()); assert!((a - b).abs() <= 60, "{l} {a} {b}"); }
            n += 1;
        }
        println!("{n} days the same, at most {worst} s apart");
    }

    #[test]
    fn finds_the_next_one() {
        let d = day_of(2026, 3, 9);
        let mut t = Times::default();
        let at = |h: i64, m: i64| d * 86400 + h * 3600 + m * 60;
        let n = t.look(&LONDON, at(13, 20), at(13, 20));
        let today = n.today.unwrap();
        assert_eq!(n.next, Some(Prayer { i: 2, at: today[2] }));
        assert!(today.windows(2).all(|w| w[0] < w[1]), "{:?}", today.map(stamp));
        assert_eq!(t.look(&LONDON, today[2] + 299, today[2] + 299).next.unwrap().i, 2);
        assert_eq!(t.look(&LONDON, today[2] + 300, today[2] + 300).next.unwrap().i, 3);
        let late = t.look(&LONDON, at(23, 50), at(23, 50)).next.unwrap();
        assert!(late.i == 0 && late.at > at(24, 0));
        assert!(t.look(&Way { lat: 78.0, ..LONDON }, day_of(2026, 6, 20) * 86400, day_of(2026, 6, 20) * 86400).next.is_none());
    }

    #[test]
    fn words() {
        assert_eq!([0, 30, 60, 61, 3540, 3600, 7500].map(until), ["Now", "in 1 min", "in 1 min", "in 2 min", "in 59 min", "in 1 h", "in 2 h 5 min"]);
        assert_eq!((name(1, day_of(2026, 3, 13) * 86400), name(1, day_of(2026, 3, 12) * 86400)), ("Jumu'ah", "Dhuhr"));
        assert_eq!((METHODS[for_country("jo")].id, METHODS[for_country("")].id), ("jordan", "mwl"));
        assert!(long(day_of(2026, 3, 1), 1) && !long(day_of(2026, 6, 1), 1) && !long(day_of(2026, 3, 1), 0));
    }
}
