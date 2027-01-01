//! Quick search: one box for your apps, Windows' settings, files, what you copied and what the island can do. It also works
//! out sums. Nothing you type leaves the PC unless you pick the web line.

use crate::colour::{Rgb, WHITE};
use crate::clips::What;
use crate::draw::{Box, Canvas};
use crate::field::Field;
use crate::files::Found;
use crate::page::{Page, Spot, Tab, DARK, GREY, NOWHERE};
use crate::search::{self, Hit, Kind, Names, Want};
use crate::settings::Item;
use crate::text::{Face::*, Fonts, Side::*, Style};
use crate::things::plain;
use crate::timers::{BLUE, FILL1, GREEN, ORANGE};
use crate::*;
use std::sync::Arc;
use windows::core::Result;

pub const WIDE: f64 = 560.0;
const ROWS: usize = 8;
/// Everything but files and the web line.
const OWN: usize = 5;
pub const BOX: Box = Box::new(17.6, 12.8, 524.0, 41.6);
const WORDS: Box = Box::new(61.6, 22.4, 468.0, 22.4);
const TYPE: Style = Style { face: Text, size: 17.0, weight: 400, side: Left };
const WAIT: Duration = Duration::from_millis(70);
const KEEP: Duration = Duration::from_secs(180);

pub struct Finder {
    pub field: Field,
    pub rows: Vec<Hit>,
    pub picked: usize,
    own: Vec<Hit>,
    files: Vec<Hit>,
    apps: Vec<(String, String)>,
    apps_read: Option<Instant>,
    names: Arc<Names>,
    /// How often each was opened from here.
    used: Vec<(u32, String)>,
    /// Which search is the newest, and when to look among the files.
    round: u32,
    soon: Option<Instant>,
    /// When to let go of the names of the files.
    forget: Option<Instant>,
    /// What is being opened, in case that fails.
    opening: Option<String>,
    at: (f64, f64),
    icons: Vec<String>,
}
impl Default for Finder { fn default() -> Self { Self { field: Field::sized(200, false), rows: vec![], picked: 0, own: vec![], files: vec![], apps: vec![], apps_read: None, names: Default::default(), used: vec![], round: 0, soon: None, forget: None, opening: None, at: (0.0, 0.0), icons: vec![] } } }

impl Finder {
    fn nothing(&self) -> bool { self.rows.is_empty() && !self.field.string().trim().is_empty() }
    pub fn size(&self) -> (f64, f64) { (WIDE, 68.0 + if self.rows.is_empty() { 0.0 } else { self.rows.len() as f64 * 38.0 + 8.0 } + if self.nothing() { 26.0 } else { 0.0 }) }
    pub fn load(&mut self, text: &str) { self.used = text.lines().filter_map(|l| { let (n, k) = l.split_once('\t')?; Some((n.parse().ok()?, k.to_string())) }).take(60).collect(); }
    fn often(&self, h: &Hit) -> f64 { h.key().and_then(|k| self.used.iter().find(|u| u.1 == k)).map_or(0.0, |u| (3.0 + u.0 as f64 * 2.0).min(14.0)) }

    fn count(&mut self, key: String) -> String {
        match self.used.iter_mut().find(|u| u.1 == key) { Some(u) => u.0 = (u.0 + 1).min(1000), None => self.used.push((1, key.clone())) }
        if self.used.len() > 60 { if let Some(i) = self.used.iter().enumerate().filter(|u| u.1.1 != key).min_by_key(|u| u.1.0).map(|u| u.0) { self.used.remove(i); } }
        self.used.iter().map(|u| format!("{}\t{}\n", u.0, u.1)).collect()
    }
}

fn row(i: usize) -> Box { Box::new(17.6, 60.8 + 38.4 * i as f64, 524.0, 38.4) }

pub fn places(p: &Page) -> Vec<(Spot, Box, Box)> {
    std::iter::once((Spot::Find, BOX, NOWHERE)).chain((0..p.find.rows.len()).map(|i| (Spot::Hit(i), row(i), NOWHERE))).collect()
}
pub fn letter(f: &Fonts, p: &Page, x: f64) -> usize { f.letter(&p.find.field, TYPE, WORDS, x).unwrap_or(0) }

pub fn draw(c: &Canvas, f: &Fonts, p: &Page) {
    let (s, left) = (&p.find, c.edge());
    let at = |b: Box| Box { x: b.x + left, ..b };
    let write = |t: &str, style, ink: Rgb, b| { let _ = f.write(c, t, style, ink, at(b)); };
    write("\u{E721}", Style { face: Icons, ..TYPE }, GREY, Box::new(26.4, 25.6, 35.2, 16.8));
    if s.field.text.is_empty() { write("Search apps, files, settings and what you copied", TYPE, DARK, Box::new(63.2, 22.4, 466.4, 22.4)); }
    let _ = f.line(c, &s.field, TYPE, WHITE, p.tone().unwrap_or(BLUE), at(WORDS));
    if s.nothing() { write("Nothing found", Style { size: 12.5, ..TYPE }, GREY, Box::new(63.6, 60.0, 300.0, 16.8)); }
    for (i, h) in s.rows.iter().enumerate() {
        let b = row(i);
        if i == s.picked { c.fill(WHITE, FILL1, at(b), 11.0); }
        let icon = h.icon().and_then(|k| p.icons.get(&k)).and_then(|i| i.as_ref());
        let copied = (h.kind == Kind::Copied).then(|| p.tray.clips.list.iter().find(|c| c.turn.to_string() == h.target)).flatten();
        match (icon, copied.map(|c| &c.what)) {
            (Some(k), _) => c.stamp(&k.px, k.n, at(Box::new(b.x + 10.0, b.y + 8.2, 22.0, 22.0))),
            (_, Some(What::Picture(q))) => c.thumb(&q.small, q.n, at(Box::new(b.x + 8.8, b.y + 7.2, 24.0, 24.0)), 5.0),
            _ => write(h.sign, Style { face: Icons, size: 15.0, side: Middle, ..TYPE }, GREY, Box::new(b.x + 8.8, b.y + 12.0, 24.0, 15.2)),
        }
        let small = Style { size: 11.5, side: Right, ..TYPE };
        let wide = f.width(&h.detail, small).min(170.0);
        write(&h.detail, small, GREY, Box::new(b.x + 512.0 - wide, b.y + 11.2, wide, 15.2));
        let room = 468.0 - wide - 14.0;
        if h.kind == Kind::Sum { write(&h.name, Style { size: 15.0, weight: 600, ..TYPE }, WHITE, Box::new(b.x + 44.0, b.y + 9.6, room, 20.0)); } else { write(&h.name, Style { size: 13.0, ..TYPE }, WHITE, Box::new(b.x + 44.0, b.y + 10.4, room, 17.6)); }
    }
}

fn short(s: &str, most: usize) -> String { if s.chars().count() <= most { s.into() } else { s.chars().take(most - 1).collect::<String>().trim_end().to_string() + "…" } }
fn action(n: usize, p: &Page) -> Option<(String, String, &'static str)> {
    let (id, name, sign, _) = keys::nth(n, p)?;
    let name = if id == "settings" { "Island settings".into() } else { name };
    Some((id, name, sign))
}
fn from_action((id, name, sign): (String, String, &'static str), score: f64) -> Hit { let d = if id.starts_with("tab:") { "Island page" } else { "Island" }; Hit { sign, ..Hit::new(Kind::Action, name, d, id, score) } }

impl Island {
    pub fn load_search(&mut self) { if let Some(t) = self.kept_in.as_ref().and_then(|d| std::fs::read_to_string(d.join("searched.txt")).ok()) { self.page.find.load(&t); } }

    pub fn open_search(&mut self) -> Result<()> {
        if self.sees(Tab::Find) { return self.set_open(false); }
        let s = &mut self.page.find;
        s.forget = None;
        s.field.clear();
        if s.apps_read.is_none_or(|t| t.elapsed() > Duration::from_secs(600)) { s.apps_read = Some(Instant::now()); self.jobs.apps(); }
        if self.page.set.on(Item::SearchFiles) { let only = self.kept_in.as_ref().filter(|_| self.jobs.pretends()).map(|d| d.join("Files")); self.jobs.names(self.page.find.names.clone(), only); }
        self.search(false);
        self.open_by_key()?;
        self.show_tab(Tab::Find);
        self.type_here(Some(Spot::Find));
        Ok(())
    }

    /// You left search, or closed the island on it.
    pub fn leave_search(&mut self) { let s = &mut self.page.find; if s.forget.is_none() { s.round += 1; (s.soon, s.forget) = (None, Some(Instant::now() + KEEP)); } }

    /// Looks again. `keep`: what is picked stays picked.
    pub fn search(&mut self, keep: bool) {
        let typed = self.page.find.field.string().trim().to_string();
        let want = Want::new(&typed);
        let own = self.find_own(&typed, &want);
        let files = self.page.set.on(Item::SearchFiles) && want.len() >= 2;
        let s = &mut self.page.find;
        s.own = own;
        if !keep { s.files.clear(); s.picked = 0; }
        s.round += 1;
        s.soon = files.then(|| Instant::now() + WAIT); // looking through thousands of names for every letter would hold up typing
        self.show_found(keep);
    }

    fn find_own(&self, typed: &str, want: &Want) -> Vec<Hit> {
        let (p, s) = (&self.page, &self.page.find);
        let best = |mut v: Vec<Hit>, n: usize| { v.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.name.chars().count().cmp(&b.name.chars().count()))); v.truncate(n); v };
        if want.len() == 0 {
            // before you type: what you open most from here
            let mut all: Vec<_> = s.used.iter().collect();
            all.sort_by_key(|u| std::cmp::Reverse(u.0));
            return all.into_iter().take(4).filter_map(|(_, k)| {
                let (kind, id) = k.split_once(':')?;
                match kind {
                    "app" => s.apps.iter().find(|a| a.1 == id).map(|a| Hit::new(Kind::App, &a.0, "App", id, 0.0)),
                    "set" => search::PAGES.iter().find(|a| a.1 == id).map(|a| Hit::new(Kind::Setting, a.0, "Settings", id, 0.0)),
                    _ => (0..).map_while(|n| action(n, p)).find(|a| a.0 == id).map(|a| from_action(a, 0.0)),
                }
            }).collect();
        }
        let more = |h: Hit| (h.score > 0.0).then(|| Hit { score: h.score + s.often(&h), ..h });
        let mut all: Vec<Hit> = s.apps.iter().filter_map(|(name, id)| { let n = want.score(name); (n > 0.0).then(|| Hit::new(Kind::App, name, "App", id, n + 4.0 - if search::aside(name, id) { 35.0 } else { 0.0 })) }).filter_map(|h| { let n = s.often(&h); Some(Hit { score: h.score + n, ..h }) }).collect();
        all.extend(best(search::PAGES.iter().filter_map(|(name, page, words)| {
            let also = if want.len() < 3 { 0.0 } else { words.split(' ').map(|w| want.score(w) * 0.8).fold(0.0, f64::max) };
            more(Hit::new(Kind::Setting, *name, "Settings", *page, want.score(name).max(if also >= 60.0 { also } else { 0.0 })))
        }).collect(), 3));
        all.extend(best((0..).map_while(|n| action(n, p)).filter(|a| a.0 != "open" && a.0 != "search").filter_map(|a| { let n = want.score(&a.1); more(from_action(a, n)) }).collect(), 2));
        if p.set.on(Item::SearchCopied) && want.len() >= 2 {
            all.extend(best(p.tray.clips.list.iter().filter_map(|c| { let t = c.what.row(); let n = want.score(&t) * 0.75; (n > 0.0).then(|| Hit::new(Kind::Copied, t, format!("Copied {}", when::hour_text(c.at as i64)), c.turn.to_string(), n)) }).collect(), 2));
        }
        let mut all = best(all, OWN);
        if let Some(v) = search::sum(typed) { all.insert(0, Hit::new(Kind::Sum, search::show(v), "Enter copies it", search::plain(v), 100.0)); }
        if let Some(l) = search::link(typed) { all.insert(0, Hit::new(Kind::Link, format!("Open {typed}"), "Link", l, 100.0)); }
        all.truncate(OWN);
        all
    }

    fn show_found(&mut self, keep: bool) {
        let web = self.page.set.on(Item::SearchWeb);
        let s = &mut self.page.find;
        let was = s.rows.get(s.picked).filter(|_| keep && s.picked > 0).cloned();
        let typed = s.field.string().trim().to_string();
        s.rows = s.own.clone();
        if !typed.is_empty() {
            // a file you named exactly comes first. The others follow, so that nothing moves under your finger
            let sure = s.files.iter().position(|f| f.score >= 98.0 && s.own.first().is_none_or(|o| o.score < 70.0));
            if let Some(i) = sure { s.rows.insert(0, s.files[i].clone()); }
            let room = (ROWS - web as usize).saturating_sub(s.rows.len());
            let rest: Vec<_> = s.files.iter().enumerate().filter(|(i, _)| Some(*i) != sure).map(|f| f.1.clone()).take(room).collect();
            s.rows.extend(rest);
            if web { s.rows.push(Hit::new(Kind::Web, format!("Search the web for “{}”", short(&typed, 60)), "Google", typed, 0.0)); }
        }
        s.picked = was.and_then(|w| s.rows.iter().position(|r| (r.kind, &r.target) == (w.kind, &w.target))).unwrap_or(0);
        let new: Vec<String> = s.rows.iter().filter_map(|r| r.icon()).filter(|k| !self.page.icons.contains_key(k)).collect();
        self.page.icons.extend(new.iter().map(|n| (n.clone(), None)));
        self.page.find.icons.extend(new.iter().cloned());
        self.jobs.icons(new);
    }

    /// Searches again, and makes the island as high as what there is.
    fn search_again(&mut self, files: Option<Vec<Hit>>) -> Result<()> {
        if !self.sees(Tab::Find) { return Ok(()); }
        match files { Some(f) => { self.page.find.files = f; self.show_found(true); } None => self.search(true) }
        self.aim();
        if self.moving() { Ok(()) } else { self.whole() }
    }

    pub fn take_search(&mut self, f: Found) -> Result<()> {
        match f {
            Found::Apps(a) => if !a.is_empty() && a.len() != self.page.find.apps.len() { self.page.find.apps = a; self.search_again(None)?; },
            Found::Names => { let s = &mut self.page.find; if s.forget.is_none() && s.field.text.len() >= 2 && s.soon.is_none() { s.soon = Some(Instant::now()); } }
            Found::Files(round, v) => if round == self.page.find.round { self.search_again(Some(v))?; }, // else you typed on meanwhile
            _ => {}
        }
        Ok(())
    }

    /// Returns how long it can rest.
    pub fn tend_search(&mut self) -> Duration {
        let now = Instant::now();
        let s = &mut self.page.find;
        if s.soon.take_if(|t| now >= *t).is_some() { self.jobs.look_for(s.names.clone(), Want::new(&s.field.string()), s.round); }
        if s.forget.is_some_and(|t| now >= t) {
            if self.open { s.forget = Some(now + KEEP); } else {
                s.forget = None;
                s.names.forget();
                (s.rows, s.files, s.own) = (vec![], vec![], vec![]);
                for k in std::mem::take(&mut s.icons) { self.page.icons.remove(&k); }
            }
        }
        let s = &self.page.find;
        [s.soon, s.forget].into_iter().flatten().map(|t| t.saturating_duration_since(now)).min().unwrap_or(Duration::MAX)
    }

    /// The arrows, Tab and Enter. Nothing: another key.
    pub fn search_key(&mut self, key: u32, back: bool) -> Result<Option<bool>> {
        let s = &mut self.page.find;
        let by = match key { 0x28 => 1, 0x26 => -1, 0x09 => if back { -1 } else { 1 }, 0x0D => { let i = s.picked; return self.open_hit(i).map(|_| Some(true)); } _ => return Ok(None) };
        if !s.rows.is_empty() { s.picked = (s.picked as i64 + by).rem_euclid(s.rows.len() as i64) as usize; }
        Ok(Some(true))
    }

    /// Only a pointer that moves picks a row: rows also appear under one that is just lying there.
    pub fn point_at_hit(&mut self, over: Option<Spot>, at: (f64, f64)) -> bool {
        let s = &mut self.page.find;
        let moved = (s.at.0 - at.0).hypot(s.at.1 - at.1) > 2.0;
        if !moved { return false; }
        s.at = at;
        matches!(over, Some(Spot::Hit(i)) if std::mem::replace(&mut s.picked, i) != i)
    }

    pub fn open_hit(&mut self, i: usize) -> Result<()> {
        let Some(h) = self.page.find.rows.get(i).cloned() else { return Ok(()) };
        if let Some(k) = h.key() { let t = self.page.find.count(k); if let Some(d) = &self.kept_in { store(d, "searched.txt", t); } }
        // a page of the island: stay open and turn to it
        if h.kind == Kind::Action && (h.target.starts_with("tab:") || matches!(&*h.target, "settings" | "todo" | "mirror" | "translateclip")) { self.type_here(None); return self.run(&h.target); }
        self.set_open(false)?;
        let gone = matches!(h.kind, Kind::File | Kind::Folder) && !files::there(&h.target);
        match h.kind {
            Kind::Action => self.run(&h.target)?,
            _ if gone => self.say(plain("\u{E7BA}", Some(ORANGE), &h.name, "Not there any more"), 3.0)?,
            Kind::Copied => if let Some(c) = self.page.tray.clips.list.iter().find(|c| c.turn.to_string() == h.target).cloned() {
                let ok = if self.jobs.pretends() { self.jobs.log(&format!("copy {}", c.what.row())); true } else { let ok = clips::copy(self.window, &c.what).is_ok(); self.own_copy = unsafe { GetClipboardSequenceNumber() }; ok };
                if ok { self.say(plain("\u{E8C8}", Some(GREEN), "Copied", "Ready to paste"), 2.0)?; } else { self.say(plain("\u{E8C8}", Some(ORANGE), "The clipboard is busy", "Try again"), 3.0)?; }
            },
            Kind::Sum => {
                let ok = if self.jobs.pretends() { self.jobs.log(&format!("copy {}", h.target)); true } else { clips::write(self.window, &h.target.encode_utf16().collect::<Vec<_>>()) };
                if ok { self.say(plain("\u{E8EF}", Some(GREEN), &h.name, "Copied"), 2.5)?; } else { self.say(plain("\u{E8EF}", Some(ORANGE), "The clipboard is busy", "Try again"), 3.0)?; }
            }
            k => {
                let t = match k { Kind::App => format!("shell:AppsFolder\\{}", h.target), Kind::Setting => format!("ms-settings:{}", h.target), Kind::Web => format!("https://www.google.com/search?q={}", web::escape(&h.target)), _ => h.target.clone() };
                self.page.find.opening = Some(h.name);
                self.launch(&t, None);
            }
        }
        Ok(())
    }

    /// What was opened from here answered. Returns whether it was from here.
    pub fn opened_hit(&mut self, ok: bool) -> Result<bool> {
        let Some(name) = self.page.find.opening.take() else { return Ok(false) };
        if !ok { self.say(plain("\u{E7BA}", Some(ORANGE), format!("Couldn't open {}", short(&name, 30)), ""), 3.5)?; }
        Ok(true)
    }
}
