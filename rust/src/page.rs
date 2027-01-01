//! The open island: its tabs and the music page: where things are, and how they are drawn. Places are in points from the page's top left,
//! taken from the C# island (MainWindow.xaml).

use crate::agents::{Agents, What};
use crate::front::{Going, Bubble, Passing, Peek, Shut};
use crate::prompter::{self, Roll};
use crate::translate::{self, Words};
use crate::asks;
use crate::colour::{readable, Rgb, WHITE};
use crate::clocks::{Clocks, Kind, Notice};
#[cfg(test)]
use crate::draw::WIDEST;
use crate::draw::{Box, Canvas, Look, BARS};
use crate::field::Field;
use crate::media::{Order, Song};
use crate::messages::{self, Inbox, Shown};
use crate::online::Which;
use crate::options::{self, Blank, Forms, Section};
use crate::skin::{Skin, ON_COLOUR, ON_PICKED, PICKED};
use crate::timers::HOVER;
use crate::settings::{Item, Settings};
use crate::text::{Face, Side, Style, CLOCKS};
use crate::timers;
use crate::when::When;
use crate::clips::Sort;
use crate::controls::{self, Controls};
use crate::files::Icon;
use crate::tray::{self, Tray};
use crate::beside;
use crate::link::Link;
use crate::options::Row;
use crate::pulse::Battery;
use crate::{mixer, notes};
use crate::notes::Edit;
use crate::reader::Timed;
use crate::todos::Todos;
use crate::volume::Mix;
use crate::widgets::{self, Board, Widget};
use std::collections::HashMap;
use std::time::Instant;
use windows::Win32::Graphics::Direct2D::*;

pub const COVER: Box = Box::new(22.0, 76.8, 104.0, 104.0);
/// The cover with room to breathe in.
pub const COVER_PART: Box = Box::new(18.0, 73.0, 112.0, 110.3);
pub const SPECTRUM: Box = Box::new(22.0, 184.0, 104.0, 22.0);
const TITLE: Box = Box::new(142.0, 48.0, 274.0, 21.3);
const ARTIST: Box = Box::new(142.0, 70.3, 308.0, 16.6);
pub const BARS_AT: Box = Box::new(449.2 - BARS, 51.45, BARS, 16.0);
/// The row with the times and the bar between them.
pub const ROW: Box = Box::new(142.0, 150.6, 308.0, 16.0);
/// Another app that has something to play.
const SOURCE: Box = Box::new(428.0, 70.3, 22.0, 18.0);
const TRACK: Box = Box::new(180.0, 151.6, 232.0, 14.0);
/// The line that is sung, and what is drawn again while it slides.
const LYRIC: Box = Box::new(142.0, 88.4, 304.0, 60.0);
pub const LYRIC_PART: Box = Box::new(140.0, 88.0, 310.0, 62.0);
pub const BUTTONS: Box = Box::new(222.0, 168.6, 148.0, 44.0);
const BUTTON: [Box; 3] = [Box::new(225.0, 172.6, 36.0, 36.0), Box::new(274.2, 169.6, 42.0, 42.0), Box::new(331.0, 172.6, 36.0, 36.0)];
/// Where a short word to you appears, and how wide it is.
const FLASH: Box = Box::new(0.0, 12.0, 236.0, 24.0);
/// The settings sit at the right end.
/// The pages behind the tabs: the sign, a name for the files, and what it is called.
pub const TABS: [(Tab, &str, &str, &str); 10] = [
    (Tab::Home, "\u{E80F}", "home", "Now playing"), (Tab::Tray, "\u{E7B8}", "tray", "Files and clipboard"), (Tab::Notes, "\u{E70B}", "notes", "Notes and to-dos"), (Tab::Timer, "\u{E916}", "timer", "Timer and focus"), (Tab::Sound, "\u{E767}", "sound", "Sound"),
    (Tab::Widgets, "\u{ECA5}", "widgets", "Widgets"), (Tab::Controls, "\u{E9E9}", "controls", "Controls and shortcuts"), (Tab::Agents, "\u{E943}", "agents", "Coding agents"), (Tab::Translate, "\u{E8C1}", "translate", "Translate"), (Tab::Messages, "\u{EA8F}", "messages", "Notifications"),
];

/// The tabs you want to see, in your order. There is always one.
pub struct Tabs(pub Vec<Tab>);
impl Default for Tabs { fn default() -> Self { Self(TABS.map(|t| t.0).into()) } }
impl Tabs {
    pub fn save(&self) -> String { self.0.iter().map(|t| TABS[*t as usize].2.to_string() + "\n").collect() }
    pub fn load(&mut self, text: &str) {
        let mut all: Vec<Tab> = vec![];
        for t in text.lines().filter_map(|l| TABS.iter().find(|t| t.2 == l.trim())) { if !all.contains(&t.0) { all.push(t.0); } }
        if !all.is_empty() { self.0 = all; }
    }
}

fn tabs(p: &Page) -> Vec<(Tab, Box, &'static str)> {
    if p.tab == Tab::Find { return vec![]; }
    let by = p.shift();
    p.tabs.0.iter().enumerate().map(|(i, t)| (*t, Box::new(22.4 + by + 37.6 * i as f64, 11.2, 33.6, 25.6), TABS[*t as usize].1)).chain([(Tab::Settings, Box::new(gear(p) - 0.4, 11.2, 28.0, 25.6), "\u{E713}")]).collect()
}
fn gear(p: &Page) -> f64 { p.size().0 - 45.6 - p.shift() }
/// The battery in front of the settings: its picture, and where its number begins.
fn power(p: &Page) -> Option<(Box, f64)> { p.power.level.map(|l| { let x = gear(p) - 32.0; (Box::new(x, 18.4, 24.0, 12.0), x - 6.4 - [16.0, 22.4, 28.8][((l * 100.0).round() as usize).to_string().len() - 1]) }) }
/// Left of that: the pencil, or a short word to you.
fn free(p: &Page) -> f64 { power(p).map_or(gear(p), |b| b.1) - 8.0 }
pub fn pencil(p: &Page) -> Box { Box::new(free(p) - 28.0, 11.2, 28.0, 25.6) }
/// All of it.
pub fn header(p: &Page) -> Box { let x = gear(p) - 340.0; Box::new(x, 9.0, gear(p) - 3.0 - x, 30.0) }
pub const SIDE: Box = Box::new(466.0, 44.0, 156.0, 168.0);
const COMING: Box = Box::new(469.6, 195.2, 148.8, 15.2);
/// Nothing has to be drawn again.
pub const NOWHERE: Box = Box::new(0.0, 0.0, 0.0, 0.0);

pub const GREY: Rgb = [0.557, 0.557, 0.576];
pub const DARK: Rgb = [0.388, 0.388, 0.4];
pub const RED: Rgb = [1.0, 0.271, 0.227];

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tab { #[default] Home, Tray, Notes, Timer, Sound, Widgets, Controls, Agents, Translate, Messages, Settings, /** Quick search: it has no tab. */ Find }

/// What is on show.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Front { #[default] Notice, /** The teleprompter. */ Roll, Page, /** A coding agent wants to do something, or asks you to choose. */ Ask, Quiz, Brief, Closed }

/// Something to press. The numbers say which one of several.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot { Tab(Tab), Previous, Play, Next, Track, Kind(Kind), Field, Add, Less, More, Minutes, Seconds, Chip(usize), Focus(usize), Reset, Start, Pause(usize), Remove(usize), Again, Dismiss, Section(Section), Flip(Item), Pick(Item, usize), Colour(usize), Quit, Thumb,
    Note, Todo, AddTodo, Words, Tick(usize), Bell(usize), Cross(usize), Clear, Back, Quick(usize), Step(usize, bool), Often(usize), Forget, Set, Later, Done, Coming,
    Mute, Device, Master, Bright, App(usize), Hush(usize), Output(usize),
    File(usize), FileMore(usize), FileCross(usize), EmptyShelf, FileBack, OpenFile, ShowFile, Share, ToPhone, Target(usize), Phone, PhoneEnd, PhoneNew, PhoneWall, Search, Sort(Sort), Clip(usize), ForgetClips,
    Tile(usize), Short(usize), ShortCross(usize), AddShort, Link, Browse, SaveShort, LeaveShort,
    /// The widgets page, and moving them around on it.
    Sky, Mirror, Larger, Join, Bring, DueTick(usize), DueOpen(usize), To(Section), Arrange, Earlier, Further, Take(Widget), Lend(Widget), Off(Widget), Undo, Keep,
    /// The list of notifications, a new one, and the short notices.
    Read(usize), RowCode(usize), RowMute(usize), RowCross(usize), ClearAll, OpenPop, PopCode, PopCross, WordJoin, WordDone, WordOpen, WordShow, WordCross, WordInto, WordFolder, WordShelf,
    /// What sits beside the music.
    SideEdit, SidePick(usize), SideDone, SideCancel, SideOpen,
    /// Coding agents: what they ask, and their page.
    AskLater, Deny, Allow, Option(usize), Own, Before, Send, Links, LinkClaude, LinkQuestions, LinkAsks, LinkCodex, LinkCodexAsks, ClearOne(usize), Review(usize),
    /// Translating, and the teleprompter.
    Words2, Into(usize), Paste, Swap, CopyOut, StartRoll, RollText, RollPlay, RollBack, Slower, Faster, Smaller, Bigger, RollHide, RollClose,
    /// Their settings.
    Find, Hit(usize), ClockFace(usize), ClockInk(usize), LookOf(usize), Key(usize), Unfold(bool), Display(usize), Source, Clicks(bool, usize), ShowsTab(Tab), Blank(Blank), Fill(Blank), Windows(&'static str), Hears(usize), Shows(Widget), ShowsTile(usize), Grip(Row), NoCity, NoPrayer, Locate, Leave(Which), Methods, Method(i64), Minute(usize, bool) }

impl Spot {
    /// Words are typed here.
    pub fn typed(self) -> bool { matches!(self, Spot::Field | Spot::Note | Spot::Todo | Spot::Search | Spot::Link | Spot::Own | Spot::Words2 | Spot::Blank(_) | Spot::Key(_) | Spot::Find) }
    /// It is dragged along.
    pub fn slides(self) -> bool { matches!(self, Spot::Master | Spot::Bright | Spot::App(_)) }
}

impl Spot {
    /// How small it gets while it is held down.
    pub fn held(self) -> f64 {
        match self {
            Spot::Track | Spot::Field | Spot::Minutes | Spot::Seconds | Spot::Tab(_) | Spot::Kind(_) | Spot::Section(_) | Spot::Flip(_) | Spot::Pick(..) | Spot::Colour(_) | Spot::LookOf(_) | Spot::ClockFace(_) | Spot::ClockInk(_) | Spot::Thumb | Spot::Note | Spot::Todo | Spot::Tick(_) | Spot::Often(_) | Spot::Coming | Spot::Device | Spot::Master | Spot::Bright | Spot::App(_) | Spot::Output(_) | Spot::File(_) | Spot::Search | Spot::Clip(_) | Spot::Tile(_) | Spot::Short(_) | Spot::Link
            | Spot::Sky | Spot::Mirror | Spot::DueOpen(_) | Spot::Take(_) | Spot::Read(_) | Spot::OpenPop | Spot::Blank(_) | Spot::SideOpen | Spot::Hears(_) | Spot::Shows(_) | Spot::ShowsTile(_) | Spot::Grip(_) | Spot::Key(_) | Spot::ShowsTab(_) | Spot::Find | Spot::Hit(_) => 1.0,
            Spot::Own | Spot::Words2 | Spot::Option(_) | Spot::RollText => 1.0,
            Spot::AskLater | Spot::Deny | Spot::Allow | Spot::Before | Spot::Send | Spot::Links | Spot::LinkClaude | Spot::LinkQuestions | Spot::LinkAsks | Spot::LinkCodex | Spot::LinkCodexAsks | Spot::Review(_) | Spot::Into(_) | Spot::StartRoll | Spot::RollHide => 0.93,
            Spot::To(Section::Prayer | Section::Notify) => 1.0,
            Spot::Chip(_) | Spot::Focus(_) | Spot::Reset | Spot::Start | Spot::Quit | Spot::Clear | Spot::Quick(_) | Spot::Forget | Spot::Set | Spot::Later | Spot::OpenFile | Spot::ShowFile | Spot::Browse | Spot::SaveShort
            | Spot::Share | Spot::ToPhone | Spot::Target(_) | Spot::PhoneEnd | Spot::PhoneNew | Spot::PhoneWall | Spot::SidePick(_) | Spot::SideDone | Spot::SideCancel
            | Spot::Join | Spot::Bring | Spot::To(_) | Spot::Lend(_) | Spot::Undo | Spot::Keep | Spot::ClearAll | Spot::PopCode | Spot::Fill(_) | Spot::Windows(_) | Spot::NoCity | Spot::NoPrayer | Spot::Locate | Spot::Leave(_) | Spot::Methods | Spot::Method(_) | Spot::Unfold(_) | Spot::Clicks(..) => 0.93,
            _ => 0.86,
        }
    }
}

pub struct Page {
    pub song: Song,
    pub near: Option<Rgb>,
    /// The words of the song, the line that is sung, and since when.
    pub lines: crate::lyrics::Lines,
    pub line: String,
    pub line_at: Option<Instant>,
    pub when: When,
    pub over: Option<Spot>,
    /// The bar while it is being dragged, 0 to 1.
    pub drag: Option<f64>,
    /// What is held down or springs back, and its size.
    pub press: Option<(Spot, f64)>,
    pub pulse: f64,
    /// How far the cat on the cover nods.
    pub nod: f64,
    pub tab: Tab,
    /// How far the page has come in after a click on its tab, 0 to 1.
    pub come: f64,
    pub clocks: Clocks,
    /// The last notice: it is still seen while it fades.
    pub told: Option<Notice>,
    pub field: Field,
    /// Plus and minus change the seconds: you clicked them on the big clock.
    pub pick_seconds: bool,
    /// A short word to you, and how strong it still is.
    pub flash: Option<(String, f64)>,
    pub set: Settings,
    pub section: Section,
    /// How far down the settings are, in points.
    pub scroll: f64,
    /// A switch on its way, and how far it is, 0 to 1 and a little over.
    pub flip: Option<(Item, f64)>,
    /// What the closed island says with nothing going on.
    pub idle: String,
    pub note: Field,
    pub note_scroll: f64,
    pub todos: Todos,
    pub todo: Field,
    pub todo_scroll: f64,
    /// The time in the to-do you type, and whether you said it is not meant as one.
    pub timed: Option<Timed>,
    pub keep_words: bool,
    pub edit: Option<Edit>,
    /// The next to-do with a time, under the clock.
    pub coming: Option<(String, Tab)>,
    pub mix: Mix,
    pub mix_scroll: f64,
    /// A slider that is being dragged, and how far it is.
    pub level: Option<(Spot, f64)>,
    pub tray: Tray,
    pub controls: Controls,
    pub board: Board,
    /// The battery at the top. Your phone, in the tray. You are choosing what sits beside the music.
    pub power: Battery,
    pub link: Link,
    pub side: Option<beside::Edit>,
    pub forms: Forms,
    pub tabs: Tabs,
    pub keys: crate::keys::Keys,
    pub find: crate::finder::Finder,
    pub inbox: Inbox,
    /// What the closed island tells now, and the last one: it is still seen while it fades. What was told last of all.
    pub brief: Option<Shown>,
    pub said: Option<Shown>,
    pub last: Front,
    /// The island is open. A window lies under it, and it makes way.
    pub open: bool,
    pub thin: bool,
    /// What the closed island shows, and what is beside it. The last of that is kept while it fades.
    pub shut: Shut,
    pub beside: Option<Bubble>,
    pub besides: Bubble,
    /// Shown there for a moment, and the last level.
    pub peek: Option<Peek>,
    pub passed: Option<Passing>,
    /// A long job and a download, when there are any, and the one that was on the closed island last. How far the ring has turned, and when it closed.
    pub job: Option<Going>,
    pub load: Option<Going>,
    pub working: Option<Going>,
    pub spin: f64,
    pub popped: Option<Instant>,
    /// The battery runs low.
    pub low: Option<Notice>,
    pub agents: Agents,
    /// How often the sign of an agent at work has moved.
    pub beats: u64,
    pub words: Words,
    pub roll: Roll,
    /// The icons of files and apps, by their path. Nothing: it has none.
    pub icons: HashMap<String, Option<Icon>>,
}

impl Default for Page {
    fn default() -> Self {
        Self { song: Song::default(), nod: 0.0, near: None, lines: None, line: String::new(), line_at: None, when: When::default(), over: None, drag: None, press: None, pulse: 1.0, tab: Tab::Home, come: 1.0, clocks: Clocks::default(), told: None, field: Field::default(), pick_seconds: false, flash: None, set: Settings::default(), section: Section::General, scroll: 0.0, flip: None, idle: String::new(),
            note: Field::sized(20000, true), note_scroll: 0.0, todos: Todos::default(), todo: Field::sized(crate::todos::LONGEST, false), todo_scroll: 0.0, timed: None, keep_words: false, edit: None, coming: None,
            mix: Mix::default(), mix_scroll: 0.0, level: None, tray: Tray::default(), controls: Controls::default(), board: Board::default(), power: Battery::default(), link: Link::default(), side: None, forms: Forms::default(), tabs: Tabs::default(), keys: Default::default(), find: Default::default(), inbox: Inbox::default(), brief: None, said: None, last: Front::Notice, open: false, thin: false, shut: Shut::Nothing, beside: None, besides: Bubble::Todo, peek: None, passed: None, job: None, load: None, working: None, spin: 0.0, popped: None, low: None, agents: Agents::default(), beats: 0, words: Words::default(), roll: Roll::default(), icons: HashMap::new() }
    }
}

/// What lies under the pointer, and the part to draw again when it changes.
pub fn find(c: &Canvas, p: &Page, at: (f64, f64)) -> Option<(Spot, Box)> {
    let near = |b: Box| Box::new(b.x - 3.0, b.y - 3.0, b.w + 6.0, b.h + 6.0);
    let timers = || c.fonts.as_ref().and_then(|f| timers::places(f, p).into_iter().rev().find(|(_, b, can)| *can && b.holds(at)).map(|(s, b, _)| (s, near(b))));
    let f = c.fonts.as_ref();
    match p.front() {
        Front::Notice => return timers(),
        Front::Roll => return f.and_then(|f| prompter::places(f, p).into_iter().rev().find(|b| b.1.holds(at))).map(|(s, b)| (s, if s == Spot::RollText { NOWHERE } else { near(b) })),
        Front::Ask | Front::Quiz => return f.and_then(|f| asks::ask_places(f, p).into_iter().rev().find(|b| b.1.holds(at))).map(|(s, _, again)| (s, again)),
        _ => {}
    }
    if let Some(b) = &p.brief { return c.fonts.as_ref().and_then(|f| messages::brief_places(f, b, p.closed()).into_iter().rev().find(|b| b.1.holds(at))).map(|(s, b)| (s, if s == Spot::OpenPop { NOWHERE } else { near(b) })); }
    if let Some((t, b, _)) = tabs(p).iter().find(|t| t.1.holds(at)) { return Some((Spot::Tab(*t), near(*b))); }
    match p.tab {
        Tab::Home => {
            let side = || f.and_then(|f| beside::places(f, p).into_iter().rev().find(|b| b.1.holds(at))).map(|(s, _, again)| (s, again));
            if p.side.is_some() { return side(); }
            if pencil(p).holds(at) && p.flash.is_none() { return Some((Spot::SideEdit, near(pencil(p)))); }
            let now = beside::now(p);
            let next = Box { y: if now == beside::CLOCK { 164.0 } else { COMING.y }, ..COMING };
            spot(at, p).map(|s| (s, if s == Spot::Track { ROW } else { BUTTONS })).or_else(|| (p.coming.is_some() && now <= beside::CLOCK && next.holds(at)).then_some((Spot::Coming, NOWHERE))).or_else(side)
        }
        Tab::Notes => c.fonts.as_ref().and_then(|f| notes::places(f, p).into_iter().rev().find(|b| b.1.holds(at))).map(|(s, _, again)| (s, again)),
        Tab::Tray => c.fonts.as_ref().and_then(|f| tray::places(f, p).into_iter().rev().find(|b| b.1.holds(at))).map(|(s, _, again)| (s, again)),
        Tab::Widgets => c.fonts.as_ref().and_then(|f| widgets::places(f, p).into_iter().rev().find(|b| b.1.holds(at))).map(|(s, _, again)| (s, again)),
        Tab::Agents => f.and_then(|f| asks::places(f, p).into_iter().rev().find(|b| b.1.holds(at))).map(|(s, _, again)| (s, again)),
        Tab::Translate => f.and_then(|f| translate::places(f, p).into_iter().rev().find(|b| b.1.holds(at))).map(|(s, _, again)| (s, again)),
        Tab::Messages => messages::places(p).into_iter().rev().find(|b| b.1.holds(at)).map(|(s, _, again)| (s, again)),
        Tab::Controls => controls::places(p).into_iter().rev().find(|b| b.1.holds(at)).map(|(s, _, again)| (s, again)),
        Tab::Sound => mixer::places(p).into_iter().rev().find(|b| b.1.holds(at)).map(|(s, b)| (s, near(b))),
        Tab::Find => crate::finder::places(p).into_iter().find(|b| b.1.holds(at)).map(|(s, _, again)| (s, again)),
        Tab::Timer => timers(),
        Tab::Settings => c.fonts.as_ref().and_then(|f| options::places(f, p).into_iter().rev().find(|b| b.1.holds(at))).map(|(s, b)| (s, near(b))),
    }
}

fn spot(at: (f64, f64), p: &Page) -> Option<Spot> {
    let song = &p.song;
    if !song.there { return None; }
    if song.others && moved(p, SOURCE).holds(at) { return Some(Spot::Source); }
    if let Some(i) = (0..3).position(|i| button(p, i).holds(at)) { return Some([Spot::Previous, Spot::Play, Spot::Next][i]); }
    (song.length > 1.0 && slim(p, TRACK).holds(at)).then_some(Spot::Track)
}

pub fn along(p: &Page, x: f64) -> f64 { let t = slim(p, TRACK); ((x - t.x) / t.w).clamp(0.0, 1.0) }
/// Some looks leave more room between the music and what is beside it: this box gets narrower for it, or moves over.
fn slim(p: &Page, b: Box) -> Box { Box { w: b.w - p.skin().gap(), ..b } }
fn moved(p: &Page, b: Box) -> Box { Box { x: b.x - p.skin().gap(), ..b } }
fn button(p: &Page, i: usize) -> Box { Box { x: BUTTON[i].x - p.skin().gap() / 2.0, ..BUTTON[i] } }
/// With room for the widest of them.
#[cfg(test)]
pub fn wide_bars(s: Skin) -> Box { let b = bars_at(s); Box { x: b.x + b.w - WIDEST, w: WIDEST, ..b } }
pub fn bars_at(s: Skin) -> Box { Box { x: BARS_AT.x - s.gap(), ..BARS_AT } }
/// The cover and what moves with it.
pub fn cover_part(s: Skin) -> Box { if s == Skin::Sticker { Box::new(18.0, 42.0, 114.0, 141.3) } else { COVER_PART } }
/// The scroll bar of the cream look, which shows how far the song is.
pub const SLIDER: Box = Box::new(443.0, 58.0, 18.0, 154.0);

pub fn order(s: Spot) -> Option<Order> { match s { Spot::Previous => Some(Order::Previous), Spot::Play => Some(Order::Toggle), Spot::Next => Some(Order::Next), Spot::Source => Some(Order::Other), _ => None } }

pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

impl Page {
    /// What is told now. What rings goes first.
    pub fn notice(&self) -> Option<&Notice> { self.clocks.notice.as_ref().or(self.todos.notice.as_ref()).or(self.low.as_ref()) }
    /// The island at rest. Words about what comes next need more room.
    pub fn idle_wide(&self) -> f64 { match self.set.get(Item::Idle) { 3 if !self.idle.is_empty() => 300.0, 4 if !self.idle.is_empty() => 210.0, _ => crate::draw::CLOSED_IDLE } }
    /// The closed island shows the words of the song.
    pub fn sings(&self) -> bool { self.lines.is_some() && self.set.on(Item::Lyrics) && self.set.on(Item::Sings) }
    /// How far a new line has slid up into its place.
    pub fn slid(&self) -> f64 { self.line_at.map_or(1.0, |t| 1.0 - (1.0 - (t.elapsed().as_secs_f64() / 0.32).min(1.0)).powi(3)) }
    pub fn skin(&self) -> Skin { Skin::of(self.set.get(Item::Look)) }
    /// The clock as you want it, and its colour.
    pub fn clock_style(&self, size: f64, side: Side) -> (Style, Rgb) {
        let (_, face, thick) = CLOCKS[self.set.get(Item::ClockFont) as usize];
        let skin = self.skin();
        // on the sign the classic face is a tube that is bent from one piece
        let face = if skin == Skin::Neon && face == Face::Display { Face::Wide } else { face };
        let own = self.set.get(Item::ClockColour) as usize;
        (Style { face, size, weight: if thick { [300, 400, 600, 700][self.set.get(Item::ClockWeight) as usize] } else { 400 }, side }, skin.clock().filter(|_| own == 0).unwrap_or(options::ink(own).1))
    }
    /// How many times as wide you want the closed island, and how much higher.
    /// A pill is higher than a notch.
    pub fn closed(&self) -> (f64, f64) { let (k, more) = [(0.9, -4.0), (1.0, 0.0), (1.12, 6.0)][self.set.get(Item::Size) as usize]; (k, more + if self.floats() { 6.0 } else { 0.0 }) }
    /// It hangs free below the edge.
    pub fn floats(&self) -> bool { self.set.get(Item::Shape) == 1 }
    /// Only a line is left of it now: nothing on it has news.
    pub fn is_line(&self) -> bool { self.thin && !self.open && !self.asks() && matches!(self.shut, Shut::Nothing | Shut::On(_)) }
    /// How far from the edge it is.
    pub fn top(&self) -> f64 { if !self.floats() { 0.0 } else if self.is_line() { crate::ghost::LINE_TOP } else { 8.0 } }

    /// What goes before the rest.
    pub fn front(&self) -> Front {
        if self.notice().is_some() { Front::Notice } else if self.roll.on { Front::Roll } else if self.open { Front::Page } else if let Some(a) = self.agents.first() {
            if let What::May { .. } = a.what { Front::Ask } else { Front::Quiz }
        } else if self.brief.is_some() { Front::Brief } else { Front::Closed }
    }

    /// A message hangs on its thread below the closed island, which stays as it is.
    pub fn hung(&self) -> bool { self.skin().hangs() && self.front() == Front::Brief && matches!(&self.brief, Some(b) if matches!(b.what, messages::Brief::Message(_))) }

    /// It tells you something now, large or small.
    pub fn asks(&self) -> bool { !matches!(self.front(), Front::Page | Front::Closed) }

    /// Its size then, how round it is, and its upper corners.
    pub fn told_shape(&self) -> ((f64, f64), f64, f64) {
        let s = self.told_notch();
        match self.front() { Front::Brief => s, f if self.floats() => (s.0, if f == Front::Notice { 42.0 } else { 34.0 }, 0.0), _ => s }
    }
    fn told_notch(&self) -> ((f64, f64), f64, f64) {
        match self.front() {
            Front::Roll => (prompter::SIZE, 28.0, 14.0),
            Front::Ask => (asks::MAY, 28.0, 14.0),
            Front::Quiz => ((asks::QUIZ, self.agents.shown.as_ref().map_or(140.0, |s| s.high.max(140.0))), 28.0, 14.0),
            Front::Brief => self.brief.as_ref().map_or(((300.0, 62.0), 28.0, 14.0), |b| b.shape(self.closed())),
            _ => ((self.notice().map_or(300.0, |n| n.wide()), 84.0), 28.0, 14.0),
        }
    }

    /// The tabs stay in the middle of a page that is wider.
    fn shift(&self) -> f64 { if self.tab == Tab::Widgets { widgets::shift(self) } else { 0.0 } }
    pub fn flash_part(&self) -> Box { header(self) }

    pub fn pressed(&self, s: Spot) -> f64 { self.press.filter(|p| p.0 == s).map_or(1.0, |p| p.1) }

    /// How large the page is that you picked.
    pub fn size(&self) -> (f64, f64) { match self.tab { Tab::Settings => options::SIZE, Tab::Widgets => self.board.size(), Tab::Messages => self.inbox.size(), Tab::Controls => self.controls.size(), Tab::Find => self.find.size(), _ => crate::draw::OPEN } }
    /// The colour you chose, if it does not come from the music.
    pub fn tone(&self) -> Option<Rgb> { options::COLOURS[self.set.get(Item::Colour) as usize].1 }
    pub fn spires(&self) -> bool { self.set.on(Item::Spires) && self.set.get(Item::Motion) != 2 }

    /// The bars and the spectrum are on this page.
    pub fn has_bars(&self) -> bool { self.tab == Tab::Home && self.song.there && self.side.is_none() }

    /// How far the bar is filled, and the time that stands for.
    fn progress(&self) -> (f64, f64) {
        let l = self.song.length;
        if l <= 1.0 { return (0.0, 0.0); }
        let share = self.drag.unwrap_or_else(|| self.song.now() / l);
        (share, share * l)
    }

    /// What the progress row shows: as long as this stays the same there is nothing to draw.
    pub fn row(&self, scale: f64) -> (String, i64) { let (share, at) = self.progress(); (clock(at), (share * slim(self, TRACK).w * scale) as i64) }
}

/// What the closed island tells, or told last.
pub fn tells(c: &Canvas, p: &Page) {
    let Some(f) = &c.fonts else { return };
    match p.last {
        Front::Roll => prompter::draw(c, f, p),
        Front::Ask | Front::Quiz => if let Some(What::May { .. }) = p.agents.shown.as_ref().map(|s| &s.what) { asks::may(c, f, p) } else { asks::quiz(c, f, p) },
        Front::Brief => if let Some(b) = &p.said { messages::brief(c, f, p, b) },
        _ => timers::notice(c, f, p),
    }
}

/// `fades`: the bars as they are now, as long as they are not painted by hand.
pub fn draw(c: &Canvas, p: &Page, fades: Option<&Look>) {
    let Some(f) = &c.fonts else { return };
    c.coming(p.come, if p.set.get(Item::Motion) == 2 { 0.0 } else { 6.0 * (1.0 - p.come) }, &|| match p.tab {
        Tab::Home => { home(c, p); if let Some(l) = fades.filter(|_| p.has_bars()) { c.soft(l, p.spires()); } }
        Tab::Notes => notes::draw(c, f, p),
        Tab::Timer => timers::draw(c, f, p),
        Tab::Tray => tray::draw(c, f, p),
        Tab::Widgets => widgets::draw(c, f, p),
        Tab::Controls => controls::draw(c, f, p),
        Tab::Agents => asks::draw(c, f, p),
        Tab::Translate => translate::draw(c, f, p),
        Tab::Messages => messages::draw(c, f, p),
        Tab::Sound => mixer::draw(c, f, p),
        Tab::Settings => options::draw(c, f, p),
        Tab::Find => crate::finder::draw(c, f, p),
    });
    if p.tab == Tab::Find { return; }
    // the tabs come last: the light behind the song reaches under them. On some looks they stand on a title bar
    c.bar.set(c.skin.titled());
    let icon = Style { face: Face::Icons, size: 13.0, weight: 400, side: Side::Middle };
    for (t, b, sign) in tabs(p) {
        let (own, on, over) = (Box { x: b.x + c.edge(), ..b }, t == p.tab, p.over == Some(Spot::Tab(t)));
        if on || over { c.fill(WHITE, if on { PICKED } else { 0.078 }, own, 13.0); }
        let _ = f.write(c, sign, icon, if on { ON_PICKED } else if over { WHITE } else { GREY }, own);
    }
    if let Some((words, seen)) = &p.flash { c.dimmed(*seen, &|| { let _ = f.write(c, words, Style { face: Face::Text, size: 11.5, weight: 600, side: Side::Right }, WHITE, Box { x: free(p) - 4.0 - 230.0 + c.edge(), w: 230.0, ..FLASH }); }); } else if p.tab == Tab::Home && p.side.is_none() {
        let b = Box { x: pencil(p).x + c.edge(), ..pencil(p) };
        c.sized(b, p.pressed(Spot::SideEdit), &|| { if p.over == Some(Spot::SideEdit) { c.fill(WHITE, timers::HOVER, b, 12.8); } let _ = f.write(c, "\u{E70F}", icon, GREY, b); });
    }
    if let (Some((b, x)), Some(l)) = (power(p), p.power.level) {
        let _ = f.write(c, &format!("{}%", (l * 100.0).round()), Style { face: Face::Text, size: 11.5, weight: 600, side: Side::Left }, GREY, Box::new(x + c.edge(), 16.8, 40.0, 15.2));
        widgets::battery(c, Box { x: b.x + c.edge(), ..b }, l, p.power.charging);
    }
    c.bar.set(false);
}

fn home(c: &Canvas, p: &Page) {
    let Some(fonts) = &c.fonts else { return };
    let left = c.left();
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |s: &str, face, size, weight, side, ink, b| { let _ = fonts.write(c, s, Style { face, size, weight, side }, ink, at(b)); };
    use {Face::*, Side::*};

    if let Some(e) = &p.side { beside::choose(c, fonts, p, e); } else if !p.song.there {
        c.fill([0.11, 0.11, 0.118], 1.0, at(Box::new(210.0, 79.0, 52.0, 52.0)), 14.0);
        write("\u{E8D6}", Icons, 22.0, 400, Middle, GREY, Box::new(210.0, 79.0, 52.0, 52.0));
        write("Nothing playing", Display, 14.0, 600, Middle, WHITE, Box::new(22.0, 141.0, 428.0, 18.6));
        write("Play something in Spotify, YouTube or any player", Text, 11.5, 400, Middle, GREY, Box::new(22.0, 161.6, 428.0, 15.3));
    } else {
        if let Some(g) = &c.glow { unsafe { c.target.DrawBitmap(g, Some(&at(Box::new(0.0, 0.0, 640.0, 228.0)).rect()), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None); } } else if c.large.is_some() && c.skin.glows() { c.halo(at(Box::new(-6.0, 53.8, 150.0, 150.0))); }
        let lit = c.glow.is_some().then(|| p.near.map(readable)).flatten();

        c.sized(at(COVER), p.pulse, &|| {
            c.large_cover(at(COVER), p);
            if c.large.is_none() { write("\u{E8D6}", Icons, 34.0, 400, Middle, DARK, COVER); }
        });
        let title = Style { face: Display, size: 16.0, weight: 600, side: Left };
        let wide = at(slim(p, TITLE));
        if let Some([_, _, amber]) = c.tubes() { c.glowing(amber, 11.0, &|k| { let _ = fonts.write(c, &p.song.title, title, k, wide); }); } else { let _ = fonts.write(c, &p.song.title, title, WHITE, wide); }
        write(&p.song.artist, Text, 12.5, 400, Left, if lit.is_some() { [0.78, 0.78, 0.8] } else { GREY }, slim(p, if p.song.others { Box { w: ARTIST.w - SOURCE.w, ..ARTIST } } else { ARTIST }));
        let source = moved(p, SOURCE);
        if p.song.others { c.sized(at(source), p.pressed(Spot::Source), &|| { if p.over == Some(Spot::Source) { c.fill(WHITE, timers::HOVER, at(source), 9.0); } write("\u{E8AB}", Icons, 11.0, 400, Middle, GREY, source); }); }

        if p.song.length > 1.0 {
            let (share, time) = p.progress();
            let (row, track) = (slim(p, ROW), slim(p, TRACK));
            let ink = lit.or(c.skin.times()).unwrap_or(GREY);
            write(&clock(time), Text, 10.5, 400, Left, ink, Box::new(row.x, track.y, 38.0, track.h));
            write(&format!("-{}", clock(p.song.length - time)), Text, 10.5, 400, Right, ink, Box::new(row.x + row.w - 38.0, track.y, 38.0, track.h));
            c.thumb_of(share, crate::draw::OPEN.1);
            c.slider(at(track), 5.0, share, lit.or(c.skin.song()), p.over == Some(Spot::Track) || p.drag.is_some(), true, true);
        }

        let lyric = slim(p, LYRIC);
        if p.lines.is_some() && p.set.on(Item::Lyrics) && !p.line.is_empty() {
            // a long line goes on below, and gets smaller letters when there is no more room, so that its end is never missing
            let (style, high, all) = (10..=17).rev().map(|s| {
                let (style, high) = (Style { face: Display, size: s as f64, weight: 600, side: Left }, (s as f64 * 1.28).round());
                (style, high, fonts.wrap(&p.line, style, lyric.w, 8))
            }).find(|(s, high, all)| s.size == 10.0 || high * all.len() as f64 <= 58.0).unwrap();
            let (k, y) = (p.slid(), lyric.y + (lyric.h - high * all.len() as f64) / 2.0);
            c.dimmed(k, &|| for (i, l) in all.iter().enumerate() { let _ = fonts.write(c, l, style, WHITE, at(Box::new(lyric.x, y + high * i as f64 + 8.0 * (1.0 - k), lyric.w, high))); });
        }

        if p.spires() { c.meter(at(SPECTRUM)); }
        c.keys(at(button(p, 0)));
        for (i, what) in [Spot::Previous, Spot::Play, Spot::Next].into_iter().enumerate() {
            let (b, sign) = (button(p, i), ["\u{E892}", if p.song.playing { "\u{E769}" } else { "\u{E768}" }, "\u{E893}"][i]);
            let style = Style { face: Icons, size: if i == 1 { 22.0 } else { 17.0 }, weight: 400, side: Middle };
            c.sized(at(b), p.pressed(what), &|| {
                if p.over == Some(what) { c.fill(WHITE, HOVER, at(b), b.w / 2.0); }
                // on the hand-drawn look the one in the middle stands on a black block
                let ink = if i == 1 && c.skin == Skin::Doodle { ON_COLOUR } else { WHITE };
                if let Some([_, cyan, _]) = c.tubes() { c.glowing(cyan, 12.0, &|k| { let _ = fonts.write(c, sign, style, k, at(b)); }); } else { let _ = fonts.write(c, sign, style, ink, at(b)); }
            });
        }
    }

    if beside::now(p) != 0 { return beside::draw(c, fonts, p); }
    // the calendar and the clock beside it
    let w = &p.when;
    let (top, low) = c.skin.inset();
    write(&w.month, Display, 15.0, 600, Left, WHITE, Box::new(469.2, 46.0 + top, 148.0, 20.0));
    for (i, d) in w.days.iter().enumerate() {
        let x = 468.0 + i as f64 * 30.0;
        write(&d.name, Text, 10.0, 600, Middle, if i == 2 { WHITE } else { GREY }, Box::new(x, 72.8 + top, 30.0, 13.3));
        if i == 2 { c.disc(RED, 1.0, at(Box::new(x + 2.0, 98.8 + top, 26.0, 26.0)), 13.0); }
        write(&d.number.to_string(), Text, 13.0, if i == 2 { 700 } else { 400 }, Middle, if i < 2 { DARK } else if i == 2 { ON_COLOUR } else { WHITE }, Box::new(x, 98.8 + top, 30.0, 26.0));
    }
    let up = if p.coming.is_some() { 18.4 } else { 0.0 } + low;
    let (style, ink) = p.clock_style(30.0, Left);
    let b = at(Box::new(468.2, 198.7 - fonts.tall(style) - up, 150.0, fonts.tall(style)));
    if c.skin == Skin::Neon { c.glowing(ink, 18.0, &|k| { let _ = fonts.write(c, &w.time, style, k, b); }); } else { let _ = fonts.write(c, &w.time, style, ink, b); }
    write(&w.date, Text, 11.5, 400, Left, GREY, Box::new(469.2, 195.5 - up, 148.0, 15.3));
    if let Some((next, _)) = &p.coming { write(next, Text, 11.5, 600, Left, WHITE, Box { y: COMING.y - low, ..COMING }); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_a_clock() { assert_eq!([clock(0.0), clock(59.9), clock(214.0), clock(3723.0), clock(-4.0)], ["0:00", "0:59", "3:34", "1:02:03", "0:00"]); }

    #[test]
    fn the_pointer_finds_what_it_is_on() {
        let mut song = Page { song: Song { there: true, length: 200.0, ..Default::default() }, ..Default::default() };
        assert_eq!(spot((243.0, 189.0), &song), Some(Spot::Previous));
        assert_eq!(spot((296.0, 189.0), &song), Some(Spot::Play));
        assert_eq!(spot((349.0, 189.0), &song), Some(Spot::Next));
        assert_eq!(spot((200.0, 157.0), &song), Some(Spot::Track));
        assert_eq!(spot((80.0, 120.0), &song), None);
        assert_eq!((along(&song, 180.0), along(&song, 296.0), along(&song, 900.0)), (0.0, 0.5, 1.0));
        song.song.length = 0.0;
        assert_eq!(spot((200.0, 157.0), &song), None);
    }

    #[test]
    fn no_bar_crosses_a_part_drawn_alone() {
        // a fine spectrum is the widest, and the gap of a look moves them
        for s in Skin::ALL { for part in [cover_part(s), ROW, BUTTONS, SIDE, header(&Page::default()), if s == Skin::Retro { SLIDER } else { SIDE }] { for strip in [wide_bars(s), SPECTRUM] {
            // a pixel or two is added around each
            let apart = part.x + part.w + 1.5 <= strip.x || strip.x + strip.w + 1.5 <= part.x || part.y + part.h + 0.5 <= strip.y || strip.y + strip.h + 1.5 <= part.y;
            assert!(apart, "{s:?} {},{} and {},{}", part.x, part.y, strip.x, strip.y);
        } } }
    }
}
