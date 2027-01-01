//! The weather, from Open-Meteo (free, no key). Where you are comes from Windows and is rounded to about a kilometre before it leaves the PC.

use crate::{json, when};

#[derive(Clone, PartialEq, Debug)]
pub struct Ahead { pub day: i64, pub code: i64, pub high: f64, pub low: f64 }
#[derive(Clone, PartialEq, Debug)]
pub struct Sky { pub temp: f64, pub high: f64, pub low: f64, pub code: i64, pub day: bool, pub ahead: Vec<Ahead> }
/// A place you chose.
#[derive(Clone, PartialEq, Debug)]
pub struct Place { pub name: String, pub lat: f64, pub lon: f64, pub country: String }

/// Its sign and its name.
pub fn describe(code: i64, day: bool) -> (&'static str, &'static str) {
    match code {
        0 => (if day { "☀" } else { "☾" }, "Clear"),
        1 => (if day { "⛅" } else { "☾" }, "Mostly clear"),
        2 => (if day { "⛅" } else { "☾" }, "Partly cloudy"),
        3 => ("☁", "Cloudy"),
        45 | 48 => ("≋", "Fog"),
        51..=57 => ("☂", "Drizzle"),
        61..=67 | 80..=82 => ("☂", "Rain"),
        71..=77 | 85 | 86 => ("❄", "Snow"),
        95..=99 => ("ϟ", "Thunderstorm"),
        _ => ("☁", "—"),
    }
}

fn near(v: f64) -> f64 { (v * 100.0).round() / 100.0 }

pub fn address(lat: f64, lon: f64, fahrenheit: bool) -> String {
    format!("https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=6{}", near(lat), near(lon), if fahrenheit { "&temperature_unit=fahrenheit" } else { "" })
}

pub fn read(b: &[u8]) -> Option<Sky> {
    let num = |path: &[&str]| json::at(b, path).and_then(json::number);
    let list = |name| json::at(b, &["daily", name]).map(json::items);
    let (dates, codes, highs, lows) = (list("time")?, list("weather_code")?, list("temperature_2m_max")?, list("temperature_2m_min")?);
    let one = |l: &[&[u8]], i: usize| l.get(i).and_then(|v| json::number(v));
    let ahead = (1..dates.len()).filter_map(|i| {
        let d = json::text(dates[i])?;
        let mut d = d.split('-').map(|n| n.parse().ok());
        Some(Ahead { day: when::day_of(d.next()??, d.next()??, d.next()??), code: one(&codes, i)? as i64, high: one(&highs, i)?, low: one(&lows, i)? })
    }).collect();
    Some(Sky { temp: num(&["current", "temperature_2m"])?, code: num(&["current", "weather_code"])? as i64, day: num(&["current", "is_day"])? == 1.0, high: one(&highs, 0)?, low: one(&lows, 0)?, ahead })
}

pub fn city_address(name: &str) -> String { format!("https://geocoding-api.open-meteo.com/v1/search?count=1&name={}", crate::web::escape(name)) }

pub fn read_city(b: &[u8]) -> Result<Place, &'static str> {
    if json::at(b, &[]).is_none_or(|b| b.first() != Some(&b'{')) { return Err(OFFLINE); }
    let all = json::at(b, &["results"]).map(json::items).unwrap_or_default();
    let Some(r) = all.first() else { return Err("No city with that name") };
    let word = |n| json::at(r, &[n]).and_then(json::text);
    let num = |n| json::at(r, &[n]).and_then(json::number).ok_or(OFFLINE);
    let name = word("name").ok_or(OFFLINE)?;
    let name = word("country").map_or(name.clone(), |c| format!("{name}, {c}")).replace(['\t', '\n', '\r'], " ");
    Ok(Place { name, lat: num("latitude")?, lon: num("longitude")?, country: word("country_code").unwrap_or_default() })
}
pub const OFFLINE: &str = "Couldn't look that up. Are you online?";

/// Roughly where Windows says you are, and the region this PC is set to.
pub fn here() -> Result<Place, &'static str> {
    use windows::Devices::Geolocation::*;
    use windows::Foundation::TimeSpan;
    let look = || -> windows::core::Result<Option<(f64, f64)>> {
        if Geolocator::RequestAccessAsync()?.join()? != GeolocationAccessStatus::Allowed { return Ok(None); }
        let g = Geolocator::new()?;
        g.SetDesiredAccuracy(PositionAccuracy::Default)?;
        let p = g.GetGeopositionAsyncWithAgeAndTimeout(TimeSpan { Duration: 30 * 600_000_000 }, TimeSpan { Duration: 100_000_000 })?.join()?.Coordinate()?.Point()?.Position()?;
        Ok(Some((near(p.Latitude), near(p.Longitude))))
    };
    match look() {
        Ok(Some((lat, lon))) => Ok(Place { name: "Where you are".into(), lat, lon, country: windows::System::UserProfile::GlobalizationPreferences::HomeGeographicRegion().map(|r| r.to_string()).unwrap_or_default() }),
        Ok(None) => Err("Turn on location for desktop apps in Windows Settings"),
        Err(_) => Err("Location unavailable"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_answer() {
        let b = br#"{"latitude":51.5,"current":{"time":"2026-03-09T13:15","temperature_2m":18.4,"weather_code":2,"is_day":1},"daily":{"time":["2026-03-09","2026-03-10","2026-03-11"],"weather_code":[2,61,null],"temperature_2m_max":[21.2,17.0,1],"temperature_2m_min":[11.4,-0.4,1]}}"#;
        let s = read(b).unwrap();
        assert_eq!((s.temp, s.high, s.low, s.code, s.day), (18.4, 21.2, 11.4, 2, true));
        assert_eq!(s.ahead, [Ahead { day: when::day_of(2026, 3, 10), code: 61, high: 17.0, low: -0.4 }]); // a day without a number is left out
        for n in 0..b.len() { let _ = read(&b[..n]); }
        assert!(read(b"<html>").is_none());
        assert_eq!(address(51.4769, -0.0005, true).split('&').take(2).collect::<Vec<_>>(), ["https://api.open-meteo.com/v1/forecast?latitude=51.48", "longitude=-0"]);
    }

    #[test]
    fn reads_a_city() {
        let p = read_city(br#"{"results":[{"name":"Oslo","latitude":59.91273,"longitude":10.74609,"country_code":"NO","country":"Norway"}]}"#).unwrap();
        assert_eq!((p.name.as_str(), p.lat, p.country.as_str()), ("Oslo, Norway", 59.91273, "NO"));
        assert_eq!(read_city(br#"{"generationtime_ms":0.1}"#), Err("No city with that name"));
        assert_eq!(read_city(b"oops"), Err(OFFLINE));
    }
}
