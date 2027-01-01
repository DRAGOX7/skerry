//! What you chose, kept in a small text file: a name and a number on each line.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item { Startup, Hover, Opens, Closes, Fullscreen, Capture, Size, Idle, Motion, Spires, Pulse, Colour, Glow, Chime, Later,
    Weather, Fahrenheit, Meeting, DueFirst, DueLast, PrayBefore, PrayNow, PraySound, Hanafi, Method, Adjust0, Adjust1, Adjust2, Adjust3, Adjust4,
    Notify, NotifyOnly, NotifyShows, NotifySecs, Bubble, CallPrivate, FocusQuiet,
    Hud, InFront, Two, Target, PrompterSize, PrompterSpeed, Side,
    Track, Charger, LowAt, Devices, Language, Caps, Online, Loads, Jobs, Privacy, Break,
    Lyrics, Sings, ClockFont, ClockWeight, ClockColour,
    Wheel, MiddleClick, RightClick, SearchFiles, SearchCopied, SearchWeb,
    Shape, Over, Reserve, Look, Beside }
pub const ADJUST: [Item; 5] = [Item::Adjust0, Item::Adjust1, Item::Adjust2, Item::Adjust3, Item::Adjust4];

/// Its name in the file, what it is until you change it, the lowest and the highest.
const ALL: [(Item, &str, i64, i64, i64); 71] = [
    (Item::Startup, "", 0, 0, 1), // Windows keeps this one
    (Item::Hover, "hover", 1, 0, 1),
    (Item::Opens, "opens", 130, 0, 2000),
    (Item::Closes, "closes", 320, 50, 5000),
    (Item::Fullscreen, "fullscreen", 1, 0, 1),
    (Item::Capture, "capture", 0, 0, 1),
    (Item::Size, "size", 1, 0, 2),
    (Item::Idle, "idle", 0, 0, 4),
    (Item::Motion, "motion", 0, 0, 2),
    (Item::Spires, "spectrum", 1, 0, 1),
    (Item::Pulse, "beat", 1, 0, 1),
    (Item::Colour, "colour", 0, 0, 7),
    (Item::Glow, "glow", 1, 0, 1),
    (Item::Chime, "chime", 1, 0, 1),
    (Item::Later, "later", 10, 1, 240),
    (Item::Weather, "weather", 1, 0, 1),
    (Item::Fahrenheit, "fahrenheit", 0, 0, 1),
    (Item::Meeting, "meeting", 5, 0, 60),
    (Item::DueFirst, "due-first", 24, 0, 168),
    (Item::DueLast, "due-last", 3, 0, 24),
    (Item::PrayBefore, "pray-before", 10, 0, 60),
    (Item::PrayNow, "pray-now", 1, 0, 1),
    (Item::PraySound, "pray-sound", 0, 0, 1),
    (Item::Hanafi, "hanafi", 0, 0, 1),
    (Item::Method, "pray-method", -1, -1, 15), // -1: as in the country it is in
    (Item::Adjust0, "fajr", 0, -60, 60),
    (Item::Adjust1, "dhuhr", 0, -60, 60),
    (Item::Adjust2, "asr", 0, -60, 60),
    (Item::Adjust3, "maghrib", 0, -60, 60),
    (Item::Adjust4, "isha", 0, -60, 60),
    (Item::Notify, "notify", 1, 0, 1),
    (Item::NotifyOnly, "notify-only", 0, 0, 1),
    (Item::NotifyShows, "notify-shows", 0, 0, 2), // everything, who it is from, only the app
    (Item::NotifySecs, "notify-seconds", 6, 2, 60),
    (Item::Bubble, "bubble", 1, 0, 1),
    (Item::CallPrivate, "hide-in-calls", 1, 0, 1),
    (Item::FocusQuiet, "quiet-in-focus", 1, 0, 1),
    (Item::Hud, "volume", 1, 0, 1),
    (Item::InFront, "in-front", 0, 0, 2), // by itself, a coding agent, the music
    (Item::Two, "two-at-once", 1, 0, 1),
    (Item::Target, "translate-into", 0, 0, 16), // 0: your second keyboard language, then the languages from 1
    (Item::PrompterSize, "prompter-size", 24, 16, 44),
    (Item::PrompterSpeed, "prompter-speed", 34, 10, 150),
    (Item::Side, "beside-music", 0, 0, 4), // the calendar, a clock, the weather, deadlines, prayer times
    (Item::Track, "song-changes", 1, 0, 1),
    (Item::Charger, "charger", 1, 0, 1),
    (Item::LowAt, "low-battery", 20, 0, 30), // the first alert; then at 10 and 5
    (Item::Devices, "bluetooth", 1, 0, 1),
    (Item::Language, "keyboard-language", 1, 0, 1),
    (Item::Caps, "caps-lock", 1, 0, 1),
    (Item::Online, "internet", 1, 0, 1),
    (Item::Loads, "downloads", 1, 0, 1),
    (Item::Jobs, "long-jobs", 1, 0, 1),
    (Item::Privacy, "camera-and-microphone", 1, 0, 1),
    (Item::Break, "look-away", 0, 0, 60), // every so many minutes
    (Item::Lyrics, "lyrics", 1, 0, 1),
    (Item::Sings, "lyrics-closed", 0, 0, 1),
    (Item::ClockFont, "clock-font", 0, 0, 6),
    (Item::ClockWeight, "clock-weight", 0, 0, 3), // light, regular, semibold, bold
    (Item::ClockColour, "clock-colour", 0, 0, 10), // white, then the colours from 1, amber, red, yellow
    (Item::Wheel, "wheel", 0, 0, 3), // volume, brightness, songs, nothing
    (Item::MiddleClick, "middle-click", 1, 0, 17), // what these do is in keys.rs
    (Item::RightClick, "right-click", 17, 0, 17),
    (Item::SearchFiles, "search-files", 1, 0, 1), (Item::SearchCopied, "search-copied", 1, 0, 1), (Item::SearchWeb, "search-web", 1, 0, 1),
    (Item::Shape, "shape", 0, 0, 1), // a notch, or a pill
    (Item::Over, "over-windows", 0, 0, 2), // a line, see-through, as it is
    (Item::Reserve, "keep-windows-below", 0, 0, 1),
    (Item::Look, "look", 0, 0, 12), // in the order of skin.rs
    (Item::Beside, "beside-song", 0, 0, 2), // bars, a spectrum, a wave
];

pub fn all() -> impl Iterator<Item = self::Item> { ALL.iter().map(|a| a.0) }

pub struct Settings([i64; ALL.len()]);

impl Default for Settings { fn default() -> Self { Self(ALL.map(|a| a.2)) } }

impl Settings {
    pub fn get(&self, i: Item) -> i64 { self.0[i as usize] }
    pub fn on(&self, i: Item) -> bool { self.get(i) != 0 }
    pub fn set(&mut self, i: Item, v: i64) { let a = ALL[i as usize]; self.0[i as usize] = v.clamp(a.3, a.4); }

    pub fn save(&self) -> String { ALL.iter().filter(|a| !a.1.is_empty()).map(|a| format!("{}\t{}\n", a.1, self.get(a.0))).collect() }

    /// Lines it does not know, or that make no sense, are left out.
    pub fn load(text: &str) -> Self {
        let mut s = Self::default();
        for (name, value) in text.lines().filter_map(|l| l.split_once('\t')) {
            if let (Some(a), Ok(v)) = (ALL.iter().find(|a| !a.1.is_empty() && a.1 == name), value.trim().parse()) { s.set(a.0, v); }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_has_its_own_place() { for (i, a) in ALL.iter().enumerate() { assert_eq!(a.0 as usize, i); assert!(a.2 >= a.3 && a.2 <= a.4); } }

    #[test]
    fn what_is_saved_comes_back() {
        let mut s = Settings::default();
        for a in ALL { s.set(a.0, a.4); }
        let t = Settings::load(&s.save());
        for a in ALL.iter().skip(1) { assert_eq!(t.get(a.0), a.4); }
        assert_eq!(t.get(Item::Startup), 0);
    }

    #[test]
    fn a_broken_file_does_no_harm() {
        let s = Settings::load("size\t99\nopens\tabc\n\nnonsense\n\t1\ncloses\t1\nfuture\t4\nhover\t0");
        assert_eq!([Item::Size, Item::Opens, Item::Closes, Item::Hover, Item::Startup].map(|i| s.get(i)), [2, 130, 50, 0, 0]);
    }
}
