//! Brings over what the normal island (the C# one) keeps: its settings.json is read, never written.
//! On the very first start by itself; later only when you press the button, and then a copy of what was here stays.

use crate::json;
use crate::settings::{Item, Settings, ADJUST};
use crate::skin::Skin;
use crate::{clocks::Clocks, options, todos::Todos, when, Island};
use std::path::{Path, PathBuf};

/// What the settings page says about it.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Old { #[default] None, There, Sure, Done, Failed }

/// Everything of yours that this can write.
const FILES: [&str; 17] = ["settings.txt", "notes.txt", "todos.txt", "clocks.txt", "shelf.txt", "shortcuts.txt", "tiles.txt", "tabs.txt", "widgets.txt", "keys-of-yours.txt", "searched.txt", "apps.txt", "deadlines.txt", "city.txt", "prayer.txt", "calendar.key", "moodle.key"];
const DISPLAY: &str = "display.txt";
/// Which file was brought over, by the time it was written.
const MARK: &str = "brought.txt";
fn stamp(file: &Path) -> String { std::fs::metadata(file).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(String::new(), |d| d.as_millis().to_string()) }

type Kept = Vec<(&'static str, String)>;

fn clean(s: &str) -> String { s.replace(['\t', '\n', '\r'], " ") }

/// Clock time in seconds, and how far that clock was from UTC when it says so.
fn moment(s: &str) -> Option<(f64, Option<f64>)> {
    let (day, time) = s.split_once('T')?;
    let d: Vec<i64> = day.split('-').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d] = d[..] else { return None };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None; }
    let (time, off) = match time.find(['Z', '+', '-']) { Some(i) => (&time[..i], Some(&time[i..])), None => (time, None) };
    let off = match off { None => None, Some("Z") => Some(0.0), Some(o) => { let (h, m) = o[1..].split_once(':')?; Some((h.parse::<f64>().ok()? * 3600.0 + m.parse::<f64>().ok()? * 60.0) * if o.starts_with('-') { -1.0 } else { 1.0 }) } };
    Some((when::day_of(y, m, d) as f64 * 86400.0 + hours(time)?, off))
}
/// "7:30:15.5" in seconds.
fn hours(s: &str) -> Option<f64> {
    let p: Vec<f64> = s.split(':').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [h, m, s] = p[..] else { return None };
    (h >= 0.0 && m >= 0.0 && s >= 0.0).then_some(h * 3600.0 + m * 60.0 + s)
}
/// The same, with days in front when there are any: "1.02:00:00".
fn span(s: &str) -> Option<f64> {
    match s.split_once('.') { Some((d, rest)) if !d.contains(':') => Some(d.parse::<f64>().ok()? * 86400.0 + hours(rest)?), _ => hours(s) }
}

fn from_base64(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut held, mut bits) = (vec![], 0u32, 0);
    for c in s.trim_end_matches('=').bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None };
        (held, bits) = (held << 6 | v as u32, bits + 6);
        if bits >= 8 { bits -= 8; out.push((held >> bits) as u8); held &= (1 << bits) - 1; }
    }
    Some(out)
}

/// Tabs have other names there.
fn tab(old: &str) -> Option<&'static str> {
    Some(match old { "TabHome" => "home", "TabTray" => "tray", "TabNotes" => "notes", "TabTimer" => "timer", "TabMixer" => "sound", "TabWidgets" => "widgets", "TabControls" => "controls", "TabAgents" => "agents", "TabTranslate" => "translate", "TabMessages" => "messages", _ => return None })
}
const TABS: [&str; 10] = ["TabHome", "TabTray", "TabNotes", "TabTimer", "TabMixer", "TabWidgets", "TabControls", "TabAgents", "TabTranslate", "TabMessages"];
fn action(old: &str) -> Option<String> { match old.strip_prefix("tab:") { Some(t) => tab(t).map(|t| format!("tab:{t}")), None => Some(clean(old)) } }

/// The colour nearest to it among the first so many to pick from here.
fn colour(hex: &str, count: usize) -> i64 {
    let Some(v) = hex.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()) else { return 0 };
    let want = [v >> 16, v >> 8 & 255, v & 255].map(|c| c as f64 / 255.0);
    let far = |i: usize| { let c = options::ink(i).1; (0..3).map(|k| (c[k] as f64 - want[k]).powi(2)).sum::<f64>() };
    (1..count).min_by(|a, b| far(*a).total_cmp(&far(*b))).map_or(0, |i| i as i64)
}

/// What to keep here, file by file. `had`: what is in a file here now. Nothing when this is not that app's file.
fn translate(file: &[u8], had: &dyn Fn(&str) -> Option<String>, unlocks: &dyn Fn(&str) -> bool) -> Option<Kept> {
    let all = file.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(file).trim_ascii();
    if all.first() != Some(&b'{') || all.last() != Some(&b'}') { return None; }
    // what every version of it writes
    if ["Lyrics", "Notes", "Todos"].iter().all(|n| json::at(all, &[n]).is_none()) { return None; }
    let get = |name: &str| json::at(all, &[name]).filter(|v| *v != b"null");
    let text = |name: &str| get(name).and_then(json::text);
    let list = |name: &str| get(name).map(json::items);
    let words = |name: &str| list(name).map(|l| l.into_iter().filter_map(json::text).collect::<Vec<_>>());
    let of = |v: &[u8], name: &str| json::at(v, &[name]).and_then(json::text);
    let yes = |v: &[u8], name: &str| json::at(v, &[name]) == Some(b"true");
    let mut out: Kept = vec![];

    // ---- the switches and choices
    let mut set = Settings::load(&had("settings.txt").unwrap_or_default());
    use Item::*;
    for (i, name) in [(Shape, "Floating"), (Lyrics, "Lyrics"), (Hud, "Hud"), (Fullscreen, "HideInFullscreen"), (Hover, "HoverToOpen"), (Weather, "Weather"), (Fahrenheit, "Fahrenheit"), (Reserve, "ReserveTop"), (Sings, "LyricsInPill"),
        (Loads, "ShowDownloads"), (Jobs, "ShowJobs"), (Devices, "ShowDevices"), (Language, "ShowLanguage"), (Caps, "ShowCapsLock"), (Online, "ShowInternet"), (Spires, "VisualizerUnderCover"), (Pulse, "CoverPulse"), (Glow, "MusicGlow"),
        (Capture, "HideFromCapture"), (Track, "ShowTrackChange"), (Charger, "ShowCharger"), (Privacy, "ShowPrivacy"), (Two, "TwoAtOnce"), (Chime, "ReminderSound"), (Hanafi, "PrayerHanafi"), (PrayNow, "PrayerAtTime"), (PraySound, "PrayerSound"),
        (Notify, "Notify"), (NotifyOnly, "NotifyOnlyHere"), (Bubble, "NotifyBubble"), (CallPrivate, "NotifyCallPrivate"), (FocusQuiet, "NotifyFocusQuiet"), (SearchFiles, "SearchFiles"), (SearchCopied, "SearchCopied"), (SearchWeb, "SearchWeb")] {
        match get(name) { Some(b"true") => set.set(i, 1), Some(b"false") => set.set(i, 0), _ => {} }
    }
    for (i, name) in [(ClockWeight, "ClockWeight"), (Opens, "HoverDelay"), (Closes, "CloseDelay"), (Size, "ClosedSize"), (Motion, "Motion"), (LowAt, "LowBatteryAt"), (Break, "BreakEvery"), (Later, "SnoozeMinutes"), (Meeting, "MeetingNotice"),
        (DueFirst, "DeadlineFirst"), (DueLast, "DeadlineLast"), (PrayBefore, "PrayerBefore"), (PrompterSpeed, "PrompterSpeed"), (PrompterSize, "PrompterSize"), (NotifySecs, "NotifySeconds")] {
        if let Some(n) = get(name).and_then(json::number) { set.set(i, n as i64); }
    }
    for (i, name, ids) in [
        (Look, "Look", &["black", "suit", "spark", "sketch", "colony", "glass", "pixel", "neon", "doodle", "retro", "window", "sticker", "ink"][..]),
        (ClockFont, "ClockFont", &["classic", "tall", "wide", "serif", "mono", "stencil", "hand"]), (Beside, "VisualizerStyle", &["bars", "spectrum", "wave"]), (Side, "HomeSide", &["calendar", "clock", "weather", "due", "prayer"]),
        (Wheel, "WheelDoes", &["volume", "brightness", "tracks", "none"]), (Idle, "IdleShows", &["nothing", "clock", "battery", "event", "prayer"]), (InFront, "InFront", &["auto", "agent", "music"]), (NotifyShows, "NotifyShows", &["all", "sender", "app"]),
        (MiddleClick, "MiddleClick", &crate::keys::MOUSE), (RightClick, "RightClick", &crate::keys::MOUSE)] {
        if let Some(n) = text(name).and_then(|t| ids.iter().position(|x| *x == t)) { set.set(i, n as i64); }
    }
    // null means something here: the colour of the cover, white, the usual way, your own language
    for (i, name, v) in [
        (Colour, "Accent", text("Accent").map_or(0, |c| colour(&c, 8))), (ClockColour, "ClockColor", text("ClockColor").map_or(0, |c| colour(&c, 11))),
        (Method, "PrayerMethod", text("PrayerMethod").and_then(|m| crate::prayer::METHODS.iter().position(|x| x.id == m)).map_or(-1, |n| n as i64)),
        (Target, "TranslateTarget", text("TranslateTarget").and_then(|c| crate::translate::find(&c)).map_or(0, |n| n as i64 + 1))] {
        if json::at(all, &[name]).is_some() { set.set(i, v); }
    }
    if let Some(ghost) = get("GhostOverApps") { set.set(Over, if ghost != b"true" { 2 } else if get("ThinLine") == Some(b"false") { 1 } else { 0 }); }
    if let Some(a) = list("PrayerAdjust").filter(|a| a.len() == 5) { for (i, v) in ADJUST.iter().zip(a) { if let Some(n) = json::number(v) { set.set(*i, n as i64); } } }
    out.push(("settings.txt", set.save()));

    // ---- what you wrote. What is empty there replaces nothing here
    if let Some(t) = text("Notes").filter(|t| !t.trim().is_empty()) { out.push(("notes.txt", t.replace("\r\n", "\n").replace('\r', "\n"))); }
    let mut todos = String::new();
    for t in list("Todos").unwrap_or_default() {
        let Some(words) = of(t, "Text").map(|w| clean(&w)).filter(|w| !w.trim().is_empty()) else { continue };
        let at = |n: &str| of(t, n).and_then(|s| moment(&s)).map_or("-".into(), |m| (m.0 as i64).to_string());
        todos += &format!("todo\t{}\t{}\t{}\t{}\t{}\t{words}\n", yes(t, "Done") as u8, yes(t, "Told") as u8, at("RemindAt"), at("SnoozedTo"), of(t, "Repeat").map_or("-".into(), |r| clean(&r)));
    }
    if !todos.is_empty() { out.push(("todos.txt", todos)); }

    // ---- timers, the alarm and focus
    let here = had("clocks.txt").unwrap_or_default();
    let line = |kind: &str| here.lines().filter(|l| l.split('\t').next() == Some(kind)).map(|l| l.to_string() + "\n").collect::<String>();
    let mut clocks = String::new();
    let n = |name: &str| get(name).and_then(json::number);
    clocks += &format!("focus\t{}\t{}\n", n("FocusMinutes").unwrap_or(25.0), n("BreakMinutes").unwrap_or(5.0));
    let day = text("FocusDay").and_then(|d| moment(&d)).map_or(0, |m| (m.0 / 86400.0) as i64);
    let newer = line("done").split('\t').nth(1).and_then(|d| d.parse::<i64>().ok()).is_some_and(|d| d > day);
    clocks += &if newer { line("done") } else { format!("done\t{}\t{}\n", day, n("FocusCount").unwrap_or(0.0)) };
    let rings = text("AlarmAt").and_then(|a| moment(&a)).map(|m| m.0);
    let set_here = line("alarm").trim_end().split('\t').nth(2).is_some_and(|a| a != "-");
    clocks += &if rings.is_none() && set_here { line("alarm") } else { format!("alarm\t{}\t{}\n", (text("AlarmTime").and_then(|t| span(&t)).unwrap_or(25200.0) / 60.0) as i64, rings.map_or("-".into(), |a| a.to_string())) };
    let mut timers = String::new();
    for t in list("Timers").unwrap_or_default() {
        let Some(length) = of(t, "Length").and_then(|s| span(&s)) else { continue };
        // a timer that runs counts from 1970, unlike everything else here
        let ends = of(t, "EndsAt").and_then(|s| moment(&s)).map(|(at, off)| at - off.unwrap_or(0.0) - crate::zone::UNIX as f64);
        timers += &format!("timer\t{length}\t{}\t{}\t{}\n", ends.map_or("-".into(), |e| e.to_string()), of(t, "Left").and_then(|s| span(&s)).unwrap_or(0.0), clean(&of(t, "Name").unwrap_or_default()));
    }
    clocks += &if timers.is_empty() { line("timer") } else { timers };
    out.push(("clocks.txt", clocks));

    // ---- your files, apps and pages
    let lines = |v: Vec<String>| v.iter().map(|l| clean(l) + "\n").collect::<String>();
    if let Some(v) = words("Shelf").filter(|v| !v.is_empty()) { out.push(("shelf.txt", lines(v))); }
    let shorts: String = list("Shortcuts").unwrap_or_default().into_iter().filter_map(|s| Some((of(s, "Name").unwrap_or_default(), of(s, "Target").filter(|t| !t.trim().is_empty())?))).map(|(n, t)| format!("{}\t{}\n", clean(&n), clean(&t))).collect();
    if !shorts.is_empty() { out.push(("shortcuts.txt", shorts)); }
    if let Some(v) = words("Tiles") { out.push(("tiles.txt", lines(v))); }
    if let Some(v) = words("Widgets") { out.push(("widgets.txt", lines(v))); }
    if let (Some(order), Some(hidden)) = (words("TabOrder"), words("HiddenTabs")) {
        let mut names: Vec<&str> = vec![];
        for t in order.iter().map(|s| s.as_str()).chain(TABS) { if !names.contains(&t) && !hidden.iter().any(|h| h == t) { names.push(t); } }
        let mut tabs: String = names.into_iter().filter_map(tab).map(|t| t.to_string() + "\n").collect();
        if tabs.is_empty() { tabs = "home\n".into(); } // as there: one always stays
        out.push(("tabs.txt", tabs));
    }
    if let Some(l) = list("Hotkeys") {
        let mut keys: Vec<(u32, u32, String)> = l.into_iter().filter_map(|h| { let n = |k: &str| json::at(h, &[k]).and_then(json::number).map(|n| n as u32); Some((n("Mods")?, n("Key").filter(|k| *k != 0)?, action(&of(h, "Action")?)?)) }).collect();
        // that app hands quick search its keys at its next start; here they are just there
        if get("SearchKeyGiven") != Some(b"true") && !keys.iter().any(|k| k.2 == "search" || (k.0, k.1) == (3, 0x46)) { keys.push((3, 0x46, "search".into())); }
        out.push(("keys-of-yours.txt", keys.iter().map(|k| format!("{}\t{}\t{}\n", k.0, k.1, k.2)).collect()));
    }
    let used: String = get("SearchUsed").map(json::pairs).unwrap_or_default().into_iter().filter_map(|(k, v)| { let k = match k.strip_prefix("do:") { Some(a) => format!("do:{}", action(a)?), None => clean(&k) }; Some(format!("{}\t{k}\n", json::number(v)? as i64)) }).collect();
    if !used.is_empty() { out.push(("searched.txt", used)); }

    // ---- notifications: who may show some
    let muted = words("NotifyMuted").unwrap_or_default();
    let mut apps: Vec<(String, String)> = get("NotifyApps").map(json::pairs).unwrap_or_default().into_iter().filter_map(|(k, v)| Some((k, json::text(v)?))).collect();
    for m in &muted { if !apps.iter().any(|a| a.0 == *m) { apps.push((m.clone(), m.clone())); } }
    apps.sort_by_key(|a| a.1.to_lowercase());
    if !apps.is_empty() { out.push(("apps.txt", apps.iter().map(|a| format!("{}\t{}\t{}\n", clean(&a.0), clean(&a.1), !muted.contains(&a.0) as u8)).collect())); }

    // ---- links and places. Windows locked the links for you alone; they go over as they are
    for (from, to) in [("CalendarLink", "calendar.key"), ("DeadlineLink", "moodle.key")] {
        if let Some(hex) = text(from).and_then(|t| from_base64(&t)).map(|b| b.iter().map(|b| format!("{b:02x}")).collect::<String>()).filter(|h| unlocks(h)) { out.push((to, hex)); }
    }
    let dues: String = list("Deadlines").unwrap_or_default().into_iter().filter_map(|d| {
        let (id, title) = (of(d, "Id").filter(|t| !t.is_empty())?, of(d, "Title").filter(|t| !t.trim().is_empty())?);
        let c = |n: &str| clean(&of(d, n).unwrap_or_default());
        Some(format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\n", moment(&of(d, "Due")?)?.0 as i64, yes(d, "Done") as u8, json::at(d, &["Told"]).and_then(json::number).unwrap_or(0.0) as u8, clean(&id), c("Course"), c("CourseName"), clean(&title)))
    }).collect();
    if !dues.is_empty() { out.push(("deadlines.txt", dues)); }
    for (to, city, lat, lon, country) in [("city.txt", "WeatherCity", "WeatherLat", "WeatherLon", ""), ("prayer.txt", "PrayerCity", "PrayerLat", "PrayerLon", "PrayerCountry")] {
        if let (Some(c), Some(lat), Some(lon)) = (text(city).filter(|c| !c.trim().is_empty()), n(lat), n(lon)) { out.push((to, format!("{}\t{lat}\t{lon}\t{}\n", clean(&c), clean(&text(country).unwrap_or_default())))); }
    }
    if let Some(d) = text("Display").filter(|d| !d.is_empty()) { out.push((DISPLAY, clean(&d))); }
    Some(out)
}

/// Reads that app's file and writes ours. True when it worked.
fn bring(from: &Path, here: &Path) -> bool {
    let Ok(file) = std::fs::read(from) else { return false };
    let Some(kept) = translate(&file, &|n| std::fs::read_to_string(here.join(n)).ok(), &|h| crate::online::unlock(h).is_some()) else { return false };
    // what is here stays, in a folder of its own
    let there: Vec<&str> = FILES.iter().chain([&DISPLAY]).copied().filter(|f| here.join(f).exists()).collect();
    if !there.is_empty() {
        let aside = here.join(format!("before-{}", when::utc() as i64));
        if std::fs::create_dir_all(&aside).is_err() || there.iter().any(|f| std::fs::copy(here.join(f), aside.join(f)).is_err()) { return false; }
    }
    for (name, text) in kept { crate::store(here, name, text); }
    crate::store(here, MARK, stamp(from));
    true
}

/// Where the normal island keeps its settings. A test copy only looks where it is told to.
pub fn place(test: bool) -> Option<PathBuf> {
    let env = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
    env("SKERRY_FROM").or_else(|| if test { None } else { Some(env("APPDATA")?.join("DynamicIsland")) }).map(|d| d.join("settings.json"))
}

/// On the very first start: nothing of yours is here yet.
pub fn first(from: Option<&PathBuf>, here: Option<&PathBuf>) -> bool {
    let (Some(from), Some(here)) = (from, here) else { return false };
    !FILES.iter().any(|f| here.join(f).exists()) && from.exists() && bring(from, here)
}

/// 2.0.0 had no "Only on the island". Who had it on before moving to that version gets it back.
pub fn only_here(from: Option<&PathBuf>, here: Option<&PathBuf>) {
    let (Some(from), Some(here)) = (from, here) else { return };
    let set = std::fs::read_to_string(here.join("settings.txt")).unwrap_or_default();
    if !here.join(MARK).exists() || set.lines().any(|l| l.starts_with("notify-only\t")) { return; }
    let Ok(file) = std::fs::read(from) else { return };
    let on = json::at(file.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&file), &["NotifyOnlyHere"]) == Some(b"true");
    crate::store(here, "settings.txt", format!("{set}notify-only\t{}\n", on as u8));
}

/// Your own pictures for the look buttons come over once, also for who moved before these did. The old ones stay.
pub fn pictures(from: Option<&PathBuf>, here: Option<&PathBuf>) {
    let (Some(from), Some(to)) = (from.and_then(|f| f.parent()).map(|d| d.join("looks")), here.map(|h| h.join("looks"))) else { return };
    if to.exists() || !from.is_dir() || std::fs::create_dir_all(&to).is_err() { return; }
    for s in Skin::ALL { let n = picture(s); let _ = std::fs::copy(from.join(&n), to.join(n)); }
}

fn picture(s: Skin) -> String { s.sign().name.to_lowercase() + ".png" }

/// Those that are there and open, n by n pixels and round.
pub fn signs(here: Option<&Path>, n: u32) -> [Vec<u8>; 13] {
    Skin::ALL.map(|s| {
        let Some(Ok([mut px])) = here.and_then(|h| std::fs::read(h.join("looks").join(picture(s))).ok()).map(|f| crate::draw::decode(&f, [n])) else { return vec![] };
        let half = n as f64 / 2.0;
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            let far = (((i as u32 % n) as f64 + 0.5 - half).powi(2) + ((i as u32 / n) as f64 + 0.5 - half).powi(2)).sqrt();
            let k = (half + 0.5 - far).clamp(0.0, 1.0);
            for c in p { *c = (*c as f64 * k).round() as u8; }
        }
        px
    })
}

impl Island {
    pub fn look_for_old(&mut self) {
        if self.page.forms.old == Old::Done { return; }
        self.page.forms.old = if self.kept_in.as_ref().is_some_and(|d| place(self.aside.is_some()).is_some_and(|f| f.exists() && std::fs::read_to_string(d.join(MARK)).unwrap_or_default() != stamp(&f))) { Old::There } else { Old::None };
    }

    /// The button: asks once more, then brings everything over and shows it at once.
    pub fn bring_over(&mut self) {
        if self.page.forms.old != Old::Sure { self.page.forms.old = Old::Sure; return; }
        let (Some(from), Some(here)) = (place(self.aside.is_some()), self.kept_in.clone()) else { return };
        self.save_note();
        if !bring(&from, &here) { self.page.forms.old = Old::Failed; return; }
        self.page.forms.old = Old::Done;
        self.hold_keys(false);
        let read = |n: &str| std::fs::read_to_string(here.join(n)).ok();
        let new = Settings::load(&read("settings.txt").unwrap_or_default());
        if let Some(t) = read("todos.txt") { self.page.todos = Todos::load(&t); }
        if let Some(t) = read("shelf.txt") { self.page.tray.files.clear(); self.page.tray.add(t.lines().filter(|l| !l.is_empty()).map(String::from).collect()); self.jobs.check(self.page.tray.files.clone()); self.page.tray.settle(); }
        if let Some(t) = read("shortcuts.txt") { self.page.controls.load(&t); }
        if let Some(t) = read("tiles.txt") { self.page.controls.load_tiles(&t); }
        if let Some(t) = read("notes.txt") { self.page.note.fill(&t); }
        if let Some(t) = read("clocks.txt") { self.page.clocks = Clocks::load(&t, when::local(), &when::say); }
        self.load_live();
        self.load_search();
        for i in crate::settings::all() { if i != Item::Startup && self.page.set.get(i) != new.get(i) { self.choose(i, new.get(i)); } }
        let here = self.page.tab;
        self.load_keys();
        self.page.tab = here; // the settings are no tab of yours, and you want to see that it worked
        self.list_screens();
        self.find_screen();
        unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(None, windows::Win32::UI::WindowsAndMessaging::WM_DISPLAYCHANGE, Default::default(), Default::default()); }
        self.reserve();
        self.other_sky();
        self.time();
        self.aim();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = r##"{
  "Floating": true, "Lyrics": false, "Hud": true, "HoverToOpen": false, "GhostOverApps": true, "ThinLine": false, "ReserveTop": false,
  "Shelf": ["C:\\a\\Boat plan.txt", "D:\\\u0645\u0631\u0633\u0649"],
  "AlarmAt": "2027-01-02T07:30:00+03:00", "AlarmTime": "07:30:00",
  "Timers": [{"Name": "Tea \u0026 cake", "Length": "00:05:00", "EndsAt": "2027-01-01T10:00:00.5Z", "Left": "00:05:00"}, {"Name": null, "Length": "1.00:00:00", "EndsAt": null, "Left": "00:01:30.2500000"}, {"Name": "x", "Length": "00:01:00", "EndsAt": "2027-01-01T13:00:00+03:00", "Left": "00:00:00"}],
  "Notes": "First\r\nSecond\t\u2713", "Todos": [{"Text": "Call Sam", "Done": false, "RemindAt": "2027-01-01T17:00:00", "Repeat": "weekdays", "SnoozedTo": "2027-01-01T17:10:00", "Told": true}, {"Text": " ", "Done": false}, {"Text": "Old", "Done": true, "RemindAt": null, "Repeat": null, "SnoozedTo": null, "Told": false}],
  "Shortcuts": [{"Name": "Harbour", "Target": "https://example.com/?a=1\u0026b=2"}], "HiddenTabs": ["TabTray", "TabMixer"], "TabOrder": ["TabNotes", "TabHome", "TabTray"],
  "FocusMinutes": 50, "BreakMinutes": 10, "FocusCount": 3, "FocusDay": "2027-01-01T00:00:00+03:00",
  "ClockFont": "stencil", "ClockWeight": 2, "ClockColor": "#FF453A", "VisualizerStyle": "wave", "HomeSide": "prayer", "Widgets": ["due", "pc"], "Tiles": ["ocr", "wifi", "someday"],
  "Hotkeys": [{"Action": "open", "Mods": 3, "Key": 73}, {"Action": "tab:TabMixer", "Mods": 6, "Key": 83}, {"Action": "run:https://example.com", "Mods": 3, "Key": 72}], "SearchKeyGiven": false,
  "WheelDoes": "tracks", "MiddleClick": "ocr", "RightClick": "none", "HoverDelay": 350, "CloseDelay": 9999, "Look": "window", "Accent": "#30d158", "ClosedSize": 2, "IdleShows": "event", "Display": "\\\\.\\DISPLAY2",
  "LowBatteryAt": 0, "InFront": "music", "BreakEvery": 20, "TranslateTarget": "zh-CN", "CalendarLink": "AQID/w==", "DeadlineLink": "nonsense!",
  "Deadlines": [{"Id": "9@x", "Title": "Lab 3", "Course": "AI445", "CourseName": "Robots", "Due": "2027-01-05T00:00:00", "Done": true, "Told": 2}, {"Id": "", "Title": "x"}],
  "WeatherCity": null, "WeatherLat": 0, "WeatherLon": 0, "PrayerCity": "Lund", "PrayerLat": 55.7, "PrayerLon": 13.19, "PrayerCountry": "SE", "PrayerMethod": "turkey", "PrayerAdjust": [1, 0, -2, 0, 99],
  "NotifyOnlyHere": true, "NotifyShows": "sender", "NotifyApps": {"a!b\u002B": "Zed", "c": "Mail"}, "NotifyMuted": ["c", "gone"], "SearchUsed": {"app:x!y": 4, "do:tab:TabNotes": 2, "set:ms-settings:about": 1}
}"##;

    fn moved(old: &str, had: &[(&str, &str)]) -> Vec<(&'static str, String)> { translate(old.as_bytes(), &|n| had.iter().find(|h| h.0 == n).map(|h| h.1.into()), &|h| h == "010203ff").unwrap() }
    fn file<'a>(k: &'a Kept, n: &str) -> Option<&'a str> { k.iter().find(|f| f.0 == n).map(|f| &*f.1) }

    #[test]
    fn everything_finds_its_place() {
        let k = moved(OLD, &[]);
        let s = Settings::load(file(&k, "settings.txt").unwrap());
        use Item::*;
        for (i, v) in [(Shape, 1), (Lyrics, 0), (Hover, 0), (Over, 1), (ClockFont, 5), (ClockWeight, 2), (ClockColour, 9), (Beside, 2), (Side, 4), (Wheel, 2), (MiddleClick, 8), (RightClick, 0), (Opens, 350), (Closes, 5000), (Look, 10), (Colour, 5), (Size, 2), (Idle, 3),
            (LowAt, 0), (InFront, 2), (Break, 20), (Target, 7), (Method, 9), (Adjust0, 1), (Adjust2, -2), (Adjust4, 60), (NotifyShows, 1), (NotifyOnly, 1), (Glow, 1), (Hud, 1)] { assert_eq!(s.get(i), v, "{i:?}"); }
        assert_eq!(file(&k, "notes.txt"), Some("First\nSecond\t✓"));
        assert_eq!(file(&k, "shelf.txt"), Some("C:\\a\\Boat plan.txt\nD:\\مرسى\n"));
        assert_eq!(file(&k, "shortcuts.txt"), Some("Harbour\thttps://example.com/?a=1&b=2\n"));
        assert_eq!(file(&k, "tabs.txt"), Some("notes\nhome\ntimer\nwidgets\ncontrols\nagents\ntranslate\nmessages\n"));
        assert_eq!(file(&k, "widgets.txt"), Some("due\npc\n"));
        assert_eq!(file(&k, "keys-of-yours.txt"), Some("3\t73\topen\n6\t83\ttab:sound\n3\t72\trun:https://example.com\n3\t70\tsearch\n"));
        assert_eq!(file(&k, "searched.txt"), Some("4\tapp:x!y\n2\tdo:tab:notes\n1\tset:ms-settings:about\n"));
        assert_eq!(file(&k, "apps.txt"), Some("gone\tgone\t0\nc\tMail\t0\na!b+\tZed\t1\n"));
        assert_eq!(file(&k, "calendar.key"), Some("010203ff"));
        assert_eq!(file(&k, "moodle.key"), None); // one that Windows does not open is left out
        assert_eq!(file(&k, "prayer.txt"), Some("Lund\t55.7\t13.19\tSE\n"));
        assert_eq!((file(&k, "city.txt"), file(&k, DISPLAY)), (None, Some(r"\\.\DISPLAY2")));
    }

    #[test]
    fn only_on_the_island_comes_back_once() {
        let d = std::env::temp_dir().join(format!("skerry-only-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (old, set) = (d.join("old.json"), d.join("settings.txt"));
        std::fs::write(&old, "\u{FEFF}{\"Notify\": true, \"NotifyOnlyHere\": true}").unwrap();
        std::fs::write(&set, "look\t1\n").unwrap();
        let go = || { only_here(Some(&old), Some(&d)); std::fs::read_to_string(&set).unwrap() };
        assert_eq!(go(), "look\t1\n"); // nothing was ever brought over
        std::fs::write(d.join(MARK), "1").unwrap();
        assert_eq!(go(), "look\t1\nnotify-only\t1\n");
        std::fs::write(&set, "look\t1\nnotify-only\t0\n").unwrap(); // you switched it off since
        assert_eq!(go(), "look\t1\nnotify-only\t0\n");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn your_own_pictures_come_over_once() {
        let d = std::env::temp_dir().join(format!("skerry-looks-{}", std::process::id()));
        let (old, new) = (d.join("old"), d.join("new"));
        std::fs::create_dir_all(old.join("looks")).unwrap();
        for (n, t) in [("suit.png", "one"), ("ink.png", "two"), ("other.png", "x")] { std::fs::write(old.join("looks").join(n), t).unwrap(); }
        let go = || pictures(Some(&old.join("settings.json")), Some(&new));
        go();
        let mut all: Vec<_> = std::fs::read_dir(new.join("looks")).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        assert_eq!(all, ["ink.png", "suit.png"]);
        std::fs::remove_file(new.join("looks/ink.png")).unwrap(); // one you take away stays away
        go();
        assert!(!new.join("looks/ink.png").exists() && old.join("looks/ink.png").exists());
        assert!(signs(Some(&new), 43).iter().all(|s| s.is_empty())); // no picture in it: the drawn one does
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn what_has_a_time_keeps_it() {
        let k = moved(OLD, &[]);
        let day = when::day_of(2027, 1, 1);
        let at = |d: i64, h: i64, m: i64| (day + d) * 86400 + h * 3600 + m * 60;
        let t = Todos::load(file(&k, "todos.txt").unwrap());
        assert_eq!(t.list.len(), 2);
        assert_eq!((&*t.list[0].text, t.list[0].at, t.list[0].later, t.list[0].told, t.list[0].repeat.map(|r| r.name())), ("Call Sam", Some(at(0, 17, 0)), Some(at(0, 17, 10)), true, Some("weekdays")));
        assert!(t.list[1].done && t.list[1].at.is_none());
        let c = Clocks::load(file(&k, "clocks.txt").unwrap(), at(0, 12, 0) as f64, &|_, _| String::new());
        assert_eq!((c.alarm, c.alarm_at, c.focus_minutes, c.break_minutes, c.done_today(at(0, 12, 0) as f64)), (450, Some(at(1, 7, 30) as f64), 50.0, 10.0, 3));
        assert_eq!(c.timers.iter().map(|t| (t.name.as_deref(), t.length, t.ends, t.left)).collect::<Vec<_>>(), [(Some("Tea & cake"), 300.0, Some(1_798_797_600.5), 300.0), (None, 86400.0, None, 90.25), (Some("x"), 60.0, Some(1_798_797_600.0), 0.0)]);
        let d = crate::due::load(file(&k, "deadlines.txt").unwrap());
        assert_eq!((d.len(), &*d[0].id, d[0].at, d[0].done, d[0].told, &*d[0].course), (1, "9@x", at(4, 0, 0), true, 2, "AI445"));
    }

    #[test]
    fn what_is_empty_there_replaces_nothing_here() {
        let k = moved(r#"{"Lyrics":true,"Notes":"","Todos":[],"Shelf":[],"Shortcuts":[],"Timers":[],"AlarmAt":null,"AlarmTime":"07:00:00","FocusDay":"0001-01-01T00:00:00","CalendarLink":null,"Look":null,"Accent":null}"#,
            &[("settings.txt", "look\t5\ncolour\t3\nsize\t2"), ("clocks.txt", "focus\t30\t6\ndone\t20820\t4\nalarm\t480\t1798790400\ntimer\t60\t-\t30\tEgg\n")]);
        assert_eq!(k.iter().map(|f| f.0).collect::<Vec<_>>(), ["settings.txt", "clocks.txt"]);
        let s = Settings::load(&k[0].1);
        assert_eq!([Item::Look, Item::Colour, Item::Size].map(|i| s.get(i)), [5, 0, 2]);
        assert_eq!(k[1].1, "focus\t25\t5\ndone\t20820\t4\nalarm\t480\t1798790400\ntimer\t60\t-\t30\tEgg\n");
    }

    #[test]
    fn another_or_a_broken_file_brings_nothing() {
        for f in ["", "{", "[]", "{}", "hello", r#"{"Lyrics":true"#, r#"{"theme":"dark"}"#] { assert!(translate(f.as_bytes(), &|_| None, &|_| true).is_none(), "{f}"); }
        // odd values are left out, not the rest
        let k = moved(r#"{"Lyrics":"maybe","HoverDelay":"x","Look":7,"Todos":{"a":1},"Timers":[1,{"Length":"soon"}],"AlarmAt":"2027-13-45T99","Deadlines":[{}],"ClosedSize":0,"Hotkeys":[{"Action":"open"}],"SearchKeyGiven":true}"#, &[]);
        let s = Settings::load(file(&k, "settings.txt").unwrap());
        assert_eq!([Item::Lyrics, Item::Opens, Item::Look, Item::Size].map(|i| s.get(i)), [1, 130, 0, 0]);
        assert_eq!((file(&k, "todos.txt"), file(&k, "keys-of-yours.txt")), (None, Some("")));
    }

    #[test]
    fn only_a_first_start_does_it_by_itself_and_the_old_file_stays() {
        let d = std::env::temp_dir().join(format!("skerry-moved-{}", std::process::id()));
        let (from, here) = (d.join("old").join("settings.json"), d.join("new"));
        std::fs::create_dir_all(d.join("old")).unwrap();
        assert!(!first(Some(&from), Some(&here)) && !here.exists());
        std::fs::write(&from, OLD).unwrap();
        assert!(first(Some(&from), Some(&here)));
        assert!(std::fs::read_to_string(here.join("notes.txt")).unwrap().starts_with("First"));
        std::fs::write(here.join("notes.txt"), "Mine").unwrap();
        assert!(!first(Some(&from), Some(&here)));
        assert_eq!(std::fs::read_to_string(here.join("notes.txt")).unwrap(), "Mine");
        // with the button: what was here is kept
        assert!(bring(&from, &here));
        let aside = std::fs::read_dir(&here).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("before-")).unwrap().path();
        assert_eq!(std::fs::read_to_string(aside.join("notes.txt")).unwrap(), "Mine");
        assert_eq!(std::fs::read_to_string(&from).unwrap(), OLD);
        assert_eq!(std::fs::read_dir(d.join("old")).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(d);
    }
}
