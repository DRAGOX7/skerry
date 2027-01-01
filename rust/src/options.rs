//! The settings page: its pages on the left, the chosen one on the right. Only what works in this island is there.
//! Places are in points from the page's top left, as the C# island lays them out.

use crate::colour::{Rgb, WHITE};
use crate::draw::{Box, Canvas};
use crate::field::Field;
use crate::online::Which;
use crate::keys;
use crate::page::{Page, Spot, Tab, DARK, GREY, TABS};
use crate::settings::{Item, ADJUST};
use crate::text::{Face, Fonts, Side, Style, CLOCKS};
use crate::timers::{BLUE, FIELD_FILL, FILL1, ORANGE, TYPED};
use crate::controls::{MOST, TILES};
use crate::widgets::{self, Widget};
use crate::moved::Old;
use crate::skin::{self, Skin};
use crate::{prayer, zone};
use std::borrow::Cow;

pub const SIZE: (f64, f64) = (700.0, 400.0);
/// What scrolls.
pub const VIEW: Box = Box::new(198.0, 46.4, 464.0, 336.0);
/// The same with its scroll bar.
pub const RIGHT: Box = Box::new(196.0, 46.4, 484.0, 336.0);

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Section { #[default] General, Look, Closed, Notify, Tabs, Widgets, Controls, Keys, Calendar, Prayer, About }
const SECTIONS: [(Section, &str, &str); 11] = [(Section::General, "General", "\u{E713}"), (Section::Look, "Look", "\u{E790}"), (Section::Closed, "Closed island", "\u{E8A0}"), (Section::Notify, "Notifications", "\u{EA8F}"), (Section::Tabs, "Tabs", "\u{E8A9}"), (Section::Widgets, "Widgets", "\u{ECA5}"), (Section::Controls, "Controls", "\u{E9E9}"), (Section::Keys, "Keys and mouse", "\u{E765}"), (Section::Calendar, "Calendar", "\u{E787}"), (Section::Prayer, "Prayer times", "\u{E708}"), (Section::About, "About", "\u{E946}")];

pub const COLOURS: [(&str, Option<Rgb>); 8] = [
    ("From the music", None), ("Blue", Some([0.039, 0.518, 1.0])), ("Purple", Some([0.749, 0.353, 0.949])), ("Pink", Some([1.0, 0.216, 0.373])), ("Orange", Some([1.0, 0.624, 0.039])),
    ("Green", Some([0.188, 0.82, 0.345])), ("Teal", Some([0.251, 0.784, 0.878])), ("Grey", Some([0.557, 0.557, 0.576])),
];

/// The clock's colours: white, the ones above, and three more.
pub fn ink(i: usize) -> (&'static str, Rgb) { match i { 0 => ("White", WHITE), 1..=7 => (COLOURS[i].0, COLOURS[i].1.unwrap_or(WHITE)), 8 => ("Amber", [0.878, 0.604, 0.361]), 9 => ("Red", [1.0, 0.271, 0.227]), _ => ("Yellow", [1.0, 0.839, 0.039]) } }
const INKS: usize = 11;
/// The clock as it looks now, above its typefaces.
const SAMPLE: f64 = 46.0;
fn tile(n: usize, high: f64) -> Box { Box::new(12.0 + 62.57 * n as f64, high - 52.0, 56.8, 44.0) }

/// Something to fill in here.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Blank { City, Prayer, Calendar, Moodle }

/// What is typed on these pages, and what unfolds or moves there.
pub struct Forms {
    /// Pictures of your own for the look buttons, ready to draw; empty where the drawn one does.
    pub signs: [Vec<u8>; 13],
    pub fields: [Field; 4],
    /// What went wrong with one of them.
    pub problem: Option<(Blank, &'static str)>,
    /// All ways to work out the prayer times are in view.
    pub methods: bool,
    /// The row you move up or down, where the pointer holds it, and where it is now.
    pub grip: Option<(Row, f64, f64)>,
    /// You want one more tile than there is room for.
    pub full: bool,
    /// You switched off the last tab there is.
    pub last: bool,
    /// Your displays: the name for Windows, what to call it, its size, and whether the island is there.
    pub screens: Vec<(String, String, String, bool)>,
    /// The settings of the normal island: whether they can be brought over.
    pub old: Old,
}

/// One of a list that you put into your order.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row { Widget(Widget), Tile(usize), Tab(Tab) }
impl Row {
    /// Its sign, its name, and a few words about it.
    fn about(self) -> (&'static str, &'static str, &'static str) { match self { Row::Widget(w) => { let a = widgets::ALL[w as usize]; (a.2, a.3, a.4) } Row::Tile(i) => { let t = &TILES[i]; (t.sign, t.name, t.about) } Row::Tab(t) => { let a = TABS[t as usize]; (a.1, a.3, "") } } }
    fn shows(self) -> Spot { match self { Row::Widget(w) => Spot::Shows(w), Row::Tile(i) => Spot::ShowsTile(i), Row::Tab(t) => Spot::ShowsTab(t) } }
    /// Where it is among those that are switched on, and how many those are.
    fn place(self, p: &Page) -> Option<(usize, usize)> { match self { Row::Widget(w) => { let s = &p.board.shown; s.iter().position(|x| *x == w).map(|i| (i, s.len())) } Row::Tile(t) => { let s = &p.controls.tiles; s.iter().position(|x| *x == t).map(|i| (i, s.len())) } Row::Tab(t) => { let s = &p.tabs.0; s.iter().position(|x| *x == t).map(|i| (i, s.len())) } } }
    fn to(self, p: &mut Page, from: usize, to: usize) { match self { Row::Widget(_) => { let w = p.board.shown.remove(from); p.board.shown.insert(to, w); } Row::Tile(_) => { let t = p.controls.tiles.remove(from); p.controls.tiles.insert(to, t); } Row::Tab(_) => { let t = p.tabs.0.remove(from); p.tabs.0.insert(to, t); } } }
}
impl Default for Forms { fn default() -> Self { Self { signs: Default::default(), fields: std::array::from_fn(|i| Field::sized(if i < 2 { 100 } else { 2000 }, false)), problem: None, methods: false, grip: None, full: false, last: false, screens: vec![], old: Old::None } } }

type Words = Cow<'static, str>;
type Options = &'static [(&'static str, i64)];
#[derive(Clone)]
enum Control { Switch(Item), Toggle(Spot, bool), Choice(Item, Options), Colours, Inks, Quit, Says(&'static str), Pill(Spot, &'static str), Stepper(usize), Keys(usize, &'static str), Tick(usize, bool), Nothing }
#[derive(Clone)]
enum Line {
    /** The thirteen looks. */ Looks(Skin),
    Row(Words, Words, Control),
    /// On a card of its own, or right under a row.
    Field(Blank, &'static str, &'static str, bool),
    Pills(Vec<(Spot, Words, bool)>),
    Problem(&'static str),
    Order(Row, bool),
    /// The clock's typefaces.
    Faces(Style, Rgb),
}
enum Piece { Title(&'static str), Card(Vec<Line>), Note(Words), Wrong(&'static str) }
use {Control::*, Piece::*};

fn row(name: impl Into<Words>, detail: impl Into<Words>, c: Control) -> Line { Line::Row(name.into(), detail.into(), c) }

fn pieces(p: &Page) -> Vec<Piece> {
    let (b, set) = (&p.board, &p.set);
    let problem = |which: Blank| p.forms.problem.filter(|q| q.0 == which).map(|q| Line::Problem(q.1));
    match p.section {
        Section::General => { let mut v = vec![
            Card(vec![row("Start with Windows", "", Switch(Item::Startup))]),
            Title("Opening and closing"),
            Card(vec![
                row("Open when the pointer touches it", "Off: click to open", Switch(Item::Hover)),
                row("Opens", "", Choice(Item::Opens, &[("At once", 0), ("Normal", 130), ("Later", 350)])),
                row("Closes after you leave", "", Choice(Item::Closes, &[("Quickly", 120), ("Normal", 320), ("Slowly", 1200)])),
            ]),
            Title("Staying out of the way"),
            Card(vec![row("Over your windows", "Point at the top edge of the screen to open it", Choice(Item::Over, &[("Thin line", 0), ("See-through", 1), ("Stay", 2)])), row("Keep windows below the island", "Maximized windows start under it", Switch(Item::Reserve)), row("Hide in full-screen apps", "", Switch(Item::Fullscreen)), row("Leave it out of screen sharing", "You still see it. Recordings and screenshots don't.", Switch(Item::Capture))]),
            Title("Quick search"),
            Card(vec![row("Quick search", "", Keys(1, "\u{E721}")), row("Find files", "By name, in your own folders. The list is never saved.", Switch(Item::SearchFiles)), row("Find what you copied", "", Switch(Item::SearchCopied)), row("Offer to search the web", "Opens Google when you pick that line", Switch(Item::SearchWeb))]),
        ]; if p.forms.screens.len() > 1 { v.push(Title("Display")); v.push(Card(p.forms.screens.iter().enumerate().map(|(i, s)| row(s.1.clone(), s.2.clone(), Tick(i, s.3))).collect())); }
            const BRING: &str = "Bring over your earlier settings";
            let old = match p.forms.old {
                Old::None => None,
                Old::There => Some(row(BRING, "From version 1: notes, to-dos, timers and links too.", Pill(Spot::Bring, "Bring over"))),
                Old::Sure => Some(row(BRING, "This replaces what you have here. A copy of that is kept.", Pill(Spot::Bring, "Yes, replace"))),
                Old::Failed => Some(row(BRING, "That did not work. Nothing was changed.", Pill(Spot::Bring, "Try again"))),
                Old::Done => Some(row(BRING, "Everything is here now.", Says("Done"))),
            };
            if let Some(r) = old { v.push(Title("Version 1")); v.push(Card(vec![r])); }
            v }
        Section::Look => vec![
            Card(vec![
                Line::Looks(p.skin()),
                row("Shape", "", Choice(Item::Shape, &[("Notch", 0), ("Floating pill", 1)])),
                row("Size when closed", "", Choice(Item::Size, &[("Slim", 0), ("Normal", 1), ("Large", 2)])),
                row("With nothing going on, show", "", Choice(Item::Idle, if b.praying.is_some() { &[("Nothing", 0), ("Clock", 1), ("Battery", 2), ("What's next", 3), ("Prayer", 4)] } else { &[("Nothing", 0), ("Clock", 1), ("Battery", 2), ("What's next", 3)] })),
                row("Movement", "Still also uses the least power", Choice(Item::Motion, &[("Lively", 0), ("Smooth", 1), ("Still", 2)])),
            ]),
            Title("Clock"),
            Card({
                let (style, ink) = p.clock_style(SAMPLE, Side::Middle);
                let mut v = vec![Line::Faces(style, ink)];
                if CLOCKS[set.get(Item::ClockFont) as usize].2 { v.push(row("Thickness", "", Choice(Item::ClockWeight, &WEIGHTS))); }
                v.push(row("Colour", self::ink(set.get(Item::ClockColour) as usize).0, Inks));
                v
            }),
            Title("Music visualizer"),
            Card(vec![row("Beside the song", "On the closed island and the music page", Choice(Item::Beside, &[("Bars", 0), ("Spectrum", 1), ("Wave", 2)])), row("Spectrum under the cover", "On the open music page", Switch(Item::Spires)), row("The cover moves with the beat", "", Switch(Item::Pulse))]),
            Title("Colour"),
            Card(vec![row("", "", Colours), row("Glow on the music page", "A soft light in the colours of the cover", Switch(Item::Glow))]),
        ],
        Section::Closed => vec![
            Title("Music"),
            Card(vec![row("Song changes", "Shows the title for a moment", Switch(Item::Track)), row("Live lyrics", "From LRCLIB, by song title and artist", Switch(Item::Lyrics)), row("Lyrics on the closed island", "Makes it wider while a song has lyrics", Switch(Item::Sings))]),
            Title("Your PC"),
            Card(vec![
                row("Volume and brightness", "", Switch(Item::Hud)),
                row("Charger connected", "", Switch(Item::Charger)),
                row("Low battery", "The first alert; then at 10% and 5%", Choice(Item::LowAt, &[("Off", 0), ("10%", 10), ("15%", 15), ("20%", 20), ("30%", 30)])),
                row("Bluetooth connections", "With the battery level when the device tells it", Switch(Item::Devices)),
                row("Keyboard language", "When you switch, such as between English and Arabic", Switch(Item::Language)),
                row("Caps Lock", "", Switch(Item::Caps)),
                row("Internet lost and back", "", Switch(Item::Online)),
                row("Downloads", "", Switch(Item::Loads)),
                row("Long jobs", "Copying, moving and deleting files, installers, and your own scripts", Switch(Item::Jobs)),
            ]),
            Title("The second bubble"),
            Card(vec![
                row("Two things at once", "Such as a timer or a download beside your music", Switch(Item::Two)),
                row("In front", "The other one goes to the bubble. Automatic: a timer, then a coding agent, then music", Choice(Item::InFront, &[("Automatic", 0), ("Coding agent", 1), ("Music", 2)])),
                row("Camera and microphone in use", "Says which app is using them", Switch(Item::Privacy)),
            ]),
            Title("To-do reminders"),
            Card(vec![
                row("Chime", "A short sound with the notice", Switch(Item::Chime)),
                row("Later means", "The button on a reminder", Choice(Item::Later, &[("5 min", 5), ("10 min", 10), ("30 min", 30), ("1 hour", 60)])),
            ]),
            Title("Your eyes"),
            Card(vec![row("Remind me to look away", "Every so many minutes at the screen", Choice(Item::Break, &[("Off", 0), ("20", 20), ("40", 40), ("60", 60)]))]),
        ],
        Section::Notify => {
            let mut all = vec![row("Show Windows notifications", "Messages, mail and whatever else your apps tell you", Switch(Item::Notify))];
            if !set.on(Item::Notify) { return vec![Card(all)]; }
            if p.inbox.off { all.push(row("Notifications are turned off in Windows", "Until you turn them on, there is nothing to show", Pill(Spot::Windows("ms-settings:notifications"), "Open Windows Settings"))); }
            else if p.inbox.blocked { all.push(row("Windows doesn't let the island read them", "Allow desktop apps to see your notifications", Pill(Spot::Windows("ms-settings:privacy-notifications"), "Open Windows Settings"))); }
            let apps = if p.inbox.apps.is_empty() { vec![row("None yet", "Each app is added here the first time it tells you something", Nothing)] } else { p.inbox.apps.iter().enumerate().map(|(i, a)| row(a.1.clone(), "", Toggle(Spot::Hears(i), a.2))).collect() };
            vec![
                Card(all),
                Title("When one comes in"),
                Card(vec![
                    row("Only on the island", "Keeps Windows' Do not disturb on while the island runs", Switch(Item::NotifyOnly)),
                    row("Show", "", Choice(Item::NotifyShows, &[("Everything", 0), ("Who it's from", 1), ("Only the app", 2)])),
                    row("For", "It stays while you point at it", Choice(Item::NotifySecs, &[("4 s", 4), ("6 s", 6), ("10 s", 10)])),
                    row("Keep a bubble for missed ones", "Until you open the list, or read them in the app", Switch(Item::Bubble)),
                ]),
                Title("Staying private and quiet"),
                Card(vec![row("Hide the text in calls", "While an app uses your camera or microphone", Switch(Item::CallPrivate)), row("Wait during a focus round", "They go to the bubble and the list", Switch(Item::FocusQuiet))]),
                Title("Apps"),
                Card(apps),
                Note("With “Only on the island”, calls from your apps show here as well: click one to open the app and answer. Alarms still pop up. Windows' notification sounds are quiet.".into()),
            ]
        }
        Section::Tabs => {
            let own = &p.tabs.0;
            let all: Vec<_> = own.iter().map(|t| (*t, true)).chain(TABS.iter().filter(|t| !own.contains(&t.0)).map(|t| (t.0, false))).map(|(t, on)| Line::Order(Row::Tab(t), on)).collect();
            let mut v = vec![Title("Drag them into your order"), Card(all)];
            if p.forms.last && own.len() == 1 { v.push(Wrong("Keep at least one tab")); }
            v.push(Note("Open the island with its shortcut, then press Ctrl+Alt+1 to 9 for a tab, and Ctrl+Alt+0 for the tenth.".into()));
            v
        }
        Section::Keys => {
            let mut mouse = vec![row("Wheel", "Also over the tabs when it's open", Choice(Item::Wheel, &[("Volume", 0), ("Brightness", 1), ("Songs", 2), ("Nothing", 3)]))];
            for (right, name, item) in [(false, "Middle click", Item::MiddleClick), (true, "Right click", Item::RightClick)] {
                let now = set.get(item) as usize;
                mouse.push(row(name, "", Pill(Spot::Unfold(right), keys::name(keys::MOUSE[now]))));
                if p.keys.unfolds[right as usize] { mouse.push(Line::Pills(keys::MOUSE.iter().enumerate().map(|(i, id)| (Spot::Clicks(right, i), keys::name(id).into(), i == now)).collect())); }
            }
            let mut v = vec![Title("Mouse on the closed island"), Card(mouse), Note("Over a window the closed island lets clicks through, so these work on the desktop, or with “Over your windows” on Stay.".into())];
            let mut groups: Vec<(usize, Vec<Line>)> = vec![];
            for n in 0.. {
                let Some((_, name, sign, group)) = keys::nth(n, p) else { break };
                let l = row(name, "", Keys(n, sign));
                match groups.last_mut() { Some(g) if g.0 == group => g.1.push(l), _ => groups.push((group, vec![l])) }
            }
            for (g, lines) in groups { v.push(Title(keys::GROUPS[g])); v.push(Card(lines)); }
            v.push(Note("Click a box and press the keys. Backspace clears it, Esc leaves it as it was.".into()));
            v
        }
        Section::Widgets => {
            let order = b.shown.iter().map(|w| (*w, true)).chain(widgets::ALL.iter().filter(|a| !b.shown.contains(&a.0)).map(|a| (a.0, false)));
            let mut wx = vec![row("Show the weather", "From Open-Meteo", Switch(Item::Weather)), row("Temperature", "", Choice(Item::Fahrenheit, &[("°C", 0), ("°F", 1)]))];
            match &b.city {
                Some(c) => wx.push(row(c.name.clone(), "Your city", Pill(Spot::NoCity, "Use my location"))),
                None => { wx.push(row("Where", "Windows tells the island roughly where you are. Or type a city:", Nothing)); wx.push(Line::Field(Blank::City, "City", "Use", false)); wx.extend(problem(Blank::City)); }
            }
            vec![
                Title("Drag them into your order"),
                Card(order.map(|(w, on)| Line::Order(Row::Widget(w), on)).collect()),
                Note("The page grows to fit any four. With more, scroll with the mouse wheel or the arrows.".into()),
                Title("On the page itself"),
                Card(vec![row("Move them where they are", "Or press the pencil at the top of the page", Pill(Spot::Arrange, "Edit the page"))]),
                Title("Beside your music"),
                Card(vec![row("Show", "", Choice(Item::Side, &[("Calendar", 0), ("Clock", 1), ("Weather", 2), ("Deadlines", 3), ("Prayer times", 4)]))]),
                Title("Weather"),
                Card(wx),
            ]
        }
        Section::Controls => {
            let own = &p.controls.tiles;
            let all: Vec<_> = own.iter().map(|i| (*i, true)).chain((0..TILES.len()).filter(|i| !own.contains(i)).map(|i| (i, false))).map(|(i, on)| Line::Order(Row::Tile(i), on)).collect();
            let mut v = vec![Title("Choose up to 12 and drag them into your order"), Card(all)];
            if p.forms.full && own.len() >= MOST { v.push(Wrong("That's all 12. Switch one off first")); }
            v
        }
        Section::Calendar => {
            let moodle = vec![row("Moodle", "On its website: Calendar, Import or export calendars, Export calendar. Choose All events and Recent and next 60 days, press “Get calendar URL” and copy the link", Nothing)];
            let state = |c: &crate::online::Calendar| c.error.unwrap_or(if c.loaded { "Connected" } else { "Connecting…" });
            let mut all = vec![];
            if b.meetings.on() {
                let n = b.meetings.events.len();
                let says: Words = if b.meetings.error.is_some() { "The island keeps trying".into() } else if b.meetings.loaded { format!("{n} event{} in the next week", if n == 1 { "" } else { "s" }).into() } else { "".into() };
                all.push(Card(vec![
                    row(state(&b.meetings), says, Pill(Spot::Leave(Which::Meetings), "Disconnect")),
                    row("Tell me before a meeting", "With a button to join the call", Choice(Item::Meeting, &[("Never", 0), ("2 min", 2), ("5 min", 5), ("10 min", 10)])),
                ]));
                all.push(Note("Add the Up next widget under Widgets to see your day.".into()));
            } else {
                all.push(Title("Connect your calendar"));
                all.push(Card([Line::Field(Blank::Calendar, "Paste your private calendar link", "Connect", true)].into_iter().chain(problem(Blank::Calendar)).collect()));
            }
            all.push(Title("University deadlines"));
            if b.moodle.on() {
                let open: Vec<_> = (0..b.dues.len()).filter(|&i| b.dues[i].at > b.now - crate::due::KEEP_LATE).collect();
                let n = open.iter().filter(|&&i| !b.dues[i].done).count();
                let says: Words = if b.moodle.error.is_some() { "The island keeps trying".into() } else if !b.moodle.loaded { "".into() } else if n == 0 { "Nothing to hand in".into() } else { format!("{n} coming up").into() };
                let mut card = vec![
                    row(state(&b.moodle), says, Pill(Spot::Leave(Which::Moodle), "Disconnect")),
                    row("Remind me", "", Choice(Item::DueFirst, &[("Never", 0), ("1 day", 24), ("2 days", 48), ("3 days", 72), ("1 week", 168)])),
                    row("And once more", "Before it is due", Choice(Item::DueLast, &[("Never", 0), ("1 h", 1), ("3 h", 3), ("6 h", 6), ("12 h", 12)])),
                ];
                if b.moodle.error.is_some() { card.insert(1, Line::Field(Blank::Moodle, "Paste a new link. What you ticked stays", "Connect", false)); if let Some(q) = problem(Blank::Moodle) { card.insert(2, q); } }
                all.push(Card(card));
                if !open.is_empty() {
                    all.push(Title("Tick what is done"));
                    all.push(Card(open.into_iter().map(|i| row(b.dues[i].title.clone(), widgets::due_line(&b.dues[i], b.now), Toggle(Spot::DueTick(i), b.dues[i].done))).collect()));
                }
                all.push(Note("Moodle's link doesn't say what you have handed in, so tick it here or on the widget.".into()));
            } else {
                all.push(Card([Line::Field(Blank::Moodle, "Paste your Moodle calendar link", "Connect", true)].into_iter().chain(problem(Blank::Moodle)).collect()));
            }
            if !b.meetings.on() {
                all.push(Title("Where to find the links"));
                all.push(Card(moodle.into_iter().chain([
                    row("Google Calendar", "On the web: Settings, your calendar, “Secret address in iCal format”", Nothing),
                    row("Outlook", "On the web: Settings, Calendar, Shared calendars, publish it and copy the ICS link", Nothing),
                    row("Apple", "iCloud Calendar: share as a public calendar and copy the link", Nothing),
                ]).collect()));
                all.push(Note("The island only reads them. The links are stored encrypted on this PC and nothing is sent anywhere else.".into()));
            } else if !b.moodle.on() || b.moodle.error.is_some() { all.push(Title("Where to find the link")); all.push(Card(moodle)); }
            all
        }
        Section::Prayer => {
            let Some(place) = &b.praying else {
                return vec![
                    Title("Prayer times"),
                    Card([row("Where are you?", "Type your city, or let Windows say roughly where you are", Pill(Spot::Locate, "Use my location")), Line::Field(Blank::Prayer, "City", "Use", false)].into_iter().chain(problem(Blank::Prayer)).collect()),
                    Note("The times are worked out on this PC, without internet. Only the name of a city you type is looked up, with Open-Meteo.".into()),
                ];
            };
            let line: Words = b.next.next.map_or("The sun doesn't rise or set there today".into(), |n| { let u = prayer::until(n.at - b.utc); format!("{} {}", prayer::name(n.i, zone::from_utc(n.at, None)), u[..1].to_lowercase() + &u[1..]).into() });
            let own = prayer::for_country(&place.country);
            let method = set.get(Item::Method);
            let mut how = vec![
                row(place.name.clone(), line, Pill(Spot::NoPrayer, "Change or turn off")),
                row("Calculated the way of", "", Pill(Spot::Methods, if method < 0 { AUTOMATIC[own] } else { prayer::METHODS[method as usize].name })),
            ];
            if p.forms.methods { how.push(Line::Pills([(Spot::Method(-1), AUTOMATIC[own].into(), method < 0)].into_iter().chain(prayer::METHODS.iter().enumerate().map(|(i, m)| (Spot::Method(i as i64), m.name.into(), method == i as i64))).collect())); }
            how.push(row("Asr", "Hanafi is later", Choice(Item::Hanafi, &[("Standard", 0), ("Hanafi", 1)])));
            let mut all = vec![
                Card(how),
                Title("Tell me"),
                Card(vec![
                    row("Before a prayer", "A short, quiet notice", Choice(Item::PrayBefore, &[("Never", 0), ("5 min", 5), ("10 min", 10), ("15 min", 15), ("30 min", 30)])),
                    row("When it begins", "", Switch(Item::PrayNow)),
                    row("Chime", "A short sound with the notice", Switch(Item::PraySound)),
                ]),
            ];
            if let Some(today) = b.next.today {
                all.push(Title("Today, and minutes to match your mosque"));
                all.push(Card(today.into_iter().enumerate().map(|(i, t)| { let (here, says) = widgets::clock_of(t); row(prayer::name(i, here), says, Stepper(i)) }).collect()));
            }
            // the sun and this PC's clock can disagree about where you are
            let off = (place.lon / 15.0 - (b.now - b.utc) as f64 / 3600.0).abs();
            all.push(Note(format!("{}Mosques can differ by a few minutes. Compare with yours once and set the difference here. The next prayer can also be a widget.", if off.min(24.0 - off) > 2.6 { "That city is in another time zone. The times are shown in this PC's time. " } else { "" }).into()));
            all
        }
        Section::About => {
            let on = |v: bool| Says(if v { "On" } else { "Off" });
            vec![
                Card(vec![row("Skerry", concat!("Version ", env!("CARGO_PKG_VERSION")), Quit)]),
                Title("What leaves this PC"),
                Card(vec![
                    row("Weather", if b.city.is_some() { "Your city's position, to Open-Meteo" } else { "Your position to about 1 km, to Open-Meteo" }, on(set.on(Item::Weather) && b.shown.contains(&Widget::Weather))),
                    row("Prayer times", "Worked out on this PC. A city you type is looked up with Open-Meteo", on(b.praying.is_some())),
                    row("Translate", "Only what you translate, to MyMemory", Says("When you use it")),
                    row("Lyrics", "Song title, artist, album and length, to LRCLIB", on(set.on(Item::Lyrics))),
                    row("Files for your phone", "Only to the phone that scanned the code, over your Wi-Fi, encrypted", Says("When you use it")),
                    row("Calendar and deadlines", "Nothing is sent. It downloads the links you paste", on(b.meetings.on() || b.moodle.on())),
                ]),
                Title("What stays here"),
                Card(vec![
                    row("Notes, to-dos, timers and settings", "In a folder of your own on this PC", Says("Saved")),
                    row("Windows notifications", "Read from Windows' own list and never saved", Says("Not saved")),
                    row("What is playing", "Windows tells it to the island", Says("Not saved")),
                    row("Sound for the bars", "Measured as it plays, and forgotten at once", Says("Not saved")),
                    row("Claude Code use", "Counted from its logs on this PC", Says("Not saved")),
                ]),
            ]
        }
    }
}

const AUTOMATIC: [&str; 16] = ["Automatic: Jordan, Ministry of Awqaf", "Automatic: Umm al-Qura, Makkah", "Automatic: Egyptian Survey Authority", "Automatic: Muslim World League", "Automatic: Karachi", "Automatic: North America, ISNA", "Automatic: Kuwait", "Automatic: Qatar", "Automatic: Emirates", "Automatic: Turkey, Diyanet", "Automatic: Malaysia, Indonesia, Singapore", "Automatic: Morocco", "Automatic: Tunisia", "Automatic: France, 12 degrees", "Automatic: Russia", "Automatic: Tehran"];

const SEGMENT: Style = Style { face: Face::Text, size: 11.5, weight: 600, side: Side::Middle };
const NAME: Style = Style { face: Face::Text, size: 12.5, weight: 400, side: Side::Left };
const DETAIL: Style = Style { size: 11.0, ..NAME };
pub const CARD: Rgb = [0.0784, 0.0784, 0.0863];
const RAISED: Rgb = [0.173, 0.173, 0.18];
const STRIP: Rgb = [0.141, 0.141, 0.149];
const PICKED: Rgb = [0.282, 0.282, 0.29];
const LIFT: Rgb = [0.165, 0.165, 0.173];
const OFF: Rgb = [0.224, 0.224, 0.239];
const TAB: Rgb = [0.78, 0.78, 0.8];

const WEIGHTS: [(&str, i64); 4] = [("Light", 0), ("Regular", 1), ("Semibold", 2), ("Bold", 3)];

enum Part<'a> { Title(&'static str), Card(f64), Line(&'a Line, f64), Rule, Note(&'a str, crate::colour::Rgb) }

const THIN: Style = Style { size: 11.5, ..NAME };
const STRONG: Style = Style { size: 12.0, ..SEGMENT };
const SMALL_PILL: Style = SEGMENT;

fn flow(f: &Fonts, all: &[(Spot, Words, bool)]) -> Vec<Box> {
    let (mut x, mut y) = (12.0, 0.0);
    all.iter().map(|a| {
        let w = f.width(&a.1, SMALL_PILL) + 22.4;
        if x > 12.0 && x + w > VIEW.w - 8.0 { (x, y) = (12.0, y + 29.0); }
        let b = Box::new(x, y, w, 24.0);
        x += w + 5.0;
        b
    }).collect()
}

/// The name of a look and what it is.
fn says(f: &Fonts, s: Skin) -> Vec<String> { f.wrap(&format!("{}: {}", s.sign().name, s.sign().detail), DETAIL, 428.0, 3) }
/// The round button of each look, nine in a row.
fn round_look(n: usize, high: f64) -> Box { Box::new(11.1 + 44.8 * (n % 9) as f64, high - 100.1 + 44.8 * (n / 9) as f64, 41.8, 41.8) }

fn high(f: &Fonts, l: &Line) -> f64 {
    match l {
        Line::Row(_, _, Colours) => 44.0,
        Line::Row(_, d, Nothing) => 44.0 + 15.2 * (f.wrap(d, DETAIL, 428.0, 3).len() - 1) as f64,
        Line::Row(_, d, _) => if d.is_empty() { 38.4 } else { 44.0 },
        Line::Field(.., alone) => if *alone { 50.4 } else { 40.8 },
        Line::Pills(a) => flow(f, a).last().map_or(0.0, |b| b.y + 37.0),
        Line::Problem(s) => 6.0 + 15.2 * f.wrap(s, THIN, 440.0, 3).len() as f64,
        Line::Order(..) => 38.4,
        Line::Faces(s, _) => 89.6 + f.tall(*s).round(),
        Line::Looks(s) => 131.6 + 14.8 * says(f, *s).len() as f64,
    }
}

/// Goes through a page from top to bottom, from 0. Returns how high it is.
fn walk(f: &Fonts, all: &[Piece], mut each: impl FnMut(Part, f64)) -> f64 {
    let mut y = 0.0;
    for piece in all {
        match piece {
            Title(t) => { if y > 0.0 { y += 14.4; } each(Part::Title(t), y); y += 21.6; }
            Note(s) => { y += 7.2; each(Part::Note(s, GREY), y); y += 15.2 * f.wrap(s, THIN, 440.0, 6).len() as f64; }
            Wrong(s) => { y += 7.2; each(Part::Note(s, ORANGE), y); y += 15.2; }
            Card(lines) => {
                let ruled = |i: usize| i > 0 && matches!(lines[i], Line::Row(..));
                each(Part::Card(lines.iter().enumerate().map(|(i, l)| high(f, l) + if ruled(i) { 0.8 } else { 0.0 }).sum()), y);
                for (i, l) in lines.iter().enumerate() {
                    if ruled(i) { each(Part::Rule, y); y += 0.8; }
                    let h = high(f, l);
                    each(Part::Line(l, h), y);
                    y += h;
                }
            }
        }
    }
    y
}

pub fn furthest(f: &Fonts, p: &Page) -> f64 { (walk(f, &pieces(p), |_, _| {}) - VIEW.h).max(0.0) }

/// The scroll bar's handle, if there is more than fits.
pub fn thumb(f: &Fonts, p: &Page) -> Option<Box> {
    let all = walk(f, &pieces(p), |_, _| {});
    (all > VIEW.h + 0.5).then(|| Box::new(671.6, VIEW.y + p.scroll / all * VIEW.h, 4.0, VIEW.h * VIEW.h / all))
}

/// The box of a field and its button, with the line's top left at 0.
fn blank(f: &Fonts, button: &str, alone: bool) -> (Box, Box) {
    let (w, y) = (f.width(button, STRONG) + 22.4, if alone { 9.6 } else { 0.0 });
    (Box::new(12.0, y, VIEW.w - 32.0 - w, 30.4), Box::new(VIEW.w - 12.0 - w, y, w, 30.4))
}

/// What can be pressed in a line, with its top left at 0.
fn controls(f: &Fonts, l: &Line, high: f64) -> Vec<(Spot, Box)> {
    let low = if high > 40.0 { 9.6 } else { 6.4 };
    match l {
        Line::Row(_, _, c) => match c {
            Switch(i) => vec![(Spot::Flip(*i), Box::new(0.0, 0.0, VIEW.w, high))],
            Toggle(s, _) => vec![(*s, Box::new(0.0, 0.0, VIEW.w, high))],
            Choice(i, all) => {
                let mut x = 450.4;
                let mut v: Vec<_> = all.iter().enumerate().rev().map(|(n, o)| { let w = f.width(o.0, SEGMENT) + 20.0; x -= w; (Spot::Pick(*i, n), Box::new(x, low, w, 24.0)) }).collect();
                v.reverse();
                v
            }
            Colours => (0..COLOURS.len()).map(|n| (Spot::Colour(n), Box::new(216.8 + n as f64 * 29.7, 9.6, 25.6, 25.6))).collect(),
            Inks => (0..INKS).map(|n| (Spot::ClockInk(n), Box::new(127.7 + n as f64 * 29.7, 9.6, 25.6, 25.6))).collect(),
            Quit => vec![(Spot::Quit, Box::new(406.4, 9.6, 45.6, 25.6))],
            Pill(s, words) => { let w = f.width(words, STRONG) + 22.4; vec![(*s, Box::new(452.0 - w, low, w, 25.6))] }
            Stepper(i) => vec![(Spot::Minute(*i, false), Box::new(357.6, low, 30.4, 25.6)), (Spot::Minute(*i, true), Box::new(421.6, low, 30.4, 25.6))],
            Keys(n, _) => vec![(Spot::Key(*n), Box::new(293.6, low, 158.4, 25.6))],
            Tick(i, _) => vec![(Spot::Display(*i), Box::new(0.0, 0.0, VIEW.w, high))],
            Says(_) | Nothing => vec![],
        },
        Line::Field(b, _, button, alone) => { let (x, z) = blank(f, button, *alone); vec![(Spot::Blank(*b), x), (Spot::Fill(*b), z)] }
        Line::Pills(a) => a.iter().zip(flow(f, a)).map(|(a, b)| (a.0, b)).collect(),
        Line::Order(w, on) => { let mut v = vec![(w.shows(), Box::new(30.4, 0.0, VIEW.w - 30.4, high))]; if *on { v.push((Spot::Grip(*w), Box::new(0.0, 0.0, 30.4, high))); } v }
        Line::Looks(_) => (0..Skin::ALL.len()).map(|n| (Spot::LookOf(n), round_look(n, high))).collect(),
        Line::Faces(..) => (0..CLOCKS.len()).map(|n| (Spot::ClockFace(n), tile(n, high))).collect(),
        Line::Problem(_) => vec![],
    }
}

/// The value a choice stands for.
pub fn value(p: &Page, item: Item, n: usize) -> i64 {
    pieces(p).iter().filter_map(|c| if let Card(l) = c { Some(l) } else { None }).flatten().find_map(|l| if let Line::Row(_, _, Choice(i, all)) = l { (*i == item).then(|| all.get(n).map(|o| o.1)).flatten() } else { None }).unwrap_or(p.set.get(item))
}

fn nav(n: usize) -> Box { Box::new(22.0, 46.4 + n as f64 * 29.6, 158.4, 28.0) }

/// Everything that can be pressed now, as far as it is in view.
pub fn places(f: &Fonts, p: &Page) -> Vec<(Spot, Box)> {
    let mut all: Vec<_> = SECTIONS.iter().enumerate().map(|(n, s)| (Spot::Section(s.0), nav(n))).collect();
    walk(f, &pieces(p), |part, y| if let Part::Line(l, high) = part {
        for (s, b) in controls(f, l, high) {
            let (top, end) = ((VIEW.y + y - p.scroll + b.y).max(VIEW.y), (VIEW.y + y - p.scroll + b.y + b.h).min(VIEW.y + VIEW.h));
            if end > top { all.push((s, Box::new(VIEW.x + b.x, top, b.w, end - top))); }
        }
    });
    if let Some(t) = thumb(f, p) { all.push((Spot::Thumb, Box { x: t.x - 3.0, w: 10.0, ..t })); }
    all
}

/// Where a line is that has this to press, before anything is cut off. For fields that you type in.
fn line_of(f: &Fonts, p: &Page, spot: Spot) -> Option<(f64, Box)> {
    let mut found = None;
    walk(f, &pieces(p), |part, y| if let Part::Line(l, high) = part { if let Some((_, b)) = controls(f, l, high).into_iter().find(|c| c.0 == spot) { found = Some((y, Box { x: VIEW.x + b.x, y: VIEW.y + y - p.scroll + b.y, ..b })); } });
    found
}
fn typed_in(b: Box) -> Box { Box::new(b.x + 12.8, b.y + 7.2, b.w - 23.2, 16.8) }

/// Which letter lies under the pointer.
pub fn letter(f: &Fonts, p: &Page, b: Blank, x: f64) -> usize {
    let own = &p.forms.fields[b as usize];
    line_of(f, p, Spot::Blank(b)).and_then(|(_, k)| f.letter(own, TYPED, typed_in(k), x).ok()).unwrap_or(own.text.len())
}

/// You move a row up or down: puts it where it hangs now. `y` is on the page.
pub fn carry(f: &Fonts, p: &mut Page, y: f64) {
    let Some((w, part, _)) = p.forms.grip else { return };
    let Some((i, n)) = w.place(p) else { return };
    let Some(top) = line_of(f, p, Spot::Grip(w)).map(|l| l.1.y - i as f64 * 38.4) else { return };
    let (last, y) = (n - 1, y - part);
    let to = ((y - top) / 38.4).round().clamp(0.0, last as f64) as usize;
    w.to(p, i, to);
    p.forms.grip = Some((w, part, y.clamp(top - 8.0, top + last as f64 * 38.4 + 8.0)));
}
/// Where a row is, to take hold of it.
pub fn row_top(f: &Fonts, p: &Page, w: Row) -> f64 { line_of(f, p, Spot::Grip(w)).map_or(0.0, |l| l.1.y) }

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let left = c.edge();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, style, ink, b| { let _ = f.write(c, s, style, ink, at(b)); };

    for (n, (s, name, sign)) in SECTIONS.iter().enumerate() {
        let (b, on) = (nav(n), *s == p.section);
        if on || p.over == Some(Spot::Section(*s)) { c.fill(WHITE, if on { skin::PICKED } else { 0.078 }, at(b), 10.0); }
        let ink = if on { skin::ON_PICKED } else { TAB };
        write(sign, Style { face: Face::Icons, size: 14.0, weight: 400, side: Side::Left }, ink, Box::new(b.x + 9.6, b.y + 6.4, 25.6, 14.4));
        write(name, NAME, ink, Box::new(b.x + 35.2, b.y + 5.6, 118.0, 16.8));
    }

    let all = pieces(p);
    let mut most = 0.0;
    let held = p.forms.grip;
    c.inside(at(VIEW), &|| {
        let top = VIEW.y - p.scroll;
        walk(f, &all, |part, y| {
            let y = top + y;
            match part {
                Part::Title(t) => write(t, Style { size: 12.0, weight: 600, ..NAME }, GREY, Box::new(VIEW.x + 12.0, y, 440.0, 16.0)),
                Part::Note(s, ink) => { f.lines(c, s, THIN, ink, at(Box::new(VIEW.x + 12.0, y, 440.0, 0.0)), 15.2, 6); }
                Part::Card(h) => c.fill(CARD, 1.0, at(Box::new(VIEW.x, y, VIEW.w, h)), 14.0),
                Part::Rule => c.fill(WHITE, 0.078, at(Box::new(VIEW.x + 12.0, y, VIEW.w - 12.0, 0.8)), 0.0),
                Part::Line(Line::Order(w, _), _) if held.is_some_and(|g| g.0 == *w) => {}
                Part::Line(l, high) => if y < VIEW.y + VIEW.h && y + high > VIEW.y { line(c, f, p, l, y, high) },
            }
        });
        if let Some((w, _, y)) = held {
            c.fill(LIFT, 1.0, at(Box::new(VIEW.x, y, VIEW.w, 38.4)), 14.0);
            line(c, f, p, &Line::Order(w, true), y, 38.4);
        }
    });
    most += walk(f, &all, |_, _| {});
    // it fades at the bottom as long as there is more
    if p.scroll < most - VIEW.h - 2.0 { c.shade(at(Box::new(VIEW.x, VIEW.y + VIEW.h * 0.9, VIEW.w + 2.0, VIEW.h * 0.1)), 0.906); }
    if let Some(t) = thumb(f, p) { c.fill(WHITE, 0.4, at(t), 2.0); }
}

fn switch(c: &Canvas, p: &Page, b: Box, on: bool, slid: f64) {
    c.disc(if on { p.tone().unwrap_or(skin::SWITCH_ON) } else { OFF }, 1.0, b, 11.2);
    let knob = Box::new(b.x + 1.6 + slid * 16.0, b.y + 2.4, 17.6, 17.6);
    for (more, a) in [(1.6, 0.05), (0.8, 0.09)] { c.plain([0.0; 3], a, Box::new(knob.x - more, knob.y - more + 0.8, knob.w + 2.0 * more, knob.h + 2.0 * more), knob.w / 2.0 + more); }
    c.plain(WHITE, 1.0, knob, knob.w / 2.0);
}

fn line(c: &Canvas, f: &Fonts, p: &Page, l: &Line, y: f64, high: f64) {
    let left = c.edge() + VIEW.x;
    let at = |b: Box| Box { x: b.x + left, y: b.y + y, ..b };
    let write = |s: &str, style, ink, b| { let _ = f.write(c, s, style, ink, at(b)); };
    let all = controls(f, l, high);
    let blue = p.tone().unwrap_or(BLUE);
    let button = |s: Spot, b: Box, words: &str, style: Style, strong: bool| c.sized(at(b), p.pressed(s), &|| c.dimmed(if p.over == Some(s) { 0.82 } else { 1.0 }, &|| {
        c.fill(WHITE, if strong { 1.0 } else { FILL1 }, at(b), b.h / 2.0);
        write(words, style, if strong { [0.0; 3] } else { WHITE }, b);
    }));
    let knob = Box::new(413.6, if high > 40.0 { 11.2 } else { 8.0 }, 38.4, 22.4);
    let (r, detail, control) = match l {
        Line::Row(n, d, k) => (n, d, k),
        Line::Field(b, hint, words, alone) => {
            let (x, z) = blank(f, words, *alone);
            let own = &p.forms.fields[*b as usize];
            c.fill(FIELD_FILL, 1.0, at(x), 12.0);
            c.pen(at(x), 12.0, 1.0);
            if own.typing { c.outline(blue, at(x), 12.0); }
            if own.text.is_empty() { write(hint, TYPED, GREY, typed_in(x)); }
            let _ = f.line(c, own, TYPED, WHITE, blue, at(typed_in(x)));
            return button(Spot::Fill(*b), z, words, STRONG, true);
        }
        Line::Pills(a) => { for (a, b) in a.iter().zip(flow(f, a)) { button(a.0, b, &a.1, SMALL_PILL, a.2); } return; }
        Line::Problem(s) => { f.lines(c, s, THIN, ORANGE, at(Box::new(12.0, -4.0, 440.0, 0.0)), 15.2, 3); return; }
        Line::Looks(s) => {
            write("Look", NAME, WHITE, Box::new(12.0, 9.2, 200.0, 16.8));
            f.lines(c, &format!("{}: {}", s.sign().name, s.sign().detail), DETAIL, GREY, at(Box::new(12.0, 25.6, 428.0, 0.0)), 14.8, 3);
            for (n, (spot, b)) in all.iter().enumerate() { c.look_sign(Skin::ALL[n], &p.forms.signs[n], at(*b), n == *s as usize, p.over == Some(*spot)); }
            return;
        }
        Line::Faces(style, ink) => {
            let n = p.set.get(Item::ClockFont) as usize;
            let (name, _, thick) = CLOCKS[n];
            write(&format!("{name}{}. Beside the music, in the calendar and on the closed island", if thick { format!(", {}", WEIGHTS[p.set.get(Item::ClockWeight) as usize].0.to_lowercase()) } else { String::new() }), NAME, WHITE, Box::new(12.0, 8.0, 440.0, 16.8));
            write(&crate::now_here(), *style, *ink, Box::new(12.0, 28.8, 440.0, high - 89.6));
            for (i, (_, b)) in all.iter().enumerate() {
                c.fill(RAISED, 1.0, at(*b), 10.0);
                if i == n { c.frame(WHITE, 2.0, at(*b), 10.0); }
                write("12", Style { face: CLOCKS[i].1, size: 20.0, weight: 400, side: Side::Middle }, WHITE, *b);
            }
            return;
        }
        Line::Order(w, on) => {
            let a = w.about();
            let icon = Style { face: Face::Icons, size: 14.0, weight: 400, side: Side::Left };
            if *on { write("\u{E76F}", icon, DARK, Box::new(8.0, 12.0, 14.4, 14.4)); }
            write(a.0, icon, WHITE, Box::new(30.4, 12.0, 28.0, 14.4));
            write(a.1, NAME, WHITE, Box::new(58.4, 10.4, 200.0, 16.8));
            let x = 58.4 + f.width(a.1, NAME) + 8.0;
            write(a.2, DETAIL, GREY, Box::new(x, 12.8, 396.0 - x, 14.4));
            return switch(c, p, at(knob), *on, *on as u8 as f64);
        }
    };
    let colour = p.set.get(Item::Colour) as usize;
    let (name, detail): (&str, &str) = if matches!(control, Colours) { (COLOURS[colour].0, if colour == 0 { "Takes the colour of the cover" } else { "Used everywhere on the island" }) } else { (r, detail) };
    let wide = match control { Switch(_) | Toggle(..) | Tick(..) => 380.0, Nothing => 428.0, _ => all.first().map_or(330.0, |a| a.1.x - 26.0) };
    if let Keys(n, sign) = control {
        write(sign, Style { face: Face::Icons, size: 14.0, weight: 400, side: Side::Left }, GREY, Box::new(12.0, 12.0, 25.6, 14.4));
        write(name, NAME, WHITE, Box::new(37.6, 10.4, 244.0, 16.8));
        let (b, id) = (all[0].1, keys::nth(*n, p).map_or(String::new(), |a| a.0));
        let (says, taken) = p.keys.shown(*n, &id);
        let waits = p.keys.wait.typing && p.keys.which == *n;
        c.fill(FIELD_FILL, 1.0, at(b), 10.0);
        c.pen(at(b), 10.0, 1.0);
        if waits { c.outline(blue, at(b), 10.0); }
        return write(&says, Style { size: 12.0, side: Side::Middle, ..NAME }, if taken { ORANGE } else if says == "None" { GREY } else { WHITE }, b);
    }
    write(name, NAME, WHITE, Box::new(12.0, if detail.is_empty() { 10.4 } else { 6.4 }, wide, 16.8));
    if matches!(control, Nothing) { f.lines(c, detail, DETAIL, GREY, at(Box::new(12.0, 23.2, wide, 0.0)), 14.8, 3); } else if !detail.is_empty() { write(detail, DETAIL, GREY, Box::new(12.0, 23.2, wide, 14.4)); }

    match control {
        Switch(i) => { let on = p.set.on(*i); switch(c, p, at(knob), on, match p.flip { Some((n, t)) if n == *i => if on { t } else { 1.0 - t }, _ => on as u8 as f64 }); }
        Toggle(_, on) => switch(c, p, at(knob), *on, *on as u8 as f64),
        Choice(i, options) => {
            let (a, z) = (all[0].1, all[all.len() - 1].1);
            c.fill(STRIP, 1.0, at(Box::new(a.x - 1.6, a.y - 1.6, z.x + z.w - a.x + 3.2, 27.2)), 13.6);
            for ((_, b), o) in all.iter().zip(*options) {
                let on = o.1 == p.set.get(*i);
                if on { c.fill(PICKED, 1.0, at(*b), 12.0); }
                write(o.0, SEGMENT, if on { skin::ON_PICKED } else { GREY }, *b);
            }
        }
        Colours => for (n, (_, b)) in all.iter().enumerate() {
            let small = |by: f64| at(Box::new(b.x + by, b.y + by, b.w - 2.0 * by, b.h - 2.0 * by));
            if n == colour { c.disc(WHITE, 1.0, small(0.0), 12.8); c.disc(CARD, 1.0, small(1.5), 11.3); }
            match COLOURS[n].1 { Some(ink) => c.plain(ink, 1.0, small(4.4), 8.4), None => c.rainbow(small(4.4)) }
        },
        Inks => for (n, (_, b)) in all.iter().enumerate() {
            let small = |by: f64| at(Box::new(b.x + by, b.y + by, b.w - 2.0 * by, b.h - 2.0 * by));
            if n == p.set.get(Item::ClockColour) as usize { c.disc(WHITE, 1.0, small(0.0), 12.8); c.disc(CARD, 1.0, small(1.5), 11.3); }
            c.plain(ink(n).1, 1.0, small(4.4), 8.4);
            if n == 0 { c.pen(small(4.4), 8.4, 1.0); }
        },
        Quit => button(Spot::Quit, all[0].1, "Quit", STRONG, false),
        Pill(s, words) => button(*s, all[0].1, words, STRONG, false),
        Stepper(i) => {
            for ((s, b), sign) in all.iter().zip(["−", "+"]) { button(*s, *b, sign, STRONG, false); }
            let v = p.set.get(ADJUST[*i]);
            write(&match v { 0 => "0".into(), 1.. => format!("+{v}"), _ => format!("−{}", -v) }, Style { size: 12.0, side: Side::Middle, ..NAME }, if v == 0 { GREY } else { WHITE }, Box::new(388.0, 14.4, 33.6, 16.0));
        }
        Says(s) => write(s, Style { size: 12.0, side: Side::Right, ..NAME }, GREY, Box::new(332.0, 14.4, 120.0, 16.0)),
        Tick(_, on) => if *on { write("\u{E73E}", Style { face: Face::Icons, size: 13.0, weight: 400, side: Side::Right }, blue, Box::new(400.0, high / 2.0 - 6.4, 52.0, 12.8)); },
        Keys(..) | Nothing => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sky::Place;

    fn f() -> Fonts { Fonts::new(1.25).unwrap() }
    fn cards(p: &Page) -> Vec<(f64, f64)> { let mut all = vec![]; walk(&f(), &pieces(p), |q, y| if let Part::Card(h) = q { all.push(((y * 10.0).round() / 10.0, (h * 10.0).round() / 10.0)) }); all }

    #[test]
    fn as_high_as_in_the_other_island() {
        let mut p = Page::default();
        assert_eq!(cards(&p)[1], (74.4, 122.4));
        p.section = Section::Calendar;
        assert_eq!(cards(&p), [(21.6, 50.4), (108.0, 50.4), (194.4, 193.6)]);
        p.section = Section::Widgets;
        assert_eq!(cards(&p), [(21.6, 307.2), (387.2, 44.0), (467.2, 38.4), (541.6, 168.8)]);
        p.section = Section::Prayer;
        assert_eq!(cards(&p), [(21.6, 84.8)]);
        p.board.praying = Some(Place { name: "London".into(), lat: 51.48, lon: 0.0, country: "GB".into() });
        assert_eq!(cards(&p), [(0.0, 128.0), (164.0, 128.0)]);
        for (i, a) in AUTOMATIC.iter().enumerate() { assert_eq!(*a, format!("Automatic: {}", prayer::METHODS[i].name)); }
    }

    #[test]
    fn everything_in_view_can_be_pressed() {
        let f = f();
        for s in SECTIONS { for more in [false, true] {
            let mut p = Page { section: s.0, ..Default::default() };
            if more { p.board.praying = Some(Place { name: "London".into(), lat: 51.48, lon: 0.0, country: "GB".into() }); p.forms.methods = true; p.board.moodle.follow(Some("https://x".into())); p.board.meetings.follow(Some("https://x".into())); p.board.moodle.error = Some("Away"); p.inbox.apps = vec![("a".into(), "A".into(), true)]; p.forms.problem = Some((Blank::Moodle, "No")); }
            for end in [false, true] {
                p.scroll = if end { furthest(&f, &p) } else { 0.0 };
                for (spot, b) in places(&f, &p) { assert!(b.w > 0.0 && b.h > 0.0 && b.x >= 22.0 && b.x + b.w < SIZE.0 && b.y >= 46.0 && b.y + b.h <= 383.0, "{spot:?}"); }
            }
        } }
        let p = Page::default();
        assert_eq!([value(&p, Item::Closes, 2), value(&p, Item::Opens, 0)], [1200, 0]);
    }

    #[test]
    fn a_widget_is_moved_up_and_down() {
        let (f, mut p) = (f(), Page { section: Section::Widgets, ..Default::default() });
        let top = row_top(&f, &p, Row::Widget(Widget::Weather));
        p.forms.grip = Some((Row::Widget(Widget::Weather), 10.0, top));
        carry(&f, &mut p, top + 10.0 + 38.4 * 2.0 - 6.0);
        assert_eq!(p.board.shown, [Widget::Pc, Widget::Mirror, Widget::Weather]);
        carry(&f, &mut p, 0.0);
        assert_eq!(p.board.shown[0], Widget::Weather);
        carry(&f, &mut p, 900.0);
        assert_eq!(p.board.shown[2], Widget::Weather);
        p.section = Section::Controls;
        let top = row_top(&f, &p, Row::Tile(0));
        p.forms.grip = Some((Row::Tile(0), 0.0, top));
        carry(&f, &mut p, top + 38.4 * 7.0);
        assert_eq!(p.controls.tiles, [1, 2, 3, 8, 4, 11, 5, 0]);
    }
}
